#!/bin/bash
# The overview's pictures of Checker Bay's other screens, four at a time: tools/screens.sh
cd "$(dirname "$0")/.." || exit 1
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
one() { IFS=: read -r k look view wait <<<"$1"; node tools/shot.mjs "32-checker-bay.html?screen=$k&$look" "$2/$k" --hash "$view" --steps "wait:$wait shot:s" | grep -vx 'errors: 0' | sed "s/^/$k: /"; magick "$2/$k/s.png" -resize 1100x -quality 84 "thumbs/32-checker-bay-screen-$k.webp"; }
export -f one
printf '%s\n' grid:day:home:3000 search:evening:home:3000 options:day:home:2600 delete:evening:home:2600 pause:day:details:3600 slots:evening:details:3600 restart:day:details:3600 settings:evening:home:3000 display:day:home:3000 controls:evening:home:3000 setup:day:home:3000 cores:evening:home:4200 empty:day:home:3000 missing:evening:details:4200 | xargs -P 4 -I{} bash -c 'one "$1" "$2"' _ {} "$tmp"
