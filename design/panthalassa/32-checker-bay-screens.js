'use strict';
// Checker Bay, every screen that lies over the scene: the grid of covers, Search, the Options Menu, a running Game and its Pause
// Menu, Settings, Setup. Each one is a layer on `stack`; the top one gets the input. `desk` layers move the camera: the content is
// left, the shark stands right, and its handheld always shows what is chosen. In the Pause Menu the shark sleeps.
CAM.desk = [0, -2.62, 2.42, 7, -.105];
const SET = { window: 'Remember last', motion: PX.reduce ? 'Reduced' : 'Full', per: 6, time: 'Grids', ds: 'Side by side', tds: 'Large and small', btn: 'Nintendo', light: ['Follow the clock', 'Always day', 'Always evening'][light], key: '', shelves: PX.shelves.map((s) => [s.name, true]), hidden: [] };
const CHOICES = { light: ['Follow the clock', 'Always day', 'Always evening'], window: ['Remember last', 'Fullscreen', 'Window'], motion: ['Full', 'Reduced'], per: [5, 6, 7, 8], time: ['Grids', 'Everywhere', 'Off'], ds: ['Side by side', 'Large and small', 'One screen'], tds: ['Large and small', 'Side by side', 'One screen'], btn: ['Nintendo', 'Xbox', 'PlayStation'] };
const EXTERNAL = { wiiu: ['Cemu', 'info.cemu.Cemu'], ps3: ['RPCS3', 'net.rpcs3.RPCS3'], ps4: ['shadPS4', 'net.shadps4.shadPS4'] }, LATER = ['switch2', 'ps5'];
const CORES = { nes: 'Mesen', gb: 'SameBoy', snes: 'bsnes', n64: 'Mupen64Plus-Next', gbc: 'SameBoy', gba: 'mGBA', gc: 'Dolphin', nds: 'melonDS', wii: 'Dolphin', '3ds': 'Azahar', switch: 'swigino', ps1: 'Beetle PSX HW', ps2: 'LRPS2', psp: 'PPSSPP' };
const esc = (s) => String(s).replace(/[&<>"]/g, (c) => `&#${c.charCodeAt(0)};`), sum = PX.systems.reduce((n, s) => n + s.count, 0);

// ---- the rest of the library: Games without a cover get a card in their System's colour -------------------------------------------
const plain = (title, s) => { const w = title.split(' '), l = []; w.forEach((x) => (l.length && (l.at(-1) + ' ' + x).length < 10 ? (l[l.length - 1] += ' ' + x) : l.push(x))); return 'data:image/svg+xml,' + encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 600 900" width="600" height="900"><rect width="600" height="900" fill="${s.color}"/>${Array.from({ length: 24 }, (_, i) => ((i + (i / 6 | 0)) % 2 ? '' : `<rect x="${i % 6 * 100}" y="${500 + (i / 6 | 0) * 100}" width="100" height="100" fill="#fff" opacity=".16"/>`)).join('')}${l.map((x, i) => `<text x="46" y="${150 + i * 96}" font-size="88" font-weight="800" fill="#fff" font-family="Arial Black,Arial,sans-serif" textLength="${Math.min(508, x.length * 58)}" lengthAdjust="spacingAndGlyphs">${x}</text>`).join('')}<text x="46" y="846" font-size="42" font-weight="700" fill="#fff" font-family="Arial,sans-serif">${s.name}</text></svg>`); };
const A1 = 'Coral Tidal Amber Silent Rocket Marble Paper Copper Velvet Lunar Static Honey Glass Thunder Pocket Winter Salt Crimson'.split(' '), A2 = 'Harbor Fox Parade Signal Drifters Kingdom Circuit Garden Pilot Tower Express Chapel Rally'.split(' '), more = {};
function gamesIn(s) {
  if (!more[s.id]) { const n = PX.systems.indexOf(s), R = PX.rng(n + 3), real = PX.gamesOf(s.id); more[s.id] = [...real, ...Array.from({ length: Math.max(0, s.count - real.length) }, (_, i) => { const title = `${A1[(n * 5 + i) % 18]} ${A2[(n * 3 + i) % 13]}`, h = R() * 20 | 0; return { id: s.id + i, title, system: s, playtime: `${h} h ${10 + (R() * 49 | 0)} min`, last: `${1 + (R() * 27 | 0)} Oct`, year: s.year + (R() * 5 | 0), core: CORES[s.id] || (EXTERNAL[s.id] || ['none'])[0], states: 'none', size: `${2 + (R() * 90 | 0)} MB`, color: s.color, cover: plain(title, s) }; })]; }
  return more[s.id].filter((g) => !SET.hidden.includes(g));
}
const everyGame = () => [...PX.games.filter((g) => !SET.hidden.includes(g)), ...PX.systems.flatMap((s) => gamesIn(s).filter((g) => !PX.games.includes(g)))];
const mins = (g) => { const m = g.playtime.match(/\d+/g).map(Number); return m[0] * 60 + m[1]; };
const SORTS = { 'A–Z': (a, b) => a.title.localeCompare(b.title), 'Z–A': (a, b) => b.title.localeCompare(a.title), 'Last played': () => 0, 'Most played': (a, b) => mins(b) - mins(a), 'Recently added': (a, b) => b.id.localeCompare(a.id), 'Newest release': (a, b) => b.year - a.year, 'Oldest release': (a, b) => a.year - b.year };

// ---- the handheld's screen: 40 x 60 fat pixels, drawn for whatever is chosen -------------------------------------------------------
const lcdC = Object.assign(document.createElement('canvas'), { width: 600, height: 900 }), lg = lcdC.getContext('2d'), lcdT = tex(gl.LINEAR_MIPMAP_LINEAR, gl.LINEAR);
if (aniso) gl.texParameterf(gl.TEXTURE_2D, aniso.TEXTURE_MAX_ANISOTROPY_EXT, 8);
const INK = '#0b2350', q = (x, y, w, h, c = INK) => { lg.fillStyle = c; lg.fillRect(x * 15, y * 15, w * 15, h * 15); };
const art = (rows, x, y, k = 2, c = INK) => rows.split('/').forEach((r, j) => [...r].forEach((p, i) => p !== '.' && q(x + i * k, y + j * k, k, k, { r: '#ee2b33', w: '#fff', y: '#ffd21f', c: '#22c3ee' }[p] || c)));
function say(text, y, size = 84, c = INK) { // centred, wrapped, shrunk when a word is too long
  lg.fillStyle = c; lg.textAlign = 'center'; lg.font = `800 ${size}px Rounded`; const l = []; String(text).split(' ').forEach((w) => (l.length && lg.measureText(l.at(-1) + ' ' + w).width < 520 ? (l[l.length - 1] += ' ' + w) : l.push(w)));
  const k = Math.min(1, 520 / Math.max(...l.map((x) => lg.measureText(x).width))); lg.font = `800 ${size * k}px Rounded`; l.forEach((x, i) => lg.fillText(x, 300, y + i * size * k * 1.06)); return y + l.length * size * k * 1.06;
}
const ICON = {
  folder: '.#####........./#######......../###############/#.............#/#.............#/#.............#/#.............#/#.............#/#.............#/###############',
  key: '..####.........../.######........../##....##........./##....###########/##....###########/##....##...##.##/.######....##.##/..####...........',
  chip: '..#..#..#..#../..#..#..#..#../##############/.#..........#./.#..........#./##.########.##/.#.########.#./.#.########.#./##.########.##/.#..........#./.#..........#./##############/..#..#..#..#../..#..#..#..#..',
  lens: '..#####...../.##...##..../##.....##.../#.......#.../#.......#.../##.....##.../.##...##..../..#######.../.......###../........###./.........###/..........##',
  sun: '......#....../.#....#....#./..#.......#../....#####..../...#######.../...#######.../##.#######.##/...#######.../...#######.../....#####..../..#.......#../.#....#....#./......#......',
  moon: '....####.../..####...../.####....../.###......./####......./####......./####......./.###......./.####.....#/..########./....####...',
  tick: '...........##/..........###/.........###./##......###../###....###.../.###..###..../..######...../...####....../....##.......',
  bin: '....####..../############/............/.##########./.#.#..#..#./.#.#..#..#./.#.#..#..#./.#.#..#..#./.#.#..#..#./.##########.',
  clock: '...######.../..#......#../.#...##...#./#....##....#/#....##....#/#....#####.#/#..........#/#..........#/.#........#./..#......#../...######...',
  fin: '........rr.../......rrrr.../....rrrrrr.../...rrrrrrr.../..rrrrrrrrr../.rrrrrrrrrr../rrrrrrrrrrrr./rrrrrrrrrrrrr/cccccccccccccc/.cc..ccc..cc./cccccccccccccc',
  heart: '.###...###./#####.#####/###########/###########/.#########./..#######../...#####.../....###..../.....#.....',
};
const icon = (n, y, k = 2, c) => { const w = ICON[n].split('/')[0].length; art(ICON[n], Math.round((40 - w * k) / 2), y, k, c); };
const screens = (mode, tall) => { const a = (x, y, w, h, c) => { q(x, y, w, h); q(x + 1, y + 1, w - 2, h - 2, c); }; if (mode === 'Side by side') { a(3, 17, 16, 13, '#fff'); a(21, 17, 16, 13, '#22c3ee'); } else if (mode === 'One screen') a(4, 13, 32, 24, '#fff'); else { a(3, 12, 34, tall ? 21 : 25, '#fff'); a(23, tall ? 35 : 39, 14, 11, '#22c3ee'); } };
const LCD = {
  icon: (n, a, b) => { icon(n, 10); say(b || '', say(a, 640, 78) + 6, 52); },
  light: () => { const n = dark(); icon(n ? 'moon' : 'sun', 11, 2.4); say(n ? 'Evening' : 'Day', 760); },
  ds: () => { screens(SET.ds); say(SET.ds, 800, 62); }, tds: () => { screens(SET.tds, 1); say(SET.tds, 800, 62); },
  per: () => { const n = SET.per, w = 36 / n; for (let i = 0; i < n * 3; i++) q(2 + i % n * w, 8 + (i / n | 0) * (w * 1.5 + .6), w - .8, w * 1.5 - .4, i === 1 ? '#ee2b33' : INK); say(`${n} in a row`, 800, 70); },
  btn: () => { const p = SET.btn === 'PlayStation' ? ['△', '○', '✕', '□'] : SET.btn === 'Xbox' ? ['Y', 'B', 'A', 'X'] : ['X', 'A', 'B', 'Y'], ok = SET.btn === 'Nintendo' ? 1 : 2; [[20, 13], [31, 24], [20, 35], [9, 24]].forEach(([x, y], i) => { q(x - 5, y - 4, 10, 8, i === ok ? '#ee2b33' : INK); q(x - 4, y - 5, 8, 10, i === ok ? '#ee2b33' : INK); lg.font = '800 100px Rounded'; lg.textAlign = 'center'; lg.fillStyle = '#fff'; lg.fillText(p[i], x * 15, y * 15 + 36); }); say('Red confirms', 800, 62); },
  shelves: (f) => { SET.shelves.forEach(([n, on], i) => { const y = 6 + i * 13; for (let k = 0; k < 4; k++) if (on) q(4 + k * 8.4, y, 6.6, 9, i === f ? '#ee2b33' : INK); q(3, y + 9.6, 34, 1, i === f ? '#ee2b33' : INK); }); },
  sys: (s, on) => { q(0, 0, 40, 26, s.color); for (let i = 0; i < 20; i++) if ((i + (i / 10 | 0)) % 2) q(i % 10 * 4, 18 + (i / 10 | 0) * 4, 4, 4, '#fff'); say(s.name, 520, 84); if (on) icon('tick', 44, 1.4, '#e01f2b'); else say(s.maker + ' ' + s.year, 800, 48); },
  load: (p, a) => { icon('chip', 7, 2); q(4, 42, 32, 5); q(5, 43, 30, 3, '#fff'); q(5, 43, 30 * p, 3, '#ee2b33'); say(p < 1 ? Math.round(p * 100) + ' %' : 'Done', 800, 84); say(a, 78, 50); },
  pad: (hit) => { const b = (x, y, w, h, n) => q(x, y, w, h, n === hit ? '#ee2b33' : INK), t = (l) => l === hit; q(3, 14, 34, 22, '#fff'); q(5, 12, 9, 2, t('l1') ? '#ee2b33' : INK); q(26, 12, 9, 2, t('r1') ? '#ee2b33' : INK); q(9, 21, 4, 4); b(9, 17, 4, 4, 'up'); b(9, 25, 4, 4, 'down'); b(5, 21, 4, 4, 'left'); b(13, 21, 4, 4, 'right'); b(27, 17, 4, 4, 'x'); b(27, 25, 4, 4, 'b'); b(23, 21, 4, 4, 'y'); b(31, 21, 4, 4, 'a'); say(hit ? { l1: 'L1', r1: 'R1' }[hit] || hit.toUpperCase() : 'Press a button', 720, 84); },
  paused: () => { q(0, 0, 40, 60, INK); lg.imageSmoothingEnabled = false; lg.drawImage(RUN.cv, 0, 236, 600, 338); say('Paused', 160, 96, '#b7f03c'); say(RUN.g.title, 700, 58, '#fff'); },
};
let lcdKey = '';
function paint(what) { // what: a Game (its cover) or [name, ...arguments]
  if (!Array.isArray(what)) return; const key = JSON.stringify(what) + SET.ds + SET.tds + SET.per + SET.btn + dark() + SET.shelves + (what[0] === 'paused' ? RUN.t : ''); if (key === lcdKey) return; lcdKey = key;
  lg.fillStyle = '#b7f03c'; lg.fillRect(0, 0, 600, 900); if (LCD[what[0]]) LCD[what[0]](...what.slice(1)); gl.bindTexture(gl.TEXTURE_2D, lcdT); gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, gl.RGBA, gl.UNSIGNED_BYTE, lcdC); gl.generateMipmap(gl.TEXTURE_2D); HH.kick.v += 1.4;
}
// the texture on the handheld, or null when Home's own covers are shown
function handTex() { const l = [...stack].reverse().find((x) => x.show); if (!l) return null; const w = l.show(); if (!w) return lcdT; if (Array.isArray(w)) return paint(w), lcdT; if (!texOf[w.id]) { loadCover(w); return lcdT; } return texOf[w.id]; }

// ---- layers ---------------------------------------------------------------------------------------------------------------------
const row = (a, name, val = '', sub = '', more = '') => `<button class="px row" data-a="${a}" ${more}><span>${name}${sub ? `<small>${sub}</small>` : ''}</span><b>${val}</b></button>`;
const pick = (key, name, sub) => row('next:' + key, name, `<i>◂</i>${SET[key]}<i>▸</i>`, sub, `data-c="${key}"`);
const btnH = (a, t, off) => `<button class="px big" data-a="${a}" ${off ? 'data-off' : ''}>${t}</button>`;
const KEYROWS = ['1234567890', 'qwertyuiop', "asdfghjkl'", 'zxcvbnm-:.'], keysH = (up, done) => `<div class="keys">${KEYROWS.map((r) => [...r].map((c) => `<button class="px" data-a="key:${c === "'" ? '&#39;' : c}">${up ? c.toUpperCase() : c}</button>`).join('')).join('')}<button class="px w2" data-a="up">Shift</button><button class="px w4" data-a="key: ">Space</button><button class="px w2" data-a="del">Delete</button><button class="px w2" data-a="done">${done}</button></div>`;
const field = (t, hint) => `<div class="field px"><span>${t ? esc(t) : `<em>${hint}</em>`}</span><u></u></div>`;
const shots = (g) => (g.shots = g.shots || [0, 1, 2].map((i) => (i < parseInt(g.states) ? { at: ['Today, 21:14', 'Yesterday, 18:02', '20 Dec, 16:40'][i], img: scene(g, 70 + i * 260) } : null)));
const slotsH = (g, a, empty) => `<div class="slots">${shots(g).map((s, i) => `<button class="px" data-a="${a}:${i}" ${!s && !empty ? 'data-off' : ''}>${s ? `<img src="${s.img}" alt="">` : '<em>Empty</em>'}<b>Slot ${i + 1}</b><small>${s ? s.at : empty ? 'Save here' : 'Nothing saved'}</small></button>`).join('')}</div>`;
const headH = (g, t) => `<div class="ohead"><img src="${g.cover}" alt=""><div><h2>${esc(g.title)}</h2><p>${t || `${g.system.name}, ${g.playtime} played`}</p></div></div>`;
const typed = (l, c) => { l.text = (l.text + (l.caps ? c.toUpperCase() : c)).slice(0, 40); l.caps = false; };
const typing = { key: (l, c) => typed(l, c), del: (l) => { l.text = l.text.slice(0, -1); }, up: (l) => { l.caps = !l.caps; } };

const LAYERS = {
  grid: ({ system, title }) => ({ desk: 1, title, system, sort: system ? 'A–Z' : 'Last played', from: { view, root, sys, shelf },
    games() { return [...(system ? gamesIn(system) : everyGame())].sort(SORTS[this.sort]); },
    html() { const l = (this.l = this.games()); return `<h1>${title}</h1><p class="lead">${plural(l.length)}, sorted by ${this.sort}</p><div class="clip"><div class="scroll grid" style="--n:${SET.per}">${l.map((g, i) => `<button data-a="game:${i}"><img src="${g.cover}" alt="${esc(g.title)}">${system || g.cover.includes('Arial%20Black%2CArial%2Csans-serif%22%20textLength') ? '' : `<small style="background:${g.system.color}">${g.system.name}</small>`}</button>`).join('')}</div></div>${this.sorting ? `<div class="pop px">${Object.keys(SORTS).map((s) => `<button class="px" data-a="sort:${s}">${s}<b>${s === this.sort ? '✓' : ''}</b></button>`).join('')}</div>` : ''}`; },
    show() { return this.l[this.g || 0]; }, bubble() { return this.l[this.g || 0]; }, moved(a) { if (a[0] === 'game') this.g = +a[1]; }, scope: '.pop',
    game() { return this.l[this.g || 0]; }, hints() { return this.sorting ? [['A', 'Sort'], ['B', 'Close']] : [['A', 'Details'], ['Y', 'Options'], ['X', 'Sort'], ['B', 'Back']]; },
    on(n, v) { if (n === 'game') return toDetails(this, this.l[v]); if (n === 'sort') { this.sort = v; this.sorting = false; this.f = this.g = 0; } },
    x() { this.sorting = !this.sorting; this.f = this.sorting ? Object.keys(SORTS).indexOf(this.sort) : this.g || 0; }, b() { if (!this.sorting) return true; this.x(); } }),
  search: () => ({ desk: 1, text: '', type: 1, ...typing, f: 11,
    html() { const t = this.text.trim().toLowerCase(), l = (this.l = t ? everyGame().filter((g) => g.title.toLowerCase().includes(t)) : []); return `<h1>Search</h1>${field(this.text, 'Type a title')}<p class="lead">${t ? (l.length ? plural(l.length) : 'No Game has that in its title') : `${sum} Games to look through`}</p><div class="found grid" style="--n:6">${l.slice(0, 6).map((g, i) => `<button data-a="game:${i}"><img src="${g.cover}" alt="${esc(g.title)}"></button>`).join('')}</div>${keysH(this.caps, 'Find')}`; },
    show() { const g = this.game(); return g || ['icon', 'lens', this.text || 'Search']; }, bubble() { return this.game(); }, moved(a) { this.g = a[0] === 'game' ? +a[1] : 0; }, game() { return this.l && this.l[this.g || 0]; },
    on(n, v) { if (n === 'game') return toDetails(this, this.l[v]); if (n === 'done') { if (this.l.length) this.want = 'game:0'; } else typing[n](this, v); if (n === 'key') this.want = 'key:' + v; }, enter() { this.on('done'); }, hints: () => [['A', 'Choose'], ['Y', 'Delete'], ['B', 'Close']], y() { this.del(this); } }),
  options: ({ g }) => ({ side: 1, g, game: () => g, html() { return headH(g) + [row('fav', favs.has(g.id) ? 'Remove from favorites' : 'Add to favorites', favs.has(g.id) ? '♥' : ''), row('load', 'Load save state', wiped.has(g.id) || !shots(g).some(Boolean) ? 'none' : `${shots(g).filter(Boolean).length} of 3 ▸`), row('power', 'Start from power-on'), row('wipe', 'Delete save data', '▸'), row('art', 'Choose artwork', '▸'), row('name', 'Rename', '▸'), row('hide', 'Hide game'), row('file', 'Show file in file manager')].join(''); },
    hints: () => [['A', 'Choose'], ['B', 'Close']],
    on(n) { if (n === 'fav') { favs.has(g.id) ? favs.delete(g.id) : favs.add(g.id); J.py.v -= 3; } if (n === 'load') return open('load', { g }); if (n === 'power') return launch(g); if (n === 'wipe') return open('wipe', { g }); if (n === 'art') return open('art', { g }); if (n === 'name') return open('name', { g });
      if (n === 'hide') { SET.hidden.push(g); lists.forEach((l) => drop(l, g)); if (sysList) drop(sysList, g); shut(this); if (view === 'details') go(root === 'system' ? 'system' : 'home'); toast(`${g.title} is hidden. Bring it back in Settings, under Hidden games.`); } if (n === 'file') toast(`Opened ~/Games/${g.system.id} in the file manager`); } }),
  load: ({ g }) => ({ side: 1, html: () => headH(g, 'Load which save state?') + slotsH(g, 'slot'), hints: () => [['A', 'Load'], ['B', 'Back']], on(n, v) { if (shots(g)[v]) launch(g); } }),
  wipe: ({ g }) => ({ side: 1, gone: new Set(), html() { const d = (k, t, s) => row(k, this.ask === k ? 'Press A again to delete' : t, this.gone.has(k) || this.gone.has('all') ? 'Deleted' : '', s); return headH(g, 'Delete which save data?') + d('resume', 'Resume State', 'Where you left off') + d('states', 'Save States', `${shots(g).filter(Boolean).length || 'None'} saved`) + d('ingame', 'In-game Save', "The Game's own save") + d('all', 'Everything', 'All three of them'); },
    hints() { return [['A', 'Delete'], ['B', 'Back']]; }, moved(a) { if (this.ask && this.ask !== a[0]) this.ask = ''; }, on(n) { if (this.gone.has(n) || this.gone.has('all')) return; if (this.ask !== n) { this.ask = n; J.jaw.v += 5; return; } this.ask = ''; this.gone.add(n); if (n === 'states' || n === 'all') { g.shots = [null, null, null]; wiped.add(g.id); } J.py.v -= 3; } }),
  art: ({ g }) => ({ side: 1, was: (g.covers = g.covers || [g.cover, plain(g.title, g.system), plain(g.title, { ...g.system, color: g.color })]), html() { return headH(g, 'Choose a cover') + `<div class="slots arts">${g.covers.map((c, i) => `<button class="px" data-a="cover:${i}"><img src="${c}" alt=""><b>${c === g.cover ? 'In use' : 'Use this'}</b></button>`).join('')}</div>`; }, hints: () => [['A', 'Use'], ['B', 'Back']], on(n, v) { g.cover = g.covers[v]; loadCover(g); HH.kick.v += 6; } }),
  name: ({ g }) => ({ desk: 1, type: 1, text: g.title, ...typing, f: 10, html() { return `<h1>Rename</h1>${field(this.text, g.title)}<p class="lead">Only Panthalassa shows this name. The file on your disk keeps its own.</p>${keysH(this.caps, 'Save')}`; }, show() { return ['icon', 'heart', this.text || g.title]; }, hints: () => [['A', 'Type'], ['Y', 'Delete'], ['B', 'Cancel']], y() { this.del(this); }, enter() { this.on('done'); },
    on(n, v) { if (n === 'done') { g.title = this.text.trim() || g.title; shut(this); return toast(`Renamed to ${g.title}`); } typing[n](this, v); } }),
  api: () => ({ desk: 1, type: 1, text: SET.key, ...typing, f: 10, html() { const t = this.text; return `<h1>SteamGridDB API key</h1>${field(t && '•'.repeat(Math.max(0, t.length - 4)) + t.slice(-4), 'Paste or type your key')}<p class="lead">Saved to ~/.config/panthalassa/secrets.toml, on this device only.</p>${keysH(this.caps, 'Save')}`; }, show: () => ['icon', 'key', 'Your key'], hints: () => [['A', 'Type'], ['Y', 'Delete'], ['B', 'Cancel']], y() { this.del(this); }, enter() { this.on('done'); },
    on(n, v) { if (n === 'done') { SET.key = this.text; shut(this); return toast(SET.key ? 'Key saved' : 'No key saved'); } typing[n](this, v); } }),
  ask: ({ title, text, yes, act: f }) => ({ mid: 1, f: 1, html: () => `<h2>${title}</h2><p>${text}</p><div class="btns">${btnH('yes', yes)}${btnH('no', 'Cancel')}</div>`, hints: () => [['A', 'Choose'], ['B', 'Cancel']], on(n) { shut(this); if (n === 'yes') f(); } }),
  notice: ({ title, text, cmd, get, g }) => ({ mid: 1, p: 0, get, html() { return `<h2>${title}</h2><p>${text}</p>${cmd ? `<div class="cmd px">${cmd}</div>` : ''}${get ? `<div class="bar px"><u style="width:${(this.p * 100).toFixed(1)}%"></u></div>` : ''}<div class="btns">${cmd ? btnH('copy', 'Copy') + btnH('check', 'Check again') : ''}${btnH('ok', get ? 'Cancel' : 'Close')}</div>`; }, hints: () => [['A', 'Choose'], ['B', get ? 'Cancel' : 'Close']],
    on(n) { if (n === 'copy') return toast('Copied. Paste it into a terminal.'); shut(this); if (n === 'check') { READY.add(g.system.id); toast(`Found ${EXTERNAL[g.system.id][0]}. Press Play.`); } } }),
  run: () => ({ full: 1, html: () => '', hints: () => [['Esc', 'Pause Menu']], on() {}, b() { pause(); } }),
  pause: () => ({ over: 1, sleep: 1, html() { const g = RUN.g; return `<p class="lead">Paused</p><h1>${esc(g.title)}</h1><p class="s">${box2(g.system.color)}${g.system.name}, ${g.playtime} played</p>${row('resume', 'Resume')}${row('save', 'Save state', '▸')}${row('loads', 'Load state', shots(g).some(Boolean) ? '▸' : 'none')}${row('again', 'Restart game')}${row('quit', 'Quit to library')}`; }, show: () => ['paused'], hints: () => [['A', 'Choose'], ['B', 'Resume']], b() { resume(); },
    on(n) { if (n === 'resume') resume(); if (n === 'save') open('save'); if (n === 'loads' && shots(RUN.g).some(Boolean)) open('loads'); if (n === 'again') open('ask', { title: 'Restart the Game?', text: 'Progress since your last save is lost. Your In-game Save and Save States stay.', yes: 'Restart', act: () => { RUN.t = 0; paintRun(); resume(); } }); if (n === 'quit') { clear(); toast('Your place is kept. Play goes on from here.'); } } }),
  save: () => ({ over: 1, sleep: 1, html: () => `<p class="lead">Save state</p><h1>Which slot?</h1><p class="s">A used slot is replaced.</p>${slotsH(RUN.g, 'slot', 1)}`, hints: () => [['A', 'Save here'], ['B', 'Back']], on(n, v) { shots(RUN.g)[v] = { at: 'Just now', img: RUN.cv.toDataURL() }; RUN.g.states = `${shots(RUN.g).filter(Boolean).length} of 3`; wiped.delete(RUN.g.id); toast(`Saved in slot ${+v + 1}`); } }),
  loads: () => ({ over: 1, sleep: 1, html: () => `<p class="lead">Load state</p><h1>Which slot?</h1><p class="s">You go back to that moment.</p>${slotsH(RUN.g, 'slot')}`, hints: () => [['A', 'Load'], ['B', 'Back']], on(n, v) { if (!shots(RUN.g)[v]) return; RUN.t = 70 + v * 260; paintRun(); shut(this); resume(); } }),
  settings: () => ({ desk: 1, sec: 0, html() { const S = SECTIONS[this.sec]; return `<h1>Settings</h1><div class="two"><div class="secs">${SECTIONS.map((s, i) => `<button class="px${i === this.sec ? ' at' : ''}" data-a="sec:${i}">${s[0]}</button>`).join('')}</div><div class="clip"><div class="scroll rows">${S[1]()}</div></div></div>`; },
    moved(a) { if (a[0] === 'sec') this.sec = +a[1]; this.at = a; }, show() { const [n, v] = this.at || ['sec', 0]; return n === 'sec' ? SECTIONS[this.sec][2]() : n === 'next' && LCD[v] ? [v] : n === 'shelf' ? ['shelves', +v] : (LCDOF[n + ':' + v] || LCDOF[n] || SECTIONS[this.sec][2])(v); },
    b() { if (this.at && this.at[0] !== 'sec') { this.want = 'sec:' + this.sec; return; } return true; }, hints() { const n = this.at ? this.at[0] : 'sec'; return [n === 'next' ? ['◂ ▸', 'Change'] : n === 'shelf' ? ['◂ ▸', 'Move'] : ['A', 'Choose'], ...(n === 'shelf' ? [['A', 'On or off']] : []), ['B', 'Back']]; },
    side(d, a) { if (a[0] === 'shelf') { const i = +a[1], j = clamp(i + d, 0, 3); [SET.shelves[i], SET.shelves[j]] = [SET.shelves[j], SET.shelves[i]]; this.want = 'shelf:' + j; return true; } },
    on(n, v) { if (n === 'sec') this.want = 'row'; if (n === 'next') cycle(v, 1); if (n === 'shelf') SET.shelves[v][1] = !SET.shelves[v][1]; if (n === 'rescan') { J.py.v -= 4; toast(`Nothing new. You have ${sum - SET.hidden.length} Games.`); } if (n === 'root') toast('This opens your file manager to pick a folder'); if (n === 'hidden') { if (SET.hidden.length) { const g = SET.hidden.pop(); PX.shelves.forEach((s, i) => { if (s.games.includes(g)) lists[i] = keep(lists[i], s.games.filter((x) => !SET.hidden.includes(x))); }); toast(`${g.title} is back in your library`); } else toast('You have no hidden Games'); }
      if (n === 'reset') open('ask', { title: 'Reset Playtime and stats?', text: 'Playtime and last played go back to zero for every Game. Favorites and saves stay.', yes: 'Reset', act: () => { PX.games.forEach((g) => { g.playtime = '0 h 00 min'; g.last = 'never'; }); toast('Playtime and stats are reset'); } }); if (n === 'api') open('api'); if (n === 'core') toast(`${v} is up to date`); if (n === 'pad') open('pad'); if (n === 'setup') { clear(); open('setup'); } } }),
  pad: () => ({ desk: 1, hit: '', any: 1, html: () => '<h1>Controller test</h1><p class="lead">Press the buttons on your controller. The handheld shows what arrives. Press B twice to leave.</p>', show() { return ['pad', this.hit]; }, hints: () => [['B B', 'Leave']], on() {}, press(a) { if (a === 'b' && this.hit === 'b') return shut(this); this.hit = a; J.py.v -= 2; J.jaw.v += 3; refresh(); } }),
  setup: () => ({ desk: 1, step: 0, sel: new Set(['nes', 'snes', 'gba', 'wiiu', 'switch', 'ps1', 'ps2', 'psp']), prog: 0, setup: 1, html() { return `<ol class="steps">${[0, 1, 2, 3, 4].map((i) => `<li class="px${i <= this.step ? ' did' : ''}"></li>`).join('')}</ol>${STEPS[this.step].html(this)}`; },
    show() { return STEPS[this.step].lcd(this); }, moved(a) { this.at = a; }, x() { if (!this.step) this.on('all'); }, hints() { return this.step ? [['A', 'Choose'], ['B', 'Back']] : [['A', 'Tick'], ['X', 'All or none'], ['+', 'Continue']]; }, start() { this.on('go'); },
    b() { if (this.step) { this.step--; this.want = 'go'; } }, on(n, v) { const to = (s, d = 1) => { if (d > 0) jump(.7, .5); this.step = s; this.f = 0; this.want = s ? 'go' : ''; if (s === 3) this.prog = Math.max(this.prog, .001); }; if (n === 'tick') { this.sel.has(v) ? this.sel.delete(v) : this.sel.add(v); J.py.v -= 2.4; } if (n === 'all') { const all = this.sel.size < 19; this.sel = new Set(all ? PX.systems.map((s) => s.id) : []); }
      if (n === 'go') { if (this.step === 0 && !this.sel.size) return toast('Pick at least one System'); if (this.step === 3 && this.prog < 1) return; if (this.step < 4) return to(this.step + 1); clear(); open('first'); jump(1.6, .7); } if (n === 'back') to(this.step - 1, -1); if (n === 'copy') toast('Copied. Paste it into a terminal.'); if (n === 'check') toast('Still missing: ' + need(this).map((e) => e[0]).join(', ')); if (n === 'root') toast('This opens your file manager to pick a folder'); if (n === 'key') open('api'); } }),
  first: () => ({ desk: 1, html: () => `<h1>No Games yet</h1><p class="lead">Every System has its own folder in ~/Games. Put your Games in there, then let me look again.</p><div class="btns">${btnH('look', 'Look again')}${btnH('folder', 'Show the folders')}</div>`, show: () => ['icon', 'folder', '~/Games'], hints: () => [['A', 'Choose']], b() {}, on(n) { if (n === 'folder') return toast('Opened ~/Games in the file manager'); shut(this); jump(1.4, .7); toast(`Found ${sum} Games`); } }),
};
// why a Game can't start right away: its System isn't playable yet, its emulator is missing, or its Core has to be downloaded first
const READY = new Set(PX.systems.map((s) => s.id).filter((id) => !['ps3', 'psp'].includes(id)));
function held(g) {
  const s = g.system, e = EXTERNAL[s.id]; if (LATER.includes(s.id)) return open('notice', { g, title: `${s.name} isn't playable yet`, text: 'No emulator can run these Games so far. Panthalassa keeps them in your library until one can.' });
  if (READY.has(s.id)) return null; if (e) return open('notice', { g, title: `${e[0]} isn't installed`, text: `${s.name} Games open in ${e[0]}. Run this in a terminal, then check again.`, cmd: `flatpak install flathub ${e[1]}`, }); return open('notice', { g, title: `Getting the ${CORES[s.id]} Core`, text: `It plays ${s.name} Games inside Panthalassa. The Game starts as soon as it is here.`, get: 1 });
}
const missing = () => ['ps1', 'ps2'];
const SECTIONS = [
  ['Library', () => row('root', 'Games Root location', '~/Games') + row('rescan', 'Rescan library', `${sum - SET.hidden.length} Games`) + row('hidden', 'Hidden games', SET.hidden.length || 'none', SET.hidden.length ? 'Choose to bring the last one back' : '') + row('reset', 'Reset Playtime and stats', '', 'Favorites and saves stay'), () => ['icon', 'folder', 'Library']],
  ['Artwork', () => row('api', 'SteamGridDB API key', SET.key ? 'Set, ends in ' + esc(SET.key.slice(-4)) : 'Not set', 'Fetches covers and banners for your Games'), () => ['icon', 'key', 'Artwork']],
  ['BIOS', () => [['PlayStation', 'Missing', 'scph5500.bin, scph5501.bin or scph5502.bin in ~/Games/bios'], ['PlayStation 2', 'Missing', 'Your own dump, any name, in ~/Games/bios/pcsx2/bios'], ['Nintendo DS', 'Found', 'Only needed for some Games'], ['Switch', 'Found', 'prod.keys from your own console']].map(([n, v, s]) => row('bios:' + v, n, v, s)).join(''), () => ['icon', 'chip', 'BIOS']],
  ['Cores', () => [...new Set(Object.values(CORES))].map((c) => row('core:' + c, c, 'Up to date', PX.systems.filter((s) => CORES[s.id] === c).map((s) => s.name).join(', '))).join(''), () => ['icon', 'chip', 'Cores']],
  ['Controls', () => pick('btn', 'Menu button style', 'Which button confirms') + row('pad', 'Controller test', '▸'), () => ['btn']],
  ['Home', () => SET.shelves.map(([n, on], i) => row('shelf:' + i, n, on ? 'On' : 'Off')).join(''), () => ['shelves', -1]],
  ['Display', () => pick('light', 'Day and evening', 'The evening starts at 19:00') + pick('per', 'Games per row') + pick('time', 'Show Playtime') + pick('ds', 'DS layout') + pick('tds', '3DS layout') + pick('window', 'Startup window mode') + pick('motion', 'Motion', 'Reduced stops hops and camera moves'), () => ['light']],
  ['About', () => row('ver', 'Panthalassa', '0.3.0-beta.2', 'GPL-3.0-or-later') + row('setup', 'Run Setup again', '▸'), () => ['icon', 'fin', 'Panthalassa']],
];
const LCDOF = { hidden: () => ['icon', 'bin', SET.hidden.length + ' hidden'], reset: () => ['icon', 'clock', 'Playtime'], rescan: () => ['icon', 'lens', 'Rescan'], 'bios:Found': () => ['icon', 'tick', 'Found'], 'bios:Missing': () => ['icon', 'chip', 'Missing'], core: (c) => ['icon', 'chip', c], pad: () => ['pad', ''], 'next:time': () => ['icon', 'clock', SET.time], 'next:motion': () => ['icon', 'fin', SET.motion], 'next:window': () => ['icon', 'fin', SET.window] };
const need = (l) => PX.systems.filter((s) => l.sel.has(s.id) && EXTERNAL[s.id]).map((s) => [EXTERNAL[s.id][0], EXTERNAL[s.id][1], s.name]);
const own = (l) => PX.systems.filter((s) => l.sel.has(s.id) && CORES[s.id]);
const foot = (l, b, off) => `<div class="btns foot">${l.step ? btnH('back', 'Back') : ''}${b || ''}${btnH('go', l.step === 4 ? (SET.key ? 'Finish' : 'Skip') : 'Continue', off)}</div>`;
const STEPS = [
  { html: (l) => `<h1>Pick your Systems</h1><p class="lead">Tick the ones you have Games for. You can add others later.</p><div class="tiles">${PX.systems.map((s) => `<button class="px${l.sel.has(s.id) ? ' yes' : ''}" data-a="tick:${s.id}"><i style="background:${s.color}">${l.sel.has(s.id) ? '✓' : ''}</i><span>${s.name}<small>${EXTERNAL[s.id] ? 'Needs ' + EXTERNAL[s.id][0] : LATER.includes(s.id) ? 'Not playable yet' : 'Plays in Panthalassa'}</small></span></button>`).join('')}</div>` + foot(l, `<p class="lead">${l.sel.size} picked</p>`),
    lcd: (l) => { const s = PX.systems.find((x) => l.at && l.at[0] === 'tick' && x.id === l.at[1]); return s ? ['sys', { name: s.name, maker: s.maker, year: s.year, color: s.color }, l.sel.has(s.id)] : ['icon', 'fin', `${l.sel.size} Systems`]; } },
  { html: (l) => { const n = need(l); return n.length ? `<h1>Install the emulators</h1><p class="lead">${n.map((e) => e[2]).join(', ')} ${n.length === 1 ? 'opens in its' : 'open in their'} own emulator. Run this once in a terminal:</p><div class="cmd px">flatpak install flathub ${n.map((e) => e[1]).join(' ')}</div><div class="btns">${btnH('copy', 'Copy')}${btnH('check', 'Check again')}</div>` + foot(l) : `<h1>No emulators needed</h1><p class="lead">Every System you picked plays inside Panthalassa.</p>` + foot(l); }, lcd: (l) => ['icon', 'chip', need(l).length ? `${need(l).length} to install` : 'All set'] },
  { html: (l) => `<h1>Make your folders</h1><p class="lead">Panthalassa finds Games by the folder they are in. Folders you already have stay as they are.</p>${row('root', 'Games Root', '~/Games', 'Choose to use another place')}<div class="dirs">${PX.systems.filter((s) => l.sel.has(s.id)).map((s) => `<span><i style="background:${s.color}"></i>~/Games/${s.id}</span>`).join('')}<span><i></i>~/Games/bios</span></div>` + foot(l), lcd: (l) => ['icon', 'folder', `${l.sel.size + 1} folders`] },
  { html: (l) => { const c = own(l), p = l.prog; return `<h1>Download the Cores</h1><p class="lead">A Core is the part that plays a System inside Panthalassa.</p><div class="cores">${c.slice(0, 14).map((s, i) => { const k = clamp(p * c.length - i, 0, 1); return `<div class="px"><span>${s.name}<small>${CORES[s.id]}</small></span><b>${k >= 1 ? '✓' : k > 0 ? Math.round(k * 100) + ' %' : 'Waiting'}</b><u style="width:${(k * 100).toFixed(0)}%"></u></div>`; }).join('')}</div>${missing().some((m) => l.sel.has(m)) ? '<p class="lead note">PlayStation and PlayStation 2 also need a BIOS file from your own console. Settings shows where to put it, under BIOS.</p>' : ''}` + foot(l, '', p < 1); }, lcd: (l) => ['load', Math.round(l.prog * 50) / 50, 'Cores'] },
  { html: (l) => `<h1>Get covers for your Games</h1><p class="lead">A free SteamGridDB key fetches them. Without one, Games show their title in their System's colour. You find the key on steamgriddb.com under Profile, Preferences, API.</p>${row('key', 'API key', SET.key ? 'Ends in ' + esc(SET.key.slice(-4)) : 'Type or paste it ▸')}` + foot(l), lcd: () => ['icon', SET.key ? 'tick' : 'key', SET.key ? 'Ready' : 'Your key'] },
];
function cycle(key, d) { const c = CHOICES[key], i = c.indexOf(SET[key]); SET[key] = c[(i + d + c.length) % c.length]; if (key === 'light') setLight(c.indexOf(SET.light)); HH.kick.v += d * 5; }

// ---- opening and closing ---------------------------------------------------------------------------------------------------------
const settle = () => { document.body.classList.toggle('desk', desk()); aimBase(); send(); pose(); if (view !== 'home' && view !== 'system') jump(.7, .6); words(); };
function open(name, arg = {}, f) {
  const l = { name, f: 0, ...LAYERS[name](arg), arg }; if (f != null) l.f = f; const was = desk(); l.el = document.createElement('section'); l.el.className = `pan lay l-${name} ${l.desk ? 'deskl' : l.side ? 'side px' : l.mid ? 'mid px' : l.over ? 'over' : ''}`;
  const low = tip(); $('#stage').append(l.el); stack.push(l); if (low) low.el.classList.toggle('under', !!(l.desk || l.over || l.side && low.side)); refresh(); void l.el.offsetWidth; l.el.classList.add('on'); if (was !== desk() || l.sleep) settle(); else words(); return l;
}
function shut(l = tip()) { const was = desk(), i = stack.indexOf(l); if (i < 0) return; stack.splice(i, 1); l.el.classList.remove('on'); setTimeout(() => l.el.remove(), RED ? 0 : 260); if (tip()) { tip().el.classList.remove('under'); refresh(); } if (was !== desk() || l.sleep) settle(); else words(); }
function clear() { while (stack.length) shut(); }
const drop = (l, g) => { const k = l.games.indexOf(g); if (k >= 0) Object.assign(l, keep(l, l.games.filter((x) => x !== g))); };
const keep = (l, games) => { const n = list(games, l.lev.x); n.idx = clamp(l.idx, 0, Math.max(0, games.length - 1)); n.o.forEach((o, k) => o.set(k - n.idx)); n.lev.to = l.lev.to; return n; };
let toastT; function toast(t) { $('#toast').textContent = t; show('#toast', true); clearTimeout(toastT); toastT = setTimeout(() => show('#toast', false), 3200); }
let backTo = null;
function toDetails(l, g) { // from the grid or Search; B brings you back to the same cover
  const from = l.from || { view, root, sys, shelf }; backTo = { name: l.name, arg: l.arg, f: l.f, sort: l.sort, text: l.text, from }; clear(); backTo.keep = 1; const s = PX.systems.indexOf(g.system); sys = s; sysList = list(gamesIn(g.system), 0); sysList.idx = Math.max(0, sysList.games.indexOf(g)); sysList.o.forEach((o, k) => o.set(k - sysList.idx)); go('details', 'system');
}
function goBack() { const b = backTo; backTo = null; sys = b.from.sys; go(b.from.view, b.from.root); const l = open(b.name, b.arg, b.f); Object.assign(l, { from: b.from, g: 0 }, b.sort ? { sort: b.sort } : { text: b.text }); refresh(); }
function launch(g) { clear(); if (view === 'details') return play(); go('details'); setTimeout(() => view === 'details' && !tip() && play(), RED ? 0 : 750); }

// ---- a running Game, made up, 320 x 180: it is only here so the Pause Menu has something to pause --------------------------------------
const RUN = { cv: Object.assign(document.createElement('canvas'), { width: 320, height: 180, id: 'run' }), t: 0, g: PX.games[0] }; document.body.append(RUN.cv);
function world2(g, t, c) {
  const k = hex(g.color), col = (m, a) => `rgb(${mix(k, m, a).map((v) => v * 255 | 0)})`, r = (x, y, w, h, f) => { c.fillStyle = f; c.fillRect(Math.round(x), Math.round(y), w, h); };
  for (let i = 0; i < 9; i++) r(0, i * 20, 320, 20, col([1, 1, 1], .42 + i * .06)); for (let i = 0; i < 7; i++) { const x = ((i * 61 - t * .25) % 420 + 420) % 420 - 60, h = 34 + i * 29 % 40; for (let j = 0; j < 8; j++) r(x + j * 4, 150 - h + j * h / 8, 74 - j * 8 + 0, h, col([.04, .1, .3], .3)); }
  for (let i = 0; i < 22; i++) { const x = i * 16 - t % 32, y = 148; if ((i + (t / 32 | 0) * 2) % 19 > 16) continue; r(x, y, 16, 32, i % 2 ? col([1, 1, 1], .25) : col([0, .05, .2], .35)); r(x, y, 16, 4, '#b7f03c'); }
  for (let i = 0; i < 4; i++) { const x = ((i * 97 - t) % 388 + 388) % 388 - 30; r(x, 96 - i % 2 * 18, 36, 8, '#fff'); r(x + 2, 104 - i % 2 * 18, 32, 3, col([0, 0, .2], .5)); r(x + 14, 78 - i % 2 * 18 + Math.sin(t * .1 + i) * 2, 7, 9, '#ffd21f'); }
  const y = 132 - Math.abs(Math.sin(t * .045)) * 44; r(92, y, 14, 12, '#ee2b33'); r(96, y - 5, 5, 5, '#ee2b33'); r(101, y + 3, 3, 3, INK); r(94, y + 12, 4, 4, '#22c3ee'); r(100, y + 12, 4, 4, '#22c3ee'); for (let i = 0; i < 3; i++) r(8 + i * 11, 8, 8, 7, '#ee2b33');
}
function scene(g, t) { const c = Object.assign(document.createElement('canvas'), { width: 320, height: 180 }); world2(g, t, c.getContext('2d')); return c.toDataURL(); }
const paintRun = () => world2(RUN.g, RUN.t, RUN.cv.getContext('2d'));
function startRun() { RUN.g = game(); RUN.t = 0; paintRun(); open('run'); RUN.cv.className = 'on'; }
const fold = (rev) => { if (RED || !handQuad.length) return null; const xs = handQuad.map((p) => p[0]), ys = handQuad.map((p) => p[1]), w = Math.max(...xs) - Math.min(...xs), x = Math.min(...xs) + w / 2, y = Math.min(...ys) + (Math.max(...ys) - Math.min(...ys)) * .45; return RUN.cv.animate([{ transform: 'none' }, { transform: `translate(${x - innerWidth / 2}px,${y - innerHeight / 2}px) rotate(-2deg) scale(${w / innerWidth})` }], { duration: 420, easing: 'cubic-bezier(.6,0,.2,1)', direction: rev ? 'reverse' : 'normal' }); };
function pause() { open('pause'); const a = fold(); if (a) a.onfinish = () => { if (tip() && tip().name !== 'run') RUN.cv.className = ''; }; else RUN.cv.className = ''; }
function resume() { while (tip() && tip().name !== 'run') shut(); RUN.cv.className = 'on'; fold(1); J.jaw.v += 6; J.py.v -= 4; }

// ---- the shark in front of a screen ------------------------------------------------------------------------------------------------
const asleep = () => stack.some((l) => l.sleep) && tip().name !== 'run';
const deskHold = () => mm(fm(base0), camM(CAM.desk), at(1660, 470, 4 * HD), RY(-.5), RX(-.03), RZ(.07), S(HD), T(0, -.69, 0));
const SLEEP = { py: .5, lean: .16, roll: -.1, hx: .24, hy: .12, hz: -.24, jaw: .1, lx: -.3, rx: .3, lz: .7, rz: .66, lp: .1, rp: .1, ax: -.5, ay: .28, az: .5, ty: .2 };
function gaze() { // it looks at what is chosen
  const e = tip() && tip().at2; if (!e || !desk()) return; const r = e.getBoundingClientRect(); J.hy.to = -.95 + .75 * clamp((r.x + r.width / 2) / innerWidth / .6, 0, 1); J.hx.to = -.12 + .5 * clamp((r.y + r.height / 2) / innerHeight, 0, 1); lookX = -1;
}

// ---- focus, by where things are on the screen -----------------------------------------------------------------------------------------
const items = (l) => { const s = l.scope && l.el.querySelector(l.scope); return [...(s || l.el).querySelectorAll('[data-a]')]; }, argOf = (e) => { const s = e.dataset.a, i = s.indexOf(':'); return i < 0 ? [s, ''] : [s.slice(0, i), s.slice(i + 1)]; };
function refresh() {
  const l = tip(); if (!l) return;
  for (let n = 0; n < 2; n++) {
    const h = l.html(); if (h !== l.last) { const keepY = l.y0 || 0; l.el.innerHTML = l.last = h; l.y0 = keepY; } const it = items(l);
    if (!l.want && l.f === l.ff && l.fa && !(it[l.f] && it[l.f].dataset.a === l.fa)) { const w = it.findIndex((e) => e.dataset.a === l.fa); if (w >= 0) l.f = w; } // the same thing stays chosen when others come or go
    if (l.want) { const w = it.findIndex((e) => (l.want === 'row' ? e.classList.contains('row') : e.dataset.a === l.want)); if (w >= 0) l.f = w; l.want = ''; }
    l.f = clamp(l.f, 0, Math.max(0, it.length - 1)); const e = it[l.f]; l.el.querySelectorAll('.on').forEach((x) => x.classList.remove('on')); if (e) { e.classList.add('on'); if (l.moved) l.moved(argOf(e)); } l.at2 = e; l.ff = l.f; l.fa = e && e.dataset.a; if (l.html() === l.last) break;
  }
  const s = l.el.querySelector('.scroll'); if (s && l.at2 && s.contains(l.at2)) { const e = l.at2, p = s.parentNode.clientHeight, m = 3 * PX.u * 10; l.y0 = clamp(l.y0 || 0, Math.max(0, e.offsetTop + e.offsetHeight + m - p), Math.max(0, e.offsetTop - m)); } if (s) s.style.transform = `translateY(${-(l.y0 || 0)}px)`;
  const b = desk() && l.bubble && l.bubble(); show('#cap', !!b); if (b) { $('#cap h1').textContent = b.title; $('#cap p').innerHTML = `${box2(b.system.color)}${b.system.name}${SET.time === 'Off' ? '' : ', ' + b.playtime}`; fit($('#cap h1'), 4.6, 54); }
  gaze();
}
function step(a) {
  const l = tip(), it = items(l), c = it[l.f]; if (!c) return; const v = a === 'up' || a === 'down', s = a === 'right' || a === 'down' ? 1 : -1, A = c.getBoundingClientRect(); let best = -1, cost = 1e9;
  if (!v && c.dataset.c) { cycle(c.dataset.c, s); return refresh(); } if (!v && l.side && typeof l.side === 'function' && l.side(s, argOf(c))) return refresh();
  it.forEach((e, i) => { if (e === c) return; const B = e.getBoundingClientRect(), d = v ? (B.y + B.height / 2 - A.y - A.height / 2) * s : (B.x + B.width / 2 - A.x - A.width / 2) * s, gap = v ? Math.max(0, B.x - A.right, A.x - B.right) : Math.max(0, B.y - A.bottom, A.y - B.bottom), off = v ? Math.abs(B.x + B.width / 2 - A.x - A.width / 2) : Math.abs(B.y + B.height / 2 - A.y - A.height / 2); if (d < (v ? A.height : A.width) * .3) return; const k = d + gap * 4 + off * .35 + (!v && gap > 0 ? 400 : 0); if (k < cost) { cost = k; best = i; } });
  if (best < 0 || cost > 1e8) { J.hy.v += v ? 0 : s * 3; J.hx.v += v ? s * 3 : 0; return; } l.f = best; HH.kick.v += (v ? .6 : s) * 2.2; J.py.v -= .9; refresh(); words();
}
function layerAct(a) {
  const l = tip(); if (l.any) return l.press(a); if ((a === 'l1' || a === 'r1') && !l.full && !l.over && !l.setup && !l.mid && l.name !== 'first') { clear(); return act(a); } if (l.full) { if (a === 'b' || a === 'start') pause(); return; }
  if (a === 'up' || a === 'down' || a === 'left' || a === 'right') return step(a);
  if (a === 'b') { if (!l.b || l.b() === true) { const bk = l.name === 'grid' && l.from; shut(l); if (bk && (view !== bk.view || root !== bk.root)) go(bk.view, bk.root); return; } } else if (a === 'a') { const e = items(l)[l.f]; if (!e) return; if (e.dataset.off != null) { J.hy.v += 9; return; } l.on(...argOf(e)); }
  else if (a === 'y' && l.y) l.y(); else if (a === 'y' && l.game && l.game() && l.name !== 'options') return open('options', { g: l.game() }); else if (a === 'x' && l.x) l.x(); else if (a === 'start' && l.start) l.start(); else return;
  if (tip() === l) { refresh(); words(); }
}
const CAPS = { PlayStation: { A: '✕', B: '○', X: '□', Y: '△', '+': 'Options' }, Xbox: { '+': '≡' } }, cap = (b) => (CAPS[SET.btn] || {})[b] || b;
const layerHints = () => { const l = tip(); return l && l.hints ? l.hints() : []; };

// ---- keys, the mouse, and what runs along ------------------------------------------------------------------------------------------------
function call(a) { if (!ready || inIntro() || playT >= 0) return; if (a === 'start' && tip()) return layerAct('start'); if (tip() && (a === 'start' || desk())) return; if (tip()) clear(); open(a === 'start' ? 'settings' : 'search'); }
addEventListener('keydown', (e) => {
  const l = tip(), c = e.ctrlKey || e.metaKey, own = () => { e.preventDefault(); e.stopImmediatePropagation(); };
  if (c && e.key === 'f') { own(); return call('search'); } if (c && e.key === ',') { own(); return call('start'); } if (c || e.altKey) return;
  if (l && l.type) { if (e.key === 'Enter' && !items(l)[l.f].dataset.a.startsWith('game')) { own(); if (!e.repeat) { l.enter(); if (tip() === l) { refresh(); words(); } } } else if (e.key === 'Backspace') { own(); l.del(l); refresh(); } else if (e.key.length === 1) { own(); l.text = (l.text + e.key).slice(0, 40); refresh(); words(); } }
}, true);
addEventListener('paste', (e) => { const l = tip(); if (l && l.type) { l.text = (l.text + e.clipboardData.getData('text').trim()).slice(0, 40); refresh(); } });
addEventListener('mousemove', (e) => { const l = tip(); if (!l || !e.movementX && !e.movementY) return; const b = e.target.closest && e.target.closest('[data-a]'), i = b ? items(l).indexOf(b) : -1; if (i >= 0 && i !== l.f) { l.f = i; refresh(); words(); } });
addEventListener('click', (e) => {
  const h = e.target.closest('[data-open]'); if (h) { e.stopImmediatePropagation(); return call(h.dataset.open); } const l = tip(); if (!l || !ready) return; if (e.target.closest('nav')) return clear(); e.stopImmediatePropagation(); if (l.full) return pause();
  const b = e.target.closest('[data-a]'), i = b ? items(l).indexOf(b) : -1; if (i >= 0) { l.f = i; refresh(); layerAct('a'); } else if (l.side === 1 && !e.target.closest('.lay')) layerAct('b');
}, true);
addEventListener('contextmenu', (e) => { e.preventDefault(); if (ready && playT < 0) act('y'); });
addEventListener('wheel', (e) => { const l = tip(); if (l && l.el.querySelector('.scroll') && e.timeStamp - (l.wh || 0) > 90) { l.wh = e.timeStamp; step(e.deltaY > 0 ? 'down' : 'up'); } });
let padWas = {};
PX.loop((dt) => {
  if (!ready) return; for (const p of (navigator.getGamepads && navigator.getGamepads()) || []) if (p) for (const [i, a] of [[9, 'start'], [10, 'search'], [16, 'guide']]) { const on = p.buttons[i] && p.buttons[i].pressed; if (on && !padWas[i]) a === 'guide' ? tip() && tip().full && pause() : call(a); padWas[i] = on; }
  const l = tip(); if (l && l.get) { l.p = Math.min(1, l.p + dt / 3); refresh(); if (l.p === 1) { READY.add(l.arg.g.system.id); shut(l); play(); } } if (l && l.full) { RUN.t += RED ? 0 : dt * 60; paintRun(); } if (l && l.name === 'setup' && l.step === 3 && l.prog < 1) { l.prog = Math.min(1, l.prog + dt / 5); refresh(); if (l.prog === 1) { jump(.6, .5); words(); } }
});

// ?screen=<name> opens one screen at once, for the overview
const find = (id) => PX.games.find((g) => g.id === id), asked = (id) => { shelf = lists.findIndex((l) => l.games.includes(find(id))); const l = lists[shelf]; l.idx = l.games.indexOf(find(id)); l.o.forEach((o, k) => o.set(k - l.idx)); levels(); aimBase(); words(); }, setupAt = (n) => { const l = open('setup'); l.step = n; if (n === 3) l.prog = .001; l.want = 'go'; refresh(); words(); }, paused = () => { startRun(); RUN.t = 330; paintRun(); pause(); }, setTo = (n) => { const l = open('settings'); l.want = 'sec:' + n; refresh(); layerAct('a'); };
const SCREENS = { grid: () => act('x'), sort: () => { act('x'); act('x'); }, search: () => { const l = open('search'); l.text = 'o'; refresh(); }, options: () => act('y'), saves: () => open('load', { g: game() }), delete: () => open('wipe', { g: game() }), artwork: () => open('art', { g: game() }), rename: () => open('name', { g: game() }), pause: paused, slots: () => { paused(); open('save'); }, restart: () => { paused(); tip().on('again'); }, settings: () => open('settings'), display: () => setTo(6), controls: () => setTo(4), home: () => setTo(5), key: () => open('api'), pad: () => open('pad'), setup: () => open('setup'), emulators: () => setupAt(1), folders: () => setupAt(2), cores: () => setupAt(3), covers: () => setupAt(4), empty: () => open('first'), missing: () => { asked('meridian'); act('a'); }, core: () => { asked('mirror'); act('a'); } };
const wanted = SCREENS[ASK.get('screen')]; if (wanted) { const wait = () => (ready ? setTimeout(wanted, 60) : setTimeout(wait, 30)); wait(); }
