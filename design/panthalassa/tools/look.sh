#!/bin/bash
# One contact sheet of a prototype's main moments: tools/look.sh 32-checker-bay [WxH]. Prints page errors, frame rate and the sheet's path.
cd "$(dirname "$0")/.." || exit 1
f=$1; size=${2:-1920x1080}; out=${LOOK_DIR:-/tmp/px-look}/$f-$size; mkdir -p "$out"
node tools/shot.mjs "$f.html" "$out" --size "$size" --steps "wait:1100 shot:1 wait:4600 shot:2 fps right right wait:1500 shot:3 down wait:1700 shot:4 r1 wait:2600 right right wait:1500 shot:5 a wait:1800 shot:6 b wait:900 l1 wait:2200 a wait:2600 shot:7 a wait:500 shot:8"
magick montage "$out"/{1,2,3,4,5,6,7,8}.png -tile 2x4 -geometry 960x+4+4 -quality 88 "$out/sheet.jpg"
echo "1 intro, 2 home, 3 moved right, 4 next Shelf | 5 systems, 6 system opened, 7 details, 8 Play pressed: $out/sheet.jpg"
