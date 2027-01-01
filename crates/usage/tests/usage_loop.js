// The usage plugin's section of 简报 (crates/usage/web/usage.js) drawn as the page draws it (desk.js, dkPlugParts) while
// the deck's answer fails, for tests/page.rs. With a clock of the test's own, a minute of the page is played: the page
// draws 简报 every two seconds as it does while it is open, and whatever the section's script asks for in between. What
// is counted: how many times GET /api/usage was asked (`gets`; `spend`: with spend=1, by the block 「费用」), and how
// many times each section's `load` was called.
//
// stdin: {"web": the page's folder, "usage_js": the plugin's script}
// stdout: {"failing": {...}, "again": {...}, "hostile": {...}}
//
// A name the scripts use that is not given here is an error, as in usage_page.js.

const fs = require('fs');
const input = JSON.parse(fs.readFileSync(0, 'utf8'));
const read = name => fs.readFileSync(input.web + '/' + name, 'utf8');
const line = (src, begins) => {
  const l = src.split('\n').find(l => l.startsWith(begins));
  if (!l) throw new Error('not found in the page: ' + begins);
  return l;
};
const block = (src, begins, end) => {
  const ls = src.split('\n'), i = ls.findIndex(l => l.startsWith(begins));
  if (i < 0) throw new Error('not found in the page: ' + begins);
  const j = ls.findIndex((l, k) => k > i && l === end);
  return ls.slice(i, j + 1).join('\n');
};
const app = read('app.js'), desk = read('desk.js');
// (the page's own: escaping, the words, what a draw is drawn from, and the sections built-in plugins add)
const real = [
  line(app, 'const esc = '), line(app, 'const tt = '), line(app, 'const sig = '), line(app, 'let downAt = '), line(app, 'function underPress('), line(app, 'function draw('),
  line(desk, 'const DKPLUG = '), ...desk.split('\n').filter(l => l.startsWith('const DKPLUG_')), line(desk, 'const DK_CTRL = '), line(desk, 'const dkCtrl = '), block(desk, 'function dkKeepFocus(', '}'), block(desk, 'function dkPlugParts(', '}'),
].join('\n');

// ---------- the world the scripts are given ----------
let clock = 1_700_000_000_000;
Date.now = () => clock;
globalThis.setInterval = () => 1;
globalThis.clearInterval = () => {};
const listeners = [];
const el = () => ({ dataset: {}, innerHTML: '' });
const box = { kids: [], get children() { return this.kids; }, insertBefore(k, at) { this.kids.splice(this.kids.indexOf(at), 0, k); }, querySelector(sel) { const m = /data-plug-part="([^"]+)"/.exec(sel); return (m && this.kids.find(k => k.dataset.plugPart === m[1])) || null; }, appendChild(k) { this.kids.push(k); } };
const counts = { gets: 0, spend: 0, renders: 0, loads: 0 };
let answer = null;  // (what GET /api/usage gives: null, as dkGet has it when the deck answers 503 or 404 or is not there)
const given = {
  window: { addEventListener() {}, drawSettings() {} },
  document: { hidden: false, visibilityState: 'visible', hasFocus: () => true, addEventListener: (type, f) => listeners.push({ type, f }), querySelector: () => null, createElement: el },
  store: { get: (k, d) => d, set() {} },
  S: {}, route: { name: 'review' }, pane: 'models', LANG: 'zh', fgShows: () => true,
  phone: () => false,
  stayPut: (at, fn) => fn(),  // (nothing scrolls here)
  // (an answer comes a turn of the event loop later, as an answer from the deck does)
  dkGet: path => new Promise(res => setImmediate(() => { if (String(path).includes('spend=1')) counts.spend++; else counts.gets++; res(answer); })),
  api: async () => ({ ok: true }), toast() {}, drawSettings() {}, $: () => ({ hidden: true }),
  console,
  // (简报 drawn: what kDrawReview does for what plugins add below the report; and 「统计」, as figures.js does)
  render: () => { counts.renders++; given.dkPlugParts('review', box); given.dkPlugParts('figures', box); },
};
const world = new Proxy(given, {
  has: (t, k) => typeof k === 'string' && !(k in globalThis),
  get: (t, k) => {
    if (k === Symbol.unscopables) return undefined;
    if (!(k in t)) throw new ReferenceError(`the page uses ${String(k)}, which this test does not give it`);
    return t[k];
  },
  set: (t, k, v) => { t[k] = v; return true; },
});
given.__text = "'use strict';\n" + real + '\n' + fs.readFileSync(input.usage_js, 'utf8')
  + '\nglobalThis.__F = { dkPlugParts, US, parts: DKPLUG.parts };';
with (world) { eval(__text); }
const F = globalThis.__F;
given.dkPlugParts = F.dkPlugParts;
const html = () => (box.kids.find(k => k.dataset.plugPart === 'usage') || {}).innerHTML || '';
const click = sel => { const target = { closest: s => (s.split(',').some(x => x.trim() === sel) ? { dataset: { usAgain: '' } } : null) }; for (const l of listeners.filter(l => l.type === 'click')) l.f({ target }); };

// (MS of the test's clock played in steps of 100 ms, a turn of the event loop each; 简报 drawn every two seconds)
const play = ms => new Promise(done => {
  const end = clock + ms;
  let next = clock, turns = 0;
  const step = () => {
    if (clock >= end || ++turns > 5000) return done();
    clock += 100;
    if (clock >= next) { next += 2000; given.render(); }
    setImmediate(step);
  };
  setImmediate(step);
});
const snap = () => ({ ...counts });
const since = (a, b) => Object.fromEntries(Object.keys(b).map(k => [k, b[k] - a[k]]));

(async () => {
  const out = {};
  // (1) the deck's answer fails for a minute: 简报 open the whole time)
  given.render();
  let at = snap();
  await play(60000);
  out.failing = { ...since({ gets: 0, spend: 0, renders: 0, loads: 0 }, snap()), html: html(), spend_html: (box.kids.find(k => k.dataset.plugPart === 'spend') || {}).innerHTML || '' };
  // (2) the person asks again: at once, whatever the pause; the deck answers now, and the section is drawn from it)
  answer = { ok: true, days: 7, from: '2026-03-04', to: '2026-03-10', totals: { opened: 3, secs: 120 }, most: [], longest: [], rare: [], amail: [], amail_never: [], bot: [], daily: [], rare_most: 2 };
  at = snap();
  click('[data-us-again]');
  await play(3000);
  out.again = { ...since(at, snap()), html: html() };
  // (3) a section of another plugin that asks for its draw again each time it is asked to load: its load is called no
  // more than once in five seconds from draws)
  F.parts.push({ view: 'review', key: 'hostile', load: () => { counts.loads++; setImmediate(given.render); }, sig: () => counts.loads, html: () => '' });
  at = snap();
  given.render();
  await play(60000);
  out.hostile = since(at, snap());
  console.log(JSON.stringify(out));
  process.exit(0);
})();
