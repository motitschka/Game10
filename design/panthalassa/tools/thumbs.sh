#!/bin/bash
# Renders the gallery's pictures: tools/thumbs.sh [design ...], default all, three at a time.
cd "$(dirname "$0")/.." || exit 1
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
one() {
    f=$1; tmp=$2
    node tools/shot.mjs "$f.html" "$tmp/$f" --steps "wait:5200 shot:home r1 wait:2600 right right right wait:1600 shot:systems l1 wait:2200 a wait:2600 shot:details" | sed "s/^/$f: /"
    for v in home systems details; do magick "$tmp/$f/$v.png" -resize 1100x -quality 84 "thumbs/$f-$v.webp"; done
}
export -f one
[ $# -gt 0 ] || set -- $(ls [0-9][0-9]-*.html | sed 's/\.html//')
printf '%s\n' "$@" | xargs -P 3 -I{} bash -c 'one "$1" "$2"' _ {} "$tmp"
