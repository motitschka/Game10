#!/usr/bin/env python3
"""The app icon from the prototype's own shark: a screenshot of it on magenta (4 px per pixel) becomes a small pixel SVG.
The screenshot: a copy of the page with the sky magenta and everything but the shark left out, at 1920x1080.
Usage: icon.py <screenshot.png> <out.svg>"""
import subprocess, sys
src, out = sys.argv[1:3]
N = 104  # pixels along the icon
raw = lambda *a: subprocess.run(['magick', *a], check=True, capture_output=True).stdout
size = raw(src, '-sample', '25%', '-fuzz', '3%', '-transparent', '#ff00ff', '-trim', '+repage', '+dither', '-colors', '80', '-write', 'mpr:a', '-format', '%w %h', 'info:').split()
w, h = map(int, size)
px = raw(src, '-sample', '25%', '-fuzz', '3%', '-transparent', '#ff00ff', '-trim', '+repage', '+dither', '-colors', '80', '-depth', '8', 'rgba:-')
grid = [[None] * N for _ in range(N)]
top, edge = 9, 3
def tile(x, y):  # a square with stepped corners
    a, b = min(x, N - 1 - x) - edge, min(y - top, N - 1 - edge - y)
    if a < 0 or b < 0: return None
    if a + b < 12: return None
    ink = a < 3 or b < 3 or a + b < 16
    if ink: return '#0b2350'
    if y > 76: return '#fff48f' if ((x - 52) * 60 // (y - 40) + 600) // 13 % 2 ^ (y > 86) else '#9fe04a'
    return '#ffffff' if (x - 24) ** 2 + (y - 74) ** 2 < 150 or (x - 88) ** 2 + (y - 72) ** 2 < 190 or y > 74 else '#5cc0ff' if y > 48 else '#2a9dff'
for y in range(N):
    for x in range(N): grid[y][x] = tile(x, y)
xs = [x for y in range(60) for x in range(w) if px[(y * w + x) * 4 + 3] > 128 and y > 25]  # centre on the head
ox = N // 2 - (sum(xs) // len(xs))
for y in range(h):
    for x in range(w):
        i = (y * w + x) * 4; X, Y = x + ox, y + 1
        if px[i + 3] > 128 and 0 <= X < N and Y < N and (Y < 60 or tile(X, Y) not in (None, '#0b2350')): grid[Y][X] = '#%02x%02x%02x' % tuple(px[i:i + 3])
runs = {}
for y in range(N):
    x = 0
    while x < N:
        c, s = grid[y][x], x
        while x < N and grid[y][x] == c: x += 1
        if c: runs.setdefault(c, []).append(f'M{s} {y}h{x - s}v1h-{x - s}z')
open(out, 'w').write(f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {N} {N}" shape-rendering="crispEdges">' + ''.join(f'<path fill="{c}" d="{"".join(d)}"/>' for c, d in runs.items()) + '</svg>\n')
