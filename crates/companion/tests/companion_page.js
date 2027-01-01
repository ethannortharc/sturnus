// The companion plugin's page (crates/companion/web/companion.js) run in node as the browser runs it, with the page's
// own `esc` and `tt` (app.js) and a small stand-in for the document, for tests/page.rs: the settings row is what the
// script draws, read back for its field and its buttons; who has the keyboard is what the test says. Each step prints
// what stands on the page then. (That a real browser gives the keyboard back is not to be seen here: it was tried in two.)
//
// stdin: {"web": the page's folder, "js": the plugin's script}
// stdout: {step: ...}

const fs = require('fs');
const input = JSON.parse(fs.readFileSync(0, 'utf8'));
const app = fs.readFileSync(input.web + '/app.js', 'utf8');
const line = begins => {
  const l = app.split('\n').find(l => l.startsWith(begins));
  if (!l) throw new Error('not found in the page: ' + begins);
  return l;
};
const env = { now: 1000000, timers: [], answer: null, status: 200, held: null, asked: 0, did: [], reply: null, toasts: [], kept: {}, narrow: false, hidden: false, on: { window: {}, document: {} }, host: '127.0.0.1', row: null, foot: [], lang: 0, drawn: 0, loops: [], act_at: 0, no_act: false, focused: 0, unpacked: 0, web: null, seen: null, styles: 'block' };
// (who has the keyboard: what loses it is told; the browser's own note of a press or a key anywhere in the page, its frames
// too, stands for 5 s)
let has = null;
Object.defineProperty(env, 'active', { get: () => has, set: v => { const was = has; has = v; if (was && was !== v && was.onblur) was.onblur(); } });
class El {
  constructor(tag) { this.tag = tag; this.attrs = {}; this.kids = []; this.dataset = {}; this.props = {}; this.names = new Set(); this.at = null; if (tag === 'iframe') this.contentWindow = { frame: true };
    this.style = { setProperty: (k, v) => { this.props[k] = v; } };
    this.classList = { add: c => this.names.add(c), remove: c => this.names.delete(c), contains: c => this.names.has(c), toggle: (c, on) => { on ? this.names.add(c) : this.names.delete(c); } }; }
  set className(v) { this.names = new Set(v.split(' ')); }
  set src(v) { this.srcAfter = Object.keys(this.attrs); this.address = v; }
  setAttribute(k, v) { this.attrs[k] = v; }
  addEventListener(k, f) { this['on' + k] = f; }
  get tagName() { return this.tag.toUpperCase(); }
  get isConnected() { return this === page || !!(this.at && this.at.isConnected); }
  focus() { env.active = this; if (this.tag !== 'iframe') env.on.document.focusin({ target: this }); }
  blur() { if (env.active === this) env.active = null; }
  appendChild(e) { this.kids.push(e); e.at = this; }
  append(...es) { es.forEach(e => this.appendChild(e)); }
  remove() { if (this.at) this.at.kids = this.at.kids.filter(k => k !== this); this.at = null; if (this.frame()) this.frame().contentWindow = null; if (env.active && env.active !== page && env.active.isConnected === false) env.active = null; }
  contains(e) { return e === this || this.kids.some(k => k.contains(e)); }
  frame() { return this.kids.map(k => (k.tag === 'iframe' ? k : k.frame())).find(Boolean) || null; }
  querySelector(q) { return this.kids.find(k => k.names.has(q.slice(1))) || null; }
}
const page = new El('body'), frame_of = () => page.frame();
// (the settings row on the page: its field and its buttons are read out of what the script drew; one drawn anew is another
// element, with what its text gives it)
const unesc = s => s.replace(/&quot;/g, '"').replace(/&lt;/g, '<').replace(/&gt;/g, '>').replace(/&#39;/g, "'").replace(/&amp;/g, '&');
class Row {
  constructor(html) {
    this.html = html;
    const m = html.match(/id="cmpLine" value="([^"]*)"/), b = html.match(/<button type="submit"[^>]*>/);
    this.field = m ? { id: 'cmpLine', value: unesc(m[1]), focus() { env.active = this; }, setSelectionRange: a => { this.caret(a); }, blur() { if (env.active === this) env.active = null; } } : null;
    this.submit = b ? { disabled: / disabled>$/.test(b[0]) } : null;
    this.form = m ? { querySelector: q => (q === '#cmpLine' ? this.field : q === 'button[type=submit]' ? this.submit : null) } : null;
  }
  querySelector(q) { return q === '#cmpLine' ? this.field : q === '[data-cmp-keep]' ? (this.html.includes('data-cmp-keep') ? {} : null) : null; }
  caret() {}
  set outerHTML(html) { env.row = new Row(html); if (env.active === this.field) env.active = null; }
}
env.find = q => (q === '#xterm' ? env.xterm || null : !env.row ? null : q === '#cmpRow' ? env.row : q === '#cmpLine' ? env.row.field : q === '[data-cmp-form] button[type=submit]' ? env.row.submit : null);
const text = `
${line('const esc = ')}
${line('const tt = ')}
let LANG = 'zh', BRIEF = false;
const DKPLUG = { rows: {} };
const store = { get: (k, d) => (k in env.kept ? env.kept[k] : d), set: (k, v) => { env.kept[k] = v; } };
const location = { get hostname() { return env.host; }, reload: () => { env.reloaded = true; } };
const innerWidth = 1024, innerHeight = 768;
const requestAnimationFrame = f => { if (env.late) { env.late.push(f); return 1; } f(); return 0; };
const Date = { now: () => env.now };
const setTimeout = (f, ms = 0) => { const t = { f, at: env.now + ms }; env.timers.push(t); return t; };
const clearTimeout = t => { env.timers = env.timers.filter(x => x !== t); };
const setInterval = (f, ms) => { const l = { f, ms }; env.loops.push(l); return l; }, clearInterval = l => { env.loops = env.loops.filter(x => x !== l); };
const getComputedStyle = () => ({ display: env.styles }), navigator = { get userActivation() { return env.no_act ? undefined : { isActive: env.now - env.act_at < 5000 }; } };
const MutationObserver = class { constructor(f) { this.f = f; } observe(e, o) { if (e === page && o.childList && o.subtree) env.seen = this.f; } };
const phone = () => env.narrow, performance = { now: () => env.now + env.unpacked };
const $ = env.find;
const toast = (t, ok) => env.toasts.push([t, ok]);
const fetch = async (p, o) => { if (p !== '/api/companion' || o.cache !== 'no-store') throw new Error(p); env.asked++; const a = env.answer, s = env.status; if (env.hang) await new Promise((_, no) => { o.signal.onabort = () => no(new Error('given up')); }); if (env.held) await env.held; if (!s) throw new Error('no deck'); return { status: s, ok: s === 200, json: async () => a }; };
const api = async (what, body) => { env.did.push([what, body]); const r = env.reply; if (env.held_do) await env.held_do; if (!r) throw new Error('no deck'); return r; };
const window = { focus: () => { env.focused++; }, addEventListener: (k, f, first) => { env.on.window[k] = f; if (k === 'keydown' && first !== true) throw new Error('heard after the page'); }, applyLang: () => { env.lang++; }, render: () => { env.drawn++; } };
const document = { body: page, get hidden() { return env.hidden; }, get activeElement() { return env.active || page; }, createElement: t => new El(t), addEventListener: (k, f) => { env.on.document[k] = f; }, getElementById: id => (env.drawn_anew && env.drawn_anew.id === id ? env.drawn_anew : null), querySelectorAll: q => { if (q === 'iframe') return [frame_of(), env.web].filter(Boolean); env.sought = q; env.looked_at++; return env.foot.map(r => ({ getBoundingClientRect: () => r })); } };
${fs.readFileSync(input.js, 'utf8')}
return { CMP, DKPLUG, window, load: cmpLoad, setLang: l => { LANG = l; }, setBrief: b => { BRIEF = b; }, reset: () => { cmpAway(); CMP.home = CMP.key = ''; CMP.known = false; CMP.fails = 0; clearTimeout(CMP.again); } };
`;
const settle = () => new Promise(r => setImmediate(r));
(async () => {
  const w = new Function('env', 'El', 'page', 'frame_of', text)(env, El, page, frame_of);
  const out = {};
  const now = () => { const el = page.kids[0]; return el ? { room: el.dataset.room, w: el.props['--cmp-w'], h: el.props['--cmp-h'], is: [...el.names].sort() } : null; };
  const later = async ms => { env.now += ms; for (const t of env.timers.filter(t => t.at <= env.now)) { env.timers = env.timers.filter(x => x !== t); t.f(); } for (const l of env.loops) if (ms >= l.ms) l.f(); await settle(); };
  const frame = () => page.kids[0] && page.kids[0].frame();
  const say = (data, o = {}) => env.on.window.message({ source: 'source' in o ? o.source : frame().contentWindow, origin: o.origin || HOME, data });
  const press = cls => env.on.document.click({ target: { closest: q => (q.includes('.' + cls) ? { classList: { contains: c => c === cls }, dataset: {} } : null) } });
  const HOME = 'https://pet.example.com', KEY = 'made up & "odd"';
  // (the frame has the keyboard: taken by itself; or pressed by the person, long enough after anything on the page)
  const grab = async () => { env.active = frame(); env.on.window.blur(); await later(0); };
  const press_now = async () => { env.act_at = env.now; await grab(); }, press_it = async () => { await later(5300); await press_now(); };
  const field = name => ({ name, isConnected: true, focus() { env.active = this; env.on.document.focusin({ target: this }); } });
  const keys = () => (env.active === null ? 'nobody' : env.active === frame() ? 'the frame' : env.active.names ? [...env.active.names].join() : env.active.name);
  const row = () => w.DKPLUG.rows.companion();
  await settle();
  // (the deck has not answered, then nothing is set)
  out.unknown = row(); env.answer = { ok: true, home: '', key: '' }; await w.load(); out.none = [now(), row(), env.timers.length];
  // (set: the frame, held back before its address is given, not shown until its first word)
  env.answer = { ok: true, home: HOME, key: KEY }; await w.load();
  const f = frame(); out.frame = { attrs: f.attrs, src: f.address, before: f.srcAfter, now: now(), row: row() };
  // (what is not heard: another window, another site, the page itself, no window at all, words that are no room)
  say({ regulus: 'talk' }, { source: { frame: true } }); say({ regulus: 'talk' }, { origin: 'https://evil.example' }); say({ regulus: 'talk' }, { origin: HOME + ':8443' }); say({ regulus: 'talk' }, { source: null });
  for (const d of [null, 'talk', 7, {}, { regulus: 'constructor' }, { regulus: '__proto__' }, { regulus: ['talk'] }, { regulus: 'full' }]) say(d);
  out.deaf = now();
  say({ regulus: 'rest' }); out.rest = [now(), row(), env.timers.length];
  say({ regulus: 'bubble' }); out.bubble = now();
  out.heights = [250, 5, 9999, NaN, '300', Infinity].map(h => { say({ regulus: 'bubble', h }); return now().h; });
  // (a talk only where it is pressed; closed, the keyboard is back where it was)
  say({ regulus: 'rest' }); say({ regulus: 'talk' }); out.unasked = now().room; await later(9000);
  const box = field('a box'); box.focus(); await press_it(); say({ regulus: 'talk', h: 250 }); out.talk = [now(), keys()]; await later(60000); out.talk.push(keys()); say({ regulus: 'rest' }); out.talk.push(keys(), now().room);
  // (its word comes before the press is seen; pressed and no talk opened: not for long, and once for a press; a talk may still)
  await later(5300); say({ regulus: 'talk' }); const before = now().room; await press_now(); out.word_first = [before, now().room, keys()]; say({ regulus: 'rest' }); await later(1);
  await press_it(); const held_by = keys(); await later(1500); out.pressed_only = [held_by, keys()]; await press_now(); out.pressed_only.push(keys(), w.CMP.grabs); say({ regulus: 'talk' }); out.pressed_only.push(keys(), now().room);
  // (tucked away: kept in this browser; a dot when it says something; back out)
  say({ regulus: 'rest' }); press('cmp-tuck'); out.tucked = [now(), { ...env.kept }, row()];
  say({ regulus: 'bubble' }); out.said = now(); press('cmp-out'); out.back = [now(), { ...env.kept }];
  // (the same answer again leaves the frame alone)
  await w.load(); out.same = frame() === f;
  // (made narrow it is hidden by its styles and stays: what is typed to it is in there; none is opened in a narrow window)
  env.narrow = true; env.on.window.resize(); out.narrow = [frame() === f, row()]; env.narrow = false; env.on.window.resize(); out.wide = frame() === f;
  // (it says nothing (its line set anew, so that it is opened afresh): taken away after 15 s, tried again after a minute, then two; a resize in between does not hurry it)
  env.answer = { ok: true, home: HOME, key: 'a-silent-one' }; await w.load();
  await later(14999); const still = !!now(); await later(1); const gone = now(), said = row();
  env.on.window.resize(); await later(59999); const early = now(); await later(1); const again = !!now(); await later(15000); await later(60000); const second = now(); await later(60000);
  out.silent = { still, gone, said, early, again, second, third: !!now() };
  // (a page not looked at asks for nothing: it waits until it is)
  await later(15000); env.hidden = true; await later(900000); const dark = now(); env.hidden = false; env.on.document.visibilitychange(); await settle(); out.hidden = [dark, !!now()];
  // (its key taken back: gone, said, and not tried again with that key; another key is)
  say({ regulus: 'refused' }); out.refused = [now(), row()]; await later(9000000); await w.load(); out.refused_later = now();
  env.answer = { ok: true, home: HOME, key: 'another-key' }; await w.load(); out.rekeyed = frame().address;
  // (the deck opened at its name; an address that is none)
  w.setBrief(true); await w.load(); out.brief = [now(), row()]; w.setBrief(false);
  env.host = 'pet.example.com'; await w.load(); out.own = [now(), row()]; env.host = '127.0.0.1';
  out.odd = [];
  for (const home of ['http://pet.example.com', 'javascript:alert(1)', HOME + '/x', '<img src=x>', 7, null]) { env.answer = { ok: true, home, key: KEY }; await w.load(); out.odd.push(now()); }
  env.answer = { ok: true, home: HOME, key: 'a-third-key' }; await w.load();
  w.setLang('en'); w.window.applyLang(); out.en = [page.kids[0].querySelector('.cmp-tuck').title, env.lang, row()]; w.setLang('zh');
  console.log(JSON.stringify({ ...out, ...(await more()) }));

  // ---------- the settings row pressed and typed in, other windows, a deck that does not answer; the keyboard taken ----------
  async function more() {
    const out = {}, on = env.on, held = () => { let go; const p = new Promise(r => { go = r; }); p.go = go; return p; };
    const show = () => { const was = env.row; env.row = new Row(row()); if (was && env.active === was.field) env.active = null; };
    const type = v => { env.row.field.focus(); env.row.field.value = v; on.document.input({ target: env.row.field }); };
    const send = () => { const form = env.row.form; return on.document.submit({ target: { closest: q => (q === '[data-cmp-form]' ? form : null) }, preventDefault() {} }); };
    // (pressed: a button that is in the row as it stands, and is found by the words the script looks for)
    const hit = name => {
      const a = 'data-' + name.replace(/[A-Z]/g, c => '-' + c.toLowerCase()), b = { classList: { contains: () => false }, dataset: { [name]: '' }, disabled: false };
      if (!env.row || !new RegExp('<button type="button"[^>]* ' + a + '>').test(env.row.html)) throw new Error('no such button in the row: ' + a);
      return on.document.click({ target: { closest: q => (q.split(',').map(x => x.trim()).includes('[' + a + ']') ? b : null) } });
    };
    // (time passing until something is so, and not for ever)
    const until = async (is, most = 3000) => { for (let i = 0; i < most; i++) { if (is()) return i; await later(1000); } throw new Error('never so: ' + is); };
    const at = () => ({ el: !!page.kids[0], n: page.kids.length, src: frame() ? frame().address.split('key=')[1] : null, form: !!(env.row && env.row.field), typed: env.row && env.row.field ? env.row.field.value : null, off: env.row && env.row.submit ? env.row.submit.disabled : null });
    const reply = key => ({ ok: true, msg: 'said', home: key ? HOME : '', key: key || '' });
    const L = k => '<script src="' + HOME + '/s/embed.js" data-key="' + k + '">';
    // (changed: the line is sent once, is gone from the page as soon as it is kept, and what stands is taken from the answer)
    show(); hit('cmpEdit'); out.editing = at(); type(L('k1')); env.reply = reply('k1'); const asked = env.asked;
    const p = send(); send(); out.sending = at(); await p; out.saved = [at(), env.did.splice(0), env.asked - asked, w.CMP.line, env.row.html.includes('k1')];
    // (refused by the deck, or no deck: the line stays to be sent again, and the window too)
    hit('cmpEdit'); type(L('k2')); env.reply = { ok: false, msg: 'no' }; await send(); out.not_saved = at(); env.reply = null; await send(); out.no_deck = [at(), env.toasts.splice(0).slice(-2)];
    // (the settings drawn anew while it is under way: the field that stands is emptied)
    env.reply = reply('k2'); env.held_do = held(); let q = send(); show(); const between = at(); env.held_do.go(); await q; out.redrawn = [between, at()];
    // (something else typed meanwhile: it stays)
    hit('cmpEdit'); type(L('k3')); env.reply = reply('k3'); env.held_do = held(); q = send(); type(L('k4')); env.held_do.go(); await q; out.typed_on = [at(), env.row.field.value === L('k4')]; await (env.held_do = null, hit('cmpKeep')); out.cancelled = [at(), w.CMP.line];
    // (cancelled while it is under way: done, and no form is left open)
    hit('cmpEdit'); type(L('k5')); env.reply = reply('k5'); env.held_do = held(); q = send(); hit('cmpKeep'); env.held_do.go(); await q; env.held_do = null; out.kept_open = at();
    // (an answer asked for before it was changed or taken away does not bring the old one back)
    env.answer = reply('k5'); env.held = held(); let old = w.load(); env.reply = reply('k6'); hit('cmpEdit'); type(L('k6')); await send(); env.held.go(); await old; out.raced = at();
    env.answer = reply('k6'); env.held = held(); old = w.load(); env.reply = reply(''); await hit('cmpDrop'); env.held.go(); await old; await settle(); env.held = null; out.dropped = [at(), env.timers.length];
    // (set in another window: asked for at once; tucked away there: here too)
    env.answer = reply('k7'); on.window.storage({ key: 'deck.companionSet' }); await settle(); out.elsewhere = at(); say({ regulus: 'rest' });
    env.kept['deck.companionTucked'] = true; on.window.storage({ key: 'deck.companionTucked' }); out.tucked_there = now().is; const n = env.asked; on.window.storage({ key: 'deck.other' }); await settle(); out.other_word = env.asked - n;
    say({ regulus: 'bubble' }); out.dot = now().is; press('cmp-out'); say({ regulus: 'rest' });
    // (beside another window: come back to, it asks again)
    env.answer = reply('k8'); on.window.focus(); await settle(); out.focus = at().src;
    // (two windows at one time: this one's save is answered after the other took it away, this one's removal after it
    // saved another: what stands at the deck is asked for)
    show(); hit('cmpEdit'); type(L('a1')); env.reply = reply('a1'); env.held_do = held(); q = send(); env.answer = reply(''); on.window.storage({ key: 'deck.companionSet' }); await settle(); env.held_do.go(); await q; await settle(); env.held_do = null; const late_save = at();
    env.answer = reply('a2'); await w.load(); show(); env.reply = reply(''); env.held_do = held(); const first = env.held_do; const gone = hit('cmpDrop'); env.held_do = null; env.reply = reply('a3'); env.answer = reply('a3'); hit('cmpEdit'); type(L('a3')); await send(); first.go(); await gone; await settle(); out.crossed = [late_save.n, at().src];
    // (another window sets one while a first line is typed here: the line stays, with the way back)
    env.answer = reply(''); await w.load(); show(); type(L('b1')); env.answer = reply('b2'); const alone = env.row.html.includes('data-cmp-keep'); env.row.field.selectionStart = 3; let caret = null; Row.prototype.caret = v => { caret = v; }; on.window.storage({ key: 'deck.companionSet' }); await settle(); out.meanwhile = [at(), alone, env.row.html.includes('data-cmp-keep'), env.active === env.row.field, caret]; hit('cmpKeep');
    env.answer = reply('k8'); await w.load(); say({ regulus: 'rest' });
    // (the foot of the page: above it where it reaches into the corner; not where it ends short of it, nor for a page's top)
    const up = () => page.kids[0].props['--cmp-up'];
    const r = (right, top, bottom, width = 600) => ({ right, top, bottom, width, left: right - width });
    const lift = foot => { env.foot = foot; w.window.render(); return up(); };
    out.lift = [[], [r(972, 640, 754)], [r(900, 640, 754)], [r(972, 40, 90)], [r(972, 640, 754, 0)], [r(972, 100, 754)]].map(lift); out.lift.push(env.sought, env.drawn);
    // (a bubble and a talk are wider: the desk's line, clear of it at rest, is not then; and each keeps the height it needs)
    const rooms = () => [[r(900, 690, 748)], [r(600, 690, 748)], [r(972, 100, 754)]].map(lift);
    say({ regulus: 'bubble', h: 250 }); out.lift_bubble = rooms(); box.focus(); await press_it(); say({ regulus: 'talk' }); out.lift_talk = rooms(); press('cmp-tuck'); out.lift_tucked = rooms(); press('cmp-out'); say({ regulus: 'rest' }); env.foot = []; w.window.render();
    // (the deck does not answer as the page starts: asked again after 5 s, then seldom, said in the row, and by hand)
    w.reset(); env.status = 0; await w.load(); show(); const start_row = row(), asks = []; let t = env.now;
    for (let i = 0; i < 9; i++) { const m = env.asked; await until(() => env.asked !== m); asks.push((env.now - t) / 1000); t = env.now; }
    // (by hand: its answer is not undone by the one that was to be asked for by itself)
    await later(299000); env.status = 200; env.answer = reply('by-hand'); env.held = held(); const m = env.asked; hit('cmpAgain'); env.status = 0; await later(5000); env.held.go(); env.held = null; await settle(); out.not_undone = [env.asked - m, at().src];
    w.reset(); await w.load(); show();
    env.status = 200; env.answer = reply('k9'); hit('cmpAgain'); await settle(); out.start = { first: start_row, asks, now: at(), timers: env.timers.length };
    // (nor as it is looked at again: what stands stays, and it is asked again; not looked at, nothing is asked)
    say({ regulus: 'rest' }); env.status = 500; await w.load(); const stays = at().src; env.answer = reply('k10'); env.status = 200; await later(5000); const back = at().src; say({ regulus: 'rest' });
    env.status = 500; await w.load(); env.hidden = true; const m3 = env.asked; await later(900000); on.window.storage({ key: 'deck.companionSet' }); on.window.focus(); await settle(); const quiet = env.asked - m3; env.hidden = false; env.status = 200; on.document.visibilitychange(); await settle();
    out.wavers = [stays, back, quiet, at().src];
    // (how long it waits for one that never says a word, each time: a minute, doubled, a quarter of an hour at most)
    env.answer = reply('mute'); await w.load(); const waits = []; for (let i = 0; i < 7; i++) { await until(() => !page.kids[0]); waits.push(await until(() => page.kids[0])); }
    out.waits = waits; await later(15000); show(); const lost = row(); await hit('cmpAgain'); await settle(); out.by_hand = [lost, at().el];
    // (an answer that never comes is given up on, and asked for again; one of an older question's signs nobody out)
    env.answer = reply('late'); env.hang = true; const p2 = w.load(); await later(9999); const waiting = env.timers.length; await later(1); await p2; env.hang = false; const m2 = env.asked; await later(5000); out.hangs = [waiting, env.asked - m2, at().src];
    env.status = 401; env.held = held(); old = w.load(); env.status = 200; const h = env.held; env.held = null; await w.load(); h.go(); await old; out.old_401 = !!env.reloaded;
    // (the keyboard taken unpressed: given back; again: taken away, said, and back only by the person's word)
    const type_in = () => { env.act_at = env.now; on.window.keydown({}); }, fresh = async k => { env.answer = reply(k); await w.load(); say({ regulus: 'rest' }); box.focus(); await later(5300); };
    await fresh('g1'); await grab(); const once = [keys(), at().el]; await later(5000); await grab(); show(); out.grabbed = [once, keys(), at().el, env.toasts.splice(0).pop()[1], env.row.html.includes('收走了')];
    await later(3600000); await w.load(); const stays_away = at().el; hit('cmpAgain'); await settle(); out.grabbed.push(stays_away, at().el, env.loops.length);
    // (taken as the person types: whose press it is cannot be told, so it is given back; forgotten after a while, too much at once)
    await fresh('g2'); for (let i = 0; i < 5; i++) { type_in(); await later(100); await grab(); } out.typing = [keys(), at().el, w.CMP.grabs]; await later(300000); out.typing.push(w.CMP.grabs);
    for (let i = 0; i < 6; i++) { type_in(); await later(100); await grab(); } out.typing.push(keys(), at().el); env.toasts.length = 0;
    // (pressed for its buttons just after something was typed: not held against it once that can be told)
    await fresh('g0'); type_in(); for (let i = 0; i < 4; i++) { await later(700); await press_now(); } out.pressed = [w.CMP.grabs]; await later(2300); out.pressed.push(w.CMP.grabs); await later(250); out.pressed.push(w.CMP.grabs, at().el);
    // (and a talk is wanted with it: asked to press once more; the frame asks for the keyboard at that very time, which is
    // not the person gone elsewhere; what is typed meanwhile goes nowhere, but for the browser's own keys)
    const ask = () => page.kids[0].querySelector('.cmp-ask'), key = (k, o) => { let kept = 0; on.window.keydown({ key: k, preventDefault: () => { kept++; }, stopImmediatePropagation: () => { kept++; }, ...o }); return kept; };
    const unsure = async (k, wait = 100) => { if (k) await fresh(k); type_in(); await later(wait); await press_now(); say({ regulus: 'talk' }); };
    await unsure('g3'); const first_asked = keys(); await grab(); out.asked = [first_asked, keys(), now().room, key('h'), key('Enter'), key('r', { metaKey: true }), key('Enter', { altKey: true }), key(' ', { metaKey: true, code: 'Space' }), keys()]; ask().onclick(); out.asked.push(keys(), now().room, !!ask(), w.CMP.grabs); say({ regulus: 'rest' }); out.asked.push(keys());
    // (Escape, or gone elsewhere: no talk, and the window opened anew, since it thinks that it has one)
    await unsure('g4'); let old_frame = frame(); key('Escape'); out.not_asked = [keys(), at().el, frame() === old_frame]; say({ regulus: 'rest' });
    await unsure('g5'); old_frame = frame(); await later(1100); const other_box = field('another box'); other_box.focus(); await later(0); out.not_asked.push(keys(), frame() === old_frame, !!ask()); say({ regulus: 'rest' });
    // (not answered: once nothing was pressed or typed on the page for long enough it can be told whose the press was)
    await unsure('g6', 3000); await later(2199); const waits_on = keys(); await later(1); out.told = [waits_on, keys(), now().room]; say({ regulus: 'rest' });
    await fresh('g7'); type_in(); await later(3000); await grab(); say({ regulus: 'talk' }); old_frame = frame(); await later(1500); key('h'); await later(700); const typed_on = keys(); await later(4500); out.told.push(typed_on, keys(), frame() === old_frame, w.CMP.room);
    // (its talk closed, it takes the keyboard before the person types on the page, and says after they did that it wants a talk)
    await fresh('i1'); await press_now(); say({ regulus: 'talk' }); say({ regulus: 'rest' }); await grab(); type_in(); await later(700); say({ regulus: 'talk' }); out.after = [keys(), now().room]; key('Escape'); say({ regulus: 'rest' });
    // (its talk open, the person presses a blank place of the page, and it takes the keyboard before anything looks)
    await fresh('i2'); await press_now(); say({ regulus: 'talk' }); env.act_at = env.now; on.document.pointerdown({ target: page }); env.active = null; env.active = frame(); await later(250); out.after.push(keys()); key('Escape'); on.document.pointerdown({ target: page.kids[0] }); say({ regulus: 'rest' });
    // (another web page open on this one: a press may have been in that; nothing held against it, and waiting tells nothing)
    await fresh('i3'); env.web = {}; await press_now(); say({ regulus: 'talk' }); out.beside = [keys(), w.CMP.grabs]; await later(5199); out.beside.push(keys()); await later(1); out.beside.push(keys(), w.CMP.room); say({ regulus: 'rest' }); await press_it(); say({ regulus: 'talk' }); ask().onclick(); out.beside.push(keys(), now().room); say({ regulus: 'rest' }); env.web = null;
    // (one great message holds up the page: taken away at that one, and said why; a minute of small ones does not)
    const heavy = ms => { const m = { source: frame().contentWindow, origin: HOME, get data() { env.unpacked += ms; return { regulus: 'rest' }; } }; on.window.message(m); };
    await fresh('i4'); for (let i = 0; i < 200; i++) heavy(1); const small = at().el; await later(61000); for (let i = 0; i < 200; i++) heavy(1); out.heavy = [small, at().el]; heavy(1700); show(); out.heavy.push(at().el, env.toasts.pop(), env.row.html.includes('把页面卡住了')); hit('cmpAgain'); await settle(); out.heavy.push(at().el);
    // (its talk open, the person types on the page and presses into the talk again: asked too, and the talk stays whatever is answered)
    await fresh('g8'); await press_now(); say({ regulus: 'talk' }); old_frame = frame(); box.focus(); type_in(); await later(100); await press_now(); out.again = [keys()]; key('Escape'); out.again.push(keys(), now().room, frame() === old_frame); await press_now(); ask().onclick(); out.again.push(keys()); box.focus(); await press_it(); out.again.push(keys()); say({ regulus: 'rest' });
    // (the box it had been in was drawn anew meanwhile: the one that has its name now, at its end)
    await fresh('g9'); box.id = 'rText'; await press_now(); say({ regulus: 'talk' }); box.isConnected = false; env.drawn_anew = { ...field('the box drawn anew'), id: 'rText', tagName: 'TEXTAREA', value: 'half', setSelectionRange(a, b) { out.anew = [a, b]; } }; say({ regulus: 'rest' }); out.anew.unshift(keys());
    box.isConnected = true; box.id = ''; env.drawn_anew = null; box.focus();
    // (not even shown: at the first time)
    await fresh('h1'); press('cmp-tuck'); await grab(); out.hidden_grab = [keys(), at().el]; press('cmp-out');
    await fresh('h2'); env.styles = 'none'; await grab(); out.hidden_grab.push(keys(), at().el); env.styles = 'block';
    // (taken while the browser stood behind another program, or from another frame of the page, which no event tells: seen
    // by looking; from nothing: nothing has it)
    await fresh('h3'); env.active = frame(); await later(250); out.looked = [keys(), env.loops.length, env.loops[0].ms];
    const web = { name: 'a web page', tagName: 'IFRAME', isConnected: true, focus() { env.active = this; } }; web.focus(); await later(250); env.act_at = env.now; env.active = frame(); await later(30); out.looked.push(keys());
    await fresh('h4'); env.active = null; await later(250); const f0 = env.focused; await grab(); out.looked.push(keys(), env.focused - f0);
    // (a browser that keeps no note of a press: none can be told)
    await fresh('h5'); env.no_act = true; await press_it(); say({ regulus: 'talk' }); out.no_note = [keys(), now().room]; ask().onclick(); out.no_note.push(keys(), now().room); env.no_act = false; say({ regulus: 'rest' });
    // (tucked away or made narrow in the middle of a talk, or of being asked; a terminal on the page: none at all, and back when it is gone)
    await fresh('h6'); await press_now(); say({ regulus: 'talk' }); press('cmp-tuck'); out.put_away = [keys()]; press('cmp-out'); say({ regulus: 'rest' }); await press_it(); say({ regulus: 'talk' }); env.narrow = true; on.window.resize(); out.put_away.push(keys()); env.narrow = false; say({ regulus: 'rest' });
    await unsure(null); env.narrow = true; on.window.resize(); out.put_away.push(keys(), at().el); env.narrow = false; on.window.resize(); say({ regulus: 'rest' });
    await press_it(); env.xterm = {}; env.seen(); show(); out.terminal = [at().el, keys(), env.row.html.includes('有终端的页面上不显示'), env.loops.length]; await w.load(); on.window.resize(); out.terminal.push(at().el); env.xterm = null; env.seen(); out.terminal.push(at().el);
    // (many words before the page is drawn: it is drawn once)
    say({ regulus: 'rest' }); env.late = []; env.looked_at = 0; for (let i = 0; i < 500; i++) say({ regulus: 'bubble', h: 205 + i % 200 }); const waits_for = env.late.length; env.late.splice(0).forEach(f => f()); env.late = null; out.many = [waits_for, env.looked_at, now().h];
    // (something done that failed while the page is not looked at: asked for once it is)
    show(); env.held_do = held(); env.reply = null; q = hit('cmpDrop'); env.hidden = true; const m4 = env.asked; env.held_do.go(); env.held_do = null; await q; await settle(); out.unseen = [env.asked - m4]; env.hidden = false;
    // (switched off in another window: nothing of it is left, said in the row, and nothing more is asked)
    env.status = 404; await w.load(); out.off = [at(), env.timers.filter(t => t.at < env.now + 5001).length, env.row.html.replace(/<[^>]*>/g, '')]; env.status = 401; await w.load(); out.signed_out = !!env.reloaded;
    // (a page that starts out of sight asks nothing)
    env.hidden = true; const m5 = env.asked; new Function('env', 'El', 'page', 'frame_of', text)(env, El, page, frame_of); await settle(); out.unseen.push(env.asked - m5);
    return out;
  }
})().catch(e => { console.error(e); process.exit(1); });
