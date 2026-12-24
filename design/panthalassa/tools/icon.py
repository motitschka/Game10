#!/usr/bin/env python3
"""Draws the app icon, the red fin that stands for every A in the app's name, as an SVG in whole pixels.
The shape is `FIN` in src/wordmark.rs.
Usage: icon.py <out.svg> [<out.svg> ...]"""
import pathlib, re, sys

N = 64  # pixels along the icon
LINE = 2  # the ink line round the fin
RED, INK = '#ee2b33', '#0b2350'


def shape():
    """The fin's corners in the icon's pixels, y down: as large as fits inside the ink line."""
    source = (pathlib.Path(__file__).resolve().parents[3] / 'src/wordmark.rs').read_text()
    corners = re.search(r'pub const FIN[^=]*= \[(.*?)\];', source, re.S)[1]
    points = [(float(x), float(y)) for x, y in re.findall(r'\(([\d.]+), ([\d.]+)\)', corners)]
    w, h = max(x for x, _ in points), max(y for _, y in points)
    size = (N - 2 * LINE) / max(w, h)
    left, bottom = (N - w * size) / 2, (N + h * size) / 2
    return [(left + x * size, bottom - y * size) for x, y in points]


def inside(points, x, y):
    crossed = False
    for (ax, ay), (bx, by) in zip(points, points[1:] + points[:1]):
        if (ay > y) != (by > y) and x < ax + (y - ay) / (by - ay) * (bx - ax):
            crossed = not crossed
    return crossed


def icon():
    fin = shape()
    red = {(x, y) for y in range(N) for x in range(N) if inside(fin, x + .5, y + .5)}
    round_ = [(dx, dy) for dy in range(-LINE, LINE + 1) for dx in range(-LINE, LINE + 1) if abs(dx) + abs(dy) <= LINE + 1]
    ink = {(x + dx, y + dy) for x, y in red for dx, dy in round_} - red
    paths = ''
    for colour, pixels in (INK, ink), (RED, red):
        d = ''
        for y in range(N):
            x = 0
            while x < N:
                start = x
                while (x, y) in pixels:
                    x += 1
                if x > start:
                    d += f'M{start} {y}h{x - start}v1h-{x - start}z'
                x += 1
        paths += f'<path fill="{colour}" d="{d}"/>'
    return f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {N} {N}" shape-rendering="crispEdges">{paths}</svg>\n'


if __name__ == '__main__':
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    svg = icon()
    for out in sys.argv[1:]:
        pathlib.Path(out).write_text(svg)
