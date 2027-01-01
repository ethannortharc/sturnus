// The panel 「活动」 (crates/usage/web/active.js) run as the browser runs it, for tests/active.rs, on what the deck's
// route answered. The page's own small functions are read from the page's scripts; what the deck is asked is noted and
// answered from `answers`.
//
// stdin: {"web": the page's folder, "active_js": the panel's script, "answers": {"by=day&agent=&of=": {...}, …},
//         "hostile": [an answer, …], "steps": [["name", the control pressed as [name, value], …]]}
// stdout: {"html": {name: what is drawn}, "asked": {name: the paths asked for}, "says": [...], "loop": {...},
//          "tip": what is said under the pointer and at a touch, "keys": what the arrow keys say on the dial,
//          "today": today's figures as the row and the desk's card have them, ...}
//
// A name the script uses that is not given here is an error, so that nothing runs on a stand-in this file does not name.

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
  return ls.slice(i, ls.findIndex((l, k) => k > i && l === end) + 1).join('\n');
};
const app = read('app.js'), desk = read('desk.js'), kept = read('kept.js'), figures = read('figures.js');
const real = [
  line(app, 'const FULL = '), line(app, 'const esc = '), line(app, 'const tt = '), block(app, 'const I = {', '};'), block(app, 'const MARK = {', '};'),
  line(app, 'const AT_REST = '), block(app, 'function mark(', '}'), 'const t = x => x;',
  line(desk, 'const DKPLUG = '), line(desk, 'const dkHref = '), line(desk, 'const dkK = '), line(kept, 'const kHref = '), line(figures, 'const fgRowOn = '),
].join('\n');

const listeners = [], asked = [], kept_ = {};
let clock = 1_773_144_000_000, down = false, drawn = 0, card = false, pulled = '';
// (what the deck answers for a while instead: made of ASK; and the answers that are under way, given one by one)
let instead = null, hold = null;
Date.now = () => clock;
const make = () => ({ style: {}, kids: [], hidden: false, offsetWidth: 120, offsetHeight: 40, append(...x) { this.kids.push(...x); }, get firstChild() { return this.kids[0]; }, get lastChild() { return this.kids[this.kids.length - 1]; } });
const doc = { hidden: false, activeElement: null, addEventListener: (type, f) => listeners.push([type, f]), body: { kids: [], appendChild(x) { this.kids.push(x); } }, createElement: make, querySelector: () => null };
const given = {
  window: { addEventListener: (type, f) => listeners.push([type, f]) }, document: doc, innerWidth: 1440,
  store: { get: (k, d) => (k in kept_ ? kept_[k] : d), set: (k, v) => { kept_[k] = v; } },
  S: { kept: [], sessions: [] }, KV: {}, LANG: 'zh', route: { name: 'over' }, phone: () => false,
  fgShows: part => part === 'active' && given.route.name === 'figures', fgCardOn: () => card, fgPulled: key => card && pulled === key, dkPlugged() {},
  render() { drawn += 1; },
  dkGet: async (path, most) => {
    asked.push([path, most]);
    const k = path.replace('/api/usage?active=1&', '');
    if (hold) return new Promise(done => hold.push(done));
    return down ? null : instead ? instead(k) : input.answers[k] || null;
  },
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
given.__fn = {};
given.__text = "'use strict';\n" + real + '\n' + fs.readFileSync(input.active_js, 'utf8') + '\n__fn.AC = AC; __fn.part = DKPLUG.parts[0]; __fn.parts = DKPLUG.parts; __fn.fig = DKPLUG.figs[0]; __fn.acSay = acSay; __fn.acStops = acStops; __fn.acForget = acForget; __fn.acCost = acCost; __fn.acTok = acTok;';
with (world) { eval(__text); }
const F = given.__fn, AC = F.AC, part = F.part;

// (a control pressed: the nearest of what the page listens for is what was pressed)
const fire = (type, e) => { for (const [t, f] of listeners) if (t === type) f(e); };
// (an element as far as the panel looks at one: what it says of itself, where it is, what stands in it)
const element = (data, [left, top, width, height] = [0, 0, 0, 0], inside = {}) => {
  const el = { dataset: data, attrs: {}, getBoundingClientRect: () => ({ left, top, width, height, right: left + width, bottom: top + height }),
    setAttribute: (k, v) => { el.attrs[k] = String(v); }, querySelector: sel => inside[sel] || null,
    closest: sel => (Object.keys(data).some(k => sel.includes('[data-' + k.replace(/[A-Z]/g, c => '-' + c.toLowerCase()) + ']')) ? el : null) };
  return el;
};
const press = ([name, value], detail = 1) => fire('click', { target: element({ [name]: value }), detail });
const settle = () => new Promise(r => setImmediate(r));
const out = { html: {}, asked: {}, says: [], loop: {}, parts: F.parts.map(p => [p.view, p.key]) };
const draw = name => { given.LANG = 'zh'; out.html[name] = part.html(); given.LANG = 'en'; out.html[name + '_en'] = part.html(); given.LANG = 'zh'; };
(async () => {
  out.html.first = part.html();
  part.load(); await settle();
  out.html.enter = part.html();   // (the first drawing with the figures: it comes in)
  draw('day');
  for (const [name, ...presses] of input.steps) {
    const n = asked.length;
    for (const p of presses) { press(p); if (out.html[name + '_before'] === undefined) out.html[name + '_before'] = part.html(); await settle(); await settle(); }
    draw(name);
    out.asked[name] = asked.slice(n).map(x => x[0]);
  }
  out.stored = { ...kept_ };
  // (what a piece of a strip says)
  const j = input.answers['by=day&agent=&of='];
  for (const at of [0, .1, .39, .4, .4167, .51, .999]) out.says.push(F.acSay(j, j.rows[0], at));
  const w = input.answers['by=week&agent=&of='];
  for (const at of [0, (24 + 9.5) / 168, .9]) out.says.push(F.acSay(w, w.rows[0], at));
  // (the stops of a strip: neighbours of one shade are one piece, and the piece going on now ends at the clock's hand)
  out.stops = [F.acStops([0, 0, 1, 1, null, null], undefined, .55), F.acStops([1, 1, 1, null]), F.acStops([null, 0, 0, 1], undefined, .95), F.acStops([])];
  // (how often it asks: a minute of draws, a load each; the tab hidden; then an hour of failures; then it is there again)
  const loads = async (secs, every) => { const n = asked.length; for (let s = 0; s < secs; s += every) { clock += every * 1000; part.load(); await settle(); } return asked.length - n; };
  AC.by = 'day'; AC.agent = ''; AC.of = ''; clock += 3600_000; part.load(); await settle();
  out.loop.minute = await loads(60, 5);
  doc.hidden = true; out.loop.hidden = await loads(600, 5); doc.hidden = false;
  down = true; out.loop.failing = await loads(3600, 5); out.html.failed = part.html();
  AC.got.clear(); AC.last = null; out.html.none = part.html(); down = false;
  press(['acDo', 'again']); await settle(); out.html.again = part.html();
  out.loop.drawn = drawn > 0;
  // ---------- further scenes, each from the start ----------
  const base = input.answers['by=day&agent=&of='], like = more => ({ ...structuredClone(base), ...more });
  const scene = () => { AC.got.clear(); AC.last = null; AC.all = AC.more = AC.how = false; AC.bad.clear(); AC.busy = ''; AC.by = 'day'; AC.agent = AC.of = ''; AC.open.clear(); AC.eye = null; down = false; instead = hold = null; };
  const read_ = async () => { part.load(); await settle(); await settle(); };
  const said = () => { const tip = doc.body.kids[0]; return tip && !tip.hidden ? [tip.lastChild.textContent, tip.firstChild.textContent, tip.style.transform] : null; };
  // (under the pointer, and at a touch: a strip 960 wide, the dial 200 across; what a finger drags over says nothing)
  scene(); await read_(); part.html();
  const key = base.rows[0].key, strip = element({ acCells: key }, [100, 50, 960, 10]), ring = element({ acCells: key, acRound: '' }, [0, 100, 200, 200]), usual = element({ acCells: 'usual' }, [100, 500, 960, 10]);
  const move = (type, target, x, y, pointerType = 'mouse') => { fire(type, { target, clientX: x, clientY: y, pointerType }); return said(); };
  const x = 100 + 960 * 9.3 / 24, around = r => [100 + r * Math.sin(2 * Math.PI * 9.3 / 24), 200 - r * Math.cos(2 * Math.PI * 9.3 / 24)];
  out.tip = { strip: move('pointermove', strip, x, 55), beside: move('pointermove', element({ other: '' }), x, 55), ring: move('pointermove', ring, ...around(92)), middle: move('pointermove', ring, ...around(60)),
    again: move('pointermove', ring, ...around(92)), outside: move('pointermove', ring, ...around(110)), usual: move('pointermove', usual, 100 + 960 * 22.5 / 24, 505), edge: move('pointermove', strip, 100, 55) };
  fire('pointerleave', {}); out.tip.dragged = move('pointermove', strip, x, 55, 'touch'); out.tip.pressed = move('pointerdown', strip, x, 55); out.tip.touched = move('pointerdown', strip, x, 55, 'touch');
  const dial = element({ acDial: '' }, [0, 100, 220, 220], { '[data-ac-cells]': ring, '.eye': element({}) });
  out.tip.gone = [['pointerleave', {}], ['scroll', {}], ['hashchange', {}], ['focusout', { target: dial }]].map(([type, e]) => { move('pointermove', strip, x, 55); const had = !!said(); fire(type, e); return [type, had, said()]; });
  // (the dial by the arrow keys, from the piece that goes on now)
  let taken = 0;
  const key_ = (k, more = {}) => { fire('keydown', { target: dial, key: k, preventDefault() { taken += 1; }, ...more }); return [k, AC.eye, dial.attrs['aria-valuenow'], dial.attrs['aria-valuetext'], !!said(), taken]; };
  out.keys = ['ArrowLeft', 'Home', 'ArrowLeft', 'ArrowRight', 'PageUp', 'PageDown', 'End', 'ArrowUp', 'Escape', 'Tab'].map(k => key_(k));
  out.keys.push(key_('ArrowDown', { metaKey: true }));
  out.html.eye = part.html();
  press(['acBy', 'week']); await settle(); await settle(); part.html();
  ring.dataset.acCells = AC.last.rows[0].key; out.keys_week = ['Home', 'PageUp', 'ArrowRight'].map(k => key_(k));
  // (another agent is asked for and cannot be read: nothing stands for its figures; of the same agents another day does)
  scene(); await read_(); part.html();
  down = true; press(['acAgent', 'claude']); out.html.changing = part.html(); await settle(); await settle(); draw('unread');
  press(['acAgent', '']); await settle(); await settle(); draw('returned');
  press(['acRow', base.rows[1].key]); await settle(); await settle(); draw('unread_day');
  down = false; press(['acDo', 'again']); await settle(); await settle(); draw('read_day');
  // (cleared while an answer is under way: that one is not drawn, the one asked for since is)
  scene(); await read_(); part.html(); AC.of = base.rows[1].key;
  hold = []; clock += 120000; part.load(); F.acForget(); out.html.clearing = part.html();
  const [before, since] = hold; hold = null;
  before(like({ clock: '2026-03-10 11:59' })); await settle(); await settle(); out.cleared = [AC.got.size, AC.of, !!since];
  since(like({ rows: base.rows.slice(0, 1).map(r => ({ ...r, covered: 0, total: 0, cells: r.cells.map(v => (v === null ? null : 0)), worked: r.worked.map(() => 0) })) })); await settle(); await settle(); draw('cleared');
  // (something else is asked for while an answer is under way: it is asked for as soon as that one is there)
  scene(); hold = []; part.load(); press(['acAgent', 'codex']); { const n = asked.length, [first] = hold; hold = null; first(like({})); await settle(); await settle(); await settle(); out.asked.meanwhile = asked.slice(n).map(a => a[0]); }
  // (of the answers the newest two dozen are kept)
  scene(); instead = () => like({}); for (let i = 0; i < 30; i++) { AC.of = `2026-01-${i}`; await read_(); } out.kept = [AC.got.size, [...AC.got.keys()].pop()];
  // (the deck still reads: asked every ten seconds, and it says how far it is; before anything is read there is no figure)
  scene(); instead = () => like({ read: { behind: true, bytes: 5e8, of: 2e9 } }); await read_(); out.loop.reading = await loads(60, 5); draw('reading');
  scene(); instead = () => like({ read: { behind: true, bytes: 0, of: 0 } }); await read_(); draw('reading_on');
  scene(); instead = () => like({ rows: [], open: null, run: null, usual: null, limits: [], read: { behind: true, bytes: 0, of: 0 } }); await read_(); out.loop.nothing = await loads(60, 5); draw('nothing');
  // (sixteen days: the newest ten, of a phone seven, and the one chosen wherever it is)
  const days = Array.from({ length: 16 }, (_, i) => ({ ...structuredClone(base.rows[i % 2]), key: new Date(Date.UTC(2026, 2, 10 - i)).toISOString().slice(0, 10) }));
  scene(); instead = () => like({ rows: days }); await read_(); draw('folded'); press(['acPick', days[13].key]); await settle(); await settle(); draw('folded_old'); press(['acDo', 'all']); draw('unfolded');
  scene(); instead = () => like({ rows: days }); given.phone = () => true; await read_(); draw('folded_phone'); given.phone = () => false;
  // (the agents alone; the person alone; hardly any work to their hours, and hundreds of hours of it)
  const mine = more => ({ rows: [{ ...base.rows[0], ...more }] });
  scene(); instead = () => like(mine({ person: 0, both: 0, words: 0, alone: base.rows[0].covered })); await read_(); draw('alone');
  scene(); instead = () => like(mine({ covered: 0, total: 0, both: 0, alone: 0, alone_longest: null })); await read_(); draw('nobody');
  scene(); instead = () => like(mine({ person: 36000, total: 3600 })); await read_(); draw('little');
  scene(); instead = () => like(mine({ person: 3600, total: 3600 * 412 })); await read_(); draw('much');
  scene(); instead = () => like(mine({ person: 3600, total: 60 })); await read_(); draw('hardly');
  scene(); instead = () => like(mine({ person: 20, both: 20, covered: 150, total: 150, alone: 130 })); await read_(); draw('seconds');
  // (a row that begins before the page's times were kept, and one that does not)
  scene(); instead = () => like({ there_since: '2026-03-10 08:15', ...mine({ partly: true }) }); await read_(); draw('since');
  scene(); instead = () => like({ there_since: '2026-03-10 08:15', ...mine({ partly: false }) }); await read_(); draw('whole');
  // (said something, and no time of this row came to it, of one agent and of all)
  scene(); instead = () => like({ agent: 'codex', ...mine({ person: 0, both: 0, words: 2 }) }); await read_(); draw('untimed_codex');
  scene(); instead = () => like(mine({ person: 0, both: 0, words: 2 })); await read_(); draw('untimed');
  // (where the hours went: more projects than the deck lists; more of the person than of the agents on one; a session
  // they spoke to that did no work; the pages alone, and no project)
  const open = more => ({ open: { key: base.rows[0].key, person: 15300, apart: 300, rest: { projects: 0, secs: 0, person: 0 }, projects: [], ...more } });
  const project = (i, secs, person) => ({ key: `f:/zq/${i}`, name: `zq/${i}`, matter: null, secs, person, words: 1, sessions: 1, list: [{ agent: 'claude', id: `zq-${i}`, kept: '', name: '', secs, person, longest: null, subs: 0, words: 1 }] });
  scene(); instead = () => like(open({ projects: Array.from({ length: 40 }, (_, i) => project(i, 1000, 120)), rest: { projects: 85, secs: 14400, person: 10200 } })); await read_(); draw('many'); press(['acDo', 'more']); draw('many_all');
  scene(); instead = () => like(open({ projects: [project(1, 120, 1800), project(2, 0, 120)] })); press(['acOpen', 'f:/zq/2']); await read_(); draw('mostly_me');
  scene(); instead = () => like({ ...mine({ alone_longest: { from: 1000, to: 1020, begins: '2026-03-10 10:00', ends: '2026-03-10 10:00' } }), ...open({ projects: [project(1, 600, 20), project(2, 0, 12)], apart: 12 }) }); await read_(); draw('moments');
  scene(); instead = () => like({ by: 'week', ...mine({ alone_longest: { from: 1000, to: 1020, begins: '2026-03-10 10:00', ends: '2026-03-10 10:00' }, longest: { from: 1000, to: 1040, begins: '2026-03-10 10:00', ends: '2026-03-10 10:01' } }) }); await read_(); draw('moments_week');
  scene(); instead = () => like({ ...mine({ covered: 0, total: 0, both: 0, alone: 0, person: 900, words: 0 }), ...open({ person: 900, apart: 900 }) }); await read_(); draw('pages_only');
  // (what it cost: a model without a price is said to have none, and never drawn as nothing; a star where a part has
  // none; a few cents, and thousands of dollars, on a phone and in a row of the table without cents)
  const cost = (cost, unpriced = false, tokens = 1234567, hit = .9512) => ({ spent: { cost, unpriced, tokens, hit } });
  const priced = more => ({ ...mine(more), ...open({ projects: [{ ...project(1, 600, 20), ...more, list: [{ ...project(1, 600, 20).list[0], ...more }] }] }) });
  for (const [name, x] of [['cost_none', cost(null, true, 950, null)], ['cost_part', cost(12.345, true)], ['cost_cents', cost(.004)], ['cost_much', cost(12345.6, false, 3.42e9)]]) {
    scene(); instead = () => like(priced(x)); press(['acOpen', 'f:/zq/1']); await read_(); draw(name);
  }
  scene(); instead = () => like({ ...priced(cost(5)), spend_behind: true }); await read_(); draw('cost_behind');
  scene(); instead = () => like({ ...priced({ spent: null }), spend_behind: true }); await read_(); draw('cost_unread');
  // (the last quarter hour of the day going on, by the same measure for both: of what has passed of it)
  { const n = base.rows[0].cells.length, end = v => Array.from({ length: n }, (_, i) => (i === n - 1 ? v : 0)); scene(); instead = () => like({ clock: '2026-03-10 23:50', ...mine({ cells: end(1), worked: end(300), there: end(300), passed: end(300).map((v, i) => (i === n - 1 ? 300 : 900)) }) }); await read_(); draw('late'); }
  // (a day that has just begun; days on which nothing worked; what there is no estimate of, and why)
  scene(); instead = () => like({ rows: [{ ...base.rows[0], covered: 0, total: 0, until: base.rows[0].since, free: null, longest: null }] }); await read_(); draw('begun');
  scene(); instead = () => like({ usual: { days: 6, covered: 0, free: 86400, hours: Array(24).fill(0), ranges: [[0, 24]] } }); await read_(); draw('idle');
  scene(); instead = () => like({ limits: ['reading', 'old', 'little'].map(why => ({ agent: 'claude', pct: 40, anew: '2026-03-13 12:00', why })) }); await read_(); draw('whys');
  // (「回到今天」 pressed by a key is gone with its press: the row it led to has the focus; pressed by the pointer, nothing)
  scene(); await read_(); const row = { focused: [], focus(o) { this.focused.push(o); } };
  doc.activeElement = doc.body; doc.querySelector = sel => (sel === '[data-ac-pick][aria-pressed="true"]' ? row : null);
  press(['acPick', base.rows[1].key]); press(['acPick', ''], 0); out.focused = row.focused; doc.querySelector = () => null;
  scene();
  // (what cannot be read of one asking is asked for again ever more seldom, whatever comes of another)
  { const far = {}, asks = k => { far[k] = (far[k] || 0) + 1; return k.startsWith('by=week') ? null : like({}); };
    await settle(); await settle(); scene(); AC.by = 'week'; instead = asks; for (let s = 0; s <= 240; s += 5) { F.fig.load(); await settle(); part.load(); await settle(); await settle(); clock += 5000; } out.loop.apart = far; }
  // (an older day looked at, and today went on meanwhile: the row and the panel have one today, asked for once; back on
  // today, the projects of before are not shown beside what the day has come to since, but read again)
  { await settle(); await settle(); scene(); const [now_, older] = base.rows.map(r => r.key), T = out.one_today = {}; let secs = 3600, fails = false, n = 0;
    const gone = () => { const p = asked.slice(n).map(a => a[0].split('&of=')[1]); n = asked.length; return p; }, panel = () => ((part.html().match(new RegExp(`data-ac-pick="${now_}"[^]*?</tr>`)) || [''])[0]).replace(/<[^>]+>/g, ' ').replace(/^[^>]*>/, '').trim().split(/\s+/).join(' ');
    const both = () => [F.fig.list()[0].value.replace(/<[^>]+>/g, ''), panel()], beat = async s => { for (let i = 0; i < s; i += 5) { clock += 5000; F.fig.load(); part.load(); await settle(); await settle(); } };
    const tells = k => (fails && k.endsWith(older) ? null : like({ rows: [{ ...base.rows[0], total: secs }, base.rows[1]], open: { ...base.open, key: k.endsWith(older) ? older : now_, projects: k.endsWith(older) ? base.open.projects : secs > 3600 ? base.open.projects : [] } }));
    instead = tells; F.fig.load(); await settle(); await settle(); part.load(); await settle(); T.first = both(); gone();
    clock += 30000; secs = 7200; press(['acRow', older]); await settle(); await settle(); T.older = both(); T.older_asked = gone();
    await beat(180); T.minutes = gone(); secs = 10800; await beat(60); T.later = both(); gone();
    press(['acPick', '']); T.back = [/没有会话在干活/.test(part.html()), /读取中/.test(part.html())]; await settle(); await settle(); T.back.push(gone(), /made-up\/proj-one/.test(part.html()));
    // (the older day cannot be read at all: today goes on in both places)
    scene(); instead = tells; secs = 3600; part.load(); await settle(); await settle(); part.html(); fails = true; press(['acRow', older]); await settle(); await settle(); part.html(); secs = 18000; await beat(65); T.unread = [...both(), /没读到/.test(part.html())]; }
  await settle(); await settle(); scene();
  // ---------- today's figures, in the row and on the desk's card: of today and of all agents, whatever the panel is set to ----------
  await settle(); await settle(); scene();
  { const fig = F.fig, list = () => fig.list().map(f => [f.k, f.name, f.value, f.sub]), T = out.today = { part: fig.part, none: [list(), fig.note(), fig.strip(), fig.day()] }, load = async () => { fig.load(); if (given.route.name === 'over') part.load(); await settle(); await settle(); };  // (the page draws both)
    let n = asked.length; const paths = () => { const p = asked.slice(n).map(a => a[0].replace('/api/usage?active=1&', '')); n = asked.length; return p; };
    await load(); part.load(); await settle(); T.once = paths();  // (the panel shows the same: asked for once)
    T.list = list(); T.day = fig.day(); T.note = fig.note(); T.strip = fig.strip(); given.LANG = 'en'; T.list_en = list(); given.LANG = 'zh';
    press(['acBy', 'week']); await settle(); press(['acAgent', 'codex']); await settle(); await settle(); paths(); T.apart = JSON.stringify(list()) === JSON.stringify(T.list);
    clock += 61000; await load(); await settle(); part.load(); await settle(); T.both = paths();
    for (const t of fig.threads()) { T['thread_' + t.key] = t.body(); }
    { const cells = (key, of) => element({ acCells: key, ...(of ? { acOf: of } : {}) }, [100, 50, 960, 10]), key = base.rows[0].key; T.tip = [move('pointermove', cells(key, 'today'), x, 55), move('pointermove', cells(key), x, 55)]; fire('pointerleave', {}); }
    // (on the desk, with its card: what it needs and nothing of the panel's; without it nothing is drawn anew)
    given.route = { name: 'desk' }; card = true; clock += 61000; paths(); let d = drawn; await load(); T.card = [paths(), drawn > d];
    card = false; clock += 61000; d = drawn; await load(); T.no_card = drawn > d; paths();
    // (the counts cleared with the card on the desk: what was there is gone at once)
    card = true; d = drawn; F.acForget(); T.cleared = [drawn > d, list()[0][2]]; card = false; given.route = { name: 'over' };
    // (it cannot be read: said, with a way to ask again; what was read before stays, said to be of then)
    scene(); down = true; await load(); T.failed = fig.note(); down = false; fire('click', { target: element({ acToday: '' }), detail: 1 }); await settle(); await settle(); T.again = [list()[0][2], fig.note()];
    clock += 61000; down = true; await load(); T.stale = [list()[0][2], fig.note()];
    scene(); instead = () => like({ read: { behind: true, bytes: 5, of: 10 } }); await load(); T.behind = fig.note();
    scene(); instead = () => like({ open: null }); await load(); T.unread = fig.threads()[1].body();
    scene(); instead = () => like({ open: { ...base.open, key: base.rows[0].key, projects: [], rest: null } }); await load(); T.nowhere = fig.threads()[1].body(); scene(); }
  // (whatever the deck would answer, it is drawn as text, or not at all)
  out.hostile = [];
  for (const h of input.hostile) {
    AC.got.clear(); AC.of = ''; AC.agent = ''; AC.by = h.by === 'week' ? 'week' : 'day'; AC.how = AC.all = AC.more = true;
    AC.got.set(`by=${AC.by}&agent=&of=`, { j: h, at: clock }); AC.got.set('by=day&agent=&of=', { j: h, at: clock });
    for (const p of (h.open && Array.isArray(h.open.projects) ? h.open.projects : [])) if (p && typeof p.key === 'string') AC.open.add(p.key);
    const row = () => [...F.fig.list().flatMap(f => [f.value, f.sub]), F.fig.note(), F.fig.strip(), F.fig.day(), ...F.fig.threads().map(t => t.body())].join('');
    given.LANG = 'zh'; out.hostile.push(part.html(), row()); given.LANG = 'en'; out.hostile.push(part.html(), row());
    if (Array.isArray(h.rows)) for (const r of h.rows) if (r && typeof r === 'object') for (const at of [0, .5, .999]) F.acSay(h, r, at);
  }
  process.stdout.write(JSON.stringify(out));
})().catch(e => { console.error(e); process.exit(1); });
