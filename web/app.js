// Sturnus — the page.
// Home (#/): the way in (what needs you, ordered by how much attention it takes: sessions, mail to you, stuck push
// locks), something to get done (the assistant says who should take it), then a workspace's projects as lanes with the
// sessions working on them as cards (the ones without a stir for a day folded once more), its quiet projects, the sessions
// on the workspace itself. A project (#/p/<key>): its work items (worktrees and branches) with their sessions, its
// channel, its sessions. Channels (#/boards, one: #/b/<key>), a group's terminal (#/term/<group>[/<pane>]), mail
// (#/talk), reports (#/reports), the queue (#/queue). A session (#/s/<id>): overview (what it needs, words for it),
// report, conversation, terminal, messages.
'use strict';
const $ = s => document.querySelector(s);
const store = {
  get: (k, d) => { try { const v = localStorage.getItem(k); return v == null ? d : JSON.parse(v) } catch { return d } },
  set: (k, v) => { try { localStorage.setItem(k, JSON.stringify(v)) } catch {} },
};
const FULL = { claude: 'Claude Code', codex: 'Codex' };  // (a session of another agent, Cursor's that an earlier version kept, goes by its kind's word and a plain mark)
let S = null, loaded = null, lastOk = 0, firstTalk = true, route = { name: 'home' };
let railTab = store.get('deck.rail', 'talk'), sessTab = 'overview';
const seenTalk = new Set(), openMsgs = new Set();
const sig = {};

// ---------- small things ----------
const esc = s => String(s ?? '').replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
function ago(ts) {
  if (!ts) return '';
  const s = Math.max(0, Date.now() / 1000 - ts);
  if (s < 45) return t('刚刚');
  if (s < 3600) return t('{n} 分钟', { n: Math.round(s / 60) });
  if (s < 86400) return t('{n} 小时', { n: Math.floor(s / 3600) });
  return t('{n} 天', { n: Math.floor(s / 86400) });
}
const clock = ts => {
  if (typeof ts === 'string') ts = Date.parse(ts) / 1000;
  if (!ts) return '';
  const d = new Date(ts * 1000), today = new Date().toDateString() === d.toDateString();
  return (today ? '' : `${d.getMonth() + 1}/${d.getDate()} `) + d.toLocaleTimeString(LANG === 'en' ? 'en-GB' : 'zh-CN', { hour: '2-digit', minute: '2-digit' });
};
const who = n => (n === 'user' ? t('你') : n);
const folder = p => (p || '').replace(/\/+$/, '').split('/').pop() || '~';
const home = p => (p || '').replace(/^\/(home|Users)\/[^/]+/, '~');
const toolName = t => String(t || '').replace(/^mcp__(plugin_)?[^_]+(_[^_]+)*?__/, '').replace(/^mcp__/, '');
function tone(name) { let h = 0; for (const c of String(name)) h = (h * 31 + c.charCodeAt(0)) >>> 0; return `hsl(${h % 360} 24% 47%)`; }  // (muted, like the workspace colors)
const tick = () => Math.floor(Date.now() / 30000);
// (a press takes about a tenth of a second, and a page is drawn anew whenever an answer of the deck says something new.
// Where that fell into a press, what was pressed was gone before the button came up, and the browser gave no click: now
// and then a press did nothing. So what would be drawn over something already there waits until the button is up; for two
// seconds at most, as one may be held down, or its coming up never told)
let downAt = 0, downMissed = false;
function underPress() { const down = downAt > 0 && performance.now() - downAt < 2000; if (down) downMissed = true; return down; }
document.addEventListener('pointerdown', e => { if (e.pointerType === 'mouse' && e.button === 0 && !e.ctrlKey) downAt = performance.now(); }, true);
for (const up of ['pointerup', 'pointercancel']) document.addEventListener(up, () => { downAt = 0; if (downMissed) { downMissed = false; setTimeout(() => render(), 0); } }, true);
function draw(key, data, fn) { const k = JSON.stringify(data); if (sig[key] === k || (key in sig && underPress())) return false; sig[key] = k; fn(); return true; }
// (the marks that turn as long as something is at work go by one clock, the page's own. One that is written anew goes on where
// it was, not from its beginning; and all of them move in the same frame: each by a clock of its own, some mark or other had
// moved in every frame, and the window was put together anew for it. With no hand on the page for a while, or another window in
// front, they move by steps, twenty a second: then only those frames are made. Not in Safari: what goes by steps it moves itself,
// frame by frame, where it leaves the rest to the graphics chip)
const CALM = 8000, STEP = CSS.supports('font', '-apple-system-body') ? 0 : 50;  // (ms without a hand on the page; ms a step)
const inTime = new Set();  // (the names seen to in this frame)
let handAt = performance.now(), calm = false;
function keepTime(a) {
  const t = a.effect.getTiming(), by = calm && STEP ? `steps(${Math.max(1, Math.round(t.duration / STEP))})` : 'linear';
  if (t.iterations !== Infinity) return;
  const from = STEP ? -(t.delay % STEP) : 0;  // (one that begins a little after another: its steps fall on the others' all the same)
  if (a.startTime !== from) a.startTime = from;
  if (t.easing !== by) a.effect.updateTiming({ easing: by });
}
// (what is written into the page is seen to before it is first shown: told of its beginning only, it had stood for one frame
// as at its first moment)
new MutationObserver(l => {
  if (l.some(m => [...m.addedNodes].some(n => n.nodeType === 1))) for (const a of document.getAnimations()) keepTime(a);
}).observe(document, { childList: true, subtree: true });
// (what was there and begins to move now. With the first of a kind all of its kind: of three dots that swell one after another
// the later ones have not begun yet, and would jump when they do)
document.addEventListener('animationstart', e => {
  if (inTime.has(e.animationName)) return;
  if (!inTime.size) requestAnimationFrame(() => inTime.clear());
  inTime.add(e.animationName);
  for (const a of document.getAnimations()) if (a.animationName === e.animationName) keepTime(a);
}, true);
function calmly(on) { if (on === calm) return; calm = on; for (const a of document.getAnimations()) keepTime(a); }
for (const e of ['pointermove', 'pointerdown', 'wheel', 'keydown', 'focus', 'touchstart']) window.addEventListener(e, () => { handAt = performance.now(); calmly(false); }, { capture: true, passive: true });
window.addEventListener('blur', () => calmly(!document.hasFocus()), { passive: true });
setInterval(() => { if (performance.now() - handAt > CALM) calmly(true); }, 1000);
// (FN writes EL anew, a part of a page that scrolls: the page stays where it was, on what is in sight. That moves when
// something above it grew or shrank, or a row more came into EL above it: when all in sight moved by as much, the page goes
// along; when some of it did not, as where columns stand side by side, it does not, nor when the person has just pressed
// something in EL: what they brought out is to be seen. Rows are known again by where they lead, a task by its id. Safari
// would lose the place: a page that goes by the room it has is laid out in two steps there, without what is new in the
// first, and is cut to the height of that)
const PAGES = '.pj-over, .pj-t, .kp-scroll, .ph-scroll, .kp-info, .ov-body, .page';  // (as in style.css)
// (BOX holds a list of things, LIST: each {k: what it is known by, h: its HTML, one element}. What is there and has not changed
// stays as it is, with what is opened, marked or plays in it; the rest is made, put in its place, or taken out. One with KIDS
// has a list of its own in its last child, below a line SUM that changes without the rest of it; ON: whether it is open, set
// when that is another than it was the last time, so that what the person opened or shut stays so)
function keyed(box, list) {
  const was = box.rows || new Map(), rows = (box.rows = new Map()), flat = [], keys = new Set();
  (function all(l) { for (const x of l) { while (keys.has(x.k)) x.k += '’'; keys.add(x.k); flat.push(x); if (x.kids) all(x.kids); } })(list);
  const anew = flat.filter(x => { const r = was.get(x.k); if (r && r.h === x.h) rows.set(x.k, r); return !rows.has(x.k); });
  if (anew.length) {
    const d = document.createElement('div');
    d.innerHTML = anew.map(x => x.h).join('');
    [...d.children].forEach((el, i) => { if (anew[i]) { el.rowKey = anew[i].k; rows.set(anew[i].k, { el, h: anew[i].h }); } });
  }
  const stays = new Set([...rows.values()].map(r => r.el)), last = [];
  // (one that stays elsewhere is fetched from there; so a list that goes, but holds one that stays, goes when all are placed:
  // what is taken out of the page with it, a film that plays, would begin again)
  const goes = el => { if (stays.has(el)) return; if (el.rowKids && [...stays].some(x => el.contains(x))) last.push(el); else el.remove(); };
  (function place(into, l) {
    const mine = new Set(l.map(x => rows.get(x.k).el)), next = el => el.nextElementSibling;
    let at = into.firstElementChild;
    const on = () => { while (at && !mine.has(at)) { const n = next(at); goes(at); at = n; } };
    for (const x of l) {
      const r = rows.get(x.k);
      on();
      if (r.el === at) at = next(at); else if (into.moveBefore && r.el.isConnected) into.moveBefore(r.el, at); else into.insertBefore(r.el, at);
      if (!x.kids) continue;
      if (r.sum !== x.sum) { r.sum = x.sum; r.el.firstElementChild.innerHTML = x.sum; }
      if (x.def != null) r.el.dataset.def = x.def;
      if (r.on !== !!x.on) { r.on = !!x.on; r.el.open = r.on; }
      r.el.rowKids = true;
      place(r.el.lastElementChild, x.kids);
    }
    on();
  })(box, list);
  for (const el of last) el.remove();
}
let pressed = [[], 0];  // (what was pressed last, with all it stood in then: the first writing takes it out of the page)
document.addEventListener('click', e => { const up = []; for (let x = e.target; x; x = x.parentElement) up.push(x); pressed = [up, Date.now()]; }, true);
function stayPut(el, fn) {
  const m = el && el.closest(PAGES), top = m ? m.scrollTop : 0;
  if (!top) return fn();
  const at = x => x.getBoundingClientRect(), box = at(m), y = x => at(x).top + m.scrollTop, seen = x => at(x).bottom > box.top && at(x).top < box.bottom, own = [], beside = [];
  // (a panel that is written anew whole, and scrolls itself, has its headings to go by too)
  const rows = () => { const n = {}; return new Map([...el.querySelectorAll(el === m ? '[data-td-row], a[href], h3' : '[data-td-row], a[href]')].map(x => { const k = x.dataset.tdRow || x.getAttribute('href') || x.textContent; n[k] = (n[k] || 0) + 1; return [`${n[k]} ${k}`, x]; })); };
  if ((el === m || at(el).top < box.top) && !(Date.now() - pressed[1] < 2000 && pressed[0].includes(el))) {  // (its head in sight: what is new in it is to be seen)
    for (const [k, x] of rows()) if (seen(x)) own.push([k, y(x)]);
    for (let a = el; a !== m; a = a.parentElement) for (const x of a.parentElement.children) if (x !== a && seen(x)) beside.push([x, y(x)]);
  }
  fn();
  const now = own.length ? rows() : null, by = [...own.filter(([k]) => now.has(k)).map(([k, was]) => y(now.get(k)) - was), ...beside.map(([x, was]) => y(x) - was)];
  const to = by.length && Math.max(...by) - Math.min(...by) <= 1 ? top + by[0] : top;
  if (Math.abs(m.scrollTop - to) > 1) m.scrollTop = to;
  const left = m.scrollTop;
  if (left < to - 1) requestAnimationFrame(() => { if (Math.abs(m.scrollTop - left) <= 1) m.scrollTop = to; });  // (too short for now: what another script puts in comes right after. Not when the person has moved it since)
}

// ---------- words begun and not sent ----------
// One place for all of them, by what they are for, the key: `s:` a session, by the name that lasts once it has it; `d:`
// its changes; `b:` a channel, `|`, the discussion in it; `t:` and `o:` the title and the opening words of a discussion
// being begun; `l:` the line at the bottom, by the project whose page it is on, and `>` whom the words are for when that is
// another (`-`: nobody, only to be kept); `k:` a new session's first words, by the project, the repository or the workspace
// it is begun at; `j:` a task's words for one, while that form has another's; `f:` a folder for a workspace; `n:` and `r:` a
// new name; `x:` a page or a file being added; `q:` a thing to be given to somebody. A field says its key (data-words), and
// shows its words as every other field of that key does, on whichever page and at whatever width it is drawn. They leave by
// being sent or by the person's hand, and go nowhere but where the key says. What a key names may be called something else
// from a state on (two projects are made one, a session gets the name that lasts): then all that goes by it is renamed at
// once, wordsSettle, whatever page is up.
const WORDS = new Map();  // (key → `text`, what is written; `back`, those at its front that were sent and came back, [{ n, text }], in the order they were sent; `of`, whose words they are, a plugin's own mark)
const WORDS_SHOW = {};  // (by a field's id: what follows when its words change, as how high it is)
const WORDS_OPEN = {};  // (by the kind of a key: what brings its field out again, where that is in a form that has to be opened)
const WORDS_AS = {};  // (by the kind of a key: how its words are to be written once it is renamed, where they went by the old name)
const WORDS_AT = [];  // (what waits for an answer, { key }: where those words are, or come back to. The last ones: nobody says when one has come)
let wordsOver = false;  // (signed out: what comes back now, of words on their way, is not put down any more)
let wordsN = 0, typedAt = 0, heldOnce = null;  // (how many were sent; when something was typed last; where the keyboard was before the page was read anew, until it is there again)
const wordsOf = key => (WORDS.get(key) || { text: '' }).text;
const wordsSep = key => (/^[bdjkos]:/.test(key) ? '\n' : ' ');  // (the others stand in a field of one line)
const wordsFields = key => [...document.querySelectorAll('[data-words]')].filter(x => x.dataset.words === key);
// (while the page is out of sight, what it would leave behind if the browser threw it away now is kept up with what is here)
function wordsSet(key, w) { if (w && w.text) WORDS.set(key, w); else WORDS.delete(key); if (document.hidden) wordsStow(); }
function wordsKeep(key, text) { wordsSet(key, { back: [], of: null, ...WORDS.get(key), text }); }
function wordsShow(key, but) {
  const text = wordsOf(key);
  for (const el of wordsFields(key)) {
    if (el !== but && el.value !== text) {
      const end = el === document.activeElement ? el.value.length - el.selectionEnd : -1;  // (what came back stands before what is being written: the caret stays in that)
      el.value = text;
      if (end >= 0) el.selectionStart = el.selectionEnd = Math.max(0, text.length - end);
    }
    if (WORDS_SHOW[el.id]) WORDS_SHOW[el.id](el);
  }
}
function wordsPut(key, text) { wordsKeep(key, text); wordsShow(key); }
// (what is in ROOT was just written: its fields have their words)
function wordsFill(root) { for (const el of root ? root.querySelectorAll('[data-words]') : []) { el.value = wordsOf(el.dataset.words); if (WORDS_SHOW[el.id]) WORDS_SHOW[el.id](el); } heldSoon(); }
// (EL is for the words of KEY from now on)
function wordsBind(el, key) {
  if (!el || el.dataset.words === key) return;
  el.dataset.words = key; el.value = wordsOf(key);
  if (WORDS_SHOW[el.id]) WORDS_SHOW[el.id](el);
  heldSoon();
}
const wordsAt = key => { const at = { key }; WORDS_AT.push(at); if (WORDS_AT.length > 60) WORDS_AT.shift(); return at; };
// (the words W taken apart: those at its front that came back and still stand there as they did, and what is written after them)
function wordsApart(w, sep) {
  const back = [];
  let rest = w ? w.text : '';
  for (const b of w ? w.back : []) {
    if (rest === b.text) rest = ''; else if (rest.startsWith(b.text + sep)) rest = rest.slice(b.text.length + sep.length); else break;
    back.push(b);
  }
  return [back, rest];
}
const wordsJoin = (back, rests, sep) => ({ back: back.sort((a, b) => a.n - b.n), text: [...back.map(b => b.text), ...rests].filter(Boolean).join(sep) });
// (what puts TEXT where it was said, KEY, or what that is called by then, when it did not get where it was sent: before what
// was written since, and among others that came back in the order they were sent. It gives the key; `at`: where that is now)
function wordsReturn(key, text) {
  const n = ++wordsN, at = wordsAt(key);
  return Object.assign(() => {
    const sep = wordsSep(at.key), [back, rest] = wordsApart(WORDS.get(at.key), sep);
    wordsSet(at.key, { of: null, ...WORDS.get(at.key), ...wordsJoin([...back, { n, text }], [rest], sep) });
    wordsShow(at.key);
    return at.key;
  }, { at });
}
// (TEXT is sent: it leaves its fields at once, so that none goes twice and what is written on is the next one's)
const wordsOut = (key, text) => { wordsPut(key, ''); return wordsReturn(key, text); };
// (TEXT stood in a field nobody could write in until it was there, and is there now: what came in after it is left)
function wordsGone(key, text) { const now = wordsOf(key).trimStart(); if (now.startsWith(text) && /^(\s|$)/.test(now.slice(text.length))) wordsPut(key, now.slice(text.length).trimStart()); }
// (TEXT was sent, and is there now: gone from its field, unless something else is written there by now)
function wordsDone(key, text) { if (wordsOf(key).trim() === text.trim()) wordsPut(key, ''); }
// (the words of FROM are for TO from now on, by the person's hand: they stand before those begun for that one. What is on
// its way still comes back to where it was said)
function wordsTake(from, to) {
  if (from === to || !WORDS.has(from)) return;
  const sep = wordsSep(to), a = WORDS.get(from), b = WORDS.get(to), [backA, restA] = wordsApart(a, sep), [backB, restB] = wordsApart(b, sep);
  wordsSet(from, null);
  wordsSet(to, { of: a.of || (b && b.of) || null, ...wordsJoin([...backA, ...backB], [restA, restB], sep) });
  wordsShow(from); wordsShow(to);
}
// (what was called FROM is called TO now: its words, its fields, and what is on its way)
function wordsMove(from, to) {
  if (from === to) return;
  const els = wordsFields(from), w = WORDS.get(from), as = WORDS_AS[from[0]];
  for (const at of WORDS_AT) if (at.key === from) at.key = to;
  for (const el of els) el.dataset.words = to;
  if (w && as) WORDS.set(from, { ...w, back: [], text: as(from, w.text) });
  if (w) wordsTake(from, to); else if (els.length) wordsShow(to);
}
// (the words for a session: of the row that runs it until it has the name that lasts, and from then on of that)
function wordsSess(s) { if (s.kept) wordsMove('s:' + s.id, 's:' + s.kept); return 's:' + (s.kept || s.id); }
// (where the keyboard is, and where it was before the page was drawn anew: in a field of the same words, else in what is the same by all that does not change with a language or a width)
const wordsSign = el => [el.tagName, ...el.getAttributeNames().filter(a => !/^(class|style|value|placeholder|title|rows|readonly|disabled|hidden|data-words|aria-.*)$/.test(a)).map(a => `${a}=${el.getAttribute(a)}`).sort()].join(' ');
function wordsHeld() {
  const el = document.activeElement;
  return !el || el === document.body || !el.getAttributeNames ? null : { el, tag: el.tagName, id: el.id, key: el.dataset.words, sign: wordsSign(el), from: el.selectionStart, to: el.selectionEnd };
}
function wordsBack(had) {
  if (!had || (document.activeElement && document.activeElement !== document.body)) return;
  const can = x => !x.disabled && x.getClientRects().length > 0, same = had.key === undefined ? [...document.querySelectorAll(had.tag.toLowerCase())].filter(x => can(x) && wordsSign(x) === had.sign) : wordsFields(had.key).filter(can);
  const el = had.el && had.el.isConnected && can(had.el) ? had.el : same.find(x => x.id === had.id) || same[same.length - 1];
  if (!el) return;
  el.focus({ preventScroll: true });
  if (Number.isInteger(had.from) && el.value !== undefined) try { el.setSelectionRange(Math.min(had.from, el.value.length), Math.min(had.to, el.value.length)); } catch {}
}
// (the keyboard is in a field: the person writes there, and nothing that comes in takes it from them)
const inField = () => !!document.activeElement && /^(INPUT|TEXTAREA|SELECT)$/.test(document.activeElement.tagName);
// (the form it was in is brought out again, where it is not on the page by itself)
function wordsOpen(had) { const open = S && had && had.key && !wordsFields(had.key).length && WORDS_OPEN[had.key[0]]; if (open) { open(had.key); render(); } }
const heldSoon = () => { if (heldOnce) Promise.resolve().then(heldTry); };
// ---------- and kept as they are typed ----------
document.addEventListener('input', e => {
  typedAt = Date.now();
  const key = e.target.dataset && e.target.dataset.words;
  if (key === undefined) return;
  wordsKeep(key, e.target.value); wordsShow(key, e.target);
}, true);
// (a new state: all that goes by a key goes by what NAME says it is called now. The two fields of one thing being added go
// together, and wait where they are while another is being added there)
const WORDS_TWO = [['|url', '|name'], ['|path', '|pname']];
function wordsSettle(name) {
  const held = heldOnce && heldOnce.key;
  for (const key of new Set([...WORDS.keys(), ...WORDS_AT.map(at => at.key), ...[...document.querySelectorAll('[data-words]')].map(x => x.dataset.words), ...(held ? [held] : [])])) {
    const to = name(key), two = key[0] === 'x' && WORDS_TWO.find(t => t.some(x => key.endsWith(x))), pair = (k, x) => k.slice(0, k.lastIndexOf('|')) + x;
    if (to === key || (two && two.some(x => wordsOf(pair(to, x))))) continue;
    for (const [was, now] of two ? two.map(x => [pair(key, x), pair(to, x)]) : [[key, to]]) { wordsMove(was, now); if (held === was) heldOnce.key = now; }
  }
}
// (the page is read anew, by the person, after an upgrade, or by a phone that had put it away: they are there again, each
// discussion open where it was, and the keyboard with them. In this tab alone, and only until then)
let heldRooms = [[], []], heldForm = false;  // (`heldForm`: that was done with it)
const heldMost = Date.now() + 8000;  // (a field may come only with an answer: it is waited for so long, and no longer than until the person does something)
function wordsStow() {
  if (wordsOver) return;
  try {
    const { el, ...had } = wordsHeld() || {};
    if (!WORDS.size) return sessionStorage.removeItem('deck.words');
    sessionStorage.setItem('deck.words', JSON.stringify([[...WORDS], el ? had : heldOnce, [[...BT], [...BF].map(([key, F]) => [key, { ...F, inv: [...F.inv], busy: false }])]]));
  } catch {}
}
try { const [all, had, rooms] = JSON.parse(sessionStorage.getItem('deck.words')); sessionStorage.removeItem('deck.words'); for (const [key, w] of all) WORDS.set(key, w); heldOnce = had; heldRooms = rooms || heldRooms; } catch {}
function heldTry() {
  const had = heldOnce;
  if (!had || !S) return;
  if (!heldForm) { heldForm = true; wordsOpen(had); }
  wordsBack(had);
  if ((document.activeElement && document.activeElement !== document.body) || Date.now() > heldMost) heldOnce = null;
}
for (const what of ['keydown', 'pointerdown']) document.addEventListener(what, () => { heldOnce = null; }, true);
window.addEventListener('pagehide', wordsStow);
document.addEventListener('visibilitychange', () => { if (document.hidden) return wordsStow(); try { sessionStorage.removeItem('deck.words'); } catch {} });
// (all of the page anew: another width or language, or the page that is up is drawn by another now, TO or what its address
// leads to since. What stands over it stays open, and the keyboard where it was. ANEW, meanwhile: a field that is left by
// this is not left by the person)
let anew = false;
function buildAnew(to) {
  const had = wordsHeld(), up = ['#palette', '#settings', '#newSess', '#taskPanel'].filter(id => !$(id).hidden), was = anew;
  anew = true;
  try {
    closeTerm(); phoneFull = null;  // (a terminal that was up was of the page before)
    for (const k in sig) delete sig[k];
    routedAt = location.hash; route = to || parseRoute();
    build(); render();
  } finally { anew = was; }
  for (const id of up) $(id).hidden = false;
  if (SHOW.one) shvHead();  // (what is open beside it stays as it is, a page one has written in: its head is in the language of now)
  wordsOpen(had); wordsBack(had);
}

const I = {
  enter: '<svg viewBox="0 0 16 16"><rect x="1.8" y="2.6" width="12.4" height="10.8" rx="2.2"/><path d="m4.6 6.2 2 1.8-2 1.8M8.6 10h2.8"/></svg>',
  jump: '<svg viewBox="0 0 16 16"><path d="M3 8h9M8.5 4.5 12 8l-3.5 3.5"/></svg>',
  reply: '<svg viewBox="0 0 16 16"><path d="M6.5 4 2.8 7.5 6.5 11M3 7.5h6.5a4 4 0 0 1 4 4v.5"/></svg>',
  mail: '<svg viewBox="0 0 16 16"><rect x="2" y="3.5" width="12" height="9" rx="1.6"/><path d="m2.6 4.6 5.4 4 5.4-4"/></svg>',
  plus: '<svg viewBox="0 0 16 16"><path d="M8 3.5v9M3.5 8h9"/></svg>',
  arrow: '<svg viewBox="0 0 16 16"><path d="M3.5 8h8.5M9 5l3 3-3 3"/></svg>',
  back: '<svg viewBox="0 0 16 16"><path d="M12.5 8H4M7 5 4 8l3 3"/></svg>',
  chev: '<svg viewBox="0 0 16 16"><path d="m6 4 4 4-4 4"/></svg>',
  check: '<svg viewBox="0 0 16 16"><circle cx="8" cy="8" r="6"/><path d="m5.5 8.2 1.8 1.8 3.4-3.6"/></svg>',
  term: '<svg viewBox="0 0 16 16"><rect x="1.5" y="2.5" width="13" height="11" rx="2.2"/><path d="m4.5 6 2 2-2 2M8.5 10h3"/></svg>',
  spark: '<svg viewBox="0 0 16 16"><path d="M8 2.5v3M8 10.5v3M2.5 8h3M10.5 8h3M4.2 4.2l2 2M9.8 9.8l2 2M4.2 11.8l2-2M9.8 6.2l2-2"/></svg>',
  sun: '<svg viewBox="0 0 20 20"><circle cx="10" cy="10" r="3.4"/><path d="M10 2.5v1.8M10 15.7v1.8M2.5 10h1.8M15.7 10h1.8M4.7 4.7 6 6M14 14l1.3 1.3M4.7 15.3 6 14M14 6l1.3-1.3"/></svg>',
  moon: '<svg viewBox="0 0 20 20"><path d="M15.5 12.2A6.2 6.2 0 0 1 7.8 4.5a6.2 6.2 0 1 0 7.7 7.7z"/></svg>',
  mic: '<svg viewBox="0 0 16 16"><rect x="5.5" y="1.8" width="5" height="8.4" rx="2.5"/><path d="M3.2 7.6a4.8 4.8 0 0 0 9.6 0M8 12.4v2"/></svg>',
  folder: '<svg viewBox="0 0 16 16"><path d="M2 4.5a1 1 0 0 1 1-1h3.2l1.4 1.5H13a1 1 0 0 1 1 1V12a1 1 0 0 1-1 1H3a1 1 0 0 1-1-1z"/></svg>',
  lock: '<svg viewBox="0 0 16 16"><rect x="3" y="7" width="10" height="7" rx="1.6"/><path d="M5.3 7V5.2a2.7 2.7 0 0 1 5.4 0V7"/></svg>',
  doc: '<svg viewBox="0 0 16 16"><path d="M4.5 1.8h4.8l2.9 2.9v9a.5.5 0 0 1-.5.5h-7.2a.5.5 0 0 1-.5-.5V2.3a.5.5 0 0 1 .5-.5z"/><path d="M6.3 8h4M6.3 10.6h4"/></svg>',
  auto: '<svg viewBox="0 0 20 20"><circle cx="10" cy="10" r="6.5"/><path d="M10 3.5v13a6.5 6.5 0 0 0 0-13z" fill="currentColor" stroke="none"/></svg>',
  grid: '<svg viewBox="0 0 16 16"><rect x="2.5" y="2.5" width="4.6" height="4.6" rx="1.2"/><rect x="8.9" y="2.5" width="4.6" height="4.6" rx="1.2"/><rect x="2.5" y="8.9" width="4.6" height="4.6" rx="1.2"/><rect x="8.9" y="8.9" width="4.6" height="4.6" rx="1.2"/></svg>',
  list: '<svg viewBox="0 0 16 16"><path d="M3 4.5h10M3 8h10M3 11.5h6"/></svg>',
  panel: '<svg viewBox="0 0 16 16"><rect x="2" y="2.8" width="12" height="10.4" rx="2"/><path d="M6.3 2.8v10.4"/></svg>',
  chat: '<svg viewBox="0 0 16 16"><path d="M3.2 3.2h9.6a1.2 1.2 0 0 1 1.2 1.2v5.8a1.2 1.2 0 0 1-1.2 1.2H7.4L4.2 13.8v-2.4h-1A1.2 1.2 0 0 1 2 10.2V4.4a1.2 1.2 0 0 1 1.2-1.2z"/></svg>',
  branch: '<svg viewBox="0 0 16 16"><circle cx="4.5" cy="3.6" r="1.6"/><circle cx="4.5" cy="12.4" r="1.6"/><circle cx="11.5" cy="5.6" r="1.6"/><path d="M4.5 5.2v5.6M11.5 7.2c0 2.7-3.2 2.4-6.3 3.8"/></svg>',
};
const MARK = {  // (each agent's mark, drawn here: evocative of each, not the makers' artwork)
  claude: '<path d="M17 8.1a6.5 6.5 0 1 0 0 7.8" stroke-width="2.7"/>',
  codex: '<path d="m6.5 8 4 4-4 4M12.5 16.5h5" stroke-width="2.2"/>',
  shell: '<rect x="3.5" y="5" width="17" height="14" rx="2.5" stroke-width="1.8"/><path d="m7.5 10 2.5 2-2.5 2M12.5 15h4" stroke-width="1.8"/>',
  user: '<circle cx="12" cy="9" r="3.5" stroke-width="2"/><path d="M5.5 19c1.2-3.3 3.6-5 6.5-5s5.3 1.7 6.5 5" stroke-width="2"/>',
};
// (a mark given a state says how its session stands, and at a glance: at work it keeps its agent's color and a ring turns
// around it; at rest it goes pale; stopped, only an outline is left; what asks for the person keeps its color and carries
// a badge with a sign)
const AT_REST = { idle: 'rest', stopped: 'off', gone: 'off', ended: 'off' };
function mark(kind, state, size = '') {
  const k = MARK[kind] ? kind : 'other', c = k === 'shell' ? 'sh' : k, q = AT_REST[state];
  return `<span class="mark ${q ? `${q} of-${c}` : c}${state ? ` st-${state}` : ''} ${size}" title="${esc(FULL[kind] || (kind === 'user' ? t('你') : kind || ''))}"><svg viewBox="0 0 24 24">${MARK[kind] || ''}</svg>${['working', 'asking'].includes(state) ? '<i class="rg"></i>' : ''}${state && !q && state !== 'working' ? `<i class="sd ${state}"></i>` : ''}</span>`;
}
const byName = n => (S && S.sessions.find(s => s.name === n)) || null;
const kindOf = n => (n === 'user' ? 'user' : (byName(n) || {}).kind || '');
function face(n) {
  if (n === 'user') return mark('user', '', 'sm');
  const k = kindOf(n);
  return k ? mark(k, '', 'sm') : `<span class="mark sm" style="background:${tone(n)}"></span>`;
}

// what a session asks of the person, and how it stands, in one word each
// (a session waits on the person only when its own program is stopped at a prompt they alone can answer — a permission,
// a choice, a plan to approve — as the agent itself reports (the deck's needs_person). What a summary reads into its last
// words is no state: half of all sessions end on a line that reads like a request, and that reading stays on after the
// person has moved on. A turn that has ended is words to read: `unseen` on its record, gone once looked at.)
function attention(s) {
  if (['gone', 'ended'].includes(s.state) || s.stale || (s.unknown && !s.starting && !s.summary)) return null;
  return s.state === 'waiting' || asking(s) ? 'decide' : null;
}
const ATT = { decide: ['等你回答', 'waiting'] };
function standing(s) {
  if (s.state === 'gone') return ['gone', t('已离开')];
  if (s.state === 'ended') return ['ended', t('已结束')];
  if (attention(s)) return ['waiting', t('等你')];
  if (s.state === 'working' || s.busy_back) return ['working', t('工作中')];  // (busy_back: its turn is over, and what it started goes on)
  return ['idle', (s.jobs || []).length ? t('空闲 · 后台在跑') : t('空闲')];  // (something it left runs on, and it did not stir for a day: a server left on, no work going on)
}
const titleOf = s => s.title || (s.summary ? s.summary.split(/[，。；,;：:]/)[0].slice(0, 18) : '') || (s.unknown ? t('还认不出在做什么') : s.name);
// (why its turn ended on an error, and whether it goes on after a usage limit: one line the deck wrote in both
// languages; never a "needs you")
const stopLine = s => (s && s.stop && s.stop.line && (LANG === 'en' ? s.stop.line.en : s.stop.line.zh)) || '';
// how words for a session get there (as the deck's say_how): typed when idle, held while it works, never into a prompt
const asking = s => ['AskUserQuestion', 'ExitPlanMode'].includes(s.tool) && s.state === 'working' && (s.tool_at || 0) > (s.tool_end || 0) && (s.tool_at || 0) >= (s.cc_since || 0) - 5;  // (as the deck's at_menu: a question of the stretch of work Claude Code says it is in)
const sayHow = s => (['gone', 'ended'].includes(s.state) ? 'gone' : s.prompting || asking(s) ? 'menu' : !s.loc ? 'mail' : 'type');  // (at work or not, words go into its terminal: its own command line takes them mid-turn)
const projOf = k => (S.projects || {})[k] || null;
const projNoted = k => projOf(k) || Object.values(S.projects || {}).find(p => (p.was || []).includes(k)) || null;  // (whose the tasks of the scope K are: by a key it had before, too, as a folder's that has become a repository since)
const wsOf = k => (S.workspaces || []).find(w => w.key === k) || null;
const boardOf = k => (S.boards || {})[k] || null;
const live = s => !s.stale && !['gone', 'ended'].includes(s.state);
const told = s => live(s) && !s.unsaid;  // (not a window in which nothing was said: no list or count has it)

// ---------- language: the menus and navigation in Chinese or English (the Chinese is the key) ----------
const EN = { "插件": "Add-ons", "程序和插件": "Program & plugins", "任务": "Tasks", "任务：每个项目在推进的事": "Tasks: what each project is working through", "每个项目在推进的事": "What each project is working through", "总览": "Overview", "总览：所有工作区": "Overview: all workspaces", "讨论：所有讨论区": "Channels: all of them", "消息：会话之间的信": "Messages: mail between sessions", "报告：每个会话的简报": "Reports: a brief per session", "排队：等会话空了再发": "Queue: sent once a session is free", "所有工作区（还有 {n} 个安静的）": "All workspaces ({n} more, quiet)", "所有工作区": "All workspaces", "不在工作区里的会话": "Sessions in no workspace", "不在工作区里": "In no workspace", "（再点一下：收起或展开旁边那栏）": " (click again: fold or unfold the column)", "目录不在任何工作区里的会话": "sessions whose folder is in no workspace", "仪表盘": "Dashboard", "项目": "Projects", "工作项": "Work items", "讨论区": "Channel", "终端": "Terminal", "讨论": "Channels", "每个工作区、每个项目一个讨论区": "one per workspace and per project", "{name} 工作区": "{name} workspace", "消息": "Messages", "会话之间的信，和写给你的": "mail between sessions, and to you", "会话之间": "Between sessions", "与你有关": "To and from you", "报告": "Reports", "每个会话的简报": "a brief per session", "排队": "Queue", "等会话空了再发的事": "things to send once a session is free", "可以发了": "Ready to send", "排着": "Waiting", "已发出": "Sent", "不用发了": "Dropped", "{n} 个 · 有会话的在前": "{n} · busy ones first", "筛选工作区": "Filter workspaces", "有会话": "With sessions", "安静": "Quiet", "{n} 个会话": "{n} sessions", "没有这个名字的工作区": "No workspace by that name", "{a} 个工作区 · {b} 个会话": "{a} workspaces · {b} sessions", "等你": "Needs you", "工作中": "Working", "空闲": "Idle", "空闲 · 后台在跑": "Idle · running in the background", "卡住": "Blocked", "待验收": "To review", "已离开": "Gone", "已结束": "Ended", "一天以上没动静 {n} 个": "{n} quiet for a day", "现在没有会话": "No sessions now", "工作区顶层": "workspace top", "概览": "Overview", "对话": "Conversation", "在终端里打开": "Open in terminal", "进入": "Enter", "让连着这个组的终端切到它": "Switch the attached terminal to it", "会话": "Sessions", "{n} 条新": "{n} new", "在这里新建会话": "New session here", "收起旁边那栏（⌘B）": "Fold the column (⌘B)", "展开旁边那栏（⌘B）": "Unfold the column (⌘B)", "设置": "Settings", "助手与模型": "Assistant & models", "语音输入": "Voice input", "显示": "Display", "访问": "Access", "关于": "About", "这台机器上的显示偏好。": "Display preferences on this machine.", "主题": "Theme", "跟随系统，或固定浅色、深色。": "Follow the system, or always light or dark.", "跟随系统": "System", "浅色": "Light", "深色": "Dark", "工作区图标": "Workspace marks", "最左边那条栏里工作区的颜色。": "The color of workspaces on the rail.", "石墨": "Graphite", "暗彩": "Muted colors", "石墨加色条": "Graphite with a stripe", "页面配色": "Page colors", "外框和中间页面的颜色，浅色、深色主题都适用。": "The colors of the frame and of the page inside it, in light and dark.", "暖灰": "Warm grey", "冷灰": "Cool grey", "深色外框": "Dark frame", "窗格标题": "Pane titles", "用「状态 · 会话名 · 在做的事」做每个 agent 窗格的标题，在 Zellij 或 tmux 里一眼认出是哪个（tmux 要开 pane-border-status 才看得到）。": "Title each agent pane \"state · name · what it does\", to tell them apart in Zellij or tmux (tmux shows them with pane-border-status).", "语言": "Language", "菜单和导航用的语言；页面内容暂时还是中文。": "The language of menus and navigation; page content is in Chinese for now.", "agent 的工作语言": "Agents’ working language", "总结、简报、助手的回答、帮你起草的话用哪种语言写。已经写好的，等它们下次更新时换过来。": "The language summaries, reports, the assistant’s answers and drafts are written in. Ones already written change at their next update.", "搜索工作区、项目、会话": "Search…", "新建会话": "New session", "新建会话（N）": "New session (N)", "实时": "Live", "连接中断，重试中": "Disconnected, retrying", "与本机 sturnus 服务的连接": "Connection to Sturnus on this machine", "主题：跟随系统": "Theme: system", "主题：浅色": "Theme: light", "主题：深色": "Theme: dark", "助手：问各个会话的事（⌘/Ctrl+J）": "Assistant: ask about the sessions (⌘/Ctrl+J)", "工作区、项目、会话的名字，任务，目录……": "Names of workspaces, projects, sessions; tasks; folders…", "选择": "select", "打开": "open", "进终端": "terminal", "关闭": "close", "没有匹配的工作区、项目或会话": "No matching workspace, project or session", "工作区 · {p}": "Workspace · {p}", "项目 · {w}": "Project · {w}", "总结模型出错，去设置里看看": "The summary model failed: see Settings", "总结：{m}": "Summaries: {m}", " · 正在更新": " · updating", "刷新于 {t}": "Refreshed {t}", "刚刚": "just now", "{t}前": "{t} ago", "{n} 分钟": "{n} min", "{n} 小时": "{n} h", "{n} 天": "{n} d", "工作区与全局入口": "Workspaces and global places", "Sturnus 总览": "Sturnus overview", "搜索会话": "Search" };
Object.assign(EN, {
"你": "You",
"还认不出在做什么": "Can’t tell yet what it is doing",
"在等": "Waiting",
"助手在看": "Assistant checking",
"先等等": "On hold",
"没连上 sturnus 服务：{m}": "Can’t reach the Sturnus service: {m}",
"有件事要做？写下来，选个项目，助手按各会话在做的事帮你挑交给谁，或者新开一个": "Something to get done? Write it down, pick a project, and the assistant picks who should take it from what each session is doing, or starts a new one",
"交给谁": "Who takes it",
"需要你": "Needs you",
"工作中 · 等你确认": "Working · needs you",
"等你确认": "Waiting on you",
"它停在终端里的一个选择上，进终端回答": "It is stopped at a choice in its terminal: answer it there",
"写信给你": "Wrote to you",
"已处理": "Handled",
"今天": "Today",
"昨天": "Yesterday",
"在时间线里看": "See it in the timeline",
"改过 {n} 次": "Changed {n} times",
"正在整理…": "Sorting…",
"{n} 个主题": "{n} topics",
"全部 {n} 个，和时间线": "All {n}, and the timeline",
"看时间线": "See the timeline",
"还没按主题整理好，先列最近记下的。整理好后，同一件事只留现在算数的结论。": "Not sorted by topic yet, so here are the latest noted. Once sorted, each matter keeps only the word that stands now.",
"正在读它的对话，把拍板的事按主题整理。": "Reading its conversation to sort what was settled by topic.",
"还没有记下决定。会话里拍板的事会按主题整理在这里。": "No decisions noted yet. What is settled in the session is sorted here by topic.",
"时间线": "Timeline",
"正在整理，还有 {n} 段": "Sorting, {n} turns to go",
"{n} 段 · 按你说的话分段": "{n} turns · one per thing you said",
"正在读它的对话，按你的每次要求分段整理；长的对话要几分钟。": "Reading its conversation, one turn per thing you asked; a long one takes a few minutes.",
"还没有时间线。": "No timeline yet.",
"+{n} 条补充": "+{n} added",
"只看最近 30 段": "Only the latest 30",
"还有更早的 {n} 段": "{n} earlier turns",
"拖动调整宽度，双击恢复": "Drag to set the width; double-click to reset",
"{n} 件": "{n}",
"现在没有等你确认的事。它要你确认的事会一直列在这里，直到你点「已处理」，或者它之后的总结看出你已经回应了。": "Nothing waits on you now. What it asks you to confirm stays here until you mark it handled, or a later summary sees that you have answered.",
"工作区": "Workspaces",
"进行中的工作": "Work in progress",
"有会话在上面、或者还没合进 main 的工作项": "work items with a session on them, or not yet merged into main",
"全部工作项": "All work items",
"会话在做什么": "What the sessions are doing",
"现在在做的事": "What is under way",
"助手按在做的事把会话归在一起 · {t}": "Sessions grouped by what they work on, by the assistant · {t}",
"助手正在按在做的事把会话归在一起……": "The assistant is grouping the sessions by what they work on…",
"助手一会儿按在做的事把会话归在一起；在那之前一个会话一行": "The assistant will group the sessions by what they work on shortly; until then, one session per line",
"没归成：{m}": "Not grouped: {m}",
"这个工作区现在没有在跑的会话。": "No session runs in this workspace now.",
"还有 {n} 件": "{n} more",
"全部项目": "All projects",
"最近": "Recent",
"讨论区的新帖、记下的决定、产出": "new posts in channels, decisions noted, results",
"最左边只放有会话的和刚打开的；其余的在这里，⌘K 也能搜到": "The left rail shows only those with sessions or just opened; the rest are here, and ⌘K finds them too",
"每个项目一个讨论区，在这个项目上工作的会话都会收到；每个工作区也有一个": "One channel per project, read by every session working on it; each workspace has one too",
"发给": "To",
"写给会话……  Enter 发送": "Write to a session…  Enter to send",
"发送": "Send",
"先把要交给会话的事写下来；会话空了，助手先看还要不要做、适不适合，再替你发，或者提醒你。": "Write down what you want a session to do. When it is free, the assistant checks it is still wanted and fits, then sends it for you, or reminds you.",
"要做的事……（比如：等它把测试跑完，让它把结论写进 PR 描述）": "What to do… (for example: wait for the tests to finish, then put the result in the PR description)",
"交给": "To",
"助手确认后自动发": "Send after the assistant checks",
"空了提醒我": "Remind me when free",
"助手按各会话负责的事，推荐交给谁，或新开一个": "The assistant suggests who should take it, from what each session handles, or a new one",
"帮我选": "Pick for me",
"排上": "Queue it",
"未托管": "Not in a terminal",
"找你": "For you",
"回复 {n}……": "Reply to {n}…",
"回复": "Reply",
"知道了": "Got it",
"推送锁": "Push lock",
"{t}前锁上": "locked {t} ago",
"；{w} 在等它": "; {w} waiting for it",
"、": ", ",
"释放": "Release",
"等你决定": "Waiting for your decision", "等你回答": "Waiting for your answer",
"卡住了": "Blocked",
"可以验收": "Ready to review",
"启动自 {n}": "started by {n}",
"在等你批准：{w}": "Waiting for your approval: {w}",
"现在没有要你决定或验收的事，它们都在各自干活。": "Nothing needs your decision or review now; they are all working.",
"{n} 件，按要你花的心思排": "{n}, most demanding first",
"{n} 件排队的事可以发了": "{n} queued ready to send",
"排队中 {n} 件，等会话空了由助手确认再发": "{n} queued; the assistant checks and sends when a session is free",
"有事要交代？写下来，助手帮你挑交给哪个会话，或排到它空了再发": "Something to hand over? Write it down; the assistant picks a session, or queues it until one is free",
"不限项目": "Any project",
"{t}前动过": "active {t} ago",
"安静": "Quiet",
"个项目": " projects",
"个工作项在进行": " work items in progress",
"条新讨论": " new posts",
"{a} 个 · {b} 个有会话在动": "{a} · {b} with sessions at work",
"，{n} 个安静": ", {n} quiet",
"还有 {n} 个安静的工作区": "{n} more quiet workspaces",
"在「所有工作区」里": "in “All workspaces”",
"还没有工作区：会话在某个 git 仓库里干活后，它上面的文件夹就是一个工作区。": "No workspaces yet: once a session works in a git repository, the folder above it becomes a workspace.",
"现在没有进行中的工作项。": "No work items in progress now.",
"进度": "Progress",
"比 {m} 多 {n} 个提交": "{n} commits ahead of {m}", "比 {m} 多 {n} 个提交|1": "1 commit ahead of {m}",
"落后 {n} 个": "{n} behind",
"{n} 个文件没提交": "{n} files not committed", "{n} 个文件没提交|1": "1 file not committed",
"已在 {m} 里": "already in {m}",
"比远端多 {n} 个": "{n} ahead of remote",
"比远端少 {n} 个": "{n} behind remote",
"和远端一致": "same as remote",
"看不出在哪个工作项": "no work item found",
"文件夹": "Folder",
"（没有分支）": "(no branch)",
"主工作区": "main checkout",
"没有会话": "No sessions",
"停了 {n} 天": "idle {n} d",
"{n} 个会话": "{n} sessions",
"讨论区有新消息": "New posts in the channel",
"讨论区": "Channel",
"决定": "Decisions",
"产出": "Output",
"这个工作区还没有讨论、决定或产出。": "This workspace has no posts, decisions or results yet.",
"目录不在任何工作区里的会话": "sessions whose folder is in no workspace",
"现在没有这样的会话。": "No such sessions now.",
"没有这个工作区": "No such workspace",
"回到总览": "Back to overview",
"这个工作区里所有会话都收得到": "Every session in this workspace receives it",
"新建会话": "New session",
"{n} 个项目": "{n} projects",
"{n} 个工作项在进行": "{n} work items in progress",
"{n} 个 · 有会话的在前": "{n} · busy ones first",
"进行中": "In progress",
"全部": "All",
"一个工作项就是一个 worktree 和它的分支；合进 main、删掉 worktree 就不再出现": "A work item is a worktree and its branch; it disappears once merged into main and the worktree is removed",
"{n} 个": "{n}",
"这个工作区现在没有会话。点「新建会话」开一个。": "No sessions in this workspace now. Click “New session” to start one.",
"助手在看 {p} 上各个会话在做什么……": "The assistant is looking at what the sessions on {p} are doing…",
"助手在看各个会话在做什么……": "The assistant is looking at what the sessions are doing…",
"助手没给出建议": "The assistant gave no suggestion",
"助手的建议": "Assistant’s suggestion",
"交给「{n}」": "Give to “{n}”",
"排队": "Queue",
"排队：等它空了，助手再看一遍还要不要做": "Queue: when it is free, the assistant checks again whether it is still wanted",
"它这一轮做完就发": "Send when it finishes this turn",
"发给它": "Send to it",
"新开一个 {k} 会话": "Start a new {k} session",
"新开并交给它": "Start it and give it the task",
"没找到合适的会话": "No suitable session found",
"还有 {n} 个子 agent": "{n} more sub-agents",
"这个窗口开得比 amail 早，它下次干活就能认出来": "This window was opened before amail; it will be recognized the next time it works",
"还没有总结": "No summary yet",
"批准：{w}": "Approve: {w}",
"{n} 个决定": "{n} decisions",
"窗格 {n}": "pane {n}",
"还没读的消息": "Unread messages",
"进入它的终端": "Enter its terminal",
"它的报告": "Its report",
"回复它": "Reply to it",
"今天 {n} 条": "{n} today",
"经 Claude 自带的会话消息": "Via Claude’s own session messages",
"经 amail": "Via amail",
"还没有和你有关的消息": "No messages to or from you yet",
"会话之间还没有说过话": "Sessions haven’t talked yet",
"所有会话": "All sessions",
"做成了": "Done",
"接下来": "Next",
"{t}前更新": "updated {t} ago",
"正在写…": "Writing…",
"更新": "Update",
"写报告": "Write report",
"现在": "Now",
"正在读它的对话，大约半分钟。": "Reading its conversation; about half a minute.",
"还没有报告。": "No report yet.",
"工作区本身": "the workspace itself",
"{n} 份 · 会话有新进展时自动更新，最多半小时一次": "{n} · updated when a session moves on, at most every half hour",
"还没有会话": "No sessions yet",
"这个会话已经不在了": "This session is gone",
"由 {n} 启动": "started by {n}",
"写给它": "Write to it",
"总结于 {t}前": "summarized {t} ago",
"现在在做": "Doing now",
"它最后说的话": "Its last words",
"它启动的子 agent": "Sub-agents it started",
"停止": "Stop",
"{n} 条": "{n}",
"还没有记下决定。会话里拍板的事会自动记在这里。": "No decisions noted yet. What is settled in the session is recorded here automatically.",
"在哪里": "Where",
"启动者": "Started by",
"启动方式": "Started via",
"工作项": "Work items",
"组": "Group",
"窗格": "Pane",
"目录": "Folder",
"会话 ID": "Session ID",
"命令行": "Command line",
"名字": "Name",
"Claude 会话的名字由它自己定：在那个会话里输入 {c}，这里、amail 和窗格标题会跟着变。": "A Claude session names itself: type {c} in that session, and the name changes here, in amail and in the pane title.",
"新名字": "new-name",
"新名字（字母、数字、_ . -）": "New name (letters, digits, _ . -)",
"改名": "Rename",
"对 {n} 说……  ⌘/Ctrl+Enter 发送": "Say to {n}…  ⌘/Ctrl+Enter to send",
"帮我起草": "Draft for me",
"不等了：现在就打进它的终端": "Don’t wait: type it into its terminal now",
"现在就插进去": "Insert now",
"按它的目录": "by its folder",
"按它改的文件": "by the files it changes",
"它在工作区顶层": "it works at the workspace top",
"按它打开时的目录": "by the folder it was opened in",
"按启动它的会话": "by the session that started it",
"按它所在的组": "by its group",
"打开于": "Opened in",
"看不出": "can’t tell",
"{a}：{b}": "{a}: {b}",
"没有项目": "no project",
"改回自动判断": "Back to automatic",
"发到它的终端": "Send to its terminal",
"它空着：像你在它终端里敲一样，马上送到。": "It is idle: sent at once, as if you typed in its terminal.",
"等它这一轮做完再发": "Send when it finishes this turn",
"它正在做事：你的原话会在它这一轮做完时送到。急的话「现在就插进去」，它自己的命令行会接着处理。": "It is working: your words arrive when it finishes this turn. If it is urgent, use “Insert now” and its own command line handles it next.",
"放进它的信箱": "Put in its mailbox",
"它不在 Zellij 或 tmux 里：放进它的 amail 信箱，它下一步就会看到。": "It is not in Zellij or tmux: this goes into its amail mailbox and it sees it next.",
"先进终端处理": "Handle it in the terminal first",
"它停在一个授权或选择提示上，这时打进去的字会被当成对提示的回答：先进终端处理它。": "It is stopped at a permission or choice prompt, and typed text would answer that prompt: handle it in the terminal first.",
"已经退出了": "Exited",
"它已经退出了。": "It has exited.",
"没有这个项目": "No such project",
"比远端多 {a} 个提交、少 {b} 个": "{a} ahead of, {b} behind remote",
"比远端多 {n} 个提交": "{n} commits ahead of remote",
"工作区 {name}": "Workspace {name}",
"文件夹，不是 git 仓库": "Folder, not a git repository",
"现在没有会话在这个项目上。": "No sessions on this project now.",
"你指定的": "set by you",
"{n} 个 worktree · 一个工作项就是一个 worktree 和它的分支": "{n} worktrees · a work item is a worktree and its branch",
"这个项目是个文件夹，没有分支和 worktree。": "This project is a plain folder, with no branches or worktrees.",
"没有会话的 {n} 个工作项": "{n} work items with no session",
"{n} 条新消息": "{n} new posts",
"还没有人在这里说过话。发在这里的话，在这个项目上工作的会话都会收到。": "Nobody has posted here yet. Whatever is posted here reaches every session working on this project.",
"{n} 方在谈": "{n} taking part",
"{b} 被 {h} 锁着，{t}前锁上": "{b} is locked by {h}, {t} ago",
"：{n}": ": {n}",
"这个项目上的会话还没记下决定。": "Sessions on this project haven’t noted any decisions yet.",
"读取中……": "Loading…",
"发起讨论": "Start a discussion",
"结束了的": "Closed",
"收得到这里的会话": "Sessions that receive this",
"还没有。在这个项目上工作的会话下一轮开始时加入。": "None yet. Sessions working on this project join at the start of their next turn.",
"{a}/{b} 条": "{a}/{b} posts",
"结束讨论": "Close discussion",
"这场讨论还没有人发言。": "Nobody has spoken in this discussion yet.",
"还没有人在这里说过话。<br>发在这里的话，收得到这里的会话下一轮开始时都会看到；写 @名字 叫某个会话马上来看，@all 叫所有人。": "Nobody has posted here yet.<br>Sessions that receive this see what you post at the start of their next turn; write @name to call a session right now, @all to call everyone.",
"这场讨论已经结束了": "This discussion has ended",
"在「{n}」里说……  参加的会话马上会看到": "Say something in “{n}”…  the sessions taking part see it at once",
"写到工作区的讨论区……  Enter 发送，@名字 叫某个会话": "Write to the workspace channel…  Enter to send, @name to call a session",
"写到项目的讨论区……  Enter 发送，@名字 叫某个会话": "Write to the project channel…  Enter to send, @name to call a session",
"叫：": "Call:",
"发起": "Started",
"题目，比如：辩论——留言板要不要按话题分": "Topic, for example: debate — should the channel be split by topic",
"请谁来（Claude、Codex 都可以，不在这个项目上的也行）": "Who to invite (Claude or Codex; ones not on this project are fine)",
"现在没有在跑的会话": "No running sessions now",
"开场：要讨论什么、各自的角色（比如谁是正方、谁是反方）、要得出什么": "Opening: what to discuss, each one’s role (for example who argues for, who against), what to conclude",
"最多": "At most",
"条后自动结束 · 请来的会话马上会被叫来": "posts, then it ends by itself · invited sessions are called at once",
"取消": "Cancel",
"这个工作区里所有的会话都收得到这里的消息": "Every session in this workspace receives what is posted here",
"项目 {n} 的讨论区：在这个项目上工作的会话都收得到": "Channel of project {n}: every session working on it receives it",
"：": ": ",
"还没有人说过话": "Nobody has posted yet",
"{n} 场讨论": "{n} discussions",
"{name} 工作区": "{name} workspace",
"还没有工作区": "No workspaces yet",
"读取对话……": "Loading the conversation…",
"读不到它的对话记录。": "Can’t read its conversation.",
"重新连接": "Reconnect",
"进不去": "Can’t enter",
"这个组已经不在了。": "This group is gone.",
"这个会话不在 Zellij 或 tmux 里。": "This session is not in Zellij or tmux.",
"终端组件没加载出来": "The terminal component did not load",
"刷新页面再试一次。": "Reload the page and try again.",
"连接断开了": "Disconnected",
"它的会话还在，只是这个网页终端断了。": "Its session is still there; only this web terminal dropped.",
"已复制到剪贴板": "Copied to the clipboard",
"浏览器没让网页直接写剪贴板": "The browser kept the page from writing to the clipboard",
"复制": "Copy",
"浏览器不让复制": "The browser does not allow copying",
"没有接上，免得 Zellij 崩掉": "Not connected, to keep Zellij from crashing",
"这个 Zellij 已经开着 {held} 个文件，上限 {limit}。网页终端是它的又一个客户端，要再开约 {need} 个；超过上限 Zellij 会崩掉，里面的会话全部结束。先关掉一个连着它的终端再试；要多连几个，调高上限后重启 Zellij（见 README）。": "This Zellij already has {held} files open, with a limit of {limit}. A web terminal is one more client and needs about {need} more; past the limit Zellij crashes and every session in it ends. Close a terminal attached to it and try again; to attach more, raise the limit and restart Zellij (see the README).",
"和它有关的消息": "Messages about it",
"还没有。": "None yet.",
"助手在看 {p} 组里各个会话在做什么……": "The assistant is looking at what the sessions in group {p} are doing…",
"交给它": "Give it",
"新建并交给它": "Create it and give it the task",
"{g} 组里先空下来的会话": "First free session in group {g}",
"任何一个先空下来的会话": "Any session that is free first",
"还没有排队的事。": "Nothing queued yet.",
"{g} 组里先空下来的": "first free in group {g}",
"任何一个先空下来的": "any that is free first",
"发给 {n}": "Send to {n}",
"不发了": "Don’t send",
"不等了，现在就发": "Don’t wait: send now",
"现在就发": "Send now",
"重新排上": "Queue again",
"删除": "Delete",
"{t}前写的": "written {t} ago",
"<新组名>": "<new-group>",
"在一个组（Zellij 或 tmux 会话）里开一个新标签页或窗口，把 agent 跑起来。之后在这里和在终端里都能管理它。": "Opens a new tab or window in a group (a Zellij or tmux session) and starts the agent. You can manage it from here or from the terminal afterwards.",
"开什么": "What to start",
"对话与长任务": "Chat and long tasks",
"终端里的编码": "Coding in the terminal",
"组里的一个 shell": "A shell in the group",
"有终端连着": "terminal attached",
"后台": "background",
"新组": "New group",
"新建一个 {m} 会话": "Creates a new {m} session",
"Zellij 或 tmux": "Zellij or tmux",
"新组名": "New group name",
"比如 release、envhub、review": "For example release, envhub, review",
"用": "Use",
"浏览": "Browse",
"可选：会话、amail 和窗格标题都用这个名字": "Optional: used as the session, amail and pane title name",
"初始任务": "First task",
"可选：开起来就交给它的第一件事": "Optional: the first thing to give it when it starts",
"等同于": "Same as",
"建好后打开它": "Open it when created",
"新建": "Create",
"筛选": "Filter",
"这里没有子目录": "No subfolders here",
"还有 {n} 个没列出，用筛选找": "{n} more not listed; use the filter",
"选这个目录": "Choose this folder",
"先选一个组，或给新组起个名字": "Pick a group first, or name a new one",
"现在：{m}": "Now: {m}",
"运行在": "Runs on",
"模型": "Model",
"留空用它自己的默认模型": "Leave empty for its own default model",
"模型名": "Model name",
"接口地址": "API address",
"只存在本机（权限 600）": "Stored on this machine only (mode 600)",
"测试": "Test",
"保存并使用": "Save and use",
"可以用本机装的任何 agent 运行时（Claude Code、Codex、pi，用它们自己的登录），也可以接一个 API。保存后马上生效。": "Use any agent runtime installed on this machine (Claude Code, Codex, pi, with their own sign-in), or connect an API. Takes effect when saved.",
"助手 agent": "Assistant agent",
"替你看排队的事还要不要做、发给谁；帮你起草回复": "Checks whether queued items are still wanted and who gets them; drafts replies for you",
"总结模型": "Summary model",
"给每个会话起任务名、写进展、判断要不要你处理、记下决定（用小而快的模型就好）": "Names each session’s task, writes its progress, judges whether it needs you, notes decisions (a small, fast model is enough)",
"最近一次总结出错：{m}": "The last summary failed: {m}",
"页面用的语言。": "The language of the page.",
"这台机器上所有 Claude Code、Codex 会话的入口和状态。": "The way in to every Claude Code and Codex session on this machine, and how each stands.",
"版本": "Version",
"地址": "Address",
"运行自": "Running since",
"程序": "Program",
"源码": "Source",
"组名": "group",
"助手": "Assistant",
"清空这段对话": "Clear this conversation",
"清空": "Clear",
"收起（⌘/Ctrl+J）": "Fold (⌘/Ctrl+J)",
"收起": "Fold",
"问各个会话的事：谁在等我、哪个在做什么、定过什么……  Enter 发送": "Ask about the sessions: who is waiting for me, who is doing what, what was decided…  Enter to send",
"在翻各个会话……": "Looking through the sessions…",
"问我各个会话的事：我看得到每个会话在做什么、到哪了、定过什么、谁在等你，也能帮你找到它。": "Ask me about the sessions: I can see what each is doing, how far it got, what was decided and who is waiting for you, and I can help you find it.",
"现在谁在等我？各要我做什么": "Who is waiting for me now, and what do they need?",
"哪个会话在改登录页？": "Which session is working on the sign-in page?",
"今天定了哪些事？": "What was decided today?",
"有哪些 MR 已经提了还没合？": "Which MRs are open and not merged yet?",
"没答上来": "No answer",
"OpenAI 兼容": "OpenAI-compatible",
"开启后，写字的地方会多一个麦克风：点一下开始说，再点一下停，转出来的文字放到光标处。录音只转给你选的服务。": "When on, text fields get a microphone: click to start talking, click again to stop, and the text goes at the cursor. The recording goes only to the service you choose.",
"现在用的：": "In use: ",
"还没填 key": "no key yet",
"关着": "off",
"开启语音输入": "Turn on voice input",
"这个页面可以用麦克风。": "This page can use the microphone.",
"这个地址不是 https，浏览器不让网页用麦克风：本机用 http://127.0.0.1:7788，或给 tailnet 开 https。": "This address is not https, so the browser won’t let the page use the microphone: use http://127.0.0.1:7788 on this machine, or turn on https for the tailnet.",
"接入方式": "Connection",
"服务": "Service",
"https://api.openai.com/v1（也可以是 Groq、本机 omlx 等兼容的，如 http://localhost:8000/v1）": "https://api.openai.com/v1 (or a compatible one such as Groq, or omlx on this machine: http://localhost:8000/v1)",
"key 只存在本机（权限 600）；自己的服务没设 key 就空着": "the key stays on this machine (mode 600); leave it empty for a server of your own that has none",
"已换上 {m}，再点测试": "{m} is in: test again",
"{p} 的 key，只存在本机（权限 600）": "{p} key, stays on this machine (mode 600)",
"自动（中英混说）": "Auto (mixed Chinese and English)",
"语音输入（{l}）：点一下开始，再点一下停": "Voice input ({l}): click to start, click again to stop",
"这个地址不是 https，浏览器不让网页用麦克风：本机用 http://127.0.0.1:7788，或给 tailnet 开 https": "This address is not https, so the browser won’t let the page use the microphone: use http://127.0.0.1:7788 on this machine, or turn on https for the tailnet",
"拿不到麦克风：{m}": "Can’t get the microphone: {m}",
"{v} 转好了": "{v} transcribed it",
"没听清": "Didn’t catch that",
"每个浏览器第一次打开都要登录令牌：在这台机器的终端里运行 {a}；{b} 换一个，所有浏览器都会退出。": "Every browser needs the sign-in token on first open: run {a} in a terminal on this machine; {b} makes a new one and signs every browser out.",
"本机": "This machine",
"Tailnet 地址只放行你自己账号下的设备。": "The Tailnet address lets in only devices on your own account.",
"已登录的浏览器": "Signed-in browsers",
"这个浏览器": "This browser",
"登录于 {t}": "signed in {t}",
"退出登录": "Sign out",
"移出": "Remove",
"结束这场讨论？之后就不能再往里发言了。": "Close this discussion? Nobody can post in it afterwards.",
"删掉这件排队的事？": "Delete this queued item?",
"起草中…": "Drafting…",
"没连上服务": "Can’t reach the service",
"保存中……": "Saving…",
"测试中：送一秒静音过去……": "Testing: sending a second of silence…",
"停止这个子 agent？它和它启动的进程都会被结束。": "Stop this sub-agent? It and the processes it started will be ended.",
"释放这把推送锁？在等它的会话会收到通知。": "Release this push lock? Sessions waiting for it will be told.",
"测试中……": "Testing…",
"ssh 登录的终端": "Terminal over ssh",
"screen 会话": "screen session",
"VS Code 的终端": "VS Code terminal",
"Cursor 编辑器的终端": "Cursor editor terminal",
"Codex 桌面应用": "Codex desktop app",
"cron 定时任务": "cron job",
"后台服务（systemd）": "Background service (systemd)",
"后台服务（launchd）": "Background service (launchd)",
"来源不明": "Unknown origin",
"终端窗口（{n}）": "Terminal window ({n})",
"GNOME 终端": "GNOME Terminal",
"Xfce 终端": "Xfce Terminal",
"MATE 终端": "MATE Terminal"
});
let LANG = 'zh';
// Every request to the deck says the page's language, so that what the deck words itself (what a prompt asks for, why
// something was refused) comes back in it. Before, only some requests said it, and the rest were answered in Chinese
// on an English page. A request that names a language itself keeps it, however it writes the header's name, and its
// headers may come as a table, a list of pairs or a `Headers`.
{
  const ask = window.fetch.bind(window);
  window.fetch = (what, how) => {
    if (typeof what !== 'string' || !what.startsWith('/api/')) return ask(what, how);
    const head = new Headers((how && how.headers) || undefined);
    if (!head.has('X-Lang')) head.set('X-Lang', LANG);
    return ask(what, { ...how, headers: head });
  };
}
const tt = (zh, en) => (LANG === 'en' ? en : zh);  // (a label whose English differs by where it stands)
// (a Codex window that shows a conversation while its hooks have said nothing to this deck: what the page then cannot know, and why when the deck can tell)
const silentText = s => (s.silent && s.silent.why === 'elsewhere'
  ? tt(`这个 Codex 窗口没有向这里报到：Codex 的后台服务是在另一套环境里启动的，它把会话记到了 ${s.silent.home}。对话和终端照常可用，但它停下来问你、有新消息时，这里不知道。在普通终端里运行 codex app-server daemon restart 可以修好（正在运行的 Codex 会话会被打断）。`,
       `This Codex window has not reported here: Codex’s background service was started in another environment and notes its sessions in ${s.silent.home}. The conversation and the terminal work as usual, but this page is not told when the window stops to ask you or has mail. Running codex app-server daemon restart in a plain terminal puts it right (Codex sessions at work are interrupted).`)
  : tt('这个 Codex 窗口没有向这里报到，所以这里只按它的对话文件显示：它停下来问你、有新消息时，这里不知道。在这个窗口里输入 /hooks，看看 amail 的 hook 是否需要信任。',
       'This Codex window has not reported here, so the page goes by its conversation file alone: it is not told when the window stops to ask you or has mail. Type /hooks in the window to see whether amail’s hooks need to be trusted.'));
// (English counts one thing in the singular: an entry "KEY|1" is what the page says when n is 1)
const t = (s, v) => { let x = LANG !== 'en' ? s : v && +v.n === 1 && EN[s + '|1'] !== undefined ? EN[s + '|1'] : EN[s] !== undefined ? EN[s] : s; for (const k in v || {}) x = x.split('{' + k + '}').join(v[k]); return x.replace('刚刚前', '刚刚').replace('just now ago', 'just now'); };
// Pictures in a conversation: those the person sent, and those a step showed the agent (a screenshot, a picture it
// read). Each is small where it stands and opens large on a click. Its address carries its digest, so the browser
// keeps it; one whose file is gone says so.
function picsHtml(kid, it) {
  if (!kid || !it.pics || !it.pics.length || it.n == null) return '';
  return `<span class="pics">${it.pics.map((p, i) => {
    const src = `/api/pic?kept=${encodeURIComponent(kid)}&amp;seg=${+it.seg}&amp;n=${+it.n}&amp;i=${i}&amp;h=${encodeURIComponent(p.h || '')}`, f = p.w && p.ht ? Math.min(1, 280 / p.w, 168 / p.ht) : 0;
    return `<a class="pic${f ? '' : ' free'}" href="${src}" target="_blank" rel="noopener" data-pic data-gone="${tt('这张图片已经不在了', 'This picture is no longer there')}" title="${tt('点开看大图', 'Open it large')}"><img src="${src}" loading="lazy" decoding="async" alt="${tt('图片', 'Picture')}"${f ? ` width="${Math.max(1, Math.round(p.w * f))}" height="${Math.max(1, Math.round(p.ht * f))}"` : ''}></a>`;
  }).join('')}</span>`;
}
const picsCount = items => items.reduce((a, x) => a + (x.pics ? x.pics.length : 0), 0);
function picClose() { const d = document.getElementById('picBig'); if (d) d.remove(); return !!d; }
// (one picture large, over the page; the arrows go to the one before and after it in the conversation)
function picOpen(a) {
  picClose();
  const all = [...(a.closest('#shv, .fl-vb') || document.getElementById('convo') || document).querySelectorAll('a.pic:not(.gone)')], at = all.indexOf(a), d = document.createElement('div');
  d.id = 'picBig'; d.className = 'picbig'; d.setAttribute('role', 'dialog'); d.setAttribute('aria-modal', 'true'); d.setAttribute('aria-label', tt('图片', 'Picture'));
  const show = i => {
    d.dataset.at = i;
    d.innerHTML = `<img src="${esc(all[i].getAttribute('href'))}" alt="${tt('图片', 'Picture')}"><div class="picbar">${all.length > 1 ? `<button class="btn" data-pic-go="-1"${i ? '' : ' disabled'} aria-label="${tt('上一张', 'The one before')}">‹</button><span>${i + 1} / ${all.length}</span><button class="btn" data-pic-go="1"${i < all.length - 1 ? '' : ' disabled'} aria-label="${tt('下一张', 'The next one')}">›</button>` : ''}${/^data:/i.test(all[i].getAttribute('href')) ? '' : `<a class="btn" href="${esc(all[i].getAttribute('href'))}" target="_blank" rel="noopener">${tt('在新标签页打开', 'Open in a new tab')}</a>`}<button class="btn" data-pic-x>${tt('关闭', 'Close')}</button></div>`;
  };
  d.go = by => { const i = +d.dataset.at + by; if (i >= 0 && i < all.length) show(i); };
  if (at < 0) return;
  show(at);
  document.body.appendChild(d);
}
document.addEventListener('click', e => {
  const big = e.target.closest && e.target.closest('#picBig');
  if (big) {
    const go = e.target.closest('[data-pic-go]');
    if (go) { big.go(+go.dataset.picGo); e.stopPropagation(); return; }
    if (!e.target.closest('a')) { picClose(); e.preventDefault(); }
    e.stopPropagation();
    return;
  }
  const a = e.target.closest && e.target.closest('a[data-pic]');
  if (!a || e.metaKey || e.ctrlKey || e.shiftKey || e.button) return;  // (with a modifier it opens in a tab of its own, as a link does)
  e.preventDefault(); e.stopPropagation();
  if (!a.classList.contains('gone')) picOpen(a);
}, true);
document.addEventListener('keydown', e => {
  const big = document.getElementById('picBig');
  if (!big) return;
  if (e.key === 'Escape') picClose(); else if (e.key === 'ArrowLeft') big.go(-1); else if (e.key === 'ArrowRight') big.go(1); else return;
  e.preventDefault(); e.stopImmediatePropagation();
}, true);
document.addEventListener('error', e => { const a = e.target && e.target.tagName === 'IMG' && e.target.closest('a.pic'); if (a) a.classList.add('gone'); }, true);
const agoT = t0 => { const a = ago(t0); return a === t('刚刚') ? a : t('{t}前', { t: a }); };
// how a session outside Zellij and tmux was started: the deck writes it in Chinese, the page puts it in its own language
const originT = o => { if (LANG !== 'en' || !o) return o; const m = o.match(/^终端窗口（(.*)）$/) || o.match(/^由 (.*) 启动$/); const r = m ? t(o.startsWith('由') ? '由 {n} 启动' : '终端窗口（{n}）', { n: t(m[1]) }) : t(o); return r.charAt(0).toUpperCase() + r.slice(1); };
const mlabel = s => (LANG === 'en' ? String(s || '').replace('OpenAI 兼容接口', 'OpenAI-compatible API').replace('默认模型', 'default model') : String(s || ''));

Object.assign(EN, {  // (the phone's page)
  '概要': 'Overview',
"手机 App": "Phone app",
"Sturnus 的 iPhone App 能同时连几台机器，把它们的会话放在一个列表里。用手机的相机扫下面的码，或者在 App 里点 + 输入地址和配对码。": "The Sturnus iPhone app connects to several machines at once and lists their sessions together. Scan the code below with the phone’s camera, or tap + in the app and type the address and pairing code.",
"连一台手机": "Pair a phone",
"配对于 {t}": "Paired {t}",
"最近用过 {t}": "last used {t}",
"地址": "Address",
"配对码": "Pairing code",
"换一个码": "New code",
"这个码过期了。": "This code has expired.",
"再生成一个": "Make another",
"{m} 分 {s} 秒内有效，只能用一次。配好后会出现在下面。": "Good for {m} min {s} s, once. The phone shows up below when it is paired.",
"{n} 个工作区": "{n} workspaces",
"不折行": "No wrap",
"折行": "Wrap",
"停在一个提示上": "Stopped at a prompt",
"只看：它窗格现在的样子，每两秒刷新，不会把电脑上的布局缩小": "Look only: its pane as it is now, refreshed every two seconds; the desktop’s layout keeps its size",
"在做的事": "Under way",
"它不在 Zellij 或 tmux 里：会放进它的信箱": "It is in no Zellij or tmux pane: this goes to its mailbox",
"它停在一个提示上：先回答上面的提示": "It is stopped at a prompt: answer that first",
"它在做事：这句话会在它这一轮做完时送到": "It is working: this arrives when its turn ends",
"它已经退出了": "It has exited",
"对 {n} 说……": "Say to {n}…",
"接管后可以在这里打字，但电脑上这个 Zellij 会话的布局会缩小到手机的大小，直到你离开这一页。接管吗？": "Taking over lets you type here, but the Zellij session’s layout on the computer shrinks to the phone’s size until you leave this page. Take over?",
"接管终端": "Take over",
"接管终端（电脑上的布局会缩小）": "Take over the terminal (the computer’s layout shrinks)",
"搜索": "Search",
"更多": "More",
"没做完的任务": "Open tasks",
"现在没有会话在工作。": "No session is working now.",
"看它的终端": "See its terminal",
"空闲的会话": "Idle sessions",
"读不到它的窗格": "Its pane could not be read",
"已回答，等它接着做": "Answered; waiting for it to go on",
});
function applyLang() {
  const v = store.get('deck.lang', 'auto');
  LANG = v === 'auto' ? (/^zh/i.test(navigator.language || 'zh') ? 'zh' : 'en') : v === 'en' ? 'en' : 'zh';
  document.documentElement.lang = LANG === 'en' ? 'en' : 'zh-CN';
  for (const [sel, attr, k] of [['[data-i18n]', null, 'zhText'], ['[data-i18n-title]', 'title', 'zhTitle'], ['[data-i18n-ph]', 'placeholder', 'zhPh'], ['[data-i18n-label]', 'aria-label', 'zhLabel']]) {
    document.querySelectorAll(sel).forEach(e => {
      if (e.dataset[k] === undefined) e.dataset[k] = attr ? e.getAttribute(attr) || '' : e.textContent;
      if (attr) e.setAttribute(attr, t(e.dataset[k])); else e.textContent = t(e.dataset[k]);
    });
  }
}

// ---------- theme ----------
function applyTheme() {
  const th = store.get('deck.theme', 'auto');
  document.documentElement.dataset.theme = th === 'auto' ? (matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light') : th;
  $('#themeBtn').innerHTML = I[th === 'auto' ? 'auto' : th === 'dark' ? 'moon' : 'sun'];
  $('#themeBtn').title = { auto: t('主题：跟随系统'), light: t('主题：浅色'), dark: t('主题：深色') }[th];
}
matchMedia('(prefers-color-scheme: dark)').addEventListener('change', applyTheme);

// ---------- data ----------
// (asked for every two seconds. The page names the mark of the state it has: one that is not changed comes back as that
// word and no more, and what the page has stays. It is drawn all the same: what tells the time moves on)
let stateMark = '', loadingState = null, queuedState = null, oldTold = false;
// Polls and successful actions share one request. Refresh once more if something
// changed while that request was running, even if it returned 304.
function load() {
  if (loadingState) {
    if (!queuedState) queuedState = loadingState.then(() => { queuedState = null; return load(); });
    return queuedState;
  }
  return loadingState = readState().finally(() => { loadingState = null; });
}
// (how many things the person did are on their way to the deck: P is one more, until it is answered)
let posting = 0;
const posted = p => { posting++; return p.finally(() => { posting--; }); };
async function readState() {
  const request = new AbortController(), timer = setTimeout(() => request.abort(), 10000);
  try {
    const r = await fetch('/api/state', { cache: 'no-store', signal: request.signal, headers: stateMark ? { 'If-None-Match': stateMark } : {} });
    if (r.status === 401) return location.reload();
    // (another tab of this browser signed in anew: as whom, and whether for this time only, is the page's to begin with)
    const as = r.headers.get('X-In') || '';
    if (as && signedAs && as !== signedAs) return location.reload();
    signedAs = as || signedAs;
    // (made "this time only" in another tab: this one would go on keeping things)
    if (!BRIEF && r.headers.get('X-Brief') === '1' && ckAnew()) return;
    if (r.status !== 304) {
      if (r.status === 421) elsewhere(await r.json());
      if (r.status !== 200) throw new Error(r.status);
      const j = await r.json();
      lastOk = Date.now();
      // (the deck was upgraded: this page too, once nothing was typed for a moment, and what was sent has an answer: words
      // that did not get there are back in their place by then, and those that did are gone from it)
      if (loaded && j.version !== loaded) {
        // (nothing of a page here for one time outlives it: words not sent are not lost to an upgrade)
        if (BRIEF && !oldTold && unsent()) { oldTold = true; toast(tt('Sturnus 更新了。这里还有没发出的内容：发出或删掉之后，页面会自己刷新', 'Sturnus was upgraded. Something here is not sent yet: once it is sent or taken out, the page reloads by itself')); }
        return posting || Date.now() - typedAt < 5000 || (BRIEF && unsent()) ? conn() : location.reload();
      }
      S = j; loaded = j.version; stateMark = r.headers.get('ETag') || '';
    }
    onceRun = r.headers.get('X-Run') || '';
    lastOk = Date.now();
    render();
    heldTry();
  } catch {} finally { clearTimeout(timer); }
  conn();
}
// (this address is no longer served, only leads to the https one: Web::moved. The page goes there by itself, but not once
// anything was typed in it: what is not sent or saved is kept by address at best, and would not be there)
let movedTo = '';
function elsewhere(j) {
  if (!j || !j.https) return;
  if (!posting && !typedAt && !unsent()) return location.reload();
  if (!movedTo) toast(tt(`这个地址已停用，请改用 ${j.https}。没发出或没保存的内容先复制走，再刷新这个页面`, `This address is off: use ${j.https}. Copy what you have not sent or saved, then reload this page`), false);
  movedTo = j.https;
}
function conn() {
  const off = Date.now() - lastOk > 6000;
  $('#conn').classList.toggle('off', off);
  $('#conn span').textContent = off ? (movedTo ? tt('地址已停用', 'Address off') : t('连接中断，重试中')) : t('实时');
  if (movedTo) $('#conn').title = movedTo;
}
// (a line that was cut: whether what was sent got there is not known here. It goes again by itself for half a minute, under
// the same id, and the deck does it once: web/once.rs. The id is of the run of the service that answered last.
// Two that may change the same thing go in the order they were pressed in: while one is being sent again, the next waits for
// it, and the one after that for both. One sent again after such a later one had gone is only asked about (`look`) and not
// done late, as an old choice would stand over the new one; the deck's answer says so. `signedAs`: the mark of the sign-in
// this page is of, on the page itself where it is for this time only)
let onceRun = '', signedAs = document.documentElement.dataset.as || '';
const onceId = () => (onceRun ? `${onceRun}.${[...crypto.getRandomValues(new Uint8Array(16))].map(b => b.toString(16).padStart(2, '0')).join('')}` : '');
const ONCE_FOR = 30000;
const AGAIN_FOR = 120000;  // (as long as the answer to one sent again is waited for: the first may still be at it)
const LINE = [];  // (those not over, and those that went after one of them: `at`, the how manieth it went as; `held`, that the next is to wait for)
let lineAt = 0;
// (by path: what in an action names the thing it is about, where that is all it changes. One that is not here, or does not
// name it, may change what any other of its path does: they are in one another's way until somebody has looked)
const LINE_OF = { task: 'id', kept: 'id', say: 'id', type: 'id', draft: 'id', wake: 'id', report: 'id', stop: 'id', jump: 'id', rename: 'id', attribute: 'id', resume: 'id', handover: 'id', plan: 'id', move: 'id', matter: 'id', pack: 'id', apps: 'id', todo: 'id', tools: 'id', plugin: 'id',
  send: 'to', board_post: 'key', board_seen: 'key', topic_new: 'key', topic_close: 'key', unlock: 'key', mail_reply: 'mid', mail_read: 'mid', ask_done: 'ask', addon: 'addon' };
function lineOf(what, b) {
  const does = b.do || '', at = LINE_OF[what], named = at && does !== 'auto' ? (Array.isArray(b.ids) ? b.ids : b[at] ? [b[at]] : []) : [];
  return {
    what, seen: does.startsWith('seen') || what === 'board_seen',
    free: /(^|_)add(_|$)/.test(does) || what === 'new' || !!b.look || !Object.keys(b).length,  // (one more of something, or only asked: in nobody's way)
    of: named.length ? [...named, ...(does === 'file_move' ? [b.to] : [])].map(String) : null,
    // (a task's fields are each for itself; but one that is done has nothing left to pick up: tasks.rs)
    sets: what === 'task' && does === 'set' ? Object.keys(b).flatMap(k => (k === 'do' || k === 'id' ? [] : k === 'status' ? ['status', 'next'] : [k])) : null,
  };
}
const lineMeet = (x, y) => x.what === y.what && !x.free && !y.free && x.seen === y.seen && ['of', 'sets'].every(k => !x[k] || !y[k] || x[k].some(v => y[k].includes(v)));
async function api(what, body, most) {  // (MOST: for how many seconds its answer is waited for, its turn included; as long as it takes, where that is not given)
  return posted((async () => {
    const b = body || {}, words = JSON.stringify(b), me = { ...lineOf(what, b), at: 0, held: null, over: false };
    let end = most ? within(most) : null, free = () => {};
    const late = () => new Error(me.at ? tt('sturnus 服务没有回应', 'the sturnus service did not answer') : tt('前一下还没有送到，这一下没有发出', 'the one before it has not got there yet, and this one was not sent'));
    const lost = () => new Error(tt('不知道这一下有没有送到，看一眼再决定要不要重来', 'whether this got there is not known: look before you do it again'));
    const until = (p, by) => (by ? Promise.race([p, new Promise((_, no) => { if (by.aborted) no(late()); else by.addEventListener('abort', () => no(late()), { once: true }); })]) : p);
    const hold = () => { if (!me.held) me.held = new Promise(ok => { free = ok; }); };  // (from now on the next waits for this one)
    const before = LINE.filter(x => x.held && !x.over && lineMeet(x, me)).map(x => x.held);
    LINE.push(me);
    try {
      // (one that hangs holds up the next no longer than its own answer is waited for)
      if (before.length) { hold(); await until(Promise.all(before), end || within(AGAIN_FOR / 1000)); }
      const id = onceId(), began = Date.now();
      me.at = ++lineAt;
      for (let n = 0; ; n++) {
        try {
          const r = await fetch('/api/' + what, { method: 'POST', headers: { 'Content-Type': 'application/json', 'X-Deck': '1', 'X-Lang': LANG, ...(id ? { 'X-Once': id } : {}), ...(n ? { 'X-Again': LINE.some(x => x.at > me.at && lineMeet(x, me)) ? 'look' : '1' } : {}) }, body: words, ...(end ? { signal: end } : {}) });
          if (r.status === 401) { location.reload(); return { ok: false }; }  // (signed out: the sign-in page)
          // (an error that is not the deck's own answer: said by what stands before it while it is down, or it broke off in the middle)
          if (r.status < 500 || (r.headers.get('Content-Type') || '').includes('json')) return await r.json();
        } catch (e) { if (end && end.aborted) throw most ? late() : lost(); if (e.name !== 'TypeError') throw e; }
        if (!id || Date.now() - began > ONCE_FOR) throw lost();
        hold();
        if (!end) end = within(AGAIN_FOR / 1000);
        await until(new Promise(ok => setTimeout(ok, Math.min(500 * 2 ** n, 4000))), end);
        if (Date.now() - began > ONCE_FOR + 5000) throw lost();  // (the computer slept meanwhile: it is not done now, out of the blue)
      }
    } finally {
      me.over = true; free();
      const first = Math.min(...LINE.filter(x => !x.over).map(x => x.at || Infinity));
      LINE.splice(0, LINE.length, ...LINE.filter(x => !x.over || x.at > first));
    }
  })());
}
// (signed out: nothing they wrote or saw is left in this browser for whoever comes next, in its other tabs either. The deck's
// answer tells the browser to clear what it kept too: web/answer.rs, `forgetting`. TOLD: by another tab, where it was done)
function signedOut(told) {
  if (!told) tabsTell({ out: true, as: signedAs });
  if (BRIEF) return briefShut();
  WORDS.clear(); heldOnce = null; wordsOver = true; forgetHere();
  location.replace('/');
}
async function post(what, body) {
  try { const j = await api(what, body); if (j.msg) toast(j.msg, j.ok); load(); return j; }
  catch (e) { toast(t('没连上 sturnus 服务：{m}', { m: e.message }), false); }
}
function toast(text, ok = true) {
  const el = document.createElement('div');
  el.className = 'toast' + (ok ? '' : ' bad');
  el.innerHTML = `<i>${ok ? '✓' : '!'}</i><span>${esc(text)}</span>`;
  $('#toasts').appendChild(el);
  setTimeout(() => { el.style.transition = 'opacity .3s'; el.style.opacity = 0; setTimeout(() => el.remove(), 300); }, ok ? 3200 : 6500);
}

// ---------- the phone: below 640 px, a page of its own (Columba, the iPhone app, opens Sturnus at this width) ----------
// One list for the home page (what needs you, what is under way, the rest folded), every other place in a menu, and a
// session page with its head and a reply line fixed and the middle scrolling. A desktop never sees any of it.
const PHONE = matchMedia('(max-width: 640px)');
const phone = () => PHONE.matches;
let phoneFull = null;  // (the session whose real terminal the phone took over; otherwise its terminal tab only looks)
function applyPhone() { document.documentElement.classList.toggle('phone', phone()); }
// (the address is read anew: a page the wide window has and the phone has not, or the other way, is not drawn from what the other made of it)
PHONE.addEventListener('change', () => { applyPhone(); buildAnew(); });
// what the phone interface says waits on the person: a prompt's own answers come from there, the same ones Columba offers
const PI = { at: 0, items: [], busy: false, answered: {} };  // (answered: session id → when, until the deck has seen the answer)
function phoneInbox() {
  if (PI.busy || Date.now() - PI.at < 2500) return;
  if (!S.sessions.some(s => s.prompting || asking(s))) { if (PI.items.length) { PI.items = []; delete sig.phneed; delete sig.phprompt; } return; }
  PI.busy = true;
  fetch('/api/phone/inbox', { cache: 'no-store', headers: { 'X-Lang': LANG } }).then(r => r.json()).then(j => {
    PI.items = j.items || []; PI.at = Date.now(); PI.busy = false; delete sig.phneed; delete sig.phprompt; render();
  }).catch(() => { PI.busy = false; PI.at = Date.now(); });
}
const promptItem = s => PI.items.find(i => (i.open_url || '').endsWith('/s/' + encodeURIComponent(s.id)) && !i.actions.some(a => a.text));
const justAnswered = s => Date.now() - (PI.answered[s.id] || 0) < 15000 && (s.prompting || asking(s));
async function phoneAnswer(id, choice, sid) {
  try {
    const j = await api('phone/actions/' + encodeURIComponent(id), { choice });
    toast(j.msg || '', !!j.ok);
    if (j.ok && sid) PI.answered[sid] = Date.now();
  } catch (e) { toast(t('没连上 sturnus 服务：{m}', { m: e.message }), false); }
  PI.items = PI.items.filter(i => i.id !== id); PI.at = 0; delete sig.phneed; delete sig.phprompt; load();
}
const phActs = (it, s) => justAnswered(s) ? `<span class="ph-done">${I.check}${t('已回答，等它接着做')}</span>` : it.actions.filter(a => !a.text).map(a => `<button class="btn${a.style === 'primary' ? ' primary' : a.style === 'danger' ? ' danger' : ''}" data-pa="${esc(it.id)}" data-pc="${esc(a.id)}" data-ps="${esc(s.id)}">${esc(a.label)}</button>`).join('');

// (what a session is on: its project, else the name it is written to by)
const phOn = s => ((kOf(s.kept) || {}).matter || {}).title || (projOf(s.project) || {}).name || s.name;
function renderPhoneHome() {
  drawTodoProjects((S.workspaces || []).flatMap(w => w.projects.filter(k => S.sessions.some(s => s.project === k))));
  phoneInbox();
  const need = S.sessions.map(s => [s, attention(s)]).filter(([, a]) => a).sort((a, b) => ['decide', 'blocked', 'review'].indexOf(a[1]) - ['decide', 'blocked', 'review'].indexOf(b[1]) || (b[0].at || 0) - (a[0].at || 0));
  const mails = S.inbox || [], locks = S.lock_issues || [];
  const typing = document.activeElement && document.activeElement.closest && document.activeElement.closest('#phNeed');
  if (!typing) draw('phneed', [need.map(([s, a]) => [s.id, a, standing(s)[0], s.title, s.summary, s.needs_you, (s.asks || []).length, s.waiting_for, s.workspace, justAnswered(s)]), mails.map(m => m.id), locks.map(l => [l.key, l.why]), PI.items.map(i => [i.id, i.actions.length]), tick()], () => {
    const n = need.length + mails.length + locks.length;
    $('#phNeed').innerHTML = `<div class="ph-h"><h2>${t('需要你')}</h2>${n ? `<span>${t('{n} 件', { n })}</span>` : ''}</div>${n ? '' : `<div class="calm">${I.check}${t('现在没有要你决定或验收的事，它们都在各自干活。')}</div>`}
      ${need.map(([s, a]) => { const [st] = standing(s), it = (s.prompting || asking(s)) && promptItem(s), w = wsOf(s.workspace), p = projOf(s.project);
        return `<div class="ph-card ${ATT[a][1]}"><div class="ph-top" data-go="${esc(s.id)}">${mark(s.kind, st === 'asking' ? 'asking' : ATT[a][1], 'sm')}<div class="ph-t"><b>${esc(titleOf(s))}</b><span>${esc(s.name)}${p ? ' · ' + esc(p.name) : w ? ' · ' + esc(w.name) : ''} · ${ago(s.since)}</span></div><span class="ph-pill ${ATT[a][1]}">${st === 'asking' ? t('等你确认') : t(ATT[a][0])}</span></div>
          ${it && it.body ? `<pre class="ph-cmd">${esc(it.body)}</pre>` : `<p class="ph-need">${esc(needOf(s) || s.summary || '')}</p>`}
          <div class="ph-acts">${it && it.actions.length ? phActs(it, s) : `<button class="btn" data-phreply="${esc(s.id)}">${I.reply}${t('回复')}</button><button class="btn dark" data-go="${esc(s.id)}">${t('打开')}</button>`}</div></div>`; }).join('')}
      ${mails.map(m => `<div class="ph-card mail"><div class="ph-top">${face(m.from)}<div class="ph-t"><b>${t('找你')}</b><span>${esc(m.from)} · ${clock(m.at)}</span></div></div><div class="ph-need md">${md(m.text)}</div>
        <form class="m-reply" data-mid="${esc(m.id)}" hidden><input class="field" id="mr-${esc(m.id)}" placeholder="${t('回复 {n}……', { n: esc(m.from) })}" autocomplete="off"><button class="btn primary" type="submit">${t('发送')}</button></form>
        <div class="ph-acts"><button class="btn" data-mreply="${esc(m.id)}">${I.reply}${t('回复')}</button><button class="btn" data-mread="${esc(m.id)}">${t('知道了')}</button></div></div>`).join('')}
      ${locks.map(l => `<div class="ph-card blocked"><div class="ph-top"><span class="mark sm lk">${I.lock}</span><div class="ph-t"><b>${t('推送锁')} · ${esc(l.branch)}</b><span>${esc(l.holder)} · ${t('{t}前锁上', { t: ago(l.since) })}</span></div></div><p class="ph-need">${esc(l.why)}</p><div class="ph-acts"><button class="btn" data-unlock="${esc(l.key)}">${t('释放')}</button></div></div>`).join('')}`;
  });
  const busy = roots(S.sessions).filter(s => live(s) && ['working', 'asking'].includes(standing(s)[0]));
  draw('phdoing', [busy.map(s => [s.id, standing(s)[0], s.title, s.summary, s.workspace]), LANG], () => {
    const groups = new Map();
    for (const s of busy) { const k = s.workspace || '~'; if (!groups.has(k)) groups.set(k, []); groups.get(k).push(s); }
    $('#phDoing').innerHTML = `<div class="ph-h"><h2>${t('在做的事')}</h2>${busy.length ? `<span>${t('{n} 件', { n: busy.length })}${groups.size > 1 ? ' · ' + t('{n} 个工作区', { n: groups.size }) : ''}</span>` : ''}</div>
      ${busy.length ? `<div class="ph-list">${[...groups.entries()].map(([k, ss]) => { const w = wsOf(k);
        return `<a class="ph-ws" href="${w ? `#/w/${encodeURIComponent(k)}` : '#/workspaces'}"><span class="wsdot" style="--t:${w ? wsColor(w) : '#888'}">${esc((w ? w.name : '·').slice(0, 1).toUpperCase())}</span>${esc(w ? w.name : t('不在工作区里'))}</a>${ss.map(s => { const [st, label] = standing(s);
          return `<a class="ph-row" href="#/s/${encodeURIComponent(s.id)}"><i class="dot ${st}"></i><span class="ph-t"><b>${esc(titleOf(s))}</b><span class="${st}">${esc(phOn(s))} · ${label}</span></span>${I.chev}</a>`; }).join('')}`; }).join('')}</div>` : `<div class="calm">${t('现在没有会话在工作。')}</div>`}`;
  });
  const idle = roots(S.sessions).filter(s => told(s) && standing(s)[0] === 'idle').sort((a, b) => (b.at || 0) - (a.at || 0));
  const open = (S.tasks || []).filter(x => taskOpen(x)).length, ws = S.workspaces || [], idleOpen = quietOpen.has('ph-idle');
  draw('phmore', [idle.map(s => [s.id, s.title, s.at && Math.floor(s.at / 60), stopLine(s)]), open, ws.length, idleOpen, LANG], () => {
    $('#phMore').innerHTML = `<div class="ph-list">
      <button class="ph-row" data-quiet="ph-idle"><span class="ph-t"><b>${t('空闲的会话')}</b></span><span class="n">${idle.length}</span>${chev(idleOpen)}</button>
      ${idleOpen ? idle.map(s => `<a class="ph-row sub" href="#/s/${encodeURIComponent(s.id)}"><i class="dot idle"></i><span class="ph-t"><b>${esc(titleOf(s))}</b><span>${esc(phOn(s))} · ${stopLine(s) ? esc(stopLine(s)) : ago(s.at)}</span></span>${I.chev}</a>`).join('') : ''}
      <a class="ph-row" href="#/tasks"><span class="ph-t"><b>${TASKX.thin ? t('任务') : t('没做完的任务')}</b></span>${TASKX.thin ? '' : `<span class="n">${open}</span>`}${I.chev}</a>
      <a class="ph-row" href="#/workspaces"><span class="ph-t"><b>${t('所有工作区')}</b></span><span class="n">${ws.length}</span>${I.chev}</a></div>`;
  });
}

function renderPhoneSession() {
  let s = S.sessions.find(x => x.id === route.id);
  if (s) lastSess = { s, at: Date.now() };
  else if (lastSess && lastSess.s.id === route.id && Date.now() - lastSess.at < 15000) s = lastSess.s;
  if (!s) {
    draw('phhead', ['missing', route.id], () => { $('#phHead').innerHTML = `<div class="ph-hrow"><a class="ph-back" href="#/">${I.back}${t('总览')}</a></div><div class="ph-id"><h1>${t('这个会话已经不在了')}</h1></div>`; $('#tabBody').innerHTML = ''; $('#phReply').hidden = true; });
    return;
  }
  phoneInbox();
  const k = FULL[s.kind] ? s.kind : 'codex', [st, label] = standing(s), w = wsOf(s.workspace), p = projOf(s.project);
  $('#crumbs').innerHTML = `${I.chev}<b>${esc(titleOf(s))}</b>`;
  const kept = kOf(s.kept), up = kept ? plUpOf(kept) : [[w ? `#/w/${encodeURIComponent(w.key)}` : '#/', w ? w.name : t('总览')]];  // (its workspace, and its project, each a step up: place.js)
  draw('phhead', [s.id, st, label, s.name, s.title, s.summary, sessTab, s.workspace, s.project, LANG, stopLine(s), up], () => {
    plStrip($('#phHead'), () => { $('#phHead').innerHTML = `<div class="ph-hrow">${plUp(up)}<span class="sp"></span>
        <button class="ph-more" type="button" data-phmore aria-label="${t('更多')}"><svg viewBox="0 0 20 20"><circle cx="4.5" cy="10" r="1.6"/><circle cx="10" cy="10" r="1.6"/><circle cx="15.5" cy="10" r="1.6"/></svg></button></div>
      <div class="ph-id ${k}">${mark(s.kind, st, 'lg')}<div class="ph-t"><h1>${esc(titleOf(s))}</h1><span>${esc(titleOf(s) === s.name && FULL[s.kind] || s.name)}${p && !(kept && kept.matter) ? ' · ' + esc(p.name) : ''} · <b class="${st}">${label}</b></span>${stopLine(s) ? `<span class="stop-line">${esc(stopLine(s))}</span>` : ''}</div></div>
      <nav class="ph-tabs">${[['overview', '概要'], ['chat', '对话'], ['report', '报告'], ['term', '终端']].map(([x, l]) => `<button data-tab-go="${x}" class="${sessTab === x ? 'on' : ''}">${t(l)}</button>`).join('')}</nav>`; });
  });
  const full = sessTab === 'term' && phoneFull === s.id;
  if (sessTab === 'overview') drawOverview(s, k);
  else if (sessTab === 'chat') drawChat(s, k);
  else if (sessTab === 'report') drawReport(s);
  else if (sessTab === 'sub') drawSub(s, k, route.sub);
  else if (sessTab === 'term') full ? drawTerm(s) : drawScreen(s);
  else drawMsgs(s);
  drawPhPrompt(s, full);
  drawPhReply(s, full);
}
// the prompt it is stopped at, with the answers a phone may give (the deck's phone interface decides which); else a way to look
function drawPhPrompt(s, full) {
  const at = !full && (s.prompting || asking(s)), it = at && promptItem(s);
  draw('phprompt', [s.id, at, it && [it.id, it.title, it.body, it.actions.map(a => a.id)], justAnswered(s), LANG], () => {
    const el = $('#phPrompt');
    el.hidden = !at;
    el.innerHTML = at ? `<div class="ph-pk">${esc(it ? it.title : t('停在一个提示上'))}</div>${it && it.body ? `<pre class="ph-cmd">${esc(it.body)}</pre>` : `<p class="ph-need">${esc(needOf(s))}</p>`}
      <div class="ph-acts">${it && it.actions.length ? phActs(it, s) : `<button class="btn dark" data-tab-go="term">${I.term}${t('看它的终端')}</button>`}</div>` : '';
  });
}
const PH_SAY = { type: '', queue: '它在做事：这句话会在它这一轮做完时送到', mail: '它不在 Zellij 或 tmux 里：会放进它的信箱', menu: '它停在一个提示上：先回答上面的提示', gone: '它已经退出了' };
function drawPhReply(s, full) {
  const how = sayHow(s), f = $('#phReply');
  f.hidden = full;
  wordsBind($('#phText'), wordsSess(s));
  draw('phreply', [s.id, how, S.voice && S.voice.on, LANG], () => {
    $('#phText').placeholder = t('对 {n} 说……', { n: s.name });
    $('#phText').disabled = $('#phSend').disabled = ['menu', 'gone'].includes(how);
    $('#phHint').hidden = how === 'type';
    $('#phHint').innerHTML = how === 'type' ? '' : `<span>${esc(t(PH_SAY[how]))}</span>${how === 'queue' ? `<button type="button" class="chip" data-phnow>${t('现在就插进去')}</button>` : ''}`;
    $('#phMic').innerHTML = micBtn('phText');
  });
}
WORDS_SHOW.phText = ta => { ta.style.height = ta.value ? 'auto' : ''; if (ta.value) ta.style.height = Math.min(120, ta.scrollHeight) + 'px'; };
async function phSay(now) {
  const s = S.sessions.find(x => x.id === route.id), ta = $('#phText');
  if (!s || !ta) return;
  const key = wordsSess(s), text = wordsOf(key).trim();
  if (!text) { ta.focus(); return; }
  const back = wordsOut(key, text), j = await post('say', { id: s.id, text, now });
  if (!j || !j.ok) return back();
  if (sessTab === 'chat') { chatTimer = 0; setTimeout(() => { chatTimer = 0; render(); }, 1500); }
}
// a pane as it looks now, read only: no client is attached, so the desktop's layout keeps its size and this is the agent's
// own pane, whatever tab the desktop shows. Taking the terminal over is a step of its own.
let scrTimer = 0, scrWrap = store.get('deck.scrWrap', true);
async function drawScreen(s) {
  if (sig.scrFor !== s.id) {
    sig.scrFor = s.id; scrTimer = 0;
    $('#tabBody').innerHTML = `<div class="ph-screen"><div class="ph-scr-bar"><span>${t('只看：它窗格现在的样子，每两秒刷新，不会把电脑上的布局缩小')}</span>
      <button class="btn" type="button" data-scrwrap>${scrWrap ? t('不折行') : t('折行')}</button><button class="btn dark" type="button" data-phfull ${s.loc ? '' : 'disabled'}>${I.term}${t('接管终端')}</button></div>
      <pre class="ansi${scrWrap ? ' wrap' : ''}" id="scr">${t('读取中……')}</pre></div>`;
  }
  if (!s.loc) { $('#scr').textContent = t('这个会话不在 Zellij 或 tmux 里。'); return; }
  if (scrTimer && Date.now() - scrTimer < 1800) return;
  scrTimer = Date.now();
  try {
    const j = await (await fetch('/api/screen?id=' + encodeURIComponent(s.id), { cache: 'no-store' })).json(), el = $('#scr');
    if (!el || sig.scrFor !== s.id) return;
    if (!j.ok) { el.textContent = j.msg || t('读不到它的窗格'); return; }
    draw('scr', [j.text], () => { el.innerHTML = ansiHtml(j.text.replace(/\s+$/, '')); });
  } catch {}
}
// a terminal's colours as HTML: SGR (16, 256 and true colours, bold, dim, italic, underline, inverse); other escapes dropped
const ANSI16 = ['#2b2b2f', '#e5534b', '#57ab5a', '#c69026', '#539bf5', '#b083f0', '#39c5cf', '#c5c5cf', '#6e6e78', '#ff7b72', '#7ee787', '#f2cc60', '#79c0ff', '#d2a8ff', '#56d4dd', '#f5f5f7'];
function ansiColor(p, i) {  // (p: the numbers after 38 or 48; returns [colour, how many numbers it took])
  if (p[i] === 5) { const n = p[i + 1] ?? 0; if (n < 16) return [ANSI16[n], 2]; if (n < 232) { const v = n - 16, c = x => (x ? 55 + x * 40 : 0); return [`rgb(${c(Math.floor(v / 36))},${c(Math.floor(v / 6) % 6)},${c(v % 6)})`, 2]; } const g = 8 + (n - 232) * 10; return [`rgb(${g},${g},${g})`, 2]; }
  if (p[i] === 2) return [`rgb(${p[i + 1] ?? 0},${p[i + 2] ?? 0},${p[i + 3] ?? 0})`, 4];
  return [null, 1];
}
function ansiHtml(src) {
  let st = {}, out = '', last = 0, m;
  const re = /\x1b\[([0-9;:]*)m|\x1b\[[0-9;?:]*[ -\/]*[@-~]|\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)|\x1b[@-_]|[\x00-\x08\x0b-\x1f\x7f]/g;
  const emit = text => {
    if (!text) return;
    let fg = st.fg, bg = st.bg; if (st.inv) [fg, bg] = [bg || '#0b0b0d', fg || '#e6e6ea'];
    const css = [fg && `color:${fg}`, bg && `background:${bg}`, st.b && 'font-weight:700', st.dim && 'opacity:.6', st.it && 'font-style:italic', st.u && 'text-decoration:underline'].filter(Boolean).join(';');
    out += css ? `<span style="${css}">${esc(text)}</span>` : esc(text);
  };
  while ((m = re.exec(src))) {
    emit(src.slice(last, m.index)); last = re.lastIndex;
    if (m[1] === undefined) continue;
    const p = m[1] === '' ? [0] : m[1].split(/[;:]/).map(x => +x || 0);
    for (let i = 0; i < p.length; i++) {
      const c = p[i];
      if (c === 0) st = {}; else if (c === 1) st.b = 1; else if (c === 2) st.dim = 1; else if (c === 3) st.it = 1; else if (c === 4) st.u = 1; else if (c === 7) st.inv = 1;
      else if (c === 22) st.b = st.dim = 0; else if (c === 23) st.it = 0; else if (c === 24) st.u = 0; else if (c === 27) st.inv = 0;
      else if (c >= 30 && c <= 37) st.fg = ANSI16[c - 30]; else if (c >= 90 && c <= 97) st.fg = ANSI16[c - 82]; else if (c === 39) st.fg = null;
      else if (c >= 40 && c <= 47) st.bg = ANSI16[c - 40]; else if (c >= 100 && c <= 107) st.bg = ANSI16[c - 92]; else if (c === 49) st.bg = null;
      else if (c === 38 || c === 48) { const [col, n] = ansiColor(p, i + 1); if (col) st[c === 38 ? 'fg' : 'bg'] = col; i += n; }
    }
  }
  emit(src.slice(last));
  return out;
}
// the menu: every place the desktop's rail and top bar hold
function openMenu(s) {
  closeOverlays();
  $('#phoneMenu').hidden = false;
  const row = (attrs, icon, label, n) => `<a class="pm-row" ${attrs}>${icon || ''}<span>${esc(label)}</span>${n ? `<span class="n">${n}</span>` : ''}</a>`;
  const th = store.get('deck.theme', 'auto'), ready = (S.queue || []).filter(i => i.status === 'ready').length;
  $('#menuBody').innerHTML = s ? `<div class="pm-h">${esc(titleOf(s))}</div>
      ${row('href="#/s/' + encodeURIComponent(s.id) + '/msgs"', I.mail, t('消息'))}
      ${s.loc ? row('data-pm="jump"', I.jump, tt('在本机终端里切过去', 'Switch to it in my terminal')) : ''}
      ${s.loc ? row('data-pm="full"', I.term, t('接管终端（电脑上的布局会缩小）')) : ''}`
    : `<div class="pm-top"><button class="btn" type="button" data-pm="search">${t('搜索')}</button><button class="btn primary" type="button" data-pm="new">${I.plus}${t('新建会话')}</button></div>
      ${row('href="#/desk"', I.spark || I.grid, tt('桌面', 'Desk'))}${row('href="#/"', I.grid, t('总览'))}${row('href="#/agents"', acctRing([]), 'Agent')}${kChips().map(c => row(`href="${c.href}"`, c.icon, c.name)).join('')}${row('href="#/tasks"', I.list, t('任务'))}${row('href="#/review"', KI.back, tt('简报', 'Briefings'))}${row('href="#/boards"', I.chat, t('讨论'))}${ready ? row('href="#/queue"', I.plus, t('排队'), ready) : ''}
      <div class="pm-h">${t('工作区')}</div>${railWs().map(w => row(`href="#/w/${encodeURIComponent(w.key)}"`, `<span class="wsdot" style="--t:${wsColor(w)}">${esc(w.name.slice(0, 1).toUpperCase())}</span>`, w.name, wsNeed(w))).join('')}${row('href="#/workspaces"', '', t('所有工作区'))}
      <div class="pm-h"></div>${row('data-pm="asst"', I.spark, t('助手'))}${row('data-pm="settings"', $('#settingsBtn').innerHTML, t('设置'))}
      <div class="pm-seg">${['auto', 'light', 'dark'].map(x => `<button type="button" data-pm-theme="${x}" class="${th === x ? 'on' : ''}">${t({ auto: '跟随系统', light: '浅色', dark: '深色' }[x])}</button>`).join('')}</div>
      <div class="pm-foot">${$('#status').innerHTML}</div>`;
}

// ---------- routes ----------
function parseRoute() {
  const h = location.hash.replace(/^#/, '');
  if (h === '/queue') return { name: 'queue' };
  if (h === '/talk') return { name: 'talk' };
  let mt = h.match(/^\/term\/([^/]+)(?:\/([^/]+))?$/);
  if (mt) return { name: 'gterm', group: decodeURIComponent(mt[1]), pane: mt[2] ? decodeURIComponent(mt[2]) : '' };
  if (h === '/reports') return { name: 'reports' };
  if (h === '/tasks' || h === '/tasks/agents') return { name: 'tasks' };  // (what the agents noted has its own address beside the person's list, crates/todo; without that part it is this page)
  if (h === '/boards') return { name: 'boards' };
  if (h === '/workspaces') return { name: 'workspaces' };
  mt = h.match(/^\/tasks\/([^/]+)$/);
  if (mt) return { name: 'tasks', scope: decodeURIComponent(mt[1]) };
  mt = h.match(/^\/boards\/([^/]+)$/);
  if (mt) return { name: 'boards', key: decodeURIComponent(mt[1]) };
  mt = h.match(/^\/w\/([^/]+)(?:\/(projects|works))?$/);
  if (mt) return { name: 'ws', key: decodeURIComponent(mt[1]), tab: mt[2] || 'dash' };
  mt = h.match(/^\/p\/([^/]+)(?:\/(overview|tasks|board|sessions))?$/);
  if (mt) return { name: 'project', key: decodeURIComponent(mt[1]), tab: mt[2] || 'overview' };
  mt = h.match(/^\/b\/([^/]+)$/);
  if (mt) return { name: 'board', key: decodeURIComponent(mt[1]) };
  const sub = h.match(/^\/s\/(.+?)\/sub\/([0-9a-f]{6,40})$/);
  if (sub) return { name: 'session', id: decodeURIComponent(sub[1]), tab: 'sub', sub: sub[2] };
  const m = h.match(/^\/s\/(.+?)(?:\/(overview|report|chat|term|msgs))?$/);
  return m ? { name: 'session', id: decodeURIComponent(m[1]), tab: m[2] || 'overview' } : { name: 'home' };
}
let routedAt = location.hash;  // (two quick changes send two events that both read the last address: handle each address once, or the page and its terminal are built twice)
window.addEventListener('hashchange', () => { if (location.hash === routedAt) return; routedAt = location.hash; route = parseRoute(); if (!(route.name === 'session' && route.tab === 'term') && route.name !== 'gterm') { closeTerm(); phoneFull = null; } for (const k in sig) delete sig[k]; build(); render(); });
// (the same page by another address, as the one that lasts: taken as read)
function readdress(to) { history.replaceState(null, '', to); routedAt = location.hash; }
const go = (id, tab) => { location.hash = `#/s/${encodeURIComponent(id)}${tab && tab !== 'overview' ? '/' + tab : ''}`; };

function build() {  // (the frame of a view; render() fills it)
  closeOverlays();
  const crumb = x => { $('#crumbs').innerHTML = x ? `${I.chev}<b>${esc(t(x))}</b>` : ''; };
  const todo = `<section class="todo-sec"><form class="q-new todo" id="todo" autocomplete="off"><textarea id="tText" data-words="q:" rows="2" placeholder="${t('有件事要做？写下来，选个项目，助手按各会话在做的事帮你挑交给谁，或者新开一个')}"></textarea>
        <div class="row"><label class="hint">${t('项目')}</label><select id="tProj"></select><span id="tMic"></span><span class="sp"></span><a class="btn" id="qlink" href="#/queue">${t('排队')}</a><button class="btn primary" type="submit">${I.spark}${t('交给谁')}</button></div></form><div id="tRec"></div></section>`;
  const wireTodo = () => {
    wordsFill($('#todo'));
    $('#todo').addEventListener('submit', e => { e.preventDefault(); todoAsk(); });
    $('#tText').addEventListener('keydown', e => { if ((e.metaKey || e.ctrlKey) && e.key === 'Enter') { e.preventDefault(); todoAsk(); } });
  };
  if (route.name === 'home' && phone()) {  // (a phone: one list, the rest in the menu)
    crumb('总览');
    $('#view').innerHTML = `<div class="page ph-home"><section id="phNeed"></section><section id="phDoing"></section><section id="phMore"></section>${todo}</div>`;
    wireTodo();
  } else if (route.name === 'session' && phone()) {  // (a phone: its head and a reply line fixed, the middle scrolling)
    sessTab = route.tab;
    $('#view').innerHTML = `<div class="ph-sess"><div class="ph-head" id="phHead"></div><div class="ph-scroll" id="sess"><div id="tabBody"></div></div>
      <div class="ph-prompt" id="phPrompt" hidden></div>
      <form class="ph-reply" id="phReply" autocomplete="off"><div class="ph-hint" id="phHint" hidden></div>
        <div class="ph-line"><textarea id="phText" rows="1"></textarea><span id="phMic"></span><button class="ph-send" id="phSend" type="submit" aria-label="${t('发送')}">${I.arrow}</button></div></form></div>`;
    const s = S && S.sessions.find(x => x.id === route.id);
    wordsBind($('#phText'), s ? wordsSess(s) : 's:' + (route.kept || route.id));
    $('#phReply').addEventListener('submit', e => { e.preventDefault(); phSay(false); });
  } else if (route.name === 'home') {  // (all workspaces)
    crumb('总览');
    $('#view').innerHTML = `<div class="page">
      <section class="entry"><div class="h-title"><h2>${t('需要你')}</h2><span class="sub" id="attnSub"></span></div><div id="attn"></div></section>
      ${todo}<section class="sec-block"><div class="h-title"><h2>${t('工作区')}</h2><span class="sub" id="wsSub"></span><a class="right lnk" href="#/workspaces">${t('所有工作区')}</a></div><div id="wsCards"></div></section>
      <section class="sec-block" id="looseSec"></section></div>`;
    wireTodo();
  } else if (route.name === 'ws') {  // (one workspace: its dashboard, its projects, its work items)
    $('#view').innerHTML = `<div class="page"><div class="ws-head" id="wsHead"></div><div id="wsBody"></div></div>`;
    if (route.tab === 'dash' && route.key !== '~') {
      $('#wsBody').innerHTML = `<section class="sec-block"><div class="h-title"><h2>${t('现在在做的事')}</h2><span class="sub" id="dgSub"></span></div><div id="digest"></div></section>
        <section class="sec-block"><div class="h-title"><h2>${TASKX.thin ? TASKX.name() : tt('没做完的任务', 'Open tasks')}</h2><span class="sub" id="wsTasksSub"></span><a class="right lnk" href="#/tasks/${encodeURIComponent(route.key)}">${tt('全部任务', 'All tasks')}</a></div><div id="wsTasks"></div></section>
        <section class="entry"><div class="h-title"><h2>${t('需要你')}</h2><span class="sub" id="attnSub"></span></div><div id="attn"></div></section>${todo}
        <section class="sec-block"><div class="h-title"><h2>${t('进行中的工作')}</h2><span class="sub">${t('有会话在上面、或者还没合进 main 的工作项')}</span><a class="right lnk" href="#/w/${encodeURIComponent(route.key)}/works">${t('全部工作项')}</a></div><div id="wsWorks"></div></section>
        <section class="sec-block"><div class="h-title"><h2>${t('会话在做什么')}</h2><span class="sub" id="wsCardsSub"></span></div><div id="wsSess"></div></section>
        <section class="sec-block"><div class="h-title"><h2>${t('项目')}</h2><span class="sub" id="wsProjSub"></span><a class="right lnk" href="#/w/${encodeURIComponent(route.key)}/projects">${t('全部项目')}</a></div><div id="wsProj"></div></section>
        <section class="sec-block"><div class="h-title"><h2>${t('最近')}</h2><span class="sub">${t('讨论区的新帖、记下的决定、产出')}</span></div><div id="wsFeed"></div></section>`;
      wireTodo();
    }
  } else if (route.name === 'workspaces') {
    crumb('所有工作区');
    $('#view').innerHTML = `<div class="page"><div class="h-title"><h2>${t('所有工作区')}</h2><span class="sub">${t('最左边只放有会话的和刚打开的；其余的在这里，⌘K 也能搜到')}</span></div><div id="wsCards"></div></div>`;
  } else if (route.name === 'project') {
    if (window.pjBuildRepo) pjBuildRepo();  // (project.js, which comes after this and builds it anew)
  } else if (route.name === 'board') {
    $('#view').innerHTML = `<div class="sess" id="sess"><div id="hero"></div><div id="tabBody"><div class="s-body wide" id="boardBox"></div></div></div>`;
  } else if (route.name === 'boards' && route.key) {
    $('#view').innerHTML = `<div class="sess" id="sess"><div id="hero"></div><div id="tabBody"><div class="s-body wide" id="boardBox"></div></div></div>`;
  } else if (route.name === 'boards') {
    crumb('讨论');
    $('#view').innerHTML = `<div class="page narrow"><div class="h-title"><h2>${t('讨论')}</h2><span class="sub">${t('每个项目一个讨论区，在这个项目上工作的会话都会收到；每个工作区也有一个')}</span></div><div id="bList"></div></div>`;
  } else if (route.name === 'gterm') {
    crumb(`${groupName(route.group)} · ${t('终端')}`);
    $('#view').innerHTML = `<div class="sess"><div id="tabBody"></div></div>`;
  } else if (route.name === 'talk') {
    crumb('消息');
    if (!['talk', 'mine'].includes(railTab)) railTab = 'talk';
    $('#view').innerHTML = `<div class="page narrow">
      <div class="h-title"><h2>${t('消息')}</h2><span class="sub" id="talkSub"></span><div class="right seg">${[['talk', t('会话之间')], ['mine', t('与你有关')]].map(([k, l]) => `<button data-rail="${k}" class="${railTab === k ? 'on' : ''}">${l}</button>`).join('')}</div></div>
      <form class="composer" id="composer" autocomplete="off">
        <div class="composer-top">${t('发给')} <select id="composeTo"></select></div>
        <div class="composer-box"><textarea id="composeText" rows="1" placeholder="${t('写给会话……  Enter 发送')}"></textarea><span id="cMic"></span><button class="send" type="submit" title="${t('发送')}">${I.arrow}</button></div>
      </form>
      <div class="talk-list" id="railList"></div></div>`;
    const ta = $('#composeText');
    ta.addEventListener('input', () => { ta.style.height = 'auto'; ta.style.height = Math.min(140, ta.scrollHeight) + 'px'; });
    ta.addEventListener('keydown', e => { if (e.key === 'Enter' && !e.shiftKey && !e.isComposing) { e.preventDefault(); $('#composer').requestSubmit(); } });
    $('#composer').addEventListener('submit', async e => {
      e.preventDefault();
      const text = ta.value.trim();
      if (!text) return;
      const j = await post('send', { to: $('#composeTo').value, text });
      if (j && j.ok) { ta.value = ''; ta.style.height = 'auto'; }
    });
  } else if (route.name === 'tasks') {
    crumb('任务');
    TF.found = null;
    $('#view').innerHTML = `<div class="page"><div class="h-title"><h2>${t('任务')}</h2><span class="sub" id="taskSub"></span></div>${TASKX.thin ? '' : taskNewForm(route.scope || '')}
      <div class="task-bar"><div class="task-tabs" id="taskTabs" role="group"></div><input class="field" id="taskQ" type="search" placeholder="${tt('搜索任务、决定、产出', 'Search tasks, decisions, results')}" title="${tt('也搜已结束的', 'Ended ones too')}" value="${esc(TF.q)}" autocomplete="off"></div>
      <div id="taskTidy"></div><div id="taskList"></div></div>`;
    sig.tasktabs = sig.tasklist = sig.taskscope = sig.tasktidy = null;
    if (TF.q || TF.show === 'closed' || TF.show === 'archived') taskFetch();
  } else if (route.name === 'reports') {
    crumb('报告');
    $('#view').innerHTML = `<div class="page"><div class="h-title"><h2>${t('报告')}</h2><span class="sub" id="repSub"></span></div><div id="repList"></div></div>`;
  } else if (route.name === 'queue') {
    crumb('排队');
    $('#view').innerHTML = `<div class="q-page"><div class="q-head"><h2>${t('排队')}</h2><p>${t('先把要交给会话的事写下来；会话空了，助手先看还要不要做、适不适合，再替你发，或者提醒你。')}</p></div>
      <form class="q-new" id="qNew" autocomplete="off"><textarea id="qText" placeholder="${t('要做的事……（比如：等它把测试跑完，让它把结论写进 PR 描述）')}"></textarea>
        <div class="row"><label class="hint">${t('交给')}</label><select id="qTo"></select>
          <div class="seg" id="qMode"><button type="button" data-qmode="auto" class="on">${t('助手确认后自动发')}</button><button type="button" data-qmode="remind">${t('空了提醒我')}</button></div>
          <span id="qMic"></span><button type="button" class="btn" id="qRecBtn" title="${t('助手按各会话负责的事，推荐交给谁，或新开一个')}">${I.spark}${t('帮我选')}</button>
          <span class="sp"></span><button class="btn primary" type="submit">${I.plus}${t('排上')}</button></div></form>
      <div id="qRec"></div>
      <div id="qList"></div></div>`;
    $('#qRecBtn').onclick = recommend;
    $('#qNew').addEventListener('submit', async e => {
      e.preventDefault();
      const text = $('#qText').value.trim(), v = $('#qTo').value;
      if (!text) { $('#qText').focus(); return; }
      const kind = v[0], val = v.slice(2);
      const j = await post('queue', { do: 'add', text, to: kind === 's' ? val : '', group: kind === 'g' ? val : '', mode: qMode });
      if (j && j.ok && $('#qText') && $('#qText').value.trim() === text) $('#qText').value = '';
    });
  } else {
    sessTab = route.tab;
    $('#view').innerHTML = `<div class="sess" id="sess"><div id="hero"></div><div id="tabBody"></div></div>`;
  }
}

function render() {
  if (!S) return;
  if (ASST.open) draw('asst-head', [S.models && S.models.assist && S.models.assist.label, S.voice && S.voice.on], () => drawAsst(true));
  draw('status', [S.summarizer, S.about && S.about.model, Math.floor(Date.now() / 5000), S.version], drawStatus);
  drawRail();
  drawSide();
  ({ home: phone() ? renderPhoneHome : renderHome, ws: renderWs, workspaces: renderWorkspaces, gterm: () => drawTerm({ id: `g:${route.group}:${route.pane}`, group: route.group, pane: route.pane, loc: (S.groups || {})[route.group] }), talk: renderTalk, tasks: renderTasks, reports: renderReports, queue: renderQueue,
     project: () => window.pjDrawRepo && pjDrawRepo(), board: renderBoardPage, boards: () => (route.key ? renderBoardPage() : renderBoards()) }[route.name] || (phone() ? renderPhoneSession : renderSession))();
  if (!$('#palette').hidden) drawPalette();
}

// groups (Zellij or tmux sessions): where the agents' panes are
const groupName = k => (k === '~none' ? t('未托管') : k.replace(/^tmux:/, ''));
const roots = list => list.filter(s => !s.parent_id);  // (sessions others started are shown with their parent)
const kidsOf = s => S.sessions.filter(c => c.parent_id === s.id);
// (not of a thread Codex itself started for another: that one has no process of its own, and is its starter's to stop)
const kidStop = c => (c.sub || ['gone', 'ended'].includes(c.state) ? '' : `<button class="btn" data-stop="${esc(c.id)}">${t('停止')}</button>`);
const parentOf = s => s.parent_id && S.sessions.find(p => p.id === s.parent_id);
const muxOf = k => (k.startsWith('tmux:') ? 'tmux' : 'zellij');
const attachCmd = k => (muxOf(k) === 'tmux' ? `tmux attach -t ${groupName(k)}` : `zellij attach ${k}`);
const muxTag = k => (k !== '~none' && muxOf(k) === 'tmux' ? '<span class="mux">tmux</span>' : '');
const webOk = s => !!s.loc;  // (the terminal in the page: Zellij or tmux)
const big = n => (n > 999 ? '999+' : n);  // (a count on a badge: a busy channel holds thousands)
const ORDER = s => ({ waiting: 0, asking: 1, blocked: 2, review: 3, working: 4, idle: 5, ended: 6, gone: 7 }[standing(s)[0]] ?? 9);
// the column's one list: working and waiting on you first, then working, then waiting on you, then idle; in one state the
// oldest first, so the list holds still while they work. A filter shows one state; on a long list the idle ones fold.
const SIDE_RANK = { asking: 0, working: 1, waiting: 2, blocked: 2, review: 3, idle: 4 };
const sideOrder = (a, b) => (SIDE_RANK[standing(a)[0]] ?? 9) - (SIDE_RANK[standing(b)[0]] ?? 9) || (a.born || 0) - (b.born || 0) || (a.name < b.name ? -1 : a.name > b.name ? 1 : 0);
const SIDE_SHOW = { all: () => true, need: st => ['asking', 'waiting', 'blocked', 'review'].includes(st), working: st => ['asking', 'working'].includes(st), idle: st => st === 'idle' };
let sideShow = SIDE_SHOW[store.get('deck.sideShow', 'all')] ? store.get('deck.sideShow', 'all') : 'all';
const isToday = t => new Date(t * 1000).toDateString() === new Date().toDateString();

// ---------- the rail and the column beside it ----------
// The rail: the global places (all workspaces, discussions, messages, reports, the queue) and the workspaces — the ones
// with sessions on them, the one open, the ones opened lately; the quiet rest under "+N". The column beside it shows what
// the rail has selected: a workspace's pages and its sessions, or a global place's own list.
function space() {
  const r = route;
  if (r.name === 'ws') return { t: 'ws', key: r.key };
  if (r.name === 'project') { const p = projOf(r.key); return p && p.workspace ? { t: 'ws', key: p.workspace, page: 'projects' } : { t: 'home' }; }
  if (r.name === 'session') { const s = S.sessions.find(x => x.id === r.id); return s ? { t: 'ws', key: s.workspace || '~' } : { t: 'home' }; }
  if (r.name === 'board') return wsOf(r.key) ? { t: 'ws', key: r.key, page: 'board' } : { t: 'boards' };
  if (['boards', 'talk', 'tasks', 'reports', 'queue', 'workspaces'].includes(r.name)) return { t: r.name };
  if (r.name === 'gterm') {  // (a group's terminal: in the workspace most of its sessions are in)
    const n = {};
    for (const s of S.sessions) if (s.loc && s.loc.session === r.group && s.workspace) n[s.workspace] = (n[s.workspace] || 0) + 1;
    const k = Object.keys(n).sort((a, b) => n[b] - n[a])[0];
    return k ? { t: 'ws', key: k, page: 'term' } : { t: 'home' };
  }
  return { t: 'home' };
}
// (a workspace's own color, muted, by its key; shown only in the 暗彩 and 色条 looks)
const MUTED = ['#5d6b85', '#6b6a4a', '#7a6650', '#6c5f84', '#4f7569', '#86604f', '#7b5566', '#5a6f80', '#5f7550', '#80704a'];
const wsColor = w => { let h = 0; for (const c of String(w.key)) h = (h * 31 + c.charCodeAt(0)) >>> 0; return MUTED[h % MUTED.length]; };
const WSC = { graphite: '石墨', muted: '暗彩', stripe: '石墨加色条' };
function applyWsColor() { const v = store.get('deck.wsColor', 'graphite'); document.documentElement.dataset.wsColor = WSC[v] ? v : 'graphite'; }
// (the page's colors: the frame around the page and the page itself)
const SKIN = { graphite: '暖灰', slate: '冷灰', frame: '深色外框' };
function applySkin() { const v = store.get('deck.skin', 'graphite'); document.documentElement.dataset.skin = SKIN[v] ? v : 'graphite'; }
const wsNeed = w => S.sessions.filter(s => s.workspace === w.key && attention(s)).length;
const wsWorking = w => S.sessions.some(s => s.workspace === w.key && (s.state === 'working' || s.busy_back));
function railWs() {  // (the workspaces on the rail, in order)
  const sp = space(), seen = store.get('deck.wsSeen', []), ws = S.workspaces || [];
  return ws.filter(w => w.live || wsNeed(w) || (sp.t === 'ws' && sp.key === w.key) || seen.includes(w.key));
}
// (the column beside the rail folds: the rail's selected place clicked again, a handle at its edge, or ⌘B; the rail stays)
let sideOff = store.get('deck.sideOff', ['rail', 'none'].includes(store.get('deck.lay', '')));
function applyFold() {
  const app = document.querySelector('.app');
  app.classList.toggle('side-off', sideOff);
  const h = $('#sideHandle');
  if (h) { h.title = t(sideOff ? '展开旁边那栏（⌘B）' : '收起旁边那栏（⌘B）'); h.setAttribute('aria-label', h.title); h.innerHTML = sideOff ? I.chev : I.chev.replace('<svg', '<svg style="transform:scaleX(-1)"'); }
  const edge = $('.side-edge');
  if (edge) edge.title = sideOff ? '' : t('拖动调整宽度，双击恢复');
  fitTerm();
}
function setSide(off) { sideOff = off; store.set('deck.sideOff', off); applyFold(); }
// (its width: drag its edge; a double click there goes back to the width that follows the screen)
const sideW = w => Math.round(Math.min(Math.max(w, 220), Math.max(220, Math.min(520, innerWidth * .45))));
function applySideW() { const w = store.get('deck.sideW', 0), sh = $('.shell'); if (sh) sh.style.setProperty('--side-w', w ? `${sideW(w)}px` : ''); }
function dragSide(e) {
  const edge = e.currentTarget, app = $('.app');
  if (sideOff || e.button !== 0 || e.target.closest('#sideHandle')) return;
  e.preventDefault();
  edge.setPointerCapture(e.pointerId);
  edge.classList.add('drag'); app.classList.add('resizing');
  const r = $('#side').getBoundingClientRect(), off = e.clientX - r.right;
  const move = ev => { store.set('deck.sideW', sideW(ev.clientX - off - r.left)); applySideW(); };
  const up = () => { edge.removeEventListener('pointermove', move); edge.classList.remove('drag'); app.classList.remove('resizing'); fitTerm(); };
  edge.addEventListener('pointermove', move);
  edge.addEventListener('pointerup', up, { once: true });
  edge.addEventListener('pointercancel', up, { once: true });
}
function drawRail() {
  const sp = space(), ws = S.workspaces || [], on = railWs(), rest = ws.length - on.length;
  const loose = roots(S.sessions).filter(s => !s.workspace && told(s)).length;
  const need = S.sessions.filter(attention).length + (S.inbox || []).length + (S.lock_issues || []).length;
  const boards = Object.values(S.boards || {}), bNew = boards.reduce((n, b) => n + (b.unread || 0), 0), bCalls = boards.reduce((n, b) => n + (b.calls || 0), 0);
  const today = (S.talk || []).filter(m => isToday(m.at)).length, q = S.queue || [], qReady = q.filter(i => i.status === 'ready').length;
  if (sp.t === 'ws' && sp.key !== '~') {  // (a quiet workspace opened stays on the rail a while)
    const w = wsOf(sp.key), seen = store.get('deck.wsSeen', []);
    if (w && !w.live && !seen.includes(w.key)) store.set('deck.wsSeen', [w.key, ...seen].slice(0, 3));
  }
  const tNeed = (S.tasks || []).filter(x => x.shown === 'needs' && !x.orphan).length;  // (those a session is waiting for an answer on)
  draw('railnav', [sp, on.map(w => [w.key, w.name, wsNeed(w), wsWorking(w)]), rest, loose, need, bNew, bCalls, today, qReady, tNeed], () => {
    const g = (href, on, icon, label, n, hot) => `<a class="tile g${on ? ' on' : ''}" href="${href}" title="${t(label, { n: rest })}${on ? t('（再点一下：收起或展开旁边那栏）') : ''}" aria-label="${t(label, { n: rest })}">${icon}${n ? `<span class="badge${hot ? ' hot' : ''}">${big(n)}</span>` : ''}</a>`;
    $('#rail').innerHTML = g('#/', sp.t === 'home', I.grid, '总览：所有工作区', need, true) + '<hr>'
      + on.map((w, i) => `<a class="tile ws${sp.t === 'ws' && sp.key === w.key ? ' on' : ''}${w.live ? '' : ' quiet'}" href="#/w/${encodeURIComponent(w.key)}" style="--t:${wsColor(w)}" title="${esc(w.name)} · ${esc(home(w.path))}${i < 9 ? ` (⌘${i + 1})` : ''}" aria-label="${esc(w.name)}">${esc(w.name.slice(0, 1).toUpperCase())}${wsNeed(w) ? `<span class="badge hot">${wsNeed(w)}</span>` : wsWorking(w) ? '<i class="pulse"></i>' : ''}</a>`).join('')
      + (rest > 0 ? g('#/workspaces', sp.t === 'workspaces', `<b>+${rest}</b>`, '所有工作区（还有 {n} 个安静的）') : g('#/workspaces', sp.t === 'workspaces', I.plus, '所有工作区'))
      + (loose ? `<a class="tile g${sp.t === 'ws' && sp.key === '~' ? ' on' : ''}" href="#/w/~" title="${t('不在工作区里的会话')}" aria-label="${t('不在工作区里')}"><b>…</b><span class="badge">${loose}</span></a>` : '')
      + '<span class="push"></span>'
      + g('#/boards', sp.t === 'boards', I.chat, '讨论：所有讨论区', bCalls || bNew, bCalls > 0)
      + g('#/talk', sp.t === 'talk', I.mail, '消息：会话之间的信', today)
      + g('#/tasks', sp.t === 'tasks', I.check, '任务：每个项目在推进的事', tNeed, true)
      + g('#/reports', sp.t === 'reports', I.doc, '报告：每个会话的简报', '')
      + g('#/queue', sp.t === 'queue', I.list, '排队：等会话空了再发', qReady, true);
  });
}
function drawSide() {
  const sp = space(), cur = route.name === 'session' ? S.sessions.find(x => x.id === route.id) : null, tops = roots(S.sessions);
  draw('side', [sp, route, [...quietOpen], S.sessions.map(s => [s.id, s.title, s.state, s.busy_back, (s.jobs || []).length, s.status, s.needs_you && 1, (s.asks || []).length, asking(s), s.stale, s.busy_back, (s.jobs || []).length, s.kind, s.project, s.workspace, s.branch, s.born, (s.subs || []).map(a => [a.id, a.state, a.task])]), sideShow, Math.floor(Date.now() / 60000), (S.workspaces || []).map(w => [w.key, w.live, w.projects.length]),
    Object.values(S.boards || {}).map(b => [b.key, b.unread]), Object.entries(S.groups || {}).map(([g, z]) => [g, z.clients.length, z.agents]), (S.queue || []).map(i => i.status), railTab, [...quietOpen],
    Object.values(S.projects || {}).map(p => [p.key, p.facts && p.facts.at]), (S.workspaces || []).map(w => w.groups), route.name === 'tasks' && (S.tasks || []).map(x => [x.scope, x.shown])], () => {
    const head = (x, sub, extra = '') => `<div class="sp-head"><b>${t(x)}</b>${sub ? `<span>${t(sub)}</span>` : ''}${extra}</div>`;
    const item = (href, on, icon, label, n, hot) => `<a class="nav-item${on ? ' on' : ''}" href="${href}">${icon}${t(label)}${n ? `<span class="n${hot ? ' hot' : ''}">${big(n)}</span>` : ''}</a>`;
    const row = (s, pre) => { const [st, label] = standing(s), p = projOf(s.project); return `<div class="side-s${cur && cur.id === s.id ? ' on' : ''}${s.stale ? ' quiet' : ''}" data-go="${esc(s.id)}" title="${esc(s.name)} · ${tt('双击进终端', 'double-click: terminal')}">${webOk(s) ? `<button class="side-term" data-go="${esc(s.id)}" data-tab="term" title="${tt('进它的终端（T）', 'Its terminal (T)')}">${I.term}</button>` : ''}${mark(s.kind, st, 'sm')}<b>${esc(titleOf(s))}</b><span><em class="${st}">${label}</em> · ${pre ? esc(pre) + ' · ' : ''}${p ? esc(p.name) + (s.branch && s.work !== p.path ? ' · ' + esc(s.branch) : '') : s.workspace ? t('工作区顶层') : esc(s.name)}</span></div>`; };
    const subLines = s => {  // (a session's own sub-agents under its row: running ones, the finished folded)
      const subs = s.subs || [], on = subs.filter(a => a.state !== 'done'), done = subs.filter(a => a.state === 'done'), k = 'subs:' + s.id, open = quietOpen.has(k);
      if (!subs.length) return '';
      const r = a => `<div class="side-sub${route.sub === a.id ? ' on' : ''}" data-go="${esc(s.id)}" data-tab="sub/${esc(a.id)}" title="${subWho(a)} · ${subLabel(a)}"><i class="${a.state}"></i><b>${esc(a.task || a.type)}</b><span>${esc(a.type)}</span></div>`;
      return `<div class="side-subs">${on.map(r).join('')}${done.length ? `<div class="side-sub more" data-quiet="${esc(k)}">${chev(open)}${tt(`已结束的子 agent ${done.length} 个`, `${done.length} ended sub-agent${done.length > 1 ? 's' : ''}`)}</div>${open ? done.map(r).join('') : ''}` : ''}</div>`;
    };
    const byState = (list, k, pre) => {  // (one list in SIDE_RANK order, the filter's state only; the quiet for a day folded)
      const act = list.filter(s => !s.stale && !['gone', 'ended'].includes(s.state)).sort(sideOrder), quiet = list.filter(s => s.stale), qOpen = quietOpen.has(k);
      const n = f => act.filter(s => SIDE_SHOW[f](standing(s)[0])).length, shown = act.filter(s => SIDE_SHOW[sideShow](standing(s)[0]));
      const idle = sideShow === 'all' && act.length > 15 ? shown.filter(s => standing(s)[0] === 'idle' && !(cur && cur.id === s.id)) : [], ik = k + ':idle', iOpen = quietOpen.has(ik);
      const tabs = [['all', '全部'], ['need', '等你'], ['working', '工作中'], ['idle', '空闲']].filter(([f]) => f === 'all' || f === sideShow || n(f));
      return (act.length ? `<div class="side-tabs" role="group" aria-label="${tt('只看某种状态的会话', 'Show sessions in one state')}">${tabs.map(([f, x]) => `<button type="button" data-side-show="${f}" class="${f === sideShow ? 'on' : ''}" aria-pressed="${f === sideShow}">${t(x)}${f === 'all' ? '' : `<b>${n(f)}</b>`}</button>`).join('')}</div>` : '')
        + shown.filter(s => !idle.includes(s)).map(s => row(s, pre && pre(s)) + subLines(s)).join('')
        + (idle.length ? `<div class="side-quiet" data-quiet="${esc(ik)}">${chev(iOpen)}${tt(`空闲 ${idle.length} 个`, `${idle.length} idle`)}</div>${iOpen ? idle.map(s => row(s, pre && pre(s)) + subLines(s)).join('') : ''}` : '')
        + (act.length && !shown.length ? `<div class="side-empty">${tt('现在没有这种状态的会话', 'No session in this state now')}</div>` : '')
        + (quiet.length && ['all', 'idle'].includes(sideShow) ? `<div class="side-quiet" data-quiet="${esc(k)}">${chev(qOpen)}${t('一天以上没动静 {n} 个', { n: quiet.length })}</div>${qOpen ? quiet.map(s => row(s, pre && pre(s))).join('') : ''}` : '')
        + (!act.length && !quiet.length ? `<div class="side-empty">${t('现在没有会话')}</div>` : '');
    };
    let html = '';
    if (sp.t === 'ws' && sp.key === '~') {
      html = head('不在工作区里', '目录不在任何工作区里的会话') + byState(tops.filter(s => !s.workspace), 'loose');
    } else if (sp.t === 'ws' && wsOf(sp.key)) {
      const w = wsOf(sp.key), mine = tops.filter(s => s.workspace === w.key), b = boardOf(w.key);
      const works = workRows(w).length, groups = w.groups || [];
      const page = route.name === 'ws' ? route.tab : sp.page || '';
      html = head(esc(w.name), esc(home(w.path)))
        + item(`#/w/${encodeURIComponent(w.key)}`, route.name === 'ws' && page === 'dash', I.grid, '仪表盘')
        + item(`#/w/${encodeURIComponent(w.key)}/projects`, page === 'projects', I.folder, '项目', w.projects.length)
        + item(`#/w/${encodeURIComponent(w.key)}/works`, page === 'works', I.branch, '工作项', works)
        + item(`#/b/${encodeURIComponent(w.key)}`, page === 'board', I.chat, '讨论区', b && b.unread, b && b.calls)
        + byState(mine, 'ws:' + w.key)
        + (groups.length ? `<div class="side-gh"><span>${t('终端')}</span></div>${groups.map(g => `<a class="side-g sm${route.name === 'gterm' && route.group === g ? ' on' : ''}" href="#/term/${encodeURIComponent(g)}" title="${esc(attachCmd(g))}"><i class="${((S.groups || {})[g] || {}).clients && S.groups[g].clients.length ? 'live' : ''}"></i><span class="nm">${esc(groupName(g))}</span>${muxTag(g)}</a>`).join('')}` : '');
    } else if (sp.t === 'boards') {
      html = head('讨论', '每个工作区、每个项目一个讨论区') + (S.workspaces || []).map(w => {
        const keys = [w.key, ...w.projects.filter(k => boardOf(k) || S.sessions.some(s => s.project === k))];
        return `<div class="side-gh"><span>${esc(w.name)}</span></div>` + keys.map(k => { const b = boardOf(k), isW = k === w.key;
          return item(`#/boards/${encodeURIComponent(k)}`, route.key === k, isW ? I.chat : I.folder, isW ? t('{name} 工作区', { name: esc(w.name) }) : esc(projOf(k).name), b && (b.calls || b.unread), b && b.calls); }).join('');
      }).join('');
    } else if (sp.t === 'talk') {
      html = head('消息', '会话之间的信，和写给你的') + [['talk', '会话之间'], ['mine', '与你有关']].map(([k, l]) => `<a class="nav-item${railTab === k ? ' on' : ''}" data-rail="${k}" href="#/talk">${I.mail}${t(l)}</a>`).join('');
    } else if (sp.t === 'tasks') {
      const tasks = (S.tasks || []).filter(taskOpen), cnt = k => tasks.filter(x => taskIn(x, k)).length;
      const known = k => projNoted(k) || wsOf(k), other = [...new Set(tasks.map(x => x.scope).filter(k => !known(k)))];
      html = head('任务', '每个项目在推进的事') + item('#/tasks', !route.scope, I.check, tt('全部', 'All'), tasks.length)
        + (S.workspaces || []).map(w => { const ps = (w.projects || []).map(k => projOf(k)).filter(p => p && cnt(p.key));
          return cnt(w.key) ? `<div class="side-gh"><span>${esc(w.name)}</span></div>${item(`#/tasks/${encodeURIComponent(w.key)}`, route.scope === w.key, I.list, tt('这个工作区全部', 'All in this workspace'), cnt(w.key))}${ps.map(p => item(`#/tasks/${encodeURIComponent(p.key)}`, route.scope === p.key, I.folder, esc(p.name), cnt(p.key))).join('')}` : ''; }).join('')
        + (other.length ? `<div class="side-gh"><span>${tt('其他', 'Other')}</span></div>${other.map(k => item(`#/tasks/${encodeURIComponent(k)}`, route.scope === k, I.folder, esc(tasks.find(x => x.scope === k).scope_name || k), cnt(k))).join('')}` : '');
    } else if (sp.t === 'reports') {
      html = head('报告', '每个会话的简报') + (S.workspaces || []).map(w => { const l = tops.filter(s => s.workspace === w.key && !['gone', 'ended'].includes(s.state));
        return l.length ? `<div class="side-gh"><span>${esc(w.name)}</span></div>${l.map(s => row(s)).join('')}` : ''; }).join('');
    } else if (sp.t === 'queue') {
      const q = S.queue || [], c = st => q.filter(i => st.includes(i.status)).length;
      html = head('排队', '等会话空了再发的事') + [['可以发了', ['ready']], ['排着', ['waiting', 'checking', 'held']], ['已发出', ['sent']], ['不用发了', ['dropped']]]
        .map(([l, st]) => `<div class="nav-item static">${I.list}${t(l)}<span class="n${st[0] === 'ready' && c(st) ? ' hot' : ''}">${c(st) || ''}</span></div>`).join('');
    } else if (sp.t === 'workspaces') {
      if ($('#wsFilter') && $('#wsList')) { $('#wsList').innerHTML = wsListHtml(); return; }  // (the filter stays as it is: typing in it is never cut)
      html = head('所有工作区', t('{n} 个 · 有会话的在前', { n: (S.workspaces || []).length }), `<input class="field side-filter" id="wsFilter" placeholder="${t('筛选工作区')}" value="${esc(sig.wsFilter || '')}" autocomplete="off">`)
        + `<div id="wsList">${wsListHtml()}</div>`;
    } else {  // (all workspaces: every session, with the workspace it is in)
      const gs = Object.keys(S.groups || {});
      html = head('所有工作区', t('{a} 个工作区 · {b} 个会话', { a: (S.workspaces || []).length, b: tops.filter(live).length })) + byState(tops, 'home', s => (wsOf(s.workspace) || { name: t('不在工作区里') }).name)
        + (gs.length ? `<div class="side-gh"><span>${t('终端')}</span></div>${gs.map(g => `<a class="side-g sm" href="#/term/${encodeURIComponent(g)}" title="${esc(attachCmd(g))}"><i class="${S.groups[g].clients.length ? 'live' : ''}"></i><span class="nm">${esc(groupName(g))}</span>${muxTag(g)}<span class="n">${S.groups[g].agents || ''}</span></a>`).join('')}` : '');
    }
    $('#side').innerHTML = html;
  });
}
function wsListHtml() {
  const f = (sig.wsFilter || '').toLowerCase(), ws = (S.workspaces || []).filter(w => !f || (w.name + ' ' + w.path).toLowerCase().includes(f));
  return [['有会话', ws.filter(w => w.live)], ['安静', ws.filter(w => !w.live)]].filter(([, l]) => l.length).map(([x, l]) => `<div class="side-gh"><span>${t(x)} · ${l.length}</span></div>`
    + l.map(w => `<a class="nav-item" href="#/w/${encodeURIComponent(w.key)}"><span class="wsdot" style="--t:${wsColor(w)}">${esc(w.name.slice(0, 1).toUpperCase())}</span>${esc(w.name)}<span class="n">${w.live ? t('{n} 个会话', { n: w.live }) : w.at ? agoT(w.at) : ''}</span></a>`).join('')).join('')
    || `<div class="side-empty">${t('没有这个名字的工作区')}</div>`;
}

// the ones without a stir for a day fold away (until opened)
const quietOpen = new Set(store.get('deck.quietOpen', []));
function toggle(set, key, k) { set.has(k) ? set.delete(k) : set.add(k); store.set(key, [...set]); for (const x in sig) delete sig[x]; render(); }
const chev = open => `<span class="chev${open ? ' open' : ''}">${I.chev}</span>`;

// ---------- what needs the person (all workspaces, or one) ----------
function drawAttn(wkey) {
  const mine = s => !wkey || s.workspace === wkey || (wkey === '~' && !s.workspace);
  const need = S.sessions.filter(mine).map(s => [s, attention(s)]).filter(([, a]) => a).sort((a, b) => ['decide', 'blocked', 'review'].indexOf(a[1]) - ['decide', 'blocked', 'review'].indexOf(b[1]) || (b[0].at || 0) - (a[0].at || 0));
  const inbox = wkey ? [] : S.inbox || [];
  const locks = (S.lock_issues || []).filter(l => !wkey || ((projOf('p-' + l.key) || {}).workspace === wkey)), n = need.length + inbox.length + locks.length;
  const typing = document.activeElement && document.activeElement.closest && document.activeElement.closest('#attn');
  const allNeed = quietOpen.has('attn'), cut = !allNeed && need.length > 8 ? need.length - 6 : 0;
  // (and what has been said since the person last looked: not waiting on them, there to read; all sessions' only)
  const fresh = wkey || typeof kUnseen !== 'function' ? [] : kUnseen();
  if (!typing) draw('attn', [wkey, allNeed, fresh.map(k => [k.id, k.replied, kTitle(k), k.space, k.note, (kLive(k) || {}).needs_you]), need.map(([s, a]) => [s.id, a, standing(s)[0], s.title, s.summary, s.needs_you, (s.asks || []).map(x => x.id), s.waiting_for, s.name, s.kind]), inbox.map(m => m.id), locks.map(l => [l.key, l.why, l.waiters]), tick()], () => {
    $('#attnSub').textContent = n ? tt(`${n} 件在等你回答`, `${n} waiting for your answer`) : '';
    $('#attn').innerHTML = (n ? `<div class="attn">${inbox.map(m => `
      <div class="attn-row mail">
        <span class="bar4"></span>${face(m.from)}
        <div class="t"><div class="k">${t('找你')}<span>${esc(m.from)} · ${clock(m.at)}</span></div><div class="full">${md(m.text)}</div>
          <form class="m-reply" data-mid="${esc(m.id)}" hidden><input class="field" id="mr-${esc(m.id)}" placeholder="${t('回复 {n}……', { n: esc(m.from) })}" autocomplete="off">${micBtn('mr-' + m.id)}<button class="btn primary" type="submit">${t('发送')}</button></form></div>
        <div class="acts"><button class="btn" data-mreply="${esc(m.id)}">${I.reply}${t('回复')}</button><button class="btn" data-mread="${esc(m.id)}">${t('知道了')}</button></div>
      </div>`).join('')}${locks.map(l => `
      <div class="attn-row blocked">
        <span class="bar4"></span><span class="mark sm lk">${I.lock}</span>
        <div class="t"><div class="k">${t('推送锁')}<span>${esc(l.holder)} · ${t('{t}前锁上', { t: ago(l.since) })}</span></div>
          <b>${esc(l.branch)} · ${esc(folder(l.repo))}</b><p>${esc(l.why)}${(l.waiters || []).length ? t('；{w} 在等它', { w: esc(l.waiters.join(t('、'))) }) : ''}</p></div>
        <div class="acts"><button class="btn" data-unlock="${esc(l.key)}">${t('释放')}</button></div>
      </div>`).join('')}${(cut ? need.slice(0, 6) : need).map(([s, a]) => `
      <div class="attn-row ${ATT[a][1]}" data-go="${esc(s.id)}">
        <span class="bar4"></span>${mark(s.kind, standing(s)[0] === 'asking' ? 'asking' : ATT[a][1], 'sm')}
        <div class="t"><div class="k">${standing(s)[0] === 'asking' ? t('工作中 · 等你确认') : t(ATT[a][0])}<span>${esc(s.name)}${!wkey && wsOf(s.workspace) ? ` · ${esc(wsOf(s.workspace).name)}` : ''}${projOf(s.project) ? ` · ${esc(projOf(s.project).name)}` : ''}${parentOf(s) ? ` · ${t('启动自 {n}', { n: esc(parentOf(s).name) })}` : ''} · ${ago(s.since)}</span></div>
          <b>${esc(titleOf(s))}</b><p>${esc(needOf(s) || s.summary || '')}</p></div>
        <div class="acts"><button class="btn" data-go="${esc(s.id)}" data-tab="overview">${I.reply}${t('回复')}</button><button class="btn dark" data-go="${esc(s.id)}" data-tab="term" ${webOk(s) ? '' : 'disabled'}>${I.term}${t('终端')}</button></div>
      </div>`).join('')}${cut ? `<button class="attn-more" data-quiet="attn">${chev(false)}${tt(`还有 ${cut} 件`, `${cut} more`)}</button>` : allNeed && need.length > 8 ? `<button class="attn-more" data-quiet="attn">${chev(true)}${tt('收起', 'Fold')}</button>` : ''}</div>`
      : `<div class="calm">${I.check}${tt('现在没有会话停下来等你回答。', 'No session is stopped waiting for your answer.')}</div>`)
      + (fresh.length ? `<div class="attn-h"><h3>${tt('回复了，还没看', 'Replied, not read yet')}<span>${fresh.length}</span></h3><button class="btn" data-kseen-all>${I.check}${tt('全部标为已读', 'Mark all read')}</button></div>
        <div class="attn">${fresh.map(k => { const s = kLive(k), sp = kSpace(k.space), say = (s && (s.needs_you || s.summary)) || k.note || '';
          return `<a class="attn-row news" href="${kHref(k)}"><span class="bar4"></span>${mark(k.kind, kStand(k)[0], 'sm')}
            <div class="t"><div class="k">${tt('新回复', 'New reply')}<span>${esc(sp ? sp.name : tt('未归入工作区', 'In no workspace'))} · ${tt(`${ago(k.replied)}前`, `${ago(k.replied)} ago`)}</span></div><b>${esc(kTitle(k))}</b>${say ? `<p>${esc(say)}</p>` : ''}</div>
            <div class="acts"><button class="btn" data-kseen="${esc(k.id)}">${tt('已读', 'Read')}</button></div></a>`; }).join('')}</div>` : '');
  });
  const q = S.queue || [], qReady = q.filter(i => i.status === 'ready'), qWait = q.filter(i => ['waiting', 'held', 'checking'].includes(i.status));
  if (!wkey) draw('qline', [qReady.length, qWait.length], () => {
    let el = $('#qline');
    if (!el) { el = document.createElement('a'); el.id = 'qline'; el.className = 'q-line'; el.href = '#/queue'; $('.entry').appendChild(el); }
    el.innerHTML = `${I.plus}<span>${qReady.length ? `<b>${t('{n} 件排队的事可以发了', { n: qReady.length })}</b> · ` : ''}${qWait.length ? t('排队中 {n} 件，等会话空了由助手确认再发', { n: qWait.length }) : t('有事要交代？写下来，助手帮你挑交给哪个会话，或排到它空了再发')}</span>`;
  });
}
function drawTodoProjects(keys) {
  draw('tproj', [keys], () => {
    const sel = $('#tProj');
    if (!sel) return;
    const keep = sel.value || store.get('deck.todoProj', '');
    const byWs = new Map();
    for (const k of keys) { const w = (wsOf((projOf(k) || {}).workspace) || {}).name || ''; if (!byWs.has(w)) byWs.set(w, []); byWs.get(w).push(k); }
    sel.innerHTML = `<option value="">${t('不限项目')}</option>` + [...byWs.entries()].map(([w, ks]) => `<optgroup label="${esc(w)}">${ks.map(k => `<option value="${esc(k)}">${esc(projOf(k).name)}</option>`).join('')}</optgroup>`).join('');
    if (keys.includes(keep)) sel.value = keep;
  });
  draw('tmic', [S.voice && S.voice.on], () => { if ($('#tMic')) $('#tMic').innerHTML = micBtn('tText'); });
}

// ---------- all workspaces ----------
function wsCard(w) {
  const mine = roots(S.sessions).filter(s => s.workspace === w.key && told(s)), c = k => mine.filter(s => standing(s)[0] === k).length + (k === 'working' ? mine.filter(s => standing(s)[0] === 'asking').length : 0), need = wsNeed(w), b = boardOf(w.key);
  const works = workRows(w).length;
  return `<a class="ws-card${w.live ? '' : ' quiet'}" href="#/w/${encodeURIComponent(w.key)}"><div class="top"><span class="wsdot lg" style="--t:${wsColor(w)}">${esc(w.name.slice(0, 1).toUpperCase())}</span><div><b>${esc(w.name)}</b><span class="path">${esc(home(w.path))}</span></div>${need ? `<span class="n hot">${need}</span>` : ''}</div>
    <div class="stats">${w.live ? [['waiting', '等你', c('waiting') + c('asking') + c('blocked') + c('review')], ['working', '工作中', c('working')], ['idle', '空闲', c('idle')]].filter(x => x[2]).map(([k, l, v]) => `<span class="chip"><span class="dot ${k}"></span><b>${v}</b>${t(l)}</span>`).join('') : `<span class="chip">${w.at ? t('{t}前动过', { t: ago(w.at) }) : t('安静')}</span>`}
      <span class="chip"><b>${w.projects.length}</b>${t('个项目')}</span>${works ? `<span class="chip"><b>${works}</b>${t('个工作项在进行')}</span>` : ''}${b && b.unread ? `<span class="chip">${I.chat}<b>${b.unread}</b>${t('条新讨论')}</span>` : ''}</div></a>`;
}
function renderHome() {
  drawAttn('');
  drawTodoProjects((S.workspaces || []).flatMap(w => w.projects.filter(k => S.sessions.some(s => s.project === k))));
  const ws = S.workspaces || [], loose = roots(S.sessions).filter(s => !s.workspace && told(s));
  draw('wscards', [ws.map(w => [w.key, w.live, w.at, w.projects.length, wsNeed(w)]), S.sessions.map(s => [s.id, s.state, s.busy_back, (s.jobs || []).length, s.status, s.workspace, s.unsaid]), Object.values(S.boards || {}).map(b => [b.key, b.unread]), tick()], () => {
    const on = ws.filter(w => w.live || wsNeed(w)), quiet = ws.length - on.length;
    $('#wsSub').textContent = t('{a} 个 · {b} 个有会话在动', { a: ws.length, b: on.length }) + (quiet ? t('，{n} 个安静', { n: quiet }) : '');
    $('#wsCards').innerHTML = `<div class="ws-grid">${on.map(wsCard).join('')}${quiet ? `<a class="ws-card more" href="#/workspaces"><b>${t('还有 {n} 个安静的工作区', { n: quiet })}</b><span>${t('在「所有工作区」里')}</span></a>` : ''}</div>`;
  });
  draw('loose', [loose.map(s => [s.id, s.state, s.busy_back, (s.jobs || []).length, s.title, s.summary])], () => {
    $('#looseSec').innerHTML = loose.length ? `<div class="h-title"><h2>${t('不在工作区里')}</h2><span class="sub">${t('目录不在任何工作区里的会话')}</span></div><div class="cards">${loose.map(card).join('')}</div>` : '';
  });
}
function renderWorkspaces() {
  const ws = S.workspaces || [];
  draw('wscards', [ws.map(w => [w.key, w.live, w.at, w.projects.length, wsNeed(w)]), S.sessions.map(s => [s.id, s.state, s.busy_back, (s.jobs || []).length, s.status, s.workspace, s.stale]), Object.values(S.boards || {}).map(b => [b.key, b.unread]), tick()], () => {
    $('#wsCards').innerHTML = ws.length ? `<div class="ws-grid">${ws.map(wsCard).join('')}</div>` : `<div class="calm">${t('还没有工作区：会话在某个 git 仓库里干活后，它上面的文件夹就是一个工作区。')}</div>`;
  });
}

// ---------- one workspace ----------
// (its work items in progress: a worktree with a session on it, or not merged into main, or with files not committed)
function workRows(w, all = false) {
  const out = [];
  for (const k of w.projects) {
    const p = projOf(k), f = (p && p.facts) || {}, ss = roots(S.sessions).filter(s => s.project === k && !['gone', 'ended'].includes(s.state));
    for (const x of f.works || []) {
      const on = ss.filter(s => s.work === x.path), open = on.length || (!x.main && (x.ahead > 0 || x.dirty > 0)) || (x.main && x.dirty > 0);
      if (all || open) out.push({ p, x, ss: on, main: x.main, at: Math.max(x.at || 0, ...on.map(s => s.at || 0)) });
    }
    const loose = ss.filter(s => !(f.works || []).some(x => x.path === s.work));
    if (loose.length) out.push({ p, x: null, ss: loose, at: Math.max(...loose.map(s => s.at || 0)) });
  }
  return out.sort((a, b) => (b.ss.length > 0) - (a.ss.length > 0) || Math.min(9, ...a.ss.map(ORDER)) - Math.min(9, ...b.ss.map(ORDER)) || b.at - a.at);
}
function worksTable(rows) {
  if (!rows.length) return `<div class="calm">${I.check}${t('现在没有进行中的工作项。')}</div>`;
  const now = Date.now() / 1000;
  return `<div class="tbl"><table class="works"><thead><tr><th>${t('项目')}</th><th>${t('工作项')}</th><th>${t('会话')}</th><th>${t('进度')}</th><th class="r">${t('最近')}</th></tr></thead><tbody>${rows.map(({ p, x, ss, at }) => {
    const f = p.facts || {}, stale = !ss.length && x && !x.main && x.ahead > 0 && !x.dirty && at && now - at > 3 * 86400;  // (unmerged commits, last one days ago)
    const chips = x ? [x.ahead ? t('比 {m} 多 {n} 个提交', { m: esc(f.main), n: x.ahead }) : '', x.behind ? t('落后 {n} 个', { n: x.behind }) : '', x.dirty ? t('{n} 个文件没提交', { n: x.dirty }) : '',
      !x.main && x.ahead === 0 && !x.dirty ? t('已在 {m} 里', { m: esc(f.main) }) : '', x.main && !x.dirty ? (f.ahead ? t('比远端多 {n} 个', { n: f.ahead }) : f.behind ? t('比远端少 {n} 个', { n: f.behind }) : f.ahead === 0 ? t('和远端一致') : '') : ''].filter(Boolean) : [p.git ? t('看不出在哪个工作项') : t('文件夹')];
    return `<tr data-href="#/p/${encodeURIComponent(p.key)}"><td><a href="#/p/${encodeURIComponent(p.key)}">${esc(p.name)}</a></td>
      <td>${x ? `<span class="br">${esc(x.branch || t('（没有分支）'))}</span><span class="wt">${x.main ? t('主工作区') : 'worktree'}</span>` : '—'}</td>
      <td>${ss.length ? `<span class="who">${ss.map(s => `<span data-go="${esc(s.id)}" title="${esc(s.name)} · ${esc(titleOf(s))}">${mark(s.kind, standing(s)[0], 'xs')}</span>`).join('')}</span>` : `<span class="none">${t('没有会话')}</span>`}</td>
      <td>${chips.map(c => `<span class="wchip">${c}</span>`).join(' ')}${stale ? ` <span class="wchip stale">${t('停了 {n} 天', { n: Math.floor((now - at) / 86400) })}</span>` : ''}</td><td class="r when">${at ? ago(at) : ''}</td></tr>`;
  }).join('')}</tbody></table></div>`;
}
function projGrid(keys) {
  return `<div class="pgrid">${keys.map(k => { const p = projOf(k), f = p.facts || {}, n = roots(S.sessions).filter(s => s.project === k && told(s)).length, b = boardOf(k);
    return `<a class="pcard${n ? '' : ' quiet'}" href="#/p/${encodeURIComponent(k)}"><b>${esc(p.name)}</b><span>${n ? `<em>● ${t('{n} 个会话', { n })}</em> · ` : ''}${p.git ? esc(f.tag || f.main || '') : t('文件夹')}${p.at ? ` · ${t('{t}前', { t: ago(p.at) })}` : ''}</span>${b && b.unread ? `<i class="bdot" title="${t('讨论区有新消息')}"></i>` : ''}</a>`; }).join('')}</div>`;
}
function wsFeed(w) {
  const ids = new Set(S.sessions.filter(s => s.workspace === w.key).map(s => s.id)), items = [];
  for (const k of [w.key, ...w.projects]) { const b = boardOf(k); if (b && b.last) items.push({ at: b.last.at, kind: t('讨论区'), where: k === w.key ? t('工作区') : projOf(k).name, who: who(b.last.from), text: b.last.text, href: k === w.key ? `#/b/${encodeURIComponent(k)}` : `#/p/${encodeURIComponent(k)}/board` }); }
  for (const d of decsFor(ids)) items.push({ at: d.at, kind: t('决定'), who: d.by === 'user' ? t('你') : d.name, text: decText(d), href: `#/s/${encodeURIComponent(d.sid)}/report` });
  for (const [sid, r] of Object.entries(S.reports || {})) if (ids.has(sid) && r.r) for (const x of (r.r.refs || []).slice(0, 2)) items.push({ at: r.at, kind: t('产出'), who: r.name, text: x, href: `#/s/${encodeURIComponent(sid)}/report` });
  items.sort((a, b) => b.at - a.at);
  return items.length ? `<div class="feed">${items.slice(0, 12).map(i => `<a class="fi" href="${i.href}"><span class="k">${i.kind}${i.where ? ' · ' + esc(i.where) : ''}</span><span class="t"><b>${esc(i.who)}</b>${t('：')}${esc(String(i.text).replace(/\s+/g, ' ').slice(0, 160))}</span><time>${clock(i.at)}</time></a>`).join('')}</div>`
    : `<div class="calm">${t('这个工作区还没有讨论、决定或产出。')}</div>`;
}
// what the workspace is doing: its sessions grouped by the thing they work on (by the assistant, from their summaries;
// one it has not placed stands alone), those that need you first, then the busy ones, then the latest
function dgRows(on, d) {
  const by = new Map(on.map(s => [s.id, s])), seen = new Set(), rows = [];
  for (const x of (d && d.items) || []) {
    const ss = x.sessions.map(id => by.get(id)).filter(s => s && !seen.has(s.id));
    ss.forEach(s => seen.add(s.id));
    if (ss.length) rows.push({ thing: x.thing, now: x.now, ss });
  }
  for (const s of on) if (!seen.has(s.id)) rows.push({ thing: titleOf(s), now: s.summary || '', ss: [s] });
  for (const r of rows) { r.ss.sort((a, b) => ORDER(a) - ORDER(b) || (b.at || 0) - (a.at || 0)); r.at = Math.max(...r.ss.map(s => s.at || 0)); }
  return rows.sort((a, b) => ORDER(a.ss[0]) - ORDER(b.ss[0]) || b.at - a.at);
}
function dgRow(r) {
  const own = s => s.branch && s.work && (projOf(s.project) || {}).path !== s.work;  // (its own worktree: its branch says what it is on)
  const ps = [...new Set(r.ss.map(s => (projOf(s.project) || {}).name).filter(Boolean))], brs = [...new Set(r.ss.filter(own).map(s => s.branch))];
  const busy = r.ss.some(s => ['working', 'asking'].includes(standing(s)[0]));  // (one at it now: when it last stirred says nothing)
  return `<div class="dg-row"${r.ss.length === 1 ? ` data-go="${esc(r.ss[0].id)}"` : ''}><span class="dot ${standing(r.ss[0])[0]}"></span>
    <div class="t"><div class="top"><b>${esc(r.thing)}</b>${ps.length ? `<span class="where">${esc(ps.join(' · '))}${brs.length ? ` · ${I.branch}${esc(brs.join(', '))}` : ''}</span>` : ''}<time${busy ? ' class="on"' : ''}>${busy ? t('进行中') : agoT(r.at)}</time></div>
      ${r.now ? `<p>${esc(r.now)}</p>` : ''}
      <div class="who">${r.ss.map(s => { const [st, label] = standing(s);
        return `<span class="dg-s" data-go="${esc(s.id)}" title="${esc(titleOf(s) + (s.summary ? ' — ' + s.summary : ''))}">${mark(s.kind, st, 'xs')}<b>${esc(s.name)}</b><em class="${st}">${label}${['working', 'asking'].includes(st) ? '' : ' · ' + agoT(s.at)}</em>${webOk(s) ? `<button data-go="${esc(s.id)}" data-tab="term" title="${t('进入它的终端')}">${I.term}</button>` : ''}</span>`; }).join('')}</div></div></div>`;
}
function drawDigest(w) {
  if (!document.hidden) draw('dgwant', [w.key, Math.floor(Date.now() / 60000)], () => fetch('/api/digest?ws=' + encodeURIComponent(w.key), { cache: 'no-store' }).catch(() => {}));  // (kept up to date while it is in view)
  const on = S.sessions.filter(s => s.workspace === w.key && live(s) && !(s.unknown && !s.summary)), g = S.digest || {}, err = (g.errors || {})[w.key] || '';
  const d = on.length > 1 ? (S.digests || {})[w.key] : null, rows = dgRows(on, d), open = quietOpen.has('dg:' + w.key), cut = !open && rows.length > 8 ? rows.length - 6 : 0;  // (one session: nothing to group)
  draw('digest', [w.key, d && d.at, g.busy === w.key, err, open, rows.map(r => [r.thing, r.now, r.ss.map(s => [s.id, standing(s)[0], s.title, s.summary, s.branch, webOk(s)])]), tick()], () => {
    $('#dgSub').textContent = d ? t('助手按在做的事把会话归在一起 · {t}', { t: agoT(d.at) }) + (g.busy === w.key ? t(' · 正在更新') : err ? ' · ' + t('没归成：{m}', { m: err.slice(0, 140) }) : '')
      : g.busy === w.key ? t('助手正在按在做的事把会话归在一起……') : err ? t('没归成：{m}', { m: err.slice(0, 140) }) : rows.length > 1 ? t('助手一会儿按在做的事把会话归在一起；在那之前一个会话一行') : '';
    $('#digest').innerHTML = !rows.length ? `<div class="calm">${t('这个工作区现在没有在跑的会话。')}</div>`
      : `${d && d.headline ? `<p class="dg-head">${I.spark}<span>${esc(d.headline)}</span></p>` : ''}<div class="dg">${(cut ? rows.slice(0, 6) : rows).map(dgRow).join('')}${cut ? `<button class="attn-more" data-quiet="dg:${esc(w.key)}">${chev(false)}${t('还有 {n} 件', { n: cut })}</button>` : open && rows.length > 8 ? `<button class="attn-more" data-quiet="dg:${esc(w.key)}">${chev(true)}${t('收起')}</button>` : ''}</div>`;
  });
}
function renderWs() {
  const key = route.key;
  if (key === '~') {
    const loose = roots(S.sessions).filter(s => !s.workspace);
    $('#crumbs').innerHTML = `${I.chev}<b>${t('不在工作区里')}</b>`;
    draw('wshead', ['~'], () => { $('#wsHead').innerHTML = `<div class="t"><h2>${t('不在工作区里')}</h2><div class="sub"><span>${t('目录不在任何工作区里的会话')}</span></div></div>`; });
    draw('wsbody', [loose.map(s => [s.id, s.state, s.busy_back, (s.jobs || []).length, s.title, s.summary, s.status])], () => { $('#wsBody').innerHTML = loose.length ? `<div class="cards">${loose.map(card).join('')}</div>` : `<div class="calm">${t('现在没有这样的会话。')}</div>`; });
    return;
  }
  const w = wsOf(key);
  if (!w) { draw('wshead', ['none', key], () => { $('#wsHead').innerHTML = `<div class="t"><h2>${t('没有这个工作区')}</h2></div>`; $('#wsBody').innerHTML = `<a class="btn" href="#/">${I.back}${t('回到总览')}</a>`; }); return; }
  const mine = roots(S.sessions).filter(s => s.workspace === w.key && !s.unsaid), on = mine.filter(live), c = k => on.filter(s => standing(s)[0] === k).length + (k === 'working' ? on.filter(s => standing(s)[0] === 'asking').length : 0), b = boardOf(w.key);
  $('#crumbs').innerHTML = `${I.chev}<a href="#/w/${encodeURIComponent(w.key)}">${esc(w.name)}</a>${I.chev}<b>${t(route.tab === 'projects' ? '项目' : route.tab === 'works' ? '工作项' : '仪表盘')}</b>`;
  draw('wshead', [w.key, w.name, w.path, w.projects.length, c('working'), c('waiting') + c('asking') + c('blocked'), c('review'), c('idle'), b && b.unread], () => {
    $('#wsHead').innerHTML = `<span class="wsdot xl" style="--t:${wsColor(w)}">${esc(w.name.slice(0, 1).toUpperCase())}</span><div class="t"><h2>${esc(w.name)}<em>${t('{name} 工作区', { name: '' }).trim()}</em></h2>
        <div class="sub"><span class="nm">${esc(home(w.path))}</span><span>${t('{n} 个项目', { n: w.projects.length })}</span><span>${t('{n} 个工作项在进行', { n: workRows(w).length })}</span></div></div>
      <div class="right"><span class="legend">${[['waiting', '等你', c('waiting') + c('asking') + c('blocked') + c('review')], ['working', '工作中', c('working')], ['idle', '空闲', c('idle')]]
        .map(([k, l, v]) => `<span class="chip"><span class="dot ${k}"></span><b>${v}</b>${t(l)}</span>`).join('')}</span>
        <a class="btn" href="#/b/${encodeURIComponent(w.key)}" title="${t('这个工作区里所有会话都收得到')}">${I.chat}${t('讨论区')}${b && b.unread ? ` · ${big(b.unread)}` : ''}</a><button class="btn" data-newp-ws="${esc(w.key)}">${I.plus}${t('新建会话')}</button></div>`;
  });
  const sig_ = [w.key, route.tab, w.projects, Object.values(S.projects || {}).filter(p => p.workspace === w.key).map(p => [p.key, p.facts && p.facts.at, p.at]),
    mine.map(s => [s.id, s.state, s.busy_back, (s.jobs || []).length, s.status, s.title, s.summary, s.work, s.project, s.stale, s.needs_you, (s.asks || []).length, s.tool, subsOn(s).map(a => [a.id, a.state])]), Object.values(S.boards || {}).map(b => [b.key, b.unread, b.last && b.last.at]), (S.decisions || []).length, Object.keys(S.reports || {}).length, tick(), sig.worksAll, quietOpen.has('cards:' + w.key)];
  if (route.tab === 'projects') {
    draw('wsbody', sig_, () => { $('#wsBody').innerHTML = `<div class="h-title"><h2>${t('项目')}</h2><span class="sub">${t('{n} 个 · 有会话的在前', { n: w.projects.length })}</span></div>${projGrid(w.projects)}`; });
    return;
  }
  if (route.tab === 'works') {
    draw('wsbody', sig_, () => {
      const rows = workRows(w, !!sig.worksAll);
      $('#wsBody').innerHTML = `<div class="h-title"><h2>${t('工作项')}</h2><span class="sub">${t('一个工作项就是一个 worktree 和它的分支；合进 main、删掉 worktree 就不再出现')}</span><div class="right seg"><button data-works-all="" class="${sig.worksAll ? '' : 'on'}">${t('进行中')}</button><button data-works-all="1" class="${sig.worksAll ? 'on' : ''}">${t('全部')}</button></div></div>${worksTable(rows)}`;
    });
    return;
  }
  drawDigest(w);
  { const open = taskListFor(w.key, 500), first = open.slice(0, 6);
    draw('wstasks', [w.key, taskSig(first), open.length, tick()], () => {
      $('#wsTasksSub').textContent = open.length ? tt(`${open.length} 件 · 会话结束了也还在`, `${open.length} · they outlast the sessions`) : '';
      $('#wsTasks').innerHTML = first.length ? `<div class="task-list">${(several => first.map(x => taskRow(x, several)).join(''))(new Set(first.map(taskScopeName)).size > 1)}</div>` : `<div class="calm">${tt('还没有任务。会话在做的事会自动记到这里。', 'No tasks yet. What sessions work on is noted here on its own.')}</div>`;
    }); }
  drawAttn(w.key);
  drawTodoProjects(w.projects);
  draw('wsbody', sig_, () => {
    $('#wsWorks').innerHTML = worksTable(workRows(w));
    const act = on.filter(s => !s.stale);
    $('#wsCardsSub').textContent = act.length ? t('{n} 个', { n: act.length }) : '';
    const all = act.sort((a, b) => ORDER(a) - ORDER(b)), rest = all.slice(12), open = quietOpen.has('cards:' + w.key);
    $('#wsSess').innerHTML = act.length ? `<div class="cards">${all.slice(0, 12).map(card).join('')}</div>`
      + (rest.length ? `<button class="attn-more" data-quiet="cards:${esc(w.key)}">${chev(open)}${open ? tt(`其余 ${rest.length} 个会话，一行一个`, `The other ${rest.length} sessions, one per line`) : tt(`还有 ${rest.length} 个会话`, `${rest.length} more sessions`)}</button>`
        + (open ? `<div class="slist">${rest.map(srow).join('')}</div>` : '') : '')
      : `<div class="calm">${t('这个工作区现在没有会话。点「新建会话」开一个。')}</div>`;
    $('#wsProjSub').textContent = t('{n} 个', { n: w.projects.length });
    $('#wsProj').innerHTML = projGrid(w.projects.slice(0, 12));
    $('#wsFeed').innerHTML = wsFeed(w);
  });
}

// something to get done: the assistant says who of the project's sessions should take it, or to open a new one there
let TREC = null;
async function todoAsk() {
  const text = $('#tText').value.trim();
  if (!text) { $('#tText').focus(); return; }
  const project = $('#tProj').value;
  store.set('deck.todoProj', project);
  $('#tRec').innerHTML = `<div class="rec"><p class="hint">${project ? t('助手在看 {p} 上各个会话在做什么……', { p: esc(projOf(project).name) }) : t('助手在看各个会话在做什么……')}</p></div>`;
  const j = await api('recommend', { text, project }).catch(e => ({ ok: false, msg: e.message }));
  if (!j.ok) { $('#tRec').innerHTML = `<div class="rec"><p class="hint">${esc(j.msg || t('助手没给出建议'))}</p></div>`; return; }
  TREC = { ...j, text };
  const to = j.to && S.sessions.find(x => x.id === j.to.id);
  $('#tRec').innerHTML = `<div class="rec"><h4>${t('助手的建议')}</h4>
    ${to ? `<div class="rec-opt"><div><b>${t('交给「{n}」', { n: esc(j.to.title || j.to.name) })}</b><span>${esc(j.to.name)} · ${esc(standing(to)[1])}</span><p>${esc(j.why)}</p></div><button class="btn" data-trec="queue" title="${t('排队：等它空了，助手再看一遍还要不要做')}">${t('排队')}</button><button class="btn primary" data-trec="say">${sayHow(to) === 'queue' ? t('它这一轮做完就发') : t('发给它')}</button></div>` : ''}
    ${j.new ? `<div class="rec-opt"><div><b>${t('新开一个 {k} 会话', { k: esc(FULL[j.new.kind] || j.new.kind) })}</b><span>${esc(home(j.new.cwd))}${j.new.group ? ' · ' + esc(groupName(j.new.group)) : ''}${j.new.name ? ' · ' + esc(j.new.name) : ''}</span><p>${esc(j.new.why)}</p></div><button class="btn${to ? '' : ' primary'}" data-trec="new">${t('新开并交给它')}</button></div>` : ''}
    ${!to && !j.new ? `<p class="hint">${esc(j.why || t('没找到合适的会话'))}</p>` : ''}</div>`;
}
const todoTask = (s, text, on) => { const scope = s && (s.project || s.workspace); if (scope) api('task', { do: 'add', scope, title: text, ...(on ? { sid: s.id } : {}) }).then(load).catch(() => {}); };  // (what the person hands out stays on the list)
async function takeTodo(which) {
  const r = TREC;
  if (!r) return;
  const j = which === 'say' ? await post('say', { id: r.to.id, text: r.text })
    : which === 'queue' ? await post('queue', { do: 'add', text: r.text, to: r.to.name, mode: 'auto' })
      : await post('new', { kind: r.new.kind, group: r.new.group, mux: muxOf(r.new.group || ''), cwd: r.new.cwd, name: r.new.name, prompt: r.text, task_title: r.text, jump: false });
  if (j && j.ok && which !== 'new' && r.to) todoTask(S.sessions.find(x => x.id === r.to.id), r.text, which === 'say');
  if (j && j.ok) { wordsDone('q:', r.text); if (TREC === r) { if ($('#tRec')) $('#tRec').innerHTML = ''; TREC = null; } }
}

// a Claude Code session's own sub-agents (its Agent tool): how one stands, in a few words
const subsOn = s => (s.subs || []).filter(a => a.state !== 'done');
// (at work: it writes, or nothing says that it ended, on a long command, say)
const subOn = a => a.state === 'working' || (!!a.back && a.state !== 'done');
// what goes on in the background of a session, by the deck's word: the commands and watches it left running, its
// sub-agents at work, and the runs it started that have no window of their own; and the sessions it started whose answer
// it waits for (`asked`), which are sessions of their own and do not end with it
function backOf(s) {
  const up = s && !['gone', 'ended'].includes(s.state);
  // (one that wrote a moment ago after its turn was over, and that the deck does not say goes on: cut off with the turn)
  return up ? { jobs: s.jobs || [], subs: (s.subs || []).filter(a => subOn(a) && (a.back || s.state === 'working')), kids: kidsOf(s).filter(c => (c.sub || c.from) && standing(c)[0] === 'working'), asked: (s.awaits || []).map(id => kOf(id)).filter(Boolean) } : { jobs: [], subs: [], kids: [], asked: [] };
}
const backN = s => { const b = backOf(s); return b.jobs.length + b.subs.length + b.kids.length + b.asked.length; };
const backOwn = s => backN(s) - backOf(s).asked.length;  // (those of them that end with it)
const jobName = j => j.what || j.cmd || tt('一个命令', 'A command');
const jobKind = j => (j.kind === 'watch' ? tt('持续监看', 'Watch') : tt('命令', 'Command'));
function spanT(sec) { sec = Math.max(0, sec); return sec < 3600 ? t('{n} 分钟', { n: Math.max(1, Math.round(sec / 60)) }) : t('{n} 小时', { n: Math.floor(sec / 3600) }); }
function subLabel(a) {
  if (a.state === 'done' && a.stopped) return tt(`中途停了 · ${ago(a.at)}`, `Stopped partway · ${ago(a.at)}`);
  if (a.state === 'done') return tt(`已完成 · 跑了 ${spanT(a.at - a.start)}`, `Finished · ran ${spanT(a.at - a.start)}`);
  if (subOn(a)) return tt(`运行中 · 已跑 ${spanT(Date.now() / 1000 - a.start)}`, `Running · for ${spanT(Date.now() / 1000 - a.start)}`) + (a.state === 'working' ? '' : tt(` · ${spanT(Date.now() / 1000 - a.at)}没有新输出`, ` · nothing new for ${spanT(Date.now() / 1000 - a.at)}`));
  return tt(`没有动静 · ${ago(a.at)}`, `Quiet · ${ago(a.at)}`);
}
const subWho = a => esc(a.type) + (a.model ? ' · ' + esc(a.model) : '');
const subRow = (s, a) => `<div class="kid sub" data-go="${esc(s.id)}" data-tab="sub/${esc(a.id)}" title="${subWho(a)}"><span class="sub-ic ${subOn(a) ? 'working' : a.state}">${I.spark}</span><b>${esc(a.task || a.type)}</b><span>${subLabel(a)}</span></div>`;
function kidRows(s, all) {
  const kids = kidsOf(s), subs = subsOn(s);
  if (!kids.length && !subs.length) return '';
  if (!kids.length) return `<div class="kids">${subs.slice(0, all ? 20 : 3).map(a => subRow(s, a)).join('')}</div>`;
  const shown = all ? kids : kids.slice(0, 3);
  return `<div class="kids">${subs.slice(0, all ? 20 : 3).map(a => subRow(s, a)).join('')}${shown.map(c => { const [st, label] = standing(c); return `<div class="kid" data-go="${esc(c.id)}">${mark(c.kind, st, 'xs')}<b>${esc(titleOf(c))}</b><span>${label} ${ago(c.since)}</span></div>`; }).join('')}${kids.length > shown.length ? `<div class="kid more">${t('还有 {n} 个子 agent', { n: kids.length - shown.length })}</div>` : ''}</div>`;
}
function srow(s) {  // (a session in one line: where there are too many for cards)
  const [st, label] = standing(s), p = projOf(s.project);
  return `<div class="srow" data-go="${esc(s.id)}">${mark(s.kind, st, 'xs')}<b>${esc(titleOf(s))}</b><em class="${st}">${label}</em><span>${esc(s.name)}${p ? ' · ' + esc(p.name) : ''}</span><p>${stopLine(s) ? esc(stopLine(s)) + ' · ' : ''}${esc(s.summary || '')}</p></div>`;
}
function card(s) {
  const [st, label] = standing(s), a = attention(s);
  const k = FULL[s.kind] ? s.kind : 'codex';
  const decs = decsFor(new Set([s.id])).length;
  const tool = s.state === 'working' && s.tool ? `<span class="tool">${esc(toolName(s.tool))}</span>` : '';
  const desc = s.summary || s.said || '';
  const br = s.branch && s.work && (projOf(s.project) || {}).path !== s.work;  // (its own worktree's branch, in place of the decision count)
  return `<article class="card ${k} ${st}" data-go="${esc(s.id)}" data-name="${esc(s.name)}">
    <div class="mk-col">${mark(s.kind, st)}</div>
    <div class="ttl"><b>${esc(titleOf(s))}</b></div>
    <div class="desc${desc ? '' : ' none'}">${esc(desc || (s.silent ? silentText(s) : s.unknown ? t('这个窗口开得比 amail 早，它下次干活就能认出来') : t('还没有总结')))}</div>
    ${stopLine(s) && live(s) ? `<div class="stop-line">${esc(stopLine(s))}</div>` : ''}
    ${s.origin ? `<div class="origin">${I.term}${esc(originT(s.origin))}</div>` : ''}
    ${kidRows(s)}
    ${a && needOf(s) ? `<div class="need ${ATT[a][1]}"><span><b>${st === 'asking' ? t('等你确认') : t(ATT[a][0])}</b>${esc(needOf(s))}</span></div>` : ''}
    <div class="foot"><span class="st ${st}"><i></i>${label} ${ago(s.since)}</span>${tool}${br ? `<span class="br" title="${esc(home(s.work))}">${I.branch}${esc(s.branch)}</span>` : decs ? `<span>${t('{n} 个决定', { n: decs })}</span>` : ''}<span class="nm" title="${esc((s.loc ? `${groupName(s.loc.session)} › ${t('窗格 {n}', { n: s.loc.pane })} · ` : '') + home(s.cwd))}">${esc(s.name)}</span></div>
    ${s.unread ? `<span class="unread" title="${t('还没读的消息')}">${s.unread}</span>` : ''}
    <div class="hover-acts">${webOk(s) ? `<button data-go="${esc(s.id)}" data-tab="term" title="${t('进入它的终端')}">${I.enter}</button>` : ''}<button data-go="${esc(s.id)}" data-tab="report" title="${t('它的报告')}">${I.doc}</button><button data-go="${esc(s.id)}" data-tab="overview" title="${t('回复它')}">${I.reply}</button></div>
  </article>`;
}

// ---------- messages: what the sessions say to each other, and to the person ----------
function renderTalk() {
  draw('cmic', [S.voice && S.voice.on], () => { if ($('#cMic')) $('#cMic').innerHTML = micBtn('composeText'); });
  const talk = S.talk || [], fresh = [];
  for (const m of talk) if (!seenTalk.has(m.key)) { seenTalk.add(m.key); if (!firstTalk) fresh.push(m); }
  firstTalk = false;
  $('#talkSub').textContent = t('今天 {n} 条', { n: talk.filter(m => isToday(m.at)).length });
  const list = talk.filter(m => railTab === 'talk' || m.from === 'user' || m.to === 'user');
  draw('rail', [railTab, list.map(m => m.key), tick()], () => {
    $('#railList').innerHTML = list.length ? list.slice(0, 200).map(m => `
      <div class="m${fresh.includes(m) ? ' fresh' : ''}${m.from === 'user' || m.to === 'user' ? ' mine' : ''}${openMsgs.has(m.key) ? ' open' : ''}" data-msg="${esc(m.key)}" title="${m.via === 'claude' ? t('经 Claude 自带的会话消息') : t('经 amail')}">
        ${face(m.from)}<div><div class="route"><b>${esc(who(m.from))}</b>${I.arrow}<b>${esc(who(m.to))}</b><time>${clock(m.at)}</time></div><div class="txt">${md(m.text)}</div></div>
      </div>`).join('') : `<div class="empty-line">${railTab === 'mine' ? t('还没有和你有关的消息') : t('会话之间还没有说过话')}</div>`;
  });
  const sel = $('#composeTo');
  const opts = ['all', ...S.sessions.filter(s => !['gone', 'ended'].includes(s.state) && !s.unknown).map(s => s.name).sort()];
  if (sel && sel.dataset.opts !== opts.join()) {
    const cur = sel.value;
    sel.innerHTML = opts.map(n => `<option value="${esc(n)}">${n === 'all' ? t('所有会话') : esc(n)}</option>`).join('');
    sel.dataset.opts = opts.join();
    if (opts.includes(cur)) sel.value = cur;
  }
}

// ---------- reports: each session in a few lines (what for, what got done, what was decided, where it stands) ----------
function refLabel(x) {
  let m = x.match(/\/([^/]+)\/-\/merge_requests\/(\d+)/);
  if (m) return `${m[1]} !${m[2]}`;
  if ((m = x.match(/github\.com\/[^/]+\/([^/]+)\/pull\/(\d+)/))) return `${m[1]} #${m[2]}`;
  return x.replace(/^https?:\/\//, '').slice(0, 48);
}
function repCard(s, rep, lean) {
  const k = FULL[s.kind] ? s.kind : 'codex', [st] = standing(s), r = rep && rep.r;
  const tops = (S.topics || []).filter(d => d.sid === s.id).slice(0, 4);
  const busy = (S.reporting || []).includes(s.id);
  const list = (h, xs) => xs && xs.length ? `<h5>${t(h)}</h5><ul>${xs.map(x => `<li>${mdInline(x)}</li>`).join('')}</ul>` : '';
  return `<article class="rep">
    <header>${mark(s.kind, st, 'sm')}<div class="h"><b data-go="${esc(s.id)}" data-tab="report">${esc(titleOf(s))}</b><span>${esc(s.name)}${rep && rep.at ? ` · ${t('{t}前更新', { t: ago(rep.at) })}` : ''}</span></div>
      <button class="btn" data-report="${esc(s.id)}" ${busy ? 'disabled' : ''}>${busy ? t('正在写…') : r ? t('更新') : t('写报告')}</button></header>
    ${r ? `${r.goal ? `<p class="goal">${mdInline(r.goal)}</p>` : ''}
      ${list('做成了', r.done)}
      ${lean ? '' : tops.length ? `<h5>${t('决定')}</h5><ul class="decs">${tops.map(d => `<li>${byMark(d.by)}<span><b>${esc(d.topic)}</b>${t('：')}${mdInline(d.what)}</span></li>`).join('')}</ul>`
        : r.decisions && r.decisions.length ? `<h5>${t('决定')}</h5><ul class="decs">${r.decisions.map(d => `<li>${byMark(d.by)}<span>${mdInline(d.what)}</span></li>`).join('')}</ul>` : ''}
      ${r.now ? `<h5>${t('现在')}</h5><p>${mdInline(r.now)}</p>` : ''}
      ${list('接下来', r.next)}
      ${r.refs && r.refs.length ? `<h5>${t('产出')}</h5><div class="refs">${r.refs.map(refChip).join('')}</div>` : ''}`
    : `<p class="hint">${busy ? t('正在读它的对话，大约半分钟。') : t('还没有报告。')}</p>`}
  </article>`;
}
const refChip = x => /^https?:\/\//.test(x) ? `<a href="${esc(x)}" target="_blank" rel="noopener noreferrer">${esc(refLabel(x))}</a>` : `<code>${esc(x)}</code>`;
const byMark = by => `<span class="by ${by === 'user' ? 'user' : 'agent'}">${by === 'user' ? t('你') : 'AI'}</span>`;
// ---------- a session's story: its timeline cut at your words, and what was settled, by topic ----------
const STORY = {};  // (session id -> its story as last fetched)
let tlAll = false, wantTurn = 0;  // (the whole timeline, not its last 30 turns; a turn to scroll to once drawn)
function storyOf(s) {  // (fetched again once the deck has a newer one; asking for one it lacks makes the deck build it)
  const have = STORY[s.id], meta = (S.stories || {})[s.id];
  if (!have || (!have.loading && meta && (have.at || 0) < meta[1])) {
    STORY[s.id] = { turns: [], topics: [], ...(have || {}), loading: true };
    fetch('/api/story?id=' + encodeURIComponent(s.id), { cache: 'no-store' }).then(r => r.json())
      .then(j => { STORY[s.id] = j; render(); }).catch(() => { STORY[s.id].loading = false; });
  }
  return STORY[s.id];
}
const storyBusy = (s, st) => (S.storying || []).includes(s.id) || !!(st && (st.left || st.asked || st.busy));
function dayOf(ts) {
  const d = new Date(ts * 1000), n = new Date(), y = new Date(n - 864e5);
  return d.toDateString() === n.toDateString() ? t('今天') : d.toDateString() === y.toDateString() ? t('昨天') : d.toLocaleDateString(LANG === 'en' ? 'en-GB' : 'zh-CN', { month: 'short', day: 'numeric' });
}
const hm = ts => new Date(ts * 1000).toLocaleTimeString(LANG === 'en' ? 'en-GB' : 'zh-CN', { hour: '2-digit', minute: '2-digit' });
function topicList(tops) {  // (each topic: its latest word, who said it and when; why; what it replaced, folded)
  return tops.map(x => `<div class="tp">${byMark(x.by)}<div class="w"><div class="tp-h"><b>${esc(x.topic)}</b>${x.n ? `<a class="tp-at" data-turn="${x.n}" title="${t('在时间线里看')}">${clock(x.at)}</a>` : ''}</div>
    <div class="tp-now">${mdInline(x.now)}</div>${x.why ? `<div class="tp-why">${esc(x.why)}</div>` : ''}${x.was && x.was.length ? `
    <details class="tp-was"><summary>${t('改过 {n} 次', { n: x.was.length })}</summary><ol>${x.was.map(w => `<li>${esc(w)}</li>`).join('')}</ol></details>` : ''}</div></div>`).join('');
}
function decPanel(s, st, all) {  // (what was settled, by topic; before its story is there, the decisions as noted)
  const tops = (st && st.topics) || [], raw = (S.decisions || []).filter(d => d.sid === s.id), busy = storyBusy(s, st), cut = all ? tops.length : 6;
  return `<div class="panel"><h4>${t('决定')}<span class="r hint">${busy ? t('正在整理…') : tops.length ? t('{n} 个主题', { n: tops.length }) : ''}</span></h4>${tops.length ? `
    <div class="tp-list">${topicList(tops.slice(0, cut))}</div>${all ? '' : `<button class="btn tp-more" data-tab-go="report">${tops.length > cut ? t('全部 {n} 个，和时间线', { n: tops.length }) : t('看时间线')}</button>`}`
    : raw.length ? `<div class="d-list">${raw.slice(-6).reverse().map(d => `<div class="dec">${byMark(d.by)}<div class="w">${esc(d.what)}</div><time>${clock(d.at)}</time></div>`).join('')}</div>
      <div class="hint">${t('还没按主题整理好，先列最近记下的。整理好后，同一件事只留现在算数的结论。')}</div>`
    : `<div class="hint">${busy ? t('正在读它的对话，把拍板的事按主题整理。') : t('还没有记下决定。会话里拍板的事会按主题整理在这里。')}</div>`}</div>`;
}
function timeline(s, st) {  // (newest first, by day: what you asked, what got done, what was settled, what came out)
  const turns = (st && st.turns) || [], busy = storyBusy(s, st), left = (st && st.left) || 0;
  const head = `<div class="panel tl-panel"><h4>${t('时间线')}<span class="r hint">${left ? t('正在整理，还有 {n} 段', { n: left }) : busy ? t('正在整理…') : turns.length ? t('{n} 段 · 按你说的话分段', { n: turns.length }) : ''}</span></h4>`;
  if (!turns.length) return head + `<div class="hint">${busy || (st && st.loading) ? t('正在读它的对话，按你的每次要求分段整理；长的对话要几分钟。') : t('还没有时间线。')}</div></div>`;
  const list = turns.map((x, i) => ({ ...x, n: i + 1 })).reverse(), shown = tlAll ? list : list.slice(0, 30);
  let day = '';
  const rows = shown.map(x => {
    const d = x.at ? dayOf(x.at) : '', h = d && d !== day ? `<div class="tl-day">${d}</div>` : '';
    day = d || day;
    return h + `<div class="tl" id="turn-${x.n}"><time>${x.at ? hm(x.at) : ''}</time><div class="tl-b">
      <div class="tl-ask" title="${esc(x.words)}">${esc(x.ask)}${x.more ? `<span class="tl-more">${t('+{n} 条补充', { n: x.more })}</span>` : ''}</div>${x.done.length ? `
      <ul class="tl-done">${x.done.map(d => `<li>${mdInline(d)}</li>`).join('')}</ul>` : ''}${x.decided.map(d => `
      <div class="tl-dec">${byMark(d.by)}<span>${mdInline(d.what)}${d.why ? `<em>${t('：')}${esc(d.why)}</em>` : ''}</span></div>`).join('')}${x.out.length ? `
      <div class="refs">${x.out.map(refChip).join('')}</div>` : ''}</div></div>`;
  }).join('');
  return head + `<div class="tl-list">${rows}</div>${list.length > 30 ? `<button class="btn" data-tl-all>${tlAll ? t('只看最近 30 段') : t('还有更早的 {n} 段', { n: list.length - 30 })}</button>` : ''}</div>`;
}
function drawReport(s) {
  const st = storyOf(s), rep = (S.reports || {})[s.id];
  draw('tab', ['report', s.id, rep && rep.at, S.reporting, S.storying, st && [st.at, st.left, st.busy, st.asked, st.loading], s.title, s.state, tlAll, tick()], () => {
    $('#tabBody').innerHTML = `<div class="s-body"><div class="s-grid rep-grid"><div>${timeline(s, st)}</div><div><div class="rep-one">${repCard(s, rep, true)}</div>${decPanel(s, st, true)}</div></div></div>`;
  });
  const el = wantTurn && $('#turn-' + wantTurn);
  if (el) { el.scrollIntoView({ block: 'center' }); el.classList.add('flash'); wantTurn = 0; }
}
// what was settled on some sessions: the latest word per topic where a story has it, else the decisions as noted
function decsFor(ids) {
  const told = new Set((S.topics || []).filter(d => ids.has(d.sid)).map(d => d.sid));
  return [...(S.topics || []).filter(d => ids.has(d.sid)), ...(S.decisions || []).filter(d => ids.has(d.sid) && !told.has(d.sid))].sort((a, b) => (b.at || 0) - (a.at || 0));
}
const decText = d => d.topic ? `${d.topic}${t('：')}${d.what}` : d.what;
// ---------- tasks: what the projects work through; sessions come and go on them ----------
const TASK_LOOK = { needs: ['等你', 'Needs you'], working: ['进行中', 'Under way'], paused: ['待继续', 'To pick up'], todo: ['待办', 'To do'], backlog: ['搁置', 'Put aside'], done: ['做完了', 'Done'], dropped: ['不做了', 'Dropped'] };
const TASK_RANK = { needs: 0, working: 1, paused: 2, todo: 3, backlog: 4, done: 5, dropped: 6 };
const taskOpen = x => !['done', 'dropped', 'backlog'].includes(x.shown);  // (still to be done: not ended, and not put aside)
// (the person's own tasks, the built-in plugin `todo`, take the page 「任务」; what the agents note of their own work is a
// page beside it then: under a name of its own, thinner, and not saying what waits on the person, which the session's own
// prompt says. `thin`; its `name`; `acts`: what a row offers for the person's list, drawn anew when `sig` changes; `session`:
// what stands for them on a session's side panel. With no such plugin all of this is as it was)
const TASKX = { thin: false, name: () => tt('任务', 'Tasks'), acts: () => '', sig: () => 0, session: () => '', fill: () => {}, place: () => '', space: () => '', count: () => 0 };
const taskOrder = (a, b) => (TASKX.thin ? 0 : TASK_RANK[a.shown] - TASK_RANK[b.shown]) || b.at - a.at;
const taskIn = (x, key) => { const p = key && x.scope !== key && projNoted(x.scope); return !key || x.scope === key || (!!p && (p.key === key || p.workspace === key)); };
const taskLabel = k => (k === 'needs' && TASKX.thin ? tt('等回答', 'Awaits an answer') : tt(...TASK_LOOK[k]));
const taskAgo = ts => { const a = ago(ts); return a === t('刚刚') ? a : tt(`${a}前`, `${a} ago`); };
const taskLinked = l => { const s = l.live && (S.sessions || []).find(x => x.id === l.sid); return s ? standing(s) : [l.live ? l.st : 'ended', '']; };
const TASK_WORDS = { todo: ['待办', 'to do'], doing: ['在做', 'under way'], waiting: ['等你', 'needs you'], backlog: ['搁置', 'put aside'], done: ['做完了', 'done'], dropped: ['不做了', 'dropped'] };
function taskLogText(w) {  // (kept in one language, said in the page's)
  if (w === 'added') return tt('记下了', 'added');
  if (w === 'archived') return tt('归档了', 'archived');
  if (w === 'out of the archive') return tt('取消归档', 'brought back from the archive');
  if (w.startsWith('merged in: ')) return tt('并入了：', 'merged in: ') + w.slice(11);
  const m = w.match(/^(\w+) → (\w+)(: .*)?$/);
  return m && TASK_WORDS[m[1]] && TASK_WORDS[m[2]] ? `${tt(...TASK_WORDS[m[1]])} → ${tt(...TASK_WORDS[m[2]])}${m[3] ? tt('：', ': ') + m[3].slice(2) : ''}` : w;
}
const taskSig = l => l.map(x => [x.id, x.shown, x.title, x.now, x.next, x.at, x.archived, x.orphan, x.sessions.map(s => [s.name, s.st, s.live])]);
// (what a row offers without opening it: put aside what is not being done, put away what is over or put aside, bring back what was put away)
const taskActs = x => (x.archived ? `<button type="button" class="task-do" data-task-unarchive="${esc(x.id)}">${tt('取消归档', 'Bring back')}</button>`
  : taskOpen(x) ? `<button type="button" class="task-do" data-task-aside="${esc(x.id)}" title="${tt('不在做，也不等谁：先放一边', 'Nobody is on it and it waits on nobody: put it aside')}">${tt('搁置', 'Put aside')}</button>`
    : `<button type="button" class="task-do" data-task-archive="${esc(x.id)}" title="${tt('收进归档，各处的列表里不再出现', 'Into the archive, out of the lists')}">${tt('归档', 'Archive')}</button>`);
function taskRow(x, where) {
  const on = x.sessions.filter(l => l.live), ended = x.sessions.length - on.length;
  return `<article class="task ${x.shown}${x.archived ? ' archived' : ''}" data-task="${esc(x.id)}">
    <div class="task-head"><span class="task-st"><i></i>${taskLabel(x.shown)}</span><b>${esc(x.title)}</b>${where ? `<span class="task-where">${esc(taskScopeName(x))}</span>` : ''}${x.archived ? `<span class="task-where">${tt('已归档', 'Archived')}</span>` : ''}${TASKX.acts(x)}${taskActs(x)}<time>${taskAgo(x.at)}</time></div>
    ${x.now ? `<p class="task-now">${esc(x.now)}</p>` : ''}
    ${x.next && taskOpen(x) ? `<p class="task-next"><em>${tt('接着做', 'Next')}</em>${esc(x.next)}</p>` : ''}
    ${on.length || ended ? `<div class="task-foot">${on.map(l => `<a class="task-sess" data-go="${esc(l.sid)}" title="${esc(l.title || l.name)}">${mark(l.kind, taskLinked(l)[0], 'sm')}<span>${esc(l.name)}</span><em>${esc(taskLinked(l)[1])}</em></a>`).join('')}${ended ? `<span class="task-ended">${tt(`${ended} 个会话已结束`, `${ended} session${ended > 1 ? 's' : ''} ended`)}</span>` : ''}</div>` : ''}
  </article>`;
}
const taskMini = x => `<div class="task-mini ${x.shown}" data-task="${esc(x.id)}"><span class="task-st"><i></i></span><div><b>${esc(x.title)}</b><p>${esc(taskOpen(x) && x.next ? x.next : x.now || taskLabel(x.shown))}</p></div></div>`;
const taskScopeName = x => { const p = projNoted(x.scope), w = p ? wsOf(p.workspace) : wsOf(x.scope); return (p || w || {}).name || x.scope_name || x.scope; };
function taskGroups(list) {
  if (TF.group === 'status' && !TASKX.thin) {  // (by how they stand, as a board reads top to bottom: each row says where it belongs)
    return Object.keys(TASK_RANK).map(k => [k, list.filter(x => x.shown === k).sort((a, b) => b.at - a.at)]).filter(([, l]) => l.length).map(([k, l]) =>
      `<section class="grp"><div class="grp-head"><h3><span class="task-st ${k}"><i></i>${taskLabel(k)}</span></h3><span class="meta"><span>${tt(`${l.length} 件`, `${l.length}`)}</span></span></div>
      <div class="task-list">${l.map(x => taskRow(x, true)).join('')}</div></section>`).join('');
  }
  const by = new Map();
  for (const x of list.slice().sort(taskOrder)) { const k = (projNoted(x.scope) || { key: x.scope }).key; if (!by.has(k)) by.set(k, []); by.get(k).push(x); }
  return [...by.entries()].sort((a, b) => taskOrder(a[1][0], b[1][0])).map(([k, l]) => {
    const p = projOf(k), w = p ? wsOf(p.workspace) : wsOf(k), name = (p || w || {}).name || l[0].scope_name || k;
    const left = l.filter(taskOpen).length;
    return `<section class="grp"><div class="grp-head"><h3>${p ? `<a href="#/p/${encodeURIComponent(k)}">${esc(name)}</a>` : w ? `<a href="#/w/${encodeURIComponent(k)}">${esc(name)}</a>` : esc(name)}</h3>
      <span class="meta">${p && w ? `<span>${esc(w.name)}</span>` : w ? `<span>${tt('工作区本身', 'The workspace itself')}</span>` : ''}${left ? `<span>${tt(`${left} 件没做完`, `${left} open`)}</span>` : ''}</span></div>
      <div class="task-list">${l.map(x => taskRow(x)).join('')}</div></section>`;
  }).join('');
}
function taskScopes(chosen) {
  return ((S && S.workspaces) || []).map(w => `<optgroup label="${esc(w.name)}"><option value="${esc(w.key)}"${chosen === w.key ? ' selected' : ''}>${esc(w.name)} · ${tt('工作区本身', 'the workspace itself')}</option>
    ${(w.projects || []).map(k => projOf(k)).filter(Boolean).map(p => `<option value="${esc(p.key)}"${chosen === p.key ? ' selected' : ''}>${esc(p.name)}</option>`).join('')}</optgroup>`).join('');
}
const taskNewForm = scope => `<form class="task-new" data-task-new="${esc(scope || '')}" autocomplete="off"><input class="field" name="title" placeholder="${tt('要推进的一件事，说清楚做成什么样算完', 'Something to get done, and what done looks like')}">${scope ? '' : `<select class="field" name="scope" aria-label="${tt('放在哪个项目', 'Which project')}">${taskScopes(store.get('deck.taskScope', ''))}</select>`}<button class="btn" type="submit">${I.plus}${tt('记下', 'Add')}</button></form>`;
let TF = { show: 'open', q: '', found: null, asked: 0, timer: 0, group: store.get('deck.taskGroup', 'scope') === 'status' ? 'status' : 'scope' };
async function taskFetch() {
  const n = ++TF.asked;
  const j = await fetch(`/api/tasks?closed=1${TF.show === 'archived' && !TF.q ? '&archived=1' : ''}&q=` + encodeURIComponent(TF.q), { cache: 'no-store' }).then(r => r.json()).catch(() => ({ tasks: [] }));
  if (n !== TF.asked) return;  // (asked since for another list, or by other words: this is not what is looked at)
  TF.found = j.tasks || [];
  sig.tasklist = null;
  if (route.name === 'tasks' && $('#taskSub')) renderTasks();
}
function renderTasks() {
  const key = route.scope || '', live = (S.tasks || []).filter(x => taskIn(x, key)), n = k => live.filter(x => x.shown === k).length, open = live.filter(taskOpen), thin = TASKX.thin;
  if (thin && !['open', 'closed', 'archived'].includes(TF.show)) TF.show = 'open';
  draw('tasktabs', [key, TF.show, TF.group, ['needs', 'working', 'paused', 'todo', 'backlog'].map(n), open.length, thin, LANG], () => {
    $('#taskSub').textContent = thin ? tt('agent 干活时自己记的：现状、接着做什么、定下来的事。结束 7 天、搁置 30 天后自动归档。', 'What agents note as they work: where each thing stands, what comes next, what was settled. Archived 7 days after it ends, or after 30 put aside.') : tt('会话结束了它们还在：现状、接着做什么、定下来的事都留在这里', 'They outlast the sessions: where each stands, what comes next and what was settled stay here');
    $('#taskTabs').innerHTML = thin ? [['open', tt('没做完', 'Open')], ['closed', tt('结束和搁置的', 'Ended or put aside')], ['archived', tt('已归档', 'Archived')]].map(([k, l]) => `<button type="button" data-task-show="${k}" class="${TF.show === k ? 'on' : ''}">${l}</button>`).join('') : [['open', tt('没做完', 'Open'), open.length], ['needs', taskLabel('needs'), n('needs')], ['working', taskLabel('working'), n('working')], ['paused', taskLabel('paused'), n('paused')], ['todo', taskLabel('todo'), n('todo')],
      ['backlog', taskLabel('backlog'), n('backlog')], ['closed', tt('已结束', 'Ended'), 0], ['archived', tt('已归档', 'Archived'), 0]]
      .map(([k, l, c]) => `<button type="button" data-task-show="${k}" class="${TF.show === k ? 'on' : ''}">${l}${c ? ` <b>${c}</b>` : ''}</button>`).join('')
      + `<span class="task-group" role="group" aria-label="${tt('怎么归类', 'Grouped by')}"><button type="button" data-task-group="scope" class="${TF.group === 'scope' ? 'on' : ''}">${tt('按项目', 'By project')}</button><button type="button" data-task-group="status" class="${TF.group === 'status' ? 'on' : ''}">${tt('按状态', 'By state')}</button></span>`;
  });
  draw('taskscope', [(S.workspaces || []).map(w => [w.key, w.name, w.projects])], () => { const sel = $('.task-new select'); if (sel && document.activeElement !== sel) sel.innerHTML = taskScopes(store.get('deck.taskScope', '')); });
  const wide = TF.q || TF.show === 'closed' || TF.show === 'archived';
  const base = wide ? (TF.found || []).filter(x => taskIn(x, key)) : live;
  const list = TF.q ? base : TF.show === 'archived' ? base.filter(x => x.archived) : TF.show === 'closed' ? base.filter(x => (thin ? ['done', 'dropped', 'backlog'] : ['done', 'dropped']).includes(x.shown) && !x.archived) : TF.show === 'open' ? base.filter(taskOpen) : base.filter(x => x.shown === TF.show);
  // (the tidying at hand: what waits on the person with no session left to hear the answer; what is over or put aside, to put away)
  const orphans = TF.q ? [] : ['open', 'needs'].includes(TF.show) ? list.filter(x => x.orphan) : [], away = TF.q ? [] : ['backlog', 'closed'].includes(TF.show) ? list : [];
  draw('tasktidy', [key, TF.show, TF.q, orphans.map(x => x.id), away.map(x => x.id), thin, LANG], () => {
    const box = $('#taskTidy');
    if (!box) return;
    if (thin) { box.innerHTML = ''; return; }
    box.innerHTML = (orphans.length ? `<div class="task-tidy"><span>${tt(`有 ${orphans.length} 件在等你，但已经没有会话在等这个回答了。`, `${orphans.length} wait${orphans.length > 1 ? '' : 's'} on you with no session left to hear the answer.`)}</span><button type="button" class="btn" data-task-bulk="aside" data-ids="${esc(orphans.map(x => x.id).join(' '))}">${tt('都移到搁置', 'Put them aside')}</button></div>` : '')
      + (away.length ? `<div class="task-tidy"><span>${TF.show === 'backlog' ? tt('搁置的：不在做，也不等谁。要用时在任务里改回状态。', 'Put aside: nobody is on them and they wait on nobody. Set a state on one to take it up again.') : tt('已结束的：做完了的和不做了的。', 'Ended: done and dropped.')}</span><button type="button" class="btn" data-task-bulk="archive" data-ids="${esc(away.map(x => x.id).join(' '))}">${tt(`这 ${away.length} 件都归档`, `Archive these ${away.length}`)}</button></div>` : '')
      + (TF.q ? '' : `<p class="task-rule">${tt('自动整理：等你超过 7 天、又没有会话在做的任务会移到搁置；结束 7 天、搁置 30 天后归档。归档的不再出现在各处的列表里，这里和搜索里还找得到。', 'Tidied automatically: a task that waited on you for 7 days with no session on it is put aside; one ended for 7 days, or put aside for 30, is archived. Archived tasks leave the lists; they are still here and in the search.')}</p>`);
  });
  draw('tasklist', [key, TF.show, TF.q, TF.group, taskSig(list), tick(), thin, TASKX.sig(), LANG], () => {
    $('#taskList').innerHTML = taskGroups(list) || `<div class="calm">${TF.q ? tt('没有提到这个的任务。', 'No task mentions that.') : thin && TF.show !== 'archived' ? tt('这里还没有。会话在做的事会自动记到这里。', 'Nothing here yet. What sessions work on is noted here on its own.') : TF.show === 'open' ? tt('这里还没有没做完的任务。会话在做的事会自动记到这里，也可以自己写一件。', 'No open tasks here yet. What sessions work on is noted here on its own, or add one yourself.') : TF.show === 'archived' ? tt('归档里还没有任务。', 'Nothing is archived yet.') : tt('现在没有这种状态的任务。', 'No task in this state now.')}</div>`;
  });
}
let TP = null;
async function openTask(id) {
  const j = await fetch('/api/task?id=' + encodeURIComponent(id), { cache: 'no-store' }).then(r => r.json()).catch(e => ({ ok: false, msg: e.message }));
  if (!j.ok) { toast(j.msg || tt('打不开这个任务', 'Could not open this task'), false); return; }
  TP = j.task;
  closeOverlays();
  $('#taskPanel').hidden = false;
  drawTaskPanel();
}
function drawTaskPanel() {
  const x = TP, p = projNoted(x.scope), near = s => (s.workspace === x.scope || (p && (s.project === p.key || s.workspace === p.workspace)) ? 0 : 1);
  const can = roots(S.sessions).filter(live).filter(s => !x.sessions.some(l => l.live && l.name === s.name)).sort((a, b) => near(a) - near(b) || (b.at || 0) - (a.at || 0));
  const STATES = [['todo', '待办', 'To do'], ['doing', '在做', 'Under way'], ['waiting', '等你', 'Needs you'], ['backlog', '搁置', 'Put aside'], ['done', '做完了', 'Done'], ['dropped', '不做了', 'Dropped']];
  $('#taskBody').innerHTML = `<div class="tkp">
    <input class="field tkp-title" id="tpTitle" value="${esc(x.title)}" aria-label="${tt('任务名', 'Task name')}">
    <div class="tkp-meta"><span class="task-st ${x.shown}"><i></i>${taskLabel(x.shown)}${x.shown === 'paused' ? ` · ${tt('现在没有会话在做', 'No session is on it now')}` : ''}</span><span>${esc(x.scope_name || '')}</span><span>${tt(`${taskAgo(x.at)}更新`, `updated ${taskAgo(x.at)}`)}</span><code>${esc(x.id)}</code></div>
    <div class="seg tkp-states">${STATES.map(([k, a, b]) => `<button type="button" data-tp-status="${k}" class="${x.status === k ? 'on' : ''}">${tt(a, b)}</button>`).join('')}</div>
    <label class="tkp-l" for="tpNow">${tt('现状', 'Where it stands')}</label><textarea class="field" id="tpNow" rows="2">${esc(x.now)}</textarea>
    <label class="tkp-l" for="tpNext">${tt('接着做', 'Next')}</label><textarea class="field" id="tpNext" rows="2">${esc(x.next)}</textarea>
    <h5>${tt('让谁来做', 'Who does it')}</h5>
    <div class="tkp-do"><button type="button" class="btn primary" data-tp-new>${I.plus}${tt('开新会话来做', 'In a new session')}</button>
      ${can.length ? `<select class="field" id="tpSess" aria-label="${tt('选一个现有会话', 'Pick a session')}">${can.map(s => `<option value="${esc(s.id)}">${esc(s.name)}${titleOf(s) !== s.name ? ' · ' + esc(titleOf(s)) : ''} · ${esc(standing(s)[1])}</option>`).join('')}</select>
      <button type="button" class="btn" data-tp-give title="${tt('关联上，并把任务发给它', 'Link it and send it the task')}">${tt('交给它', 'Give it')}</button>
      <button type="button" class="btn" data-tp-link title="${tt('只记下它在做这件事，不发消息', 'Only note that it works on this; nothing is sent')}">${tt('只关联', 'Only link')}</button>` : ''}</div>
    ${x.sessions.length ? `<h5>${tt('做过它的会话', 'Sessions on it')}</h5><div class="tkp-rows">${x.sessions.map(l => `<div class="tkp-s">${mark(l.kind, taskLinked(l)[0], 'sm')}<div>${l.live ? `<a data-tp-go="${esc(l.sid)}"><b>${esc(l.name)}</b></a><span>${esc(taskLinked(l)[1])}</span>` : `<b>${esc(l.name)}</b><span>${tt('已结束', 'ended')}</span>`}${l.resume ? `<code>${esc(l.resume)}</code>` : ''}</div><button type="button" class="link" data-tp-unlink="${esc(l.name)}">${tt('不再关联', 'Unlink')}</button></div>`).join('')}</div>` : ''}
    ${x.decisions.length ? `<h5>${tt('定下来的事', 'What was settled')}</h5><div class="d-list">${x.decisions.slice().reverse().map(d => `<div class="dec">${byMark(d.by)}<div class="w">${d.topic ? `<b>${esc(d.topic)}</b> ` : ''}${esc(d.what)}</div><time>${clock(d.at)}</time></div>`).join('')}</div>` : ''}
    ${x.results.length ? `<h5>${tt('产出', 'Results')}</h5><div class="refs">${x.results.slice().reverse().map(r => /^https?:\/\//.test(r) ? `<a href="${esc(r)}" target="_blank" rel="noopener noreferrer">${esc(refLabel(r))}</a>` : `<span>${esc(r)}</span>`).join('')}</div>` : ''}
    ${x.log.length ? `<h5>${tt('经过', 'What happened')}</h5><div class="tkp-log">${x.log.map(l => `<div><time>${clock(l.at)}</time><b>${esc(l.who === 'person' ? tt('你', 'You') : l.who === 'summary' ? tt('助手', 'Assistant') : l.who === 'deck' ? tt('自动整理', 'Tidying') : l.who)}</b><span>${esc(taskLogText(l.what))}</span></div>`).join('')}</div>` : ''}
    <div class="tkp-foot"><button type="button" class="link danger" data-tp-delete>${tt('删除这个任务', 'Delete this task')}</button><button type="button" class="btn" data-tp-archive="${x.archived ? 'unarchive' : 'archive'}">${x.archived ? tt('取消归档', 'Bring back from the archive') : tt('归档', 'Archive')}</button><button type="button" class="btn" data-close>${tt('关闭', 'Close')}</button></div></div>`;
}
function taskPanelFor(s) {  // (a session's page: what it works on, and picking one)
  const all = S.tasks || [], on = all.filter(x => taskOpen(x) && x.sessions.some(l => l.name === s.name)), scope = s.project || s.workspace;
  const rest = all.filter(x => taskOpen(x) && !on.includes(x) && (x.scope === scope || (s.workspace && taskIn(x, s.workspace)))).sort(taskOrder);
  return `<div class="panel"><h4>${TASKX.name()}<span class="r"><a class="lnk" href="#/tasks${scope ? '/' + encodeURIComponent(scope) : ''}">${tt('全部', 'All')}</a></span></h4>
    ${on.length ? on.map(taskMini).join('') : `<div class="hint">${tt('还没关联任务。它自己可以用 amail task 记，助手也会从总结里补上。', 'No task linked yet. It can note its own with amail task, and the assistant fills in from its summaries.')}</div>`}
    ${rest.length ? `<div class="inline tkp-pick"><select class="field" id="stPick" aria-label="${tt('选一个任务', 'Pick a task')}">${rest.map(x => `<option value="${esc(x.id)}">${esc(x.title)}</option>`).join('')}</select><button type="button" class="btn" data-st-link="${esc(s.id)}">${tt('关联', 'Link')}</button></div>` : ''}</div>`;
}
const taskListFor = (s, n) => (S.tasks || []).filter(x => taskOpen(x) && (x.scope === s || taskIn(x, s))).sort(taskOrder).slice(0, n);

function renderReports() {
  const reps = S.reports || {};
  const list = roots(S.sessions).filter(s => !s.stale && (reps[s.id] || (!['gone', 'ended'].includes(s.state) && !(s.unknown && !s.summary))));
  draw('reports', [Object.entries(reps).map(([k, v]) => [k, v.at]), S.reporting, list.map(s => [s.id, s.title, s.state, s.busy_back, (s.jobs || []).length, s.status]), tick()], () => {
    const by = new Map();
    for (const s of list) { const k = s.project || (s.workspace ? 'self:' + s.workspace : '~'); if (!by.has(k)) by.set(k, []); by.get(k).push(s); }
    const name = k => k.startsWith('self:') ? `${(wsOf(k.slice(5)) || {}).name || ''} · ${t('工作区本身')}` : k === '~' ? t('不在工作区里') : (projOf(k) || {}).name || k;
    $('#repSub').textContent = t('{n} 份 · 会话有新进展时自动更新，最多半小时一次', { n: list.filter(s => reps[s.id]).length });
    $('#repList').innerHTML = [...by.keys()].map(k => `<section class="grp"><div class="grp-head"><h3>${projOf(k) ? `<a href="#/p/${encodeURIComponent(k)}">${esc(name(k))}</a>` : esc(name(k))}</h3></div>
      <div class="reps">${by.get(k).map(s => repCard(s, reps[s.id])).join('')}</div></section>`).join('') || `<div class="empty-line">${t('还没有会话')}</div>`;
  });
}

// ---------- a session ----------
let lastSess = null;  // (the session on screen as last seen: a blip in the deck's view of it does not tear its page down)
function renderSession() {
  let s = S.sessions.find(x => x.id === route.id);
  if (s) lastSess = { s, at: Date.now() };
  else if (lastSess && lastSess.s.id === route.id && Date.now() - lastSess.at < 15000) s = lastSess.s;
  if (!s) {
    draw('hero', ['missing', route.id], () => { $('#hero').innerHTML = `<div class="s-hero"><div class="row"><h1>${t('这个会话已经不在了')}</h1></div><div class="tabs"></div></div>`; $('#tabBody').innerHTML = `<div class="s-body"><a class="btn" href="#/">${I.back}${t('回到总览')}</a></div>`; });
    return;
  }
  const k = FULL[s.kind] ? s.kind : 'codex', [st, label] = standing(s);
  { const w = wsOf(s.workspace), p = projOf(s.project);
    $('#crumbs').innerHTML = (w ? `${I.chev}<a href="#/w/${encodeURIComponent(w.key)}">${esc(w.name)}</a>` : '') + (p ? `${I.chev}<a href="#/p/${encodeURIComponent(p.key)}">${esc(p.name)}</a>` : '')
      + (p && s.work && s.work !== p.path && s.branch ? `${I.chev}<span>${I.branch}${esc(s.branch)}</span>` : '') + `${I.chev}<b>${esc(titleOf(s))}</b>`; }
  draw('hero', [s.id, s.name, st, s.title, s.summary, s.loc, s.cwd, s.project, s.branch, sessTab, tick(), stopLine(s)], () => {
    $('#hero').innerHTML = `<div class="s-hero ${k}">
      <div class="row">${mark(s.kind, st, 'lg')}<div style="min-width:0"><h1>${esc(titleOf(s))}</h1>
        <div class="sub"><span class="nm">${esc(s.name)}</span>${projOf(s.project) ? `<a class="pj-link" href="#/p/${encodeURIComponent(s.project)}">${I.folder}${esc(projOf(s.project).name)}${s.branch && s.work !== projOf(s.project).path ? ` / ${esc(s.branch)}` : ''}</a>` : ''}${parentOf(s) ? `<span>${t('由 {n} 启动', { n: `<a data-go="${esc(parentOf(s).id)}">${esc(parentOf(s).name)}</a>` })}</span>` : s.origin && !s.loc ? `<span>${esc(originT(s.origin))}</span>` : ''}<span>${FULL[s.kind] || esc(s.kind)}</span><span>${label} · ${ago(s.since)}</span>${stopLine(s) ? `<span class="stop-line">${esc(stopLine(s))}</span>` : ''}${s.loc ? `<span>${esc(groupName(s.loc.session))} › ${t('窗格 {n}', { n: esc(s.loc.pane) })}</span>` : ''}<span title="${esc(s.cwd || '')}">${esc(home(s.cwd))}</span></div></div>
      </div>
      <nav class="tabs">${[['overview', '概览'], ['report', '报告'], ['chat', '对话'], ['term', '终端'], ['msgs', '消息']].map(([x, l]) => `<button data-tab-go="${x}" class="${sessTab === x ? 'on' : ''}">${t(l)}</button>`).join('')}
        <div class="acts"><button class="hbtn" data-act="jump" ${s.loc ? '' : 'disabled'} title="${tt('让这台 Mac 上连着它的终端窗口跳到它的窗格（不在网页里打开）', 'Makes the terminal on this Mac that is attached to it jump to its pane (nothing opens in the page)')}">${I.jump}${tt('在本机终端里切过去', 'Switch to it in my terminal')}</button></div></nav></div>`;
  });
  if (sessTab === 'overview') drawOverview(s, k);
  else if (sessTab === 'report') drawReport(s);
  else if (sessTab === 'chat') drawChat(s, k);
  else if (sessTab === 'sub') drawSub(s, k, route.sub);
  else if (sessTab === 'term') drawTerm(s);
  else drawMsgs(s);
}

// the sessions it started whose answer it waits for, on the phone (a wide window has them in the tab 「后台」)
function askedPanel(s) {
  const all = backOf(s).asked;
  return all.length ? `<div class="panel"><h4>${tt('在等它启动的会话回答', 'Waiting for an answer from')}</h4><div class="kid-list">${all.map(c => { const [st, label] = kStand(c), l = kLive(c); return `
        <div class="kid-row">${mark(c.kind, st, 'sm')}<div${l ? ` data-go="${esc(l.id)}"` : ''}><b>${esc(kTitle(c))}</b><p>${esc(label)}</p></div></div>`; }).join('')}</div></div>` : '';
}
function drawOverview(s, k) {
  const a = attention(s);
  const decs = (S.decisions || []).filter(d => d.sid === s.id), st = storyOf(s);
  const typing = document.activeElement && ['rText', 'rName'].includes(document.activeElement.id);
  if (typing && sig.ov) return drawSay(s);
  draw('ov', [s.id, s.summary, s.needs_you, s.waiting_for, a, asksSig(s), s.said, s.loc, s.cwd, s.home, s.session, decs.length, st && [st.at, st.left, st.busy, st.asked], (S.storying || []).includes(s.id), s.summary_at && Math.floor(s.summary_at / 30), tick(), kidsOf(s).map(c => [c.id, c.state, c.busy_back, (c.jobs || []).length, c.status, c.summary]), (s.subs || []).map(x => [x.id, x.state, x.at, x.back]), (s.jobs || []).map(j => j.id), s.busy_back, backOf(s).asked.map(c => [c.id, kTitle(c), kStand(c)]),
    s.project, s.workspace, s.attrib, s.work, s.branch, Object.keys(S.projects || {}).length, taskSig((S.tasks || []).filter(x => taskOpen(x) && (x.scope === (s.project || s.workspace) || x.sessions.some(l => l.name === s.name))))], () => {
    $('#tabBody').innerHTML = `<div class="s-body"><div class="s-grid"><div>
      ${a ? `<div class="need-box ${ATT[a][1]}"><div class="k">${standing(s)[0] === 'asking' ? t('工作中 · 等你确认') : t(ATT[a][0])}</div><p>${esc(needOf(s) || s.summary || '')}</p>${replyBox(s)}</div>`
        : `<div class="panel"><h4>${t('写给它')}</h4>${replyBox(s)}</div>`}
      <div class="panel"><h4>${t('现在在做')}<span class="r hint">${s.summary_at ? t('总结于 {t}前', { t: ago(s.summary_at) }) : ''}</span></h4><div class="now ${k === 'claude' ? 'serif' : k === 'codex' ? 'mono' : ''}">${esc(s.summary || t('还没有总结'))}</div></div>
      ${s.said ? `<div class="panel"><h4>${t('它最后说的话')}</h4><div class="said">${md(s.said)}</div></div>` : ''}
      ${askedPanel(s)}
      ${(s.jobs || []).length ? `<div class="panel"><h4>${tt('后台在跑的命令', 'Commands running in the background')}<span class="r hint">${t('{n} 个', { n: s.jobs.length })}</span></h4><div class="kid-list">${s.jobs.map(j => `
        <div class="kid-row job"><span class="mark sm sub working">${I.term}</span><div><b>${esc(jobName(j))}</b><p>${jobKind(j)} · ${tt(`已跑 ${spanT(Date.now() / 1000 - j.start)}`, `for ${spanT(Date.now() / 1000 - j.start)}`)}</p></div></div>`).join('')}</div></div>` : ''}
      ${kidsOf(s).length || (s.subs || []).length ? `<div class="panel"><h4>${t('它启动的子 agent')}<span class="r hint">${t('{n} 个', { n: kidsOf(s).length + (s.subs || []).length })}</span></h4><div class="kid-list">${(s.subs || []).map(a => `
        <div class="kid-row"><span class="mark sm sub ${subOn(a) ? 'working' : a.state}">${I.spark}</span><div data-go="${esc(s.id)}" data-tab="sub/${esc(a.id)}"><b>${esc(a.task || a.type)}</b><p>${subWho(a)} · ${subLabel(a)}</p></div></div>`).join('')}${kidsOf(s).map(c => { const [st, label] = standing(c); return `
        <div class="kid-row">${mark(c.kind, st, 'sm')}<div data-go="${esc(c.id)}"><b>${esc(titleOf(c))}</b><p>${esc(label)} ${ago(c.since)} · ${esc(c.name)}${c.summary ? ' · ' + esc(c.summary) : ''}</p></div>
          ${kidStop(c)}</div>`; }).join('')}</div></div>` : ''}
    </div><div>
      ${taskPanelFor(s)}
      ${asksPanel(s)}
      ${decPanel(s, st)}
      <div class="panel"><h4>${t('在哪里')}</h4><dl class="kv">${parentOf(s) ? `<dt>${t('启动者')}</dt><dd><a data-go="${esc(parentOf(s).id)}">${esc(parentOf(s).name)}</a></dd>` : s.origin ? `<dt>${t('启动方式')}</dt><dd>${esc(originT(s.origin))}</dd>` : ''}
        <dt>${tt('项目', 'Project')}</dt><dd>${projSelect(s)}</dd><dt>${tt('工作项', 'Work item')}</dt><dd>${s.work ? esc(home(s.work)) + (s.branch ? ` (${esc(s.branch)})` : '') : '—'}</dd>
        <dt>${t('组')}</dt><dd>${s.loc ? esc(groupName(s.loc.session)) + (s.loc.mux === 'tmux' ? ' (tmux)' : '') : groupName('~none')}</dd><dt>${t('窗格')}</dt><dd>${s.loc ? esc(s.loc.pane) : '—'}</dd>
        ${s.home && s.home !== s.cwd ? `<dt>${t('打开于')}</dt><dd>${esc(home(s.home))}</dd>` : ''}<dt>${t('目录')}</dt><dd>${esc(home(s.cwd) || '—')}</dd><dt>${t('会话 ID')}</dt><dd>${esc(s.session || '—')}</dd>${s.loc ? `<dt>${t('命令行')}</dt><dd>${esc(attachCmd(s.loc.session))}</dd>` : ''}</dl></div>
      <div class="panel"><h4>${t('名字')}</h4>${s.kind === 'claude' ? `<div class="hint">${t('Claude 会话的名字由它自己定：在那个会话里输入 {c}，这里、amail 和窗格标题会跟着变。', { c: `<code>/rename ${t('新名字')}</code>` })}</div>`
        : `<div class="inline"><input class="field" id="rName" data-words="r:${esc(s.id)}" placeholder="${t('新名字（字母、数字、_ . -）')}"><button class="btn" data-act="rename">${t('改名')}</button></div>`}</div>
    </div></div></div>`;
    wordsFill($('#tabBody'));
  });
  drawSay(s);
}
// what it waits on you for, in a line: the prompt it sits at, or what it asked (the latest summary's, else the oldest still open)
// what a session stopped at a prompt waits for, in a line: the question it asks, its plan, the step it wants an OK for
function askLine(s) {
  const a = s.asking || {}, tool = a.tool || (asking(s) ? s.tool : '') || '', inp = a.input && typeof a.input === 'object' ? a.input : {};
  const one = (x, n = 140) => { const l = String(x || '').split('\n')[0]; return l.length > n ? l.slice(0, n) + '…' : l; };
  if (tool === 'AskUserQuestion') {
    const qs = Array.isArray(inp.questions) ? inp.questions.filter(q => q && q.question) : [];
    return qs.length === 1 ? tt(`它问你：${one(qs[0].question)}`, `It asks you: ${one(qs[0].question)}`) : qs.length ? tt(`它问了你 ${qs.length} 个问题`, `It asks you ${qs.length} questions`) : tt('它问了你一个问题', 'It asks you a question');
  }
  if (tool === 'ExitPlanMode') return tt('它做好了计划，等你批准', 'It has a plan for you to approve');
  if (tool === 'Bash' && inp.command) return tt(`等你确认：运行 ${one(inp.command)}`, `Needs your OK to run: ${one(inp.command)}`);
  const path = inp.file_path || inp.notebook_path;
  if (['Edit', 'MultiEdit', 'Write', 'NotebookEdit'].includes(tool) && path) return tt(`等你确认：改 ${one(path)}`, `Needs your OK to change: ${one(path)}`);
  return a.tool ? tt(`等你确认：${a.tool}`, `Needs your OK: ${a.tool}`) : '';
}
function needOf(s) {
  if (s.prompting || asking(s)) { const l = askLine(s); if (l) return l; }
  if (s.state === 'waiting' && s.waiting_for) return t('在等你批准：{w}', { w: s.waiting_for });
  if (asking(s)) return t('它停在终端里的一个选择上，进终端回答');
  return s.needs_you || ((s.asks || [])[0] || {}).what || '';
}
// ... and all of it, kept on the right of its page: a session that works on scrolls what it asked out of its conversation
const asksSig = s => [(s.asks || []).map(a => [a.id, a.quote && 1]), (S.inbox || []).filter(m => m.from === s.name).map(m => m.id), s.state, s.waiting_for, asking(s)];
function asksPanel(s) {
  const asks = s.asks || [], mails = (S.inbox || []).filter(m => m.from === s.name);
  const now = s.state === 'waiting' && s.waiting_for || asking(s) ? needOf(s) : '', n = asks.length + mails.length + (now ? 1 : 0);
  return `<div class="panel asks${n ? '' : ' none'}"><h4>${tt('它问过你的', 'What it has asked you')}<span class="r hint">${n ? t('{n} 件', { n }) : ''}</span></h4>${now ? `
    <div class="ask now"><div class="ask-k">${t('现在')}</div><p>${esc(now)}</p><div class="ask-acts"><button class="btn dark" data-tab-go="term" ${webOk(s) ? '' : 'disabled'}>${I.term}${t('终端')}</button></div></div>` : ''}${mails.map(m => `
    <div class="ask mail"><div class="ask-k">${t('写信给你')} · ${clock(m.at)}</div><div class="ask-md">${md(m.text)}</div>
      <form class="m-reply" data-mid="${esc(m.id)}" hidden><input class="field" id="mr-${esc(m.id)}" placeholder="${t('回复 {n}……', { n: esc(m.from) })}" autocomplete="off">${micBtn('mr-' + m.id)}<button class="btn primary" type="submit">${t('发送')}</button></form>
      <div class="ask-acts"><button class="btn" data-mreply="${esc(m.id)}">${I.reply}${t('回复')}</button><button class="btn" data-mread="${esc(m.id)}">${t('知道了')}</button></div></div>`).join('')}${asks.map(x => `
    <div class="ask"><div class="ask-k">${clock(x.at)} · ${agoT(x.at)}</div><p>${esc(x.what)}</p>${x.quote ? `<blockquote>${esc(x.quote)}</blockquote>` : ''}
      <div class="ask-acts"><button class="btn" data-ask-done="${esc(x.id)}">${I.check}${t('已处理')}</button></div></div>`).join('')}${n ? '' : `
    <div class="hint">${tt('现在没有它问过、你还没回应的事。总结从它的话里读出的提问会列在这里，直到你点「已处理」，或者之后的总结看出你已经回应了。这些只是记录：它真的停下来等你回答时，会话会标成「等你」。', 'Nothing it asked is still open. What a summary reads as a question to you is listed here until you mark it handled or a later summary sees that you answered. These are a record only: when it is really stopped for your answer, the session is marked Needs you.')}</div>`}</div>`;
}
function drawSay(s) { draw('say', [s.id, sayHow(s), s.state === 'working', S.voice && S.voice.on, sig.ov, s.unread || 0, s.state, s.kind, !!s.loc], () => { if ($('#sayRow')) $('#sayRow').innerHTML = sayRow(s); }); }
// mail from other sessions that it has not read yet: when it will, and a way to wake it for it now
function sayMail(s) {
  const n = s.unread || 0;
  if (!n) return '';
  const what = tt(`有 ${n} 条消息它还没读`, `${n} message${n > 1 ? 's' : ''} it has not read yet`);
  const st = s.state === 'working' ? 'working' : s.state === 'waiting' ? 'prompt' : s.state === 'idle' ? (s.kind === 'codex' || s.loc ? 'idle' : 'far') : 'gone';
  if (st === 'gone') return '';
  const when = {
    working: tt('要它马上处理的，下一步就读到；普通通知等它这一轮结束。', 'What is for it to act on now reaches it at its next step; a note when its turn ends.'),
    prompt: tt('它停在一个提示上，答完提示、接着工作时读到。', 'It is stopped at a prompt, and reads them once that is answered and it works again.'),
    idle: tt('它空着，不会自己开始下一轮：普通通知要等你下次跟它说话。', 'It is idle and starts no turn by itself: a note waits until you next talk to it.'),
    far: tt('它不在 Zellij 或 tmux 里，这里叫不醒它：等它下一次工作时读到。', 'It is not in Zellij or tmux, so it cannot be woken from here: it reads them when it next works.'),
  }[st];
  return `<div class="say-mail">${I.mail}<span><b>${what}</b>${when}</span>${st === 'idle' ? `<button class="btn" data-wake="${esc(s.id)}">${tt('叫醒它', 'Wake it')}</button>` : ''}</div>`;
}
// words for it: one way to send, which follows how it stands (as the deck's say_how)
const SAY = {
  type: ['发到它的终端', '它空着：像你在它终端里敲一样，马上送到。'],
  mail: ['放进它的信箱', '它不在 Zellij 或 tmux 里：放进它的 amail 信箱，它下一步就会看到。'],
  menu: ['先进终端处理', '它停在一个授权或选择提示上，这时打进去的字会被当成对提示的回答：先进终端处理它。'],
  gone: ['已经退出了', '它已经退出了。'],
};
function replyBox(s) {
  // (on a desk Enter sends and Shift+Enter makes a new line; a phone's keyboard keeps Enter for the line)
  return `<div class="reply"><textarea id="rText" data-words="${esc(wordsSess(s))}" placeholder="${phone() ? t('对 {n} 说……  ⌘/Ctrl+Enter 发送', { n: esc(s.name) }) : esc(tt(`对 ${s.name} 说……  Enter 发送，Shift+Enter 换行`, `Words for ${s.name}…  Enter sends, Shift+Enter for a new line`))}"></textarea><div class="row" id="sayRow">${sayRow(s)}</div></div>`;
}
// (on a kept session's own page: another session that goes on from this one, beside it. Its menu has the same)
function sayBeside() {
  const k = route.kept && typeof kOf === 'function' ? kOf(route.kept) : null;
  return k && !k.archived ? `<button class="btn say-beside" data-khand title="${tt('另开一条会话，带着这条会话的交接说明接着做；这条会话照常开着', 'Another session goes on from this one, with a note of where it stands; this one stays open')}">${tt('另开会话接着做', 'Go on in a new session')}</button>` : '';
}
function sayRow(s) {
  const how = sayHow(s), busy = how === 'type' && s.state === 'working', label = t(SAY[how][0]);
  const hint = busy ? tt('它正在做事：这句话现在就打进它的终端，它做完手上这一步就读到，不用等这一轮结束。', 'It is at work: this goes into its terminal now, and it reads it once it is through with the step in hand, not at the end of its turn.') : t(SAY[how][1]);
  return `${micBtn('rText')}<button class="btn" data-act="draft">${I.spark}${t('帮我起草')}</button>${sayBeside()}<span class="sp"></span>
    ${how === 'menu' ? `<button class="btn dark" data-tab-go="term" ${webOk(s) ? '' : 'disabled'}>${I.enter}${label}</button>` : `<button class="btn primary" data-act="say" ${how === 'gone' ? 'disabled' : ''}>${how === 'type' ? I.enter : how === 'mail' ? I.mail : I.arrow}${label}</button>`}
    ${sayMail(s)}<div class="say-hint">${hint}</div>`;
}
// which project it counts as: as found (its folder, the files it works on), or the person's word
function projSelect(s) {
  const w = wsOf(s.workspace), keys = w ? w.projects : Object.keys(S.projects || {});
  const found = { cwd: t('按它的目录'), home: t('按它打开时的目录'), parent: t('按启动它的会话'), group: t('按它所在的组'), files: t('按它改的文件'), workspace: t('它在工作区顶层'), manual: '', '': t('看不出') }[s.attrib || ''] ?? '';
  const cur = s.attrib === 'manual' ? (s.project || (s.workspace ? 'w:' + s.workspace : '')) : '';
  return `<select class="sel" data-attrib="${esc(s.id)}"><option value="">${s.attrib === 'manual' ? t('改回自动判断') : t('{a}：{b}', { a: found, b: s.project ? esc(projOf(s.project).name) : t('没有项目') })}</option>
    ${keys.map(k => `<option value="${esc(k)}"${cur === k ? ' selected' : ''}>${esc(projOf(k).name)}</option>`).join('')}${w ? `<option value="w:${esc(w.key)}"${cur === 'w:' + w.key ? ' selected' : ''}>${t('工作区本身')}</option>` : ''}</select>`;
}

// ---------- a channel: a project's (or a workspace's) room, its discussions ----------
// (`turn`: how often another discussion of it was chosen; `had`: at which of these the data that is in was asked for; `n`, `got`: how many times it was asked for, and which of them is in)
let BD = { key: null }, OPEN_TOPIC = '';
const BT = new Map(heldRooms[0]), BF = new Map(heldRooms[1].map(([key, F]) => [key, { ...F, inv: new Set(F.inv) }]));  // (by channel: the discussion one was in; and the form of a new one, where it is open: whom it calls (`inv`), its most posts, whether it is being begun)
WORDS_SHOW.bText = ta => { ta.style.height = 'auto'; ta.style.height = Math.min(160, ta.scrollHeight) + 'px'; allWarn(); };  // (as high as it needs, and what @all would do said beside it)
// (another discussion of the channel, or '' for all of it: with the words begun there)
function bdIn(topic) {
  BD.topic = topic; BD.turn++; BD.drawn = false;
  BT.set(BD.key, topic);
  wordsBind($('#bText'), `b:${BD.key}|${topic}`);
}
function drawBoard(key, box) {
  if (!box) return;
  if (BD.key !== key || !$('#bPosts')) {
    const was = BD.key === key ? BD : { data: null, turn: 0, had: -1, n: 0, got: 0 };
    BD = { ...was, key, sig: '', at: 0, seen: 0, drawn: false };
    box.innerHTML = `<div class="board"><aside class="b-side" id="bSide"></aside><section class="b-main"><div id="bForm"></div><div id="bHead"></div><div class="b-posts" id="bPosts"><div class="hint">${t('读取中……')}</div></div>
      <form class="composer b-comp" id="bComp" autocomplete="off"><div class="composer-box"><textarea id="bText" rows="1"></textarea><span id="bMic"></span><button class="send" type="submit" title="${t('发送')}">${I.arrow}</button></div><div class="b-calls" id="bCalls"></div></form></section></div>`;
    bdIn(OPEN_TOPIC || BT.get(key) || '');
    OPEN_TOPIC = '';
    $('#bText').addEventListener('keydown', e => { if (e.key === 'Enter' && !e.shiftKey && !e.isComposing && e.keyCode !== 229) { e.preventDefault(); $('#bComp').requestSubmit(); } });
    $('#bComp').addEventListener('submit', async e => {
      e.preventDefault();
      const topic = BD.topic, at = `b:${key}|${topic}`, text = wordsOf(at).trim();
      if (!text) return;
      const back = wordsOut(at, text), j = await post('board_post', { key, text, topic });
      if (!j || !j.ok) back(); else if (BD.key === key) { BD.drawn = false; boardFetch(); }
    });
    drawTopicForm();
    if (BD.data) drawBoardBody();
  }
  const b = boardOf(key), sg = JSON.stringify(b ? [b.last && b.last.at, b.topics.map(t => [t.id, t.closed, t.members.length]), b.members] : null);
  if (sg !== BD.sig || Date.now() - BD.at > 20000) { BD.sig = sg; boardFetch(); }
  if (b && b.unread && BD.seen !== (b.last && b.last.at)) { BD.seen = b.last && b.last.at; api('board_seen', { key }).catch(() => {}); }
  draw('bmic', [S.voice && S.voice.on, key], () => { if ($('#bMic')) $('#bMic').innerHTML = micBtn('bText'); });
}
async function boardFetch() {
  const D = BD, { key, topic, turn } = D, n = ++D.n;
  D.at = Date.now();
  let j = null;
  const get = q => fetch('/api/board?key=' + encodeURIComponent(key) + q, { cache: 'no-store' }).then(r => r.json());
  let tj = null;  // (a discussion's own posts, beside the channel's last ones)
  try { [j, tj] = await Promise.all([get(''), topic ? get('&topic=' + encodeURIComponent(topic)) : null]); } catch {}
  if (!j || BD !== D || D.turn !== turn || n < D.got) return;  // (of what was up before, or older than what is in)
  if (tj) { j.topic = topic; j.topic_posts = tj.posts; }
  D.data = j; D.got = n; D.had = turn;
  drawBoardBody();
}
const atLinks = h => { let inA = false; return h.split(/(<[^>]*>)/).map(x => {
  if (x.startsWith('<')) { if (/^<a[\s>]/.test(x)) inA = true; else if (x === '</a>') inA = false; return x; }
  return inA ? x : x.replace(/(^|[^A-Za-z0-9_.@\/-])@([A-Za-z0-9][A-Za-z0-9_.-]{0,40}[A-Za-z0-9_]|[A-Za-z0-9])/g, '$1<span class="at">@$2</span>');
}).join(''); };
function drawBoardBody() {
  if (!$('#bSide')) return;
  const d = BD.data || { posts: [], topics: [], members: [] }, key = BD.key, tp = BD.topic && d.topics.find(x => x.id === BD.topic);
  if (BD.topic && !tp && BD.had === BD.turn) bdIn('');  // (there is none such)
  const wait = !!BD.topic && !tp;  // (one begun since what is in was read)
  const count = id => { const x = d.topics.find(y => y.id === id); return x && Number.isInteger(x.n) ? x.n : d.posts.filter(p => p.topic === id).length; }, closed = d.topics.filter(x => x.closed);
  const pick = p => (BD.only !== 'calls' || p.from === 'user' || (p.to || []).length || p.held || p.title) && (!BD.from || p.from === BD.from);  // (many sessions: only what calls someone, or one's)
  const MEM = 24, mems = BD.memAll ? d.members : d.members.slice(0, MEM);
  $('#bSide').innerHTML = `<button class="btn b-new" data-bform>${I.plus}${t('发起讨论')}</button>
    <div class="b-t${!BD.topic ? ' on' : ''}" data-btopic="">${I.chat}<b>${t('全部')}</b><span>${d.posts.length >= 400 ? '400+' : d.posts.length}</span></div>
    ${d.topics.filter(x => !x.closed).map(x => `<div class="b-t${tp && tp.id === x.id ? ' on' : ''}" data-btopic="${esc(x.id)}"><i class="live"></i><b>${esc(x.title)}</b><span>${count(x.id)}/${x.max}</span></div>`).join('')}
    ${closed.length ? `<div class="b-sub">${t('结束了的')}</div>${closed.map(x => `<div class="b-t done${tp && tp.id === x.id ? ' on' : ''}" data-btopic="${esc(x.id)}"><i></i><b>${esc(x.title)}</b><span>${count(x.id)}</span></div>`).join('')}` : ''}
    <div class="b-sub">${t('收得到这里的会话')}</div><div class="b-members">${d.members.length ? mems.map(n => `<span class="b-mem${BD.from === n ? ' on' : ''}" data-bfrom="${esc(n)}" title="${esc(n)} · ${tt('只看它发的', 'only its posts')}">${face(n)}<span>${esc(n)}</span></span>`).join('')
      + (d.members.length > MEM ? `<button class="b-more" data-bmem>${BD.memAll ? tt('收起', 'Fold') : tt(`还有 ${d.members.length - MEM} 个`, `${d.members.length - MEM} more`)}</button>` : '') : `<span class="hint">${t('还没有。在这个项目上工作的会话下一轮开始时加入。')}</span>`}</div>`;
  $('#bHead').innerHTML = tp ? `<div class="b-topic"><div><b>${esc(tp.title)}</b><span>${tp.members.map(n => esc(who(n))).join(t('、'))} · ${t('{a}/{b} 条', { a: count(tp.id), b: tp.max })}${tp.closed ? ' · ' + t('已结束') : ''}</span></div>${tp.closed ? '' : `<button class="btn" data-bclose="${esc(tp.id)}">${t('结束讨论')}</button>`}</div>`
    : !wait && (d.posts.length > 20 || BD.only || BD.from) ? `<div class="b-filter"><div class="seg">${[['', tt('全部', 'All')], ['calls', tt('点名的和你发的', 'Calls and yours')]].map(([k, l]) => `<button data-bonly="${k}" class="${(BD.only || '') === k ? 'on' : ''}">${l}</button>`).join('')}</div>${BD.from ? `<button class="b-pill" data-bfrom="">${face(BD.from)}${esc(BD.from)}<span>×</span></button>` : `<span class="hint">${tt('点右边的会话，只看它发的', 'Click a session on the right to see only its posts')}</span>`}</div>` : '';
  const list = (tp ? (d.topic === tp.id && d.topic_posts ? d.topic_posts : d.posts.filter(p => p.topic === tp.id)) : d.posts.filter(pick)), box = $('#bPosts'), atEnd = box.scrollHeight - box.scrollTop - box.clientHeight < 80;
  box.innerHTML = wait ? `<div class="hint">${t('读取中……')}</div>` : list.length ? list.map(p => postHtml(p, d, tp)).join('') : `<div class="b-empty">${tp ? t('这场讨论还没有人发言。') : BD.only || BD.from ? tt('最近 400 条里没有这样的。', 'None like that among the last 400.') : t('还没有人在这里说过话。<br>发在这里的话，收得到这里的会话下一轮开始时都会看到；写 @名字 叫某个会话马上来看，@all 叫所有人。')}</div>`;
  if (atEnd || !BD.drawn) box.scrollTop = box.scrollHeight;
  BD.drawn = true;
  const ta = $('#bText'), shut = !!(tp && tp.closed), b = boardOf(key);
  ta.disabled = shut;
  ta.placeholder = shut ? t('这场讨论已经结束了') : tp ? t('在「{n}」里说……  参加的会话马上会看到', { n: tp.title }) : ((b && b.kind === 'workspace') || wsOf(key) ? t('写到工作区的讨论区……  Enter 发送，@名字 叫某个会话') : t('写到项目的讨论区……  Enter 发送，@名字 叫某个会话'));
  const callable = S.sessions.filter(x => live(x) && !x.unknown && (x.project === key || x.workspace === key || d.members.includes(x.name))).sort((a, c) => (c.project === key) - (a.project === key) || ORDER(a) - ORDER(c));
  const CALLS = 8, calls = BD.callsAll ? callable : callable.slice(0, CALLS);
  $('#bCalls').innerHTML = callable.length && !shut ? `<span>${t('叫：')}</span>${calls.map(x => `<button type="button" class="b-call" data-bcall="${esc(x.name)}" title="${esc(titleOf(x))}">${mark(x.kind, standing(x)[0], 'xs')}${esc(x.name)}</button>`).join('')}${callable.length > CALLS ? `<button type="button" class="b-call more" data-bcalls>${BD.callsAll ? tt('收起', 'Fold') : tt(`还有 ${callable.length - CALLS} 个`, `${callable.length - CALLS} more`)}</button>` : ''}<span class="b-warn" id="bWarn" hidden></span>` : '';
  allWarn();
}
function allWarn() {  // (the person's @all calls every session on the channel: say how many before it goes)
  const w = $('#bWarn'), ta = $('#bText'), d = BD.data;
  if (!w || !ta || !d) return;
  const n = d.members.filter(m => !['amail', 'sturnus'].includes(m)).length, on = /(^|[^A-Za-z0-9_.@-])@all\b/.test(ta.value) && n > 3;
  w.hidden = !on;
  if (on) w.textContent = tt(`@all 会马上叫来这里的 ${n} 个会话`, `@all calls all ${n} sessions here at once`);
}
function postHtml(p, d, cur) {
  const tp = p.topic && d.topics.find(x => x.id === p.topic), sys = ['amail', 'sturnus'].includes(p.from);
  const tag = tp && !cur ? `<a class="ptag" data-btopic="${esc(tp.id)}">${p.title ? t('发起') + ' · ' : ''}${esc(tp.title)}</a>` : p.title ? `<span class="ptag">${t('发起')}</span>` : '';
  return `<div class="post${p.from === 'user' ? ' mine' : ''}${sys ? ' sys' : ''}">${p.from === 'user' ? mark('user', '', 'sm') : MARK[p.kind] ? mark(p.kind, '', 'sm') : face(p.from)}
    <div class="pb"><div class="ph"><b>${esc(who(p.from))}</b>${FULL[p.kind] ? `<span>${FULL[p.kind]}</span>` : ''}${tag}<time>${clock(p.at)}</time></div><div class="pt">${atLinks(md(p.text))}</div></div></div>`;
}
// (OPENED: by a press just now, which is where the keyboard goes then)
function drawTopicForm(opened) {
  const key = BD.key, el = $('#bForm'), F = BF.get(key);
  if (!el) return;
  if (!F) { el.innerHTML = ''; return; }
  const cands = S.sessions.filter(x => live(x) && !x.unknown).sort((a, c) => (c.project === key) - (a.project === key) || ORDER(a) - ORDER(c));
  el.innerHTML = `<div class="b-form"><h4>${t('发起讨论')}</h4>
    <input class="field" id="tfTitle" data-words="t:${esc(key)}" placeholder="${t('题目，比如：辩论——留言板要不要按话题分')}">
    <div class="b-sub">${t('请谁来（Claude、Codex 都可以，不在这个项目上的也行）')}</div>
    <div class="b-pick">${cands.map(x => `<label class="pk"><input type="checkbox" value="${esc(x.name)}"${F.inv.has(x.name) ? ' checked' : ''}>${mark(x.kind, standing(x)[0], 'xs')}<b>${esc(x.name)}</b><span>${esc(titleOf(x))}${x.project && x.project !== key ? ' · ' + esc((projOf(x.project) || {}).name || '') : ''}</span></label>`).join('') || `<span class="hint">${t('现在没有在跑的会话')}</span>`}</div>
    <textarea class="area" id="tfText" data-words="o:${esc(key)}" rows="3" placeholder="${t('开场：要讨论什么、各自的角色（比如谁是正方、谁是反方）、要得出什么')}"></textarea>
    <div class="row"><span class="hint">${t('最多')}</span><input class="field num" id="tfMax" type="number" min="2" max="200" value="${esc(F.max)}"><span class="hint">${t('条后自动结束 · 请来的会话马上会被叫来')}</span><span class="sp"></span><button type="button" class="btn" data-bform>${t('取消')}</button><button type="button" class="btn primary" data-tfgo${F.busy ? ' disabled' : ''}>${t('发起')}</button></div></div>`;
  wordsFill(el);
  if (cands.length > 12) {
    $('.b-pick').insertAdjacentHTML('beforebegin', `<input class="field b-find" id="tfFind" placeholder="${tt(`在 ${cands.length} 个会话里找：名字、在做的事、项目`, `Find among ${cands.length} sessions: name, task, project`)}" autocomplete="off">`);
    $('#tfFind').addEventListener('input', e => { const w = e.target.value.trim().toLowerCase(); document.querySelectorAll('.b-pick .pk').forEach(l => { l.hidden = !!w && !l.textContent.toLowerCase().includes(w) && !l.querySelector('input').checked; }); });
  }
  if (opened) setTimeout(() => $('#tfTitle') && $('#tfTitle').focus(), 20);
}
document.addEventListener('change', e => {  // (whom the discussion being begun calls, and its most posts, stay with the form)
  const x = e.target, F = BF.get(BD.key);
  if (!F || !x.closest || !x.closest('#bForm')) return;
  if (x.id === 'tfMax') F.max = x.value; else if (x.type === 'checkbox') F.inv[x.checked ? 'add' : 'delete'](x.value);
});
async function topicGo() {
  const key = BD.key, F = BF.get(key), title = wordsOf('t:' + key).trim(), text = wordsOf('o:' + key).trim(), was = BT.get(key);
  if (!F || F.busy) return;
  if (!title) { $('#tfTitle').focus(); return; }
  const there = new Set(S.sessions.filter(x => live(x) && !x.unknown).map(x => x.name)), go = on => { F.busy = on; const b = BD.key === key && document.querySelector('[data-tfgo]'); if (b) b.disabled = on; };
  go(true);
  const j = await post('topic_new', { key, title, text, invite: [...F.inv].filter(x => there.has(x)), max: +F.max || 24 });
  go(false);
  if (!j || !j.ok) return;
  wordsDone('t:' + key, title); wordsDone('o:' + key, text);
  BF.delete(key);
  // (the person is in it from now on, unless they went to another of the channel meanwhile, or are writing where they are)
  const here = BD.key === key, go2 = BT.get(key) === was && !(here && document.activeElement === $('#bText'));
  if (!here) return void (go2 && BT.set(key, j.topic || ''));  // (another channel is up by now: its form and its place are its own)
  drawTopicForm();
  if (go2) { bdIn(j.topic || ''); drawBoardBody(); }
  boardFetch();
}

function renderBoardPage() {  // (a workspace's channel; under 讨论, any channel, staying in that list)
  if (route.name === 'board' && projOf(route.key)) { location.replace(`#/p/${encodeURIComponent(route.key)}/board`); return; }
  const b = boardOf(route.key), w = wsOf(route.key), p = projOf(route.key), name = w ? w.name : p ? p.name : b ? b.name : route.key;
  $('#crumbs').innerHTML = route.name === 'boards' ? `${I.chev}<a href="#/boards">${t('讨论')}</a>${I.chev}<b>${esc(name)}</b>` : `${I.chev}<a href="#/w/${encodeURIComponent(route.key)}">${esc(name)}</a>${I.chev}<b>${t('讨论区')}</b>`;
  draw('hero', ['b', route.key, name], () => {
    $('#hero').innerHTML = `<div class="s-hero proj"><div class="row"><span class="mark lg pj">${I.chat}</span><div style="min-width:0"><h1>${w ? t('{name} 工作区', { name: esc(name) }) : esc(name)}</h1>
      <div class="sub"><span>${w ? t('这个工作区里所有的会话都收得到这里的消息') : p ? t('项目 {n} 的讨论区：在这个项目上工作的会话都收得到', { n: esc(p.name) }) : t('讨论区')}</span>${w ? `<span class="nm">${esc(home(w.path))}</span>` : ''}</div></div></div><div class="tabs"></div></div>`;
  });
  drawBoard(route.key, $('#boardBox'));
}
function renderBoards() {
  draw('blist', [(S.workspaces || []).map(w => [w.key, w.projects]), Object.values(S.boards || {}).map(b => [b.key, b.unread, b.last && b.last.at, b.topics.length]), S.sessions.map(x => x.project), tick()], () => {
    const row = (k, name, kind, href) => {
      const b = boardOf(k), open = b ? b.topics.filter(t => !t.closed).length : 0;
      return `<a class="b-row" href="${href}"><span class="mark sm pj">${kind === 'workspace' ? I.chat : I.folder}</span><div class="t"><b>${esc(name)}</b>${b && b.last ? `<p><em>${esc(who(b.last.from))}</em>${t('：')}${esc(b.last.text.replace(/\s+/g, ' ').slice(0, 120))}</p>` : `<p class="none">${t('还没有人说过话')}</p>`}</div>
        <div class="r">${open ? `<span class="hint">${t('{n} 场讨论', { n: open })}</span>` : ''}${b && b.unread ? `<span class="n hot">${big(b.unread)}</span>` : ''}${b && b.last ? `<time>${ago(b.last.at)}</time>` : ''}</div></a>`;
    };
    $('#bList').innerHTML = (S.workspaces || []).map(w => `<section class="grp"><div class="grp-head"><h3>${esc(w.name)}</h3><span class="meta"><span>${esc(home(w.path))}</span></span></div><div class="b-rows">
      ${row(w.key, t('{name} 工作区', { name: w.name }), 'workspace', `#/b/${encodeURIComponent(w.key)}`)}
      ${w.projects.filter(k => boardOf(k) || S.sessions.some(x => x.project === k)).map(k => row(k, projOf(k).name, 'project', `#/p/${encodeURIComponent(k)}/board`)).join('')}</div></section>`).join('') || `<div class="empty-line">${t('还没有工作区')}</div>`;
  });
}

// (#convo, where a conversation's words stand, says in OF whose they are: an answer that comes when another is shown by then
// writes nothing)
let chatTimer = null, chatN = 0, chatHad = 0;  // (which question this is, and the last whose answer was shown: one that comes after a later one's is old, and so is one that was asked for another box)
const chatSig = items => { const last = items[items.length - 1]; return [items.length, last && [last.at, last.text.length, last.text.slice(0, 50), last.text.slice(-50)], picsCount(items)]; };
// (a conversation that is only read, no session of the record: its rows, each known by its moment and how it begins)
const sayRows = (items, k, kept) => items.map(it => ({ k: `${it.at || ''}${it.who}${it.text.slice(0, 40)}`,
  h: it.who === 'tool' && !it.text ? `<div class="kst">${picsHtml(kept, it)}</div>` : `<div class="bub ${it.who}${it.who === 'assistant' ? ' ' + k : ''}">${it.who === 'tool' ? esc(it.text) : md(it.text)}${picsHtml(kept, it)}${it.at && it.who !== 'tool' ? `<time>${clock(it.at)}</time>` : ''}</div>` }));
async function drawChat(s, k) {
  const kept = route.kept && kOf(route.kept), of = `chat ${s.id}`;  // (one that is in the record: the conversation as its page has it anywhere, kept.js)
  if (sig.chatFor !== s.id) {
    sig.chatFor = s.id; chatTimer = null;
    $('#tabBody').innerHTML = `<div class="s-body wide"><div class="chat-grid"><div class="chat-main"><div class="convo" id="convo"><div class="hint">${t('读取对话……')}</div></div><div class="chat-say">${replyBox(s)}</div></div><aside class="chat-side" id="chatSide"></aside></div></div>`;
    $('#convo').of = of;
    wordsFill($('#tabBody'));
  }
  drawSay(s);
  if (!document.activeElement || !document.activeElement.closest || !document.activeElement.closest('#chatSide')) draw('chatside', [s.id, asksSig(s), tick()], () => { $('#chatSide').innerHTML = asksPanel(s); });
  if (kept) { kDrawChat(kept, s, true); return; }
  if (chatTimer && Date.now() - chatTimer < 5000) return;
  chatTimer = Date.now();
  const n = ++chatN, box = $('#convo');
  try {
    const j = await (await fetch('/api/transcript?id=' + encodeURIComponent(s.id), { cache: 'no-store' })).json();
    const items = j.items || [];
    if (!box || box !== $('#convo') || box.of !== of || n < chatHad) return;
    chatHad = n;
    if (!draw('chat', chatSig(items), () => {
      const sess = $('#sess'), atEnd = sess.scrollHeight - sess.scrollTop - sess.clientHeight < 80;
      keyed(box, items.length ? sayRows(items, k, j.kept) : [{ k: 'none', h: `<div class="hint">${t('读不到它的对话记录。')}</div>` }]);
      if (atEnd || sig.chatFirst !== s.id) { sig.chatFirst = s.id; sess.scrollTop = sess.scrollHeight; }
      shNow(box, sess);
    })) return;
  } catch {}
}

let subTimer = 0;
async function drawSub(s, k, aid) {  // (a sub-agent's conversation: read only, it answers to its session)
  const a = (s.subs || []).find(x => x.id === aid), key = s.id + ':' + aid, of = `sub ${key}`;
  if (sig.subFor !== key) {
    sig.subFor = key; subTimer = 0;
    $('#tabBody').innerHTML = `<div class="s-body"><div id="subHead"></div><div class="convo" id="convo"><div class="hint">${t('读取对话……')}</div></div></div>`;
    $('#convo').of = of;
  }
  draw('subhead', [key, a && [a.state, Math.floor(Date.now() / 30000)], LANG], () => {
    $('#subHead').innerHTML = a ? `<div class="panel sub-panel"><h4>${tt('子 agent', 'Sub-agent')}<span class="r hint">${subWho(a)}</span></h4><b>${esc(a.task || a.type)}</b>
        <p class="hint">${subLabel(a)} · ${tt('它由这个会话启动和管理，你不能直接对它说话；这里是它的对话记录。', 'Its session started it and manages it; you cannot write to it. This is its conversation.')}</p>
        <button class="btn" data-go="${esc(s.id)}" data-tab="chat">${I.back}${tt('回到会话的对话', 'Back to the session’s conversation')}</button></div>`
      : `<div class="hint">${tt('读不到这个子 agent。', 'This sub-agent is not found.')}</div>`;
  });
  if (subTimer && Date.now() - subTimer < 5000) return;
  subTimer = Date.now();
  const n = ++chatN, box = $('#convo');
  try {
    const j = await (await fetch('/api/transcript?id=' + encodeURIComponent(s.id) + '&sub=' + encodeURIComponent(aid), { cache: 'no-store' })).json();
    const items = j.items || [];
    if (!box || box !== $('#convo') || box.of !== of || n < chatHad) return;
    chatHad = n;
    draw('subchat', [key, chatSig(items)], () => {
      const sess = $('#sess'), atEnd = sess.scrollHeight - sess.scrollTop - sess.clientHeight < 80;
      keyed(box, items.length ? sayRows(items, k, '') : [{ k: 'none', h: `<div class="hint">${t('读不到它的对话记录。')}</div>` }]);
      if (atEnd || sig.subFirst !== key) { sig.subFirst = key; sess.scrollTop = sess.scrollHeight; }
      shNow(box, sess);
    });
  } catch {}
}

// the terminal in the page: xterm.js, a websocket to a client of the agent's group (Zellij or tmux) on its pane
let termFor = null, xt = null;
function loadXterm() {
  if (window.Terminal && window.FitAddon) return Promise.resolve();
  const add = (tag, attrs) => new Promise((ok, bad) => { const e = Object.assign(document.createElement(tag), attrs); e.onload = ok; e.onerror = bad; document.head.appendChild(e); });
  return add('link', { rel: 'stylesheet', href: 'vendor/xterm.css' }).then(() => add('script', { src: 'vendor/xterm.js' }))
    .then(() => Promise.all([add('script', { src: 'vendor/addon-fit.js' }), add('script', { src: 'vendor/addon-webgl.js' })]));
}
function closeTerm() { if (xt) { const t = xt; xt = null; t.ro.disconnect(); try { t.ws.close(); } catch {} t.term.dispose(); } termFor = null; }
function termNote(title, text, retry) {
  const n = $('#termNote');
  if (n) { n.hidden = false; n.innerHTML = `<div class="box"><h3>${esc(title)}</h3>${text ? `<p>${esc(text)}</p>` : ''}${retry ? `<p><button class="btn" data-act="retry-term">${t('重新连接')}</button></p>` : ''}</div>`; }
}
// a copy made in the session (Zellij's mouse selection, tmux's copy mode, a program's own copy) comes as OSC 52, for the terminal's computer:
// the one this page is on. While the page has no focus it was made in another terminal on the group, which copies it itself.
function copyOut(b64) {
  if (!b64 || b64 === '?' || !document.hasFocus()) return;  // ('?' asks for the clipboard: never answered)
  let text;
  try { text = new TextDecoder().decode(Uint8Array.from(atob(b64), c => c.charCodeAt(0))); } catch { return; }
  toClipboard(text).then(ok => ok ? toast(t('已复制到剪贴板')) : copyAsk(text));
}
function toClipboard(text) {
  const old = () => {  // (a page on plain http has no navigator.clipboard)
    const was = document.activeElement, ta = Object.assign(document.createElement('textarea'), { value: text });
    ta.style.cssText = 'position:fixed;top:0;left:0;opacity:0';
    document.body.appendChild(ta);
    ta.select();
    let ok = false;
    try { ok = document.execCommand('copy'); } catch {}
    ta.remove();
    if (was) was.focus();
    return ok;
  };
  return navigator.clipboard && window.isSecureContext ? navigator.clipboard.writeText(text).then(() => true, old) : Promise.resolve(old());
}
function copyAsk(text) {  // (the browser wants a click of its own)
  const el = document.createElement('div');
  el.className = 'toast bad ask';
  el.innerHTML = `<i>!</i><span>${t('浏览器没让网页直接写剪贴板')}</span><button class="btn">${t('复制')}</button>`;
  el.querySelector('button').onclick = () => toClipboard(text).then(ok => { el.remove(); toast(ok ? t('已复制到剪贴板') : t('浏览器不让复制'), ok); if (xt) xt.term.focus(); });
  $('#toasts').appendChild(el);
  setTimeout(() => el.remove(), 15000);
}
let termTries = 0, termLast = '';  // (how many times in a row a cut terminal was gone back to, and which)
async function drawTerm(s, again) {
  if (termFor === s.id && $('#xterm')) return;
  closeTerm();
  termFor = s.id;
  if (termLast !== s.id) { termLast = s.id; termTries = 0; }
  $('#tabBody').innerHTML = `<div class="s-body full"><div class="term-wrap"><div id="xterm"></div><div class="term-note" id="termNote" hidden></div></div></div>`;
  fitTerm();
  if (!s.loc) return termNote(t('进不去'), s.group ? t('这个组已经不在了。') : t('这个会话不在 Zellij 或 tmux 里。'));
  try { await loadXterm(); } catch { return termNote(t('终端组件没加载出来'), t('刷新页面再试一次。'), true); }
  if (termFor !== s.id || !$('#xterm')) return;
  const term = new Terminal({ fontFamily: '"JetBrains Mono", "SF Mono", Menlo, monospace', fontSize: 13, lineHeight: 1.15, cursorBlink: true, scrollback: 5000,
    macOptionClickForcesSelection: true,  // (⌥-drag selects in the page while Zellij has the mouse, as ⇧-drag does elsewhere; ⌘C copies it)
    theme: { background: '#0b0b0d', foreground: '#e6e6ea', cursor: '#e6e6ea', selectionBackground: 'rgba(255,255,250,.22)' } });
  term.parser.registerOscHandler(52, d => { const i = d.indexOf(';'); if (i >= 0) copyOut(d.slice(i + 1)); return true; });
  const fit = new FitAddon.FitAddon();
  term.loadAddon(fit);
  term.open($('#xterm'));
  try { term.loadAddon(new WebglAddon.WebglAddon()); } catch {}  // (draws box and powerline glyphs itself; the plain renderer stays without WebGL)
  try { fit.fit(); } catch {}
  const at = s.group ? `group=${encodeURIComponent(s.group)}&pane=${encodeURIComponent(s.pane || '')}` : `id=${encodeURIComponent(s.id)}`;
  const ws = new WebSocket(`${location.protocol === 'https:' ? 'wss' : 'ws'}://${location.host}/api/term?${at}&cols=${term.cols}&rows=${term.rows}`);
  let opened = 0;
  ws.binaryType = 'arraybuffer';
  const enc = new TextEncoder(), send = b => ws.readyState === 1 && ws.send(b);
  ws.onmessage = e => term.write(new Uint8Array(e.data));
  ws.onopen = () => { opened = Date.now(); };
  ws.onclose = e => {
    if (!xt || xt.ws !== ws) return;
    // (cut, not ended: the terminal's session is still there, and the page goes back to it by itself for some minutes)
    if (opened && Date.now() - opened > 20000) termTries = 0;
    if (e.code === 1006 && termTries < 12) {
      const wait = Math.min(1000 * 2 ** termTries++, 15000);
      termNote(tt('连接断了，正在重连', 'The connection was cut: connecting again'), t('它的会话还在，只是这个网页终端断了。'));
      setTimeout(() => { if (xt && xt.ws === ws) { termFor = null; drawTerm(s, true); } }, wait);
      return;
    }
    if (e.code !== 4001) return termNote(t('连接断开了'), t('它的会话还在，只是这个网页终端断了。'), true);
    let r = {}; try { r = JSON.parse(e.reason); } catch {}
    termNote(t('没有接上，免得 Zellij 崩掉'), t('这个 Zellij 已经开着 {held} 个文件，上限 {limit}。网页终端是它的又一个客户端，要再开约 {need} 个；超过上限 Zellij 会崩掉，里面的会话全部结束。先关掉一个连着它的终端再试；要多连几个，调高上限后重启 Zellij（见 README）。', { held: r.held, limit: r.limit, need: r.need }), true);
  };
  term.onData(d => send(enc.encode(d)));
  term.onBinary(d => send(Uint8Array.from(d, c => c.charCodeAt(0) & 255)));
  term.onResize(({ cols, rows }) => send(JSON.stringify({ cols, rows })));
  const ro = new ResizeObserver(() => { try { fit.fit(); } catch {} });
  ro.observe($('#xterm'));
  document.fonts.ready.then(() => { try { fit.fit(); } catch {} });  // (measured again in its own font)
  xt = { term, ws, ro };
  // (gone back to by itself: the keyboard stays where the person has it by now)
  if (!again || !document.activeElement || document.activeElement === document.body) term.focus();
}
function fitTerm() { const b = $('.s-body.full'); if (b) { const top = b.getBoundingClientRect().top; b.style.height = `calc(100vh - ${top}px - 30px)`; } }
window.addEventListener('resize', () => { applySideW(); fitTerm(); });

function drawMsgs(s) {
  const thread = (S.talk || []).filter(m => m.from === s.name || m.to === s.name);
  draw('msgs', [s.id, thread.map(m => m.key)], () => {
    $('#tabBody').innerHTML = `<div class="s-body"><div class="panel" style="max-width:820px"><h4>${t('和它有关的消息')}<span class="r hint">${t('{n} 条', { n: thread.length })}</span></h4>${thread.length ? thread.map(m => `
      <div class="m${openMsgs.has(m.key) ? ' open' : ''}" data-msg="${esc(m.key)}">${face(m.from)}<div><div class="route"><b>${esc(who(m.from))}</b>${I.arrow}<b>${esc(who(m.to))}</b><time>${clock(m.at)}</time></div><div class="txt">${md(m.text)}</div></div></div>`).join('') : `<div class="hint">${t('还没有。')}</div>`}</div></div>`;
  });
}

// ---------- the queue ----------
let qMode = 'auto';
const QST = { ready: '可以发了', waiting: '在等', checking: '助手在看', held: '先等等', sent: '已发出', dropped: '不用发了' };
// who should take it: the assistant picks within the group (or offers a new session there)
let REC = null;
async function recommend() {
  const text = $('#qText').value.trim();
  if (!text) { $('#qText').focus(); return; }
  const v = $('#qTo').value, kind = v[0], val = v.slice(2);
  const group = kind === 'g' ? val : kind === 's' ? ((S.sessions.find(s => s.name === val) || {}).loc || {}).session || '' : '';
  $('#qRec').innerHTML = `<div class="rec"><p class="hint">${group ? t('助手在看 {p} 组里各个会话在做什么……', { p: esc(groupName(group)) }) : t('助手在看各个会话在做什么……')}</p></div>`;
  const j = await api('recommend', { text, group }).catch(e => ({ ok: false, msg: e.message }));
  if (!j.ok) { $('#qRec').innerHTML = `<div class="rec"><p class="hint">${esc(j.msg || t('助手没给出建议'))}</p></div>`; return; }
  REC = { ...j, text };
  $('#qRec').innerHTML = `<div class="rec"><h4>${t('助手的建议')}</h4>
    ${j.to ? `<div class="rec-opt"><div><b>${t('交给「{n}」', { n: esc(j.to.title || j.to.name) })}</b><span>${esc(j.to.name)} · ${esc(groupName(j.to.group || '~none'))}</span><p>${esc(j.why)}</p></div><button class="btn primary" data-rec="to">${t('交给它')}</button></div>` : ''}
    ${j.new ? `<div class="rec-opt"><div><b>${t('新开一个 {k} 会话', { k: esc(FULL[j.new.kind] || j.new.kind) })}</b><span>${esc(groupName(j.new.group))} · ${esc(home(j.new.cwd))}${j.new.name ? ' · ' + esc(j.new.name) : ''}</span><p>${esc(j.new.why)}</p></div><button class="btn${j.to ? '' : ' primary'}" data-rec="new">${t('新建并交给它')}</button></div>` : ''}
    ${!j.to && !j.new ? `<p class="hint">${esc(j.why || t('没找到合适的会话'))}</p>` : ''}</div>`;
}
async function takeRec(which) {
  const r = REC;
  if (!r) return;
  const j = which === 'to'
    ? await post('queue', { do: 'add', text: r.text, to: r.to.name, mode: qMode })
    : await post('new', { kind: r.new.kind, group: r.new.group, mux: muxOf(r.new.group || ''), cwd: r.new.cwd, name: r.new.name, prompt: r.text, task_title: r.text, jump: false });
  if (j && j.ok && which === 'to') todoTask(S.sessions.find(x => x.name === r.to.name), r.text, false);
  if (j && j.ok && REC === r) {
    if ($('#qText') && $('#qText').value.trim() === r.text) $('#qText').value = '';
    if ($('#qRec')) $('#qRec').innerHTML = '';
    REC = null;
  }
}
function renderQueue() {
  draw('qmic', [S.voice && S.voice.on], () => { if ($('#qMic')) $('#qMic').innerHTML = micBtn('qText'); });
  const sel = $('#qTo');
  if (sel) {
    const live = S.sessions.filter(s => !s.unknown && !['gone', 'ended'].includes(s.state));
    const opts = [...Object.keys(S.groups || {}).map(g => [`g:${g}`, t('{g} 组里先空下来的会话', { g })]), ['g:', t('任何一个先空下来的会话')], ...live.map(s => [`s:${s.name}`, `${titleOf(s)} · ${s.name}`])];
    const key = opts.map(o => o[0]).join();
    if (sel.dataset.opts !== key) { const cur = sel.value; sel.innerHTML = opts.map(([v, l]) => `<option value="${esc(v)}">${esc(l)}</option>`).join(''); sel.dataset.opts = key; if (cur) sel.value = cur; }
  }
  const q = S.queue || [];
  const sec = (title, list) => list.length ? `<div class="q-sec"><h3>${t(title)} · ${list.length}</h3>${list.map(qItem).join('')}</div>` : '';
  draw('queue', [q, tick()], () => {
    $('#qList').innerHTML = (sec('可以发了', q.filter(i => i.status === 'ready')) + sec('排着', q.filter(i => ['waiting', 'checking', 'held'].includes(i.status))) +
      sec('已发出', q.filter(i => i.status === 'sent').slice(0, 20)) + sec('不用发了', q.filter(i => i.status === 'dropped').slice(0, 20))) || `<div class="hint">${t('还没有排队的事。')}</div>`;
  });
}
function qItem(i) {
  const target = i.to ? i.to : i.group ? t('{g} 组里先空下来的', { g: i.group }) : t('任何一个先空下来的');
  const acts = i.sending ? '' : i.status === 'ready' ? `<button class="btn primary" data-q="send" data-id="${i.id}">${t('发给 {n}', { n: esc(i.ready_to || i.to) })}</button><button class="btn" data-q="drop" data-id="${i.id}">${t('不发了')}</button>`
    : ['waiting', 'held', 'checking'].includes(i.status) ? `${i.to ? `<button class="btn" data-q="send" data-id="${i.id}" title="${t('不等了，现在就发')}">${t('现在就发')}</button>` : ''}<button class="btn" data-q="drop" data-id="${i.id}">${t('不发了')}</button>`
      : i.status === 'dropped' ? `<button class="btn" data-q="restore" data-id="${i.id}">${t('重新排上')}</button><button class="btn" data-q="delete" data-id="${i.id}">${t('删除')}</button>`
        : `<button class="btn" data-q="delete" data-id="${i.id}">${t('删除')}</button>`;
  return `<div class="q-item ${i.status}"><span class="bar4"></span><div>
    <div class="txt">${esc(i.sent_text || i.text)}</div>
    <div class="meta"><span>${t('交给')} <b>${esc(target)}</b></span><span>${t(QST[i.status] || i.status)}${i.status === 'sent' && i.sent_to ? ' → ' + esc(i.sent_to) : ''}</span><span>${i.mode === 'auto' ? t('助手确认后自动发') : t('空了提醒我')}</span><span>${t('{t}前写的', { t: ago(i.created) })}</span></div>
    ${i.note ? `<div class="note">${esc(i.note)}</div>` : ''}</div><div class="acts">${acts}</div></div>`;
}

// ---------- status bar ----------
function drawStatus() {
  const sm = S.summarizer || {}, a = S.about || {};
  $('#status').innerHTML = `<span>${sm.error ? `<span class="warn">${t('总结模型出错，去设置里看看')}</span>` : `${t('总结：{m}', { m: esc(a.model || '') })}${sm.busy ? t(' · 正在更新') : ''}`}</span>
    <span class="r">${t('刷新于 {t}', { t: agoT(lastOk / 1000) })}</span><span>Sturnus ${esc(S.version)}</span>`;
}

// ---------- palette ----------
let palIndex = 0;
function openPalette() { closeOverlays(); $('#palette').hidden = false; $('#paletteQ').value = ''; palIndex = 0; drawPalette(); setTimeout(() => $('#paletteQ').focus(), 20); }
function palPlaces() {  // (workspaces and projects whose name matches: before the sessions)
  const q = $('#paletteQ').value.trim().toLowerCase();
  if (!q) return [];
  return [...(S.workspaces || []).filter(w => w.name.toLowerCase().includes(q)).map(w => ({ href: `#/w/${encodeURIComponent(w.key)}`, label: w.name, sub: t('工作区 · {p}', { p: home(w.path) }), ws: w })),
    ...Object.values(S.projects || {}).filter(p => p.name.toLowerCase().includes(q)).slice(0, 6).map(p => ({ href: `#/p/${encodeURIComponent(p.key)}`, label: p.name, sub: t('项目 · {w}', { w: (wsOf(p.workspace) || {}).name || '' }) }))].slice(0, 8);
}
function palItems() {
  const q = $('#paletteQ').value.trim().toLowerCase();
  const order = s => ({ waiting: 0, asking: 1, blocked: 2, review: 3, working: 4, idle: 5 }[standing(s)[0]] ?? 9);
  return S.sessions.filter(s => !q || [s.name, s.title, s.summary, s.cwd, FULL[s.kind], s.loc && s.loc.session].some(x => String(x || '').toLowerCase().includes(q)))
    .sort((a, b) => order(a) - order(b) || (b.at || 0) - (a.at || 0));
}
const palAll = () => [...palPlaces(), ...palItems()];
const palOpen = (x, term) => { closeOverlays(); if (!x) return; if (x.href) location.hash = x.href; else go(x.id, term ? 'term' : ''); };
function drawPalette() {
  const items = palAll();
  palIndex = Math.min(palIndex, Math.max(0, items.length - 1));
  $('#paletteList').innerHTML = items.length ? items.map((s, i) => s.href ? `
    <div class="p-row${i === palIndex ? ' on' : ''}" data-pal="${i}">${s.ws ? `<span class="wsdot lg" style="--t:${wsColor(s.ws)}">${esc(s.label.slice(0, 1).toUpperCase())}</span>` : s.mk ? mark(s.mk[0], s.mk[1], 'sm') : `<span class="mark sm pj">${s.icon || (s.said ? I.chat : I.folder)}</span>`}
      <div class="t"><b>${esc(s.label)}</b><div>${s.subHtml || esc(s.sub)}</div></div><span class="loc">${esc(s.loc || '')}</span></div>` : `
    <div class="p-row${i === palIndex ? ' on' : ''}" data-pal="${i}">${mark(s.kind, standing(s)[0], 'sm')}
      <div class="t"><b>${esc(titleOf(s))}</b><div>${esc(s.name)} · ${esc(s.summary || standing(s)[1])}</div></div>
      <span class="loc">${s.loc ? `${esc(groupName(s.loc.session))}:${esc(s.loc.pane)}` : esc(folder(s.cwd))}</span></div>`).join('') : `<div class="p-sec">${t('没有匹配的工作区、项目或会话')}</div>`;
}
function closeOverlays() { for (const id of ['#palette', '#settings', '#newSess', '#taskPanel', '#phoneMenu']) $(id).hidden = true; }

// ---------- new session ----------
let NS = null, nsAsked = 0;  // (`nsAsked`: how often a form was asked for)
const NS_KINDS = ['claude', 'codex', 'shell'], nsKind = k => (NS_KINDS.includes(k) ? k : 'claude');  // (the one last used may be one there is no more)
function openNew(group, opts = {}) {
  nsAsked++;
  closeOverlays();
  const groups = Object.keys(S.groups || {});
  const withClient = groups.filter(g => S.groups[g].clients.length);
  let g = group || store.get('deck.newGroup', '');
  if (!groups.includes(g)) g = withClient[0] || groups[0] || '+';
  // (its first words are the project's, OPTS.on, or of the workspace or repository OPTS.at, as on the page of a new session.
  // Those of a task given with it have a place of their own, so that neither goes with the other; left as they were given,
  // they are given anew)
  const key = `k:${opts.on || opts.at || ''}${opts.prompt ? `|${(opts.of && opts.of.id) || opts.task || ''}` : ''}`, had = WORDS.get(key);
  if (opts.prompt && (!had || had.text === had.whole)) WORDS.set(key, { text: opts.prompt, back: [], of: opts.of || null, whole: opts.prompt });
  const at = wordsAt(key);
  NS = { kind: nsKind(store.get('deck.newKind', 'claude')), group: g, newGroup: '', mux: store.get('deck.newMux', 'zellij'), cwd: opts.cwd !== undefined ? opts.cwd : store.get('deck.newCwd', '~/projects'), name: '', at, get prompt() { return wordsOf(at.key); }, of: opts.of || null, task: opts.task || null, jump: store.get('deck.newJump', true) };
  $('#newSess').hidden = false;
  drawNew();
  setTimeout(() => { const a = document.activeElement; if ($('#nsCwd') && !(a && a.closest && a.closest('#newBody'))) $('#nsCwd').focus(); }, 60);
}
// (a new session at a workspace, of the record or a folder of the settings that is none yet; or at a repository, in the
// terminals of the workspace it is in)
function newAt(id) {
  const p = projOf(id), sp = !p && kSpace(id), w = wsOf(p ? p.workspace : id), at = p || (sp ? sp.places.find(x => x.main) || sp.places[0] : w);
  if (at) openNew((sp && sp.group) || ((w || {}).groups || [])[0] || '', { cwd: home(at.path), ...(p && p.matter ? { on: p.matter } : { at: id }) });
}
function cliText() {
  const launch = NS.kind === 'shell' ? ['$SHELL', '-l'] : (S.launch || {})[NS.kind] || [];
  const cmd = [...launch, ...(NS.kind === 'claude' && NS.name ? ['--name', NS.name] : []), ...(NS.prompt.trim() && NS.kind !== 'shell' ? [JSON.stringify(NS.prompt.trim())] : [])].join(' ');
  const isNew = NS.group === '+', g = isNew ? NS.newGroup || t('<新组名>') : groupName(NS.group);
  if ((isNew ? NS.mux : muxOf(NS.group)) === 'tmux') return `tmux ${isNew ? `new-session -d -s ${g}` : `new-window -t ${g}:`} -c ${NS.cwd} -- ${cmd}`;
  return `zellij --session ${g} action new-tab  →  cd ${NS.cwd} && ${cmd}`;
}
function drawNew() {
  const groups = Object.keys(S.groups || {}), isNew = NS.group === '+';
  const muxes = S.muxes || ['zellij'];
  $('#newBody').innerHTML = `<h3>${t('新建会话')}</h3><p class="lead">${t('在一个组（Zellij 或 tmux 会话）里开一个新标签页或窗口，把 agent 跑起来。之后在这里和在终端里都能管理它。')}</p>
    <div class="f-row"><label>${t('开什么')}</label><div class="choice">${NS_KINDS.map(k => `
      <button type="button" class="${NS.kind === k ? 'on' : ''}" data-kind="${k}">${mark(k, '', 'sm')}<div><b>${k === 'shell' ? t('终端') : FULL[k]}</b><span>${t({ claude: '对话与长任务', codex: '终端里的编码', shell: '组里的一个 shell' }[k])}</span></div></button>`).join('')}</div></div>
    <div class="f-row top"><label>${t('组')}</label><div class="choice groups">${groups.map(n => `
      <button type="button" class="${NS.group === n ? 'on' : ''}" data-group="${esc(n)}"><b>${esc(groupName(n))}${muxTag(n)}</b><span>${t('{n} 个会话', { n: S.groups[n].agents })} · ${S.groups[n].clients.length ? t('有终端连着') : t('后台')}</span></button>`).join('')}
      <button type="button" class="newg ${isNew ? 'on' : ''}" data-group="+"><b>+ ${t('新组')}</b><span>${t('新建一个 {m} 会话', { m: muxes.length > 1 ? t('Zellij 或 tmux') : muxes[0] === 'tmux' ? 'tmux' : 'Zellij' })}</span></button></div></div>
    ${isNew ? `<div class="f-row"><label>${t('新组名')}</label><input class="field" id="nsGroup" value="${esc(NS.newGroup)}" placeholder="${t('比如 release、envhub、review')}"></div>
      ${muxes.length > 1 ? `<div class="f-row"><label>${t('用')}</label><div class="seg">${muxes.map(m => `<button type="button" data-mux="${m}" class="${NS.mux === m ? 'on' : ''}">${m === 'tmux' ? 'tmux' : 'Zellij'}</button>`).join('')}</div></div>` : ''}` : ''}
    <div class="f-row"><label>${t('目录')}</label><div class="inline"><input class="field" id="nsCwd" list="nsDirs" value="${esc(NS.cwd)}" placeholder="~/projects/..."><datalist id="nsDirs">${(S.dirs || []).map(d => `<option value="${esc(d)}">`).join('')}</datalist>
      <button type="button" class="btn" data-browse>${I.folder}${t('浏览')}</button></div></div>
    ${NS.tree ? `<div class="f-row top"><label></label><div class="tree" id="nsTree"></div></div>` : ''}
    <div class="f-row"><label>${t('名字')}</label><input class="field" id="nsName" value="${esc(NS.name)}" placeholder="${t('可选：会话、amail 和窗格标题都用这个名字')}"></div>
    ${NS.kind === 'shell' ? '' : `<div class="f-row top"><label>${t('初始任务')}</label><div class="with-mic"><textarea class="area" id="nsPrompt" data-words="${esc(NS.at.key)}" rows="3"${NS.busy ? ' readonly' : ''} placeholder="${t('可选：开起来就交给它的第一件事')}"></textarea>${micBtn('nsPrompt')}</div></div>`}
    <div class="f-row top"><label>${t('等同于')}</label><div class="code" id="nsCli">${esc(cliText())}</div></div>
    <div class="f-foot"><label class="check"><input type="checkbox" id="nsJump" ${NS.jump ? 'checked' : ''}> ${t('建好后打开它')}</label><button class="btn" data-close>${t('取消')}</button><button class="btn primary" id="nsGo">${I.plus}${t('新建')}</button></div>`;
  wordsFill($('#newBody'));
  if (NS.tree) drawTree(NS.treeAt || NS.cwd || '~');
}
// the folders of the machine the deck runs on (the page may be on another computer: not the browser's file picker)
async function drawTree(path) {
  const box = $('#nsTree');
  if (!box) return;
  const j = await api('dirs', { path }).catch(e => ({ ok: false, msg: e.message }));
  if (!j.ok) { box.insertAdjacentHTML('afterbegin', `<p class="hint">${esc(j.msg)}</p>`); return; }
  NS.treeAt = j.path; NS.treeShow = j.show;
  const parts = j.path.split('/').filter(Boolean);
  const crumbs = `<a data-dir="/">/</a>` + parts.map((p, i) => `${i ? '<span>/</span>' : ''}<a data-dir="${esc('/' + parts.slice(0, i + 1).join('/'))}">${esc(p)}</a>`).join('');
  box.innerHTML = `<div class="tree-top"><div class="crumb">${crumbs}</div>
      <input class="field" id="treeQ" placeholder="${t('筛选')}" autocomplete="off"></div>
    <div class="tree-list">${j.dirs.map(n => `<div class="tree-d" data-dir="${esc(j.path.replace(/\/$/, '') + '/' + n)}">${I.folder}${esc(n)}</div>`).join('') || `<p class="hint">${t('这里没有子目录')}</p>`}${j.more ? `<p class="hint">${t('还有 {n} 个没列出，用筛选找', { n: j.more })}</p>` : ''}</div>
    <div class="tree-foot"><span class="hint">${esc(j.show)}</span><button type="button" class="btn primary" data-pick>${t('选这个目录')}</button></div>`;
  $('#treeQ').addEventListener('input', e => { const v = e.target.value.toLowerCase(); document.querySelectorAll('.tree-d').forEach(d => { d.hidden = !d.textContent.toLowerCase().includes(v); }); });
}

function readNew() {
  if (!NS) return;
  const v = id => ($(id) ? $(id).value : null);
  NS.cwd = v('#nsCwd') ?? NS.cwd; NS.name = (v('#nsName') ?? NS.name).trim();
  if ($('#nsGroup')) NS.newGroup = $('#nsGroup').value.trim();
  if ($('#nsJump')) NS.jump = $('#nsJump').checked;
}
async function submitNew() {
  readNew();
  const isNew = NS.group === '+', mux = isNew ? ((S.muxes || []).includes(NS.mux) ? NS.mux : (S.muxes || ['zellij'])[0]) : muxOf(NS.group);
  const group = isNew ? (NS.newGroup && mux === 'tmux' ? 'tmux:' + NS.newGroup : NS.newGroup) : NS.group;
  if (!group) { toast(t('先选一个组，或给新组起个名字'), false); return; }
  if (!NS.cwd) { toast(tt('先选一个目录', 'Pick a folder first'), false); if ($('#nsCwd')) $('#nsCwd').focus(); return; }
  // (what is written is what it was started with, until that is known: as kept.js's kStart)
  const from = NS, words = NS.kind === 'shell' ? '' : NS.prompt.trim(), wait = on => { from.busy = on; if (NS !== from) return; if ($('#nsGo')) $('#nsGo').disabled = on; if ($('#nsPrompt')) $('#nsPrompt').readOnly = on; };
  wait(true);
  const j = await post('new', { kind: NS.kind, group, mux, cwd: NS.cwd, name: NS.name, prompt: words, task: NS.task, jump: false });
  if (j && j.ok) wordsGone(from.at.key, words);
  if (j && j.ok && j.kept && words) document.dispatchEvent(new CustomEvent('kstarted', { detail: { kept: j.kept, text: words, of: from.of } }));
  wait(false);
  if (NS !== from) return;  // (it was closed meanwhile, and maybe opened anew for something else: that one stays as it is)
  if (j && j.ok) {
    store.set('deck.newKind', NS.kind); store.set('deck.newGroup', group); store.set('deck.newMux', mux); store.set('deck.newCwd', NS.cwd); store.set('deck.newJump', NS.jump);
    closeOverlays();
    if (j.term) { if (NS.jump) location.hash = `#/term/${encodeURIComponent(j.term.group)}/${encodeURIComponent(j.term.pane)}`; return; }
    if (NS.jump) { const want = NS.name; setTimeout(() => { const s = S.sessions.find(x => (want && x.name === want) || (x.starting && x.loc && x.loc.session === group)); if (s) go(s.id); }, 2500); }
  }
}

// ---------- settings ----------
let pane = 'models';
const MODEL_HINTS = { claude: ['haiku', 'sonnet', 'opus'], codex: [''], pi: [''], api: [] };
function openSettings() {
  closeOverlays(); VE = null; $('#settings').hidden = false; drawSettings();
  // (the agents' own lists of their models, read anew: a version may have come out since)
  agAsk(true).then(() => { const f = document.activeElement; if (!$('#settings').hidden && pane === 'models' && !Object.keys(MB).length && !mEdits().length && !(f && $('#settingsBody').contains(f))) drawSettings(); });
}
// (what is typed or chosen in the models' blocks and not saved: [role, field, value]; and the settings drawn anew after
// ROLE was saved, with that of the others as it stands, and the cursor where it was)
const mField = (role, f) => document.querySelector(`#settingsBody .mblock[data-role="${role}"] [data-f="${f}"]`);
const mEdits = () => [...document.querySelectorAll('#settingsBody .mblock[data-role] [data-f]')].filter(f => f.value !== (f.tagName === 'SELECT' ? ([...f.options].find(o => o.defaultSelected) || f.options[0] || {}).value : f.defaultValue)).map(f => [f.closest('.mblock').dataset.role, f.dataset.f, f.value]);
function mRedraw(role) {
  const edits = mEdits().filter(x => x[0] !== role), on = document.activeElement, at = on && on.dataset && on.dataset.f && on.closest('.mblock');
  drawSettings();
  for (const [r, f, v] of edits) { const x = mField(r, f); if (x) x.value = v; }
  const x = at && at.dataset.role !== role && mField(at.dataset.role, on.dataset.f);
  if (x) x.focus();
}
// (the model a role runs on, in words: one that follows the newest version says so, and which that is now)
const mnow = m => (['claude', 'codex'].includes(m.source) && m.model && AG.j ? `${agFull(m.source, m.model)} · ${FULL[m.source]}` : mlabel(m.label));
// (how the reports of days, weeks, months and years are made: by themselves or only when opened; whether a week's also
// looks outside; and what that looks for — a list the person can change, kept as a draft here until it is saved)
let RF = null;
function reviewBlock() {
  const r = S.review || {}, seg = (k, on) => `<div class="seg">${[[1, tt('开', 'On')], [0, tt('关', 'Off')]].map(([v, l]) => `<button data-rv-set="${k}:${v}" class="${!!on === !!v ? 'on' : ''}">${l}</button>`).join('')}</div>`;
  const flows = RF || r.flows || [], can = (S.models.report || {}).source === 'claude';
  return `<h3 class="set-h">${tt('简报', 'Briefings')}</h3>
    <div class="opt"><div><h4>${tt('自动写简报', 'Write the reports by themselves')}</h4><p>${tt('一天过完（凌晨 4 点算一天的开始）写日报，一周、一个月、一年过完写周报、月报、年报；以前的日子也会补上。关掉后，只在你打开某一份时才写。', 'A day’s report is written when the day is over (a day begins at 4 in the morning), a week’s, month’s and year’s when theirs are; earlier days are caught up on. Switched off, one is written only when you open it.')}</p></div>${seg('on', r.on)}</div>
    <div class="opt"><div><h4>${tt('周报里找「外面的新东西」', 'A week’s look outside')}</h4><p>${tt('周报写好后，按这一周在做的事去网上找新工具、现成解法、类似的项目和值得读的文章。分两步：先由不带任何工具的模型从周报里定出题目，题目只用通用的说法；再把题目单独交给只带搜索工具的模型。题目和搜索词里出现你的工作区、项目目录或登录名的，会被去掉（普通的词不算名字）；这只挡名字，题目本身仍然说的是你在做的那类事。', 'Once a week’s report is written, the web is searched for new tools, ready solutions, like projects and reading on what the week was about. In two steps: a model with no tools draws subjects from the report, in general words; a model with the web search alone is given the subjects only. A subject or search word that names a workspace, a project folder or your login is taken out (an ordinary word is no name); this stops names, and a subject still says what kind of thing you work on.')}${can ? '' : `<br><b>${tt('现在的回顾模型不是 Claude Code，搜索不了。', 'The review model is not Claude Code now: it cannot search.')}</b>`}</p></div>${seg('look', r.look && can)}</div>
    <div class="rf"><h4>${tt('找哪几类东西', 'What to look for')}</h4>
      ${flows.map((f, i) => `<div class="rf-row"><label class="check" title="${tt('这一类找不找', 'Whether this kind is looked for')}"><input type="checkbox" data-rf="${i}:on" ${f.on !== false ? 'checked' : ''}></label><input class="field" data-rf="${i}:name" value="${esc(f.name)}" placeholder="${tt('名字', 'Name')}" aria-label="${tt('名字', 'Name')}"><textarea class="area" rows="3" data-rf="${i}:ask" placeholder="${tt('要找什么，一两句话', 'What to look for, a line or two')}" aria-label="${tt('要找什么', 'What to look for')}">${esc(f.ask)}</textarea><button class="ks-ib" data-rf-del="${i}" title="${tt('去掉这一类', 'Take this kind out')}" aria-label="${tt('去掉这一类', 'Take this kind out')}">${KI.x}</button></div>`).join('')}
      <div class="rf-acts"><button class="btn" data-rf-add>${I.plus}${tt('加一类', 'Add a kind')}</button><button class="btn" data-rf-usual>${tt('恢复成原来的四类', 'Back to the usual four')}</button><span class="sp"></span><button class="btn primary" data-rf-save ${RF ? '' : 'disabled'}>${tt('保存', 'Save')}</button></div></div>`;
}
function rfRead() {  // (the list as it stands in its fields now)
  RF = (RF || (S.review || {}).flows || []).map((f, i) => { const v = k => document.querySelector(`[data-rf="${i}:${k}"]`); return v('name') ? { id: f.id, name: v('name').value, ask: v('ask').value, on: v('on').checked } : f; });
}
document.addEventListener('input', e => { if (e.target.closest && e.target.closest('[data-rf]') && document.querySelector('[data-rf-save]')) document.querySelector('[data-rf-save]').disabled = false; });
function modelBlock(role, title, what) {
  const m = (S.models || {})[role] || { source: 'claude' };
  const src = (MB[role] && MB[role].source) || m.source, v = src === m.source ? m.model : (MODEL_HINTS[src] || [''])[0], list = ['claude', 'codex'].includes(src) ? agModels(src) : [];
  const own = src === 'codex' && (agOf('codex') || {}).own, field = !list.length || (MB[role] || {}).typed
    ? `<input class="field" data-f="model" value="${esc(v)}" placeholder="${src === 'codex' || src === 'pi' ? t('留空用它自己的默认模型') : t('模型名')}">`
    : `<select class="field" data-f="model" data-mpick>${agModelOpts(src, v || '', src === 'codex' ? tt(`Codex 自己的默认${own && own.model ? '：' + agName('codex', own.model) : ''}`, `Codex’s own default${own && own.model ? ': ' + agName('codex', own.model) : ''}`) : v ? null : tt('它自己的默认', 'Its own default'))}<option value="+">${tt('自己填一个名字…', 'Type a name…')}</option></select>`;
  return `<div class="mblock" data-role="${role}"><h4>${title}</h4><div class="what">${what}</div><div class="what now">${tt('现在用的：', 'It runs on ')}<b>${esc(mnow(m))}</b></div>
    <div class="f-row"><label>${t('运行在')}</label><div class="seg">${[['claude', 'Claude Code'], ['codex', 'Codex'], ['pi', 'pi'], ['api', 'API']].filter(([k]) => !m.sources || m.sources.includes(k)).map(([k, l]) => `<button type="button" data-src="${k}" class="${src === k ? 'on' : ''}">${l}</button>`).join('')}</div></div>
    <div class="f-row"><label>${t('模型')}</label>${field}</div>
    ${src === 'api' ? `<div class="f-row"><label>${t('接口地址')}</label><input class="field" data-f="url" value="${esc(m.url || '')}" placeholder="https://api.example.com/v1"></div>
      <div class="f-row"><label>API Key</label><input class="field" data-f="key" type="password" value="${esc(m.key || '')}" placeholder="${t('只存在本机（权限 600）')}"></div>` : ''}
    <div class="f-row"><label></label><div class="inline"><button class="btn" data-mact="test">${t('测试')}</button><button class="btn primary" data-mact="save">${t('保存并使用')}</button></div></div>
    <div class="result" id="res-${role}"></div></div>`;
}
const MB = {};
// (add-ons: what other programs add to Sturnus. The deck's addons.view() tells of each; every word of theirs is escaped,
// and nothing of an add-on runs in this page)
const aw = v => esc((v && (LANG === 'en' ? v.en : v.zh)) || '');
const adEvery = s => s % 3600 === 0 ? tt(`每 ${s / 3600} 小时`, `every ${s / 3600} h`) : tt(`每 ${Math.round(s / 60)} 分钟`, `every ${Math.round(s / 60)} min`);
const adWhen = at => new Date(at * 1000).toLocaleString(LANG === 'en' ? 'en-GB' : 'zh-CN', { month: 'numeric', day: 'numeric', hour: '2-digit', minute: '2-digit' });
function adLast(t) {
  if (t.busy) return tt('正在做', 'At work now');
  const l = t.last;
  return l ? `${tt('上一次：', 'Last: ')}${adWhen(l.at)}${l.ok ? '' : tt('，没做成', ', failed')}${aw(l.note) ? ' · ' + aw(l.note) : ''}` : '';
}
function addonsPane() {
  const list = S.addons || [];
  const one = a => a.error ? `<div class="mblock"><h4 class="mono">${esc(a.id)}</h4><div class="what">${tt('没有装上：', 'Not loaded: ')}${esc(a.error)}</div></div>` : `<div class="mblock ad" data-ad="${esc(a.id)}">
      <div class="opt"><div><h4>${aw(a.name)} <small class="hint">${esc(a.version)}</small></h4><p>${aw(a.about)}</p></div>
        <label class="switch"><input type="checkbox" data-ad-on="${esc(a.id)}" ${a.on ? 'checked' : ''} ${a.ready || a.on ? '' : 'disabled'} aria-label="${aw(a.name)}"></label></div>
      ${aw(a.status) ? `<div class="what">${aw(a.status)}</div>` : ''}
      ${a.settings.map(f => `<div class="f-row"><label>${aw(f.name)}</label><input class="field" data-ad-field="${esc(f.id)}" ${f.kind === 'secret' ? 'type="password" autocomplete="off"' : ''} value="${f.kind === 'secret' ? '' : esc(f.value || '')}" placeholder="${f.kind === 'secret' && f.value ? tt('已保存；要换才填', 'Saved; fill in to replace it') : aw(f.hint)}"></div>`).join('')}
      ${a.settings.length || a.links.length ? `<div class="f-row"><label></label><div class="inline">${a.settings.length ? `<button class="btn primary" data-ad-save="${esc(a.id)}">${tt('保存', 'Save')}</button>` : ''}${a.links.filter(l => /^https?:\/\//.test(l.url)).map(l => `<a class="btn" href="${esc(l.url)}" target="_blank" rel="noopener noreferrer">${aw(l.name)}</a>`).join('')}</div></div>` : ''}
      ${a.rows.length ? `<dl class="kv said">${a.rows.map(r => `<dt>${aw(r.name)}</dt><dd>${aw(r.value)}</dd>`).join('')}</dl>` : ''}
      ${a.tasks.map(k => `<div class="opt"><div><h4>${aw(k.name)} <small class="hint">${adEvery(k.every)}</small></h4><p>${aw(k.about)}${adLast(k) ? `<br>${adLast(k)}` : ''}</p></div><button class="btn" data-ad-task="${esc(a.id)}:${esc(k.id)}" ${k.busy || !a.on ? 'disabled' : ''}>${tt('现在做一次', 'Run now')}</button></div>`).join('')}</div>`;
  return `<h3>${tt('程序和插件', 'The program and its plugins')}</h3>${window.plugPane ? plugPane() : ''}<p class="lead">${tt('别的程序加到 Sturnus 上的功能。Sturnus 给插件三样东西：会话开始、一轮结束、会话结束时告诉它；按时运行它（在「定时」页能看到）；在这里显示它的设置和状态。插件是在这台机器上以你的身份运行的程序，所以只能由你在命令行里装：', 'What other programs add to Sturnus. It gives an add-on three things: word when a session starts, a turn ends or a session ends; runs by the clock (shown on the By the clock page); its settings and state shown here. An add-on is a program that runs as you on this machine, so only you put one in, at the command line: ')}<span class="mono">sturnus addon add ${tt('文件夹', 'DIR')}</span></p>
    ${list.length ? list.map(one).join('') : `<div class="calm">${tt('还没有装插件。', 'No add-ons yet.')}</div>`}`;
}
function drawSettings() {
  document.querySelectorAll('#settingsNav button').forEach(b => b.classList.toggle('on', b.dataset.pane === pane));
  const a = S.about || {}, th = store.get('deck.theme', 'auto');
  $('#settingsBody').innerHTML = {
    models: `<h3>${t('助手与模型')}</h3>
      <div class="opt"><div><h4>${t('agent 的工作语言')}</h4><p>${t('总结、简报、助手的回答、帮你起草的话用哪种语言写。已经写好的，等它们下次更新时换过来。')}</p></div><div class="seg">${[['zh', '中文'], ['en', 'English']].map(([k, l]) => `<button data-work-lang="${k}" class="${(S.work_lang || 'zh') === k ? 'on' : ''}">${l}</button>`).join('')}</div></div><p class="lead">${t('可以用本机装的任何 agent 运行时（Claude Code、Codex、pi，用它们自己的登录），也可以接一个 API。保存后马上生效。')}${LANG === 'en' ? ' ' : ''}${tt('选「最新版」，出了新版会自动换过去，括号里写着现在是哪个；要一直用同一个，就选一个固定的版本。', 'One that is “newest” moves on by itself when a version comes out, and the brackets say which it is now; to stay on one, choose a version.')}</p>
      ${modelBlock('bot', 'bot', tt('读你在桌面上说的话：先用 Sturnus 的工具查（所有事情和它们各是什么、网页和在跑的服务、会话、记录、你定下的规则），再决定打开什么、发给谁、怎么答。它只拿到 Sturnus 的工具，自带的终端、文件和网络工具都关掉，所以只能选能关掉的 agent', 'Reads what you say at the desk: it first looks things up with Sturnus’s tools (every matter and what it is, pages and running servers, sessions, the record, what you settled), then decides what to open, where words go, how to answer. It gets Sturnus’s tools alone, its own terminal, file and web tools off, so only agents whose tools can be taken away are offered'))}
      ${modelBlock('assist', t('助手 agent'), t('替你看排队的事还要不要做、发给谁；帮你起草回复'))}
      ${modelBlock('summary', t('总结模型'), t('给每个会话起任务名、写进展、判断要不要你处理、记下决定（用小而快的模型就好）'))}
      ${modelBlock('report', tt('简报模型', 'Briefing model'), tt('写日报、周报、月报、年报：一天一篇，篇幅长，值得用好一点的模型', 'Writes the reports of days, weeks, months and years: one a day, long, worth a better model'))}
      ${reviewBlock()}
      ${S.summarizer && S.summarizer.error ? `<div class="code">${t('最近一次总结出错：{m}', { m: esc(S.summarizer.error) })}</div>` : ''}`,
    look: `<h3>${t('显示')}</h3><p class="lead">${t('这台机器上的显示偏好。')}</p>
      <div class="opt"><div><h4>${t('语言')}</h4><p>${tt('页面用的语言；agent 写总结、简报用哪种语言，在「助手与模型」里设。', 'The language of the page; the language agents write summaries and reports in is set under Assistant & models.')}</p></div><div class="seg">${[['auto', t('跟随系统')], ['zh', '中文'], ['en', 'English']].map(([k, l]) => `<button data-lang-set="${k}" class="${store.get('deck.lang', 'auto') === k ? 'on' : ''}">${l}</button>`).join('')}</div></div>
      <div class="opt"><div><h4>${t('主题')}</h4><p>${t('跟随系统，或固定浅色、深色。')}</p></div><div class="seg">${[['auto', '跟随系统'], ['light', '浅色'], ['dark', '深色']].map(([k, l]) => `<button data-theme-set="${k}" class="${th === k ? 'on' : ''}">${t(l)}</button>`).join('')}</div></div>
      <div class="opt col"><div><h4>${t('页面配色')}</h4><p>${t('外框和中间页面的颜色，浅色、深色主题都适用。')}</p></div>
        <div class="skin-pick">${Object.entries(SKIN).map(([k, l]) => `<button class="wsc-card${store.get('deck.skin', 'graphite') === k ? ' on' : ''}" data-skin-set="${k}" aria-pressed="${store.get('deck.skin', 'graphite') === k}">
          <span class="skin-prev" data-skin="${k}"><i class="r"><b></b><b></b><b></b></i><i class="c"><b></b><b></b><b></b><b></b></i><i class="s"><b></b><b></b><b></b></i></span><b>${t(l)}</b></button>`).join('')}</div></div>
      <div class="opt col"><div><h4>${t('工作区图标')}</h4><p>${t('最左边那条栏里工作区的颜色。')}</p></div>
        <div class="wsc-pick">${Object.entries(WSC).map(([k, l]) => `<button class="wsc-card${store.get('deck.wsColor', 'graphite') === k ? ' on' : ''}" data-wscolor="${k}" aria-pressed="${store.get('deck.wsColor', 'graphite') === k}">
          <span class="wsc-prev" data-look="${k}">${[['S', 0], ['N', 1], ['D', 3]].map(([c, i]) => `<i style="--t:${MUTED[i]}">${c}</i>`).join('')}</span><b>${t(l)}</b></button>`).join('')}</div></div>
      <div class="opt"><div><h4>${t('窗格标题')}</h4><p>${t('用「状态 · 会话名 · 在做的事」做每个 agent 窗格的标题，在 Zellij 或 tmux 里一眼认出是哪个（tmux 要开 pane-border-status 才看得到）。')}</p></div><label class="switch"><input type="checkbox" id="paneTitles" ${S.pane_titles ? 'checked' : ''}></label></div>`,
    voice: voicePane(),
    addons: addonsPane(),
    access: `<h3>${t('访问')}</h3><div id="accessBody"></div>`,
    about: `<h3>Sturnus</h3><p class="lead">${t('这台机器上所有 Claude Code、Codex 会话的入口和状态。')}</p>
      <dl class="kv"><dt>${t('版本')}</dt><dd>${esc(S.version)}</dd><dt>${t('地址')}</dt><dd>http://${esc(a.listen || '')}</dd><dt>${t('运行自')}</dt><dd>${a.started ? new Date(a.started * 1000).toLocaleString(LANG === 'en' ? 'en-GB' : 'zh-CN') : ''}</dd>
        <dt>${t('程序')}</dt><dd>${esc(home(a.app))}</dd><dt>${t('源码')}</dt><dd>${esc(home(a.source || ''))}</dd><dt>${t('设置')}</dt><dd>${esc(home(a.config))}</dd></dl>
      <h4 style="margin-top:20px">${t('命令行')}</h4><div class="code">sturnus status | upgrade | uninstall [--purge]
amail status | send | ask
zellij attach &lt;${t('组名')}&gt;  |  tmux attach -t &lt;${t('组名')}&gt;</div>
      <p class="lead" style="margin-top:20px">© 2026 Ethan H.B. Zhou</p>`,
  }[pane];
  if (pane === 'access') drawAccess();
}
// ---------- the assistant: questions about the sessions, answered from what the deck knows ----------
// (what is said here is in this page's memory alone: a reload begins anew)
const ASST = { open: store.get('deck.asstOpen', false), msgs: [], busy: false };
try { localStorage.removeItem('deck.asstMsgs'); } catch {}  // (an earlier version kept it in the browser)
const ASK_SAMPLES = ['现在谁在等我？各要我做什么', '哪个会话在改登录页？', '今天定了哪些事？', '有哪些 MR 已经提了还没合？'];
function asstToggle(open = !ASST.open) {
  ASST.open = open; store.set('deck.asstOpen', open);
  $('#asst').hidden = !open; $('#asstBtn').classList.toggle('on', open);
  if (open) { $('#asstBtn').classList.remove('new'); drawAsst(true); setTimeout(() => $('#asstQ') && $('#asstQ').focus(), 30); }
}
function asstText(tx) {  // (the answer as Markdown; [[open|report|term:name]] become links to the session)
  const links = [];
  const held = String(tx).replace(/\[\[(open|report|term):([^\]]+)\]\]/g, (m, kind, name) => {
    const s = S && S.sessions.find(x => x.name === name.trim());
    links.push(s ? `<a class="s-link" data-go="${esc(s.id)}" data-tab="${kind === 'open' ? 'overview' : kind}">${mark(s.kind, standing(s)[0], 'xs')}<b>${esc(titleOf(s))}</b><em>${kind === 'report' ? t('报告') : kind === 'term' ? t('终端') : esc(s.name)}</em></a>` : esc(name.trim()));
    return `@@L${links.length - 1}@@`;
  });
  return md(held).replace(/@@L(\d+)@@/g, (m, n) => links[+n]);
}
function drawAsst(frame) {
  const box = $('#asst');
  if (!box || box.hidden || !S) return;
  if (frame || !$('#asstList')) {
    const keep = $('#asstQ') ? $('#asstQ').value : '';
    box.innerHTML = `<div class="asst-head">${I.spark}<b>${t('助手')}</b><span class="hint">${esc(mlabel(((S.models || {}).assist || {}).label))}</span>
        <button class="lnk" data-asst-clear title="${t('清空这段对话')}">${t('清空')}</button><button class="lnk x" data-asst-close title="${t('收起（⌘/Ctrl+J）')}">${t('收起')}</button></div>
      <div class="asst-list" id="asstList"></div>
      <form class="asst-in" id="asstForm" autocomplete="off"><textarea id="asstQ" rows="2" placeholder="${t('问各个会话的事：谁在等我、哪个在做什么、定过什么……  Enter 发送')}"></textarea>
        <div class="asst-row">${micBtn('asstQ')}<span class="sp"></span><button class="send" type="submit" title="${t('发送')}">${I.arrow}</button></div></form>`;
    const ta = $('#asstQ');
    ta.value = keep;
    ta.addEventListener('keydown', e => { if (e.key === 'Enter' && !e.shiftKey && !e.isComposing) { e.preventDefault(); $('#asstForm').requestSubmit(); } });
    $('#asstForm').addEventListener('submit', e => { e.preventDefault(); const q = ta.value.trim(); if (q && !ASST.busy) { ta.value = ''; asstAsk(q); } });
  }
  const list = $('#asstList');
  list.innerHTML = ASST.msgs.length ? ASST.msgs.map(m => m.who === 'user' ? `<div class="a-q">${esc(m.text)}</div>` : `<div class="a-a${m.bad ? ' bad' : ''}">${asstText(m.text)}</div>`).join('')
      + (ASST.busy ? `<div class="a-a busy"><i></i><i></i><i></i>${t('在翻各个会话……')}</div>` : '')
    : `<div class="a-empty"><p>${t('问我各个会话的事：我看得到每个会话在做什么、到哪了、定过什么、谁在等你，也能帮你找到它。')}</p>${ASK_SAMPLES.map(x => t(x)).map(x => `<button class="a-sample" data-asst-ask="${esc(x)}">${esc(x)}</button>`).join('')}</div>`;
  list.scrollTop = list.scrollHeight;
}
async function asstAsk(q) {
  ASST.msgs.push({ who: 'user', text: q }); ASST.busy = true; drawAsst(); $('#asstBtn').classList.add('busy');
  const j = await api('assistant', { q, history: ASST.msgs.slice(-7, -1) }).catch(e => ({ ok: false, msg: e.message }));
  ASST.busy = false;
  ASST.msgs.push({ who: 'assistant', text: j.ok ? j.answer : (j.msg || t('没答上来')), bad: !j.ok });
  ASST.msgs = ASST.msgs.slice(-30);
  $('#asstBtn').classList.remove('busy');
  if (!ASST.open) $('#asstBtn').classList.add('new');  // (answered while folded: a dot on the button)
  drawAsst();
}

// voice input: on or off, and the service that turns speech into text
const VS = { soniox: 'Soniox', elevenlabs: 'ElevenLabs', assemblyai: 'AssemblyAI', openai: 'OpenAI 兼容' };
const VMODEL = { soniox: 'stt-async-v3', elevenlabs: 'scribe_v1', assemblyai: 'universal', openai: 'gpt-4o-mini-transcribe' };
let VE = null;  // (the voice form being edited)
function voicePane() {
  const sv = S.voice || {}, keys = sv.keys || {}, keyed = keys[sv.provider] || (sv.provider === 'openai' && sv.url);  // (a server of one's own, such as omlx, may want no key)
  const v = VE || (VE = { provider: sv.provider || 'openai', model: sv.model || (sv.defaults || VMODEL)[sv.provider || 'openai'], url: sv.url || '', lang: sv.lang || '', key: keys[sv.provider] || '' });
  return `<h3>${t('语音输入')}</h3><p class="lead">${t('开启后，写字的地方会多一个麦克风：点一下开始说，再点一下停，转出来的文字放到光标处。录音只转给你选的服务。')}</p>
    <div class="v-now"><span class="dot ${sv.on && keyed ? 'working' : ''}"></span>${t('现在用的：')}<b>${esc(mlabel(sv.label))}</b>${keyed ? '' : ` · <em>${t('还没填 key')}</em>`}${sv.on ? '' : ` · ${t('关着')}`}</div>
    <div class="opt"><div><h4>${t('开启语音输入')}</h4><p>${window.isSecureContext ? t('这个页面可以用麦克风。') : t('这个地址不是 https，浏览器不让网页用麦克风：本机用 http://127.0.0.1:7788，或给 tailnet 开 https。')}</p></div><label class="switch"><input type="checkbox" id="vOn" ${sv.on ? 'checked' : ''}></label></div>
    <div class="mblock"><h4>${t('接入方式')}</h4>
      <div class="f-row"><label>${t('服务')}</label><div class="seg">${Object.entries(VS).map(([k, l]) => `<button type="button" data-vs="${k}" class="${v.provider === k ? 'on' : ''}">${t(l)}${k === sv.provider ? ' ·' : ''}</button>`).join('')}</div></div>
      <div class="f-row"><label>${t('模型')}</label><input class="field" id="vModel" value="${esc(v.model || '')}" placeholder="${esc((sv.defaults || VMODEL)[v.provider] || '')}"></div>
      ${v.provider === 'openai' ? `<div class="f-row"><label>${t('接口地址')}</label><input class="field" id="vUrl" value="${esc(v.url || '')}" placeholder="${t('https://api.openai.com/v1（也可以是 Groq、本机 omlx 等兼容的，如 http://localhost:8000/v1）')}"></div>` : ''}
      <div class="f-row"><label>API Key</label><input class="field" id="vKey" type="password" value="${esc(v.key || '')}" placeholder="${v.provider === 'openai' ? t('key 只存在本机（权限 600）；自己的服务没设 key 就空着') : t('{p} 的 key，只存在本机（权限 600）', { p: esc(t(VS[v.provider])) })}"></div>
      <div class="f-row"><label>${t('语言')}</label><div class="seg">${[['', t('自动（中英混说）')], ['zh', '中文'], ['en', 'English']].map(([k, l]) => `<button type="button" data-vl="${k}" class="${(v.lang || '') === k ? 'on' : ''}">${l}</button>`).join('')}</div></div>
      <div class="f-row"><label></label><div class="inline"><button class="btn" data-vact="voice_test">${t('测试')}</button><button class="btn primary" data-vact="voice">${t('保存并使用')}</button></div></div>
      <div class="result" id="vRes"></div></div>`;
}
function readVoice() { VE = { ...VE, model: $('#vModel').value.trim(), url: $('#vUrl') ? $('#vUrl').value.trim() : VE.url, key: $('#vKey').value.trim() }; return { ...VE, on: !!(S.voice && S.voice.on) }; }

// the microphone next to a text box: record, stop, the text at the cursor
let rec = null, micShut = false;
// (the page is left: what is being recorded is let go of, and a microphone given after that is given back)
function micOff() {
  micShut = true;
  if (!rec) return;
  rec.mr.ondataavailable = rec.mr.onstop = null;
  try { rec.mr.stop(); } catch {}
  rec.stream.getTracks().forEach(t => t.stop());
  rec = null;
}
const micBtn = id => (S && S.voice && S.voice.on ? `<button type="button" class="mic${rec && rec.id === id ? ' on' : ''}" data-mic="${id}" title="${t('语音输入（{l}）：点一下开始，再点一下停', { l: esc(mlabel(S.voice.label)) })}">${I.mic}</button>` : '');
async function micToggle(id) {
  if (rec) { rec.mr.stop(); return; }
  if (!window.isSecureContext || !navigator.mediaDevices) { toast(t('这个地址不是 https，浏览器不让网页用麦克风：本机用 http://127.0.0.1:7788，或给 tailnet 开 https'), false); return; }
  let stream;
  try { stream = await navigator.mediaDevices.getUserMedia({ audio: true }); } catch (e) { toast(t('拿不到麦克风：{m}', { m: e.message }), false); return; }
  if (micShut) { stream.getTracks().forEach(t => t.stop()); return; }
  // (whose words they are to be: those of the field as it is now. By the time they are written out another page may be up,
  // with a field of the same name for somebody else)
  const field = document.getElementById(id), key = field && field.dataset.words, at = key === undefined ? null : wordsAt(key);
  const mr = new MediaRecorder(stream), chunks = [];
  mr.ondataavailable = e => { if (e.data.size) chunks.push(e.data); };
  mr.onstop = async () => {
    stream.getTracks().forEach(t => t.stop());
    rec = null;
    document.querySelectorAll('.mic').forEach(b => { b.classList.remove('on'); if (b.dataset.mic === id) b.classList.add('busy'); });
    const blob = new Blob(chunks, { type: mr.mimeType || 'audio/webm' });
    try {
      const j = await posted(fetch('/api/stt', { method: 'POST', headers: { 'X-Deck': '1', 'X-Lang': LANG, 'Content-Type': blob.type }, body: blob }).then(r => r.json()));
      const els = at ? wordsFields(at.key) : [field], el = els.find(x => x && x.isConnected && x.id === id) || els.find(x => x && x.isConnected);
      if (!j.ok || !j.text) toast(j.msg || t('没听清'), false);
      else if (el) {
        toast(t('{v} 转好了', { v: j.via }));
        const a = el.selectionStart ?? el.value.length, b = el.selectionEnd ?? a;
        el.value = el.value.slice(0, a) + j.text + el.value.slice(b);
        if (!inField() || document.activeElement === el) el.focus();
        el.selectionStart = el.selectionEnd = a + j.text.length;
        el.dispatchEvent(new Event('input', { bubbles: true }));
      } else if (at) { wordsPut(at.key, [wordsOf(at.key), j.text].filter(Boolean).join(wordsSep(at.key))); toast(tt('转好了，写进了刚才那个输入框，回到那一页就能看到', 'Written out, into the field you spoke for: it is there on that page')); }
      else toast(tt(`转好了，但那个输入框已经不在了：${j.text}`, `Written out, but the field is no longer there: ${j.text}`), false);
    } catch (e) { toast(t('没连上 sturnus 服务：{m}', { m: e.message }), false); }
    document.querySelectorAll('.mic.busy').forEach(b => b.classList.remove('busy'));
  };
  mr.start();
  rec = { mr, id, stream };
  document.querySelectorAll(`.mic[data-mic="${CSS.escape(id)}"]`).forEach(b => b.classList.add('on'));
}

async function drawAccess() {
  const first = $('#accessBody');
  if (first && !first.innerHTML) first.innerHTML = `<p class="hint">${tt('正在读…', 'Reading…')}</p>`;
  const j = await api('access', {}, 10).catch(() => null), b = $('#accessBody');
  if (!b) return;
  if (!j || !j.ok) {
    // (what is there stays; where nothing is yet, it says so and can be asked again)
    if (!b.querySelector('#ckBox')) b.innerHTML = `<p class="hint">${tt('没连上 Sturnus，读不到谁登录着。', 'Sturnus could not be reached: who is signed in is not known.')}</p><button type="button" class="btn" data-acc-again>${tt('再试一次', 'Try again')}</button>`;
    else ckLook(true);
    return;
  }
  b.innerHTML = `<section id="ckBox"></section>
    <h4 class="ck-h">${tt('怎么打开、谁登录着', 'Ways in, and who is signed in')}</h4>
    <p class="lead">${t('每个浏览器第一次打开都要登录令牌：在这台机器的终端里运行 {a}；{b} 换一个，所有浏览器都会退出。', { a: '<code>sturnus token</code>', b: '<code>sturnus token --rotate</code>' })}</p>
    <dl class="kv"><dt>${t('本机')}</dt><dd>${esc(j.local)}</dd>${j.tailnet ? `<dt>Tailnet</dt><dd>${esc(j.tailnet)}</dd>` : ''}</dl>
    ${j.tailnet ? `<p class="hint" style="margin-top:8px">${t('Tailnet 地址只放行你自己账号下的设备。')}${/^https:/.test(j.tailnet) ? tt('用 http 地址打开的，会自动转到这里。', ' Opened by its http address, the page is sent on to this one.') : ''}</p>` : ''}
    <h4 style="margin-top:22px">${t('已登录的浏览器')}</h4>
    <div class="acc-list">${j.sessions.map(x => `<div class="acc-row"><div><div><b data-ck-dev title="${esc(x.who)}">${esc(x.who === '本机' ? t('本机') : x.who)}</b>${x.me ? `<span class="acc-me">${t('这个浏览器')}</span>` : ''}${x.brief ? `<span class="acc-me">${tt('临时', 'This time only')}</span>` : ''}</div><div class="hint">${t('登录于 {t}', { t: new Date(x.at * 1000).toLocaleString(LANG === 'en' ? 'en-GB' : 'zh-CN') })}<span data-ck-use="${esc(x.key)}"></span></div></div>
      <button class="btn" data-acc="${x.me ? 'me' : esc(x.key)}">${x.me ? t('退出登录') : t('移出')}</button></div>`).join('')}</div>
    <p class="hint" style="margin-top:8px">${tt('移出一个浏览器：几秒内它就退出，里面开着的终端断开，它存下的内容也会清掉。', 'A browser that is taken out is signed out within seconds: its open terminals end, and what it kept is cleared.')}</p>
    <h4 style="margin-top:22px">${tt('在别人的电脑上用', 'On somebody else’s computer')}</h4>
    <p class="hint">${tt('不用把令牌带过去：在这里生成一个登录码，到那台电脑的登录页填上，选「只登录这一次」。它不在那台电脑上留内容，关掉浏览器、半小时没开着页面或满 12 小时就退出。', 'No need to take the token there: make a code here, type it on that computer’s sign-in page and choose “This time only”. Nothing is kept on that computer, and it is signed out once the browser is closed, half an hour after the page was last open, or after 12 hours.')}</p>
    <div id="onceBox" class="pair-box"><button class="btn primary" data-once>${tt('生成登录码', 'Make a sign-in code')}</button></div>
    <h4 style="margin-top:22px">${t('手机 App')}</h4>
    <p class="hint">${t('Sturnus 的 iPhone App 能同时连几台机器，把它们的会话放在一个列表里。用手机的相机扫下面的码，或者在 App 里点 + 输入地址和配对码。')}</p>
    <div id="pairBox" class="pair-box"><button class="btn primary" data-pair>${t('连一台手机')}</button></div>
    ${(j.devices || []).length ? `<div class="acc-list">${j.devices.map(x => `<div class="acc-row"><div><div><b>${esc(x.name)}</b></div><div class="hint">${t('配对于 {t}', { t: new Date(x.at * 1000).toLocaleString(LANG === 'en' ? 'en-GB' : 'zh-CN') })}${x.seen ? ' · ' + t('最近用过 {t}', { t: ago(x.seen) }) : ''}</div></div>
      <button class="btn" data-acc="${esc(x.key)}">${t('移出')}</button></div>`).join('')}</div>` : ''}`;
  ckDraw(); ckLook(true);
}
// a pairing code for the phone app, as a QR code the camera opens the app with, and as text to type
function loadQr() {
  return window.qrcode ? Promise.resolve() : new Promise((ok, bad) => { const e = Object.assign(document.createElement('script'), { src: 'vendor/qrcode.js' }); e.onload = ok; e.onerror = bad; document.head.appendChild(e); });
}
async function drawOnce() {
  const box = $('#onceBox'), b = box && box.querySelector('[data-once]');
  if (!b || b.disabled) return;
  b.disabled = true;  // (each new code ends the one before it: one at a time)
  const asked = Date.now(), j = await api('access', { do: 'once' }).catch(() => null);
  if (!box.isConnected) return;
  if (!j || !j.ok) { b.disabled = false; return void toast((j && j.msg) || tt('没生成，再试一次', 'Not made: try again'), false); }
  const until = asked + j.life * 1000, again = say => `<button class="btn" data-once>${say}</button>`;
  box.innerHTML = `<b class="pair-code">${esc(j.code.slice(0, 4) + '-' + j.code.slice(4))}</b><p class="hint" id="onceLeft"></p>${again(t('换一个码'))}`;
  const el = $('#onceLeft'), left = () => {
    const s = Math.round((until - Date.now()) / 1000);
    if (!el.isConnected) return clearInterval(tm);
    if (s <= 0) { clearInterval(tm); box.innerHTML = `<p class="hint">${t('这个码过期了。')}</p>${again(t('再生成一个'))}`; return; }
    el.textContent = tt(`${Math.floor(s / 60)} 分 ${s % 60} 秒内有效，只能用一次`, `Good for ${Math.floor(s / 60)} min ${s % 60} s, once`);
  };
  const tm = setInterval(left, 1000); left();
}
async function drawPair() {
  const box = $('#pairBox'), j = await api('access', { do: 'pair' }).catch(() => null);
  if (!box || !j || !j.ok) return;
  if (!j.url) { box.innerHTML = `<p class="hint">${esc(j.msg || '')}</p>`; return; }
  await loadQr().catch(() => null);
  let svg = '';
  if (window.qrcode) { const q = qrcode(0, 'M'); q.addData(j.link); q.make(); svg = q.createSvgTag({ cellSize: 4, margin: 2, scalable: true }); }
  const until = Date.now() + j.life * 1000, code = j.code.slice(0, 4) + '-' + j.code.slice(4);
  box.innerHTML = `<div class="pair-qr">${svg}</div><dl class="kv"><dt>${t('地址')}</dt><dd>${esc(j.url)}</dd><dt>${t('配对码')}</dt><dd><b class="pair-code">${esc(code)}</b></dd></dl>
    <p class="hint" id="pairLeft"></p><button class="btn" data-pair>${t('换一个码')}</button>`;
  const left = () => { const el = $('#pairLeft'); if (!el) return clearInterval(tm); const s = Math.round((until - Date.now()) / 1000);
    if (s <= 0) { clearInterval(tm); box.innerHTML = `<p class="hint">${t('这个码过期了。')}</p><button class="btn primary" data-pair>${t('再生成一个')}</button>`; return; }
    el.textContent = t('{m} 分 {s} 秒内有效，只能用一次。配好后会出现在下面。', { m: Math.floor(s / 60), s: s % 60 }); };
  const tm = setInterval(left, 1000); left();
  const was = (await api('access', {}).catch(() => ({}))).devices || [];
  const watch = setInterval(async () => { if (!$('#pairBox') || Date.now() > until) return clearInterval(watch);
    const n = ((await api('access', {}).catch(() => ({}))).devices || []).length; if (n > was.length) { clearInterval(watch); clearInterval(tm); drawAccess(); } }, 2000);
}
document.addEventListener('change', e => {  // (a model whose name is not in the list: written by hand)
  const el = e.target, b = el.closest && el.closest('.mblock');
  if (!b || !('mpick' in (el.dataset || {})) || el.value !== '+') return;
  const role = b.dataset.role;
  MB[role] = { source: (MB[role] && MB[role].source) || (S.models[role] || {}).source, typed: true };
  mRedraw(role);  // (what is written in another role's fields and not saved stays)
  const f = document.querySelector(`.mblock[data-role="${role}"] [data-f="model"]`);
  if (f) { f.focus(); f.select(); }
});
function readModel(role) {
  const b = document.querySelector(`.mblock[data-role="${role}"]`);
  const v = f => { const e = b.querySelector(`[data-f="${f}"]`); return e ? e.value.trim() : undefined; };
  return { role, source: (MB[role] && MB[role].source) || (S.models[role] || {}).source, model: v('model'), url: v('url'), key: v('key') };
}

// ---------- events ----------
document.addEventListener('submit', async e => {  // (a task written down, on the tasks page or a project's)
  const f = e.target.closest('[data-task-new]');
  if (!f) return;
  e.preventDefault();
  const title = f.elements.title.value.trim(), scope = f.dataset.taskNew || (f.elements.scope && f.elements.scope.value);
  if (!title) { f.elements.title.focus(); return; }
  if (f.elements.scope) store.set('deck.taskScope', scope);
  const j = await post('task', { do: 'add', scope, title });
  if (j && j.ok) { f.elements.title.value = ''; if (TF.found) taskFetch(); }
});
document.addEventListener('change', e => {  // (what is written in a task's page is kept as it leaves the field)
  const k = { tpTitle: 'title', tpNow: 'now', tpNext: 'next' }[e.target.id];
  if (!k || !TP) return;
  const el = e.target, v = TP[k] = el.value;
  // (kept: what its field was opened with is this now; what was not kept is said, as nothing else on the page shows it)
  api('task', { do: 'set', id: TP.id, [k]: v }).then(j => {
    const n = (j.cut || {})[k];
    if (j.ok && !n) el.defaultValue = v;
    if (n) toast(tt(`太长了：只存下前 ${n} 个字，后面的还在框里`, `Too long: the first ${n} characters are kept, the rest stands only in the field`), false); else if (j.msg) toast(j.msg, j.ok);
    load();
  }, x => toast(x.message, false));
});
document.addEventListener('input', e => {
  if (e.target.id !== 'taskQ') return;
  TF.q = e.target.value.trim();
  clearTimeout(TF.timer);
  TF.timer = setTimeout(() => { if (TF.q || TF.show === 'closed' || TF.show === 'archived') taskFetch(); else { TF.asked++; TF.found = null; sig.tasklist = null; renderTasks(); } }, 220);
});
document.addEventListener('click', async e => {
  const q = sel => e.target.closest(sel);
  let el;
  if (q('[data-close]')) { closeOverlays(); return; }
  if ((el = q('[data-new]'))) { e.stopPropagation(); openNew(el.dataset.new); return; }
  if (q('#sideHandle')) { setSide(!sideOff); return; }
  if ((el = q('.rail .tile')) && !e.metaKey && !e.ctrlKey && !e.shiftKey) {  // (the place already selected: folds or unfolds its column; another one: opens it)
    if (el.classList.contains('on')) { e.preventDefault(); setSide(!sideOff); } else if (sideOff) setSide(false);
    return;
  }
  if ((el = q('[data-newp-ws]'))) { newAt(el.dataset.newpWs); return; }
  if ((el = q('[data-works-all]'))) { sig.worksAll = el.dataset.worksAll; delete sig.wsbody; render(); return; }
  if ((el = q('tr[data-href]')) && !q('a, [data-go]')) { location.hash = el.dataset.href; return; }
  if ((el = q('[data-newp]'))) { e.stopPropagation(); if (projOf(el.dataset.newp)) newAt(el.dataset.newp); return; }
  if ((el = q('[data-trec]'))) { takeTodo(el.dataset.trec); return; }
  if ((el = q('[data-topic-open]'))) { OPEN_TOPIC = el.dataset.topicOpen; return; }
  if ((el = q('[data-btopic]'))) { bdIn(el.dataset.btopic); drawBoardBody(); boardFetch(); return; }
  if ((el = q('[data-bonly]'))) { BD.only = el.dataset.bonly; BD.drawn = false; drawBoardBody(); return; }
  if ((el = q('[data-bfrom]'))) { BD.from = BD.from === el.dataset.bfrom ? '' : el.dataset.bfrom; if (BD.topic) bdIn(''); BD.drawn = false; drawBoardBody(); boardFetch(); return; }
  if ((el = q('[data-bmem]'))) { BD.memAll = !BD.memAll; drawBoardBody(); return; }
  if ((el = q('[data-bcalls]'))) { BD.callsAll = !BD.callsAll; drawBoardBody(); return; }
  if ((el = q('[data-bform]'))) {  // (shut by the button that opened it, it is there again as it was; by its own 「取消」, what was written in it is dropped)
    const key = BD.key;
    if (!BF.has(key)) BF.set(key, { inv: new Set(), max: 24, busy: false }); else if (!BF.get(key).busy) { BF.delete(key); if (el.closest('#bForm')) { wordsPut('t:' + key, ''); wordsPut('o:' + key, ''); } }
    drawTopicForm(true); return;
  }
  if (q('[data-tfgo]')) { topicGo(); return; }
  if ((el = q('[data-bclose]'))) { if (confirm(t('结束这场讨论？之后就不能再往里发言了。'))) { await post('topic_close', { key: BD.key, topic: el.dataset.bclose }); boardFetch(); } return; }
  if ((el = q('[data-bcall]'))) { const ta = $('#bText'), at = ta.selectionStart ?? ta.value.length, w = `@${el.dataset.bcall} `; wordsPut(ta.dataset.words, ta.value.slice(0, at) + w + ta.value.slice(at)); ta.focus(); ta.selectionStart = ta.selectionEnd = at + w.length; return; }
  if ((el = q('[data-tab-go]'))) { go(route.id, el.dataset.tabGo); return; }
  if ((el = q('[data-pa]'))) { el.closest('.ph-acts').querySelectorAll('button').forEach(b => { b.disabled = true; }); phoneAnswer(el.dataset.pa, el.dataset.pc, el.dataset.ps); return; }
  if ((el = q('[data-phreply]'))) { go(el.dataset.phreply, 'chat'); setTimeout(() => $('#phText') && $('#phText').focus(), 60); return; }
  if (q('[data-phnow]')) { phSay(true); return; }
  if (q('[data-phmore]')) { const s = S.sessions.find(x => x.id === route.id); if (s) openMenu(s); return; }
  if (q('[data-scrwrap]')) { scrWrap = !scrWrap; store.set('deck.scrWrap', scrWrap); delete sig.scrFor; delete sig.scr; render(); return; }
  if (q('[data-phfull]')) { if (confirm(t('接管后可以在这里打字，但电脑上这个 Zellij 会话的布局会缩小到手机的大小，直到你离开这一页。接管吗？'))) { phoneFull = route.id; delete sig.scrFor; render(); } return; }
  if ((el = q('[data-pm]'))) {
    const what = el.dataset.pm, s = route.name === 'session' && S.sessions.find(x => x.id === route.id);
    closeOverlays();
    if (what === 'search') openPalette(); else if (what === 'new') openNew(''); else if (what === 'asst') asstToggle(true); else if (what === 'settings') openSettings();
    else if (what === 'jump' && s) post('jump', { id: s.id });
    else if (what === 'full' && s) { if (confirm(t('接管后可以在这里打字，但电脑上这个 Zellij 会话的布局会缩小到手机的大小，直到你离开这一页。接管吗？'))) { phoneFull = s.id; if (route.tab === 'term') { delete sig.scrFor; render(); } else go(s.id, 'term'); } }
    return;
  }
  if ((el = q('[data-pm-theme]'))) { store.set('deck.theme', el.dataset.pmTheme); applyTheme(); document.querySelectorAll('[data-pm-theme]').forEach(b => b.classList.toggle('on', b === el)); return; }
  if (q('#phoneMenu .pm-row[href]')) { closeOverlays(); return; }
  if ((el = q('[data-turn]'))) {  // (a topic's time: its turn in the timeline, on the report tab)
    const st = STORY[route.id], n = +el.dataset.turn;
    wantTurn = n;
    if (st && (st.turns || []).length - n >= 30) tlAll = true;
    if (sessTab === 'report') render(); else go(route.id, 'report');
    return;
  }
  if (q('[data-tl-all]')) { tlAll = !tlAll; render(); return; }
  if ((el = q('[data-rail]'))) { railTab = el.dataset.rail; store.set('deck.rail', railTab); document.querySelectorAll('[data-rail]').forEach(b => b.classList.toggle('on', b === el)); sig.rail = ''; render(); return; }
  if ((el = q('[data-q]'))) { const b = { do: el.dataset.q, id: el.dataset.id }; if (b.do === 'delete' && !confirm(t('删掉这件排队的事？'))) return; post('queue', b); return; }
  if ((el = q('[data-qmode]'))) { qMode = el.dataset.qmode; document.querySelectorAll('[data-qmode]').forEach(b => b.classList.toggle('on', b === el)); return; }
  if ((el = q('[data-msg]'))) { const k = el.dataset.msg; openMsgs.has(k) ? openMsgs.delete(k) : openMsgs.add(k); el.classList.toggle('open'); return; }
  if ((el = q('[data-pal]'))) { palOpen(palAll()[+el.dataset.pal]); return; }
  if ((el = q('[data-act]'))) {
    const act = el.dataset.act, s = route.name === 'session' && S.sessions.find(x => x.id === route.id);
    if (act === 'jump' && s) post('jump', { id: s.id });
    if (act === 'retry-term') { termTries = 0; closeTerm(); render(); }
    if (act === 'rename' && s) {  // (the row folds back once the name is taken: until then, and when it is not, it is there with what is in it)
      const at = 'r:' + s.id, name = wordsOf(at).trim(), j = name && await post('rename', { id: s.id, name });
      if (!j || !j.ok) return;
      wordsDone(at, name);
      if (!wordsOf(at) && KV.nameEd === s.kept) { KV.nameEd = false; if (document.activeElement) document.activeElement.blur(); render(); }
    }
    if (act === 'draft' && s) {  // (it takes the place of what stood there as it was asked for; what was written since stands before it)
      const was = wordsOf(wordsSess(s));
      el.disabled = true; el.innerHTML = `${I.spark}${t('起草中…')}`;
      const j = await api('draft', { id: s.id }).catch(() => ({ ok: false, msg: t('没连上服务') }));
      el.disabled = false; el.innerHTML = `${I.spark}${t('帮我起草')}`;
      if (!j.ok) return toast(j.msg, false);
      const key = wordsSess(S.sessions.find(x => x.id === s.id) || s), now = wordsOf(key), box = $('#rText');
      wordsPut(key, now === was ? j.draft : [now, j.draft].filter(Boolean).join('\n'));
      if (box && box.dataset.words === key && !inField()) box.focus();
    }
    if ((act === 'say' || act === 'say-now') && s) {
      const key = wordsSess(s), text = wordsOf(key).trim();
      if (!text) { $('#rText').focus(); return; }
      const back = wordsOut(key, text), j = await post('say', { id: s.id, text, now: act === 'say-now' });
      if (!j || !j.ok) return back();
      if (route.id === s.id && sessTab === 'chat') { chatTimer = 0; setTimeout(() => { chatTimer = 0; render(); }, 1500); }
    }
    return;
  }
  if ((el = q('[data-task-show]'))) { TF.show = el.dataset.taskShow; if (TF.show === 'closed' || TF.show === 'archived') { TF.found = null; taskFetch(); } renderTasks(); return; }
  if ((el = q('[data-task-group]'))) { TF.group = el.dataset.taskGroup; store.set('deck.taskGroup', TF.group); renderTasks(); return; }
  if ((el = q('[data-task-bulk]'))) {  // (several at once: put aside, or put away)
    const ids = el.dataset.ids.split(' ').filter(Boolean), what = el.dataset.taskBulk;
    if (!ids.length || !confirm(what === 'aside' ? tt(`把这 ${ids.length} 件任务移到搁置？`, `Put these ${ids.length} tasks aside?`) : tt(`把这 ${ids.length} 件任务归档？`, `Archive these ${ids.length} tasks?`))) return;
    el.disabled = true;
    await post('task', { do: what, ids });
    if (TF.show === 'closed' || TF.show === 'archived') taskFetch();
    return;
  }
  if ((el = q('[data-task-aside], [data-task-archive], [data-task-unarchive]'))) {
    const d = el.dataset;
    await post('task', d.taskAside ? { do: 'set', id: d.taskAside, status: 'backlog' } : d.taskArchive ? { do: 'archive', id: d.taskArchive } : { do: 'unarchive', id: d.taskUnarchive });
    if (TF.show === 'closed' || TF.show === 'archived' || TF.q) taskFetch();
    return;
  }
  if ((el = q('[data-tp-archive]'))) { await post('task', { do: el.dataset.tpArchive, id: TP.id }); if (TF.show === 'closed' || TF.show === 'archived' || TF.q) taskFetch(); openTask(TP.id); return; }
  if ((el = q('[data-tp-status]'))) { await post('task', { do: 'set', id: TP.id, status: el.dataset.tpStatus }); openTask(TP.id); return; }
  if (q('[data-tp-new]')) {
    const p = projNoted(TP.scope), w = wsOf(p ? p.workspace : TP.scope), dir = (p && p.path) || (w && w.path);
    openNew((w && w.groups[0]) || '', { ...(dir ? { cwd: home(dir) } : {}), prompt: TP.brief, task: TP.id });
    return;
  }
  if ((el = q('[data-tp-give], [data-tp-link]'))) {
    const j = await post('task', { do: 'tpGive' in el.dataset ? 'give' : 'link', id: TP.id, sid: $('#tpSess').value });
    if (j && j.ok) openTask(TP.id);
    return;
  }
  if ((el = q('[data-tp-unlink]'))) { await post('task', { do: 'unlink', id: TP.id, name: el.dataset.tpUnlink }); openTask(TP.id); return; }
  if ((el = q('[data-tp-go]'))) { closeOverlays(); go(el.dataset.tpGo); return; }
  if (q('[data-tp-delete]')) { if (confirm(tt(`删除任务「${TP.title}」？助手之后也不会再把它建回来。`, `Delete the task “${TP.title}”? The assistant will not make it again either.`))) { await post('task', { do: 'delete', id: TP.id }); closeOverlays(); if (TF.found) taskFetch(); } return; }
  if ((el = q('[data-st-link]'))) { if ($('#stPick')) post('task', { do: 'link', id: $('#stPick').value, sid: el.dataset.stLink }); return; }
  if (q('.task-sess')) { const a = q('.task-sess'); go(a.dataset.go); return; }
  if ((el = q('[data-task]')) && !q('[data-task] button')) { openTask(el.dataset.task); return; }  // (a button in the row that is none of those above is a plugin's)
  if ((el = q('[data-go]'))) {
    const keep = !el.dataset.tab && el.closest('.side') && route.name === 'session' && ['term', 'chat', 'report', 'msgs'].includes(route.tab) ? route.tab : '';
    go(el.dataset.go, el.dataset.tab || keep);
    return;
  }
  if ((el = q('[data-kind]'))) { readNew(); NS.kind = el.dataset.kind; drawNew(); return; }
  if (q('[data-browse]')) { readNew(); NS.tree = !NS.tree; NS.treeAt = ''; drawNew(); return; }
  if ((el = q('[data-dir]'))) { drawTree(el.dataset.dir); return; }
  if (q('[data-pick]')) { readNew(); NS.cwd = NS.treeShow || NS.treeAt; NS.tree = false; drawNew(); return; }
  if ((el = q('[data-mux]'))) { readNew(); NS.mux = el.dataset.mux; drawNew(); return; }
  if ((el = q('[data-group]'))) { readNew(); NS.group = el.dataset.group; drawNew(); if (NS.group === '+') setTimeout(() => $('#nsGroup') && $('#nsGroup').focus(), 30); return; }
  if (q('#nsGo')) { submitNew(); return; }
  if ((el = q('#settingsNav [data-pane]'))) {
    pane = el.dataset.pane; drawSettings();
    if (pane === 'addons') { await post('addon', { look: true }); await load(); if (pane === 'addons' && !$('#settings').hidden) drawSettings(); }  // (asked afresh how each stands)
    return;
  }
  if ((el = q('[data-ad-save]')) || (el = q('[data-ad-task]'))) {  // (an add-on: its settings handed over, or one of its tasks run now)
    const inSettings = !$('#settings').hidden;
    if (el.dataset.adSave) await post('addon', { addon: el.dataset.adSave, values: Object.fromEntries([...el.closest('.ad').querySelectorAll('[data-ad-field]')].map(i => [i.dataset.adField, i.value])) });
    else { const [addon, task] = el.dataset.adTask.split(':'); await post('addon', { addon, task }); }
    await load();
    if (inSettings) drawSettings();
    return;
  }
  if (q('[data-asst-close]')) { asstToggle(false); return; }
  if (q('[data-asst-clear]')) { ASST.msgs = []; drawAsst(true); return; }
  if ((el = q('[data-asst-ask]'))) { asstAsk(el.dataset.asstAsk); return; }
  if ((el = q('[data-mic]'))) { e.preventDefault(); micToggle(el.dataset.mic); return; }
  if ((el = q('[data-vs]'))) {  // (another service: its own saved model and key, or its defaults)
    readVoice(); const p = el.dataset.vs, sv = S.voice || {};
    VE = { ...VE, provider: p, model: p === sv.provider ? (sv.model || sv.defaults[p]) : (sv.defaults || VMODEL)[p], key: (sv.keys || {})[p] || '' };
    drawSettings(); return;
  }
  if ((el = q('[data-vl]'))) { readVoice(); VE.lang = el.dataset.vl; drawSettings(); return; }
  if ((el = q('[data-vact]'))) {
    const body = readVoice(), res = $('#vRes');
    res.className = 'result'; res.textContent = el.dataset.vact === 'voice' ? t('保存中……') : t('测试中：送一秒静音过去……');
    const j = await api(el.dataset.vact, body).catch(e => ({ ok: false, msg: e.message }));
    if (j.ok && el.dataset.vact === 'voice') { VE = null; await load(); drawSettings(); }
    const r2 = $('#vRes'); r2.className = 'result ' + (j.ok ? 'ok' : 'bad'); r2.textContent = j.msg;
    if (j.models) r2.insertAdjacentHTML('beforeend', `<div class="v-models">${j.models.map(m => `<button type="button" class="chip" data-vm="${esc(m)}">${esc(m)}</button>`).join('')}</div>`);
    return;
  }
  if ((el = q('[data-vm]'))) { readVoice(); VE.model = el.dataset.vm; drawSettings(); $('#vRes').textContent = t('已换上 {m}，再点测试', { m: el.dataset.vm }); return; }
  if ((el = q('[data-rec]'))) { takeRec(el.dataset.rec); return; }
  if ((el = q('[data-stop]'))) { if (confirm(t('停止这个子 agent？它和它启动的进程都会被结束。'))) post('stop', { id: el.dataset.stop }); return; }
  if ((el = q('[data-mreply]'))) { const f = document.querySelector(`.m-reply[data-mid="${CSS.escape(el.dataset.mreply)}"]`); if (f) { f.hidden = !f.hidden; if (!f.hidden) f.querySelector('input').focus(); } return; }
  if ((el = q('[data-mread]'))) { post('mail_read', { mid: el.dataset.mread }); return; }
  if ((el = q('[data-wake]'))) { el.disabled = true; post('wake', { id: el.dataset.wake }); return; }
  if ((el = q('[data-ask-done]'))) { post('ask_done', { ask: el.dataset.askDone }); return; }
  if ((el = q('[data-unlock]'))) { if (confirm(t('释放这把推送锁？在等它的会话会收到通知。'))) post('unlock', { key: el.dataset.unlock }); return; }
  if ((el = q('[data-quiet]'))) { toggle(quietOpen, 'deck.quietOpen', el.dataset.quiet); return; }
  if ((el = q('[data-side-show]'))) { sideShow = el.dataset.sideShow; store.set('deck.sideShow', sideShow); drawSide(); return; }
  if ((el = q('[data-report]'))) { e.stopPropagation(); el.disabled = true; el.textContent = t('正在写…'); post('report', { id: el.dataset.report }); return; }
  if ((el = q('[data-pair]'))) { drawPair(); return; }
  if ((el = q('[data-once]'))) { drawOnce(); return; }
  if ((el = q('[data-acc-again]'))) { el.disabled = true; drawAccess(); return; }
  if ((el = q('[data-acc]'))) {
    const key = el.dataset.acc;
    const j = await api('access', { do: 'drop', key, ...(key === 'me' ? { as: signedAs } : {}) }).catch(x => ({ ok: false, msg: x.message }));
    if (!j.ok) return void toast(j.msg || tt('没连上 Sturnus，这一步没有做', 'Sturnus could not be reached: nothing was changed'), false);
    if (key !== 'me') return void drawAccess();
    signedOut();
    return;
  }
  if ((el = q('[data-work-lang]'))) { await post('work_lang', { lang: el.dataset.workLang }); drawSettings(); return; }
  if ((el = q('[data-lang-set]'))) { store.set('deck.lang', el.dataset.langSet); applyLang(); applyTheme(); applyFold(); conn(); buildAnew(); drawSettings(); return; }
  if ((el = q('[data-wscolor]'))) { store.set('deck.wsColor', el.dataset.wscolor); applyWsColor(); drawSettings(); return; }
  if ((el = q('[data-skin-set]'))) { store.set('deck.skin', el.dataset.skinSet); applySkin(); drawSettings(); return; }
  if ((el = q('[data-theme-set]'))) { store.set('deck.theme', el.dataset.themeSet); applyTheme(); drawSettings(); return; }
  if ((el = q('[data-rv-set]'))) { const [k, v] = el.dataset.rvSet.split(':'); const j = await post('review', { set: { [k]: v === '1' } }); if (!j.ok && j.msg) toast(j.msg, false); await load(); drawSettings(); return; }
  if (q('[data-rf-add]')) { rfRead(); RF.push({ id: '', name: '', ask: '', on: true }); drawSettings(); return; }
  if ((el = q('[data-rf-del]'))) { rfRead(); RF.splice(+el.dataset.rfDel, 1); drawSettings(); return; }
  if (q('[data-rf-usual]')) { RF = null; await post('review', { set: { flows: null } }); await load(); drawSettings(); return; }
  if (q('[data-rf-save]')) { rfRead(); const j = await post('review', { set: { flows: RF } }); if (j.ok) RF = null; if (j.msg) toast(j.msg, j.ok); await load(); drawSettings(); return; }
  if ((el = q('[data-src]'))) { const role = el.closest('.mblock').dataset.role; MB[role] = { source: el.dataset.src }; mRedraw(role); return; }
  if ((el = q('[data-mact]'))) {
    const role = el.closest('.mblock').dataset.role, body = readModel(role), res = $('#res-' + role);
    res.className = 'result'; res.textContent = el.dataset.mact === 'test' ? t('测试中……') : t('保存中……');
    const j = await api(el.dataset.mact === 'test' ? 'models_test' : 'models', body).catch(e => ({ ok: false, msg: e.message }));
    res.className = 'result ' + (j.ok ? 'ok' : 'bad'); res.textContent = j.msg;
    if (j.ok && el.dataset.mact === 'save') {
      delete MB[role]; await load();
      if ($('#settings').hidden || pane !== 'models') return;
      const m = S.models[role] || {}, seen = m.source === body.source && (m.model || '') === (body.model || '');  // (not read back, as when the service is away: which it is now is not said)
      mRedraw(role); $('#res-' + role).className = 'result ok'; $('#res-' + role).textContent = seen ? tt(`已保存，现在用 ${mnow(m)}`, `Saved: it runs on ${mnow(m)} now`) : tt('已保存', 'Saved');
    }
    return;
  }
});
document.addEventListener('dblclick', e => {  // (a session's row: straight into its terminal)
  const r = e.target.closest('.side-s[data-go]');
  if (r) { e.preventDefault(); go(r.dataset.go, 'term'); }
});
document.addEventListener('submit', async e => {
  const f = e.target.closest('.m-reply');
  if (!f) return;
  e.preventDefault();
  const text = f.querySelector('input').value.trim();
  if (!text) return;
  const j = await post('mail_reply', { mid: f.dataset.mid, text });
  if (j && j.ok) f.hidden = true;
});
document.addEventListener('input', e => {
  if (e.target.id === 'wsFilter') { if (!e.isComposing) { sig.wsFilter = e.target.value; if ($('#wsList')) $('#wsList').innerHTML = wsListHtml(); } return; } if (e.target.closest('#newBody') && NS) { readNew(); const c = $('#nsCli'); if (c) c.textContent = cliText(); } });
document.addEventListener('compositionend', e => { if (e.target.id === 'wsFilter') { sig.wsFilter = e.target.value; if ($('#wsList')) $('#wsList').innerHTML = wsListHtml(); } });
document.addEventListener('change', async e => {
  if (e.target.id === 'paneTitles') post('titles', { on: e.target.checked });
  if (e.target.dataset.adOn) {  // (an add-on's switch)
    await post('addon', { addon: e.target.dataset.adOn, on: e.target.checked });
    await load();
    if (!$('#settings').hidden) drawSettings();
  }
  if (e.target.dataset.attrib) post('attribute', { id: e.target.dataset.attrib, project: e.target.value });
  if (e.target.id === 'vOn') {  // (the switch takes effect at once)
    const j = await api('voice', { only_on: e.target.checked }).catch(x => ({ ok: false, msg: x.message }));
    toast(j.msg, j.ok); await load(); VE = null; drawSettings();
  }
});
$('#searchBtn').onclick = openPalette;
$('#menuBtn').onclick = () => openMenu();
$('#asstBtn').onclick = () => asstToggle();
$('#newBtn').onclick = () => openNew('');
$('#settingsBtn').onclick = openSettings;
$('#themeBtn').onclick = () => { const o = ['auto', 'light', 'dark'], t = store.get('deck.theme', 'auto'); store.set('deck.theme', o[(o.indexOf(t) + 1) % 3]); applyTheme(); };
$('#paletteQ').addEventListener('input', () => { palIndex = 0; drawPalette(); });
$('#paletteQ').addEventListener('keydown', e => {
  const items = palAll();
  if (e.key === 'ArrowDown') { palIndex = Math.min(items.length - 1, palIndex + 1); drawPalette(); e.preventDefault(); }
  else if (e.key === 'ArrowUp') { palIndex = Math.max(0, palIndex - 1); drawPalette(); e.preventDefault(); }
  else if (e.key === 'Enter' && items[palIndex]) palOpen(items[palIndex], e.metaKey || e.ctrlKey);
});
document.addEventListener('keydown', e => {
  const typing = ['INPUT', 'TEXTAREA', 'SELECT'].includes(document.activeElement.tagName);
  const overlay = ['#palette', '#settings', '#newSess', '#taskPanel', '#phoneMenu'].some(id => !$(id).hidden);
  if (e.key === 'Escape') { if (overlay) closeOverlays(); else if (route.name === 'session' && !typing) location.hash = '#/'; return; }
  // (words for a session: Enter sends them, Shift+Enter makes a new line; not while an input method is still composing, and on a phone only with ⌘/Ctrl)
  if (e.key === 'Enter' && document.activeElement.id === 'rText' && (e.metaKey || e.ctrlKey || (!phone() && !e.shiftKey && !e.altKey && !e.isComposing && e.keyCode !== 229))) {
    const b = document.querySelector('[data-act="say"]:not([disabled])');
    if (b) { e.preventDefault(); b.click(); }
    return;
  }
  if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'k') { e.preventDefault(); openPalette(); return; }
  if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'j') { e.preventDefault(); asstToggle(); return; }
  if (!typing && (e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'b') { e.preventDefault(); setSide(!sideOff); return; }
  if (!typing && (e.metaKey || e.ctrlKey) && /^[1-9]$/.test(e.key) && S) { const w = railWs()[+e.key - 1]; if (w) { e.preventDefault(); location.hash = `#/w/${encodeURIComponent(w.key)}`; } return; }
  if (typing || e.metaKey || e.ctrlKey || e.altKey) return;
  if (e.key === '/') { e.preventDefault(); openPalette(); }
  else if (e.key.toLowerCase() === 'n') { e.preventDefault(); openNew(''); }
  else if (route.name === 'session' && { t: 'term', c: 'chat', o: 'overview' }[e.key.toLowerCase()]) { e.preventDefault(); go(route.id, { t: 'term', c: 'chat', o: 'overview' }[e.key.toLowerCase()]); }
});

route = parseRoute();
applyPhone();
applyLang();
applyTheme();
applyFold();
applySideW();
$('.side-edge').addEventListener('pointerdown', dragSide);
$('.side-edge').addEventListener('dblclick', e => { if (!e.target.closest('#sideHandle')) { store.set('deck.sideW', 0); applySideW(); fitTerm(); } });
applyWsColor(); applySkin();
// (a session's or project's head stays at the top while its page scrolls, folded to one line)
document.addEventListener('scroll', e => {
  const h = e.target && e.target.id === 'sess' && $('#hero');
  if (h) { if (e.target.scrollTop > 60) h.classList.add('compact'); else if (e.target.scrollTop < 8) h.classList.remove('compact'); }  // (two thresholds: folding changes the height)
}, true);
build();
load().then(() => { if ($('#asst')) asstToggle(ASST.open); });  // (left before the first answer: there is no page any more)
setInterval(load, 2000);
setInterval(conn, 1000);
