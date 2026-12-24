// Screenshots of a prototype in headless Chromium, with key presses, page errors and the frame rate.
//   node tools/shot.mjs 01-abyss.html <out dir> [--size 1920x1080] [--hash home] [--reduce] [--steps "wait:3500 shot:home right right wait:700 shot:moved r1 wait:900 shot:systems"]
// With --clock the page's animation stands still and only tick:<ms> moves it, 1/60 s at a time, so a jump can be looked at picture by picture.
// Steps: wait:<ms>, tick:<ms>, shot:<name>, fps, move:<x>,<y>, click:<x>,<y>, eval:<js without spaces>, or an action: left right up down a b x y l1 r1.
import { spawn } from 'node:child_process';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync, readdirSync } from 'node:fs';
import { homedir, tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
const args = process.argv.slice(2);
const opt = (n, d) => (args.includes('--' + n) ? args[args.indexOf('--' + n) + 1] : d);
const [file, out] = args;
const [w, h] = opt('size', '1920x1080').split('x').map(Number);
const hash = opt('hash', '');
const steps = opt('steps', 'wait:4000 shot:home fps right right right wait:900 shot:moved down wait:900 shot:shelf2 r1 wait:1200 shot:systems right right right wait:900 shot:systems2 l1 wait:900 a wait:1200 shot:details').split(' ');
const pw = join(homedir(), '.cache/ms-playwright');
const dir = readdirSync(pw).find((d) => d.startsWith('chromium_headless_shell'));
const bin = process.env.CHROME || join(pw, dir, 'chrome-headless-shell-linux64/chrome-headless-shell');
const prof = mkdtempSync(join(tmpdir(), 'px-shot-'));
const chrome = spawn(bin, ['--remote-debugging-port=0', '--user-data-dir=' + prof, '--hide-scrollbars', '--allow-file-access-from-files', '--use-angle=gl-egl','--ignore-gpu-blocklist','--enable-gpu-rasterization', `--window-size=${w},${h}`, 'about:blank'], { stdio: ['ignore', 'ignore', 'pipe'] });
const done = (c) => { chrome.once('exit', () => { rmSync(prof, { recursive: true, force: true, maxRetries: 5 }); process.exit(c); }); chrome.kill('SIGKILL'); };
setTimeout(() => { console.log('TIMEOUT'); done(1); }, 100000).unref();
const port = await new Promise((ok) => { let s = ''; chrome.stderr.on('data', (d) => { s += d; const m = s.match(/127\.0\.0\.1:(\d+)/); if (m) ok(m[1]); }); });
const page = (await (await fetch(`http://127.0.0.1:${port}/json`)).json()).find((t) => t.type === 'page');
const ws = new WebSocket(page.webSocketDebuggerUrl);
await new Promise((ok) => (ws.onopen = ok));
let id = 0; const wait = new Map(); let errors = 0;
ws.onmessage = (m) => {
  const d = JSON.parse(m.data);
  if (d.id) { wait.get(d.id)?.(d.result || d); wait.delete(d.id); }
  if (d.method === 'Runtime.exceptionThrown') { errors++; const e = d.params.exceptionDetails; console.log('ERROR', e.exception?.description?.split('\n').slice(0, 3).join(' | ') || e.text); }
  if (d.method === 'Runtime.consoleAPICalled' && d.params.type === 'error') { errors++; console.log('console.error', d.params.args.map((a) => a.value).join(' ')); }
  if (d.method === 'Log.entryAdded' && d.params.entry.level === 'error') { errors++; console.log('LOG', d.params.entry.text, d.params.entry.url || ''); }
};
const cdp = (method, params = {}) => new Promise((ok) => { wait.set(++id, ok); ws.send(JSON.stringify({ id, method, params })); });
const run = async (expression) => (await cdp('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true })).result?.value;
const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));
const K = { left: 'ArrowLeft', right: 'ArrowRight', up: 'ArrowUp', down: 'ArrowDown', a: 'Enter', b: 'Escape', x: 'x', y: 'y', l1: 'q', r1: 'e' };
await cdp('Page.enable'); await cdp('Runtime.enable'); await cdp('Log.enable');
await cdp('Emulation.setDeviceMetricsOverride', { width: w, height: h, deviceScaleFactor: 1, mobile: false });
if (args.includes('--reduce')) await cdp('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-reduced-motion', value: 'reduce' }] });
mkdirSync(out, { recursive: true });
if (args.includes('--clock')) await cdp('Page.addScriptToEvaluateOnNewDocument', { source: `(() => { let q = [], t = 0; window.requestAnimationFrame = (f) => q.push(f); window.__tick = (ms) => { for (let n = Math.round(ms * .06); n-- > 0;) { t += 1000 / 60; const l = q; q = []; l.forEach((f) => f(t)); } }; })()` });
await cdp('Page.navigate', { url: 'file://' + resolve(file.split('?')[0]) + (file.includes('?') ? '?' + file.split('?')[1] : '') + (hash ? '#' + hash : '') });
for (const s of steps) {
  const [k, v] = [s.split(':')[0], s.slice(s.indexOf(':') + 1)];
  if (k === 'wait') await sleep(+v);
  else if (k === 'tick') await run(`__tick(${v})`);
  else if (k === 'shot') { const r = await cdp('Page.captureScreenshot', { format: 'png' }); writeFileSync(join(out, v + '.png'), Buffer.from(r.data, 'base64')); }
  else if (k === 'fps') console.log('frames in 1 s:', await run('new Promise(r=>{let n=0,t=performance.now();const f=()=>{n++;performance.now()-t<1000?requestAnimationFrame(f):r(n)};f()})'));
  else if (k === 'eval') console.log('eval', await run(v));
  else if (k === 'move' || k === 'click') { const [x, y] = v.split(',').map(Number); await cdp('Input.dispatchMouseEvent', { type: 'mouseMoved', x, y }); if (k === 'click') for (const type of ['mousePressed', 'mouseReleased']) await cdp('Input.dispatchMouseEvent', { type, x, y, button: 'left', clickCount: 1 }); }
  else if (K[k]) { for (const type of ['keyDown', 'keyUp']) await cdp('Input.dispatchKeyEvent', { type, key: K[k] }); if (!args.includes('--clock')) await sleep(120); }
  else console.log('unknown step', s);
}
console.log('errors:', errors);
done(0);
