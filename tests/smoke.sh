#!/bin/bash
# 只在新建的临时目录生成样片。正式使用程序不需要 FFmpeg 或 jq。
set -euo pipefail
cd "$(dirname "$0")/.."
bin="$(realpath "${1:-./srt}")"
work="$(mktemp -d)"
trap 'rm -rf -- "$work"' EXIT
cd "$work"
export LC_ALL=C.UTF-8
for tool in ffmpeg mkvmerge jq; do command -v "$tool" >/dev/null; done
title='Example.S01E01.1080p.h265'
other='剧集 第二集 [4K] $特殊字符 & `echo`'
d="$work/剧集 测试/S01"
mkdir -p "$d/子目录"
printf '1\n00:00:00,125 --> 00:00:00,875\n中文字幕测试\n\n' > zh.srt
printf '1\n00:00:00,200 --> 00:00:00,800\nExisting subtitle\n\n' > old.srt
printf 'CHAPTER01=00:00:00.000\nCHAPTER01NAME=测试章节\n' > chapters.txt
printf 'test attachment\n' > attachment.txt
ffmpeg -nostdin -v error -f lavfi -i testsrc2=size=160x96:rate=24:duration=1 \
  -f lavfi -i anullsrc=d=1 -map 0:v -map 1:a -c:v libx265 \
  -x265-params pools=none:frame-threads=1:log-level=error -c:a aac "$d/$title.mkv"
cp zh.srt "$d/$title.zh-CN.srt"
mkvmerge -q -o "$d/$other.MKV" --chapters chapters.txt \
  --attachment-mime-type text/plain --attach-file attachment.txt \
  --default-track-flag 0:1 --default-track-flag 1:1 "$d/$title.mkv" \
  --language 0:eng --track-name 0:English --default-track-flag 0:1 --forced-display-flag 0:1 old.srt \
  --language 0:zh-TW --track-name 0:繁體中文 --default-track-flag 0:1 old.srt
printf '\xef\xbb\xbf' > "$d/$other.zh-CN.srt"
cat zh.srt >> "$d/$other.zh-CN.srt"
cp "$d/$title.mkv" "$d/missing.mkv"
cp zh.srt "$d/missing.extra.invalidcode.srt"
cp "$d/$title.mkv" "$d/子目录/nested.mkv"
cp zh.srt "$d/子目录/nested.zh-CN.srt"
cp "$d/$title.mkv" "$d/existing.mkv"
cp zh.srt "$d/existing.zh-CN.srt"
printf 'do not change\n' > "$d/existing.New.mkv"
cp zh.srt "$d/existing.New.zh-CN.srt"
find "$d" -type f -print0 | sort -z | xargs -0 sha256sum > originals
"$bin" --dry-run "$d" > preview
grep -q '待封装 2' preview
test ! -e "$d/$title.New.mkv"
test ! -e "$d/$other.New.mkv"
printf '"%s"\n' "$d" | "$bin" > run.log || { cat run.log; exit 1; }
grep -q '已封装 2' run.log
sha256sum -c --quiet originals
test ! -e "$d/missing.New.mkv"
test ! -e "$d/existing.New.New.mkv"
test ! -e "$d/子目录/nested.New.mkv"
echo '通过  文件名、空格与中文、预览、交互输入、跳过、原文件保护'
for output in "$d/$title.New.mkv" "$d/$other.New.mkv"; do
    mkvmerge -J "$output" | jq -e '
      [.tracks[] | select(.type=="subtitles" and .properties.default_track)] as $default |
      ($default | length)==1 and $default[0]==.tracks[2] and .tracks[1].type=="audio" and .tracks[0].type=="video" and
      ($default[0].properties | .language_ietf=="zh-CN" and .track_name=="官方简体"
       and .enabled_track and (.forced_track | not) and .codec_id=="S_TEXT/UTF8")
    ' > /dev/null
done
mkvmerge -J "$d/$other.New.mkv" | jq -e '
  (.tracks|length)==5 and (.attachments|length)==1 and (.chapters|length)==1 and
  .tracks[0].properties.default_track and .tracks[1].properties.default_track and
  .tracks[3].properties.forced_track and .tracks[3].properties.track_name=="English" and
  .tracks[4].properties.track_name=="繁體中文"
' >/dev/null
ffmpeg -nostdin -v error -i "$d/$other.New.mkv" -map 0:s:0 -c copy -f srt - |
  grep -q '中文字幕测试'
echo '通过  新字幕内容、语言和名称，唯一默认标志，保留原字幕、章节、附件和原有强制标志'
for file in "$d/$title.mkv" "$d/$title.New.mkv"; do
    ffmpeg -nostdin -v error -i "$file" -map 0:v -map 0:a -c copy -f streamhash -hash sha256 - > "$file.streamhash"
    ffmpeg -nostdin -v error -i "$file" -map 0:v -map 0:a -f streamhash -hash sha256 - > "$file.decoded"
done
cmp "$d/$title.mkv.decoded" "$d/$title.New.mkv.decoded"
echo '通过  解码后画面与音频校验值一致'
if mkvmerge --engage list | grep 'dont_normalize_parameter_sets' >/dev/null; then
    cmp "$d/$title.mkv.streamhash" "$d/$title.New.mkv.streamhash"
    echo '通过  HEVC 和 AAC 编码数据流校验值一致'
fi
sha256sum "$d/"*.New.mkv > results
"$bin" "$d" > second.log
grep -q '已封装 0' second.log
sha256sum -c --quiet results
test ! -e "$d/$title.New.New.mkv"
cp "$d/$title.mkv" "$d/01_bad.mkv"
printf 'invalid data\n' > "$d/01_bad.zh-CN.srt"
cp "$d/$title.mkv" "$d/02_valid.mkv"
cp zh.srt "$d/02_valid.zh-CN.srt"
rc=0
"$bin" "$d" > fail.log 2>&1 || rc=$?
test "$rc" -eq 1
test ! -e "$d/01_bad.New.mkv"
test -s "$d/02_valid.New.mkv"
! compgen -G "$d/.srt-*.part" > /dev/null
echo '通过  无重复封装，损坏的字幕不影响后续集数'
mkdir languages
for name in multi single tw hk other; do cp "$d/$other.MKV" "languages/$name.mkv"; done
for code in en zh-HK zh-TW zh-CN ja fr; do cp zh.srt "languages/multi.$code.srt"; done
for name in single tw hk other; do cp zh.srt "languages/$name.en.srt"; done
cp zh.srt languages/tw.zh-TW.srt
cp zh.srt languages/tw.zh-HK.srt
cp zh.srt languages/hk.zh-HK.srt
cp zh.srt languages/other.fr.srt
"$bin" languages
mkvmerge -J languages/multi.New.mkv | jq -e '[.tracks[] | select(.type=="subtitles")| [.properties.language_ietf,.properties.track_name,.properties.default_track]] as $s | ($s[:6]==[["zh-CN","官方简体",true],["zh-TW","官方繁体",false],["zh-HK","官方粤语",false],["en","English",false],["fr","French",false],["ja","Japanese",false]]) and ($s[6][1]=="English") and ([$s[]|select(.[2])]|length==1)'
for pair in single:en tw:zh-TW hk:zh-HK other:en; do
    mkvmerge -J "languages/${pair%:*}.New.mkv" | jq -e --arg lang "${pair#*:}" '
      [.tracks[] | select(.type=="subtitles")] as $subs |
      $subs[0].properties.language_ietf==$lang and $subs[0].properties.default_track and
      ([$subs[] | select(.properties.default_track)] | length)==1'
done
