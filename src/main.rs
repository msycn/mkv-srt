//! Linux 版 MKV 批量内封工具。使用 mkvmerge 和 iconv。
use anyhow::{bail, ensure, Context, Result};
use serde::Deserialize;
use std::{
    env, fs,
    io::{self, IsTerminal, Write},
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::{Path, PathBuf},
    process::{Command, ExitCode, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        OnceLock,
    },
    thread,
    time::{Duration, Instant},
};

const HELP: &str = "\
用法  srt [--dry-run] [目录]
递归扫描目录，跳过无同名字幕的影片和符号链接。优先 zh-CN。zh-CN、chs、zho 的 SRT 和 ASS 均识别为官方简体。
含 MKV 的目录去掉四位年份括号，无字幕或封装失败也会改名。目标存在则不改名。
逐项确认替换 MKV 和删除字幕 (y/N)，仅终端输入 y 或 yes 同意。
GB2312 及简体 GB18030 字幕通过 iconv 转成 UTF-8 临时副本，原件不改写。
  --dry-run     只预览文件名匹配，不读取媒体内容，不写入
  -h, --help    显示帮助
  -V, --version 显示版本";
static STOP: AtomicBool = AtomicBool::new(false);

fn stopped() -> bool {
    STOP.load(Ordering::Relaxed)
}

fn options() -> Result<Option<(PathBuf, bool)>> {
    let (mut path, mut preview, mut positional) = (None, false, false);
    for arg in env::args_os().skip(1) {
        if !positional {
            match arg.to_str() {
                Some("-h" | "--help") => {
                    println!("{HELP}");
                    return Ok(None);
                }
                Some("-V" | "--version") => {
                    println!("srt {}", env!("CARGO_PKG_VERSION"));
                    return Ok(None);
                }
                Some("--dry-run") => {
                    preview = true;
                    continue;
                }
                Some("--") => {
                    positional = true;
                    continue;
                }
                Some(a) if a.starts_with('-') => bail!("未知选项 {a}\n{HELP}"),
                _ => {}
            }
        }
        ensure!(
            path.is_none(),
            "一次只接受一个目录，路径含空格时请加引号。\n{HELP}"
        );
        path = Some(PathBuf::from(arg));
    }
    let path = match path {
        Some(p) => p,
        None => {
            print!("请输入电影目录路径：");
            io::stdout().flush()?;
            let mut line = String::new();
            io::stdin().read_line(&mut line)?;
            let line = line.trim();
            let unquoted = ['"', '\'']
                .into_iter()
                .find_map(|q| line.strip_prefix(q)?.strip_suffix(q));
            PathBuf::from(unquoted.unwrap_or(line))
        }
    };
    ensure!(!path.as_os_str().is_empty(), "目录路径不能为空");
    let dir = path
        .canonicalize()
        .with_context(|| format!("无法访问 {}", path.display()))?;
    ensure!(dir.is_dir(), "请输入目录路径，收到的是 {}", dir.display());
    Ok(Some((dir, preview)))
}

#[derive(Debug)]
struct Sub {
    path: PathBuf,
    lang: String,
    title: String,
}
impl Sub {
    fn priority(&self) -> u8 {
        match self.lang.as_str() {
            "zh-CN" => 0,
            "zh-TW" => 1,
            "zh-HK" => 2,
            _ => 3,
        }
    }
}
type Languages = std::collections::HashMap<String, String>;
fn languages() -> Result<Languages> {
    let output = mkvmerge()
        .arg("--list-languages")
        .output()
        .context("请安装 mkvtoolnix")?;
    let mut map = Languages::new();
    for line in std::str::from_utf8(&output.stdout)?.lines().skip(2) {
        let mut cols = line.split('|').map(str::trim);
        let Some(name) = cols.next() else { continue };
        for code in cols.filter(|s| !s.is_empty()) {
            map.entry(code.to_owned())
                .or_insert_with(|| name.to_owned());
        }
    }
    ensure!(map.contains_key("en"), "无法读取 mkvmerge 语言表");
    Ok(map)
}
fn is_ass(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("ass"))
}

fn subtitle(path: &Path, names: &Languages) -> Option<(PathBuf, Sub)> {
    let base = path.with_extension("");
    let raw = base.extension()?.to_str()?;
    let raw = match raw.to_ascii_lowercase().as_str() {
        "zho" | "chs" | "zh-cn" => "zh-CN",
        _ if is_ass(path) => return None,
        _ => raw,
    };
    let mut parts = raw.split('-');
    let mut lang = parts.next()?.to_lowercase();
    let english = names.get(&lang)?;
    for part in parts {
        if !part.is_ascii()
            || !part.chars().all(|c| c.is_ascii_alphanumeric())
            || !(2..=8).contains(&part.len())
        {
            return None;
        }
        lang.push('-');
        let mut tag = part.to_lowercase();
        if part.len() == 2 {
            tag.make_ascii_uppercase()
        } else if part.len() == 4 {
            tag[..1].make_ascii_uppercase()
        }
        lang.push_str(&tag);
    }
    let title = match lang.as_str() {
        "zh-CN" => "官方简体",
        "zh-TW" => "官方繁体",
        "zh-HK" => "官方粤语",
        _ => english.as_str(),
    }
    .to_owned();
    Some((
        base.with_extension(""),
        Sub {
            path: path.to_owned(),
            lang,
            title,
        },
    ))
}
#[derive(Debug)]
struct Job {
    video: PathBuf,
    subs: Vec<Sub>,
    output: PathBuf,
    year_dir: Option<PathBuf>,
}

impl Job {
    fn new(video: PathBuf) -> Option<Self> {
        if !video.extension()?.eq_ignore_ascii_case("mkv") {
            return None;
        }
        // 只替换最后的 .mkv，完整保留集号、清晰度与编码等所有字段。
        let stem = video.file_stem()?;
        if Path::new(stem)
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("new"))
        {
            return None;
        }
        let parent = video.parent()?;
        let normalized = parent
            .file_name()
            .and_then(|n| n.to_str())
            .and_then(normalize);
        let year_dir = normalized.map(|name| parent.with_file_name(name));
        let output = video.with_extension("New.mkv");
        Some(Self {
            subs: Vec::new(),
            output,
            year_dir,
            video,
        })
    }
}

// 只去掉年份两侧的括号，保留片名中的其他括号。
fn normalize(name: &str) -> Option<String> {
    let mut out = String::new();
    let mut rest = name;
    while let Some(i) = rest.find('(') {
        out.push_str(&rest[..i]);
        rest = &rest[i + 1..];
        if let Some(year) = rest.get(..4).filter(|y| {
            y.bytes().all(|b| b.is_ascii_digit()) && rest.as_bytes().get(4) == Some(&b')')
        }) {
            out.push_str(year);
            rest = &rest[5..];
        } else {
            out.push('(');
        }
    }
    out.push_str(rest);
    (out != name).then_some(out)
}

fn unchanged(path: &Path, initial: &fs::Metadata) -> Result<()> {
    let now = fs::symlink_metadata(path)?;
    ensure!(
        now.is_file()
            && now.dev() == initial.dev()
            && now.ino() == initial.ino()
            && now.len() == initial.len()
            && now.modified()? == initial.modified()?,
        "文件发生变化，停止操作 {}",
        path.display()
    );
    Ok(())
}
fn sync_dir(dir: &Path) -> Result<()> {
    fs::File::open(dir)?
        .sync_all()
        .context("目录同步失败，保留外挂字幕")
}

// 不跟随目标路径上的符号链接，连悬空链接也视作已占用。
fn occupied(path: &Path) -> io::Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

#[derive(Deserialize)]
struct Media {
    #[serde(default)]
    tracks: Vec<Track>,
    #[serde(default)]
    errors: Vec<String>,
    #[serde(default)]
    warnings: Vec<String>,
    #[serde(default)]
    attachments: Vec<serde::de::IgnoredAny>,
    #[serde(default)]
    chapters: Vec<serde::de::IgnoredAny>,
    container: Container,
}

#[derive(Deserialize)]
struct Container {
    #[serde(rename = "type", default)]
    kind: String,
    recognized: bool,
    supported: bool,
}

#[derive(Deserialize)]
struct Track {
    id: u64,
    #[serde(rename = "type")]
    kind: String,
    codec: String,
    #[serde(default)]
    properties: Properties,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Properties {
    codec_id: String,
    language_ietf: String,
    track_name: String,
    default_track: bool,
    forced_track: bool,
    enabled_track: bool,
    tag_number_of_frames: Option<String>,
}

fn mkvmerge() -> Command {
    // 用绝对路径逐个传参，不拼接 shell 命令。统一 JSON 与中文参数编码。
    let mut cmd = Command::new("mkvmerge");
    cmd.env("LC_ALL", "C.UTF-8")
        .args(["--ui-language", "en_US", "--output-charset", "UTF-8"])
        .stdin(Stdio::null());
    cmd
}

fn identify(path: &Path) -> Result<Media> {
    ensure!(!stopped(), "已中止");
    let report = mkvmerge()
        .arg("-J")
        .arg(path)
        .output()
        .context("无法启动 mkvmerge")?;
    let media: Media = serde_json::from_slice(&report.stdout).with_context(|| {
        format!(
            "读取 {} 的轨道信息失败。{} {}",
            path.display(),
            String::from_utf8_lossy(&report.stderr).trim(),
            String::from_utf8_lossy(&report.stdout).trim()
        )
    })?;
    ensure!(
        matches!(report.status.code(), Some(0 | 1))
            && media.errors.is_empty()
            && media.container.recognized
            && media.container.supported,
        "无法识别文件 {}  {}",
        path.display(),
        media.errors.join(" / ")
    );
    for warning in &media.warnings {
        eprintln!("{} {}  {warning}", alert("[警告]", 33), path.display());
    }
    Ok(media)
}

// 按文件分别设置轨道标志。SRT 的 0 号轨与原 MKV 的 0 号轨相互独立。
fn mux_command(
    job: &Job,
    source: &Media,
    temp: &Path,
    converted: &[Option<tempfile::NamedTempFile>],
) -> Command {
    let mut cmd = mkvmerge();
    cmd.arg("--gui-mode");
    // 只在本机版本明确支持时关闭 HEVC 参数集重排，避免改写关键帧的头部。
    let hevc = source
        .tracks
        .iter()
        .filter(|t| t.properties.codec_id == "V_MPEGH/ISO/HEVC")
        .count();
    if hevc > 0 {
        static FEATURES: OnceLock<String> = OnceLock::new();
        let features = FEATURES.get_or_init(|| {
            mkvmerge()
                .args(["--engage", "list"])
                .output()
                .map(|r| String::from_utf8_lossy(&r.stdout).into_owned())
                .unwrap_or_default()
        });
        if features.contains("dont_normalize_parameter_sets") {
            cmd.args(["--engage", "dont_normalize_parameter_sets"]);
        }
        if hevc > 1 && features.contains("keep_dolby_vision_layers_separate") {
            cmd.args(["--engage", "keep_dolby_vision_layers_separate"]);
        }
    }
    // 在原首条字幕之前插入，若无字幕则追加。
    let mut tracks: Vec<_> = source
        .tracks
        .iter()
        .map(|t| format!("0:{}", t.id))
        .collect();
    let index = subtitle_index(source);
    tracks.splice(index..index, (1..=job.subs.len()).map(|i| format!("{i}:0")));
    let order = tracks.join(",");
    cmd.args(["--normalize-language-ietf", "off"]);
    cmd.args(["--flush-on-close", "--track-order"])
        .arg(order)
        .arg("-o")
        .arg(temp);
    for track in source.tracks.iter().filter(|t| t.kind == "subtitles") {
        cmd.arg("--default-track-flag")
            .arg(format!("{}:0", track.id));
    }
    cmd.arg(&job.video);
    for (pos, sub) in job.subs.iter().enumerate() {
        cmd.args(["--sub-charset", "0:UTF-8"])
            .arg("--language")
            .arg(format!("0:{}", sub.lang))
            .arg("--track-name")
            .arg(format!("0:{}", sub.title))
            .args([
                "--default-track-flag",
                if pos == 0 { "0:1" } else { "0:0" },
                "--forced-display-flag",
                "0:0",
            ])
            .arg(
                converted[pos]
                    .as_ref()
                    .map_or(sub.path.as_path(), |f| f.path()),
            );
    }
    cmd
}

fn paint(text: &str, color: u8, terminal: bool) -> String {
    if terminal && env::var_os("NO_COLOR").is_none() && env::var("TERM").as_deref() != Ok("dumb") {
        format!("\x1b[{color}m{text}\x1b[0m")
    } else {
        text.to_owned()
    }
}
fn tag(text: &str, color: u8) -> String {
    paint(text, color, io::stdout().is_terminal())
}
fn alert(text: &str, color: u8) -> String {
    paint(text, color, io::stderr().is_terminal())
}

#[derive(Default)]
struct Changes {
    replaced: usize,
    deleted: usize,
    delete_errors: usize,
}

fn routine(line: &str) -> bool {
    line.starts_with("mkvmerge v")
        || (line.starts_with('\'')
            && (line.contains(": Using the demultiplexer for the format ")
                || line.contains(": Using the output module for the format ")))
        || (line.starts_with("The file '") && line.ends_with("has been opened for writing."))
        || line == "The cue entries (the index) are being written..."
        || line.starts_with("Multiplexing took ")
}

fn read_mux(stream: std::process::ChildStdout) -> Result<bool> {
    use std::io::{BufRead, BufReader};
    let tty = io::stdout().is_terminal();
    let mut last = None;
    let mut pending = false;
    let mut warned = false;
    let mut error = false;
    for raw in BufReader::new(stream).split(b'\n') {
        let raw = raw?;
        let text = String::from_utf8_lossy(&raw);
        let line = text.trim();
        if let Some(pct) = line
            .strip_prefix("#GUI#progress ")
            .and_then(|s| s.strip_suffix('%'))
            .and_then(|s| s.parse::<u8>().ok())
            .filter(|n| *n <= 100)
        {
            if last != Some(pct) && (tty || pct == 100 || last.is_none_or(|n| pct / 10 != n / 10)) {
                let msg = tag(&format!("  封装进度 {pct:3}%"), 36);
                if tty && pct < 100 {
                    print!("\r{msg}");
                    io::stdout().flush()?;
                    pending = true;
                } else {
                    println!("{}{msg}", if pending { "\r" } else { "" });
                    pending = false;
                }
                last = Some(pct);
            }
            continue;
        }
        if line.is_empty() || routine(line) {
            continue;
        }
        if pending {
            println!();
            pending = false;
        }
        if let Some(msg) = line.strip_prefix("#GUI#warning") {
            warned = true;
            eprintln!("{}{}", alert("[警告]", 33), msg);
        } else if let Some(msg) = line.strip_prefix("#GUI#error") {
            error = true;
            eprintln!("{}{}", alert("[错误]", 31), msg);
        } else {
            eprintln!("{line}");
        }
    }
    if pending {
        println!();
    }
    ensure!(!error, "mkvmerge 报错，保留原件");
    Ok(warned)
}

fn run_mux(mut command: Command) -> Result<bool> {
    ensure!(!stopped(), "已中止");
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .context("启动封装失败")?;
    let stream = child.stdout.take().context("无法读取封装进度")?;
    let reader = thread::spawn(move || read_mux(stream));
    let status = loop {
        if stopped() {
            let _ = child.kill();
        }
        if let Some(status) = child.try_wait()? {
            break status;
        }
        thread::sleep(Duration::from_millis(80));
    };
    let warned = reader
        .join()
        .map_err(|_| anyhow::anyhow!("读取封装日志失败"))??;
    ensure!(!stopped(), "已中止");
    match status.code() {
        Some(0) => Ok(warned),
        Some(1) => Ok(true),
        _ => bail!("mkvmerge 封装失败（{status}）"),
    }
}
fn subtitle_index(media: &Media) -> usize {
    media
        .tracks
        .iter()
        .position(|t| t.kind == "subtitles")
        .unwrap_or(media.tracks.len())
}
fn verify(before: &Media, after: &Media, subs: &[Sub]) -> Result<()> {
    ensure!(after.container.kind == "Matroska", "输出容器不是 Matroska");
    ensure!(
        after.tracks.len() == before.tracks.len() + subs.len(),
        "新增轨道数量异常"
    );
    ensure!(
        after.attachments.len() == before.attachments.len()
            && after.chapters.len() == before.chapters.len(),
        "附件或章节数量发生变化"
    );
    let index = subtitle_index(before);
    ensure!(subtitle_index(after) == index, "新增字幕未排在字幕列表首位");
    let (prefix, rest) = after.tracks.split_at(index);
    let (added, suffix) = rest.split_at(subs.len());
    for (old, current) in before.tracks.iter().zip(prefix.iter().chain(suffix)) {
        let (a, b) = (&old.properties, &current.properties);
        ensure!(
            old.kind == current.kind && a.codec_id == b.codec_id,
            "原轨道 {} 的类型或编码发生变化",
            old.id
        );
        ensure!(
            b.default_track == (old.kind != "subtitles" && a.default_track)
                && b.forced_track == a.forced_track
                && b.enabled_track == a.enabled_track,
            "原轨道 {} 的默认、强制或启用标记异常",
            old.id
        );
    }
    for (pos, (new, sub)) in added.iter().zip(subs).enumerate() {
        let p = &new.properties;
        ensure!(
            new.kind == "subtitles"
                && p.codec_id
                    == if is_ass(&sub.path) {
                        "S_TEXT/ASS"
                    } else {
                        "S_TEXT/UTF8"
                    }
                && p.language_ietf == sub.lang
                && p.track_name == sub.title
                && p.default_track == (pos == 0)
                && !p.forced_track
                && p.enabled_track,
            "字幕轨道校验失败 {}",
            sub.lang
        );
        ensure!(
            p.tag_number_of_frames.as_deref() != Some("0"),
            "新字幕轨道为空"
        );
    }
    Ok(())
}

fn check_subtitle(path: &Path, info: Media) -> Result<()> {
    ensure!(info.warnings.is_empty(), "字幕读取警告，保留原件");
    ensure!(
        info.tracks.len() == 1
            && info.tracks[0].kind == "subtitles"
            && info.tracks[0].codec
                == if is_ass(path) {
                    "SubStationAlpha"
                } else {
                    "SubRip/SRT"
                }
            && info.tracks[0].id == 0,
        "字幕格式与扩展名不符：{}",
        path.display()
    );
    Ok(())
}

fn sorted_srt(bytes: &[u8]) -> Result<Vec<u8>> {
    let text = std::str::from_utf8(bytes)?
        .trim_start_matches('\u{feff}')
        .replace("\r\n", "\n")
        .replace('\r', "\n");
    let mut entries = Vec::new();
    let mut lines = text.lines().peekable();
    while lines.peek().is_some() {
        let block: Vec<_> = lines
            .by_ref()
            .take_while(|l| !l.trim().is_empty())
            .collect();
        if block.is_empty() {
            continue;
        }
        let start = usize::from(block[0].trim().parse::<u64>().is_ok());
        ensure!(block.len() >= start + 2, "字幕块不完整，保留原件");
        let (stamp, _) = block[start].split_once("-->").context("字幕时间行无效")?;
        let parts = stamp
            .trim()
            .split([':', ',', '.'])
            .map(str::parse::<u64>)
            .collect::<Result<Vec<_>, _>>()?;
        ensure!(
            parts.len() == 4 && parts[1] < 60 && parts[2] < 60 && parts[3] < 1000,
            "字幕起始时间无效"
        );
        entries.push((parts, block[start..].join("\n")));
    }
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    let mut out = Vec::new();
    for (i, (_, body)) in entries.iter().enumerate() {
        writeln!(out, "{}\n{}\n", i + 1, body)?;
    }
    Ok(out)
}

fn temporary_sub(path: &Path, bytes: &[u8]) -> Result<tempfile::NamedTempFile> {
    let mut tmp = tempfile::Builder::new()
        .prefix("srt-")
        .suffix(if is_ass(path) { ".ass" } else { ".srt" })
        .tempfile()?;
    tmp.write_all(bytes)?;
    tmp.flush()?;
    Ok(tmp)
}

fn prepare(sub: &Sub, conversions: &mut usize) -> Result<Option<tempfile::NamedTempFile>> {
    let path = &sub.path;
    let mut bytes = fs::read(path)?;
    let mut copy = None;
    if !bytes.starts_with(&[0xff, 0xfe])
        && !bytes.starts_with(&[0xfe, 0xff])
        && !bytes.starts_with(&[0, 0, 0xfe, 0xff])
        && std::str::from_utf8(&bytes).is_err()
    {
        let mut error = String::new();
        let encodings: &[&str] = if sub.lang == "zh-CN" {
            &["GB2312", "GB18030"]
        } else {
            &["GB2312"]
        };
        for &encoding in encodings {
            let result = Command::new("iconv")
                .args(["-f", encoding, "-t", "UTF-8"])
                .stdin(fs::File::open(path)?)
                .output()
                .context("无法启动 iconv，请安装 libc-bin")?;
            if result.status.success() {
                bytes = result.stdout;
                copy = Some(temporary_sub(path, &bytes)?);
                *conversions += 1;
                println!("  [按 {encoding} → UTF-8] {:?}，请抽查文字", path);
                break;
            }
            error = format!(
                "{encoding}: {}",
                String::from_utf8_lossy(&result.stderr).trim()
            );
        }
        ensure!(
            copy.is_some(),
            "GB2312 转换失败，保留原件 {:?}，最后尝试 {error}",
            path
        );
    }
    let input = copy.as_ref().map_or(path.as_path(), |f| f.path());
    let info = identify(input)?;
    if !is_ass(path) && !info.warnings.is_empty() && info.warnings.iter().all(|w| w.trim_end().ends_with("The start timestamp is smaller than that of the previous entry. All entries from this file will be sorted by their start time.")) {
        let sorted=temporary_sub(path,&sorted_srt(&bytes)?)?;
        check_subtitle(sorted.path(),identify(sorted.path())?)?;
        println!("  [已按开始时间排序] {:?}，仅使用临时副本",path);
        return Ok(Some(sorted));
    }
    check_subtitle(input, info)?;
    Ok(copy)
}
enum Outcome {
    Skipped,
    Preview,
    Done,
    Warning,
}

fn confirm(action: &str, path: &Path) -> Result<bool> {
    ensure!(!stopped(), "已中止");
    let input = io::stdin();
    let mut out = io::stderr().lock();
    write!(out, "  {} {:?}？(y/N) ", alert(action, 33), path)?;
    out.flush()?;
    if !input.is_terminal() || !io::stderr().is_terminal() {
        writeln!(out, "非交互环境，默认保留")?;
        return Ok(false);
    }
    let mut line = String::new();
    input.read_line(&mut line)?;
    Ok(!stopped() && matches!(line.as_str(), "y\n" | "yes\n"))
}

fn process(
    job: &Job,
    preview: bool,
    conversions: &mut usize,
    changes: &mut Changes,
) -> Result<Outcome> {
    if occupied(&job.output)? {
        println!(
            "  {} 目标已存在  {}",
            tag("[跳过]", 33),
            job.output.display()
        );
        return Ok(Outcome::Skipped);
    }
    if job.subs.is_empty() {
        println!("  {} 无匹配的语言字幕", tag("[跳过]", 33));
        return Ok(Outcome::Skipped);
    }
    let parent = job.video.parent().context("无父目录")?;
    if job.year_dir.is_none()
        && parent
            .file_name()
            .is_some_and(|n| n.to_string_lossy().contains(['(', ')']))
    {
        println!("  {} 非年份括号目录，保留原件", tag("[跳过]", 33));
        return Ok(Outcome::Skipped);
    }
    ensure!(
        !job.subs
            .windows(2)
            .any(|pair| pair[0].lang != "zh-CN" && pair[0].lang == pair[1].lang),
        "同一语言有多个匹配字幕"
    );
    let dest = job.output.parent().context("无输出目录")?;
    if occupied(dest)? {
        ensure!(
            dest.symlink_metadata()?.is_dir(),
            "输出目录不安全 {}",
            dest.display()
        );
    }
    let video = job.video.symlink_metadata().context("无法读取源视频属性")?;
    ensure!(
        video.is_file() && video.len() > 0,
        "源视频为空或不是普通文件"
    );
    let mut files = Vec::new();
    for (pos, sub) in job.subs.iter().enumerate() {
        let meta = sub.path.symlink_metadata()?;
        ensure!(
            meta.is_file() && meta.len() > 0,
            "无效字幕 {}",
            sub.path.display()
        );
        println!(
            "  {}  {}  {} {}",
            sub.path.display(),
            sub.lang,
            sub.title,
            if pos == 0 { "[默认]" } else { "" }
        );
        files.push((&sub.path, meta));
    }
    println!(
        "  [封装] {}，确认后才能覆盖原片及逐项删除字幕",
        job.output.display()
    );
    if preview {
        return Ok(Outcome::Preview);
    }
    let converted = job
        .subs
        .iter()
        .map(|sub| prepare(sub, conversions))
        .collect::<Result<Vec<_>>>()?;

    let source = identify(&job.video)?;
    ensure!(
        source.container.kind == "Matroska" && source.tracks.iter().any(|t| t.kind == "video"),
        "源文件不是含视频轨的 MKV"
    );
    ensure!(source.warnings.is_empty(), "源视频有警告，保留原件");
    if !occupied(dest)? {
        fs::create_dir(dest)?;
    }
    ensure!(dest.symlink_metadata()?.is_dir(), "目标不是普通目录");
    let dir = dest;
    // 在同一文件系统写入隐藏临时文件，失败时由 TempPath 自动清理。
    // 仅沿用源片授予组和其他用户的读写权限，同时遵循当前进程的 umask。
    let mode = 0o600 | (video.permissions().mode() & 0o066);
    let temp = tempfile::Builder::new()
        .prefix(".srt-")
        .suffix(".part")
        .permissions(fs::Permissions::from_mode(mode))
        .tempfile_in(dir)
        .context("无法在电影目录创建临时文件")?
        .into_temp_path();
    let warned = run_mux(mux_command(job, &source, &temp, &converted))?;
    let result = identify(&temp)?;
    verify(&source, &result, &job.subs)?;
    ensure!(
        !warned && result.warnings.is_empty(),
        "封装出现警告，保留原件"
    );
    fs::File::open(&temp)?.sync_all()?;
    unchanged(&job.video, &video)?;
    for (path, initial) in &files {
        unchanged(path, initial)?;
    }
    ensure!(!stopped(), "已中止");
    let staged = fs::metadata(&temp)?;
    temp.persist_noclobber(&job.output)
        .context("无法安全保存成品，未覆盖已有文件")?;
    {
        sync_dir(dir)?;
        if !confirm("用已校验的 New 文件覆盖原片，原片将被删除", &job.video)? {
            println!(
                "  {} 原片和全部字幕未动，成品 {:?}",
                tag("[保留]", 36),
                job.output
            );
            return Ok(Outcome::Done);
        }
        unchanged(&job.output, &staged)?;
        unchanged(&job.video, &video)?;
        for (path, initial) in &files {
            unchanged(path, initial)?;
        }
        ensure!(!stopped(), "已中止，保留 New 文件");
        fs::rename(&job.output, &job.video).context("替换失败，保留 New 文件与原件")?;
        changes.replaced += 1;
        sync_dir(dir)?;
        unchanged(&job.video, &staged)?;
        for (path, initial) in files {
            if stopped() {
                return Ok(Outcome::Warning);
            }
            if !confirm("删除已内封的字幕", path)? {
                println!("  {} {:?}", tag("[保留]", 36), path);
                continue;
            }
            unchanged(&job.video, &staged)?;
            if let Err(e) = unchanged(path, &initial).and_then(|_| {
                ensure!(!stopped(), "已中止");
                Ok(fs::remove_file(path)?)
            }) {
                changes.delete_errors += 1;
                eprintln!("影片已替换，字幕未完全清理 {} {e}", path.display());
                return Ok(Outcome::Warning);
            }
            changes.deleted += 1;
        }
        sync_dir(dir)?;
    }
    println!("  {} 已封装 {} 条字幕", tag("[完成]", 32), job.subs.len());
    Ok(Outcome::Done)
}

// 先完成目录快照，再处理任务，避免扫描新成品。
fn scan(root: &Path, names: &Languages) -> Result<Vec<Job>> {
    let mut jobs = Vec::new();
    let mut dirs = vec![root.to_owned()];
    while let Some(dir) = dirs.pop() {
        let mut videos = std::collections::HashMap::new();
        let mut subs = Vec::new();
        for item in fs::read_dir(&dir).with_context(|| format!("无法读取 {}", dir.display()))? {
            let entry = item?;
            let kind = entry.file_type()?;
            let path = entry.path();
            if kind.is_dir() {
                dirs.push(path);
                continue;
            }
            if !kind.is_file() {
                continue;
            }
            if let Some(job) = Job::new(path.clone()) {
                ensure!(
                    videos.insert(path.with_extension(""), job).is_none(),
                    "存在同名 MKV {}",
                    path.display()
                );
            } else if is_ass(&path)
                || path
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("srt"))
            {
                subs.push(path);
            }
        }
        for path in subs {
            if let Some(job) = videos.get_mut(&path.with_extension("")) {
                if is_ass(&path) {
                    continue;
                }
                job.subs.push(Sub {
                    path,
                    lang: "und".into(),
                    title: "Undetermined".into(),
                });
            } else if let Some((base, sub)) = subtitle(&path, names) {
                if let Some(job) = videos.get_mut(&base) {
                    job.subs.push(sub);
                }
            }
        }
        for mut job in videos.into_values() {
            job.subs.sort_by_key(|s| {
                (
                    s.priority(),
                    s.lang.clone(),
                    !s.path
                        .file_stem()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_ascii_lowercase()
                        .ends_with(".zh-cn"),
                    is_ass(&s.path),
                    s.path.clone(),
                )
            });
            jobs.push(job);
        }
    }
    Ok(jobs)
}

#[derive(Default)]
struct Renames {
    done: usize,
    conflicts: usize,
    errors: usize,
    movies: usize,
}

fn rename_movies(jobs: &[Job], preview: bool) -> Renames {
    use rustix::fs::{renameat_with, RenameFlags, CWD};
    let mut dirs = std::collections::BTreeMap::new();
    for job in jobs {
        if let Some(dst) = &job.year_dir {
            *dirs
                .entry((job.video.parent().unwrap(), dst))
                .or_insert(0usize) += 1;
        }
    }
    let mut stats = Renames::default();
    // 先处理深层目录，避免父目录改名使尚未执行的路径失效。
    for ((src, dst), count) in dirs.into_iter().rev() {
        if stopped() {
            break;
        }
        let action = || -> Result<bool> {
            ensure!(src.symlink_metadata()?.is_dir(), "原目录已变化");
            if occupied(dst)? {
                return Ok(false);
            }
            if !preview {
                match renameat_with(CWD, src, CWD, dst, RenameFlags::NOREPLACE) {
                    Ok(()) => {}
                    Err(rustix::io::Errno::EXIST) => return Ok(false),
                    Err(e) => return Err(e.into()),
                }
            }
            Ok(true)
        };
        match action() {
            Ok(true) => {
                stats.done += 1;
                stats.movies += count;
                println!(
                    "[{}] {:?} → {:?}",
                    if preview { "计划改名" } else { "已改名" },
                    src,
                    dst
                );
            }
            Ok(false) => {
                stats.conflicts += 1;
                println!("{} 目标已存在 {:?} → {:?}", tag("[跳过改名]", 33), src, dst);
            }
            Err(e) => {
                stats.errors += 1;
                eprintln!("{} {:?} → {:?} {e:#}", alert("[改名失败]", 31), src, dst);
            }
        }
    }
    stats
}

fn run() -> Result<ExitCode> {
    let Some((dir, preview)) = options()? else {
        return Ok(ExitCode::SUCCESS);
    };
    let started = Instant::now();
    let mut changes = Changes::default();
    let mut tracks = 0;
    let mut jobs = scan(&dir, &languages()?)?;
    jobs.sort_by(|a, b| a.video.cmp(&b.video));
    println!(
        "目录  {}  共 {} 个源文件（递归）",
        dir.display(),
        jobs.len()
    );
    if preview {
        println!("[预览] 仅检查文件匹配，不写入文件");
    } else if !jobs.is_empty() {
        let version = mkvmerge()
            .arg("--version")
            .output()
            .context("请先安装 MKVToolNix，Ubuntu 可运行 sudo apt install mkvtoolnix")?;
        ensure!(version.status.success(), "mkvmerge 无法正常运行");
    }
    ctrlc::set_handler(|| STOP.store(true, Ordering::Relaxed))?;
    let (mut done, mut warnings, mut skipped, mut failed) = (0, 0, 0, 0);
    let mut no_subs = 0;
    let mut converted_count = 0;

    for (index, job) in jobs.iter().enumerate() {
        if stopped() {
            break;
        }
        println!("\n[{}/{}] {}", index + 1, jobs.len(), job.video.display());
        if job.subs.is_empty() {
            no_subs += 1;
        }
        let mut conversions = 0;
        let timer = Instant::now();
        let outcome = process(job, preview, &mut conversions, &mut changes);
        if !preview {
            println!("  单片耗时 {:.2} 秒", timer.elapsed().as_secs_f64());
        }
        if matches!(
            outcome,
            Ok(Outcome::Done | Outcome::Preview | Outcome::Warning)
        ) {
            tracks += job.subs.len();
            converted_count += conversions;
        }
        match outcome {
            Ok(Outcome::Done | Outcome::Preview) => done += 1,
            Ok(Outcome::Warning) => {
                done += 1;
                warnings += 1;
            }
            Ok(Outcome::Skipped) => skipped += 1,
            Err(_) if stopped() => break,
            Err(e) => {
                failed += 1;
                eprintln!("  {} {}  {e:#}", alert("[失败]", 31), job.video.display());
            }
        }
    }
    let stats = rename_movies(&jobs, preview);
    println!(
        "\n{}",
        tag(
            if preview {
                "━━ 预览汇总 ━━"
            } else {
                "━━ 处理汇总 ━━"
            },
            36
        )
    );
    let label = if preview { "待封装" } else { "已封装" };
    println!(
        "扫描 {} 部  {}（含清理警告 {warnings}）  {}  {}  字幕 {tracks} 条",
        jobs.len(),
        tag(&format!("{label} {done}"), 32),
        tag(&format!("跳过 {skipped}"), 33),
        tag(&format!("失败 {failed}"), 31)
    );

    println!(
        "年份去括号目录 {} 个，涉及影片 {} 部（{}）  目标冲突 {}  改名失败 {}  无匹配字幕 {}",
        stats.done,
        stats.movies,
        if preview { "计划" } else { "成功" },
        stats.conflicts,
        stats.errors,
        no_subs
    );
    if preview {
        println!("预览不检查字幕编码");
    } else {
        println!(
            "已替换原片 {} 部  已删除字幕 {} 份  合计移除原文件 {} 个  字幕清理失败 {} 份",
            changes.replaced,
            changes.deleted,
            changes.replaced + changes.deleted,
            changes.delete_errors
        );
        println!("GB2312/GB18030 → UTF-8 已封装 {} 份字幕", converted_count);
    }
    println!(
        "总耗时 {:.2} 秒（含等待确认）",
        started.elapsed().as_secs_f64()
    );
    if stopped() {
        eprintln!("已中止，完成的文件已保留。");
        Ok(ExitCode::from(130))
    } else if failed > 0 || stats.errors > 0 {
        Ok(ExitCode::FAILURE)
    } else {
        Ok(ExitCode::SUCCESS)
    }
}

fn main() -> ExitCode {
    run().unwrap_or_else(|e| {
        eprintln!("{} {e:#}", alert("[错误]", 31));
        ExitCode::from(2)
    })
}
