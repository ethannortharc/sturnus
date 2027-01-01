// What the page does when the line is cut (`api` in web/app.js), and what it is on a computer that is not the person's
// (web/brief.js), run as a browser runs them for tests/brief.rs. Read from the page's own files; a name they use that
// is not given here is an error.
//
// stdin: {"web": the page's folder}
// stdout: {"once": {scene: what came of it}, "brief": {…}, "usual": {…}}
'use strict';
const fs = require('fs'), vm = require('vm');
const { line, block } = require('./from_page.js');
const input = JSON.parse(fs.readFileSync(0, 'utf8'));
const app = fs.readFileSync(input.web + '/app.js', 'utf8'), brief = fs.readFileSync(input.web + '/brief.js', 'utf8');
const { webcrypto } = require('crypto');
const out = { once: {}, brief: {}, usual: {} };

// ---------- sending again ----------
const DOC = { document: { documentElement: { dataset: {} } } };
const API = [block(brief, 'function within('), line(app, 'const posted = '), line(app, 'let onceRun = '), line(app, 'const onceId = '), line(app, 'const ONCE_FOR = '), line(app, 'const AGAIN_FOR = '), app.slice(app.indexOf('const LINE = '), app.indexOf('async function api(')), block(app, 'async function api('), 'this.api = api; this.name = r => { onceRun = r; }; this.LINE = LINE;'].join('\n');
const answered = ([status, body, kind = 'application/json']) => ({ status, headers: { get: k => (k === 'Content-Type' ? kind : null) }, json: async () => body });
// (each answer in its turn: a status with its body and kind, or `cut`; the clock goes on by what is waited, and what has
// an end of its own is over when that comes)
async function sent(answers, { run = 'r1', slow = 0, most } = {}) {
  let now = 1000, reloads = 0;
  const asked = [], waited = [], ends = [];
  const world = vm.createContext({
    Date: { now: () => now }, crypto: webcrypto, Uint8Array, Error, TypeError, Math, JSON, Promise, Map, Set, LANG: 'zh', tt: zh => zh, ...DOC,
    AbortSignal: { timeout(ms) { const s = { aborted: false, at: now + ms, then: [], addEventListener(_, f) { s.then.push(f); } }; ends.push(s); return s; } },
    setTimeout: (f, ms) => { waited.push(ms); now += ms + slow; for (const s of ends) if (!s.aborted && now >= s.at) { s.aborted = true; for (const g of s.then) g(); } setImmediate(f); }, location: { reload() { reloads += 1; } }, posting: 0,
    fetch: async (url, o) => {
      asked.push({ url, id: o.headers['X-Once'] || null, again: o.headers['X-Again'] || null, body: o.body });
      const a = answers[Math.min(asked.length - 1, answers.length - 1)];
      if (a === 'cut') throw new world.TypeError('Failed to fetch');
      if (a === 'odd') throw Object.assign(new Error('not a line that was cut'), { name: 'SyntaxError' });
      return answered(a);
    },
  });
  vm.runInContext(API, world); world.name(run);
  let said = null, failed = null;
  try { said = await world.api('say', { text: 'zq' }, most); } catch (e) { failed = e.message; }
  const ids = new Set(asked.map(a => a.id));
  return { said, failed, asked: asked.length, one_id: ids.size === 1, id: asked[0].id, again: asked.map(a => a.again), waited, same: new Set(asked.map(a => a.body)).size === 1, reloads, posting: world.posting, held: world.LINE.length };
}
// (several pressed one after another, each request answered when the test says so)
function together() {
  const asked = [], timers = [], log = [], ends = [], names = new Map();
  const world = vm.createContext({
    Date: { now: () => 1000 }, crypto: webcrypto, Uint8Array, Error, TypeError, Math, JSON, Promise, Map, Set, LANG: 'zh', tt: zh => zh, ...DOC, posting: 0, location: {},
    AbortSignal: { timeout: ms => { const s = { ms, aborted: false, then: [], addEventListener(_, f) { s.then.push(f); } }; ends.push(s); return s; } },
    setTimeout: f => { timers.push(f); },
    fetch: (url, o) => new Promise((ok, no) => { asked.push({ of: names.get(o.body), again: o.headers['X-Again'] || null, ok: j => ok(answered([200, j])), cut: () => no(new world.TypeError('Failed to fetch')), out: () => { o.signal.aborted = true; no(Object.assign(new Error('out of time'), { name: 'TimeoutError' })); } }); }),
  });
  vm.runInContext(API, world); world.name('r1');
  const settle = async () => { for (let i = 0; i < 5; i++) await new Promise(r => setImmediate(r)); };
  return { asked, log, settle, went: () => asked.map(a => [a.of, a.again]), press: (n, what = 'task', body = { n }, most) => { names.set(JSON.stringify(body), n); world.api(what, body, most).then(j => log.push([n, j.msg]), e => log.push([n, e.message])); },
    end: () => { const s = ends[ends.length - 1]; s.aborted = true; for (const f of s.then) f(); return s.ms; }, left: () => [world.posting, world.LINE.length], tick: () => { for (const f of timers.splice(0)) f(); } };
}

// ---------- the page of a sign-in for one time ----------
// (BUS: what the tabs of one browser tell one another by)
function page(brief_, bus = [], as = 'as-zq') {
  const heard = {}, calls = [], jobs = new Map(), toasts = [], opened = [];
  let ids = 0;
  const store = name => { const m = new Map([['deck.words', 'zq words']]); return { clear() { calls.push(name + ' cleared'); m.clear(); }, getItem: k => m.get(k) ?? null, setItem(k, v) { calls.push(name + ' written ' + k); m.set(k, v); }, get size() { return m.size; } }; };
  const real = { localStorage: store('localStorage'), sessionStorage: store('sessionStorage') };
  const field = (form = null) => ({ nodeType: 1, form, attrs: {}, value: '', defaultValue: '', setAttribute(k, v) { this.attrs[k] = v; }, matches: () => true, closest: () => null, querySelectorAll: () => [] });
  const at_first = field(), later = field(), of_a_form = field({});
  let seen = null, now = 5e6;
  const bar = { html: '', insertAdjacentHTML(_, h) { this.html = h + this.html; } }, body = { innerHTML: 'zq screen', appendChild(x) { calls.push(`${x.tag} ${x.id} autocomplete ${x.autocomplete}`); } };
  class BroadcastChannel { constructor() { this.fs = []; bus.push(this); } addEventListener(_, f) { this.fs.push(f); } postMessage(data) { for (const c of bus) if (c !== this) for (const f of c.fs) f({ data: { ...data } }); } }
  const world = {
    document: {
      documentElement: { dataset: brief_ ? { brief: '1' } : {}, classList: { add: c => calls.push('class ' + c) } },
      createElement: t => ({ tag: t, addEventListener() {} }), body, querySelectorAll: () => [at_first], querySelector: s => (s === '.bar-right' ? bar : s === '.brief-shut p' ? body : null),
    },
    MutationObserver: class { constructor(f) { seen = f; } observe() {} }, URL, Date: { now: () => now }, BroadcastChannel, Set, AbortSignal: { timeout: () => null },
    location: { href: 'https://deck.invalid:7443/#/k/s-1', origin: 'https://deck.invalid:7443', host: 'deck.invalid:7443', hostname: 'deck.invalid', reload: () => calls.push('reload'), replace: to => calls.push('to ' + to) },
    history: { replaceState: (_, __, to) => calls.push('address ' + to) }, stop: () => calls.push('stop'), signedAs: as, wordsOver: false, load: () => calls.push('load'), conn: () => calls.push('conn'), micOff: () => calls.push('microphone off'), closeTerm: () => calls.push('terminal closed'), render: () => calls.push('render'), esc: s => s, S: {},
    addEventListener: (type, f) => (heard[type] = heard[type] || []).push(f), open: url => { opened.push(url); return {}; },
    setInterval: f => { jobs.set(++ids, { f, every: true }); return ids; }, setTimeout: (f, ms) => { jobs.set(++ids, { f, ms }); return ids; }, clearTimeout: n => { jobs.delete(n); }, clearInterval: n => { jobs.delete(n); },
    tt: zh => zh, toast: (text, ok) => toasts.push([text, ok]), WORDS: new Map(), heldOnce: null,
    api: async (what, b) => { calls.push(`${what} ${JSON.stringify(b)}`); return world.answer; }, answer: { ok: true }, Notification: class {}, ...real,
    fetch: async (url, o) => { calls.push(`${url} ${o.body}`); const a = world.line; if (a === 'cut') throw new Error('cut'); return { status: a[0], json: async () => a[1] }; }, line: [200, { ok: true }],
  };
  world.window = world;
  vm.createContext(world);
  vm.runInContext(brief + '\n' + block(app, 'function signedOut(') + '\nthis.html = briefHtml(); this.icon = briefIcon(); this.holds = briefHolds; this.frame = briefFrame; this.unsent = unsent; this.saves = briefSaves;', world);
  const fire = (type, target, more = {}) => { let stopped = false, prevented = false; const e = { type, target, button: 0, ...more, preventDefault() { prevented = true; }, stopImmediatePropagation() { stopped = true; } }; for (const f of heard[type] || []) if (!stopped) f(e); return prevented; };
  const link = (href, attrs = {}) => { const a = { href, dataset: {}, target: attrs.target || '', hasAttribute: k => k in attrs, matches: s => s === '[data-pic]' && 'data-pic' in attrs }; a.closest = s => (s === 'a[href]' ? a : null); return a; };
  // (the timers that come round, once; and those that were to come once: how many there were)
  const every = () => { for (const j of [...jobs.values()]) if (j.every) j.f(); }, soon = () => { let n = 0; for (const [id, j] of [...jobs]) if (!j.every) { jobs.delete(id); j.f(); n += 1; } return n; };
  return { world, real, calls, every, soon, jobs, toasts, opened, heard, fire, link, body, fields: { at_first, later, of_a_form }, seen: l => seen(l), bar, go: ms => { now += ms; } };
}

(async () => {
  const done = [200, { ok: true, msg: 'zq' }];
  out.once.usual = await sent([done]);
  out.once.cut = await sent(['cut', 'cut', done]);
  // (what stands before the deck says that it is not there; the deck's own word of an error is its answer)
  out.once.before = await sent([[502, {}, 'text/html'], done]);
  out.once.own = await sent([[503, { ok: false, msg: 'zq' }]]);
  out.once.gone = await sent(['cut']);
  // (a deck that gave no name of its run: nothing is sent twice)
  out.once.old = await sent(['cut', done], { run: '' });
  out.once.odd = await sent(['odd', done]);
  // (an error that is not the deck's own answer; a time of its own, which the waiting between two tries counts in)
  out.once.broke = await sent([[500, {}, 'text/plain'], done]);
  out.once.end = await sent(['cut'], { most: 3 });
  // (two of one name: the second waits while the first is being sent again, one of another name does not)
  const t = together();
  t.press(1); t.asked[0].cut(); await t.settle(); t.press(2); t.press(9, 'other'); await t.settle(); out.once.waits = t.went();
  t.tick(); await t.settle(); t.asked[2].ok({ msg: 'one' }); await t.settle(); t.asked[1].ok({ msg: 'nine' }); t.asked[3].ok({ msg: 'two' }); await t.settle();
  out.once.order = [t.went(), t.log];
  // (one that hung while a later one went and was done: only asked about)
  const l = together();
  l.press(1); l.press(2); await l.settle(); l.asked[1].ok({ msg: 'two' }); await l.settle(); l.asked[0].cut(); await l.settle(); l.tick(); await l.settle(); l.asked[2].ok({ msg: 'left' }); await l.settle();
  out.once.look = [l.went(), l.log];
  // (three titles one after another while the line is cut: each waits for the one before it, and the last is the last)
  const m = together(), title = (n, id = 't-1') => ['task', { do: 'set', id, title: n }];
  m.press('A', ...title('A')); m.asked[0].cut(); await m.settle(); m.press('B', ...title('B')); m.press('C', ...title('C')); await m.settle(); m.tick(); await m.settle(); m.asked[1].ok({ msg: 'A' }); await m.settle();
  const second = m.went(); m.asked[2].ok({ msg: 'B' }); await m.settle(); m.asked[3].ok({ msg: 'C' }); await m.settle();
  out.once.three = [second, m.went(), m.left()];
  // (what else is set of the same task, and the title of another, wait for nothing and leave nothing undone; nor does one
  // thing more put down leave the one before it out)
  const ap = together(), note = n => ['task', { do: 'add', scope: 'zq', title: n }];
  ap.press('title', ...title('zq')); ap.press('now', 'task', { do: 'set', id: 't-1', now: 'zq' }); ap.press('other', ...title('zq', 't-2')); ap.press('one', ...note('1')); ap.press('two', ...note('2')); await ap.settle();
  for (const i of [1, 2, 4]) ap.asked[i].ok({ msg: 'ok' }); await ap.settle(); ap.asked[0].cut(); ap.asked[3].cut(); await ap.settle(); ap.tick(); await ap.settle(); out.once.apart = ap.went().slice(5);
  // (one sent again that hangs: the one behind it that has a time of its own is told that it was not sent, and never is; the
  // first is given up after two minutes, and what comes then goes at once)
  const h = together();
  h.press('A', ...title('A')); h.asked[0].cut(); await h.settle(); h.tick(); await h.settle(); h.press('B', ...title('B'), 30); await h.settle(); const ms = [h.end()]; await h.settle();
  h.asked[1].out(); await h.settle(); h.press('C', ...title('C')); await h.settle(); h.asked[2].ok({ msg: 'C' }); await h.settle(); out.once.hung = [ms, h.went(), h.log, h.left()];
  {
  // (what waits for one that hangs waits two minutes at most, whatever that one has of its own)
  const q = together();
  q.press('A', ...title('A')); q.asked[0].cut(); await q.settle(); q.press('B', ...title('B')); q.tick(); await q.settle(); q.asked[1].ok({ msg: 'A' }); await q.settle(); q.press('C', ...title('C')); await q.settle();
  const bound = q.end(); await q.settle(); q.asked[2].ok({ msg: 'B' }); await q.settle(); out.once.behind = [bound, q.went(), q.log, q.left()];
  // (two choices, the second there first: the first, cut, is asked about and never done late where they may be of one thing,
  // however each says it, and is done where they are not)
  const cutThen = async (x, y) => { const p = together(); p.press('first', ...x); p.press('second', ...y); p.asked[1].ok({ msg: 'ok' }); await p.settle(); p.asked[0].cut(); await p.settle(); p.tick(); await p.settle(); return p.went()[2][1]; };
  const task = b => ['task', b], move = to => ['matter', { do: 'move', kept: 'k-1', seg: 1, n: 2, to }], start = b => ['move', { do: 'start', ...b }];
  const same = { said: [move('m-1'), move('m-2')], several: [task({ do: 'aside', ids: ['t-1', 't-2'] }), task({ do: 'set', id: 't-1', status: 'doing' })], done: [task({ do: 'set', id: 't-1', next: 'zq' }), task({ do: 'set', id: 't-1', status: 'done' })],
    voice: [['voice', { url: 'zq', on: true }], ['voice', { only_on: false }]], model: [['models', { role: 'judge', source: 'api', key: 'zq' }], ['models', { role: 'judge', source: 'pi' }]], sessions: [start({ ids: ['k-1', 'k-2'], model: 'a' }), start({ ids: ['k-1'], model: 'b' })],
    window: [['companion', { do: 'drop' }], ['companion', { do: 'set', line: 'zq' }]], news: [['news', { do: 'weight', letter: 'l-1', topic: 'zq', by: 1 }], ['news', { do: 'letter_set', id: 'l-1' }]], everywhere: [['pack', { do: 'auto', mode: 'a', id: 'p-1' }], ['pack', { do: 'auto', mode: 'b', id: 'p-2' }]],
    away: [task({ do: 'archive', id: 't-1' }), task({ do: 'unarchive', id: 't-1' })], place: [['matter', { do: 'file_move', id: 'm-1', item: 'zq', to: 'm-2' }], ['matter', { do: 'file_drop', id: 'm-2', item: 'zq' }]], unknown: [['zq', { id: 'a' }], ['zq', { id: 'b' }]] };
  const apart = { sessions: [['say', { id: 's-1', text: 'zq' }], ['say', { id: 's-2', text: 'zq' }]], seen: [['kept', { id: 'k-1', do: 'pin', on: true }], ['kept', { id: 'k-1', do: 'seen' }]], start: [['new', { kind: 'claude', prompt: 'a' }], ['new', { kind: 'claude', prompt: 'b' }]],
    asked: [['access', { do: 'drop', key: 'zq' }], ['access', {}]], projects: [['pack', { do: 'hold', id: 'p-1', on: true }], ['pack', { do: 'life', id: 'p-2' }]], batches: [start({ ids: ['k-1'], model: 'a' }), start({ ids: ['k-2'], model: 'b' })], to: [['send', { to: 'a', text: 'zq' }], ['send', { to: 'b', text: 'zq' }]] };
  // (a page of a sign-in for one time knows which that is before its first answer)
  const told = vm.createContext({ document: { documentElement: { dataset: { as: 'as-zq' } } } }); vm.runInContext(line(app, 'let onceRun = ') + '\nthis.as = signedAs;', told); out.once.as = told.as;
  out.once.one_thing = {}; out.once.two_things = {};
  for (const [k, v] of Object.entries(same)) out.once.one_thing[k] = await cutThen(...v);
  for (const [k, v] of Object.entries(apart)) out.once.two_things[k] = await cutThen(...v);
  }
  // (the computer slept between two tries)
  out.once.slept = await sent(['cut', done], { slow: 3600000 });
  out.once.out = await sent([[401, { ok: false }]]);

  const p = page(true), b = out.brief, kept = () => [p.real.localStorage.size, p.real.sessionStorage.size];
  b.first = [...p.calls]; b.kept = kept();
  vm.runInContext("localStorage.setItem('deck.look', 7); sessionStorage.setItem('getItem', 'zq'); this.has = [localStorage.getItem('deck.look'), localStorage.length, localStorage.key(0), Object.keys(localStorage), sessionStorage.getItem('getItem'), localStorage.getItem('none')]; localStorage.removeItem('deck.look'); this.after = localStorage.length;", p.world);
  b.memory = [p.world.has, p.world.after]; b.kept_after = kept();
  b.notes = 'Notification' in p.world;
  const { at_first, later, of_a_form } = p.fields; p.seen([{ addedNodes: [later, of_a_form] }]);
  b.fields = [...[at_first, later, of_a_form].map(x => x.attrs.form || null), of_a_form.form.autocomplete];
  // (a download, and a file by its address in a window of its own: at the second press; a page of the deck: at once)
  const file = p.link('https://deck.invalid:7443/api/file?id=1&item=2', { target: '_blank' }), save = p.link('https://deck.invalid:7443/api/file?id=1&save=1', { download: '' });
  b.press = [p.fire('click', file), p.fire('click', file), p.fire('click', save), p.fire('click', save), p.fire('click', p.link('#/desk')), p.fire('click', p.link('https://example.invalid/', { target: '_blank' })), p.fire('click', p.link('#/k/1'), { metaKey: true })];
  p.go(9000); b.press_late = [p.fire('click', save), (p.go(9000), p.fire('click', save))];
  b.open = [p.world.open('/api/file?x=1') === null, p.world.open('/api/file?x=1') === null, p.world.open('https://example.invalid/') === null, p.opened.length];
  // (each download is asked about by itself; so is what this page made, and what the deck passes on under its own name)
  const other = p.link('https://deck.invalid:7443/api/file?id=2&save=1', { download: '' }); p.go(9000);
  b.each = [p.fire('click', save), p.fire('click', other), p.fire('click', save)];
  const made = (n, name) => Object.assign(p.link(`blob:https://deck.invalid:7443/${n}`, { download: '' }), { download: name }); p.go(9000);
  b.made = [p.fire('click', made(1, 'a.pdf')), p.fire('click', made(2, 'b.pdf')), p.fire('click', made(3, 'b.pdf'))];
  // (a file the page is to read first is asked about before that, by which file it is, and saved without asking again)
  p.go(9000); b.read = [p.world.saves('a/zq.pdf'), p.world.saves('b/zq.pdf'), p.world.saves('b/zq.pdf'), p.fire('click', Object.assign(made(4, 'zq.pdf'), { dataset: { asked: '1' } }))];
  b.apart = ['blob:https://deck.invalid:7443/zq', 'https://deck.invalid:7501/'].map(x => [p.world.open(x) === null, p.world.open(x) === null]);
  // (a page with an address of its own is loaded once it is let in, and that one only)
  const zq = 'https://deck.invalid:7501/a?b=1', let_in = { dataset: { framed: 'https://deck.invalid:7501' }, matches: s => s === '[data-framed]', closest: s => (s.includes('[data-framed]') ? let_in : null) };
  b.holds = [p.world.holds(zq), p.world.holds(''), p.world.frame(zq).includes('data-framed="https://deck.invalid:7501"')];
  p.calls.length = 0; p.fire('click', let_in); b.let_in = [p.world.holds(zq), p.world.holds('https://deck.invalid:7502/'), [...p.calls]];
  b.html = p.world.html; b.icon = !!p.world.icon; for (const f of p.heard.load) f({}); b.bar = p.bar.html;
  // (shown again from the browser's memory)
  p.calls.length = 0; p.fire('pageshow', {}, { persisted: false }); p.fire('pageshow', {}, { persisted: true }); b.again = [...p.calls];
  // (left: what is written and not sent is said first; a deck that does not answer leaves nothing on the screen either)
  const button = { matches: () => false, closest: s => (s.includes('[data-leave]') ? button : null) }, settle = async () => { for (let i = 0; i < 5; i++) await new Promise(r => setImmediate(r)); };
  p.calls.length = 0; p.go(9000);
  p.world.WORDS.set('s-1', 'zq'); p.fire('click', button); await settle(); b.unsent = [...p.calls];
  const heard = p.world.line; p.world.line = 'cut'; p.fire('click', button); await settle(); b.unheard = [...p.calls]; b.left_body = p.body.innerHTML;
  p.world.line = heard; p.calls.length = 0; p.soon(); await settle(); b.left = [...p.calls]; b.left_jobs = p.jobs.size;
  // (what stands in a field that keeps nothing of itself is unsent too)
  const f = page(true); f.fields.at_first.value = 'zq'; b.in_a_field = [f.world.unsent()]; f.fields.at_first.defaultValue = 'zq'; b.in_a_field.push(f.world.unsent()); f.fields.at_first.tagName = 'INPUT'; b.in_a_field.push(f.world.unsent()); f.fields.at_first.value = ''; let on_its_way = true; f.world.DKPLUG = { unsent: [() => on_its_way] }; b.in_a_field.push(f.world.unsent()); on_its_way = false; b.in_a_field.push(f.world.unsent());
  // (nobody's hand on it for an hour. The deck does not answer: the screen is empty at once, and it is tried until it does)
  const round = async x => { x.every(); x.soon(); await settle(); };
  const q = page(true); q.calls.length = 0; q.go(3500e3); await round(q); b.idle_not_yet = [...q.calls];
  q.fire('keydown', {}); q.go(3500e3); await round(q); b.idle_hand = [...q.calls];
  q.world.line = 'cut'; q.go(200e3); await round(q); b.idle = [...q.calls]; b.idle_body = q.body.innerHTML; b.idle_state = q.world.S;
  q.calls.length = 0; q.soon(); await settle(); q.world.line = [200, { ok: false }]; q.soon(); await settle(); q.world.line = [401, {}]; q.soon(); await settle(); b.idle_again = [...q.calls]; b.idle_over = q.soon();
  // (two tabs: a hand on one is a hand on both, said while it is on it or when the other asks; left in one, left in both)
  const bus = [], one = page(true, bus), two = page(true, bus);
  one.calls.length = two.calls.length = 0;
  for (const x of [one, two]) x.go(3700e3);
  two.fire('pointermove', {}); await round(one); b.tabs_told = [...one.calls];
  for (const x of [one, two]) x.go(3595e3);
  two.fire('pointermove', {}); for (const x of [one, two]) x.go(10e3); two.fire('pointermove', {}); await round(one); b.tabs_asked = [...one.calls];
  for (const x of [one, two]) x.go(3700e3);
  await round(one); b.tabs_out = [one, two].map(x => [x.calls.includes('to /'), x.body.innerHTML.includes('zq')]);

  // (a tab left standing from an earlier sign-in of this browser: it goes by itself, and the one signed in since stays)
  const there = [], old = page(true, there, 'as-old'), since = page(false, there, 'as-new');
  since.world.WORDS.set('s-1', 'zq'); old.calls.length = 0; old.go(3700e3); await round(old); b.earlier = [[...old.calls], [...since.calls], since.world.WORDS.size];
  // (the deck says that another is signed in here by now: this page goes nowhere, and says so)
  { const x = page(true); x.world.line = [421, { ok: false, https: 'https://box.example-net.ts.net:7443' }]; x.world.signedOut(); await round(x); b.address_off = [x.calls[x.calls.length - 1], x.soon()]; }  // (the plain address, off by now: over there, and not asked again and again)
  const gone_on = page(true); gone_on.world.line = [200, { ok: false, other: true }]; gone_on.world.signedOut(); await round(gone_on); b.other = [gone_on.calls[gone_on.calls.length - 1], gone_on.body.textContent, gone_on.soon()];
  // (what comes back after it: nothing is drawn)
  p.calls.length = 0; p.world.render(); p.world.load(); p.world.conn(); b.drawn = [...p.calls];
  // (the microphone: let go of while it records, and when it is given only after the page was left)
  const mic = given => { const did = [], stream = { getTracks: () => [{ stop: () => did.push('track off') }] };
    const w = vm.createContext({ window: { isSecureContext: true }, navigator: { mediaDevices: { getUserMedia: () => given(stream) } }, document: { getElementById: () => null, querySelector: () => null, querySelectorAll: () => [] }, CSS: { escape: String }, LANG: 'zh', toast: x => did.push(x), t: x => x, wordsAt() {}, Blob, posted: x => x, fetch: () => did.push('sent'),
      MediaRecorder: class { start() { did.push('records'); } stop() { if (this.onstop) this.onstop(); did.push('stopped'); } } });
    vm.runInContext([line(app, 'let rec = null'), block(app, 'function micOff('), block(app, 'async function micToggle(')].join('\n'), w); return { did, w }; };
  const on = mic(async s => s); await on.w.micToggle('x'); on.w.micOff(); await settle();
  let give; const late = mic(s => new Promise(ok => { give = () => ok(s); })), asks = late.w.micToggle('x'); late.w.micOff(); give(); await asks; b.mic = [on.did, late.did];

  const u = page(false);
  out.usual = { calls: [...u.calls], html: u.world.html, icon: u.world.icon, notes: 'Notification' in u.world, kept: [u.real.localStorage.size, u.real.sessionStorage.size], every: u.jobs.size, holds: u.world.holds('https://deck.invalid:7501/'), clicks: (u.heard.click || []).length };
  // (signed out in one of its tabs: what was written in the other is not put down again)
  const both = [], v = page(false, both), w = page(false, both);
  w.world.WORDS.set('s-1', 'zq'); vm.runInContext('signedOut()', v.world); out.usual.signed_out = [[...v.calls], [...w.calls], w.world.WORDS.size];
  // (nor what comes back to a field after that)
  const put = [], stow = over => { const x = vm.createContext({ wordsOver: over, wordsHeld: () => null, WORDS: new Map([['s-1', { text: 'zq' }]]), heldOnce: null, BT: new Map(), BF: new Map(), JSON, sessionStorage: { setItem: k => put.push([over, k]), removeItem() {} } }); vm.runInContext(block(app, 'function wordsStow(') + '\nwordsStow();', x); };
  stow(false); stow(true); out.usual.stowed = [put, v.world.wordsOver, w.world.wordsOver];
  process.stdout.write(JSON.stringify(out));
})().catch(e => { console.error(e); process.exit(1); });
