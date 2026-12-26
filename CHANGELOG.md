# 1.2.3 逐文件确认

- 覆盖原片和删除每份字幕均需独立确认，默认保留。确认后再次检查文件属性。

# 1.2.2 电影目录递归版

- 递归扫描传入的根目录。预览逐项标识另存、替换或跳过。
- 影片目录名包含 (YYYY) 时，向同级去掉年份括号的目录输出原文件名，保留源文件。
- 无括号时，校验后经 .New.mkv 替换原片，再删除成功封装的外挂字幕。此行为与原先单层保留源文件的版本不同。
- 支持无语言后缀的同名 SRT，保留多语言排序和默认字幕设置。

详见 README.md。

# 更新日志与使用教程

## v1.1.0 · 多语言字幕批量封装

**新增字幕中的第一条始终是唯一默认字幕。** 有简体中文时优先简体，没有时自动选择下一种可用语言。原片、外挂字幕和原有内封字幕都保留。

### 从 v1.0 升级

- 仓库由 `msycn/mkv-zh` 更名为 [msycn/mkv-srt](https://github.com/msycn/mkv-srt)，命令由 `mkv-zh` 改为 `srt`。安装新命令不会删除旧命令。
- 从仅识别 `.zh-CN.srt` 扩展到一次封装多个语言版本。简体标签从“官方中文”改为“官方简体”。
- 所有新增字幕一起插入第一条原字幕之前。原片没有字幕时，新增字幕追加到末尾。视频、音频及原字幕之间的相对顺序不变。
- 仅在输出文件中取消原字幕的默认标记，保留原有强制标记。封装完成后核对语言、名称、顺序和默认标记。
- 之前主分支的构建显示过 1.2.0 和 1.2.1。本次正式版本统一为 **1.1.0**，包含上述功能。若已安装这些构建，请按下方命令手动更新。

### 1. 下载安装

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

### 2. 准备同名字幕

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

### 3. 预览，再封装

```bash
srt --dry-run
```

按提示粘贴季目录路径并回车。预览只列出匹配结果，不生成视频。检查带有 `[默认]` 的字幕。确认后运行 `srt`，再次输入同一目录。也可以直接传入目录，例如：

```bash
srt "/srv/media/TV/Example/S01"
```

只处理当前目录，不递归。输出为同目录的 `Example.S01E01.1080p.h265.New.mkv`。只重新封装，不重新编码，需为新文件预留接近原片总大小的空间。

### 4. 检查默认字幕

| 找到的外挂字幕 | 默认字幕 |
| --- | --- |
| zh-CN、zh-TW、en | 官方简体 |
| zh-TW、zh-HK、en | 官方繁体 |
| zh-HK、en | 官方粤语 |
| en、fr | English |
| 只有 ja | Japanese |
| 没有匹配的字幕 | 跳过该集，不生成新文件 |

例如原片有视频、两条音轨和英文字幕，新增繁体和粤语后，顺序为视频、音轨 1、音轨 2、官方繁体（默认）、官方粤语、原英文字幕。这里的第一位指字幕列表首位，完整文件的轨道 ID 取决于前面的音视频轨道数。

### 常见问题

- **已存在成品**。程序会跳过已有的 `.New.mkv`。升级后想重新封装，请先把旧成品移出目录，再处理原片。
- **找不到字幕**。检查字幕文件名前缀、语言代码和所在目录。缺少语言后缀的 `Example.srt` 不会自动匹配。
- **字幕编码错误**。将 GBK 或 GB18030 文件另存为 UTF-8 后重试。
- **播放器未选中默认字幕**。先检查播放的是新文件，再检查播放器记忆的轨道、首选语言及强制字幕设置。

## v1.0 · 初始版本

使用 `mkv-zh` 批量封装同名简体中文字幕，支持预览、跳过已有成品和保留原片。

