#!/bin/sh
# Capture marked times and check PNGs and behavior separately. macOS tools only.
set -eu
export LC_ALL=C
fail() { echo "$*" >&2; exit 2; }
usage() { fail "Usage: ./observe.sh capture DIR [FILE.scene ...] | compare BEFORE AFTER"; }
[ $# -ge 2 ] || usage
case "$1" in
capture)
    dir=$2
    shift 2
    if [ $# -eq 0 ]; then set -- scenes/*.scene; fi
    cargo build --release --locked --offline --bin igarape
    bin=${CARGO_TARGET_DIR:-target}/release/igarape
    mkdir "$dir" || fail "出力には新しいフォルダ名を指定してください"
    for scene do
        name=$(basename "$scene" .scene)
        case "$name" in ''|*[!a-zA-Z0-9_-]*) fail "シーン名には英数字、-、_ を使用してください" ;; esac
        [ ! -e "$dir/$name.scene" ] || fail "重複したシーン名です"
        cp "$scene" "$dir/$name.scene"
        times=$(awk '{ sub(/#.*/, "") } $2=="mark" && !seen[$1]++ {print $1}' "$dir/$name.scene")
        [ -n "$times" ] || fail "$scene に撮影時刻 (mark) がありません"
        for t in $times; do
            case "$t" in *[!0-9.]*) fail "撮影時刻には秒を小数で指定してください" ;; esac
            echo "$name  $t s"
            "$bin" --replay "$dir/$name.scene" --time "$t" \
                --snapshot "$dir/$name-$t.png" --trace "$dir/$name-$t.csv"
        done
    done
    ;;
compare)
    [ $# -eq 3 ] || usage
    before=$2
    after=$3
    [ -d "$before" ] && [ -d "$after" ] || usage
    # Only include known, safe file names from the two capture directories.
    for folder in "$before" "$after"; do
        for file in "$folder"/*.png "$folder"/*.csv; do
            id=${file##*/}
            case "$id" in *[!a-zA-Z0-9_.-]*) fail "比較対象のファイル名を確認してください" ;; esac
            [ -f "$before/$id" ] && [ -f "$after/$id" ] || fail "比較対象が揃っていません $id"
        done
    done
    result=0
    report=$after/comparison.html
    cat > "$report" <<'HTML'
<!doctype html><html lang="ja"><meta charset="UTF-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>Igarapé | 定点観察</title>
<style>
body{background:#101e20;color:#ebf4ec;font:16px system-ui;margin:4vw auto;width:min(94%,1040px)}
h1{font-size:1.7rem} h2{font-size:1.15rem;margin:0 0 .6rem}
p,small{color:#afc5be} article{margin:2rem 0 3.5rem}
section{position:relative}img{display:block;width:100%;border-radius:6px}
img+img{position:absolute;inset:0;clip-path:inset(0 50% 0 0)}
label{display:flex;align-items:center;gap:1rem;margin-top:.8rem}
input{flex:1;accent-color:#81ddba} b{color:#ffd37a} a{color:#9de6ca}
</style>
<h1>Igarapé　定点観察</h1>
<p>同じ場面の画像と行動記録を別々に照合しました。画像に差がある場合はスライダーで比較できます。</p>
HTML
    # The validated names contain no spaces. Sort by scene and numeric time.
    for id in $(for image in "$after"/*.png; do
        echo "${image##*/}"
    done | awk -F- '{print substr($0,1,length($0)-length($NF)), $NF+0, $0}' | sort -k1,1 -k2,2n | awk '{print $3}'); do
        image=$after/$id
        stem=${id%.png}
        [ -f "$before/$stem.csv" ] && [ -f "$after/$stem.csv" ] || fail "行動記録がありません $stem"
        pixels=一致
        events=一致
        if ! cmp -s "$before/$id" "$image"; then pixels=差分あり; result=1; fi
        if ! cmp -s "$before/$stem.csv" "$after/$stem.csv"; then
            events=差分あり
            result=1
            diff -u "$before/$stem.csv" "$after/$stem.csv" > "$after/$stem.diff" || [ $? -eq 1 ]
        fi
        echo "$stem  PNG $pixels  CSV $events"
        {
            echo "<article><h2>$stem s</h2><p>画像 $pixels　行動 $events"
            if [ "$events" != 一致 ]; then echo "<a href='$stem.diff'>行動の差分</a>"; fi
            echo "</p><section><img alt='変更後' src='$id'>"
            if [ "$pixels" != 一致 ]; then
                printf "<img alt='変更前' src='data:image/png;base64,"
                base64 < "$before/$id" | tr -d '\n'
                echo "'></section><label>変更前<input aria-label='比較境界' type=range oninput=\"this.parentNode.previousElementSibling.lastElementChild.style.clipPath='inset(0 '+(100-this.value)+'% 0 0)'\">変更後</label>"
            else
                echo "</section>"
            fi
            echo "</article>"
        } >> "$report"
    done
    echo "$report"
    exit "$result"
    ;;
*) usage ;;
esac
