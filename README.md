# mkv-srt

[v1.1.0 更新日志与完整教程](CHANGELOG.md) · [正式版下载](https://github.com/msycn/mkv-srt/releases/tag/v1.1.0)

用 Rust 编写的 Linux 批量封装工具。命令为 `srt`，调用 MKVToolNix 将同名多语言 SRT 添加到 MKV，保留原视频、音轨、字幕、章节和附件，无需重新编码。

## Ubuntu 安装 · Linux AMD64

```bash
sudo apt update && sudo apt install -y mkvtoolnix wget
workdir="$(mktemp -d)" &&
cd "$workdir" &&
base="https://github.com/msycn/mkv-srt/releases/download/v1.1.0" &&
wget "$base/mkv-srt-linux-amd64.tar.gz" "$base/mkv-srt-linux-amd64.tar.gz.sha256" &&
sha256sum -c mkv-srt-linux-amd64.tar.gz.sha256 &&
tar -xzf mkv-srt-linux-amd64.tar.gz &&
sudo install -m 755 mkv-srt-linux-amd64/srt /usr/local/bin/srt &&
srt --version
```

## 使用

运行 `srt` 后粘贴剧集目录，或直接传入目录。预览用 `srt --dry-run`。每次仅扫描目录当前层，按文件名顺序逐集处理。

以 `Example.S01E01.mkv` 为例，成品为同目录的 `Example.S01E01.New.mkv`。

| 匹配文件 | 语言代码 | 字幕名称 |
| --- | --- | --- |
| Example.S01E01.zh-CN.srt | zh-CN | 官方简体 |
| Example.S01E01.zh-TW.srt | zh-TW | 官方繁体 |
| Example.S01E01.zh-HK.srt | zh-HK | 官方粤语 |
| Example.S01E01.en.srt | en | English |
| Example.S01E01.ja.srt | ja | Japanese |

新增字幕按简体、繁体、粤语、其他语言代码排序，整体插入原第一条字幕之前。原片无字幕时追加到末尾。其他语言用 mkvmerge 语言表中的英文名。新增字幕的第一条始终是唯一默认字幕。没有 zh-CN 时，依次优先 zh-TW、zh-HK，再按其他语言代码升序选第一条。原字幕取消默认标记。强制标志保留。

建议使用 UTF-8 字幕。已有成品或没有匹配字幕时自动跳过。重新封装前请先移走旧成品。原文件保留，需要为新文件预留空间。

## 构建和测试

运行 `cargo build --release --locked` 后，程序位于 `target/release/srt`。安装带 libx265 的 FFmpeg、jq 和 mkvtoolnix 后运行 `bash tests/smoke.sh ./target/release/srt`。预编译包内用 `bash tests/smoke.sh` 测试。

[GPL v3](LICENSE)
