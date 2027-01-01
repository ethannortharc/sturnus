// Sturnus: usage (the built-in plugin `usage`, crates/usage). Two things:
//
// - The clock. Which view of the page is before the person, how many times each is opened, and for how long: each by a
//   name made from the page's own route with every id taken out (usName; the deck takes only names of the form
//   [a-z0-9/_-]{1,60}, else `other`), never the address. Time counts only while the tab is seen and has the focus and
//   the person did something in the last minute (a key, the pointer, the wheel, a touch), or in the last ten while the
//   focus is inside a frame of the view (a page shown within keeps keys and the pointer to itself); one stay in a view
//   counts at most 30 minutes. Sent in small batches to POST /api/usage every 30 seconds while there is something, and
//   as the tab is hidden or left (fetch with keepalive: the deck's gate asks for the page's header, which sendBeacon
//   cannot carry). What the deck did not take (its answer's `taken`) is put back once, what it refuses twice dropped,
//   and nothing is sent for 30 seconds after a refusal, unless the person comes back to the tab or leaves it meanwhile.
//   No timer faster than 5 seconds, every listener passive, and while the tab is hidden nothing at all but this: what
//   the deck has not taken yet is tried again once a minute.
// - With it, when a page was before the person (`there`: from and to of each stretch, whichever views it went to and
//   however long it lasted), in seconds by the deck's clock, which each of its answers tells (`now`): so a batch that
//   comes late, or twice, says the same. Kept until the deck says that it has it, and told by itself when there is
//   nothing else to send.
// - What it shows: a section of 简报 (through DKPLUG.parts, desk.js) drawn from GET /api/usage?days=N, and the button
//   that clears the counts under the plugin's row in the settings (DKPLUG.rows). An answer that fails is asked for
//   again only after a pause (30 seconds, doubling with each failure in a row, at most 10 minutes) or when the person
//   asks (「再试」); the failure is drawn once, and the draw it causes asks nothing.
// - What the agents' work cost: 「费用明细」 on 「统计」, and pulled out on 总览 (a part of the view `figures`, figures.js,
//   drawn from GET /api/usage?spend=1&days=N): the estimated cost at the API's list price, the tokens and
//   the cache's hit rate, by project (pulled open: its sessions), by session (the ten that cost most, more by a click)
//   and by model. Asked for every minute, every 10 seconds while the deck is still reading the agents' files. What has
//   no price is never drawn as zero dollars: a sum wholly without one says 「没有价格」, one with a part without one has
//   a small mark beside its figure (said on hover and in the notes under the block).
//
// Carried in the program and given to the page only while the plugin is on (plug.js loads it after the page's own
// scripts). Every name and label the deck sends is escaped before it is drawn.

'use strict';

const US = { j: null, for: -1, at: 0, busy: false, err: false, fails: 0, failAt: 0, days: [7, 30, 0].includes(store.get('deck.usage.days', 7)) ? store.get('deck.usage.days', 7) : 7, more: false, sure: 0,
  // (the clock: the view before the person and on what kind of device, when that view was opened, the seconds of this
  // stay so far, the last moment counted up to, the last thing the person did and where the pointer was, whether the
  // tab was seen and focused at that moment; what waits to be sent, when batches went, and when the deck last refused
  // one. `deck`: what is known of the deck's clock; `there`: when a page was before the person, by that clock; `raw`:
  // the same by this page's, while the deck's is not known; `apart`: how far this page's clock was from the one on the
  // wall when that was last looked at; `later`: the timer of a hidden tab)
  view: '', dev: '', stay: 0, t: 0, act: 0, spot: '', on: false, out: new Map(), there: [], raw: [], deck: null, sends: [], refused: -Infinity, apart: 0, timer: 0, later: 0, read: false };
const US_IDLE = 60000, US_IDLE_FRAME = 600000, US_STAY = 1800, US_BEAT = 5000, US_EVERY = 30000, US_LATER = 60000, US_BATCH = 100, US_THERE = 100, US_KEPT = 1000, US_RATE = 4, US_PAUSE = 30000, US_RETRY = 30000, US_RETRY_MOST = 600000;
const US_NAME = /^[a-z0-9/_-]{1,60}$/;
// (this page's own clock, which nobody sets; on some machines it stands still while they sleep. How far the one on the
// wall is from it changes when the machine slept or its clock was set)
const usNow = () => performance.now(), usApart = () => Date.now() - performance.now(), usSame = (a, b) => Math.abs(a - b) < 2000;
// (looked at before this page's clock is gone by, every few seconds. Should it have stood still while the machine slept,
// what was before is longer ago than it says: the last thing the person did (a minute of theirs does not go on once the
// machine wakes with nobody at it), and when batches went and the deck last refused one)
function usWoke() {
  const slept = usApart() - US.apart;
  US.apart += slept;
  if (slept < 2000) return;
  US.act -= slept; US.refused -= slept; US.sends = US.sends.map(t => t - slept);
}

// ---------- the names of views ----------
// (route names of the page's own scripts → the name counted; those with tabs keep the tab when it is one of theirs)
const US_PLAIN = { desk: 'desk', over: 'over', review: 'brief', said: 'intel/said', sync: 'intel/align', mem: 'intel/mem', flows: 'intel/flows', learned: 'intel/learned', model: 'intel/model',
  answer: 'answer', team: 'matter/team', product: 'matter/product', files: 'matter/files', home: 'home', need: 'need', all: 'sessions', plans: 'plans', agents: 'agents', rules: 'rules',
  workspaces: 'workspaces', figures: 'figures', boards: 'channels', board: 'channel', gterm: 'term', talk: 'talk', tasks: 'tasks', reports: 'reports', queue: 'queue' };
const US_TABS = { session: ['chat', 'overview', 'term', 'msgs', 'sub'], space: ['projects', 'sessions', 'dash', 'tasks', 'boards', 'folders', 'new'], ws: ['dash', 'projects', 'works'],
  project: ['overview', 'tasks', 'board', 'sessions'], pack: ['arch', 'api', 'run', 'trace', 'life'] };
const US_SEL = { w: 'turn', p: 'part', c: 'commit', d: 'decision' }, US_PROJECT = { board: 'board', tasks: 'board', sessions: 'sessions', said: 'said', talk: 'talk' };  // (`tasks`: what was the board, and is counted as it was)
const US_PANES = ['models', 'voice', 'terminal', 'notify', 'look', 'addons', 'access', 'about'];
const usHas = (o, k) => typeof k === 'string' && Object.prototype.hasOwnProperty.call(o, k);
// (a route of the page, as parseRoute gives it, to its name: what it is, never which one)
function usName(r) {
  let n = 'other';
  if (r && typeof r.name === 'string') {
    const tab = r.tab === 'report' ? 'overview' : r.tab;
    if (r.name === 'matter') n = !r.id ? 'board' : Array.isArray(r.sel) ? 'matter/' + (usHas(US_SEL, r.sel[0]) ? US_SEL[r.sel[0]] : 'other') : 'matter' + (usHas(US_PROJECT, r.tab) ? '/' + US_PROJECT[r.tab] : '');
    else if (r.name === 'pack') n = 'matter/pack' + (US_TABS.pack.includes(tab) ? '/' + tab : '');
    else if (usHas(US_TABS, r.name)) n = r.name + '/' + (US_TABS[r.name].includes(tab) ? tab : 'other');
    else if (usHas(US_PLAIN, r.name)) n = US_PLAIN[r.name];
    else {
      // (a built-in plugin's own pages: by the plugin's id, the key of its way in, on the top bar or in the row over the sessions)
      const p = [...DKPLUG.tabs, ...DKPLUG.chips].find(x => x && Array.isArray(x.at) && x.at.includes(r.name) && typeof x.key === 'string' && /^[a-z0-9-]{1,32}$/.test(x.key));
      if (p) n = p.key === r.name || !/^[a-z0-9_-]{1,24}$/.test(r.name) ? p.key : `${p.key}/${r.name}`;
    }
  }
  return US_NAME.test(n) ? n : 'other';
}
// (what is before the person: a window over the page, else the page's view)
function usView() {
  const over = [['#settings', () => 'settings/' + (US_PANES.includes(pane) ? pane : 'other')], ['#palette', () => 'search'], ['#newSess', () => 'new'], ['#taskPanel', () => 'task']];
  for (const [sel, name] of over) { const el = document.querySelector(sel); if (el && !el.hidden) return name(); }
  return usName(route);
}

// ---------- the clock ----------
const usSeen = () => document.visibilityState === 'visible' && document.hasFocus();
// (the focus inside a frame of the view: a page shown within, which keeps the keys and the pointer to itself, so the
// page hears nothing of the person while they work there)
const usInFrame = () => { const a = document.activeElement; return !!a && (a.tagName === 'IFRAME' || a.tagName === 'FRAME') && a.isConnected !== false; };
// (the time from the last moment counted up to NOW, put to the view that was before the person: as much of it as the
// tab was seen and focused and the person had done something in the minute before (ten, while the focus is in a frame
// of the view), up to what a stay may count)
function usUpTo(now) {
  usWoke();
  if (US.view && US.on) {
    const until = Math.min(now, US.act + (usInFrame() ? US_IDLE_FRAME : US_IDLE)), secs = Math.min(Math.max(0, (until - US.t) / 1000), US_STAY - US.stay);
    if (secs > 0) { US.stay += secs; usPut(US.view, US.dev, 0, secs); }
    // (that they were there goes on as long as they do something: the half hour is one view's)
    if (until > US.t) usWas(US.t / 1000, until / 1000);
  }
  US.t = now; US.on = usSeen();
}
// (a page was before the person from A to B, seconds of this page's clock: put to what waits to be told, by the deck's
// clock as far as it is known)
function usWas(a, b) {
  const d = US.deck, apart = usApart();
  if (d && usSame(d.apart, apart)) usJoin(US.there, [a + d.on, b + d.on]); else usJoin(US.raw, [a, b, apart]);
}
// (T put to LIST: one that goes on from the last is the same one, up to the length of a stay (the deck takes none that
// is longer); of very many the oldest go)
function usJoin(list, t) {
  const last = list[list.length - 1];
  if (last && t[0] >= last[0] && t[0] - last[1] < 1 && t[1] - last[0] <= US_STAY && (t.length < 3 || usSame(last[2], t[2]))) last[1] = Math.max(last[1], t[1]); else list.push(t);
  if (list.length > US_KEPT) list.splice(0, list.length - US_KEPT);
}
// (an answer of the deck's says what time it was there (NOW) at some moment between SENT and its coming: taken for the
// middle of them. One that was long on its way says too little; a slower one than the last is not taken, while that one
// holds and is not old. What waited for the deck's clock is put by it, but for what lies before a sleep)
function usClock(now, sent, apart) {
  const got = usNow(), took = got - sent, d = US.deck, holds = d && usSame(d.apart, apart);
  if (typeof now !== 'number' || !isFinite(now) || took > 5000 || !usSame(apart, usApart()) || (holds && took > d.took && got - d.at < 600000)) return;
  US.deck = { on: now - (sent + took / 2) / 1000, took, at: got, apart };
  const raw = US.raw; US.raw = [];
  for (const [a, b, was] of raw) if (usSame(was, apart)) usJoin(US.there, [a + US.deck.on, b + US.deck.on]);
}
// (AGAIN: an entry the deck did not take, put back; refused once more, it is dropped)
function usPut(name, dev, opened, secs, again) {
  let k = `${name}|${dev}`;
  if (!US.out.has(k) && US.out.size >= US_BATCH) k = `other|${dev}`;
  const e = US.out.get(k) || { n: k.split('|')[0], d: dev, o: 0, s: 0, again: false };
  e.o += opened; e.s += secs; if (again) e.again = true;
  US.out.set(k, e);
}
// (as the page starts, an address may be a page's of a built-in plugin whose script has not come yet: until it has, the
// page takes it for the first page. Nothing is counted then, until the page says that the plugins are in (`plugs`,
// plug.js); an address that means nothing is the first page from there on)
const usUnread = () => !US.read && route.name === 'home' && !route.on && !route.at && /^#\/./.test(location.hash);
// (the view before the person now, looked at: another one is a new stay)
function usLook(now) {
  if (!US.view && usUnread()) { US.t = now; return; }
  const name = usView(), dev = phone() ? 'phone' : 'wide';
  usUpTo(now);
  if (name === US.view && dev === US.dev) return;
  US.view = name; US.dev = dev; US.stay = 0;
  usPut(name, dev, 1, 0);
}
const usWaits = () => US.out.size > 0 || US.there.length > 0 || US.raw.length > 0;
// (one batch of what waits, when one may go now: whether one went. ASK: also when nothing waits, for the time it is
// by the deck's clock)
function usSend(ask) {
  usWoke();
  if (!usWaits() && !ask) return false;
  const now = usNow(), apart = usApart();
  if (now - US.refused < US_PAUSE) return false;  // (the deck refused a batch a moment ago: kept until the pause is over)
  US.sends = US.sends.filter(t => now - t < 60000);
  if (US.sends.length >= US_RATE) return false;  // (no more than this many a minute from a tab: kept for the next)
  US.sends.push(now);
  const went = [...US.out.values()].slice(0, US_BATCH);
  const views = went.map(e => ({ n: e.n, d: e.d, o: e.o, s: Math.round(e.s * 10) / 10 }));
  // (the oldest first; what is more than one batch holds goes with the next)
  const was = US.there.splice(0, US_THERE), there = was.map(t => t.map(x => Math.round(x * 10) / 10));
  US.out = new Map();
  // (the deck says how many entries, from the first, it took, of the views and of the times. The views it did not are put
  // back once, the times until it has them; and nothing goes for a while. No answer at all is as none taken)
  const back = j => {
    const of = v => (typeof v === 'number' && isFinite(v) && v > 0 ? Math.floor(v) : 0), n = of(j && j.taken), h = of(j && j.there);
    usClock(j && j.now, now, apart);
    // (with the deck's clock known, what waited for it need not wait until somebody looks again)
    if (n >= went.length && h >= was.length) { if (document.hidden && US.there.length) usAll(); return; }
    US.refused = usNow();
    for (const e of went.slice(n)) if (!e.again) usPut(e.n, e.d, e.o, e.s, true);
    const all = [...was.slice(h), ...US.there].sort((a, b) => a[0] - b[0]);
    US.there = [];
    for (const t of all) usJoin(US.there, t);
    usLater();
  };
  try {
    fetch('/api/usage', { method: 'POST', keepalive: true, headers: { 'Content-Type': 'application/json', 'X-Deck': '1' }, body: JSON.stringify({ do: 'views', views, there }) })
      .then(r => r.json()).then(back, () => back(null));
  } catch { back(null); }
  return true;
}
// (the tab is hidden or left, and may not be heard of again: all there is goes, in as many batches as may go)
function usAll() { while (usSend() && (US.out.size || US.there.length)); }
// (nobody is before the tab: what the deck has not taken is tried again once a minute, for as long as there is any)
function usLater() {
  if (US.later || !document.hidden || !usWaits()) return;
  US.later = setTimeout(() => { US.later = 0; if (document.hidden) { usAll(); usLater(); } }, US_LATER);
}
function usBeat() {
  if (document.hidden) return usStop();
  const now = usNow();
  usLook(now);
  if (usWaits() && (!US.sends.length || now - US.sends[US.sends.length - 1] >= US_EVERY)) usSend();
}
function usStart() { if (!US.timer) US.timer = setInterval(usBeat, US_BEAT); }
function usStop() { if (US.timer) { clearInterval(US.timer); US.timer = 0; } }
// (the person did something: what was idle until now is closed first, so that it is not counted. A page that scrolls by
// itself, as an agent's words come in, is nobody's doing, nor is a pointer that stands still over it, of which some
// browsers tell anew then)
function usActed(e) {
  if (e.type === 'pointermove' && typeof e.screenX === 'number') {
    const spot = `${e.screenX},${e.screenY}`;
    if (spot === US.spot) return;
    US.spot = spot;
  }
  usWoke();
  const now = usNow();
  if (now - US.act > US_IDLE) usUpTo(now);
  US.act = now;
}
for (const ev of ['keydown', 'pointerdown', 'pointermove', 'wheel', 'touchstart']) document.addEventListener(ev, usActed, { passive: true, capture: true });
window.addEventListener('focus', () => usLook(usNow()), { passive: true });
window.addEventListener('blur', () => usUpTo(usNow()), { passive: true });
window.addEventListener('hashchange', () => usLook(usNow()), { passive: true });
document.addEventListener('plugs', e => { if (e.detail) US.read = true; if (!document.hidden) usLook(usNow()); }, { passive: true });
document.addEventListener('visibilitychange', () => {
  const now = usNow();
  // (back to the page: a new stay of the view before the person, not a new opening of it)
  if (document.hidden) { usUpTo(now); usStop(); usAll(); usLater(); return; }
  clearTimeout(US.later); US.later = 0;
  usUpTo(now); US.act = now; US.stay = 0; usLook(now); usStart();
  // (what waited goes now, whenever the last one failed; and by what clock this look is to be told, should it be a short
  // one, is asked for at once when that is not known, as after a sleep)
  const ask = !US.deck || !usSame(US.deck.apart, usApart());
  if (ask || US.there.length) { US.refused = -Infinity; usSend(ask); }
}, { passive: true });
// (left: a last try, also when the one before it failed a moment ago)
window.addEventListener('pagehide', () => { usUpTo(usNow()); US.refused = -Infinity; usAll(); }, { passive: true });
// (the network is there again: what it kept back need not wait any longer)
window.addEventListener('online', () => { US.refused = -Infinity; if (US.there.length || US.raw.length) usSend(); }, { passive: true });
// (a window opened over the page: the settings, drawn anew at each pane)
const US2 = { drawSettings: window.drawSettings };
window.drawSettings = function () { US2.drawSettings(); usLook(usNow()); };
US.t = US.act = usNow(); US.apart = usApart();
if (!document.hidden) { usLook(US.t); usStart(); }

// ---------- what it shows: a section of 简报 ----------
// (after failures in a row, the pause before the next try: 30 seconds after the first, doubling, at most 10 minutes)
const usPause = (fails = US.fails) => Math.min(US_RETRY_MOST, US_RETRY * 2 ** Math.min(10, fails - 1));
async function usLoad(force) {
  if (US.busy || document.hidden) return;
  const now = Date.now();
  if (!force && (US.fails ? Math.abs(now - US.failAt) < usPause() : US.j && US.for === US.days && Math.abs(now - US.at) < 60000)) return;
  US.busy = true;
  const days = US.days;
  let j = null;
  try { j = await dkGet(`/api/usage?days=${days}`); } catch {}
  US.busy = false; US.at = Date.now();
  if (j && j.ok) { US.j = j; US.for = days; US.err = false; US.fails = 0; } else { US.err = true; US.fails += 1; US.failAt = US.at; }
  // (drawn once with what came, or to say it could not be read; the draw this causes asks nothing before the pause)
  if (S && route.name === 'review') render();
}
const usNum = v => (typeof v === 'number' && isFinite(v) && v > 0 ? v : 0);
const usHm = s => { const m = Math.round(usNum(s) / 60); return m < 60 ? tt(`${m} 分钟`, `${m} min`) : tt(`${Math.floor(m / 60)} 小时 ${m % 60} 分`, `${Math.floor(m / 60)} h ${m % 60} min`); };
// (a name in the person's words: the deck's label; a built-in plugin's view or action by the name of its way in, in
// every list alike; else the name)
function usLabel(x) {
  if (x && Array.isArray(x.label) && typeof x.label[0] === 'string' && typeof x.label[1] === 'string') return tt(x.label[0], x.label[1]);
  const name = x && typeof x.name === 'string' ? x.name : '', [key, ...rest] = name.split('/');
  const p = x && [...DKPLUG.tabs, ...DKPLUG.chips].find(t => t && t.key === key && typeof t.zh === 'string' && typeof t.en === 'string');
  return p ? tt(p.zh, p.en) + (rest.length ? ' · ' + rest.join('/') : '') : name;
}
const usList = v => (Array.isArray(v) ? v.filter(x => x && typeof x === 'object') : []);
function usRows(list, value, say) {
  const most = Math.max(1, ...list.map(value));
  return list.length ? `<ol class="us-rows">${list.map(x => `<li><span class="us-n" title="${esc(x.name)}">${esc(usLabel(x))}</span><span class="us-bar" aria-hidden="true"><i style="width:${Math.max(2, Math.round(value(x) * 100 / most))}%"></i></span><span class="us-v">${esc(say(x))}</span></li>`).join('')}</ol>` : `<p class="us-none">${tt('还没有。', 'Nothing yet.')}</p>`;
}
function usHtml() {
  const j = US.j && US.for === US.days ? US.j : null;
  const seg = `<div class="seg" role="group" aria-label="${tt('看多长时间', 'Over how long')}">${[7, 30, 0].map(d => `<button type="button" data-us-days="${d}" class="${US.days === d ? 'on' : ''}" aria-pressed="${US.days === d}">${d ? tt(`${d} 天`, `${d} days`) : tt('全部', 'All')}</button>`).join('')}</div>`;
  const foot = `<p class="us-foot">${tt('只在这台机器上统计和保存，不发到任何地方；只记名字和次数，不记内容。', 'Counted and kept on this machine only, sent nowhere; names and numbers, never content.')}</p>`;
  const head = sum => `<div class="us-top"><h2>${tt('Sturnus 用了什么', 'What of Sturnus is used')}</h2>${seg}<span class="us-sum">${sum}</span></div>`;
  if (!j) return `<section class="us">${head('')}<p class="us-none">${US.err && !US.busy ? `${tt('没读到统计。', 'The counts could not be read.')} <button type="button" class="lnk" data-us-again>${tt('再试', 'Try again')}</button>` : tt('读取中……', 'Loading…')}</p>${foot}</section>`;
  const t = j.totals || {}, n = x => usNum(x.times).toLocaleString();
  const sum = esc(tt(`打开 ${usNum(t.opened)} 次 · 在你面前 ${usHm(t.secs)} · 操作 ${usNum(t.actions)} 次 · 会话用命令 ${usNum(t.amail)} 次`,
    `${usNum(t.opened)} views opened · ${usHm(t.secs)} before you · ${usNum(t.actions)} actions · ${usNum(t.amail)} amail commands`));
  const box = (zh, en, hint, body) => `<div class="us-box"><h3>${tt(zh, en)}${hint ? `<small>${hint}</small>` : ''}</h3>${body}</div>`;
  const most = usRows(usList(j.most).slice(0, 12), x => usNum(x.times), x => tt(`${n(x)} 次`, `${n(x)}×`));
  const long = usRows(usList(j.longest).slice(0, 12), x => usNum(x.secs), x => usHm(x.secs));
  const rare = usList(j.rare), shown = US.more ? rare : rare.slice(0, 24);
  const chip = x => `<span class="us-chip" title="${esc(x.name)}">${esc(usLabel(x))}<b>${n(x) || '0'}</b></span>`;
  const rareBody = rare.length ? `<div class="us-chips">${shown.map(chip).join('')}</div>${rare.length > 24 ? `<button type="button" class="lnk us-more" data-us-more>${US.more ? tt('收起', 'Fewer') : tt(`还有 ${rare.length - 24} 个`, `${rare.length - 24} more`)}</button>` : ''}` : `<p class="us-none">${tt('都用过不少次。', 'Everything was used often enough.')}</p>`;
  const am = usList(j.amail).map(x => ({ ...x, name: typeof x.name === 'string' ? x.name : '', label: ['amail ' + String(x.name || '').replace(/\//g, ' '), 'amail ' + String(x.name || '').replace(/\//g, ' ')] }));
  const never = Array.isArray(j.amail_never) ? j.amail_never.filter(x => typeof x === 'string') : [];
  const amBody = usRows(am.slice(0, 12), x => usNum(x.times), x => tt(`${n(x)} 次`, `${n(x)}×`)) + (never.length ? `<h4>${tt('没用过的', 'Never used')}</h4><div class="us-chips quiet">${never.map(w => `<span class="us-chip">${esc(w.replace(/\//g, ' '))}</span>`).join('')}</div>` : '');
  const bot = usList(j.bot), said = bot.reduce((a, x) => a + usNum(x.times), 0);
  const botBody = said ? `<p class="us-big"><b>${said.toLocaleString()}</b>${tt('句', said === 1 ? 'sentence' : 'sentences')}</p>${usRows(bot, x => usNum(x.times), x => tt(`${n(x)} 句`, `${n(x)}`))}` : `<p class="us-none">${tt('这段时间没对 Bot 说过话。', 'Nothing was said to the bot in this span.')}</p>`;
  const days = usList(j.daily), top = Math.max(1, ...days.map(d => usNum(d.secs)));
  const bars = days.length ? `<div class="us-days" role="img" aria-label="${tt('每天在你面前的时间', 'Time before you, by day')}">${days.map(d => `<i title="${esc(String(d.day || ''))} · ${esc(usHm(d.secs))}"><b style="height:${usNum(d.secs) ? Math.max(4, Math.round(usNum(d.secs) * 100 / top)) : 0}%"></b></i>`).join('')}</div>
    <div class="us-days-k"><span>${esc(String((days[0] || {}).day || ''))}</span><span>${tt('每天在你面前的时间', 'Time before you, by day')}</span><span>${esc(String((days[days.length - 1] || {}).day || ''))}</span></div>` : '';
  return `<section class="us">${head(sum)}<div class="us-grid">
    ${box('用得最多', 'Used the most', tt('页面和操作，按次数', 'Views and actions, by times'), most)}
    ${box('用得最久', 'Used the longest', tt('页面，按在你面前的时间', 'Views, by time before you'), long)}
    ${box('很少用到', 'Rarely used', tt(`有这些，这段时间只用过 0 到 ${usNum(j.rare_most)} 次：可以想想要不要简化或拿掉`, `There, and used 0 to ${usNum(j.rare_most)} times in this span: worth simplifying or taking away?`), rareBody)}
    ${box('会话用的命令', 'amail, as sessions use it', tt('按次数', 'By times'), amBody)}
    ${box('对 Bot 说的话', 'Said to the bot', tt('按怎么落实的', 'By how each ended'), botBody)}</div>${bars}${foot}</section>`;
}
DKPLUG.parts.push({ view: 'review', key: 'usage', load: () => usLoad(false), sig: () => [US.at, US.days, US.more, US.err, US.busy, !!US.j], html: usHtml });

// ---------- what the agents' work cost: 「费用明细」 ----------
const SP = { days: [7, 30, 0].includes(store.get('deck.spend.days', US.days)) ? store.get('deck.spend.days', US.days) : 7, j: null, for: -1, at: 0, busy: false, err: false, fails: 0, failAt: 0, gen: 0, open: new Set(), subs: new Set(), more: false, prices: false };
const SP_TOP = 10;
async function spLoad(force) {
  if (SP.busy || document.hidden) return;
  const now = Date.now(), fresh = SP.j && SP.j.read && SP.j.read.behind ? 10000 : 60000;
  if (!force && (SP.fails ? Math.abs(now - SP.failAt) < usPause(SP.fails) : SP.j && SP.for === SP.days && Math.abs(now - SP.at) < fresh)) return;
  SP.busy = true;
  const days = SP.days, gen = SP.gen;
  let j = null;
  try { j = await dkGet(`/api/usage?spend=1&days=${days}`); } catch {}
  if (gen !== SP.gen) return;  // (cleared meanwhile: what was counted before does not come back)
  SP.busy = false;
  if (days !== SP.days) { if (S && fgShows('spend')) spLoad(true); return; }  // (the person went on to another span)
  if (j && j.ok) { SP.j = j; SP.for = days; SP.at = Date.now(); SP.err = false; SP.fails = 0; } else { SP.err = true; SP.fails += 1; SP.failAt = Date.now(); }
  if (S && fgShows('spend')) render();
}
const spNum = v => (typeof v === 'number' && isFinite(v) ? v : 0);
// (tokens short: 950, 12k, 1.2M)
const spK = v => { const n = Math.max(0, spNum(v)); return n < 1e3 ? String(Math.round(n)) : n < 1e6 ? (n < 1e4 ? (n / 1e3).toFixed(1) : Math.round(n / 1e3)) + 'k' : n < 1e9 ? (n < 1e7 ? (n / 1e6).toFixed(1) : Math.round(n / 1e6)) + 'M' : (n / 1e9).toFixed(1) + 'B'; };
const spUsd = v => (typeof v !== 'number' || !isFinite(v) ? tt('没有价格', 'unpriced') : v > 0 && v < 0.01 ? '<$0.01' : v >= 1000 ? '$' + Math.round(v).toLocaleString() : '$' + v.toFixed(2));
// (a sum's dollars: none at all when nothing of it has a price, a small mark beside them when a part has none)
const spPart = () => tt('其中有的模型没有价格，没算进这个数', 'Part of it has no price and is not in this figure');
const spCost = (cost, unpriced) => (typeof cost !== 'number' || !isFinite(cost) ? `<span class="sp-un">${tt('没有价格', 'unpriced')}</span>` : esc(spUsd(cost)) + (unpriced === true ? `<sup class="sp-mark" title="${esc(spPart())}">*</sup>` : ''));
const spOf = x => spCost(x && x.cost, x && x.unpriced);
const spSubOf = x => spCost(x && x.sub_cost, x && x.sub_unpriced);
const spPct = v => (typeof v === 'number' && isFinite(v) ? Math.round(v * 100) + '%' : '—');
const spGb = v => { const n = Math.max(0, spNum(v)); return n < 1e9 ? Math.round(n / 1e6) + ' MB' : (n / 1e9).toFixed(1) + ' GB'; };
const spText = v => (typeof v === 'string' ? v : '');
const spTok = t => (t && typeof t === 'object' ? t : {});
// (a session's name as the deck knows it, else its agent and the first of its id; a link to it when the deck has it)
function spName(x) {
  const name = spText(x.name) || `${spText(x.agent)} ${spText(x.id).slice(0, 8)}`;
  return spText(x.kept) ? `<a href="#/k/${esc(encodeURIComponent(x.kept))}">${esc(name)}</a>` : esc(name);
}
function spProject(p) {
  const name = esc(spText(p.name) || tt('（没有文件夹）', '(no folder)'));
  return spText(p.matter) ? `<a href="#/m/${esc(encodeURIComponent(p.matter))}" title="${esc(spText(p.folder) || spText(p.name))}">${name}</a>` : `<span title="${esc(spText(p.folder))}">${name}</span>`;
}
function spHtml() {
  const j = SP.j && SP.for === SP.days ? SP.j : null;
  const seg = `<div class="ov-seg" role="group" aria-label="${tt('看多长时间', 'Over how long')}">${[7, 30, 0].map(d => `<button type="button" data-sp-days="${d}" class="${SP.days === d ? 'on' : ''}" aria-pressed="${SP.days === d}">${d ? tt(`${d} 天`, `${d} days`) : tt('全部', 'All')}</button>`).join('')}</div>`;
  const head = sum => `<div class="sp-top"><h2>${tt('费用明细', 'Cost in detail')}</h2>${seg}${sum}</div>`;
  if (!j) return `<section class="sp-all">${head('')}<p class="us-none">${SP.err && !SP.busy ? `${tt('没读到费用。', 'The cost could not be read.')} <button type="button" class="lnk" data-sp-again>${tt('再试', 'Try again')}</button>` : tt('读取中……', 'Loading…')}</p></section>`;
  const t = j.total || {}, tok = spTok(t.tokens), cost = spNum(t.cost), pr = j.prices || {};
  const isNum = v => typeof v === 'number' && isFinite(v);
  // (the sub-agents' share of the dollars: none when theirs have no price, marked when a part has none)
  const subTok = spTok(t.sub_tokens), subAny = spNum(subTok.requests) > 0 || isNum(t.sub_cost);
  const subFact = !subAny ? '' : !isNum(t.sub_cost) ? tt('子 agent：没有价格', 'sub-agents: unpriced')
    : tt(`子 agent 占 ${cost > 0 ? Math.round(t.sub_cost * 100 / cost) : 0}%`, `sub-agents ${cost > 0 ? Math.round(t.sub_cost * 100 / cost) : 0}%`);
  const subMark = subAny && isNum(t.sub_cost) && t.sub_unpriced === true ? `<sup class="sp-mark" title="${esc(spPart())}">*</sup>` : '';
  const sum = `<div class="sp-sum"><b>${spCost(t.cost, t.unpriced)}</b><button type="button" class="lnk sp-est" data-sp-prices aria-expanded="${SP.prices}">${tt('按 API 标价估算', 'estimated at API list price')}</button>
    <span class="sp-facts"><span>${tt('输入', 'in')} ${spK(tok.in)}</span><span>${tt('缓存写入', 'cache write')} ${spK(tok.write)}</span><span>${tt('缓存读取', 'cache read')} ${spK(tok.read)}</span><span>${tt('输出', 'out')} ${spK(tok.out)}</span><span>${tt('缓存命中', 'cache hit')} ${spPct(t.hit)}</span>${subFact ? `<span>${esc(subFact)}${subMark}</span>` : ''}</span></div>`;
  const hosts = (Array.isArray(pr.sources) ? pr.sources : []).map(u => { try { return new URL(String(u)).host; } catch { return ''; } }).filter(Boolean);
  const own = pr.own && typeof pr.own === 'object' ? pr.own : null;
  const notes = [];
  if (SP.prices) notes.push(tt(`价格是 ${spText(pr.as_of)} 的 API 标价（${hosts.join('、')}），每百万 token 多少美元。订阅不按这个收费：这是同样的用量按 API 价格算下来的数，最能看出各个项目、会话和子 agent 用掉了多少额度。要改价格，在设置文件旁边放一份 ${spText(pr.file) || 'prices.json'}，同名的行会替换。`,
    `List prices of the API as of ${spText(pr.as_of)} (${hosts.join(', ')}), in dollars per million tokens. A subscription is not billed this: it is what the same work would cost by the API, the best measure of how much of the allowance each project, session and sub-agent took. To change a price, put a ${spText(pr.file) || 'prices.json'} beside the settings file: its rows replace those of the same match.`));
  if (own && own.ok === false) notes.push(tt(`你的 ${spText(pr.file) || 'prices.json'} 读不了（${spText(own.why)}），用的是自带的价格。`, `Your ${spText(pr.file) || 'prices.json'} could not be used (${spText(own.why)}): the program's own prices are used.`));
  const rd = j.read || {}, clock = new Date(SP.at), two = n => String(n).padStart(2, '0');
  const old = SP.err ? `<p class="sp-note">${tt(`刚才没读到新的，这是 ${two(clock.getHours())}:${two(clock.getMinutes())} 的数字。`, `The newest could not be read; these are the figures of ${two(clock.getHours())}:${two(clock.getMinutes())}.`)} <button type="button" class="lnk" data-sp-again>${tt('再试', 'Try again')}</button></p>` : '';
  if (rd.behind) notes.push(tt(`还在读对话文件：已读 ${spGb(rd.bytes)} / 共 ${spGb(rd.of)}，数字会随着读完变大。`, `Still reading the conversation files: ${spGb(rd.bytes)} of ${spGb(rd.of)} read; the figures grow as it goes on.`));
  const projects = usList(j.projects), sessions = usList(j.sessions), models = usList(j.models);
  if (!projects.length && !sessions.length) return `<section class="sp-all">${head(sum)}${old}${notes.map(n => `<p class="sp-note">${esc(n)}</p>`).join('')}<p class="us-none">${rd.at ? tt('这段时间没有读到 agent 的用量。', 'No use of the agents was read in this span.') : tt('还没读过对话文件。', 'The conversation files have not been read yet.')}</p></section>`;
  const most = Math.max(1e-9, ...projects.map(p => spNum(p && p.cost)));
  const tokCell = x => `${spK(x.in)} / ${spK(x.write)} / ${spK(x.read)} / ${spK(x.out)}`;
  const tokHead = tt('输入 / 缓存写 / 缓存读 / 输出', 'in / cache write / read / out');
  // (by project; a row pulled open shows its sessions)
  const pRows = projects.map(p => {
    const k = spText(p.key), open = SP.open.has(k), tk = spTok(p.tokens), priced = isNum(p.cost), share = cost > 0 && priced ? Math.round(p.cost * 100 / cost) : 0;
    const subRows = open ? usList(p.list).map(x => `<tr class="sp-in"><td class="sp-n">${spName(x)}</td><td>${spOf(x)}</td><td class="sp-x"></td><td class="sp-x">${tokCell(spTok(x.tokens))}</td><td class="sp-x">${spPct(x.hit)}</td><td></td></tr>`).join('') : '';
    const bar = priced ? `<span class="us-bar sp-bar" title="${share}%"><i style="width:${Math.max(1, Math.round(p.cost * 100 / most))}%"></i></span>` : '<span class="sp-dim">—</span>';
    return `<tbody><tr><td class="sp-n sp-p"><button type="button" class="sp-tw" data-sp-open="${esc(k)}" aria-expanded="${open}" aria-label="${tt('展开会话', 'Show its sessions')}">${open ? '▾' : '▸'}</button>${spProject(p)}</td><td>${spOf(p)}</td><td class="sp-x">${bar}</td><td class="sp-x">${tokCell(tk)}</td><td class="sp-x">${spPct(p.hit)}</td><td>${spNum(p.sessions)}</td></tr>${subRows}</tbody>`;
  }).join('');
  const pTable = `<div class="sp-scroll"><table class="sp-t"><thead><tr><th class="sp-p">${tt('项目', 'Project')}</th><th>${tt('费用', 'Cost')}</th><th class="sp-x">${tt('占比', 'Share')}</th><th class="sp-x">${tokHead}</th><th class="sp-x">${tt('缓存命中', 'Cache hit')}</th><th>${tt('会话', 'Sessions')}</th></tr></thead>${pRows}</table></div>`;
  // (by session: the ten that cost most, more by a click)
  const shown = SP.more ? sessions : sessions.slice(0, SP_TOP);
  const sRows = shown.map(x => {
    const id = `${spText(x.agent)}:${spText(x.id)}`, subs = usList(x.subs), open = SP.subs.has(id);
    const subMore = spNum(x.subs_more) > 0 ? `<span class="sp-kind sp-dim">${esc(tt(`还有 ${spNum(x.subs_more)} 种`, `${spNum(x.subs_more)} more`))}</span>` : '';
    const subCell = subs.length ? `<button type="button" class="lnk sp-sub" data-sp-sub="${esc(id)}" aria-expanded="${open}">${spSubOf(x)}</button>` : '<span class="sp-dim">—</span>';
    const subLine = open && subs.length ? `<tr class="sp-in"><td class="sp-n" colspan="5">${subs.map(y => `<span class="sp-kind">${esc(spText(y.kind))} <b>${spOf(y)}</b></span>`).join('')}${subMore}</td></tr>` : '';
    const ms = (Array.isArray(x.models) ? x.models : []).filter(m => typeof m === 'string');
    const msMore = spNum(x.models_more) > 0 ? `<span>${esc(tt(`还有 ${spNum(x.models_more)} 个`, `${spNum(x.models_more)} more`))}</span>` : '';
    return `<tbody><tr><td class="sp-n">${spName(x)}<small>${esc(spText(x.project))}</small></td><td class="sp-x sp-m">${ms.map(m => `<span>${esc(m)}</span>`).join('')}${msMore}</td><td>${spOf(x)}</td><td class="sp-x">${spPct(x.hit)}</td><td>${subCell}</td></tr>${subLine}</tbody>`;
  }).join('');
  const sMore = sessions.length > SP_TOP ? `<button type="button" class="lnk us-more" data-sp-more>${SP.more ? tt('收起', 'Fewer') : tt(`还有 ${sessions.length - SP_TOP} 个`, `${sessions.length - SP_TOP} more`)}</button>` : '';
  const sTable = `<div class="sp-scroll"><table class="sp-t"><thead><tr><th>${tt('会话', 'Session')}</th><th class="sp-x sp-m">${tt('模型', 'Model')}</th><th>${tt('费用', 'Cost')}</th><th class="sp-x">${tt('缓存命中', 'Cache hit')}</th><th>${tt('子 agent', 'Sub-agents')}</th></tr></thead>${sRows}</table></div>${sMore}`;
  // (by model and agent)
  // (a row that sums the models past the first ones says how many it is)
  const mName = m => (spNum(m.rest) > 0 ? `<span class="sp-dim">${esc(tt(`另外 ${spNum(m.rest)} 个模型`, `${spNum(m.rest)} more models`))}</span>` : `${esc(spText(m.model))}<small>${esc(spText(m.agent))}</small>`);
  const mRows = models.map(m => { const tk = spTok(m.tokens); return `<tr><td class="sp-n">${mName(m)}</td><td class="sp-x">${spNum(tk.requests).toLocaleString()}</td><td class="sp-x">${spK(tk.in)}</td><td class="sp-x">${spK(tk.write)}</td><td class="sp-x">${spK(tk.read)}</td><td class="sp-x">${spK(tk.out)}</td><td>${spPct(m.hit)}</td><td>${spOf(m)}</td></tr>`; }).join('');
  const mTable = `<div class="sp-scroll"><table class="sp-t"><thead><tr><th>${tt('模型', 'Model')}</th><th class="sp-x">${tt('请求', 'Requests')}</th><th class="sp-x">${tt('输入', 'In')}</th><th class="sp-x">${tt('缓存写入', 'Cache write')}</th><th class="sp-x">${tt('缓存读取', 'Cache read')}</th><th class="sp-x">${tt('输出', 'Out')}</th><th>${tt('缓存命中', 'Cache hit')}</th><th>${tt('费用', 'Cost')}</th></tr></thead><tbody>${mRows}</tbody></table></div>`;
  const unpriced = (Array.isArray(j.unpriced) ? j.unpriced : []).filter(m => typeof m === 'string'), uRest = spNum(j.unpriced_rest);
  // (a mark drawn anywhere above: said in words under the block)
  const marked = [t, ...projects, ...sessions, ...models, ...projects.flatMap(p => usList(p && p.list)), ...sessions.flatMap(x => usList(x && x.subs))]
    .some(x => x && ((x.unpriced === true && isNum(x.cost)) || (x.sub_unpriced === true && isNum(x.sub_cost))));
  const foot = [
    unpriced.length ? tt(`没有价格的模型（只算了 token，费用不知道，不按 $0 算）：${unpriced.join('、')}${uRest > 0 ? `，还有 ${uRest} 个` : ''}`, `No price for (tokens counted; their cost is not known, never taken as $0): ${unpriced.join(', ')}${uRest > 0 ? `, and ${uRest} more` : ''}`) : '',
    marked ? tt('* 其中有一部分是没有价格的模型，没算进这个数。', '* Part of it is of models with no price, and is not in this figure.') : '',
    tt('从 agent 自己的对话文件里读 token 数和模型，不读说了什么；只在这台机器上，不发到任何地方。', 'Read from the agents’ own conversation files: tokens and models, never what was said; on this machine only, sent nowhere.'),
  ].filter(Boolean);
  const box = (zh, en, body) => `<div class="sp-box"><h4>${tt(zh, en)}</h4>${body}</div>`;
  return `<section class="sp-all">${head(sum)}${old}${notes.map(n => `<p class="sp-note">${esc(n)}</p>`).join('')}<div class="sp-grid">${box('按项目', 'By project', pTable)}${box('按会话', 'By session', sTable)}</div>${box('按模型', 'By model', mTable)}${foot.map(f => `<p class="us-foot">${esc(f)}</p>`).join('')}</section>`;
}
DKPLUG.parts.push({ view: 'figures', key: 'spend', at: 2, load: () => spLoad(false), sig: () => { const own = !!SP.j && SP.for === SP.days; return [SP.at, SP.days, SP.more, SP.prices, [...SP.open].join('|'), [...SP.subs].join('|'), SP.err, !own && SP.busy, own]; }, html: spHtml });

// ---------- the plugin's row in the settings: clearing the counts, asked once more ----------
DKPLUG.rows.usage = () => {
  const sure = Date.now() - US.sure < 8000;
  return `<div class="us-clear"><button type="button" class="btn${sure ? ' danger' : ''}" data-us-clear>${sure ? tt('再点一下：清空', 'Once more: clear them') : tt('清空统计', 'Clear the counts')}</button><span class="hint">${sure ? tt('记下的次数和时间都会去掉，从现在起重新算。', 'Every count and time kept goes, and counting begins anew.') : tt('只在这台机器上；不发到任何地方。', 'On this machine only; sent nowhere.')}</span></div>`;
};

document.addEventListener('click', async e => {
  const el = e.target && e.target.closest && e.target.closest('[data-us-days], [data-us-more], [data-us-clear], [data-us-again], [data-sp-days], [data-sp-again], [data-sp-open], [data-sp-sub], [data-sp-more], [data-sp-prices]');
  if (!el) return;
  const flip = (set, k) => { if (set.has(k)) set.delete(k); else if (set.size < 200) set.add(k); };
  if (el.dataset.usAgain !== undefined) { usLoad(true); render(); }
  else if (el.dataset.spAgain !== undefined) { spLoad(true); render(); }
  else if (el.dataset.spOpen !== undefined) { flip(SP.open, el.dataset.spOpen); render(); }
  else if (el.dataset.spSub !== undefined) { flip(SP.subs, el.dataset.spSub); render(); }
  else if (el.dataset.spMore !== undefined) { SP.more = !SP.more; render(); }
  else if (el.dataset.spPrices !== undefined) { SP.prices = !SP.prices; render(); }
  else if (el.dataset.usDays !== undefined) {
    const d = Number(el.dataset.usDays);
    if (![7, 30, 0].includes(d)) return;
    US.days = d; store.set('deck.usage.days', d); usLoad(true); render();
  } else if (el.dataset.spDays !== undefined) {
    const d = Number(el.dataset.spDays);
    if (![7, 30, 0].includes(d) || SP.days === d) return;
    SP.days = d; SP.err = false; SP.fails = 0; store.set('deck.spend.days', d); spLoad(true); render();
  } else if (el.dataset.usMore !== undefined) { US.more = !US.more; render(); }
  else if (el.dataset.usClear !== undefined) {
    if (Date.now() - US.sure >= 8000) { US.sure = Date.now(); drawSettings(); setTimeout(() => { if (!$('#settings').hidden) drawSettings(); }, 8100); return; }
    US.sure = 0;
    // (the views counted until now have no times of their own: they go with the counts, or are put back should those not
    // be cleared. The times a page was before the person the deck cuts where it cleared them, whenever they are told)
    usUpTo(usNow());
    const out = US.out; US.out = new Map();
    let j = null;
    try { j = await api('usage', { do: 'clear', sure: true }); } catch {}
    toast((j && j.msg) || tt('没有清空', 'Not cleared'), !!(j && j.ok));
    if (!(j && j.ok)) for (const e of out.values()) usPut(e.n, e.d, e.o, e.s, e.again);
    US.j = null; US.at = 0; US.fails = 0; SP.gen += 1; SP.busy = false; SP.j = null; SP.at = 0; SP.err = false; SP.fails = 0;
    acForget();
    if (fgShows('spend')) spLoad(true);
    drawSettings();
  }
}, { passive: true });
