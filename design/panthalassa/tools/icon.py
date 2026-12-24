#!/usr/bin/env python3
"""Draws the app icon: the prototype's own shark, pixel by pixel, in front of a small island world, as an SVG.
It takes 32-checker-bay.html, leaves out everything but the shark, takes a picture of him in the pose below on
magenta (4 px per pixel) and puts that on a tile. Needs node, ImageMagick and Playwright's headless Chromium.
Usage: icon.py <out.svg> [<out.svg> ...]"""
import json, pathlib, subprocess, sys, tempfile

HERE = pathlib.Path(__file__).resolve().parent.parent
N = 104  # pixels along the icon
POSE = {
    'cam': [0.0, 0, 2.4, 6.05, -.09], 'yaw': -.35, 'look': 0,
    'J': dict(py=.66, lean=0, roll=0, tw=0, sq=1, hx=.06, hy=0, hz=-.04, jaw=.42, ax=-.62, ay=.45, az=.3, tx=.12, ty=.62),
}
AT = (-49, -41)  # where the icon's top left corner is, from the middle of the picture
MAGENTA = (255, 0, 255)
INK, SKY, HAZE, WHITE = '#0b2350', '#2a9dff', '#5cc0ff', '#ffffff'


def page():
    """The prototype without anything but the shark, who holds the pose once `PORTRAIT` is there."""
    s = (HERE / '32-checker-bay.html').read_text()

    def swap(a, b):
        nonlocal s
        assert s.count(a) == 1, f'the prototype has changed: {a}'
        s = s.replace(a, b)

    swap('gl.drawArrays(gl.TRIANGLES, 0, 3);\n  gl.enable(gl.DEPTH_TEST);',
         'gl.drawArrays(gl.TRIANGLES, 0, 3); gl.clearBufferfv(gl.COLOR, 0, [1, 0, 1, 0]);\n  gl.enable(gl.DEPTH_TEST);')
    swap('DL = []; shark(now); const nShark = DL.length;',
         'DL = []; if (window.PORTRAIT) { HH.vis = 0; Object.assign(me, { x: base0.x, y: base0.y, z: base0.z, yaw: base0.yaw + PORTRAIT.yaw });'
         ' blink = 9; waveT = 9; lookX = PORTRAIT.look; J.hold.x = 0; for (const k in PORTRAIT.J) J[k].x = PORTRAIT.J[k]; }'
         ' shark(now); const nShark = DL.length;')
    low = '  gl.bindFramebuffer(gl.FRAMEBUFFER, low.f); gl.viewport(0, 0, LW, LH);'
    swap(low, '  DL = DL.slice(0, nShark);\n' + low)
    swap('tiers.forEach((q, i) => { if (Math.abs(q.y - base0.y) > 9) return; const mine', '[].forEach((q, i) => { const mine')
    swap("const lowDown = base0.y < SEAY + 9 || view === 'systems', rise", 'const lowDown = false, rise')
    swap('if (me.y - fy < 6 && rise === 0) {', 'if (0) {')
    swap('tiers.forEach((q, i) => { if (i === 3 || Math.abs', '[].forEach((q, i) => { if (i === 3 || Math.abs')
    swap('const c = cam.map((s) => s.x),', 'const c = window.PORTRAIT ? PORTRAIT.cam : cam.map((s) => s.x),')
    swap('</head>', '<style>body *{visibility:hidden!important}#gl{visibility:visible!important}</style>'
         f'<script>window.POSED={json.dumps(POSE)}</script></head>')
    return s


def shark():
    """The shark's pixels as rows of `(r, g, b)`, `None` where he isn't: the part the icon shows."""
    copy = HERE / 'icon-shark.tmp.html'  # beside the prototype, whose scripts and fonts it loads
    with tempfile.TemporaryDirectory() as out:
        try:
            copy.write_text(page())
            steps = 'wait:2500 eval:void(window.PORTRAIT=POSED) wait:400 shot:shark'
            subprocess.run(['node', 'tools/shot.mjs', copy.name + '?day', out, '--reduce', '--hash', 'home', '--steps', steps],
                           cwd=HERE, check=True, stdout=subprocess.DEVNULL)
        finally:
            copy.unlink(missing_ok=True)
        # The colours are few enough for a small file, and the magenta stays as it is.
        raw = subprocess.run(['magick', out + '/shark.png', '-sample', '25%', '-crop', f'{N}x{N}{480 // 2 + AT[0]:+}{270 // 2 + AT[1]:+}',
                              '+repage', '+dither', '-colors', '72', '-depth', '8', 'rgb:-'], check=True, capture_output=True).stdout
    assert len(raw) == N * N * 3
    px = [tuple(raw[i:i + 3]) for i in range(0, len(raw), 3)]
    here = lambda c: None if sum(abs(a - b) for a, b in zip(c, MAGENTA)) < 60 else c
    return [[here(px[y * N + x]) for x in range(N)] for y in range(N)]


TOP, EDGE = 9, 3  # the tile leaves room for the fin above it


def inside(x, y):
    """How far (`x`, `y`) is inside the tile, a square with stepped corners; below 0 outside."""
    a, b = min(x, N - 1 - x) - EDGE, min(y - TOP, N - 1 - EDGE - y)
    return min(a, b, a + b - 12)


def world(x, y):
    """The tile's sky, volcano, clouds and checkered island."""
    if inside(x, y) < 3 or min(x, N - 1 - x) + min(y - TOP, N - 1 - EDGE - y) < 16 + EDGE:
        return INK
    if y > 78:
        return '#fff48f' if ((x - 52) * 60 // (y - 40) + 600) // 13 % 2 ^ (y > 88) else '#9fe04a'
    if (x - 92) ** 2 + (y - 23) ** 2 < 8 or (x - 88) ** 2 + (y - 27) ** 2 < 5:  # smoke
        return WHITE
    if y > 31 and abs(x - 89) < 3 + (y - 32) * .7:  # the volcano, with lava down its side
        lava = y < 34 or y < 36 and x % 2 or y < 48 and 0 <= x - 89 - (y - 34) // 5 < 2
        return '#ff7a1f' if lava else '#6b4a94' if x < 89 else '#8d6bb0'
    if (x - 9) ** 2 + (y - 78) ** 2 < 70 or (x - 20) ** 2 + (y - 80) ** 2 < 50 or (x - 96) ** 2 + (y - 78) ** 2 < 60:
        return WHITE
    return HAZE if y > 48 else SKY


def icon():
    grid = [[world(x, y) if inside(x, y) >= 0 else None for x in range(N)] for y in range(N)]
    for y, row in enumerate(shark()):
        for x, c in enumerate(row):
            # His fin comes out of the tile at the top, and the rest of him stays behind its edge.
            if c and (y < TOP + EDGE or inside(x, y) >= 3):
                grid[y][x] = '#%02x%02x%02x' % c
    runs = {}
    for y in range(N):
        x = 0
        while x < N:
            c, start = grid[y][x], x
            while x < N and grid[y][x] == c:
                x += 1
            if c:
                runs.setdefault(c, []).append(f'M{start} {y}h{x - start}v1h-{x - start}z')
    paths = ''.join(f'<path fill="{c}" d="{"".join(d)}"/>' for c, d in runs.items())
    return f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {N} {N}" shape-rendering="crispEdges">{paths}</svg>\n'


if __name__ == '__main__':
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    svg = icon()
    for out in sys.argv[1:]:
        pathlib.Path(out).write_text(svg)
