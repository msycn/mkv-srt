# mkv-srt

用一条 `srt` 命令把同名多语言 SRT 字幕批量封装进 MKV。字幕可切换、可关闭，视频和音频不重新编码。程序使用 Rust 编写，调用 MKVToolNix 的 `mkvmerge`。

[下载正式版 v1.1.0](https://github.com/msycn/mkv-srt/releases/tag/v1.1.0) · [更新日志](CHANGELOG.md) · [电影目录递归教程](#movie)

## 先确认版本

运行 `srt --version`。两个版本的命令相同，处理原文件的方式不同。

| 版本 | 扫描范围 | 成品与原文件 |
| --- | --- | --- |
| v1.1.0 正式版 | 指定目录当前层 | 生成 `.New.mkv`，保留原片和外挂字幕 |
| v1.2.2 电影递归版（尚未在 GitHub 发布） | 指定目录及所有子目录 | 按年份括号另存，或替换原片并删除已内封的字幕 |

> **以下下载命令安装 v1.1.0。** 已有递归版的用户请直接跳到[电影目录教程](#movie)，避免覆盖现有程序。

## 1. 下载安装

适用于 Ubuntu / Debian 的 Linux AMD64 服务器。预编译版不需要安装 Rust。下面的命令在独立临时目录中下载并校验安装包，随后安装到 `/usr/local/bin/srt`。若该位置已有同名程序，会覆盖它。

```bash
(
  set -e
  sudo apt update
  sudo apt install -y mkvtoolnix wget
  workdir="$(mktemp -d)"
  cd "$workdir"
  base="https://github.com/msycn/mkv-srt/releases/download/v1.1.0"
  wget "$base/mkv-srt-linux-amd64.tar.gz" "$base/mkv-srt-linux-amd64.tar.gz.sha256"
  sha256sum -c mkv-srt-linux-amd64.tar.gz.sha256
  tar -xzf mkv-srt-linux-amd64.tar.gz
  sudo install -m 755 mkv-srt-linux-amd64/srt /usr/local/bin/srt
  /usr/local/bin/srt --version
)
```

看到 `srt 1.1.0` 即表示安装成功。

## 2. 准备同名字幕

将视频和字幕放在同一目录。只替换文件名最后的 `.mkv`，完整保留集号、分辨率、编码等字段。建议将字幕保存为 UTF-8。

以 `Example.S01E01.1080p.h265.mkv` 为例，下表按实际新增字幕顺序排列。

| 字幕文件 | 语言代码 | 播放器中的轨道名称 |
| --- | --- | --- |
| `Example.S01E01.1080p.h265.zh-CN.srt` | zh-CN | 官方简体 |
| `Example.S01E01.1080p.h265.zh-TW.srt` | zh-TW | 官方繁体 |
| `Example.S01E01.1080p.h265.zh-HK.srt` | zh-HK | 官方粤语 |
| `Example.S01E01.1080p.h265.en.srt` | en | English |
| `Example.S01E01.1080p.h265.fr.srt` | fr | French |
| `Example.S01E01.1080p.h265.ja.srt` | ja | Japanese |

其他语言按语言代码升序排列，标签采用本机 mkvmerge 语言表中的英文名。可运行 `mkvmerge --list-languages` 查看支持的语言。每种语言只保留一份同名外挂字幕。

## 3. 预览，再封装

```bash
srt --dry-run
```

按提示粘贴季目录路径并回车。预览只列出匹配结果，不生成视频。检查带有 `[默认]` 的字幕。确认后运行 `srt`，再次输入同一目录。也可以直接传入目录，例如下面的季目录。

```bash
srt "/srv/media/TV/Example/S01"
```

只处理当前目录，不递归。输出为同目录的 `Example.S01E01.1080p.h265.New.mkv`。只重新封装，不重新编码，需为新文件预留接近原片总大小的空间。

## 4. 检查默认字幕

| 找到的外挂字幕 | 默认字幕 |
| --- | --- |
| zh-CN、zh-TW、en | 官方简体 |
| zh-TW、zh-HK、en | 官方繁体 |
| zh-HK、en | 官方粤语 |
| en、fr | English |
| 只有 ja | Japanese |
| 没有匹配的字幕 | 跳过该集，不生成新文件 |

例如原片有视频、两条音轨和英文字幕，新增繁体和粤语后，顺序为视频、音轨 1、音轨 2、官方繁体（默认）、官方粤语、原英文字幕。这里的第一位指字幕列表首位，完整文件的轨道 ID 取决于前面的音视频轨道数。

## 5. 常用命令

| 命令 | 用途 |
| --- | --- |
| `srt --version` | 查看运行中的版本 |
| `srt --help` | 查看参数 |
| `srt --dry-run "/srv/media/TV/Example/S01"` | 预览匹配、字幕名称和默认标记，不写入文件 |
| `srt "/srv/media/TV/Example/S01"` | 正式封装 |
| `srt` | 等待输入目录，粘贴路径后按回车 |

<a id="movie"></a>

## 6. 电影目录递归教程 · 仅 v1.2.2

> **正式执行会替换无括号目录中的原片，并删除已内封的同名字幕。** 请先备份，暂停下载和文件整理任务，在一部电影的副本上试运行。网络盘或云盘还需支持安全重命名和目录同步。

如果手上已有递归版安装包，在压缩包所在目录执行以下命令。

```bash
sudo apt install -y mkvtoolnix
tar -xzf mkv-srt-v1.2.2-linux-amd64.tar.gz &&
cd mkv-srt-linux-amd64 &&
sha256sum -c SHA256SUMS &&
sudo install -m 755 srt /usr/local/bin/srt &&
/usr/local/bin/srt --version
```

以 `/srv/media/Movie` 为例。将命令里的目录换成本机电影库路径。先检查预览中的“另存”“替换”“跳过”和将删除的字幕清单。

```bash
srt --dry-run "/srv/media/Movie"
```

确认范围正确后，再单独执行正式命令。

```bash
srt "/srv/media/Movie"
```

程序先扫描目录树，再按文件路径依次封装。决定输出位置的是 MKV 的直接父目录。以同一部影片的两种目录命名为例，以下路径均相对于电影库根目录。

**情况 A · 年份带括号，另存到同级目录**

- 输入为 `2000s/Example.(2001)/Example.2001.1080p.mkv`。
- 输出为 `2000s/Example.2001/Example.2001.1080p.mkv`。
- 只去掉四位数字年份两侧的英文括号。源目录中的视频、字幕和其他文件全部保留。目标已存在则跳过。

**情况 B · 目录名无括号，原位替换**

- 输入为 `2000s/Example.2001/Example.2001.1080p.mkv`。
- 封装并校验后，同目录中生成 `Example.2001.1080p.New.mkv`。
- 通过重命名替换原片，最终仍叫 `Example.2001.1080p.mkv`。最后才删除本次成功内封的 SRT，其他字幕不动。

递归版也匹配无语言后缀的同名字幕，例如 `Example.2001.1080p.srt`，语言记为 `und`。没有匹配字幕、已有目标文件、只含非年份括号的目录会跳过。不会跟随扫描期间遇到的符号链接，也不会移动海报或 NFO。

出现封装警告、轨道校验失败或检测到源文件变化时，程序不替换原片。若替换成功后提示字幕未完全清理，请先核查成品，避免重复内封。新文件由运行命令的用户创建，请确保媒体服务器有读取权限。

## 7. 常见问题

- **已存在成品**。程序会跳过已有的 `.New.mkv`。升级后想重新封装，请先把旧成品移出目录，再处理原片。
- **正式版找不到字幕**。检查字幕文件名前缀、语言代码和所在目录。缺少语言后缀的 `Example.srt` 不会自动匹配。
- **字幕编码错误**。将 GBK 或 GB18030 文件另存为 UTF-8 后重试。
- **播放器未选中默认字幕**。先检查播放的是新文件，再检查播放器记忆的轨道、首选语言及强制字幕设置。

- **目录带空格或英文撇号**。使用英文双引号包住完整路径，如 `srt "/srv/media/Movie/Director's Cut.2001"`。
- **预览成功但封装失败**。预览不检测媒体内容。请检查目录权限、可用空间、字幕编码和 mkvmerge 的错误提示。

| 退出码 | 含义 |
| --- | --- |
| 0 | 已处理完毕，仍需查看跳过项和警告 |
| 1 | 至少一个文件处理失败 |
| 2 | 参数、目录或运行环境异常 |
| 130 | 处理中收到中断信号 |

## 8. 从 v1.0 升级

- 仓库由 `msycn/mkv-zh` 更名为 [msycn/mkv-srt](https://github.com/msycn/mkv-srt)，命令由 `mkv-zh` 改为 `srt`。安装新命令不会删除旧命令。
- 从仅识别 `.zh-CN.srt` 扩展到一次封装多个语言版本。简体标签从“官方中文”改为“官方简体”。
- 所有新增字幕一起插入第一条原字幕之前。原片没有字幕时，新增字幕追加到末尾。视频、音频及原字幕之间的相对顺序不变。
- 仅在输出文件中取消原字幕的默认标记，保留原有强制标记。封装完成后核对语言、名称、顺序和默认标记。
- 之前主分支的构建显示过 1.2.0 和 1.2.1。v1.1.0 发布时的正式版本统一为 **1.1.0**，包含上述功能。若已安装这些构建，可按第 1 节的命令手动切换至正式版。

## 9. 构建和测试

运行 `cargo build --release --locked` 后，程序位于 `target/release/srt`。安装带 libx265 的 FFmpeg、jq 和 mkvtoolnix 后运行 `bash tests/smoke.sh ./target/release/srt`。预编译包内用 `bash tests/smoke.sh` 测试。

[GPL v3](LICENSE)
