// The flock behind the desk and the beat of what runs (web/desk.js) run in node on screens of several paces, for
// tests/flock.rs.
//
// stdin: the text of web/desk.js
// stdout: {"screens": {pace of the screen: {pictures, steps, clock}} over ten seconds, "stopped": what is asked for once
//         the desk is left, "beat": for each of ten seconds, whether what runs shows it, "hidden": the same out of sight,
//         "anew", "after": for a row drawn while the light goes, and after it}

const src = require('fs').readFileSync(0, 'utf8');
const part = (from, to) => { const i = src.indexOf(from), j = src.indexOf(to, i); if (i < 0 || j < 0) throw new Error('not found in the page: ' + from); return src.slice(i, j); };
const flock = part('const FL = {', '// (while a step is looking through the record, a bird'), beat = part('const DK_BEAT = ', '// ---------- the frame: a bar above');

function screen(hz, secs, late = 0) {
  const env = { now: 1000, timers: [], frames: [], pictures: 0, on: true };
  const g = () => new Proxy({}, { get: (_, k) => (k === 'clearRect' ? () => { env.pictures += 1; } : () => {}), set: () => true });
  const el = { isConnected: true, clientWidth: 1728, clientHeight: 1050, hidden: false, getContext: () => (el.g = el.g || g()), getBoundingClientRect: () => ({ left: 0, top: 0, right: 1728, bottom: 1050, width: 1728, height: 1050 }) };
  const w = new Function('env', '$', 'document', 'window', 'store', 'performance', 'getComputedStyle', 'dkSurfOn', 'dkStill', 'setTimeout', 'requestAnimationFrame', flock + '\nconst step = dkFlockStep; let steps = 0; dkFlockStep = (...a) => { steps += 1; return step(...a); };\nreturn { FL, start: dkFlockStart, steps: () => steps };')(
    env, s => (s === '#dkFlock' ? el : null), { hidden: false, addEventListener() {}, querySelector: () => null }, { devicePixelRatio: 2 }, { get: (_, d) => d }, { now: () => env.now }, () => ({ color: '#000' }), () => env.on, () => false,
    (f, ms) => { env.timers.push([env.now + ms, f]); return 1; }, f => { env.frames.push(f); return 1; });
  w.start(); w.start();
  const turn = n => { for (let i = 0; i < n; i++) { env.now += 1000 / hz; for (const t of env.timers.splice(0)) if (t[0] <= env.now) t[1](); else env.timers.push(t); for (const f of env.frames.splice(0)) { f(env.now); env.now += late; } } };
  const t0 = env.now; turn(1); const c0 = w.FL.clock; while (env.now - t0 < secs * 1000) turn(1);
  const out = { pictures: env.pictures, steps: w.steps(), clock: Math.round(w.FL.clock - c0), birds: w.FL.P.length, fit: w.FL.fit };
  env.on = false; turn(20); const n = env.pictures; turn(200);
  return { ...out, after: [env.pictures - n, env.timers.length + env.frames.length] };
}
const out = { screens: {} };
for (const hz of [50, 60, 75, 90, 100, 120, 144, 165, 240]) out.screens[hz] = screen(hz, 10);
out.slow = screen(60, 20, 120); out.slower = screen(60, 20, 62);

// ---- the beat
{
  const row = () => { const r = { on: false, from: '', style: { setProperty: (k, v) => { r.from = k + v; } }, classList: { contains: () => r.on, add: () => { r.on = true; }, remove: () => { r.on = false; } } }; return r; };
  let rows = [row()], now = 50, tick;
  const doc = { hidden: false, querySelectorAll: s => (s === '.dk-now, .dk-pill.live' ? rows : []) };
  const again = new Function('document', 'performance', 'setInterval', 'DK', 'S', 'route', 'dkDrawLive', 'dkTicks', 'dkPace', beat + '\nreturn dkBeat;')(doc, { now: () => now }, f => { tick = f; }, { sent: [] }, null, {}, () => {}, () => '', () => 0);
  const secs = n => Array.from({ length: n }, () => { now += 1000; tick(); return rows[0].on; });
  out.beat = secs(10);
  // (a row drawn anew while the light goes takes it up where it is; one drawn after it waits for the next)
  secs(1); now += 600; rows = [row()]; again(); out.anew = [rows[0].on, rows[0].from]; now += 1400; rows = [row()]; again(); out.after = rows[0].on;
  now -= 1000; secs(4); doc.hidden = true; out.hidden = secs(6);
}
process.stdout.write(JSON.stringify(out));
