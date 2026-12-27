# mkv-srt · v1.3.0

Linux 命令行工具 `srt` 使用 MKVToolNix 将同名多语言 SRT 和简体 ASS 封装到 MKV，保留原有轨道，音视频不重新编码。

[下载 v1.3.0](https://github.com/msycn/mkv-srt/releases/tag/v1.3.0) · [更新日志](CHANGELOG.md) · [旧版 v1.1.0 教程](https://github.com/msycn/mkv-srt/blob/949cd0d/README.md)

> **从 v1.1.0 升级请注意**：现在会递归扫描子目录。覆盖原片和删除每份字幕都要单独确认，默认保留。先备份，再用 `--dry-run` 检查范围。

## v1.3.0 · 年份目录统计与 GB2312 字幕

- 影片所在目录 `Film.(2001)` 对应同级输出目录 `Film.2001`。只去掉四位年份的英文括号，原目录和原件保留。无匹配字幕或目标已存在时跳过。
- 结尾列出源目录和输出目录，按源目录去重，并分别统计目录数、影片数和成功内封的 GB2312 字幕数。预览只统计计划，不读取编码。
- 对匹配的 SRT 和 ASS，优先保留有效 UTF-8 及带 BOM 的 UTF-16/32。其他文件尝试用 `iconv` 严格按 GB2312 转成临时 UTF-8 副本，转换失败则跳过该影片并报错。未标明编码时可能误判，请先抽查。Ubuntu 的 iconv 由 libc-bin 提供。
- 不改写外挂字幕。无括号目录仍逐项确认覆盖和删除，默认保留。

## Linux AMD64 下载安装

在空目录执行以下命令。请从 Releases 下载，仓库 dist 目录仅存放历史版本。

```bash
sudo apt install -y mkvtoolnix libc-bin wget &&
url=https://github.com/msycn/mkv-srt/releases/download/v1.3.0 &&
pkg=mkv-srt-v1.3.0-linux-amd64.tar.gz &&
wget "$url/$pkg" "$url/$pkg.sha256" &&
sha256sum -c "$pkg.sha256" &&
tar -xzf "$pkg" &&
cd mkv-srt-linux-amd64 &&
sha256sum -c SHA256SUMS &&
sudo install -m 755 srt /usr/local/bin/srt &&
/usr/local/bin/srt --version
```

## 第一步，预览

```bash
srt --dry-run "/srv/media/Movie"
```

检查每项的“另存”“替换”“跳过”和字幕清单。预览只读取目录及文件属性，不生成文件、不删除文件，也不检测能否实际封装。目录使用英文直引号。路径中有英文撇号时请用双引号。

## 第二步，正式执行

```bash
srt "/srv/media/Movie"
```

也可运行 srt，按提示输入路径。程序先扫描当前层与所有子目录，再逐个处理普通文件，不跟随目录内的符号链接。首次扫描遇到无法读取的目录会中止。电影文件所在的直接父目录决定输出规则。

| 影片目录 | 结果 |
| --- | --- |
| Movie/2000s/Example.(2001) | 在 Movie/2000s/Example.2001 下生成原文件名的 MKV。原目录的 MKV、SRT 和其他文件不动。 |
| Movie/2000s/Example.2001 | 在原目录内先写临时文件，校验通过后保存为同名 .New.mkv，经确认后重命名替换原片，最后逐项确认删除本次成功内封的字幕。 |
| 只含非年份括号的目录 | 跳过，避免误改片名。 |

只去掉四位数字年份两侧的英文括号。不搬移海报、NFO 或其他文件。目标文件已存在时不覆盖，已有 .New.mkv 不作为输入。无匹配字幕时跳过，不生成新目录。需要预留成品所占空间。

## 匹配和排序

例如 Example.2001.1080p.h265.mkv 对应 Example.2001.1080p.h265.zh-CN.srt 或 Example.2001.1080p.h265.srt。仅匹配同目录、完整同名的字幕。无语言后缀的字幕标记为 und。建议用 UTF-8。

新增字幕整体插在原字幕之前。依次优先 zh-CN 官方简体、zh-TW 官方繁体、zh-HK 官方粤语，其余按语言代码排序，第一条是唯一默认字幕。原片内已有字幕仍保留，取消默认标记，保留强制标记。音视频不重新编码。

## 异常处理

- 不直接按通配符删除文件。无关字幕、不识别的后缀以及未参与封装的文件不清理。
- 封装报错、出现警告、检测到源文件变化或轨道校验失败时，不执行原片替换。检查是轨道与文件属性校验，不是逐帧内容验证。
- 本地 Linux 文件系统通常支持同目录原子替换。挂载盘需要支持安全重命名和目录同步，实际持久性由文件系统决定。替换和清理字幕是两个步骤。若提示替换后清理失败，请先核查成品和剩余字幕，避免直接重复运行造成重复轨道。
- 新文件由运行程序的用户创建，不保证继承原文件所有者、时间戳和扩展属性。确认媒体服务器具备读取权限。
- 测试可运行 bash tests/smoke.sh target/release/srt，依赖 jq、带 libx265 的 FFmpeg 和 MKVToolNix。测试在独立临时目录执行。源码编译使用 cargo build --locked --release。

## 删除确认

仅在交互终端中输入小写 y 或 yes 并回车才同意当前一项。直接回车、大写、其他输入、输入结束或重定向输入或标准错误均默认保留。拒绝替换时保留原片、所有字幕和 .New.mkv，再运行会跳过已有成品。确认替换后每份字幕单独询问，拒绝删除字幕不会撤销已经确认的替换。保留字幕后再次运行可能重复内封。程序自己创建的 .part 临时文件失败时自动清理。测试脚本还需 Python pexpect、ffmpeg 和 jq。
## 准备同名字幕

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

其他语言按语言代码升序排列，标签采用本机 mkvmerge 语言表中的英文名。可运行 `mkvmerge --list-languages` 查看支持的语言。除简体中文外，每种语言只保留一份同名外挂字幕。


## 简体中文字幕

同名文件的以下后缀均标记为 `zh-CN`、官方简体。忽略大小写，按下列顺序优先，第一条为唯一默认字幕。多份同时存在时全部内封。

1. `.zh-CN.srt`
2. `.zh-CN.ass`
3. `.chs.srt`
4. `.zho.srt`
5. `.chs.ass`
6. `.zho.ass`

ASS 保留原格式和样式，不自动附加外部字体。其他 ASS 后缀暂不处理。每份已封装的字幕在删除前仍需单独确认。
