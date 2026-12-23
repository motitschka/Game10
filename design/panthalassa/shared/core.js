/* Shared by the Panthalassa design prototypes: sample library, original covers, input.
   Nothing here draws interface, apart from the small prototype switcher at the very end.
   1rem = 10 design pixels at 1920x1080 and scales with the window. */
(function () {
  'use strict';
  const PX = (window.PX = {});
  const root = document.documentElement;

  // ---- scale -------------------------------------------------------------------------------
  const fit = () => {
    PX.u = Math.min(innerWidth / 1920, innerHeight / 1080);
    root.style.fontSize = PX.u * 10 + 'px';
  };
  fit();
  addEventListener('resize', fit);
  PX.reduce = matchMedia('(prefers-reduced-motion: reduce)').matches;

  // #home, #systems or #details opens that view at once, without the intro (for screenshots).
  // ?auto plays by itself (for the gallery's previews).
  const hash = location.hash.slice(1).split('&')[0];
  PX.view = ['home', 'systems', 'details'].includes(hash) ? hash : 'home';
  PX.auto = new URLSearchParams(location.search).has('auto');
  PX.skipIntro = !!hash || PX.reduce;

  // ---- small helpers -----------------------------------------------------------------------
  PX.rng = (seed) => () => {
    seed = (seed + 0x6d2b79f5) | 0;
    let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
  PX.lerp = (a, b, t) => a + (b - a) * t;
  PX.clamp = (v, a, b) => Math.max(a, Math.min(b, v));
  // Frame-rate independent follow: x = PX.follow(x, target, 8, dt)
  PX.follow = (x, to, speed, dt) => to + (x - to) * Math.exp(-speed * dt);
  // PX.loop((dt, t) => ...) in seconds; dt is capped; stops while the tab is hidden.
  PX.loop = (fn) => {
    let last = 0;
    const step = (now) => {
      const dt = Math.min((now - (last || now)) / 1000, 0.05);
      last = now;
      fn(dt, now / 1000);
      requestAnimationFrame(step);
    };
    requestAnimationFrame(step);
  };
  // A canvas that fills its box: const c = PX.canvas(el, 1.5); c.ctx, c.w, c.h are in CSS pixels.
  PX.canvas = (el, maxRatio = 1.5) => {
    const c = { el, ctx: el.getContext('2d'), w: 0, h: 0 };
    const size = () => {
      const r = Math.min(devicePixelRatio || 1, maxRatio);
      c.w = el.clientWidth || innerWidth;
      c.h = el.clientHeight || innerHeight;
      el.width = Math.round(c.w * r);
      el.height = Math.round(c.h * r);
      c.ctx.setTransform(r, 0, 0, r, 0, 0);
      if (c.onsize) c.onsize(c.w, c.h);
    };
    size();
    addEventListener('resize', size);
    return c;
  };
  PX.clock = (el) => {
    const set = () => (el.textContent = new Date().toTimeString().slice(0, 5));
    set();
    setInterval(set, 5000);
  };

  // ---- Systems, in System Order ------------------------------------------------------------
  PX.systems = [
    ['nes', 'NES', 'Nintendo', 1986, '#C62828', 14], ['gb', 'Game Boy', 'Nintendo', 1990, '#7A9A12', 11],
    ['snes', 'SNES', 'Nintendo', 1992, '#6A4C9C', 23], ['n64', 'Nintendo 64', 'Nintendo', 1997, '#1E9E57', 12],
    ['gbc', 'Game Boy Color', 'Nintendo', 1998, '#D4A017', 8], ['gba', 'Game Boy Advance', 'Nintendo', 2001, '#4B3FA8', 19],
    ['gc', 'GameCube', 'Nintendo', 2002, '#6A3FB5', 9], ['nds', 'Nintendo DS', 'Nintendo', 2005, '#7D8898', 17],
    ['wii', 'Wii', 'Nintendo', 2006, '#1F9FD6', 10], ['3ds', 'Nintendo 3DS', 'Nintendo', 2011, '#C9302C', 13],
    ['wiiu', 'Wii U', 'Nintendo', 2012, '#0A8FBF', 4], ['switch', 'Switch', 'Nintendo', 2017, '#E60012', 16],
    ['switch2', 'Switch 2', 'Nintendo', 2025, '#E8590C', 2], ['ps1', 'PlayStation', 'Sony', 1995, '#8C8C96', 21],
    ['ps2', 'PlayStation 2', 'Sony', 2000, '#2B4BB8', 18], ['psp', 'PSP', 'Sony', 2005, '#4A5160', 7],
    ['ps3', 'PlayStation 3', 'Sony', 2007, '#3A3F4B', 6], ['ps4', 'PlayStation 4', 'Sony', 2013, '#1B4FA0', 5],
    ['ps5', 'PlayStation 5', 'Sony', 2020, '#5B7FBF', 1],
  ].map(([id, name, maker, year, color, count]) => ({ id, name, maker, year, color, count }));
  const sys = Object.fromEntries(PX.systems.map((s) => [s.id, s]));

  // ---- covers: 600x900, all original --------------------------------------------------------
  const svg = (body, defs = '') =>
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 600 900" width="600" height="900"><defs>${defs}</defs>${body}</svg>`;
  const lin = (id, a, b, c) =>
    `<linearGradient id="${id}" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="${a}"/>${c ? `<stop offset=".55" stop-color="${b}"/>` : ''}<stop offset="1" stop-color="${c || b}"/></linearGradient>`;
  const T = (t, x, y, s, f, o = '') =>
    `<text x="${x}" y="${y}" font-size="${s}" fill="${f}" ${/font-family/.test(o) ? '' : 'font-family="Arial Black,Inter,Arial,sans-serif"'} ${/font-weight/.test(o) ? '' : 'font-weight="900"'} ${o}>${t}</text>`;
  const rep = (n, f) => Array.from({ length: n }, (_, i) => f(i)).join('');
  const stars = (n, seed, c = '#fff', maxY = 900) => {
    const r = PX.rng(seed);
    return rep(n, () => `<circle cx="${(r() * 600) | 0}" cy="${(r() * maxY) | 0}" r="${(r() * 2.6 + 0.6).toFixed(1)}" fill="${c}" opacity="${(r() * 0.7 + 0.3).toFixed(2)}"/>`);
  };
  const ridge = (seed, y, amp, step, fill) => {
    const r = PX.rng(seed);
    let d = `M0 900V${y}`;
    for (let x = 0; x <= 600 + step; x += step) d += `L${x} ${(y - r() * amp) | 0}`;
    return `<path d="${d}V900Z" fill="${fill}"/>`;
  };
  const serif = 'font-family="Georgia,serif"';
  const mid = 'text-anchor="middle"';

  const art = {
    comet: () => svg(`<rect width="600" height="900" fill="url(#a)"/>${stars(90, 4)}
      <path d="M600 60 210 520l60 66Z" fill="#ffd166" opacity=".9"/><path d="M600 150 232 548l22 24Z" fill="#fff" opacity=".85"/>
      <circle cx="222" cy="566" r="74" fill="#ff7b54"/><circle cx="204" cy="546" r="46" fill="#ffd9a0"/>
      <circle cx="96" cy="250" r="54" fill="#6d5bd0"/><ellipse cx="96" cy="250" rx="98" ry="16" fill="none" stroke="#b9a8ff" stroke-width="9" transform="rotate(-18 96 250)"/>
      ${T('COMET', 40, 760, 118, '#fff', 'textLength="520" lengthAdjust="spacingAndGlyphs"')}${T('COURIER', 40, 846, 82, '#ffd166', 'textLength="520" lengthAdjust="spacingAndGlyphs"')}`, lin('a', '#1b1147', '#5b2a86', '#c2456b')),
    moss: () => svg(`<rect width="600" height="900" fill="#dfe7b8"/><circle cx="300" cy="380" r="250" fill="#f6f2cf"/>
      ${ridge(8, 560, 160, 60, '#9db76a')}${ridge(12, 660, 120, 44, '#5f8a45')}
      <path d="M210 640V420q0-110 90-110t90 110v220Z" fill="#2f4d33"/><path d="M228 420q0-92 72-92t72 92v26H228Z" fill="#6e9a4e"/>
      <rect x="246" y="410" width="108" height="26" rx="13" fill="#12210f"/><circle cx="276" cy="423" r="7" fill="#f9f3b0"/><circle cx="324" cy="423" r="7" fill="#f9f3b0"/>
      <path d="M430 250l16 0 0 330-16 26-16-26V250Z" fill="#e9eede"/><path d="M388 560h84v18h-84Z" fill="#8a5a2b"/>
      <path d="M300 310q-20-70 40-96 22 50-40 96Z" fill="#8fc15a"/><rect y="700" width="600" height="200" fill="#1f3524"/>
      ${T('Moss Knight', 300, 822, 92, '#e8f0c4', mid + ' ' + serif)}`),
    harrier: () => svg(`<rect width="600" height="900" fill="#0a0713"/>${rep(16, (i) => `<path d="M${300 + (i - 7.5) * 26} 520L${300 + (i - 7.5) * 190} 900" stroke="#ff2e88" stroke-width="3" opacity=".7"/>`)}
      ${rep(9, (i) => `<path d="M0 ${524 + i * i * 5.2}H600" stroke="#ff2e88" stroke-width="3" opacity=".7"/>`)}
      <rect y="300" width="600" height="222" fill="url(#a)"/><path d="M300 210 540 470 330 430 300 500 270 430 60 470Z" fill="#eafcff"/><path d="M300 210 330 430 300 500 270 430Z" fill="#19d3ff"/>
      ${T('NEON', 300, 130, 128, '#19d3ff', mid + ' font-style="italic"')}${T('HARRIER', 300, 850, 104, '#fff', mid + ' font-style="italic" textLength="530" lengthAdjust="spacingAndGlyphs"')}`, lin('a', '#0a0713', '#3b1161', '#ff5e62')),
    orchard: () => svg(`<rect width="600" height="900" fill="#c8553d"/><rect x="28" y="28" width="544" height="844" fill="none" stroke="#f3d9b1" stroke-width="6"/>
      ${[[300, 400, 190, 20, '#f3d9b1'], [470, 590, 96, 12, '#588b8b'], [128, 596, 88, 11, '#2d3047']].map(([x, y, r, n, c]) => `<g fill="${c}">${rep(n, (i) => `<rect x="${x - r * 0.09}" y="${y - r * 1.16}" width="${r * 0.18}" height="${r * 0.3}" transform="rotate(${(360 / n) * i} ${x} ${y})"/>`)}<circle cx="${x}" cy="${y}" r="${r}"/></g><circle cx="${x}" cy="${y}" r="${r * 0.62}" fill="#c8553d"/><circle cx="${x}" cy="${y}" r="${r * 0.2}" fill="${c}"/>`).join('')}
      <path d="M300 470V350q-70-10-70-80 70 0 70 66 0-90 84-96 0 92-84 104" fill="#2d3047"/>
      ${T('The Clockwork', 300, 762, 62, '#f3d9b1', mid + ' ' + serif + ' font-style="italic"')}${T('ORCHARD', 300, 838, 84, '#fff', mid + ' ' + serif + ' letter-spacing="8"')}`),
    dune: () => svg(`<rect width="600" height="900" fill="#f7b32b"/><circle cx="430" cy="250" r="120" fill="#fff3d6"/>
      <path d="M0 480Q200 380 600 500V900H0Z" fill="#e4572e"/><path d="M0 610Q330 480 600 640V900H0Z" fill="#a8321e"/><path d="M0 740Q240 640 600 760V900H0Z" fill="#4a1410"/>
      <g fill="#1a0a08"><rect x="140" y="520" width="160" height="34" rx="10"/><rect x="184" y="492" width="74" height="34" rx="8"/><circle cx="172" cy="560" r="26"/><circle cx="270" cy="560" r="26"/></g>
      <g fill="#f7b32b" opacity=".8"><rect x="20" y="540" width="96" height="8"/><rect x="48" y="560" width="68" height="8"/></g>
      ${T('DUNE', 36, 150, 150, '#4a1410')}${T('RUNNER', 40, 222, 66, '#4a1410', 'letter-spacing="10"')}${T('88', 400, 862, 150, '#f7b32b')}`),
    starling: () => svg(`<rect width="600" height="900" fill="url(#a)"/>${stars(40, 9, '#fff', 500)}
      <path d="M90 700V420h70v-70l60-70 60 70v70h40V300l80-110 80 110v400Z" fill="#33316b"/>
      ${rep(9, (i) => `<rect x="${112 + (i % 5) * 84}" y="${470 + ((i / 5) | 0) * 96}" width="30" height="50" rx="15" fill="#ffe08a"/>`)}
      <g fill="none" stroke="#fff" stroke-width="9" stroke-linecap="round"><path d="M70 220q30-34 52 0 22-34 52 0"/><path d="M210 130q22-26 40 0 18-26 40 0"/><path d="M470 90q18-20 32 0 14-20 32 0"/></g>
      <rect y="690" width="600" height="210" fill="#fff"/>${T('Starling', 300, 792, 104, '#e4577f', mid)}${T('ACADEMY', 300, 852, 50, '#33316b', mid + ' letter-spacing="22"')}`, lin('a', '#7ea8f8', '#f7a8c4', '#ffe3b8')),
    lantern: () => svg(`<rect width="600" height="900" fill="#12100e"/><circle cx="300" cy="440" r="360" fill="url(#g)"/>
      <path d="M210 330h180l30 60v190l-40 50H220l-40-50V390Z" fill="none" stroke="#c9b89a" stroke-width="16"/><path d="M240 330q0-90 60-90t60 90" fill="none" stroke="#c9b89a" stroke-width="12"/>
      <path d="M300 410q70 80 0 170-70-90 0-170Z" fill="#ffb347"/><path d="M300 480q34 40 0 90-34-50 0-90Z" fill="#fff4cf"/>
      <g stroke="#c9b89a" stroke-width="8"><path d="M240 340V622M360 340V622"/></g>${ridge(31, 800, 60, 30, '#060504')}
      ${T('IRON LANTERN', 300, 820, 68, '#e9dcc3', mid + ' ' + serif + ' textLength="500" lengthAdjust="spacingAndGlyphs"')}`, `<radialGradient id="g"><stop offset="0" stop-color="#ff8c1a" stop-opacity=".9"/><stop offset="1" stop-color="#12100e" stop-opacity="0"/></radialGradient>`),
    dragon: () => svg(`<rect width="600" height="900" fill="#fff"/><path d="M0 0H600V640L0 760Z" fill="#00a6a6"/>
      <path d="M110 520 260 300 330 420Z" fill="#ff6b6b"/><path d="M260 300 330 420 480 250Z" fill="#ff9e7a"/><path d="M480 250 330 420 470 470Z" fill="#e23e57"/><path d="M330 420 230 560 110 520Z" fill="#c92a42"/>
      <path d="M480 250 560 200 520 300Z" fill="#ffd166"/><path d="M260 300 190 130 350 270Z" fill="#fff"/><path d="M350 270 420 90 480 250Z" fill="#dff6f6"/><path d="M110 520 40 600 150 580Z" fill="#ffd166"/>
      ${T('PAPER', 44, 800, 92, '#e23e57')}${T('DRAGON', 44, 872, 78, '#0b3c49')}`),
    velvet: () => svg(`<rect width="600" height="900" fill="#5a0f2e"/>${rep(8, (i) => `<path d="M${-60 + i * 40} 900C${120 + i * 40} 600 ${520 - i * 10} 640 ${380 + i * 26} 300S${300 + i * 34} 60 ${420 + i * 40} -20" fill="none" stroke="${i % 2 ? '#f0486b' : '#ffd9c0'}" stroke-width="18"/>`)}
      <g transform="translate(120 560) rotate(-22)"><rect width="210" height="84" rx="38" fill="#fff"/><rect x="58" y="12" width="78" height="60" rx="18" fill="#1b0a12"/><rect x="0" y="36" width="210" height="12" fill="#f0486b"/></g>
      <rect y="0" width="600" height="176" fill="#5a0f2e"/>${T('VELVET', 40, 96, 92, '#ffd9c0', 'font-style="italic"')}${T('CIRCUIT', 40, 156, 58, '#f0486b', 'font-style="italic" letter-spacing="10"')}`),
    hollow: () => svg(`<rect width="600" height="900" fill="url(#a)"/><circle cx="410" cy="230" r="66" fill="#fff"/>
      <path d="M-40 720 260 240 330 340 380 290 660 720Z" fill="#43597a"/><path d="M260 240 330 340 296 400 250 350 206 410 180 370Z" fill="#fff"/>
      <path d="M260 520q50-80 100 0v180H260Z" fill="#0e1726"/>${ridge(3, 720, 60, 22, '#1f2f48')}${ridge(5, 800, 50, 16, '#0e1726')}
      <g fill="#ffcf56"><circle cx="310" cy="640" r="7"/><path d="M304 650h12v36h-12Z"/></g>
      ${T('HOLLOW', 300, 120, 92, '#0e1726', mid + ' font-family="Helvetica,Arial" font-weight="300" letter-spacing="14"')}${T('PEAK', 300, 860, 60, '#fff', mid + ' font-family="Helvetica,Arial" letter-spacing="44"')}`, lin('a', '#d9e7f2', '#9fb8d1', '#6d88a8')),
    baron: () => svg(`<rect width="600" height="900" fill="#b8c93a"/>${rep(26, (i) => { const r = PX.rng(i + 50); return `<circle cx="${r() * 600}" cy="${r() * 560}" r="${r() * 34 + 10}" fill="none" stroke="#39491b" stroke-width="7" opacity=".45"/>`; })}
      <circle cx="300" cy="440" r="190" fill="#eef4b5" stroke="#26330f" stroke-width="16"/><path d="M190 270h220l-20-110H210Z" fill="#26330f"/><rect x="150" y="262" width="300" height="28" rx="14" fill="#26330f"/>
      <circle cx="236" cy="420" r="20" fill="#26330f"/><circle cx="364" cy="420" r="34" fill="none" stroke="#26330f" stroke-width="12"/><circle cx="364" cy="420" r="14" fill="#26330f"/>
      <path d="M210 510q45-46 90 0 45-46 90 0-45 40-90 8-45 32-90-8Z" fill="#26330f"/><rect y="690" width="600" height="210" fill="#26330f"/>
      ${T('BUBBLE', 300, 786, 96, '#d9e86a', mid)}${T('BARON', 300, 868, 82, '#fff', mid + ' letter-spacing="12"')}`),
    mirror: () => svg(`<rect width="600" height="450" fill="#f2efe9"/><rect y="450" width="600" height="450" fill="#17161a"/>
      <g transform="translate(110 0)"><path d="M300 90 380 330 340 450H260L220 330Z" fill="#17161a"/><path d="M300 810 380 570 340 450H260L220 570Z" fill="#f2efe9"/><circle cx="300" cy="140" r="52" fill="#d62839"/><circle cx="300" cy="760" r="52" fill="#d62839"/>
      <path d="M380 330 560 120" stroke="#17161a" stroke-width="12"/><path d="M220 570 40 780" stroke="#f2efe9" stroke-width="12"/></g>
      ${T('MIR', 34, 340, 100, '#17161a')}${T('ROR', 34, 430, 100, '#17161a')}${T('DUEL', 34, 545, 100, '#f2efe9', 'textLength="250" lengthAdjust="spacingAndGlyphs"')}`),
    owl: () => svg(`<rect width="600" height="900" fill="#274472"/><circle cx="300" cy="360" r="236" fill="#fbe8a6"/><path d="M130 640V330q0-150 170-150t170 150v310q-170 90-340 0Z" fill="#8a5a44"/>
      <path d="M150 250 170 130 260 190ZM450 250 430 130 340 190Z" fill="#8a5a44"/><circle cx="232" cy="330" r="64" fill="#fff"/><circle cx="368" cy="330" r="64" fill="#fff"/><circle cx="240" cy="334" r="30" fill="#1b2a41"/><circle cx="360" cy="334" r="30" fill="#1b2a41"/>
      <path d="M280 380h40l-20 44Z" fill="#f4976c"/><rect x="200" y="470" width="200" height="136" rx="8" fill="#fff"/><path d="M200 474l100 78 100-78" fill="none" stroke="#c94c4c" stroke-width="10"/>
      ${T('Owl Post', 300, 822, 116, '#fbe8a6', mid)}`),
    meridian: () => svg(`<rect width="600" height="900" fill="#0f0f12"/><rect x="0" y="0" width="600" height="600" fill="#b3001b"/><circle cx="300" cy="600" r="250" fill="#0f0f12"/>
      ${rep(9, (i) => `<ellipse cx="300" cy="600" rx="${30 * i}" ry="250" fill="none" stroke="#b3001b" stroke-width="4"/>`)}<path d="M282 120h36l10 330h-56Z" fill="#fff"/><path d="M230 430h140l-20 40H250Z" fill="#fff"/>
      <rect y="720" width="600" height="180" fill="#0f0f12"/>${T('RED MERIDIAN', 40, 838, 70, '#fff', 'textLength="520" lengthAdjust="spacingAndGlyphs"')}`),
    golem: () => svg(`<rect width="600" height="900" fill="#ffca3a"/><path d="M0 640H600V900H0Z" fill="#8ac926"/><ellipse cx="300" cy="700" rx="200" ry="30" fill="#5d8f12"/>
      <g stroke="#3d2b1f" stroke-width="12" stroke-linejoin="round"><rect x="170" y="330" width="260" height="270" rx="40" fill="#b08968"/><rect x="200" y="220" width="200" height="150" rx="34" fill="#c9a27e"/><rect x="96" y="380" width="84" height="170" rx="36" fill="#b08968"/><rect x="420" y="380" width="84" height="170" rx="36" fill="#b08968"/><rect x="200" y="590" width="80" height="104" rx="22" fill="#b08968"/><rect x="320" y="590" width="80" height="104" rx="22" fill="#b08968"/></g>
      <circle cx="262" cy="294" r="18" fill="#1982c4"/><circle cx="338" cy="294" r="18" fill="#1982c4"/><path d="M296 220q-30-60 10-90 34 44-10 90Z" fill="#8ac926" stroke="#3d2b1f" stroke-width="9"/>
      ${T('TINY', 300, 120, 84, '#ff595e', mid + ' stroke="#fff" stroke-width="14" paint-order="stroke"')}${T('GOLEM', 300, 838, 130, '#fff', mid + ' stroke="#3d2b1f" stroke-width="18" paint-order="stroke"')}`),
    tram: () => svg(`<rect width="600" height="900" fill="url(#a)"/>${rep(40, (i) => { const r = PX.rng(i * 7 + 1); const x = r() * 600; const y = r() * 900; return `<path d="M${x} ${y}l-9 46" stroke="#cfe3ff" stroke-width="3" opacity=".28"/>`; })}
      ${rep(7, (i) => { const r = PX.rng(i + 91); const h = 200 + r() * 260; return `<rect x="${i * 90 - 14}" y="${600 - h}" width="86" height="${h}" fill="#141b33"/>${rep(6, (k) => (r() > 0.45 ? `<rect x="${i * 90 + 4 + (k % 3) * 22}" y="${624 - h + ((k / 3) | 0) * 54}" width="12" height="22" fill="#ffce73" opacity=".8"/>` : ''))}`; })}
      <rect x="110" y="470" width="380" height="210" rx="26" fill="#d1495b"/><rect x="138" y="500" width="324" height="84" rx="10" fill="#ffe9b0"/><path d="M246 500v84M354 500v84" stroke="#d1495b" stroke-width="10"/><circle cx="160" cy="640" r="16" fill="#fff7d6"/><circle cx="440" cy="640" r="16" fill="#fff7d6"/><path d="M230 470 300 390 370 470" fill="none" stroke="#0b1022" stroke-width="9"/>
      <rect y="680" width="600" height="220" fill="#0b1022"/><path d="M160 690 120 900M440 690 480 900" stroke="#3a4672" stroke-width="7"/>
      ${T('last tram home', 300, 816, 70, '#fff', mid + ' font-family="Helvetica,Arial" font-weight="700"')}`, lin('a', '#1c2541', '#3a506b', '#b56576')),
  };

  // Sample library. The Games are invented; real covers come from SteamGridDB in the app.
  PX.games = [
    ['comet', 'Comet Courier', 'snes', '14 h 20 min', 'Today', 1994, 'bsnes', '2 of 3', '1.5 MB', '#5b2a86'],
    ['hollow', 'Hollow Peak', 'switch', '31 h 05 min', 'Yesterday', 2021, 'swigino', 'none', '3.1 GB', '#43597a'],
    ['lantern', 'Iron Lantern', 'ps2', '22 h 41 min', '20 Dec', 2004, 'LRPS2', '1 of 3', '2.9 GB', '#c96a12'],
    ['owl', 'Owl Post', 'wii', '6 h 12 min', '19 Dec', 2009, 'Dolphin', '3 of 3', '1.2 GB', '#274472'],
    ['moss', 'Moss Knight', 'gba', '9 h 33 min', '17 Dec', 2003, 'mGBA', '2 of 3', '8 MB', '#5f8a45'],
    ['tram', 'Last Tram Home', 'switch', '3 h 48 min', '14 Dec', 2022, 'swigino', 'none', '890 MB', '#b56576'],
    ['harrier', 'Neon Harrier', 'ps1', '11 h 02 min', '12 Dec', 1998, 'Beetle PSX', '1 of 3', '412 MB', '#ff2e88'],
    ['orchard', 'The Clockwork Orchard', 'gc', '17 h 26 min', '9 Dec', 2003, 'Dolphin', '3 of 3', '1.4 GB', '#c8553d'],
    ['dragon', 'Paper Dragon', '3ds', '5 h 59 min', '6 Dec', 2013, 'Azahar', '1 of 3', '740 MB', '#00a6a6'],
    ['dune', 'Dune Runner 88', 'nes', '2 h 17 min', '2 Dec', 1988, 'Mesen', '3 of 3', '256 KB', '#e4572e'],
    ['golem', 'Tiny Golem', 'n64', '19 h 50 min', '28 Nov', 1999, 'Mupen64Plus', '2 of 3', '32 MB', '#d99a00'],
    ['starling', 'Starling Academy', 'nds', '26 h 08 min', '25 Nov', 2007, 'melonDS', '2 of 3', '64 MB', '#e4577f'],
    ['velvet', 'Velvet Circuit', 'ps1', '7 h 44 min', '21 Nov', 1997, 'Beetle PSX', '1 of 3', '530 MB', '#f0486b'],
    ['baron', 'Bubble Baron', 'gb', '1 h 36 min', '18 Nov', 1991, 'SameBoy', '1 of 3', '128 KB', '#8fa31e'],
    ['mirror', 'Mirror Duel', 'psp', '4 h 21 min', '11 Nov', 2008, 'PPSSPP', '2 of 3', '610 MB', '#d62839'],
    ['meridian', 'Red Meridian', 'ps3', '12 h 57 min', '3 Nov', 2011, 'RPCS3', 'none', '9.8 GB', '#b3001b'],
  ].map(([id, title, s, playtime, last, year, core, states, size, color]) => ({
    id, title, system: sys[s], playtime, last, year, core, states, size, color,
    cover: 'data:image/svg+xml,' + encodeURIComponent(art[id]()),
  }));
  const pick = (ids) => ids.split(' ').map((id) => PX.games.find((g) => g.id === id));
  PX.shelves = [
    { name: 'Continue playing', games: PX.games.slice(0, 10) },
    { name: 'Favorites', games: pick('orchard starling comet golem hollow') },
    { name: 'Most played', games: pick('hollow starling lantern golem orchard comet meridian harrier moss velvet') },
    { name: 'Recently added', games: pick('dragon mirror baron tram velvet owl dune meridian moss harrier') },
  ];
  PX.gamesOf = (id) => PX.games.filter((g) => g.system.id === id);

  // ---- input: PX.input((action) => ...) with left right up down a b x y l1 r1 ----------------
  const keys = { ArrowLeft: 'left', ArrowRight: 'right', ArrowUp: 'up', ArrowDown: 'down', Enter: 'a', ' ': 'a', Escape: 'b', Backspace: 'b', x: 'x', y: 'y', q: 'l1', e: 'r1', PageUp: 'l1', PageDown: 'r1' };
  PX.input = (fn) => {
    const send = (a) => fn(a);
    addEventListener('keydown', (e) => {
      if (e.ctrlKey || e.metaKey || e.altKey) return;
      const a = keys[e.key] || keys[e.key.toLowerCase()];
      if (!a) return;
      e.preventDefault();
      if (e.repeat && a.length < 3) return;
      send(a);
    });
    const pad = { 12: 'up', 13: 'down', 14: 'left', 15: 'right', 0: 'a', 1: 'b', 2: 'x', 3: 'y', 4: 'l1', 5: 'r1' };
    const held = {};
    const poll = (now) => {
      for (const p of (navigator.getGamepads && navigator.getGamepads()) || []) {
        if (!p) continue;
        const on = {};
        for (const i in pad) if (p.buttons[i] && p.buttons[i].pressed) on[pad[i]] = 1;
        if (p.axes[0] < -0.55) on.left = 1;
        if (p.axes[0] > 0.55) on.right = 1;
        if (p.axes[1] < -0.55) on.up = 1;
        if (p.axes[1] > 0.55) on.down = 1;
        for (const a of Object.values(pad)) {
          if (!on[a]) delete held[a];
          else if (!held[a]) (held[a] = now + 380), send(a);
          else if (now > held[a] && a.length > 2) (held[a] = now + 110), send(a);
        }
      }
      requestAnimationFrame(poll);
    };
    requestAnimationFrame(poll);
    // Round two steers both of its previews at once.
    addEventListener('message', (e) => { if (e.source === parent && e.origin === location.origin && e.data && e.data.px) send(e.data.px); });
    if (PX.auto) {
      const tour = 'right right right down right right a . b r1 right right right right l1 up .'.split(' ');
      let i = 0;
      setTimeout(() => setInterval(() => { const a = tour[i++ % tour.length]; if (a !== '.') send(a); }, 1300), 2600);
    }
  };

  // ---- prototype switcher: shows when the mouse moves, not part of any design ------------------
  PX.designs = ['06-reef', '09-seafloor', '10-strata', '11-superocean', '13-leviathan', '15-kelp', '16-signals', '17-lagoon', '18-sixteen-bit'];
  if (!PX.auto && window.top === window) {
    const here = PX.designs.findIndex((d) => location.pathname.includes(d));
    if (here >= 0) {
      const n = PX.designs.length;
      const url = (i) => PX.designs[(i + n) % n] + '.html';
      const bar = document.createElement('div');
      bar.id = 'px-switch';
      bar.innerHTML = `<a href="${url(here - 1)}" aria-label="Previous design">&larr;</a><a href="index.html">${here + 1} of ${n} &middot; Round two</a><a href="${url(here + 1)}" aria-label="Next design">&rarr;</a>`;
      const st = document.createElement('style');
      st.textContent = '#px-switch{position:fixed;z-index:99999;top:8px;left:50%;transform:translate(-50%,-120px);display:flex;gap:2px;background:#111;border-radius:99px;padding:4px;font:600 13px/1 system-ui,sans-serif;transition:transform .3s cubic-bezier(.2,.8,.2,1)}#px-switch.on{transform:translate(-50%,0)}#px-switch a{color:#fff;text-decoration:none;padding:9px 14px;border-radius:99px}#px-switch a:hover,#px-switch a:focus-visible{background:#333;outline:none}';
      document.head.append(st);
      addEventListener('DOMContentLoaded', () => document.body.append(bar));
      let timer;
      addEventListener('mousemove', (e) => {
        if (e.clientY > 90) return;
        bar.classList.add('on');
        clearTimeout(timer);
        timer = setTimeout(() => bar.classList.remove('on'), 2200);
      });
      addEventListener('keydown', (e) => {
        if (e.key === '[') location.href = url(here - 1);
        if (e.key === ']') location.href = url(here + 1);
        if (e.key === 'g') location.href = 'index.html';
      });
    }
  }
})();
