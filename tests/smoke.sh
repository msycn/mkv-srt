#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
bin="$(realpath "${1:-./srt}")"
prompt="$PWD/tests/confirm.py"
work="$(mktemp -d)"
trap 'rm -rf -- "$work"' EXIT
cd "$work"
export LC_ALL=C.UTF-8
h="Harry.Potter.and.the.Philosopher's.Stone"
m="The.Matrix.Revolutions.2003"
a="Movie/2000s/$h.(2001)/$h.2001.1080p.h265"
b="Movie/2000s/$h.2001/$h.2001.1080p.h265"
c="Movie/2000s/$m/$m.1080p.h265"
mkdir -p "$(dirname "$a")" "$(dirname "$c")" Movie/2026/Nested/Extra Movie/empty Movie/blocked external
printf '1\n00:00:00,125 --> 00:00:00,875\n中文字幕测试\n\n' > zh.srt
ffmpeg -nostdin -v error -f lavfi -i testsrc2=size=160x96:rate=24:duration=1 -f lavfi -i anullsrc=d=1 -i zh.srt -map 0:v -map 1:a -map 2:s -c:v libx265 -x265-params pools=none:frame-threads=1:log-level=error -c:a aac -c:s srt -disposition:s:0 default+forced orig.mkv
for v in "$a" "$c" Movie/empty/None Movie/blocked/B external/X Movie/2026/Nested/Extra/Plain; do cp orig.mkv "$v.mkv"; done
cp zh.srt "$a.zh-CN.srt"
for lang in en zh-HK zh-TW; do cp zh.srt "$c.$lang.srt"; done
cp zh.srt "$(dirname "$c")/different.srt"
cp zh.srt Movie/2026/Nested/Extra/Plain.srt
cp zh.srt Movie/blocked/B.en.srt
cp zh.srt external/X.en.srt
ln -s ../external Movie/link
printf 'untouched' > Movie/blocked/B.New.mkv
touch Movie/folder.png
digest(){ find Movie -type f -print0 | sort -z | xargs -0 sha256sum; }
digest > before
"$bin" --dry-run Movie > preview
digest > after
cmp before after
test ! -d "$(dirname "$b")"
for reply in '' N YES Y yeah; do
    d="check-$reply"
    mkdir "$d"
    cp orig.mkv "$d/X.mkv"
    cp zh.srt "$d/X.en.srt"
    python3 "$prompt" "$bin" "$d" "$reply" > testlog
    cmp orig.mkv "$d/X.mkv"
    cmp zh.srt "$d/X.en.srt"
    test -s "$d/X.New.mkv"
done
mkdir pipe mixed
for d in pipe mixed; do
    cp orig.mkv "$d/X.mkv"
    cp zh.srt "$d/X.en.srt"
    cp zh.srt "$d/X.zh-CN.srt"
done
printf 'yes\ny\ny\n' | "$bin" pipe > testlog
cmp orig.mkv pipe/X.mkv
cmp zh.srt pipe/X.en.srt
python3 "$prompt" "$bin" mixed yes '' y > testlog
cmp zh.srt mixed/X.zh-CN.srt
test ! -e mixed/X.en.srt
python3 "$prompt" "$bin" Movie y yes y yes yes y > log || { cat log;exit 1; }
cmp orig.mkv "$a.mkv"
cmp zh.srt "$a.zh-CN.srt"
test -s "$b.mkv"
test ! -e "$c.New.mkv"
for lang in en zh-HK zh-TW; do test ! -e "$c.$lang.srt"; done
cmp zh.srt "$(dirname "$c")/different.srt"
cmp orig.mkv Movie/empty/None.mkv
cmp orig.mkv external/X.mkv
cmp orig.mkv Movie/blocked/B.mkv
test "$(cat Movie/blocked/B.New.mkv)" = untouched
test ! -e Movie/2026/Nested/Extra/Plain.srt
mkvmerge -J "$b.mkv" | jq -e '.tracks[2].properties.language_ietf=="zh-CN" and .tracks[2].properties.default_track'
mkvmerge -J "$c.mkv" | jq -e '[.tracks[]|select(.type=="subtitles")|.properties] as $s | ([$s[:3][].track_name]==["官方繁体","官方粤语","English"]) and $s[0].default_track and $s[3].forced_track and ([$s[]|select(.default_track)]|length==1)'
for f in orig.mkv "$b.mkv" "$c.mkv"; do ffmpeg -nostdin -v error -i "$f" -map 0:v -map 0:a -c copy -f streamhash -hash sha256 - > "$work/check"; if test "$f" = orig.mkv; then cp check expected; fi; cmp check expected; done
digest > before
"$bin" Movie > second
digest > after
cmp before after
cp orig.mkv Movie/bad.mkv
echo invalid > Movie/bad.en.srt
cp zh.srt Movie/bad.zh-CN.srt
if "$bin" Movie > badlog 2>&1; then exit 1; fi
cmp Movie/bad.mkv orig.mkv
cmp Movie/bad.zh-CN.srt zh.srt
test -s Movie/bad.en.srt
echo 'PASS 递归、预览、年份另存、原位替换、无语言字幕、无字幕跳过、多语言顺序、音视频流校验、符号链接、同名冲突、重复执行与损坏字幕保护'

mkdir aliases
ffmpeg -nostdin -v error -i zh.srt zh.ass
for suffix in zh-CN.srt chs.srt zho.srt zh-CN.ass zho.ass chs.ass; do
    cp orig.mkv "aliases/$suffix.mkv"
    cp "zh.${suffix##*.}" "aliases/$suffix.$suffix"
    cp zh.srt "aliases/$suffix.en.srt"
    cp "zh.${suffix##*.}" "aliases/Mixed.$suffix"
done
cp orig.mkv aliases/Mixed.mkv
cp zh.ass aliases/Mixed.en.ass
"$bin" aliases </dev/null
for suffix in zh-CN.srt chs.srt zho.srt zh-CN.ass zho.ass chs.ass; do
    codec=S_TEXT/UTF8
    if [[ $suffix == *.ass ]]; then codec=S_TEXT/ASS; fi
    mkvmerge -J "aliases/$suffix.New.mkv" | jq -e --arg codec "$codec" '.tracks[2].properties | .language_ietf=="zh-CN" and .track_name=="官方简体" and .default_track and .codec_id==$codec'
done
mkvmerge -J aliases/Mixed.New.mkv | jq -e '[.tracks[]|select(.type=="subtitles")|.properties] as $s | ($s|length)==7 and ($s[:6]|all(.language_ietf=="zh-CN" and .track_name=="官方简体")) and $s[0].default_track and $s[0].codec_id=="S_TEXT/UTF8" and ([$s[]|select(.default_track)]|length==1)'

mkdir -p 'years/Film.(2001)'
for fmt in ass srt; do
    base="years/Film.(2001)/Movie-$fmt"
    cp orig.mkv "$base.mkv"
    iconv -f UTF-8 -t GB2312 "zh.$fmt" > "$base.chs.$fmt"
done
digest_years(){ sha256sum years/Film.\(2001\)/*; }
digest_years > expected-years
"$bin" --dry-run years > plan
grep -F '年份去括号目录 1 个，涉及影片 2 部' plan
test ! -d years/Film.2001
"$bin" years > converted
grep -F '年份去括号目录 1 个，涉及影片 2 部' converted
grep -F 'GB2312 → UTF-8 已封装 2 份字幕' converted
digest_years | cmp - expected-years
for fmt in ass srt; do
    mkvextract "years/Film.2001/Movie-$fmt.mkv" tracks "2:out.$fmt" >/dev/null
    grep -F '中文字幕测试' "out.$fmt"
done
mkdir invalid
cp orig.mkv invalid/X.mkv
printf '\200' >> invalid/X.chs.srt
if "$bin" invalid > rejected 2>&1; then exit 1; fi
grep -F 'GB2312 转换失败' rejected
cmp orig.mkv invalid/X.mkv
test ! -e invalid/X.New.mkv
