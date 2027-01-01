// The usage plugin's page (crates/usage/web/usage.js) run as the browser runs it, after the page's own route parsers,
// for tests/page.rs. Three things are printed:
//
// - names: each address of `hashes` (wide and on a phone) read by the page's own parsers (app.js, kept.js, desk.js,
//   pack.js, over.js, files.js, each wrapping the one before as the browser loads them, and a built-in plugin's of the
//   test's own), then named by usage.js: the names it would send.
// - clock: what usage.js sends to the deck while the person is there and not, with clocks of the test's own (the
//   machine's on the wall, the page's steady one, and the deck's, which its answers tell): every batch (its address,
//   its headers, its body, its times from the beginning), the delays of every timer it set, and the options of every
//   listener.
// - drawn: the section of 简报 drawn from `report` (what the deck answered, made hostile by the test), the settings'
//   button, and the settings' list of the program and its plugins (plug.js's plugPane) from `plugins` (GET
//   /api/plugins as the deck answered it, with hostile names added).
//
// stdin: {"web": the page's folder, "usage_js": the plugin's script, "hashes": [...], "report": {...}, "plugins": {...}}
// stdout: {"names": [[hash, phone, name]], "clock": {...}, "drawn": {...}}
//
// A name the scripts use that is not given here is an error, so that nothing runs on a stand-in this file does not
// name. The globals node has (setInterval, fetch, Date, performance) are replaced on globalThis for the run.

const fs = require('fs');
const input = JSON.parse(fs.readFileSync(0, 'utf8'));
const read = name => fs.readFileSync(input.web + '/' + name, 'utf8');
const line = (src, begins) => {
  const l = src.split('\n').find(l => l.startsWith(begins));
  if (!l) throw new Error('not found in the page: ' + begins);
  return l;
};
// (from the line that begins so to the first line that is END alone)
const block = (src, begins, end) => {
  const ls = src.split('\n'), i = ls.findIndex(l => l.startsWith(begins));
  if (i < 0) throw new Error('not found in the page: ' + begins);
  const j = ls.findIndex((l, k) => k > i && l === end);
  return ls.slice(i, j + 1).join('\n');
};
const app = read('app.js'), kept = read('kept.js'), desk = read('desk.js'), pack = read('pack.js'), over = read('over.js'), files = read('files.js'), project = read('project.js'), material = read('material.js'), plug = read('plug.js');
const wrap = (src, holder) => `const ${holder} = { parseRoute: window.parseRoute };\n` + block(src, 'window.parseRoute = function () {', '};');
const real = [
  line(app, 'const esc = '), line(app, 'const tt = '),
  block(app, 'function parseRoute() {', '}'), 'window.parseRoute = parseRoute;',
  line(kept, 'function kRoute('), line(app, 'const wsOf = '), line(kept, 'const kSpace = '), line(kept, 'const kHasSpace = '), line(kept, 'const kOf = '), line(kept, 'const kLive = '), line(kept, 'function kPhone('), wrap(kept, 'OLD'),
  line(desk, 'const DKPLUG = '), wrap(desk, 'K2'),
  line(pack, 'const pkDec = '), wrap(pack, 'PK2'),
  wrap(over, 'OV2'), line(material, 'const mtAt = '), wrap(material, 'MT2'), wrap(files, 'FS2'), wrap(project, 'PJ2'),
  // (a built-in plugin of the test's own, with pages of its own: its way in on the top bar names them)
  `const TOY2 = { parseRoute: window.parseRoute };
   window.parseRoute = function () { const h = location.hash.replace(/^#/, ''); if (h === '/toy') return { name: 'toy' }; if (h === '/side') return { name: 'side' }; if (h.startsWith('/toy/')) return { name: 'toy-item', id: h.slice(5) }; return TOY2.parseRoute(); };
   DKPLUG.tabs.push({ key: 'toy', href: '#/toy', zh: '玩具<b>', en: 'Toy<b>', at: ['toy', 'toy-item'] }); DKPLUG.chips.push({ key: 'side', href: '#/side', zh: '一侧', en: 'Side', at: ['side'] });`,
  // (the settings' list)
  line(plug, 'const plugText = '), block(plug, 'function plugWhere(', '}'), block(plug, 'function plugRow(', '}'), block(plug, 'function plugPane(', '}'),
].join('\n');

// ---------- the world the scripts are given ----------
const kept_ = {};
let clock = 1_700_000_000_000, isPhone = false;
const sent = [], timers = new Map(), delays = [], listeners = [];
let nextTimer = 1;
globalThis.setInterval = (f, ms) => { const id = nextTimer++; timers.set(id, f); delays.push(ms); return id; };
globalThis.clearInterval = id => { timers.delete(id); };
globalThis.setTimeout = (f, ms) => { delays.push(ms); return 0; };
// (the deck takes every batch whole, as it does when nothing is refused, and says the time there)
const BEGAN = clock, DECK = 1_773_144_000;
globalThis.fetch = (url, opts) => {
  const body = JSON.parse(opts.body), there = body.there.map(t => t.map(x => x - DECK)), now = DECK + (clock - BEGAN) / 1000;
  sent.push({ url, opts: { ...opts, body: undefined }, body, there });
  return Promise.resolve({ ok: true, json: async () => ({ ok: true, taken: body.views.length, there: body.there.length, now }) });
};
Date.now = () => clock;
Object.defineProperty(globalThis, 'performance', { value: { now: () => clock - BEGAN }, configurable: true });
const listen = where => (type, f, opts) => listeners.push({ where, type, f, opts: opts || null });
const overlays = { '#settings': { hidden: true }, '#palette': { hidden: true }, '#newSess': { hidden: true }, '#taskPanel': { hidden: true } };
const doc = { hidden: false, visibilityState: 'visible', focused: true, hasFocus() { return this.focused; }, addEventListener: listen('document'), querySelector: s => overlays[s] || null };
const given = {
  window: { addEventListener: listen('window'), drawSettings() {} },
  document: doc,
  location: { hash: '' },
  store: { get: (k, d) => (k in kept_ ? kept_[k] : d), set: (k, v) => { kept_[k] = v; } },
  S: { spaces: [{ id: 'zq-space-1<b>' }], workspaces: [{ key: 'zq-folder-1<b>' }], sessions: [] }, KV: { full: {} }, LANG: 'zh',
  phone: () => isPhone, route: { name: 'home' }, pane: 'models',
  render() {}, drawSettings() {}, toast() {}, api: async () => ({ ok: true }), dkGet: async () => null, $: () => ({ hidden: true }),
  DKX: { brief: () => '', briefSig: () => 0 },
  PLUG: { list: [], loaded: new Set(), parts: [], version: '' },
  tt: (zh, en) => (given.LANG === 'en' ? en : zh),
  __in: input,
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

const driver = `
const out = { names: [], clock: {}, drawn: {} };
// ---------- names ----------
for (const ph of [false, true]) {
  for (const h of __in.hashes) {
    location.hash = h;
    __setPhone(ph);
    route = window.parseRoute();
    out.names.push([h, ph, usName(route)]);
  }
}
__setPhone(false);
// (what is open over the page is what is before the person)
location.hash = '#/desk'; route = window.parseRoute();
__over('#settings', false); pane = '<x>'; out.names.push(['settings, a pane of no name', false, usView()]);
pane = 'look'; out.names.push(['settings', false, usView()]);
__over('#settings', true); __over('#palette', false); out.names.push(['search', false, usView()]); __over('#palette', true);
out.names.push(['nothing over it', false, usView()]);
__fn.out = out;
`;
given.__setPhone = v => { isPhone = v; };
given.__over = (sel, hidden) => { overlays[sel].hidden = hidden; };
given.__fn = {};

const fire = (type, where) => { for (const l of listeners.filter(l => l.type === type && (!where || l.where === where))) l.f({ type }); };
const beat = () => { for (const f of [...timers.values()]) f(); };
const at = ms => { clock = ms; }, turn = () => new Promise(done => setImmediate(done));

// (usage.js is loaded as the page has it: the desk before the person, the tab seen and focused)
given.location.hash = '#/desk';
given.__text = "'use strict';\n" + real + '\n' + "route = window.parseRoute();\n" + fs.readFileSync(input.usage_js, 'utf8') + '\n' + driver
  + '\n__fn.usLook = usLook; __fn.usName = usName; __fn.usHtml = usHtml; __fn.US = US; __fn.plugPane = plugPane; __fn.rows = DKPLUG.rows; __fn.parts = DKPLUG.parts; __fn.SP = SP; __fn.spHtml = spHtml;';
with (world) { eval(__text); }
const F = given.__fn, out = F.out;

(async () => {
// ---------- the clock ----------
const t0 = clock, MIN = 60000;
const go = async (ms, every, act) => {  // (MS of time in beats of 5 s; the person does something every EVERY ms when ACT)
  const end = clock + ms;
  let last = clock;
  while (clock < end) {
    at(Math.min(end, clock + 5000));
    if (act && clock - last >= every) { fire('pointermove'); last = clock; }
    beat(); await turn();
  }
};
// (1) the desk, the person does one thing and then nothing for ten minutes: a minute counts)
fire('keydown');
await go(10 * MIN, 0, false);
// (2) a matter, the person at work for forty minutes: one stay counts at most thirty)
given.location.hash = '#/m/zq-matter-1/board'; given.route = given.window.parseRoute(); fire('hashchange');
await go(40 * MIN, 10000, true);
// (3) the tab hidden for ten minutes, the person somewhere else: nothing; the timer stopped)
doc.hidden = true; doc.visibilityState = 'hidden'; fire('visibilitychange');
const timersHidden = timers.size;
at(clock + 10 * MIN); fire('pointermove'); beat();
// (4) seen again, but another window has the focus: nothing either)
doc.hidden = false; doc.visibilityState = 'visible'; doc.focused = false; fire('visibilitychange');
await go(5 * MIN, 10000, true);
// (5) the focus back: counted again; then the page left)
doc.focused = true; fire('focus');
await go(2 * MIN, 10000, true);
fire('pagehide');
out.clock = { sent, delays, timers_hidden: timersHidden, listeners: listeners.map(l => ({ where: l.where, type: l.type, opts: l.opts })), spent: (clock - t0) / 1000 };

// ---------- what is drawn ----------
given.LANG = 'zh';
F.US.days = F.US.for = input.report.days; F.US.j = input.report; F.US.more = true;
out.drawn.section = F.usHtml();
given.LANG = 'en';
out.drawn.section_en = F.usHtml();
F.US.j = null; F.US.err = true;
out.drawn.section_none = F.usHtml();
// (what the agents' work cost, drawn from `spend`: shut, then every row pulled open, then in English; then none)
given.LANG = 'zh';
F.SP.j = input.spend; F.SP.days = F.SP.for = 7;
out.drawn.spend = F.spHtml();
for (const p of input.spend.projects || []) if (p && typeof p.key === 'string') F.SP.open.add(p.key);
for (const x of input.spend.sessions || []) if (x && typeof x.agent === 'string') F.SP.subs.add(`${x.agent}:${x.id}`);
F.SP.prices = true; F.SP.more = true;
out.drawn.spend_open = F.spHtml();
given.LANG = 'en';
out.drawn.spend_en = F.spHtml();
F.SP.j = null; F.SP.err = true;
out.drawn.spend_none = F.spHtml();
given.LANG = 'zh';
out.drawn.clear = F.rows.usage();
out.drawn.parts = F.parts.map(p => [p.view, p.key]);
given.PLUG.list = input.plugins.plugins; given.PLUG.parts = input.plugins.parts; given.PLUG.version = input.plugins.version;
for (const p of given.PLUG.list) if (p.on) given.PLUG.loaded.add(p.id);
out.drawn.settings = F.plugPane();
process.stdout.write(JSON.stringify(out), () => process.exit(0));
})().catch(e => { console.error(e); process.exit(1); });
