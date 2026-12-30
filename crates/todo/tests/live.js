// A person at their own list while the deck is slow, answers get lost, sessions and another window change it: todo.js
// whole, on a small page of its own (crates/publish/tests/small_page.js), with the deck of the test behind it (live.rs):
// every act and every reading is done by the list's own code, but when each reaches the deck and when its answer
// reaches the page is in this file's hands, and so is the clock, the page's and the deck's alike (`pass`).
//
// stdin: a line {"root": the repository, "demo", "other": two projects, "mark": the text the first one's name ends with,
//        "runs": how many random days, "seed"}; then a line for each thing asked
// stdout: a line for each thing asked of the deck ({"act"}, {"get"}, {"later"}, … : live.rs),
//         and at the end {"done": what was gone through}

const fs = require('fs');
const { input, deck, tell } = require('../../deck/tests/by_lines.js');
const { line, block, stmt, worldOf } = require('../../deck/tests/from_page.js');
const { Page } = require('../../publish/tests/small_page.js');
const read = f => fs.readFileSync(`${input.root}/${f}`, 'utf8'), app = read('web/app.js'), desk = read('web/desk.js'), place = read('web/place.js'), kept = read('web/kept.js');
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
let story = [];  // (what was done so far: said when something is wrong)
const must = (is, what, ...more) => { if (!is) throw new Error(`${what} ${more.map(x => (typeof x === 'string' ? x : JSON.stringify(x))).join(' ')}\n  after: ${story.slice(process.env.STURNUS_LIVE_TALK ? 0 : -60).join('\n         ')}`); };

// (of an element, what this page asks and the small one does not say)
Object.defineProperties(Object.getPrototypeOf(new Page().body), {
  clientWidth: { get: () => 1200 }, scrollHeight: { get: () => 40 }, validity: { get: () => ({ valid: true }) },
  getBoundingClientRect: { value: () => ({ top: 0, bottom: 40 }) }, scrollIntoView: { value() {} },
});

// ---------- the clock ----------
let NOW = 0, seats = [];
class Clock extends Date { constructor(...a) { if (a.length) super(...a); else super(NOW); } static now() { return NOW; } }
const settle = async () => { for (let n = 0; n < 4; n++) await new Promise(r => setImmediate(r)); };
async function pass(ms) {
  const end = NOW + ms, on = to => { if (to > NOW) { deck({ later: (to - NOW) / 1000 }); NOW = to; } };
  await settle();
  for (;;) {
    const due = seats.flatMap(s => s.timers.map(t => [s, t])).filter(([, t]) => t.at <= end).sort(([, a], [, b]) => a.at - b.at || a.n - b.n)[0];
    if (!due) break;
    on(due[1].at);
    due[0].timers.splice(due[0].timers.indexOf(due[1]), 1);
    due[1].f();
    await settle();
  }
  on(end);
}
// (the machine sleeps so long: what was due meanwhile is due once, as it wakes. FIRST: what comes before that)
async function sleep(ms, first) { deck({ later: ms / 1000 }); NOW += ms; for (const s of seats) for (const t of s.timers) t.at = Math.max(t.at, NOW + 1); if (first) { first(); await settle(); } await pass(100); }
async function fresh() { for (const s of seats) s.gone = true; seats = []; story = []; deck({ fresh: true }); NOW = Math.round(deck({ now: true }) * 1000); }

// ---------- a window of the person's ----------
// (the page's script, in the world G: outside the class, whose code may hold no `with`)
function loadedIn(g) { with (worldOf(g)) { eval(__text); } }
const SESSION = { a: { id: 'claude:a', state: 'idle' }, b: { id: 'claude:b', state: 'working' } };
class Seat {
  constructor({ hash = '#/tasks', key = 'page', phone = false, lang = 'zh', kept: had = {}, loses = null } = {}) {
    const page = this.page = new Page(), me = this, timer = (f, ms = 0) => { const t = { at: NOW + Math.max(0, ms || 0), f, n: ++me.n }; me.timers.push(t); return t.n; };
    Object.assign(this, { key, n: 0, timers: [], wire: [], toasts: [], undo: [], sent: [], nos: [], reads: 0, kept: had, lag: 30, loses, hidden: false, held: false, opened: [], gone: false, stays: 0, last: null });
    // (the boxes of the new sessions' forms, as kept.js has them: each project's has its own words, and whose they are)
    const forms = new Map(); let at = '';
    const box = () => forms.get(at) || forms.set(at, { words: '', of: null }).get(at);
    const g = this.g = {
      window: { parseRoute: () => ({ name: 'home' }), dkCardKey: () => '', addEventListener: (t, f) => page.listen(t, f), render() { const p = g.route.name === 'tasks' && g.DKPLUG.pages.tasks; if (p) p.draw(); } },
      document: { addEventListener: (t, f) => page.listen(t, f), get hidden() { return me.hidden; }, body: page.body, get activeElement() { return page.active; }, contains: x => page.body.contains(x),
        getElementById: id => [...page.body.inside()].find(x => x.id === id) || null, querySelector: s => page.body.querySelector(s), querySelectorAll: s => page.body.querySelectorAll(s) },
      $: s => page.body.querySelector(s), CSS: { escape: String }, location: { hash }, innerHeight: 900, getSelection: () => '', Date: Clock, performance: { now: () => NOW },
      setTimeout: timer, clearTimeout: n => { me.timers = me.timers.filter(t => t.n !== n); }, requestAnimationFrame: f => timer(f, 16), cancelAnimationFrame: n => { me.timers = me.timers.filter(t => t.n !== n); },
      localStorage: new Proxy({}, { get: (_, k) => ({ getItem: k => me.kept[k] ?? null, setItem: (k, v) => { me.kept[k] = String(v); me.told(k); }, removeItem: k => { delete me.kept[k]; me.told(k); } }[k]), ownKeys: () => Object.keys(me.kept), getOwnPropertyDescriptor: (_, k) => ({ value: me.kept[k], enumerable: true, configurable: true }) }),
      store: { get: (k, d) => (k in me.kept ? JSON.parse(me.kept[k]) : d), set: (k, v) => { me.kept[k] = JSON.stringify(v); } },
      LANG: lang, tt: (zh, en) => (g.LANG === 'en' ? en : zh), route: { name: 'tasks', mine: true }, sig: {}, DK: { d: { cards: [] } }, AG: { j: {} }, nsAsked: 0,
      KV: { full: {}, all: null, seed: '', get words() { return box().words; }, set words(x) { box().words = x; if (!x) box().of = null; }, get of() { return box().of; }, set of(x) { box().of = x; } }, kWordsFor: id => { at = id || ''; }, WORDS: new Map(), DKC: {}, OV: { plugged: 0 },
      S: { sessions: [{ ...SESSION.a, title: `Ses A ${input.mark}` }, { ...SESSION.b, title: 'Ses B' }], kept: [{ id: 's-a', kind: 'claude', live: 'claude:a', at: 9, matter: { id: input.demo, title: 'Demo' } }, { id: 's-b', kind: 'codex', live: 'claude:b', at: 8, matter: { id: input.demo, title: 'Demo' } }, { id: 's-c', kind: 'claude', live: null, at: 7, title: 'Ses C', matter: { id: input.demo, title: 'Demo' } }] },
      // (drawn by a stand-in: an agent's mark, the words of a report, the way in for one's voice; how a session stands is said by the test)
      mark: (kind, st) => `<i class="mk" data-kind="${kind}" data-st="${st || ''}"></i>`, mdInline: s => g.esc(s), micBtn: () => '', standing: s => [s.state, { working: '工作中', idle: '空闲', waiting: '等你' }[s.state]],
      render: () => g.window.render(), parseRoute: () => g.window.parseRoute(), build() {}, dkPlugged() {}, plugLoad() {}, dkK: id => `#/k/${id}`, dkStill: () => true, phone: () => phone, underPress: () => me.held || !!page.down,
      ovStay: (el, f) => { me.stays++; f(); }, stayPut: (el, f) => f(), OLD: { build() { g.$('#view').innerHTML = '<div class="page"><div class="h-title"><h2>任务</h2></div></div>'; } }, renderTasks() {},
      toast: (m, ok = true) => me.toasts.push([m, ok]), kUndo: (text, back) => me.undo.push({ text, back }), openTask: id => me.opened.push(id), openNew: (...a) => me.opened.push(a),
      api: (name, body, most) => { must(name === 'todo' && most > 0, 'asked of another, or for ever', name); me.sent.push(JSON.parse(JSON.stringify(body))); return me.ask({ act: me.sent[me.sent.length - 1] }, most); },
      dkGet: (get, most) => { must(most > 0, 'waited for, for ever', get); me.reads++; return me.ask({ get }, most); }, fetch: (url, o) => { must(url === '/api/todo' && o.keepalive, 'left as it should not be'); const b = JSON.parse(o.body); if (me.last) me.last.push(b); else deck({ act: b }); return Promise.resolve(); }, __x: {},
    };
    const real = [stmt(app, 'const I = {'), ...['const esc = ', 'const chev = ', 'function draw(', 'const FULL = ', 'const TASKX = ', 'const taskOpen = '].map(b => line(app, b)),
      ...['const DKPLUG = ', 'const DKX = ', 'const DK_CTRL = ', 'const dkCtrl = ', 'const dkDay = ', 'const dkDate = ', 'const dkMatter = ', 'const dkHref = '].map(b => line(desk, b)),
      ...['const plRepos = ', 'const plIs = '].map(b => line(place, b)), block(kept, 'const kNewProj = '),
      ...['const kOf = ', 'const kLive = ', 'const kTitle = ', 'const kStand = ', 'const kAt = ', 'const kNewHref = ', 'const kOnRows = '].map(b => line(kept, b))].join('\n');
    g.__text = `'use strict';\n${real}\n__w({ esc, DKPLUG, TASKX });\n${read('crates/todo/web/todo.js')}\nObject.assign(__x, { TD, tdPlace, tdRead, tdIso, tdRows, tdBox, tdToday });`;
    g.__w = names => Object.assign(g, names);
    page.body.innerHTML = '<div id="crumbs"></div><div id="view"></div><div id="other"></div>';
    loadedIn(g);
    this.TD = g.__x.TD;
    if (key === 'page') { g.route = g.parseRoute(); g.DKPLUG.pages.tasks.build(); } else g.$('#other').innerHTML = `<div${key === 'over' ? ' id="ov"' : key.startsWith('m:') ? ' id="dkBrief"' : ''}>${g.__x.tdPlace(key)}</div>`;
    // (the frame reads the deck's state every two seconds, and draws)
    const beat = () => { if (this.gone) return; g.render(); timer(beat, 2000); };
    seats.push(this);
    beat();
  }
  // (asked of the deck: W.there, when it reached it and what was answered. By itself it takes LAG; LOSES says of an act
  // whether it does not get there ('never') or its answer does not come back ('lost'). MOST seconds the page waits: it may
  // get there after that)
  ask(w, most) {
    return new Promise((ok, no) => {
      Object.assign(w, { ok, no }); this.wire.push(w);
      this.g.setTimeout(() => { if (this.wire.includes(w)) { w.late = !('came' in w); this.lose(w); } }, most * 1000);
      const lag = typeof this.lag === 'function' ? this.lag(w) : this.lag;
      if (lag === null) return;
      const fate = this.loses ? this.loses(w) : '';
      if (w.act && process.env.STURNUS_LIVE_TALK) {  // (what is asked of the deck and what comes back, between the steps of a day that failed)
        const at = () => ((NOW % 864e5) / 1000).toFixed(1), { do: what, id } = w.act;
        story.push(`${at()}   > ${JSON.stringify(w.act)} ${fate}`);
        w.ok = v => { story.push(`${at()}   < ${what} ${id} ${v.ok ? v.id : v.msg}`); ok(v); }; w.no = e => { story.push(`${at()}   < ${what} ${id} ${e.message}`); no(e); };
      }
      this.g.setTimeout(() => { if (fate !== 'never') this.arrive(w); }, lag / 2);
      this.g.setTimeout(() => (fate ? this.lose(w) : this.land(w)), lag);
    });
  }
  arrive(w) {
    if ('came' in w || !(w.late || this.wire.includes(w))) return w.came;
    w.came = deck(w.act ? { act: w.act } : { get: w.get });
    if (w.late && w.act) { late.n++; if (w.came.old) late.old++; if (process.env.STURNUS_LIVE_TALK) story.push(`${((NOW % 864e5) / 1000).toFixed(1)}   ! late: ${JSON.stringify(w.act)} ${w.came.old ? 'not done' : w.came.ok ? 'done' : w.came.msg}`); }
    return w.came;
  }
  land(w) { if (!this.wire.includes(w)) return; this.arrive(w); this.wire.splice(this.wire.indexOf(w), 1); if (w.act && !w.came.ok) this.nos.push([w.act, w.came.msg]); w.ok(w.came); }
  lose(w) { if (!this.wire.includes(w)) return; this.wire.splice(this.wire.indexOf(w), 1); w.no(new Error('no way there')); }
  acts() { return this.wire.filter(w => w.act); }
  // (the other windows of this browser hear of it when something is kept or let go of here: those that have the same KEPT)
  told(k) { for (const s of seats) if (s !== this && !s.gone && s.kept === this.kept) s.g.setTimeout(() => s.page.fire('storage', s.page.body, { key: k, newValue: this.kept[k] ?? null }), 5); }
  // ---- what is on the page
  at(sel) { return this.page.body.querySelector(sel); }
  all(sel) { return this.page.body.querySelectorAll(sel); }
  need(sel) { const el = this.at(sel); must(el, 'not on the page:', sel, this.at('[data-td]').innerHTML.length > 9000 ? '' : this.at('.td-l').innerHTML); return el; }
  get field() { return [...this.page.body.inside()].find(x => x.id === `tdIn-${this.key}`); }
  text(el) { return el ? el.textContent.replace(/\s+/g, ' ').trim() : ''; }
  titles(sel) { return this.all(`${sel} [data-td-row]`).map(r => { const t = r.querySelector('[data-td-title]'); return t ? t.value : this.text(r.querySelector('.td-n')); }); }
  rowOf(title) { return this.all('[data-td-row]').find(r => { const t = r.querySelector('[data-td-title]'); return (t ? t.value : this.text(r.querySelector('.td-n'))) === title.replace(/\s+/g, ' ').trim(); }) || null; }
  // (the form opened: what is put there stands after what is there already, and with it whose it is. A session started
  // from it: it is empty)
  form() { const { KV } = this.g; KV.words = [KV.words, KV.seed].filter(Boolean).join('\n'); KV.seed = ''; return KV; }
  async starts(kept, text = this.g.KV.words) { const { KV } = this.g, { of } = KV; Object.assign(KV, { words: '', of: null }); this.page.fire('kstarted', this.page.body, { detail: { kept, text, of } }); await pass(100); }
  // (the form asked for, from the row of the task TITLE)
  async forms(title) { if (this.at('.td-r.open')) await this.press('[data-td-shut]'); await this.open(title); await this.press('[data-td-give]'); await this.press('[data-td-newses]'); await pass(100); return this.form(); }
  // ---- what the person does
  async write(text) { const f = this.field; f.focus(); f.setSelectionRange(f.value.length, f.value.length); this.page.write(text); await settle(); }
  async key1(k, more) { this.page.key(k, more); await pass(5); }  // (no two in one instant)
  async say(text) { await this.write(text); await this.key1('Enter'); }
  async press(what) { const el = typeof what === 'string' ? this.need(what) : what; must(el && this.page.press(el), 'cannot be pressed:', what); await settle(); }
  async choose(sel, v) { this.page.choose(this.need(sel), v); await settle(); }
  async open(title) { const r = this.rowOf(title); must(r, 'no such row', title, this.titles('')); await this.press(r.querySelector('[data-td-open]')); }
  async into(field, text) { this.need(`[data-td-${field}]`).focus(); const f = this.page.active; must(f.matches(`[data-td-${field}]`), 'the keys are not in the field', field); f.value = ''; f.setSelectionRange(0, 0); if (!text) this.page.fire('input', f); this.page.write(text); await settle(); }
}
const view = () => deck({ view: true }), late = { n: 0, old: 0 }, outs = p => Object.keys(p.kept).filter(k => k.startsWith('deck.todoOut.'));
const rows = () => view().rows, on = at => rows().filter(r => r.at === at).map(r => r.title);
const act = o => { deck({ later: .001 }); NOW += 1; const r = deck({ act: o }); must(r.ok, 'the deck refused', o, r); return r; };
const add = (title, more) => act({ do: 'add', title, ...more }).id;
const session = (name, kind, body, cwd = '/w/demo') => deck({ session: [name, cwd, `todo-${kind}`, body] });

// ---------- one after the other ----------
const CASES = {
  async 'a line written, and Enter: it is for today, and the line is free for the next'() {
    const p = new Seat(); await pass(100);
    must(p.at('.td-first'), 'not said what this is', p.text(p.at('.td-l')));
    await p.say('给狗买药'); must(p.field.value === '' && p.page.active === p.field, 'the line is not free');
    await p.say('寄合同'); await pass(100);
    must(same(on('today'), ['给狗买药', '寄合同']) && same(p.titles('.g-today'), ['给狗买药', '寄合同']), 'on the list', on('today'), p.titles('.g-today'));
    must(!p.toasts.length && p.sent.every(a => a.do === 'add' && /^d-[0-9a-f]{10}$/.test(a.id)), 'said', p.toasts, p.sent);
    // (nothing written: nothing put down)
    await p.key1('Enter'); await p.say('   '); await pass(100); must(rows().length === 2, 'an empty one');
  },
  async 'a day in the words is read, said under the line, and can be left in the words'() {
    const p = new Seat(); await pass(100);
    await p.write('周五前寄合同'); must(p.text(p.at('.td-said')).startsWith('周五'), 'not said', p.text(p.at('.td-u')));
    await p.key1('Enter'); await pass(100);
    must(same(rows().map(r => [r.title, r.day, r.at]), [['寄合同', '2026-12-25', 'week']]), 'read', rows());
    await p.write('明天 交周报'); await p.press('[data-td-off]'); must(!p.at('.td-said') && p.page.active === p.field && p.field.value === '明天 交周报', 'taken for a day still');
    await p.key1('Enter'); await pass(100); must(rows().some(r => r.title === '明天 交周报' && r.at === 'today'), 'left in the words', rows());
    // (a part of the words taken for no day is none either; and what stands under the line is what Enter does, a list's name in it or not)
    await p.write('submit next friday'); await p.press('[data-td-off]'); must(!p.at('.td-said'), 'a part of them read', p.text(p.at('.td-u'))); await p.key1('Enter'); await pass(100); must(rows().some(r => r.title === 'submit next friday' && r.at === 'today'), 'cut', rows());
    add('浇花', { list: '生活', to: 'later' }); await pass(2100); await p.write('寄信 明天 #生活'); must(p.text(p.at('.td-said')).startsWith('明天'), 'not said', p.text(p.at('.td-u'))); await p.press('[data-td-to="later"]'); must(!p.at('.td-said'), 'still a day'); await p.key1('Enter'); await pass(100);
    must(rows().some(r => r.title === '寄信 明天' && r.at === 'later' && r.list === '生活'), 'not as it was said', rows());
    // (the next one is read again)
    await p.press('[data-td-to="today"]'); await p.say('每周一 交周报'); await p.press('[data-td-to="later"]'); await p.say('以后学吉他'); await pass(100);
    must(rows().some(r => r.title === '交周报' && r.every === 'week' && r.day === '2026-12-28') && rows().some(r => r.title === '以后学吉他' && r.at === 'later'), 'the next', rows());
    must(p.toasts.some(t => t[0].includes('会重复的')), 'where it went is not said', p.toasts);
  },
  async 'the words of a day, one by one, and on every day of three years'() {
    const X = new Seat().g.__x, num = s => Date.parse(s) / 864e5, t = num('2026-12-25'), get = (s, t) => X.tdRead(s, t, []);
    for (const l of read('crates/todo/tests/days.txt').split('\n').filter(l => l && !l.startsWith('//'))) {
      const [text, want] = l.split(' => '), r = get(text, t);
      must(want === r.title + (r.said ? ` | ${[r.every && `every ${r.every}`, r.on || '', r.span === 'week' ? 'week of' : '', r.day].filter(Boolean).join(' ')}` : ''), 'read as another day:', text, r);
    }
    const wd = n => (((n + 3) % 7) + 7) % 7, mon = n => n - wd(n);
    for (let t = num('2026-01-01'); t < num('2029-01-01'); t++) {
      const day = s => { const r = get(`${s} x`, t); return r.day ? num(r.day) : null; };
      [...'一二三四五六日'].forEach((c, i) => {
        const [a, b, z] = [day(`周${c}`), day(`下周${c}`), day(`这周${c}`)], e = day(`by ${['mon', 'tue', 'wed', 'thu', 'fri', 'sat', 'sun'][i]}`);
        must(wd(a) === i && a >= t && a < t + 7 && e === a && b === mon(t) + 7 + i && z === (mon(t) + i < t ? null : mon(t) + i), 'a weekday', c, t, a, b, z);
      });
      for (const n of [1, 5, 28, 29, 30, 31]) { const a = day(`${n}号`), m = day(`2月${n > 29 ? 28 : n}日`); must(a >= t && a < t + 62 && new Date(a * 864e5).getUTCDate() === n && m >= t && new Date(m * 864e5).getUTCMonth() === 1, 'a day of the month', n, t, a, m); }
      const [y, mo, d] = [0, 1, 2].map(i => +new Date(t * 864e5).toISOString().slice(0, 10).split('-')[i]), of = (y, m, d) => Date.UTC(y, m - 1, d) / 864e5, last = (y, m) => Date.UTC(y, m, 0) / 864e5;
      must(day('明年1月3日') === of(y + 1, 1, 3) && day('1月初') === (mo === 1 && d === 1 ? t : of(y + 1, 1, 1)) && day('2月底') === (last(y, 2) >= t ? last(y, 2) : last(y + 1, 2)) && day('年底') === of(y, 12, 31), 'in words of a month', t);
      must(day('一个月后') === Math.min(of(y, mo + 1, d), last(y, mo + 1)) && day('半年内') === Math.min(of(y, mo + 6, d), last(y, mo + 6)) && day('三天后') === t + 3 && day('二十一天内') === t + 21, 'so many on', t, day('一个月后'), day('半年内'));
      const end = day('月底'), next = day('下个月'); must(new Date((end + 1) * 864e5).getUTCDate() === 1 && end >= t && end < t + 31 && next === end + 1 && day('下周') === mon(t) + 7 && day('明天') === t + 1 && day('周末') === Math.max(t, mon(t) + 5), 'the end of a month', t, end, next);
    }
  },
  async 'a project or a list by #, by the keys'() {
    add('old', { list: '生活' });
    const p = new Seat(); await pass(100);
    await p.write('改首页 #de'); must(p.text(p.need('.td-menu .on')).startsWith(`Demo ${input.mark}`), 'offered', p.text(p.at('.td-menu')));
    await p.key1('ArrowDown'); must(p.text(p.need('.td-menu .on')).includes('新清单'), 'the next one', p.text(p.at('.td-menu')));
    await p.key1('ArrowUp'); await p.key1('Enter');
    must(p.field.value === '改首页' && p.text(p.need('[data-td-untag]')).startsWith(`Demo ${input.mark}`) && !rows().some(r => r.title === '改首页'), 'picked', p.field.value);
    await p.key1('Enter'); await pass(100); must(rows().some(r => r.title === '改首页' && r.matter === input.demo), 'on the project', rows());
    // (by the mouse: it is taken as it was shown, and the line keeps the keys)
    await p.write('改页脚 #de'); await p.press(p.all('.td-menu button')[0]); must(p.field.value === '改页脚' && p.page.active === p.field && p.text(p.need('[data-td-untag]')).startsWith(`Demo ${input.mark}`), 'not taken', p.field.value); await p.key1('Enter'); await pass(100); must(rows().some(r => r.title === '改页脚' && r.matter === input.demo), 'not on it', rows());
    // (one written out whole is that one; one there is not is a new list; a number is a number)
    await p.say('买菜 #生活'); await p.write('练琴 #音乐'); await p.key1('Enter'); await p.key1('Enter'); await p.say('修 #12'); await pass(100);
    must(same(rows().filter(r => /买菜|练琴|修/.test(r.title)).map(r => [r.title, r.list]), [['买菜', '生活'], ['练琴', '音乐'], ['修 #12', '']]), 'lists', rows());
    // (Escape leaves the word as it is)
    await p.write('看 #生'); await p.key1('Escape'); must(!p.at('.td-menu button') && p.field.value === '看 #生', 'still offered'); await p.key1('Enter'); await pass(50);
    must(rows().some(r => r.title === '看 #生'), 'the words', rows());
  },
  async 'while an input method composes, Enter is its own and nothing is drawn'() {
    const p = new Seat(); await pass(100);
    p.field.focus(); p.page.fire('compositionstart', p.field); p.page.write('zhou'); const under = p.at('.td-u').innerHTML;
    await p.key1('Enter', { keyCode: 229 }); await pass(4000); must(!p.sent.length && p.field.value === 'zhou' && p.at('.td-u').innerHTML === under, 'taken for its own', p.sent);
    p.field.value = '周报'; p.page.fire('input', p.field); p.page.fire('compositionend', p.field); await p.key1('Enter'); await pass(100);
    must(same(on('today'), ['周报']), 'put down', rows());
  },
  async 'the answer to it is lost: it is on the list once'() {
    const p = new Seat(); await pass(100);
    p.lag = null; await p.say('买牛奶'); const [w] = p.acts(); p.arrive(w); p.lose(w); await settle();
    must(p.toasts.length === 1 && !p.toasts[0][1] && p.at('.wait') && p.text(p.at('.wait .td-n')) === '买牛奶' && p.field.value === '', 'said', p.toasts, p.text(p.at('.td-l')));
    // (others are written meanwhile, and get there first)
    p.lag = 30; await p.say('买面包'); await pass(6000);
    must(same(on('today').sort(), ['买牛奶', '买面包'].sort()) && !p.at('.wait') && p.toasts.length === 1 && !Object.keys(p.kept).some(k => k.startsWith('deck.todoOut.')), 'once', on('today'), p.toasts, p.kept);
  },
  async 'put down while the deck is away: it is for the day it was written on, whenever it gets there'() {
    const p = new Seat(); await pass(100); p.loses = () => 'never';
    await p.say('寄合同'); await p.press('[data-td-to="week"]'); await p.say('订票'); await sleep(864e5);
    // (a day has gone by on the page too: tomorrow is the one after it)
    await p.write('明天 寄信'); must(p.text(p.at('.td-said')).includes('12月25日'), 'counted from the day before', p.text(p.at('.td-u'))); await p.key1('Enter'); await sleep(5 * 864e5); p.loses = null; await pass(9000);
    must(same(rows().map(r => [r.title, r.day, r.span]).sort(), [['寄信', '2026-12-25', 'day'], ['寄合同', '2026-12-23', 'day'], ['订票', '2026-12-21', 'week']].sort()), 'on another day', rows());
    // (and what the list says when nothing was ever read: it is put down all the same)
    p.gone = true; seats = []; const q = new Seat({ loses: () => 'never' }); await pass(500); await q.say('买电池'); must(q.field.value === '' && Object.keys(q.kept).some(k => k.startsWith('deck.todoOut.')), 'not put down', q.field.value); await pass(1500); must(q.text(q.at('.wait')).startsWith('买电池'), 'not shown', q.text(q.at('.td-l')));
    q.loses = null; await pass(9000); must(rows().filter(r => r.title === '买电池' && r.at === 'today').length === 1 && !q.at('.wait'), 'not there', rows());
  },
  async 'it did not get there, and the page is left: it goes when the person is back'() {
    const p = new Seat(); await pass(100);
    p.loses = () => 'never'; await p.say('买牛奶'); await pass(12000); must(!rows().length && p.at('.wait') && p.toasts.length === 1, 'there', rows(), p.toasts);
    must(p.text(p.at('.td-l')).startsWith('刚才没读到'), 'not said that this is old', p.text(p.at('.td-l')));
    // (and with others on the list: both stand first in the first column, right under the line)
    p.loses = w => (w.act ? 'never' : ''); add('旧的一件', { to: 'today' }); add('下周的', { to: 'later' }); await pass(6000); p.loses = () => 'never'; await pass(6000);
    const c = p.at('.td-col.c1'); must(p.all('.td-col').length > 1 && p.text(c).startsWith('刚才没读到') && p.text(c).indexOf('买牛奶') < p.text(c).indexOf('旧的一件') && c.querySelector('.wait'), 'not under the line', p.text(p.at('.td-l')));
    act({ do: 'delete', id: rows().find(r => r.title === '旧的一件').id }); act({ do: 'delete', id: rows().find(r => r.title === '下周的').id });
    p.gone = true; seats = [];
    // (opened again while nothing can be read at all: what waits is there all the same)
    const r = new Seat({ kept: p.kept, loses: () => 'never' }); await pass(7000); must(r.text(r.at('.td-l')).startsWith('没读到你的清单') && r.text(r.at('.wait')).startsWith('买牛奶'), 'taken for lost', r.text(r.at('.td-l')));
    r.gone = true; seats = [];
    const q = new Seat({ kept: p.kept }); await pass(100); must(p.kept === q.kept && q.at('.wait'), 'not shown', q.text(q.at('.td-l')));
    await pass(3000); must(same(on('today'), ['买牛奶']) && !q.at('.wait') && same(q.titles('.g-today'), ['买牛奶']), 'sent', rows());
    // (of one that waits nobody knows whether it is there: it is not taken back, and goes by itself)
    q.loses = () => 'never'; await q.say('明天 寄信 #生活'); await q.key1('Enter'); await pass(300); must(q.text(q.at('.wait')).includes('还没存上') && !q.at('[data-td-unsent]') && !q.field.value, 'not said to wait', q.text(q.at('.td-l')));
    q.loses = null; await pass(9000); must(rows().length === 2 && rows().some(r => r.title === '寄信' && r.list === '生活' && r.day === '2026-12-24') && !q.at('.wait'), 'not put down', rows());
  },
  async 'a line of which no answer comes, and more windows than one: it is there once, with what was added to it since'() {
    const kept = {}, p = new Seat({ kept }), n = t => rows().filter(r => r.title === t).length; await pass(100);
    // (only the answer did not come: the list is read, it is there, and nothing waits)
    p.loses = w => (w.act ? 'lost' : ''); await p.say('买牛奶'); await pass(200); must(!p.at('.wait') && same(p.titles('.g-today'), ['买牛奶']) && !outs(p).length, 'still said to wait', p.text(p.at('.td-l')));
    // (nothing can be read either, and another window of the browser is opened: both have it, and neither has a way to take it back)
    p.loses = () => 'lost'; await p.say('交物业费'); await pass(300); const q = new Seat({ kept, loses: () => 'never' }); await pass(2000); must(p.at('.wait') && q.at('.wait') && !p.at('[data-td-unsent]') && !q.at('[data-td-unsent]') && n('交物业费') === 1, 'not in both', p.text(p.at('.td-l')), q.text(q.at('.td-l')));
    // (on another machine more is written on it; then the first window is through, and the other has nothing to do with it any more)
    const o = new Seat(); await pass(100); await o.open('交物业费'); await o.into('note', '已约好明早九点'); await pass(900); p.loses = null; await pass(6000); must(!p.at('.wait') && !q.at('.wait') && !outs(p).length, 'waits still', q.text(q.at('.td-l')));
    q.loses = null; await pass(9000); must(n('交物业费') === 1 && rows().find(r => r.title === '交物业费').note === '已约好明早九点' && same(q.titles('.g-today'), ['买牛奶', '交物业费']), 'not once, or without its note', rows(), q.titles(''));
    // (the page that put one down is gone, the next one puts it down, and it is deleted: what the first one sent gets there last)
    p.lag = null; await p.say('交电费'); const [w] = p.acts(); p.gone = q.gone = true; seats = seats.filter(s => s === o); const r = new Seat({ kept }); await pass(3000); must(n('交电费') === 1, 'not put down', rows()); act({ do: 'delete', id: w.act.id }); p.arrive(w); await pass(3000); must(w.came.ok && !n('交电费') && !r.rowOf('交电费'), 'there again', rows());
  },
  async 'refused: the line stands under the input with why, until the person takes it back into it'() {
    const p = new Seat(); await pass(100); const why = () => p.text(p.at('.wait'));
    await p.choose('[data-td-place]', 'm:' + input.other).catch(() => {}); if (!p.at('[data-td-place]')) { p.field.focus(); await settle(); await p.choose('[data-td-place]', 'm:' + input.other); }
    p.lag = null; await p.say('一件'); deck({ gone_project: input.other }); const w = p.acts()[0]; p.land(w); await settle();
    must(!w.came.ok && !p.field.value && why().startsWith('一件') && why().includes('没有这个项目') && p.toasts.length === 1 && outs(p).length === 1, 'let go of, or not said', why(), p.toasts);
    // (nothing else takes it away, nor is it sent again: neither time nor what is written meanwhile)
    p.lag = 30; await p.write('另一件'); await pass(9000); must(p.field.value === '另一件' && why().startsWith('一件') && p.toasts.length === 1 && p.sent.length === 1, 'not as it was', p.field.value, why(), p.toasts, p.sent);
    await p.press('[data-td-unsent]'); must(p.field.value === '一件 另一件' && !p.at('.wait') && !outs(p).length, 'both', p.field.value);
  },
  async 'refused while the page it was written on is gone: it is there to be put right, for what it was for'() {
    for (const key of ['page', 'over', 's:s-a', 'm:' + input.demo]) {
      await fresh(); story = [key]; const p = new Seat({ key, hash: key === 'page' ? '#/tasks' : '#/x' }); await pass(100); if (key.startsWith('s:')) await p.press('[data-td-up]');
      p.loses = () => 'never'; await p.say('明天 结账 #Other'); await pass(200); p.gone = true; seats = []; deck({ gone_project: input.other });
      // (said once, and on 「任务」 with why, however often that is opened, left in the background or shut)
      const q = new Seat({ kept: p.kept }); await pass(5000); must(q.toasts.length === 1 && q.toasts[0][0].includes('没有这个项目'), 'not said', key, q.toasts); must(!rows().length && !q.field.value && q.text(q.at('.wait')).includes('没有这个项目') && outs(q).length === 1, 'gone', key, q.field.value, q.text(q.at('.td-l')));
      q.hidden = true; for (const t of ['visibilitychange', 'pagehide']) q.page.fire(t, q.page.body); await settle(); q.gone = true; seats = []; const r = new Seat({ kept: q.kept }); await pass(5000); must(r.text(r.at('.wait')).includes('没有这个项目') && !r.toasts.length, 'gone after a while', key, r.text(r.at('.td-l'))); await r.press('[data-td-unsent]');
      const at = seats[0]; must(at.field.value === '明天 结账' && at.text(at.need('[data-td-untag]')).startsWith('Other') && !at.at('.wait') && !outs(at).length, 'not as it was written', key, at.field.value, at.text(at.at('.td-u')));
      // (put right it is on the list, as thought of where it was)
      await at.press('[data-td-untag]'); await at.key1('Enter'); await pass(200); must(same(rows().map(r => [r.title, r.day, r.matter, r.src]), [['结账', '2026-12-24', '', key.startsWith('s:') ? 's-a' : '']]), 'not put down', key, rows());
    }
    // (written on a project's page and taken back on 「任务」: for that project still. What was chosen under the line comes back too)
    await fresh(); const p = new Seat({ key: 'm:' + input.other, hash: '#/m/x' }); await pass(100); p.loses = () => 'never'; await p.write('报价'); await p.press('[data-td-to="later"]'); await p.key1('Enter'); await pass(200); p.gone = true; seats = []; deck({ gone_project: input.other });
    const q = new Seat({ kept: p.kept }); await pass(5000); await q.press('[data-td-unsent]'); must(q.field.value === '报价' && q.at('[data-td-untag]') && q.need('[data-td-to="later"]').getAttribute('aria-pressed') === 'true', 'for another, or another day', q.text(q.at('.td-u')));
  },
  async 'what is typed in an opened row is kept as it is written, the last of it last'() {
    add('旧名', { note: '旧的' });
    const p = new Seat(); await pass(100); await p.open('旧名'); must(p.page.active === p.need('[data-td-title]'), 'the keys are elsewhere');
    await p.into('title', '新名'); await pass(800); must(rows()[0].title === '新名', 'not kept', rows());
    // (written on while the one before is under way: it waits for that one, and arrives after it)
    p.lag = null; await p.into('note', '一'); await pass(800); const [a] = p.acts(); await p.into('note', '一二'); await pass(3000);
    must(p.acts().length === 1 && p.need('[data-td-note]').value === '一二', 'two at a time', p.acts().map(w => w.act));
    p.land(a); await settle(); must(same(p.acts().map(w => w.act.note), ['一二']) && p.need('[data-td-note]').value === '一二', 'the rest', p.acts().map(w => w.act)); p.land(p.acts()[0]); await settle();
    must(rows()[0].note === '一二', 'kept', rows());
    // (left at once, by Escape: kept, and the closed row says the new name before the deck does)
    await p.into('title', '再新'); await p.key1('Escape'); must(p.rowOf('再新') && !p.at('.td-r.open') && p.page.active === p.rowOf('再新').querySelector('[data-td-open]'), 'closed', p.titles(''));
    p.land(p.acts()[0]); await settle(); must(rows()[0].title === '再新', 'kept as it was left', rows());
    // (an empty name is no name)
    p.lag = 30; await p.open('再新'); await p.into('title', ''); await pass(3000); must(rows()[0].title === '再新' && p.need('[data-td-title]').value === '', 'filled in under the hand'); await p.key1('Escape'); await pass(100); must(p.rowOf('再新') && !p.toasts.length, 'said', p.toasts);
  },
  async 'changed back to what it was while the change is on its way: what was written last stays'() {
    for (const how of ['alone', 'and another put down meanwhile', 'and the page left']) {
      const id = add('周报', { to: 'today' }), p = new Seat(), it = () => rows().find(r => r.id === id).title; await pass(100); await p.open('周报');
      p.lag = null; await p.into('title', '日报'); await pass(800); const [w] = p.acts(); p.arrive(w); must(it() === '日报', 'not there'); await p.into('title', '周报'); p.lag = 30;
      if (how.includes('left')) { p.page.fire('pagehide', p.page.body); await settle(); must(it() === '周报', 'left as it was in between', how); }
      if (how.includes('another')) { await p.say('别的'); await pass(100); }
      p.land(w); await pass(3000); must(it() === '周报' && p.rowOf('周报') && !p.TD.typed.size, 'left as it was in between', how, it(), p.titles(''));
      p.gone = true; seats = []; for (const r of rows()) act({ do: 'delete', id: r.id });
    }
  },
  async 'written, changed back and changed again over a line on which some of it gets lost: the last words stay'() {
    const id = add('周报', { to: 'today', note: '旧' }), p = new Seat(); await pass(100); await p.open('周报');
    // (the first got there with the list not read since, the second did not: the page may not take the list’s word for it)
    p.lag = 200; await p.say('别的'); await p.into('note', '新'); await pass(750); await p.into('note', '旧'); p.loses = () => 'never'; await pass(800); p.loses = null; await pass(9000);
    must(rows().find(r => r.id === id).note === '旧' && !p.TD.typed.size, 'not the last', rows());
    // (written, shut, and opened again while something else is under way: the new words are there to go on from)
    await p.into('title', '月报'); p.lag = w => (w.act && w.act.do === 'add' ? 4000 : 30); await p.press('[data-td-shut]'); await p.say('又一件'); await pass(500); must(p.rowOf('月报') && !p.rowOf('周报'), 'the old words are there again', p.titles('')); await p.open('月报'); must(p.need('[data-td-title]').value === '月报', 'to go on from the old ones'); await pass(6000);
  },
  async 'deleted while something else is under way: it is not there again for a while'() {
    const p = new Seat(); await pass(100); p.lag = w => (w.act && w.act.do === 'add' ? 4000 : 30); add('要删的', { to: 'today' }); await pass(4100); await p.say('慢的一件'); await p.open('要删的'); await p.press('[data-td-del]'); await pass(200); must(!p.rowOf('要删的') && p.undo.length === 1, 'there still', p.titles('')); await pass(6000); must(same(p.titles('.g-today'), ['慢的一件']), 'not the list', p.titles(''));
  },
  async 'an answer that comes late does not bring back what was changed since'() {
    // (put down, seen on the list and ticked before the first answer is there: that is waited for, and then it is done)
    const p = new Seat(); await pass(100); p.lag = w => (w.act && w.act.do === 'add' ? null : 30); await p.say('寄合同'); const [w] = p.acts(); p.arrive(w); await pass(4100); must(p.rowOf('寄合同') && !p.at('.td-wait'), 'there twice', p.text(p.at('.td-l')));
    await p.press('[data-td-tick]'); await pass(100); must(p.titles('').length === 1 && p.at('[data-td-row^="g:"]'), 'not shown as done', p.titles('')); p.land(w); await pass(100); must(view().done.length === 1, 'not done'); must(p.titles('').length === 1 && p.at('[data-td-row^="g:"]'), 'there again', p.titles('')); await pass(9000); must(!p.titles('').length && !p.TD.unsent.size, 'there again', p.titles(''));
  },
  async 'a name put in over two lines is one name, and the note is its own'() {
    add('买水果'); const p = new Seat(); await pass(100); await p.open('买水果'); const f = p.need('[data-td-title]'); f.focus(); f.value = '买梨\n 买苹果'; f.setSelectionRange(3, 3); p.page.fire('input', f); must(f.value === '买梨 买苹果' && f.selectionStart === 3, 'over two lines', f.value, f.selectionStart);
    p.loses = w => (w.act ? 'lost' : ''); await p.into('note', '新备注'); await pass(900); p.loses = null; await pass(9000); must(same(rows().map(r => [r.title, r.note]), [['买梨 买苹果', '新备注']]), 'not each once', rows());
  },
  async 'typed while the deck cannot be reached: said once, and kept when it can'() {
    add('a'); add('b');
    const p = new Seat(); await pass(100); await p.open('a');
    p.loses = w => (w.act ? 'never' : ''); await p.into('title', 'a1'); await pass(900); await p.into('note', 'n'); await p.open('b'); await p.into('title', 'b1'); await pass(9000);
    must(same(rows().map(r => r.title).sort(), ['a', 'b']) && p.rowOf('a1') && p.need('[data-td-title]').value === 'b1', 'shown', p.titles(''));
    must(p.toasts.length <= 3, 'said again and again', p.toasts);
    p.loses = null; await pass(6000); must(same(rows().map(r => [r.title, r.note]).sort(), [['a1', 'n'], ['b1', '']]), 'kept', rows());
  },
  async 'an input method is at work as it is sent again: the rest goes all the same, and what is composed when it is done'() {
    const id = add('会议', { to: 'today' }), p = new Seat(), it = () => rows().find(r => r.id === id); await pass(100); await p.open('会议'); p.loses = w => (w.act ? 'never' : ''); await p.into('title', '家长会'); await p.key1('Escape'); await pass(100);
    p.loses = null; await pass(4500); p.field.focus(); p.page.fire('compositionstart', p.field); p.page.write('快递'); await pass(900); must(it().title === '家长会', 'not sent', rows()); p.page.fire('compositionend', p.field); await p.key1('Enter'); await pass(200); must(on('today').length === 2 && !p.TD.typed.size, 'not both', rows());
    // (composed in the row itself: not half of it, and all of it a moment after)
    await p.open('家长会'); await p.into('title', '家长会二'); const f = p.need('[data-td-title]'); p.page.fire('compositionstart', f); f.value = '家长会二 yi'; p.page.fire('input', f); await pass(4000); must(it().title === '家长会', 'half of it', rows()); f.value = '家长会二已'; p.page.fire('input', f); p.page.fire('compositionend', f); await pass(900); must(it().title === '家长会二已', 'not kept', rows());
  },
  async 'the page is left with one change under way: the last words stay, whichever gets there last'() {
    for (const before of [true, false]) {
      const id = add('会议', { to: 'today' }), p = new Seat(), it = () => rows().find(r => r.id === id).title; await pass(100); await p.open('会议'); p.lag = null; await p.into('title', '初稿'); await pass(800); const [w] = p.acts(); if (before) p.arrive(w); await p.into('title', '定稿'); p.page.fire('pagehide', p.page.body); p.gone = true; seats = [];
      must(it() === '定稿', 'not sent', it()); p.arrive(w); must(it() === '定稿' && (before || w.came.old), 'an older one over it', it(), w.came); act({ do: 'delete', id });
    }
    // (and the same while the page stays: given up after a while, sent again, and there after all)
    const id = add('周报', { to: 'today' }), p = new Seat(); await pass(100); await p.open('周报'); p.lag = w => (w.act ? null : 30); await p.into('title', '日报'); await pass(800); const [w] = p.acts(); await pass(16000); must(!p.wire.includes(w) && p.toasts.length === 1, 'waited for, for ever', p.toasts); p.lag = 30; await p.into('title', '月报'); await pass(9000); must(rows()[0].title === '月报', 'not kept', rows()); p.arrive(w); must(w.came.old && rows()[0].title === '月报', 'an older one over it', w.came, rows());
  },
  async 'the page is left as something is being typed'() {
    add('a'); const p = new Seat(); await pass(100); await p.open('a'); await p.into('title', 'a1'); p.lag = null; p.page.fire('pagehide', p.page.body); await settle();
    must(rows()[0].title === 'a1', 'lost', rows());
    await p.into('title', 'a2'); p.hidden = true; p.page.fire('visibilitychange', p.page.body); await settle(); must(p.acts().some(w => w.act.title === 'a2'), 'not sent as the tab is left');
  },
  async 'changed in another window: shown, but not over what is being typed'() {
    const id = add('a', { to: 'today' }), p = new Seat(); await pass(100); await p.open('a');
    act({ do: 'set', id, title: 'theirs', note: 'x' }); p.need('[data-td-day]').focus(); await pass(2100);
    must(p.need('[data-td-title]').value === 'theirs' && p.need('[data-td-note]').value === 'x', 'not shown', p.need('[data-td-title]').value);
    await p.into('title', 'mine'); act({ do: 'set', id, title: 'theirs again' }); await pass(400); must(p.need('[data-td-title]').value === 'mine', 'gone over'); await pass(800);
    must(rows()[0].title === 'mine', 'the last one written stays', rows());
    // (ticked off there: the row is gone here; said, as it was being written in)
    act({ do: 'done', id }); await pass(2100); must(!p.at('.td-r.open') && !p.TD.open && p.toasts.length === 1 && p.toasts[0][0].includes('在别的地方勾掉'), 'still open', p.toasts);
    const b = add('b', { to: 'today' }); await pass(2100); await p.open('b'); act({ do: 'done', id: b }); await pass(2100); must(!p.TD.open && p.toasts.length === 1, 'said of one only looked at', p.toasts);
  },
  async 'ticked: struck through where it stands, and a slip is taken back there'() {
    add('a', { to: 'today' }); add('b', { to: 'today' }); add('c', { to: 'today' });
    const p = new Seat(); await pass(100); p.lag = 500; await p.press(p.rowOf('b').querySelector('[data-td-tick]'));
    must(same(p.titles('.g-today'), ['a', 'b', 'c']) && p.rowOf('b').matches('.done'), 'where it stood', p.titles('.g-today'));
    // (taken back before the deck has heard of it)
    await p.press(p.rowOf('b').querySelector('[data-td-tick]')); await pass(1500); must(same(on('today'), ['a', 'b', 'c']) && !p.rowOf('b').matches('.done') && !view().done.length, 'taken back', view());
    p.lag = 30; await p.press(p.rowOf('a').querySelector('[data-td-tick]')); await pass(3000); must(p.rowOf('a').matches('.done') && same(on('today'), ['b', 'c']), 'still to be seen');
    await pass(5000); must(!p.rowOf('a') && same(p.titles('.g-today'), ['b', 'c']), 'gone after a while', p.titles('.g-today'));
    // (not under the pointer)
    await p.press(p.rowOf('b').querySelector('[data-td-tick]')); for (let i = 0; i < 12; i++) { p.page.fire('pointermove', p.need('.td-l')); await pass(1000); } must(p.rowOf('b'), 'gone from under the hand'); await pass(3000); must(!p.rowOf('b'), 'it stays for ever');
    // (what was done is there to be opened, and goes back from there)
    await p.press('[data-td-fold="done"]'); must(p.text(p.need('.g-done')).includes('今天 2 件'), 'counted', p.text(p.at('.g-done')));
    await p.press(p.all('[data-td-undone]').find(x => x.closest('.td-r').textContent.includes('a'))); await pass(100); must(same(on('today'), ['a', 'c']) && p.toasts.some(t => t[0].includes('放回「今天」')), 'back', on('today'), p.toasts);
  },
  async 'ticked twice in a hurry, and as its name is being written'() {
    add('a', { to: 'today' }); const p = new Seat(); await pass(100); await p.open('a'); await p.into('title', 'a1');
    p.lag = 200; const t = p.need('.td-r.open [data-td-tick]'); p.page.press(t); p.page.press(t); await pass(2000);
    must(same(view().done.map(x => x.title), ['a1']) && !rows().length && !p.toasts.length && p.sent.filter(x => x.do === 'done').length === 1, 'done', view(), p.toasts, p.sent);
  },
  async 'ticked over a bad line: in the end it is as the person has it, and once'() {
    for (const t of ['a', 'b', 'c']) add(t, { to: 'today' }); add('d', { every: 'day', day: '2026-12-23', span: 'day' }); const p = new Seat(); await pass(100);
    const box = t => p.rowOf(t).querySelector('[data-td-tick]'), did = () => view().done.map(x => x.title).sort(), acts = fate => w => (w.act ? fate : ''), on = t => p.rowOf(t).matches('.done');
    // (it got there, and no answer came: it stays ticked, is not sent again, and can be taken back)
    p.loses = acts('lost'); await p.press(box('a')); await pass(40); must(on('a') && p.toasts.length === 1, 'shown as if it were not', p.titles('')); p.loses = null; await pass(3000);
    must(same(did(), ['a']) && on('a') && !p.text(p.rowOf('a')).includes('还没存上') && p.sent.length === 1, 'not known', did(), p.sent); await p.press(box('a')); await pass(200); must(!did().length && !on('a'), 'not taken back', did());
    // (it did not get there: said in its row, and it goes once the deck answers; so with one that comes back, for that day once)
    for (const t of ['a', 'd']) {
      p.loses = acts('never'); await p.press(box(t)); await pass(3000); must(!did().includes(t) && on(t) && p.text(p.rowOf(t)).includes('还没存上'), 'not said', p.text(p.rowOf(t)));
      p.loses = acts('lost'); await pass(6000); p.loses = null; await pass(12000); must(did().filter(x => x === t).length === 1, 'not done once', t, did());
    }
    must(rows().find(x => x.title === 'd').day === '2026-12-24' && p.toasts.length === 3, 'more than a day on, or said again', rows(), p.toasts);
    // (nothing can be read at all, and it is taken back: whatever got there, it is on the list; and ticked again it is done)
    for (const fate of ['lost', 'never']) { p.loses = () => fate; await p.press(box('b')); await pass(8000); must(on('b'), 'let go of'); await p.press(box('b')); must(!on('b'), 'not shown as taken back'); await pass(4000); p.loses = null; await pass(16000); must(!on('b') && !did().includes('b') && !p.TD.ticks.size, 'not as the person has it', fate, did()); }
    p.loses = () => 'lost'; await p.press(box('b')); await pass(2000); await p.press(box('b')); await p.press(box('b')); await pass(9000); p.loses = null; await pass(16000); must(did().filter(x => x === 'b').length === 1, 'not done', did());
    // (what was written in it, and did not get there either, goes first)
    p.loses = () => 'never'; await p.open('c'); await p.into('title', 'c1'); await p.press('.td-r.open [data-td-tick]'); await pass(9000); must(p.text(p.rowOf('c1')).includes('还没存上'), 'the words', p.titles('')); p.loses = null; await pass(16000);
    must(did().includes('c1') && !p.TD.typed.size, 'without its words', did());
  },
  async 'ticked off or deleted elsewhere as something is written in it: the words are kept with it'() {
    // (the list is read before the words went, or after; and the words did not get there the first time)
    for (const what of ['done', 'delete']) for (const [wait, bad] of [[100], [1500], [100, 1], [1500, 1]]) {
      const id = add('a', { to: 'today' }), p = new Seat(); await pass(wait); await p.open('a'); await p.into('title', 'mine'); await p.into('note', 'n'); act({ do: what, id }); if (bad) p.loses = w => (w.act ? 'never' : ''); await pass(4000);
      must(p.toasts.some(t => t[0].includes('你写的字都留在它上面')) && !p.rowOf('mine') && !p.TD.open, 'not said', what, wait, p.toasts, p.titles('')); p.loses = null; await pass(8000); must(!p.TD.typed.size && p.toasts.length === (bad ? 2 : 1), 'said again', what, wait, p.toasts);
      if (what === 'done') must(view().done[0].title === 'mine' && view().done[0].note === 'n', 'lost', view().done); act({ do: what === 'done' ? 'undone' : 'restore', id }); await pass(4000); must(p.rowOf('mine') && rows()[0].title === 'mine' && rows()[0].note === 'n', 'lost', what, wait, rows());
      p.gone = true; seats = []; act({ do: 'delete', id });
    }
  },
  async 'a tick taken back under what is done, over a bad line'() {
    const id = add('退货', { to: 'today' }), p = new Seat({ kept: { 'deck.todoFold': '{"done":false}' } }), box = () => p.need('.g-done [data-td-undone]'); await pass(100);
    for (const fate of ['never', 'lost']) {
      act({ do: 'done', id }); await pass(2100); p.toasts.length = 0; p.loses = w => (w.act ? fate : ''); await p.press(box()); must(box().getAttribute('aria-checked') === 'false', 'shown as if nothing was pressed'); await pass(1000);
      if (fate === 'never') must(p.text(p.at('.g-done')).includes('还没存上') && !rows().length, 'not said', p.text(p.at('.g-done'))); p.loses = null; await pass(9000); must(rows().length === 1 && !view().done.length && p.toasts.length <= 2 && !p.at('.g-done') && p.sent.filter(x => x.do === 'undone').length === (fate === 'never' ? 2 : 1), 'not back', fate, rows(), p.toasts, p.sent); p.sent.length = 0;
    }
  },
  async 'a tick taken back of one that was made to come back no more, and put off: it stays where it was put'() {
    const id = add('读书', { every: 'day', to: 'today' }); act({ do: 'done', id }); act({ do: 'set', id, every: '' }); act({ do: 'set', id, to: 'later' });
    const p = new Seat({ kept: { 'deck.todoFold': '{"done":false}' } }); await pass(100); await p.press('.g-done [data-td-undone]'); await pass(300); must(same(rows().map(r => [r.day, r.at, r.every]), [['', 'later', '']]) && !view().done.length && same(p.toasts, [['那一次的勾撤掉了，它现在在「以后」里', true]]), 'moved, or not said', rows(), p.toasts);
  },
  async 'a tick taken back, no answer to it, and ticked off again: it stays done'() {
    for (const every of ['', 'day']) for (const who of ['here', 'elsewhere']) {
      const id = add('报销', { to: 'today', every }), p = new Seat({ kept: { 'deck.todoFold': '{"done":false}' } }), n = () => view().done.length; act({ do: 'done', id }); await pass(100);
      p.loses = who === 'here' ? w => (w.act ? 'lost' : '') : () => 'lost'; await p.press('.g-done [data-td-undone]'); await pass(150); must(!n(), 'not taken back', view().done); if (who === 'here') { p.loses = null; await pass(2150); await p.press(p.rowOf('报销').querySelector('[data-td-tick]')); } else act({ do: 'done', id });
      await pass(7000); p.loses = null; await pass(16000); must(n() === 1 && !p.TD.undoing.size && !p.TD.ticks.size && p.toasts.length <= 2, 'opened by the one before', every, who, rows(), view().done, p.sent, p.toasts); p.gone = true; seats = []; act({ do: 'undone', id: view().done[0].id }); act({ do: 'delete', id });
    }
    // (the same of one ticked just now, and taken back where it stands)
    const id = add('还书', { to: 'today' }), p = new Seat(); await pass(100); const box = () => p.rowOf('还书').querySelector('[data-td-tick]'); await p.press(box()); await pass(100); p.loses = () => 'lost'; await p.press(box()); await pass(100); must(!view().done.length, 'not taken back', view().done); act({ do: 'done', id }); await pass(7000); p.loses = null; await pass(16000); must(view().done.length === 1 && !p.titles('').length && !p.TD.ticks.size, 'opened by the one before', rows(), p.sent);
  },
  async 'a tick or its undoing hangs on its way, and gets there when the person has thought better of it: nothing more comes of it'() {
    for (const every of ['', 'day']) for (const first of ['done', 'undone']) {
      const id = add('还款', { to: 'today', every }), p = new Seat(), box = () => p.rowOf('还款').querySelector('[data-td-tick]'), is = () => view().done.length === 1; await pass(100);
      if (first === 'undone') { await p.press(box()); await pass(100); must(is(), 'not done'); }
      p.lag = w => (w.act ? null : 30); await p.press(box()); const old = p.acts(); must(old.length === 1 && old[0].act.do === first, 'not asked', p.acts()); await pass(16000); must(!p.wire.includes(old[0]) && p.text(p.rowOf('还款')).includes('还没存上'), 'not said', p.text(p.rowOf('还款')));
      old.push(...p.acts()); await p.press(box()); p.lag = 30; await pass(40000); must(is() === (first === 'undone') && !p.acts().length && !p.TD.ticks.size, 'not as the person has it', every, first, view().done, p.sent);
      for (const w of old) p.arrive(w); await pass(4100); must(is() === (first === 'undone') && old.every(w => w.came.old || !w.came.ok), 'the older one was done', every, first, view().done, old.map(w => w.came.old)); must(p.toasts.length <= 1, 'said', p.toasts);
      p.gone = true; seats = []; if (is()) act({ do: 'undone', id: view().done[0].id }); act({ do: 'delete', id });
    }
  },
  async 'ticked, its answer held up, and taken back under what is done: it is not done, and never is again'() {
    for (const every of ['', 'day']) for (const lost of [false, true]) {
      await fresh(); story = [every, String(lost)]; add('报销', { to: 'today', every }); const p = new Seat({ kept: { 'deck.todoFold': '{"done":false}' } }); await pass(100);
      p.lag = w => (w.act && w.act.do === 'done' ? null : 100); await p.press('[data-td-tick]'); const [first] = p.acts(); await pass(140); p.arrive(first); await pass(3500); await p.press('.g-done [data-td-undone]'); must(p.need('.g-done [data-td-undone]').getAttribute('aria-checked') === 'false' && !p.rowOf('报销').matches('.done'), 'shown as if nothing was pressed', p.text(p.at('.td-l')));
      p.lag = 100; if (!lost) p.land(first); await pass(40000); must(!view().done.length && same(rows().map(r => r.day), ['2026-12-23']) && p.sent.filter(a => a.do === 'done').length === 1 && !p.TD.ticks.size, 'done again', every, lost, p.sent, view().done, rows());
      must(p.toasts.filter(t => t[1]).length === 1 && p.toasts.some(t => t[0].includes('放回「今天」')) && p.toasts.length === (lost ? 2 : 1), 'not said', p.toasts);
    }
  },
  async 'ticked and thought better of here, and then done on another machine: that stands'() {
    for (const how of ['its words on their way', 'never there', 'there and back']) {
      await fresh(); story = [how]; const id = add('寄信', { to: 'today' }), p = new Seat(); await pass(100); if (how.startsWith('its')) { await p.open('寄信'); await p.into('note', '带合同'); }
      p.lag = w => (w.act ? null : 80); await p.press('[data-td-tick]'); await pass(250); await p.press('[data-td-tick]'); const [first] = p.acts(); if (how.startsWith('there')) { p.lag = 80; p.land(first); }
      await pass(8000); act({ do: 'done', id }); await pass(600); p.lag = 80; if (how.startsWith('its')) p.land(first); await pass(30000);
      must(view().done.length === 1 && !rows().length && !p.TD.ticks.size && !p.titles('').length, 'the other one was taken back', how, p.sent, rows()); if (how.startsWith('its')) must(!p.sent.some(a => /done/.test(a.do)) && view().done[0].note === '带合同', 'asked for nothing', p.sent);
    }
  },
  async 'done on another machine a moment before the tick here: it stands ticked, and is taken back where it stands'() {
    for (const every of ['', 'day']) {
      await fresh(); story = [every]; const id = add('交费', { to: 'today', every }), p = new Seat(), box = () => p.rowOf('交费').querySelector('[data-td-tick]'); await pass(100); act({ do: 'done', id, day: every ? '2026-12-23' : '' }); await p.press(box()); await pass(300);
      must(!p.toasts.length && p.rowOf('交费').matches('.done') && view().done.length === 1, 'said to be wrong, or done twice', p.toasts, view().done);
      p.loses = () => 'lost'; await p.press(box()); await pass(3000); must(!p.rowOf('交费').matches('.done'), 'not shown as taken back'); p.loses = null; await pass(16000); must(!view().done.length && same(rows().map(r => r.day), ['2026-12-23']) && !p.TD.ticks.size, 'not back', p.sent, view().done, rows());
    }
  },
  async 'ticked, taken back and ticked again, and the page left: done once, in whatever order that gets there'() {
    const turns = l => (l.length < 2 ? [l] : l.flatMap((x, i) => turns([...l.slice(0, i), ...l.slice(i + 1)]).map(r => [x, ...r])));
    for (const every of ['', 'day']) for (const presses of [1, 2, 3, 4]) for (let nth = 0; nth < 2; nth++) for (const order of turns([0, 1])) {
      await fresh(); story = [every, String(presses), String(nth), String(order)]; add('浇花', { to: 'today', every }); const p = new Seat({ phone: true }), box = () => p.rowOf('浇花').querySelector('[data-td-tick]'); await pass(100);
      // (so many are answered; what comes after hangs; and the page is gone)
      p.last = []; for (let i = 0; i < presses; i++) { if (i === nth) p.lag = null; await p.press(box()); await pass(250); } const on = p.rowOf('浇花').matches('.done'), under = p.acts().map(w => w.act); p.page.fire('pagehide', p.page.body); p.gone = true; seats = [];
      const all = [...under, ...p.last]; for (const i of order) if (all[i]) deck({ act: all[i] }); must(all.length < 3 && view().done.length === (on ? 1 : 0) && same(rows().map(r => r.day), on ? (every ? ['2026-12-24'] : []) : ['2026-12-23']), 'not as it was left', on, all, view().done, rows());
    }
  },
  async 'moved, ticked, and the page left and there again before that is answered: what was not carried out is said'() {
    add('报销', { to: 'today' }); const p = new Seat(); await pass(100); await p.open('报销'); p.lag = w => (w.act ? null : 30); await p.press('.td-r.open [data-td-move="later"]'); await pass(200); await p.press('.td-r.open [data-td-tick]'); await pass(200); const [w] = p.acts();
    p.page.fire('pagehide', p.page.body); must(view().done.length === 1, 'not ticked', view()); p.lag = 30; p.land(w); await pass(3200); must(w.came.old && p.toasts.length === 1 && !p.toasts[0][1] && p.toasts[0][0].startsWith('刚才那一步没有生效') && view().done.length === 1 && p.rowOf('报销').matches('.done'), 'not said', p.toasts, view().done, p.sent);
  },
  async 'the page is left right after a tick, or one taken back: it is as the person had it'() {
    for (const every of ['', 'day']) for (const what of ['tick', 'back', 'back below']) for (const there of [true, false]) for (const turned of [true, false]) {
      await fresh(); story = [every, what, String(there), String(turned)]; const id = add('还款', { to: 'today', every }), is = () => view().done.length === 1; if (what === 'back below') act({ do: 'done', id });
      const p = new Seat({ kept: { 'deck.todoFold': '{"done":false}' } }), box = () => p.rowOf('还款').querySelector('[data-td-tick]'); await pass(100); if (what === 'back') { await p.press(box()); await pass(100); must(is(), 'not done'); }
      // (written in it as well; and what was under way got there, or did not: the browser cuts it off)
      if (what === 'tick') { await p.open('还款'); await p.into('note', '一半'); } p.lag = null; await p.press(what === 'back below' ? '.g-done [data-td-undone]' : what === 'tick' ? '.td-r.open [data-td-tick]' : box()); await pass(200); const [w] = p.acts(); must(w, 'nothing is asked'); if (there) p.arrive(w);
      p.last = []; p.page.fire('pagehide', p.page.body); p.gone = true; for (const a of turned ? p.last.reverse() : p.last) deck({ act: a }); must(is() === (what === 'tick'), 'not as it was left', view().done, rows(), p.last); if (what === 'tick') must([...view().done, ...rows()].some(x => x.note === '一半'), 'without its words', view().done); else must(rows().length === 1 && rows()[0].day === '2026-12-23', 'not back in its place', rows());
      if (!there) { w.late = true; p.arrive(w); must(is() === (what === 'tick'), 'the older one over it', view().done, w.came); }
    }
  },
  async 'many ticked while nothing gets through: all of them are done when it does, and the deck is not asked for ever more'() {
    for (let i = 0; i < 5; i++) add('跑步' + i, { to: 'today', every: 'day' }); const p = new Seat(); await pass(100); p.loses = () => 'never'; for (let i = 0; i < 5; i++) { await p.press(p.rowOf('跑步' + i).querySelector('[data-td-tick]')); await pass(50); }
    p.reads = 0; await pass(60000); must(p.TD.ticks.size === 5 && p.reads < 16 && p.sent.length < 80, 'asked', p.reads, p.sent.length); p.loses = null; await pass(20000); must(view().done.length === 5 && !p.TD.ticks.size && !p.TD.behind && !p.text(p.at('.td-l')).includes('还没存上'), 'not all', view().done.length, p.text(p.at('.td-l')));
  },
  async 'a reading that hangs is given up, and the list is read again'() {
    add('体检', { to: 'today', every: 'day' }); const p = new Seat({ phone: true }); await pass(100); p.lag = w => (w.get ? null : 40); await pass(2020); const w = p.wire[0]; must(w && w.get, 'nothing is read'); p.arrive(w);
    p.loses = w => (w.act ? 'never' : ''); await p.press('[data-td-tick]'); await pass(200); p.lag = 40; p.loses = null; add('买面包', { to: 'today' }); await pass(30000); must(view().done.length === 1 && !p.TD.ticks.size && !p.TD.behind && same(p.titles('.g-today'), ['买面包']), 'waited for, for ever', p.TD.busy, p.titles(''), p.text(p.at('.td-l')));
  },
  async 'an answer from before four o’clock comes after it: the day is not turned back'() {
    for (const of of ['same', 'whole', 'act']) for (const long of [1200, 7 * 36e5]) {
      await fresh(); story = [of, String(long)]; deck({ later: Date.parse('2026-12-24T03:59:57') / 1000 - deck({ now: true }) }); NOW = Math.round(deck({ now: true }) * 1000); const p = new Seat(); await pass(200);
      if (of === 'act') { await pass(1900); p.lag = null; await p.say('去超市'); } else { p.lag = null; if (of === 'whole') add('去超市', { to: 'today' }); await pass(1900); } const w = p.wire[p.wire.length - 1]; p.arrive(w); must(of === 'act' ? w.act : w.get, 'not asked');
      p.loses = () => 'never'; p.lag = 40; await sleep(long, () => p.land(w)); await pass(1200); must(view().today === '2026-12-24' && p.g.__x.tdIso(p.g.__x.tdToday()) === '2026-12-24', 'another day', of, long, p.g.__x.tdIso(p.g.__x.tdToday()));
      await p.say('明天交电费'); await pass(500); p.loses = null; await pass(9000); must(rows().find(r => r.title === '交电费').day === '2026-12-25', 'on another day', rows());
    }
  },
  async 'more is said of the day than is understood: it says so under the line, and the words go in whole, on the day chosen'() {
    const p = new Seat(), dim = () => !!p.at('.td-hint.dim'), read = () => p.text(p.at('[data-td-off]')), over = async text => { p.field.focus(); p.field.setSelectionRange(0, p.field.value.length); p.page.write(text); await settle(); }; await pass(100);
    for (const [text, how] of [['买牛奶', ''], ['每周五交周报', 'read'], ['每周五交周报，从下周开始', 'dim'], ['每周一三五健身', 'dim'], ['例会 隔周三', 'dim'], ['明天不用去了，后天再去', 'dim'], ['明天去取快递', 'read'], ['每日优鲜退款', ''], ['周五的版本发布', ''], ['看今日头条', '']]) {
      await over(text); must(dim() === (how === 'dim') && !!read() === (how === 'read'), 'says it otherwise', text, dim(), read());
    }
    await p.press('[data-td-to="week"]'); await over('每周五交周报，从下周开始'); await p.key1('Enter'); await pass(300); must(same(rows().map(r => [r.title, r.at, r.every]), [['每周五交周报，从下周开始', 'week', '']]) && !dim(), 'not as chosen', rows());
    // (a reading taken back by the person is not one that was not understood)
    await p.write('明天去取快递'); await p.press('[data-td-off]'); must(!dim() && !read(), 'said again', p.text(p.at('.td-u')));
  },
  async 'nothing read for days, over a change of the clocks: today is what the calendar says'() {
    const at = NOW, { TZ } = process.env, X = new Seat().g.__x, iso = () => X.tdIso(X.tdToday()), was = X.TD.v;
    for (const [here, there] of [['America/Los_Angeles', 'America/Los_Angeles'], ['Asia/Shanghai', 'America/Los_Angeles']]) for (const [read, now, day, far] of [['2027-03-12T20:30', '2027-03-14T04:30', '2027-03-14', '2027-03-13'], ['2027-03-12T20:30', '2027-03-14T03:30', '2027-03-13'], ['2027-11-05T20:30', '2027-11-07T03:30', '2027-11-06', '2027-11-07'], ['2027-11-05T20:30', '2027-11-07T04:30', '2027-11-07'], ['2026-12-30T23:30', '2027-01-02T12:00', '2027-01-02'], ['2026-12-23T23:30', '2026-12-24T03:59', '2026-12-23']]) {
      process.env.TZ = there; const today = read.slice(0, 10), end = new Date(`${today}T04:00`); end.setDate(end.getDate() + 1); NOW = Date.parse(now); X.TD.v = { ...was, today: Date.parse(today) / 864e5, until: end / 1000 }; process.env.TZ = here;
      // (the days begin elsewhere at another hour than here: counted on by the clock, which is an hour off after such a night)
      must(iso() === (here === there ? day : far || day), 'another day', here, read, now, iso());
    }
    if (TZ === undefined) delete process.env.TZ; else process.env.TZ = TZ; NOW = at;
  },
  async 'a rule, or a day, written while nothing gets through, and there days later: it begins on the day it was written on'() {
    for (const [on, text, to, day, at, every] of [['2026-12-27', '核对收据', 'week', '2026-12-21', 'week', ''], ['2027-01-05', '每月5号还款', 'today', '2027-01-05', 'today', 'month'], ['2027-01-08', '每个工作日打卡', 'today', '2027-01-08', 'today', 'weekday'], ['2027-01-08', '每天服药', 'today', '2027-01-08', 'today', 'day'], ['2027-01-08', '每周五读书', 'today', '2027-01-08', 'today', 'week']]) {
      await fresh(); story = [on, text]; deck({ later: Date.parse(`${on}T12:00:00`) / 1000 - deck({ now: true }) }); NOW = Math.round(deck({ now: true }) * 1000);
      const p = new Seat(); await pass(100); p.loses = () => 'never'; await p.press(`[data-td-to="${to}"]`); await p.say(text); await pass(100); p.gone = true; seats = []; await sleep(3 * 864e5); const q = new Seat({ kept: p.kept }); await pass(7000);
      must(same(rows().map(r => [r.day, r.at, r.every]), [[day, at, every]]) && !outs(q).length, 'on another day', rows());
    }
  },
  async 'one that comes back: ticked, it is there again on its next day'() {
    add('交周报', { every: 'week', day: '2026-12-23', span: 'day' }); const p = new Seat(); await pass(100);
    await p.press(p.rowOf('交周报').querySelector('[data-td-tick]')); await pass(9000); must(!p.titles('.g-today').length && rows()[0].day === '2026-12-30', 'gone on', rows());
    await p.press('[data-td-fold="again"]'); must(p.text(p.rowOf('交周报')).includes('下周三') && p.text(p.rowOf('交周报')).includes('每周三'), 'said', p.text(p.rowOf('交周报')));
    p.rowOf('交周报').querySelector('[data-td-open]').focus(); await p.key1('1'); await pass(100); must(p.toasts.some(t => !t[1] && t[0].includes('会重复的')) && rows()[0].day === '2026-12-30', 'moved', p.toasts);
  },
  async 'one of every day: ticked, and the next one ahead of its day right after it; and each taken back'() {
    const id = add('打卡', { every: 'day', day: '2026-12-23', span: 'day' }), open_ = { kept: { 'deck.todoFold': '{"done":false,"again":false}' } }, p = new Seat(open_); await pass(100);
    await p.press('.g-today [data-td-tick]'); await pass(100); must(rows()[0].day === '2026-12-24' && p.titles('.g-again').length === 1 && p.titles('.g-today').length === 1, 'its next day is not there', p.titles('')); await p.press('.g-again [data-td-tick]'); await pass(100); must(rows()[0].day === '2026-12-25' && view().done.length === 2, 'not ticked', rows(), p.toasts);
    await pass(9000); p.toasts.length = 0; const did = p.all('.g-done [data-td-undone]'); must(did.length === 2, 'both'); await p.press(did[1]); await pass(100); must(rows()[0].day === '2026-12-25' && view().done.length === 1 && p.toasts.length === 1 && p.toasts[0][0].includes('还按后面的日子来'), 'said to be back', p.toasts, rows());
    await p.press('.g-done [data-td-undone]'); await pass(100); must(rows()[0].day === '2026-12-24' && p.toasts[1][0].includes('放回「会重复的」'), 'not back', p.toasts, rows());
    // (what repeats is deleted since: the one ticked today is there again when that is taken back, and does not come back any more)
    act({ do: 'done', id, day: '2026-12-24' }); act({ do: 'delete', id }); await pass(2100); p.toasts.length = 0; await p.press('.g-done [data-td-undone]'); await pass(100);
    must(rows().length === 1 && rows()[0].day === '2026-12-24' && !rows()[0].every && !view().done.length && p.toasts[0][0].includes('放回「这周」'), 'gone from both', rows(), view().done, p.toasts);
  },
  async 'one of every day in two windows: ticked in both it is done once, and never the next day’s for it'() {
    // (each has read the same day)
    for (const what of ['tick', 'skip']) {
      const id = add('跑步', { every: 'day', day: '2026-12-23', span: 'day' }), p = new Seat(), q = new Seat(), n = view().done.length; await pass(100); await p.press(`[data-td-${what}]`); await q.press(`[data-td-${what}]`); await pass(9000);
      must(rows()[0].day === '2026-12-24' && view().done.length === n + (what === 'tick' ? 1 : 0) && p.toasts.length + q.toasts.length === (what === 'tick' ? 0 : 2), 'twice', what, rows(), p.toasts, q.toasts); p.gone = q.gone = true; seats = []; act({ do: 'delete', id });
    }
    // (the button is down as the other window ticks it, and the list is read before it comes up: what is shown is what is pressed)
    for (const what of ['tick', 'skip']) {
      const id = add('跑步', { every: 'day', day: '2026-12-23', span: 'day' }), p = new Seat(), n = view().done.length; await pass(1930); const el = p.need(`[data-td-${what}]`);
      p.held = true; act({ do: 'done', id, day: '2026-12-23' }); await pass(125); must(p.page.body.contains(el) && p.TD.v.rows[0].day === '2026-12-24', 'drawn anew under the press'); await p.press(el); p.held = false; await pass(8000);
      must(rows()[0].day === '2026-12-24' && view().done.length === n + 1 && p.toasts.length === 1, 'the next one too', what, rows(), p.toasts, p.sent); p.gone = true; seats = []; act({ do: 'delete', id });
    }
  },
  async 'a tick taken back of which no answer came, a day later: that one, and not what was done since'() {
    const id = add('背单词', { every: 'day', day: '2026-12-23', span: 'day' }), p = new Seat(); await pass(100); p.loses = () => 'lost'; await p.press('[data-td-tick]'); await pass(500); const first = view().done[0].id; await p.press('[data-td-tick]'); await pass(500); await sleep(864e5);
    act({ do: 'done', id, day: '2026-12-24' }); p.loses = null; await pass(17000); must(view().done.length === 1 && view().done[0].id !== first && view().done[0].was === '2026-12-24' && rows()[0].day === '2026-12-25', 'the wrong one', view().done, rows()); must(p.toasts.some(t => t[0].includes('还按后面的日子来')), 'not said', p.toasts);
  },
  async 'ticked off elsewhere, and deleted or taken back from its session here: it stays as it was done'() {
    const id = add('投递', { to: 'today', matter: input.demo }); act({ do: 'give', id, kept: 's-a' }); const p = new Seat(); await pass(100); await p.open('投递'); act({ do: 'done', id }); await p.press('[data-td-del]'); await pass(100); must(view().done.length === 1 && !p.undo.length && p.toasts.length === 1 && p.toasts[0][0].includes('已经做完了'), 'what was done is gone', view().done, p.toasts);
    act({ do: 'undone', id }); await pass(4100); await p.open('投递'); act({ do: 'done', id }); await p.press('[data-td-back]'); await pass(100); act({ do: 'undone', id }); must(rows()[0].kept === 's-a', 'taken from it', rows());
  },
  async 'a row of a time that is over, or of what is no longer so: what is pressed in it is not done to the next one'() {
    for (const what of ['del', 'back']) {
      const id = add('跑步', { every: 'day', to: 'today', matter: input.demo }); act({ do: 'give', id, kept: 's-a' }); const p = new Seat(); await pass(100); await p.open('跑步'); act({ do: 'done', id, day: '2026-12-23' }); act({ do: 'give', id, kept: 's-b' });
      await p.press(`[data-td-${what}]`); await pass(300); must(same(rows().map(x => [x.day, x.kept]), [['2026-12-24', 's-b']]) && !p.undo.length && p.toasts.length === 1 && p.toasts[0][0].includes('已经过去了'), 'done to the next one', what, rows(), p.toasts); p.gone = true; seats = []; act({ do: 'delete', id });
    }
    // (made to come back in another window: the tick is of what the row says. Only its day moved: it is the same task)
    for (const [to, more, is] of [['today', { every: 'week', day: '2026-12-30' }, false], ['later', { every: 'day' }, false], ['today', { day: '2026-12-30' }, true]]) {
      const id = add('体检', { to }), n = view().done.length, p = new Seat({ kept: { 'deck.todoFold': '{"later":false}' } }); await pass(100); act({ do: 'set', id, ...more }); const now = rows()[0]; await p.press('[data-td-tick]'); await pass(5000);
      must(view().done.length === n + (is ? 1 : 0) && p.toasts.length === (is ? 0 : 1) && (is || (same({ ...rows()[0], changed: 0 }, { ...now, changed: 0 }) && p.toasts[0][0].includes('看一眼'))), 'the next time of it', more, rows(), p.toasts); p.gone = true; seats = []; if (!is) act({ do: 'delete', id });
    }
  },
  async 'how often, chosen for one of this week or of another day: what the choice says is what it is'() {
    for (const [to, day, first, on] of [[{ to: 'week' }, '每月23号', '2026-12-23', 23], [{ to: 'today' }, '每月23号', '2026-12-23', 23], [{ to: 'later' }, '每月23号', '2026-12-23', 23], [{ day: '2026-12-28', span: 'week' }, '每月28号', '2026-12-28', 28], [{ day: '2026-12-31', span: 'day' }, '每月底', '2026-12-31', 31], [{ day: '2026-12-20', span: 'day' }, '每月20号', '2026-12-20', 20]]) {
      const id = add('还房贷', to), p = new Seat({ kept: { 'deck.todoFold': '{"later":false,"again":false}' } }); await pass(100); await p.open('还房贷'); must(p.text(p.need('[data-td-every] option[value="month"]')) === day, 'offered', p.text(p.need('[data-td-every]')));
      await p.choose('[data-td-every]', 'month'); await pass(200); must(rows()[0].every === 'month' && rows()[0].day === first && rows()[0].on === on, 'another day', to, rows()); p.gone = true; seats = []; act({ do: 'delete', id });
    }
  },
  async 'a day chosen and changed back, and how often chosen right after a day: what stands there is what it is'() {
    for (const lag of [40, 750]) {
      const id = add('交房租', { to: 'today' }), p = new Seat(); await pass(100); await p.open('交房租'); p.lag = lag; await p.choose('[data-td-day]', '2026-12-24'); await pass(820); await p.choose('[data-td-day]', '2026-12-23'); await pass(120); p.need('[data-td-note]').focus(); await pass(7500);
      must(rows()[0].day === '2026-12-23' && p.need('[data-td-day]').value === '2026-12-23' && !p.toasts.length, 'not changed back', lag, rows(), p.sent); p.gone = true; seats = []; act({ do: 'delete', id });
    }
    for (const [every, says, on, next] of [['week', '每周二', 0, '2027-01-12'], ['month', '每月5号', 5, '2027-02-05']]) for (const lag of [40, 400]) {
      const id = add('还款', { to: 'today' }), p = new Seat(); await pass(100); await p.open('还款'); p.lag = lag; await p.choose('[data-td-day]', '2027-01-05'); await pass(250); p.need('[data-td-every]').focus(); await pass(lag === 40 ? 20 : 620); must(p.text(p.at(`[data-td-every] option[value="${every}"]`)) === says, 'says', p.text(p.at('[data-td-every]')));
      await p.choose('[data-td-every]', every); await pass(3200); must(same([rows()[0].day, rows()[0].every, rows()[0].on || 0], ['2027-01-05', every, on]), 'not what it said', rows(), p.sent); act({ do: 'done', id }); must(rows()[0].day === next, 'its next time', rows()); p.gone = true; seats = []; act({ do: 'delete', id });
    }
    // (a day chosen, and ticked right after: of that day)
    for (const how of ['tick', 'tick, and the page left', 'new session', 'one that runs', 'skip', 'every day, and tick']) {
      const id = add('交电费', { to: 'today', matter: input.demo, every: how.startsWith('every') ? '' : 'day' }), n = view().done.length, p = new Seat(); await pass(100); await p.open('交电费'); if (how.includes('n')) await p.press('[data-td-give]').catch(() => {}); p.lag = 400;
      if (how.startsWith('every')) await p.choose('[data-td-every]', 'day'); else { p.need('[data-td-day]').focus(); await p.choose('[data-td-day]', '2026-12-24'); } await pass(140);
      await p.press({ 'new session': '[data-td-newses]', 'one that runs': '[data-td-to-ses="s-a"]', skip: '.td-r.open [data-td-skip]' }[how] || '.td-r.open [data-td-tick]'); if (how.endsWith('left')) { p.last = []; p.page.fire('pagehide', p.page.body); for (const w of p.acts()) p.arrive(w); for (const a of p.last) deck({ act: a }); p.gone = true; seats = []; } else await pass(3000);
      const x = rows().find(r => r.id === id), was = view().done.slice(0, view().done.length - n).map(d => d.was); must(!p.toasts.some(t => !t[1]) && (how.includes('tick') ? same(was, [how.startsWith('every') ? '2026-12-23' : '2026-12-24']) && x.day === (how.startsWith('every') ? '2026-12-24' : '2026-12-25') : how === 'skip' ? x.day === '2026-12-25' : how === 'new session' ? p.g.KV.of.day === '2026-12-24' : x.kept === 's-a' && x.day === '2026-12-24'), 'not for the day that was chosen', how, was, x, p.toasts, p.sent);
      p.gone = true; seats = []; if (x.kept) act({ do: 'take', id }); act({ do: 'delete', id });
    }
    const n = view().done.length; add('拿药', { to: 'today' }); const p = new Seat(); await pass(100); await p.open('拿药'); p.lag = 450; await p.choose('[data-td-day]', '2026-12-26'); await pass(250); await p.press('[data-td-tick]'); await pass(1500); must(view().done.length === n + 1 && view().done[0].was === '2026-12-26' && !rows().length, 'not done', view().done, p.toasts);
  },
  async 'by the keys alone: down the list, moved, ticked, opened and shut'() {
    for (const t of ['a', 'b', 'c', 'd']) add(t, { to: 'today' });
    const p = new Seat(); await pass(100); p.field.focus(); const here = () => { const r = p.page.active.closest('[data-td-row]'); return r ? p.text(r.querySelector('.td-n')) || r.querySelector('[data-td-title]').value : p.page.active.id; };
    await p.key1('ArrowDown'); await p.key1('ArrowDown'); must(here() === 'b', 'not there', here()); await p.key1('2'); await pass(100);
    must(same(on('week'), ['b']) && here() === 'c', 'moved, and the keys on the next', on('week'), here());
    await p.key1(' '); await pass(100); must(same(view().done.map(x => x.title), ['c']) && here() === 'd', 'ticked, and the keys on the next', here());
    await p.key1('Enter'); must(p.at('.td-r.open') && p.page.active === p.at('[data-td-title]'), 'opened', here(), p.page.active.tagName, p.page.active.attrs, p.at('.td-r.open') ? 'open' : 'shut'); p.page.write('!'); await p.key1('Enter'); await pass(100);
    must(!p.at('.td-r.open') && rows().some(r => r.title === 'd!') && here() === 'd!', 'shut, and the keys on its name', here(), rows());
    await p.key1('ArrowUp'); await p.key1('ArrowUp'); must(here() === 'tdIn-page', 'back in the line', here()); p.page.active.blur(); await p.key1('n'); must(here() === 'tdIn-page' && p.field.value === '', 'n is for a new one', p.field.value);
  },
  async 'a choice in an opened row; what was refused is not shown as if it were so'() {
    add('a', { to: 'today' }); const p = new Seat(); await pass(100); await p.open('a');
    await p.choose('.open [data-td-place]', 'm:' + input.other); await pass(100); must(rows()[0].matter === input.other, 'on it', rows());
    await p.choose('.open [data-td-place]', '+'); await pass(50); must(p.page.active === p.need('.open [data-td-listname]'), 'its name is asked for'); p.page.write('生活'); await p.key1('Enter'); await pass(100); must(rows()[0].list === '生活' && !rows()[0].matter, 'on the new list', rows());
    await p.choose('.open [data-td-every]', 'week'); await pass(100); must(rows()[0].every === 'week', 'every week', rows()); await p.choose('.open [data-td-every]', ''); await pass(100);
    // (typed by hand a day goes through others on its way: only the last is sent)
    const day = p.need('[data-td-day]'); day.focus(); for (const d of ['0002-12-28', '0020-12-28', '2026-12-28']) { day.value = d; p.page.fire('change', day); await pass(200); } await pass(900);
    must(rows()[0].day === '2026-12-28' && p.sent.filter(x => 'day' in x).length === 1, 'the day', rows(), p.sent.filter(x => 'day' in x));
    deck({ gone_project: input.other }); await p.choose('.open [data-td-place]', 'm:' + input.other); await pass(100); must(p.need('.open [data-td-place]').value === 'l:生活' && p.toasts.length, 'shown as if it were so', p.need('.open [data-td-place]').value);
    p.loses = w => (w.act ? 'never' : ''); await p.choose('.open [data-td-every]', 'day'); await pass(100); must(p.need('.open [data-td-every]').value === '', 'the same of one that never got there', p.need('.open [data-td-every]').value);
  },
  async 'deleted, put off, and both taken back'() {
    for (const t of ['a', 'b', 'c', 'd']) add(t, { to: 'today' }); const p = new Seat(); await pass(100); await p.open('b'); await p.into('note', 'n');
    await p.press('[data-td-del]'); await pass(100); must(!rows().some(r => r.title === 'b') && p.undo.length === 1, 'deleted', rows()); p.undo.pop().back(); await pass(100); must(rows().some(r => r.title === 'b' && r.note === 'n'), 'back, with what was typed last', rows());
    await sleep(864e5); await pass(2100); must(p.text(p.need('.td-old')).includes('4 件') && p.text(p.rowOf('a')).includes('昨天'), 'left from yesterday', p.text(p.at('.td-l')));
    await p.press('[data-td-later]'); await pass(100); must(on('later').length === 4 && !p.at('.td-old'), 'put off', rows()); p.undo.pop().back(); await pass(100); must(on('today').length === 4, 'and back', rows());
  },
  async 'given to a session that runs; what it says, and how it stands'() {
    deck({ name: ['demo-a', 's-a'] }); add('查价格', { to: 'today', matter: input.demo, note: '三家' }); const p = new Seat(); await pass(100); await p.open('查价格'); await p.press('[data-td-give]');
    must(same(p.all('.td-give [data-td-to-ses]').map(b => b.dataset.tdToSes), ['s-a', 's-b']), 'those that run', p.text(p.at('.td-give')));
    deck({ deaf: '它停在一个提示上' }); await p.press('[data-td-to-ses="s-a"]'); await pass(100); must(p.toasts.pop()[0] === '它停在一个提示上' && !rows()[0].kept && p.at('.td-give'), 'refused', rows()); deck({ deaf: null });
    await p.press('[data-td-to-ses="s-a"]'); await pass(100); const said = deck({ said: true }); must(said.length === 1 && said[0][0] === 's-a' && said[0][1].startsWith('查价格\n\n三家\n\n') && rows()[0].kept === 's-a', 'told', said);
    must(p.text(p.need('.open .s')).includes('交给 Claude 了'), 'just given', p.text(p.at('.open'))); p.g.S.sessions[0].state = 'working'; await pass(2100); must(p.need('.st-go') && p.text(p.at('.open .s')).includes('Claude 在干活'), 'at work', p.text(p.at('.open')));
    const r = session('demo-a', 'ready', { id: rows()[0].id, text: `看 ${input.mark} a.md` }); must(r.code === 0, 'said', r); await pass(2100); must(!p.at('.st-ready'), 'ready while it works on'); p.g.S.sessions[0].state = 'idle'; await pass(2100);
    must(p.need('.st-ready') && p.text(p.need('.open .said')) === `看 ${input.mark} a.md` && rows()[0].at === 'today', 'ready, and still to be ticked', p.text(p.at('.open')));
    p.g.S.sessions[0].state = 'waiting'; await pass(2100); must(p.text(p.at('.open .s')).includes('在等你回答'), 'it asks', p.text(p.at('.open')));
    await p.press('[data-td-back]'); await pass(100); must(!rows()[0].kept && p.at('[data-td-give]'), 'taken back', rows());
  },
  async 'given on only with the words as they stand on the page'() {
    add('寄合同，旧地址', { to: 'today', matter: input.demo }); const p = new Seat(); await pass(100); await p.open('寄合同，旧地址'); await p.press('[data-td-give]'); p.loses = w => (w.act && w.act.do === 'set' ? 'never' : '');
    await p.into('title', '寄合同，新地址'); await p.press('[data-td-to-ses="s-a"]'); await pass(200); must(!deck({ said: true }).length && !rows()[0].kept && p.toasts.some(t => t[0].includes('没有交出去')), 'the old words went', deck({ said: true }), p.toasts);
    await p.press('[data-td-newses]'); await pass(200); must(!p.g.KV.seed && p.g.location.hash === '#/tasks', 'the old words in the form', p.g.KV.seed); p.loses = null; await pass(6000);
    await p.press('[data-td-to-ses="s-a"]'); await pass(200); must(deck({ said: true })[0][1].startsWith('寄合同，新地址\n') && rows()[0].kept === 's-a', 'not given', deck({ said: true }), rows());
  },
  async 'given to one of the sessions offered as the task was: changed since, it does not go'() {
    for (const how of ['project', 'repeat', 'done', 'here']) {
      await fresh(); story = [how]; const id = add('整理合同', { to: 'today', matter: input.demo, note: '旧文件', ...(how === 'repeat' ? { every: 'day' } : {}) }), p = new Seat(); await pass(100); await p.open('整理合同'); await p.press('[data-td-give]');
      if (how === 'project') act({ do: 'set', id, note: '只发给 Other 的报价', matter: input.other }); else if (how === 'here') { p.lag = w => (w.act && w.act.do === 'set' ? 400 : 600); await p.choose('.td-r.open [data-td-place]', 'm:' + input.other); await pass(230); } else act({ do: 'done', id, day: how === 'repeat' ? '2026-12-23' : '' });
      const now = rows().map(x => [x.day, x.matter, x.kept, x.note]); await p.press(how === 'done' ? '[data-td-newses]' : '[data-td-to-ses="s-a"]'); await pass(2500);
      must(!deck({ said: true }).length && !rows().some(x => x.kept) && !p.g.KV.seed && p.g.location.hash === '#/tasks' && p.toasts.some(t => !t[1]), 'given', how, deck({ said: true }), rows(), p.toasts); if (how !== 'here') must(same(rows().map(x => [x.day, x.matter, x.kept, x.note]), now), 'changed', how, rows());
    }
    // (one that is only starting is not offered: what stands in its terminal is no agent yet)
    await fresh(); add('核对账单', { to: 'today', matter: input.demo }); const p = new Seat(); p.g.S.sessions[0] = { id: 'new:mark', state: 'working', unknown: true, starting: true, kept: 's-a' }; p.g.S.kept[0].live = 'new:mark'; await pass(100); await p.open('核对账单'); await p.press('[data-td-give]'); must(same(p.all('.td-give [data-td-to-ses]').map(b => b.dataset.tdToSes), ['s-b']), 'offered', p.text(p.at('.td-give')));
  },
  async 'given to a new session: the words go into its form, and it has the task once it runs'() {
    const id = add('写周报', { to: 'today', matter: input.demo }); const p = new Seat(); await pass(100); await p.open('写周报'); await p.into('title', '写月报'); await p.press('[data-td-give]'); await p.press('[data-td-newses]'); await pass(200);
    must(p.g.KV.seed.startsWith('写月报\n\n') && p.g.KV.seed.includes(`amail todo ready ${id} `) && p.g.location.hash === `#/new/${input.demo}`, 'the form', p.g.KV.seed, p.g.location.hash);
    await p.starts('s-new', p.form().words + '\n再加一句'); must(rows()[0].kept === 's-new' && !p.toasts.length, 'has it', rows());
    await p.starts('s-other', 'nothing of a task'); must(rows()[0].kept === 's-new', 'another took it');
  },
  async 'a new session has it, and the answer does not come: what was done with it since stands'() {
    for (const next of ['ready', 'take', 'done', 'another', 'nothing gets through']) {
      await fresh(); story = [next]; const id = add('整理文件', { to: 'today', matter: input.demo, every: 'day' }), p = new Seat(), now = () => [rows()[0].day, rows()[0].kept, rows()[0].ready]; await pass(100); deck({ name: ['demo-a', 's-a'] }); await p.open('整理文件'); await p.press('[data-td-give]'); await p.press('[data-td-newses]'); await pass(200);
      p.loses = w => (w.act && w.act.do === 'give' ? 'lost' : ''); p.form(); await p.starts('s-a'); await pass(400); must(rows()[0].kept === 's-a', 'not given', rows()); if (!next.startsWith('nothing')) p.loses = null;
      if (next === 'ready') must(session('demo-a', 'ready', { id, text: '请看周报' }).code === 0, 'not said'); if (next === 'take' || next === 'another') act({ do: 'take', id }); if (next === 'another') act({ do: 'give', id, kept: 's-b', tell: true }); if (next === 'done') act({ do: 'done', id, day: '2026-12-23' });
      const was = now(); await pass(40000); must(same(now(), was) && !p.toasts.length, 'over it', next, was, now(), p.toasts);
    }
  },
  async 'the form opened for one, left, and opened for another: each session has the words of its own task, and that task'() {
    const [a, b] = ['写周报', '整理资料'].map(t => add(t, { to: 'today', matter: input.demo })), p = new Seat(), { KV } = p.g, of = id => rows().find(r => r.id === id).kept; await pass(100);
    const into = t => p.forms(t), start = (...a) => p.starts(...a);
    p.g.kWordsFor(input.demo); KV.words = '先看一眼日志'; await into('写周报'); must(KV.words.startsWith('先看一眼日志\n写周报'), 'the words written there before are gone', KV.words); await into('整理资料'); must(KV.words.startsWith('先看一眼日志\n整理资料') && !KV.words.includes('写周报') && !p.toasts.length, 'the other one is there still', KV.words, p.toasts);
    await start('s-new'); must(!of(a) && of(b) === 's-new', 'the wrong one', rows());
    // (written on, and another one opened: what was written is kept for its own task, and is there when that one's form is opened again)
    act({ do: 'take', id: b }); await pass(2100); await into('写周报'); KV.words += '\n加一张图'; await into('整理资料'); must(KV.words.startsWith('整理资料') && !KV.words.includes('加一张图') && p.toasts.length === 1 && p.toasts[0][0].includes('写周报'), 'both in one', KV.words, p.toasts); p.toasts.length = 0;
    p.loses = w => (w.act ? 'never' : ''); await start('s-two'); await pass(8000); p.loses = null; await pass(9000); must(!of(a) && of(b) === 's-two' && !p.toasts.length, 'not the one', rows(), p.toasts);
    await into('写周报'); must(KV.words.startsWith('写周报') && KV.words.endsWith('\n加一张图'), 'what was written is gone', KV.words); await start('s-three'); must(of(a) === 's-three' && of(b) === 's-two', 'not given', rows());
    // (its last line written over, or taken out: whose words they are is known all the same. The session has the task as long as the command is there)
    for (const [last, has] of [[t => t.replace('一句话说明看什么', '报价表的位置'), true], [t => t.split('\n\n')[0], false]]) {
      const back = async () => { for (const id of [a, b]) act({ do: 'take', id }); await pass(2100); p.toasts.length = 0; };
      await back(); await into('写周报'); const mine = KV.words = last(KV.words.replace('写周报', '写周报，只给甲方看')); await into('整理资料'); must(KV.words.startsWith('整理资料\n\n') && !KV.words.includes('甲方') && p.toasts.length === 1, 'both in one', KV.words, p.toasts);
      await start('s-two'); await into('写周报'); must(KV.words === mine, 'what was written is gone', KV.words); await start('s-three'); must(of(b) === 's-two' && of(a) === (has ? 's-three' : ''), 'the wrong one', rows());
      await back(); await into('写周报'); must(KV.words.startsWith('写周报\n\n') && !KV.words.includes('甲方'), 'sent, and kept', KV.words); Object.assign(KV, { words: '', of: null });
    }
    // (words that only speak of a task, or quote the line its agent runs, give nothing to anybody; nor do they when a form was opened for it)
    act({ do: 'take', id: a }); await pass(2100); const n = p.sent.length; for (const t of [`amail todo ready ${a} "x"`, `为什么提示“amail todo ready ${a} 失败”`]) { await start('s-four', t); await into('写周报'); await start('s-four', t); } must(p.sent.length === n && !of(a), 'given', p.sent.slice(n));
    // (nothing gets there for a long time: said, once)
    await into('写周报'); p.loses = w => (w.act ? 'never' : ''); await start('s-five'); await pass(40000); must(!of(a) && p.toasts.length === 1 && p.toasts[0][0].startsWith('会话开了，但没记上'), 'not said', p.toasts);
  },
  async 'a new session has it, though the task was put on another day before that got there'() {
    const id = add('查报价', { to: 'today', matter: input.demo }), p = new Seat(); await pass(100); await p.forms('查报价'); p.loses = w => (w.act && w.act.do === 'give' ? 'never' : ''); await p.starts('s-new'); await pass(1900); await p.press('.td-r.open [data-td-move="week"]'); await pass(100); must(!rows()[0].kept && rows()[0].at === 'week', 'not moved', rows());
    p.loses = null; await pass(9000); must(rows()[0].kept === 's-new' && rows()[0].at === 'week' && !p.toasts.some(t => !t[1]) && rows()[0].id === id, 'not given, or not said', rows(), p.sent, p.toasts);
  },
  async 'on the other pages: each shows its own, and says where one went'() {
    add('demo later', { matter: input.demo }); add('demo today', { matter: input.demo, to: 'today' }); add('elsewhere', { to: 'today' });
    const m = new Seat({ key: 'm:' + input.demo, hash: '#/m/x' }); await pass(100); must(same(m.titles(''), ['demo today', 'demo later']), 'of the project', m.titles(''));
    await m.say('这里的一件'); await pass(100); must(rows().some(r => r.title === '这里的一件' && r.matter === input.demo), 'on it', rows());
    const o = new Seat({ key: 'over', hash: '#/over' }); await pass(100); must(same(o.titles(''), ['demo today', 'elsewhere', '这里的一件']) && o.stays, 'for today', o.titles('')); await o.write('放以后'); await o.press('[data-td-to="later"]'); await o.key1('Enter'); await pass(100);
    must(on('later').includes('放以后') && o.toasts.some(t => t[0].includes('以后')), 'where it went', o.toasts); const c = new Seat({ key: 'card', hash: '#/desk' }); await pass(100); must(same(c.titles(''), ['demo today', 'elsewhere', '这里的一件']) && c.g.DKC.todo().n === 3, 'the card', c.titles(''));
    const s = new Seat({ key: 's:s-a', hash: '#/k/s-a' }); await pass(100); must(!s.titles('').length && s.at('[data-td-up]'), 'a session with none', s.text(s.at('.td-l'))); await s.press('[data-td-up]'); must(s.page.active === s.field, 'the line'); await s.say('想到的'); await pass(100);
    must(rows().some(r => r.title === '想到的' && r.src === 's-a' && r.matter === input.demo), 'as thought of there', rows());
  },
  async 'what agents noted, taken onto the list'() {
    deck({ noted: ['t-0a1b2c', `Fix ${input.mark}`, 'where it stands', input.demo] }); const p = new Seat(); await pass(100), x = { id: 't-0a1b2c', shown: 'open', title: 'Fix' };
    const X = p.g.TASKX; must(X.thin && X.acts(x).includes('放进我的清单') && !X.acts({ ...x, shown: 'done' }) && !X.acts({ ...x, archived: true }), 'offered', X.acts(x));
    p.g.$('#other').innerHTML = X.acts(x); p.page.press(p.at('[data-td-take]')); await p.press('[data-td-take]'); await pass(100); must(rows().length === 1, 'pressed twice, and there twice', rows()); must(rows()[0].title === `Fix ${input.mark}` && rows()[0].at === 'week' && X.acts(x).includes('在你的清单里'), 'taken', rows()); p.undo.pop().back(); await pass(100); must(!rows().length, 'and back');
    // (its answer did not come, or another window took it: said to be there, wherever it stands)
    p.loses = w => (w.act ? 'lost' : ''); await p.press('[data-td-take]'); await pass(100); p.loses = null; p.toasts.length = 0; p.undo.length = 0; act({ do: 'set', id: rows()[0].id, to: 'today' }); await p.press('[data-td-take]'); await pass(100); must(rows().length === 1 && p.toasts.length === 1 && p.toasts[0][0].includes('已经在你的清单里了，在「今天」') && !p.undo.length, 'twice', rows(), p.toasts);
    // (the page of what they noted, opened first: it knows what is on the list)
    p.gone = true; seats = []; const q = new Seat({ hash: '#/tasks/agents' }); await pass(100); must(q.g.TASKX.acts(x).includes('在你的清单里'), 'offered again', q.g.TASKX.acts(x));
  },
  async 'nothing written by anyone is markup'() {
    const m = input.mark; deck({ noted: ['t-0a1b2c', m, m, input.demo] }); const id = add(`a ${m}`, { note: `${m} https://x.example/a?b="c"&d=<e>`, list: m.slice(0, 40), to: 'today' }); add(`b ${m}`, { to: 'week', matter: input.demo }); act({ do: 'give', id, kept: 's-a' });
    session('demo-a', 'add', { title: `by agent ${m}`, when: 'today' }); act({ do: 'done', id: add(`c ${m}`, { list: m.slice(0, 40) }) });
    for (const lang of ['zh', 'en']) for (const by of ['when', 'place']) {
      const p = new Seat({ lang, kept: { 'deck.todoBy': JSON.stringify(by), 'deck.todoFold': JSON.stringify({ done: false, again: false, later: false }) } }); await pass(100); await p.open(`a ${m}`); await p.write(`x ${m} #${m[1]}`); await pass(100);
      must(!p.at('xss') && p.need('[data-td-title]').value === `a ${m}` && p.all('.td-n').some(x => p.text(x) === `b ${m}`) && p.at('.g-done').textContent.includes(`c ${m}`), 'markup', p.at('.td-l').innerHTML);
      const a = p.need('.td-links a'); must(a.getAttribute('href') === 'https://x.example/a?b=', 'an address', a.getAttribute('href')); if (lang === 'en') must(!/[\u4e00-\u9fff]/.test(p.at('[data-td]').textContent.replaceAll('工作中', '')), 'Chinese on the English page', p.text(p.at('[data-td]')).match(/.{0,20}[\u4e00-\u9fff]*.{0,20}/)[0]);
      p.gone = true; seats = [];
    }
  },
};

// ---------- days of a person who does whatever comes to mind, over a bad line ----------
// Another window ticks, deletes, moves and gives away meanwhile. What must hold: a line entered is on the deck once in the
// end, whatever was lost; the last words typed in an opened row are what the deck has, of one done or deleted too; what
// was seen struck through is done, for the day it was seen under, once, and what was taken back is not; and the page
// shows what the deck has.
// (what is shown is there once; one ticked just now may stand beside its next time, when it comes back)
function once(p) {
  const ids = p.all('[data-td-row]').map(r => r.dataset.tdRow);
  must(new Set(ids).size === ids.length, 'a row is there twice', ids);
  for (const w of p.all('.td-wait .td-n')) must(!p.titles('').some(t => t.split(' ')[0] === p.text(w)), 'said to be on its way, and there', p.text(w), p.titles(''));
  for (const g of ids) if (g.startsWith('g:') && ids.includes(g.slice(2))) must(p.at(`[data-td-row="${g}"] .e`), 'ticked, and there as if it were not', g, p.titles(''));
}
function dice(seed) { let s = BigInt(seed) * 7919n + 1n; return n => { s = (s * 6364136223846793005n + 1442695040888963407n) & ((1n << 64n) - 1n); return Number((s >> 33n) % BigInt(n)); }; }
async function aDay(seed) {
  const d = dice(seed), one = l => l[d(l.length)], p = new Seat({ key: one(['page', 'page', 'over', 'm:' + input.demo]), hash: '#/tasks', kept: d(3) ? {} : { 'deck.todoBy': '"place"' } }), entered = new Map(), typed = new Map(), ticks = new Map(), there = { done: new Set(), gone: new Map() };
  // (by what is seen: a press on a circle took when the row is gone from its place at once, and stands there struck
  // through. Of one that repeats it is for the day the row was shown for)
  const seen = new Map(), struck = id => p.at(`[data-td-row="g:${id}"] [data-td-tick]`);
  const ticking = async (row, press) => { const id = row.dataset.tdRow, key = row.querySelector('.e') ? `${id}|${row.dataset.day}` : id; await press(); if (!p.at(`[data-td-row="${id}"]`) && struck(id)) { seen.set(id, key); ticks.set(key, true); } };
  const note = s => story.push(`${((NOW % 864e5) / 1000).toFixed(1)} ${s}`), nth = { n: 0 };
  // (some take longer than the page waits, and get there all the same)
  p.lag = () => 20 + d(d(4) ? 200 : d(5) ? 9000 : 50000); p.loses = w => (d(5) ? '' : d(2) ? 'lost' : 'never');
  // (what the deck did not do, as things were by then, was said, and is not expected)
  const heard = () => { for (const [o, msg] of p.nos.splice(0)) if (o.do === 'done' && p.toasts.some(t => t[0] === msg && !t[1])) ticks.delete(o.day ? `${o.id}|${o.day}` : o.id); };
  await pass(500);
  for (let step = 0; step < 40; step++) {
    const r = p.all('[data-td-row]').filter(x => x.querySelector('[data-td-open]')), open = p.at('.td-r.open'), row = r.length ? one(r) : null, id = row && row.dataset.tdRow, what = d(12), wait = p.at('.td-wait .td-r'); heard();
    must(!wait || !wait.querySelector('[data-td-unsent]'), 'taken back, and nobody knows whether it is there', p.text(wait));
    if (what < 4) { const t = `t${seed}.${++nth.n}`, when = one(['', '明天 ', '周五 ', '每天 ', '1月8日 ']); note(`say ${when}${t}`); if (p.field.value) { p.field.focus(); p.field.value = ''; p.page.fire('input', p.field); } await p.say(when + t); must(!p.field.value, 'not entered', p.field.value); entered.set(t, 1); }
    else if (what < 6 && row) { note(`open ${id}`); await p.press(row.querySelector('[data-td-open]')); }
    else if (what < 9 && open) { const f = one(['title', 'note']), id = open.dataset.tdRow, was = typed.get(id) || {}, t = d(3) ? `${f[0]}${seed}.${++nth.n}` : ''; if (f === 'title') { const now = `${p.need('[data-td-title]').value.split(' ')[0]} ${t}`.trim(); await p.into('title', now); note(`title ${id} ${now}`); typed.set(id, { ...was, title: now }); } else { await p.into('note', t); note(`note ${id} ${t}`); typed.set(id, { ...was, note: t }); } }
    else if (what === 9 && row) { note(`tick ${id}`); await ticking(row, () => p.press(row.querySelector('[data-td-tick]'))); if (!d(3) && struck(id) && seen.has(id)) { note('and back'); await p.press(struck(id)); ticks.set(seen.get(id), struck(id).getAttribute('aria-checked') === 'true'); } }
    else if (what === 10 && row) { note(`key ${id}`); row.querySelector('[data-td-open]').focus(); const k = one(['1', '2', '3', ' ', 'ArrowDown', 'ArrowUp', 'Enter']); await ticking(row, () => p.key1(k)); }
    else if (what === 11 && open) { note('shut'); await p.key1('Escape'); if (p.at('.td-r.open')) await p.press('[data-td-shut]'); }
    if (!d(3)) { const other = rows(); if (other.length && !d(4)) { const x = one(other), id = x.id, what = one(['set', 'set', 'set', 'give', 'give', 'give', 'done', 'delete']); note(`elsewhere ${what} ${id}`); act(what === 'set' ? { do: what, id, to: one(['today', 'week', 'later']), every: '' } : what === 'give' ? { do: what, id, kept: 's-b' } : { do: what, id, day: x.every ? x.day : '' }); if (what === 'done') there.done.add(x.every ? `${id}|${x.day}` : id); if (what === 'delete') there.gone.set(id, x.title.split(' ')[0]); } }
    once(p); await pass(d(3) ? d(300) : d(8000)); once(p);
    if (!d(60)) { note('the page is left, and opened again'); await pass(d(1500)); for (const w of p.wire) if (d(2)) p.arrive(w); p.last = []; p.page.fire('pagehide', p.page.body); await settle(); p.gone = true;
      // (what was under way got there before that, or never: the browser cuts it off. What goes with the page's end comes
      // in any order; and nobody hears when the deck does not do it, as things were by then)
      heard(); while (p.last.length) { const [a] = p.last.splice(d(p.last.length), 1), r = deck({ act: a }); note(`with the page ${JSON.stringify(a)} ${r.old ? 'not done' : r.ok ? 'done' : r.msg}`); if (!r.ok && a.do === 'done' && r.msg.includes('它的日子刚在别的地方改过')) ticks.delete(a.day ? `${a.id}|${a.day}` : a.id); }
      seats = []; const q = new Seat({ key: p.key, kept: p.kept }); await pass(200); return { p: q, entered, typed, ticks, there, again: true, heard: () => {} }; }
  }
  return { p, entered, typed, ticks, there, heard };
}

(async () => {
  let n = 0;
  for (const [name, run] of Object.entries(CASES).filter(c => c[0].includes(process.env.STURNUS_LIVE_ONLY || ''))) { await fresh(); story = [name]; try { await run(); } catch (e) { throw new Error(`${name}\n  ${e.stack}`); } n++; }
  let words = 0, lines = 0, left = 0, did_ = 0;
  for (let i = 0; i < input.runs; i++) {
    const seed = input.seed + i; await fresh(); story = [`the day ${seed}`];
    try {
      const { p, entered, typed, ticks, there, again, heard } = await aDay(seed);
      // (the line is good again, and a while goes by)
      p.lag = 30; p.loses = null; left += again ? 1 : 0; await pass(30000); if (p.at('[data-td-shut]')) await p.press('[data-td-shut]'); await pass(30000);
      const first = t => t.split(' ')[0]; for (const [id, t] of there.gone) if (entered.get(t) && ![...view().rows, ...view().done].some(x => first(x.title) === t)) act({ do: 'restore', id }); else typed.delete(id);  // (deleted there, and taken back here: it stays gone)
      await pass(5000); heard(); const v = view(), count = new Map();
      for (const x of v.rows) count.set(first(x.title), (count.get(first(x.title)) || 0) + 1);
      const did = new Set(v.done.map(x => first(x.title)));
      for (const [t, is] of entered) if (is || !v.done.some(x => first(x.title) === t && [...there.done].some(k => k.split('|')[0] === (x.of || x.id)))) must(is ? count.get(t) === 1 || (!count.has(t) && did.has(t)) : !count.has(t) && !did.has(t), `${t} is there ${count.get(t) || 0} times, and ${is ? 'was entered' : 'was taken back'}`, v.rows.map(x => x.title));
      // (one deleted elsewhere may have been so before the tick. One that repeated, and was made one of a single day elsewhere, is done itself)
      const times = v.done.filter(x => x.of).map(x => `${x.of}|${x.was}`); must(new Set(times).size === times.length, 'done twice for one day', times);
      for (const [key, is] of ticks) { const [id, day] = key.split('|'), got = v.done.some(x => (day && x.of === id && x.was === day) || (x.id === id && (is || !day))); if (there.gone.has(id) || (!is && [...there.done].some(k => k.split('|')[0] === id))) continue; must(got === is, `${key} was ${is ? 'ticked' : 'taken back'}, and is ${got ? 'done' : 'not done'}`, v.done.filter(x => x.id === id || x.of === id)); did_++; }
      for (const [id, w] of typed) { const x = [...v.rows, ...v.done].find(r => r.id === id); must(x, 'gone, with what was written in it', id, w); for (const f of ['title', 'note']) { words++; must(w[f] === undefined || x[f] === w[f], `the ${f} of ${id} is not what was typed last`, x[f], w[f]); } }
      must(!p.TD.typed.size && !p.TD.unsent.size && !p.TD.ticks.size && !p.acts().length, 'something is still under way', [...p.TD.typed], [...p.TD.unsent], [...p.TD.ticks.keys()], p.acts().map(w => w.act));
      // (and what is shown is what there is, in its order)
      if (p.key === 'page') for (const b of p.all('[data-td-fold]')) if (b.getAttribute('aria-expanded') === 'false') await p.press(p.at(`[data-td-fold="${b.dataset.tdFold}"]`));
      for (const b of p.all('[data-td-all]')) await p.press(b);
      const shown = at => p.titles(at), of = f => v.rows.filter(f).map(x => x.title);
      once(p);
      if (p.key === 'page' && p.TD.by === 'place') must(same(shown('').sort(), of(() => true).sort()), 'shown by project', shown(''), of(() => true));
      else if (p.key === 'page') for (const at of ['today', 'week', 'later', 'again']) must(same(shown(`.g-${at}`), of(x => x.at === at)), `shown under ${at}`, shown(`.g-${at}`), of(x => x.at === at));
      else if (p.key === 'over') must(same(shown(''), of(x => x.at === 'today')), 'shown', shown(''), of(x => x.at === 'today'));
      else must(same(shown('').sort(), of(x => x.matter === input.demo).sort()), 'shown', shown(''));
      lines += entered.size;
    } catch (e) { throw new Error(`the day ${seed} (STURNUS_LIVE_SEED=${seed} STURNUS_LIVE_RUNS=1)\n  ${e.stack}`); }
  }
  tell({ done: { cases: n, days: input.runs, lines, words, ticks: did_, left, late: late.n, old: late.old } });
})().catch(e => { fs.writeSync(2, `${e.stack || e}\n`); process.exit(1); });
