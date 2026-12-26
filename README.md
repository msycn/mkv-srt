# mkv-zh 1.0.0

给一季剧集批量内封简体中文字幕。Linux x86_64 可直接运行，Rust 静态编译版只需系统中装有 MKVToolNix 的 `mkvmerge`。程序按文件名排序，一次处理一集，只读写指定目录当前层。

## 在 Ubuntu 上运行

[Linux AMD64 安装包](https://raw.githubusercontent.com/msycn/mkv-zh/main/dist/mkv-zh-linux-amd64.tar.gz) · [SHA256 校验文件](https://raw.githubusercontent.com/msycn/mkv-zh/main/dist/mkv-zh-linux-amd64.tar.gz.sha256)

在 Ubuntu 的终端中运行下列命令。最后一步按提示输入剧集目录，仅预览匹配结果，不写入媒体文件。

```bash
sudo apt update
sudo apt install -y mkvtoolnix wget
workdir="$(mktemp -d)" &&
cd "$workdir" &&
base="https://raw.githubusercontent.com/msycn/mkv-zh/main/dist" &&
wget "$base/mkv-zh-linux-amd64.tar.gz" "$base/mkv-zh-linux-amd64.tar.gz.sha256" &&
sha256sum -c mkv-zh-linux-amd64.tar.gz.sha256 &&
tar -xzf mkv-zh-linux-amd64.tar.gz &&
cd mkv-zh-linux-amd64 &&
./mkv-zh --dry-run
```

正式封装时可运行 `./mkv-zh` 后按提示输入目录，也可以将路径作为参数传入。

```bash
./mkv-zh "/srv/media/TV/Example/S01"
```

用 `./mkv-zh --help` 查看选项。运行程序的用户需要有权读取源文件并在该目录写入，无需用 root 身份封装。

## 文件匹配

| 用途 | 同一目录中的文件名 |
| --- | --- |
| 原片 | `Example.S01E01.1080p.h265.mkv` |
| 字幕 | `Example.S01E01.1080p.h265.zh-CN.srt` |
| 成品 | `Example.S01E01.1080p.h265.New.mkv` |

- 仅替换末尾的 MKV 扩展名，字幕后缀严格匹配 `.zh-CN.srt`。推荐 UTF-8，可带 BOM。旧式 GBK、GB18030 字幕请先另存为 UTF-8。
- 原视频和外挂字幕均保留。新文件将保留原有音视频、字幕、附件和章节。音视频只重新封装，不重新编码。若本机 MKVToolNix 支持，程序还会关闭 HEVC 参数集重排。
- 仅在成品中取消旧字幕的默认标记，原有强制标记保留。新增 SRT 是唯一默认字幕，启用且非强制。轨道名称为 **官方中文**，IETF 语言代码为 **zh-CN**。仅读旧版语言字段的工具可能显示 `chi`。播放器的个人语言偏好仍可能影响自动选择。
- 跳过已生成的 `.New.mkv`、有同名目标的原片和缺失匹配字幕的原片。若要重新处理一集，先自行移走该集的旧成品。保留原片和成品时，媒体库可能显示两个版本。
- 请预留接近所有待处理原片总大小的可用空间。程序先写同目录的隐藏临时文件，检查轨道、字幕名称、语言、默认标记以及源文件大小和修改时间，验证通过后才以不覆盖的方式保存成品。挂载盘需要支持禁止覆盖的重命名或相应硬链接操作。
- 失败时清理本次临时文件，继续下一集。按 Ctrl+C 中止后保留已完成的集数。断电或强制终止进程可能留下 `.mkv-zh-*.part` 文件。
- 预览仅检查文件名和文件属性。正式封装时才检查字幕格式和轨道信息。若 mkvmerge 返回警告且成品通过校验，程序会保留成品并提示复核。请先抽查播放效果和字幕时间轴。

## 核查与构建

在解压目录运行 `sha256sum -c SHA256SUMS` 检查包内文件。用 `mkvmerge -J` 可以查看成品中的 `properties.language_ietf`、`track_name`、`default_track` 和 `forced_track` 字段。

预编译程序无需安装 Rust。自行编译时，使用近期稳定版 Rust 和 Cargo，在含有 `Cargo.toml` 的目录运行 `cargo build --locked --release`，产物位于 `target/release/mkv-zh`。

若要运行随附的端到端测试，需要 Bash、带 libx265 的 FFmpeg、jq 和 mkvmerge。执行 `bash tests/smoke.sh` 测试随包程序，或执行 `bash tests/smoke.sh ./target/release/mkv-zh` 测试本地编译版。测试只在新建的临时目录内生成短样片及字幕。

| 退出码 | 含义 |
| --- | --- |
| 0 | 处理完毕，可能含跳过项或有警告的成品 |
| 1 | 至少一集失败 |
| 2 | 参数、目录或运行环境异常 |
| 130 | 收到中断信号 |

## 许可证

本项目采用 [GNU GPL v3](LICENSE)。安装包中附有 Rust 运行库与第三方依赖的许可声明。
