#!/usr/bin/env bash
# Takes the README's pictures into docs/pictures/, from the invented Games of scripts/sample-library.py.
# Needs ImageMagick. Run it after a change to a screen the README shows:
#
#   cargo build --release && scripts/readme-pictures.sh
set -euo pipefail
repo=$(cd "$(dirname "$0")/.." && pwd)
bin=$repo/target/release/panthalassa
out=$repo/docs/pictures
root=$(mktemp -d)
trap 'rm -r "$root"' EXIT
mkdir -p "$out"

# picture <name> <day|evening> <actions>: every picture has a library of its own, as a press can change it.
# The library lies in a home folder of its own, and the clock shows a time that fits the light.
picture() {
    local name=$1 light=$2 actions=$3 lib=$root/$1/Games hour=10
    [ "$light" = day ] || hour=21
    "$repo/scripts/sample-library.py" "$lib" "$bin" > /dev/null
    mv "$lib/games/"* "$lib/"
    printf 'games_root = "%s"\n' "$lib" > "$lib/config.toml"
    truncate -s 1100M "$lib/gc/"*.iso
    python3 - "$lib/data/library.db" "$light" <<'PY'
import sqlite3, sys
with sqlite3.connect(sys.argv[1]) as db:
    db.execute("INSERT OR REPLACE INTO settings VALUES ('daylight', ?)", (sys.argv[2],))
PY
    HOME=$root/$name TZ=Local$((10#$(date -u +%H) - hour)) "$bin" --config "$lib/config.toml" --data-dir "$lib/data" --screenshot "$root/$name.bmp" \
        --actions "$actions" --artwork > "$root/$name.log" 2>&1 || { cat "$root/$name.log"; return 1; }
    magick "$root/$name.bmp" -resize 1280x -quality 88 "$out/$name.webp"
}

picture home day "right,right"
picture systems evening "nexttab,right,right,right"
picture details day "confirm"
picture grid evening "down,down,sort,right,right,down"
