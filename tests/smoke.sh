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
grep -F '合计移除原文件 0 个' testlog
if grep -q $'\033' testlog; then exit 1; fi
cmp orig.mkv pipe/X.mkv
cmp zh.srt pipe/X.en.srt
TERM=xterm NO_COLOR=1 python3 "$prompt" "$bin" mixed yes '' y > testlog
grep -F '已替换原片 1 部  已删除字幕 1 份' testlog
if grep -q $'\033' testlog; then exit 1; fi
cmp zh.srt mixed/X.zh-CN.srt
test ! -e mixed/X.en.srt
env -u NO_COLOR TERM=xterm python3 "$prompt" "$bin" Movie y yes y yes y yes yes y > log || { cat log;exit 1; }
grep -q $'\033' log
grep -F '封装进度 100%' log
grep -F '单片耗时' log
grep -F '总耗时' log
grep -F '已替换原片 3 部  已删除字幕 5 份  合计移除原文件 8 个' log
if grep -E 'Using the output module|Using the demultiplexer|Multiplexing took|#GUI#' log; then exit 1; fi
test ! -d "$(dirname "$a")"
test ! -e "$b.zh-CN.srt"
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
grep -F 'GB2312/GB18030 → UTF-8 已封装 2 份字幕' converted
sed "s/(2001)/2001/" expected-years | sha256sum --quiet -c -
for fmt in ass srt; do
    mkvextract "years/Film.2001/Movie-$fmt.New.mkv" tracks "2:out.$fmt" >/dev/null
    grep -F '中文字幕测试' "out.$fmt"
done
mkdir invalid
cp orig.mkv invalid/X.mkv
printf '\200' >> invalid/X.chs.srt
if "$bin" invalid > rejected 2>&1; then exit 1; fi
grep -F 'GB2312 转换失败' rejected
cmp orig.mkv invalid/X.mkv
test ! -e invalid/X.New.mkv

mkdir 'Order.(2025)' 'Encoding.(2025)'
cp orig.mkv 'Order.(2025)/One.mkv'
cp orig.mkv 'Encoding.(2025)/Two.mkv'
printf '1\r\n00:00:00,500 --> 00:00:00,900\r\n后\r\n第二行\r\n\r\n2\r\n00:00:00,100 --> 00:00:00,400\r\n前\r\n' > 'Order.(2025)/One.zh-CN.srt'
cp zh.srt 'Order.(2025)/One.zh-TW.srt'
printf '1\n00:00:00,050 --> 00:00:00,850\n中文镕𠀀\n\n' | iconv -f UTF-8 -t GB18030 > 'Encoding.(2025)/Two.zh-CN.srt'
sha256sum *'.(2025)'/* > manifest
"$bin" 'Order.(2025)'
"$bin" 'Encoding.(2025)'
sed "s/(2025)/2025/" manifest | sha256sum --quiet -c -
mkvextract Order.2025/One.New.mkv tracks 2:ordered.srt 3:tw.srt >/dev/null
mkvextract Encoding.2025/Two.New.mkv tracks 2:decoded.srt >/dev/null
grep -F '中文镕𠀀' decoded.srt
grep -F '中文字幕测试' tw.srt
python3 - <<'PY'
s=open("ordered.srt",encoding="utf-8-sig").read()
assert s.index("00:00:00,100") < s.index("前") < s.index("00:00:00,500") < s.index("后") < s.index("第二行")
PY

mkdir -p 'library/A.Minecraft.Movie.(2025)' 'library/Bad.(2025)' 'library/Clash.(2001)' library/Clash.2001
cp orig.mkv 'library/A.Minecraft.Movie.(2025)/Film.mkv'
echo poster > 'library/A.Minecraft.Movie.(2025)/poster.png'
cp orig.mkv 'library/Bad.(2025)/X.mkv'
echo invalid > 'library/Bad.(2025)/X.en.srt'
cp orig.mkv 'library/Clash.(2001)/Y.mkv'
"$bin" --dry-run library > planned
test ! -d library/A.Minecraft.Movie.2025
if "$bin" library > result 2>&1; then exit 1; fi
grep -F '年份去括号目录 2 个，涉及影片 2 部' result
grep -F '目标冲突 1  改名失败 0  无匹配字幕 2' result
cmp orig.mkv library/A.Minecraft.Movie.2025/Film.mkv
test ! -d 'library/A.Minecraft.Movie.(2025)'
grep poster library/A.Minecraft.Movie.2025/poster.png
cmp orig.mkv library/Bad.2025/X.mkv
grep invalid library/Bad.2025/X.en.srt
cmp orig.mkv 'library/Clash.(2001)/Y.mkv'
test ! -e library/Clash.2001/Y.mkv
echo PASS

mkdir diagnostics fakebin
cp orig.mkv diagnostics/X.mkv
cp zh.srt diagnostics/X.zh-CN.srt
export REAL_MERGE="$(command -v mkvmerge)"
cat > fakebin/mkvmerge <<'MOCK'
#!/bin/bash
if [[ " $* " == *" --gui-mode "* ]]; then
    echo "stderr diagnostic" >&2
    if [[ $KIND == warning ]]; then
        "$REAL_MERGE" "$@" || exit 2
        echo '#GUI#warning sample warning'
        exit 1
    fi
    echo '#GUI#error sample error'
    exit 2
fi
exec "$REAL_MERGE" "$@"
MOCK
chmod +x fakebin/mkvmerge
for kind in warning error; do
    if KIND="$kind" PATH="$PWD/fakebin:$PATH" "$bin" diagnostics > capture 2>&1; then exit 1; fi
    grep -F "sample $kind" capture
    grep -F 'stderr diagnostic' capture
    grep -F '失败 1' capture
    cmp orig.mkv diagnostics/X.mkv
    cmp zh.srt diagnostics/X.zh-CN.srt
    test ! -e diagnostics/X.New.mkv
done
