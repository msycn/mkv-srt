//! Linux 版 MKV 批量内封工具。运行时只调用 MKVToolNix 的 mkvmerge。
use anyhow::{bail, ensure, Context, Result};
use serde::Deserialize;
use std::{
    env, fs,
    io::{self, IsTerminal, Write},
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Command, ExitCode, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        OnceLock,
    },
    thread,
    time::Duration,
};

const LANG: &str = "zh-CN";
const TITLE: &str = "官方中文";
const HELP: &str = "\
用法  mkv-zh [--dry-run] [目录]
不传目录时会提示输入。只处理目录当前层，按文件名排序。
例如  mkv-zh /srv/media/TV/Example/S01
匹配  剧名.mkv + 剧名.zh-CN.srt → 剧名.New.mkv
新字幕为唯一默认字幕，语言 zh-CN，名称 官方中文。保留原文件。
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
                    println!("mkv-zh {}", env!("CARGO_PKG_VERSION"));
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
            print!("请输入剧集目录路径：");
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
struct Job {
    video: PathBuf,
    srt: PathBuf,
    output: PathBuf,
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
        Some(Self {
            srt: video.with_extension("zh-CN.srt"),
            output: video.with_extension("New.mkv"),
            video,
        })
    }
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
        eprintln!("[警告] {}  {warning}", path.display());
    }
    Ok(media)
}

// 按文件分别设置轨道标志。SRT 的 0 号轨与原 MKV 的 0 号轨相互独立。
fn mux_command(job: &Job, source: &Media, temp: &Path) -> Command {
    let mut cmd = mkvmerge();
    // SSH 终端保留逐集进度。重定向到日志时省略 mkvmerge 的进度和冗长的轨道说明。
    if !io::stdout().is_terminal() {
        cmd.arg("--quiet");
    }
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
    let order = source
        .tracks
        .iter()
        .map(|t| format!("0:{}", t.id))
        .chain(std::iter::once("1:0".to_owned()))
        .collect::<Vec<_>>()
        .join(",");
    cmd.args(["--flush-on-close", "--track-order"])
        .arg(order)
        .arg("-o")
        .arg(temp);
    for track in source.tracks.iter().filter(|t| t.kind == "subtitles") {
        cmd.arg("--default-track-flag")
            .arg(format!("{}:0", track.id));
    }
    cmd.arg(&job.video)
        .args(["--sub-charset", "0:UTF-8"])
        .arg("--language")
        .arg(format!("0:{LANG}"))
        .arg("--track-name")
        .arg(format!("0:{TITLE}"))
        .args([
            "--default-track-flag",
            "0:1",
            "--forced-display-flag",
            "0:0",
        ])
        .arg(&job.srt);
    cmd
}

fn run_mux(mut command: Command) -> Result<bool> {
    ensure!(!stopped(), "已中止");
    let mut child = command.spawn().context("启动封装失败")?;
    loop {
        if stopped() {
            let _ = child.kill();
            let _ = child.wait();
            bail!("已中止");
        }
        if let Some(status) = child.try_wait()? {
            // mkvmerge 退出码 1 表示完成但有警告，此时仍要验证成品。
            return match status.code() {
                Some(0) => Ok(false),
                Some(1) => Ok(true),
                _ => bail!("mkvmerge 封装失败（{status}）"),
            };
        }
        thread::sleep(Duration::from_millis(150));
    }
}

fn verify(before: &Media, after: &Media) -> Result<()> {
    ensure!(after.container.kind == "Matroska", "输出容器不是 Matroska");
    ensure!(
        after.tracks.len() == before.tracks.len() + 1,
        "新增轨道数量异常"
    );
    ensure!(
        after.attachments.len() == before.attachments.len()
            && after.chapters.len() == before.chapters.len(),
        "附件或章节数量发生变化"
    );
    let (new, kept) = after.tracks.split_last().context("输出文件没有轨道")?;
    for (old, current) in before.tracks.iter().zip(kept) {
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
    let p = &new.properties;
    ensure!(
        new.kind == "subtitles"
            && p.codec_id == "S_TEXT/UTF8"
            && p.language_ietf == LANG
            && p.track_name == TITLE
            && p.default_track
            && !p.forced_track
            && p.enabled_track,
        "官方中文的格式、语言、名称或默认标记校验失败"
    );
    ensure!(
        p.tag_number_of_frames.as_deref() != Some("0"),
        "新字幕轨道为空"
    );
    Ok(())
}

fn check_srt(path: &Path) -> Result<()> {
    let info = identify(path)?;
    ensure!(
        info.tracks.len() == 1
            && info.tracks[0].kind == "subtitles"
            && info.tracks[0].codec == "SubRip/SRT"
            && info.tracks[0].id == 0,
        "字幕格式不是 SRT：{}",
        path.display()
    );
    // 带 UTF-16/32 BOM 的文件由 mkvmerge 自动识别，其他文件必须是有效的 UTF-8。
    let bytes = fs::read(path)?;
    let bom = bytes.starts_with(&[0xff, 0xfe])
        || bytes.starts_with(&[0xfe, 0xff])
        || bytes.starts_with(&[0, 0, 0xfe, 0xff]);
    ensure!(
        bom || std::str::from_utf8(&bytes).is_ok(),
        "字幕编码无法确认，请先将 {} 转为 UTF-8",
        path.display()
    );
    Ok(())
}

enum Outcome {
    Skipped,
    Preview,
    Done,
    Warning,
}

fn process(job: &Job, preview: bool) -> Result<Outcome> {
    if occupied(&job.output)? {
        println!("  [跳过] 目标已存在  {}", job.output.display());
        return Ok(Outcome::Skipped);
    }
    if !job.srt.try_exists()? {
        println!("  [跳过] 找不到字幕  {}", job.srt.display());
        return Ok(Outcome::Skipped);
    }
    let video = job.video.metadata().context("无法读取源视频属性")?;
    ensure!(
        video.is_file() && video.len() > 0,
        "源视频为空或不是普通文件"
    );
    let meta = job.srt.metadata()?;
    ensure!(
        meta.is_file() && meta.len() > 0,
        "字幕为空或不是普通文件  {}",
        job.srt.display()
    );
    println!(
        "  字幕  {}\n  输出  {}",
        job.srt.display(),
        job.output.display()
    );
    if preview {
        return Ok(Outcome::Preview);
    }

    check_srt(&job.srt)?;
    let source = identify(&job.video)?;
    ensure!(
        source.container.kind == "Matroska" && source.tracks.iter().any(|t| t.kind == "video"),
        "源文件不是含视频轨的 MKV"
    );
    let dir = job.video.parent().context("无法确定输出目录")?;
    // 在同一文件系统写入隐藏临时文件，失败时由 TempPath 自动清理。
    // 仅沿用源片授予组和其他用户的读写权限，同时遵循当前进程的 umask。
    let mode = 0o600 | (video.permissions().mode() & 0o066);
    let temp = tempfile::Builder::new()
        .prefix(".mkv-zh-")
        .suffix(".part")
        .permissions(fs::Permissions::from_mode(mode))
        .tempfile_in(dir)
        .context("无法在剧集目录创建临时文件")?
        .into_temp_path();
    let warned = run_mux(mux_command(job, &source, &temp))?;
    let result = identify(&temp)?;
    verify(&source, &result)?;
    for (file, initial) in [(&job.video, video), (&job.srt, meta)] {
        let current = file.metadata()?;
        ensure!(
            current.len() == initial.len() && current.modified().ok() == initial.modified().ok(),
            "封装过程中源文件发生变化，请等写入结束后重试  {}",
            file.display()
        );
    }
    ensure!(!stopped(), "已中止");
    // 即使其他进程在封装期间创建了同名目标，也不会被覆盖。
    temp.persist_noclobber(&job.output)
        .context("无法安全保存成品，请检查目标是否已存在、目录权限和文件系统支持")?;
    if warned || !result.warnings.is_empty() || !source.warnings.is_empty() {
        println!("  [完成，有警告] 轨道已核对，请检查上面的提示及播放效果");
        Ok(Outcome::Warning)
    } else {
        println!("  [完成] 已验证唯一默认字幕为 官方中文（zh-CN）");
        Ok(Outcome::Done)
    }
}

fn run() -> Result<ExitCode> {
    let Some((dir, preview)) = options()? else {
        return Ok(ExitCode::SUCCESS);
    };
    let mut jobs = Vec::new();
    for item in fs::read_dir(&dir).context("无法读取剧集目录")? {
        let entry = item?;
        if let Some(job) = Job::new(entry.path()) {
            let kind = entry.file_type()?;
            if kind.is_file() || kind.is_symlink() {
                jobs.push(job);
            }
        }
    }
    jobs.sort_by(|a, b| a.video.cmp(&b.video));
    println!("目录  {}  共 {} 个源文件", dir.display(), jobs.len());
    if preview {
        println!("[预览] 仅检查文件匹配，不写入文件");
    } else if !jobs.is_empty() {
        let version = mkvmerge()
            .arg("--version")
            .output()
            .context("请先安装 MKVToolNix，Ubuntu 可运行 sudo apt install mkvtoolnix")?;
        ensure!(version.status.success(), "mkvmerge 无法正常运行");
        println!("{}", String::from_utf8_lossy(&version.stdout).trim());
    }
    ctrlc::set_handler(|| STOP.store(true, Ordering::Relaxed))?;
    let (mut done, mut warnings, mut skipped, mut failed) = (0, 0, 0, 0);
    for (index, job) in jobs.iter().enumerate() {
        if stopped() {
            break;
        }
        println!("\n[{}/{}] {}", index + 1, jobs.len(), job.video.display());
        match process(job, preview) {
            Ok(Outcome::Done | Outcome::Preview) => done += 1,
            Ok(Outcome::Warning) => {
                done += 1;
                warnings += 1;
            }
            Ok(Outcome::Skipped) => skipped += 1,
            Err(_) if stopped() => break,
            Err(e) => {
                failed += 1;
                eprintln!("  [失败] {}  {e:#}", job.video.display());
            }
        }
    }
    let label = if preview { "待封装" } else { "已封装" };
    println!("\n{label} {done}（含警告 {warnings}）  跳过 {skipped}  失败 {failed}");
    if stopped() {
        eprintln!("已中止，完成的文件已保留。");
        Ok(ExitCode::from(130))
    } else if failed > 0 {
        Ok(ExitCode::FAILURE)
    } else {
        Ok(ExitCode::SUCCESS)
    }
}

fn main() -> ExitCode {
    run().unwrap_or_else(|e| {
        eprintln!("[错误] {e:#}");
        ExitCode::from(2)
    })
}
