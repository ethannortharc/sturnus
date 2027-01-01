// Sturnus — the desk (the deck's matters.py): loaded after kept.js, whose pages it keeps as the way inside.
// What the person meets first is not the sessions but the matters they are for: the desk (#/desk) says in one line how
// things stand, shows every matter at its fixed place, and what they said today with what became of each word. A
// matter opened (#/m/<id>) is a tree on the left — its way by stage, what is settled, what is open, their words, the
// sessions — the original of whatever is picked in the middle (a turn, a commit, a part), and its brief on the right;
// #/m/<id>/board is its way as a board. #/said: their words by day, each with where it went and why. #/model: how the
// back is organised. One line at the bottom of every page takes what they say: to the matter it names, else kept as
// an idea. A phone keeps the pages it has.
'use strict';
const K2 = { parseRoute, build, render, drawSettings };
const DK = { d: null, at: 0, busy: false, err: '', came: Date.now() / 1000, was: store.get('deck.dkHere', 0), rest: new Set(), lines: new Map(), menu: false, sending: false, sendingTo: '', sendingSay: '', settled: null,
  pend: null, ans: null, asks: {}, sync: {}, mem: null, memAt: 0, memShow: 'all', memBy: 'all', m: {}, open: store.get('deck.dkOpen', {}), orig: {}, parts: {}, said: null, saidAt: 0, saidDays: 3, model: null, move: null };
DK.th = new Set(); DK.align = ''; DK.aligned = new Set(); DK.team = {}; DK.prod = {};  // (the threads pulled on the bot's page; the matter the aligning page picked and those gone through on a visit; the teams' pages)
const DLOOK = { glass: ['玻璃', 'Glass'], paper: ['纸面', 'Paper'], block: ['色块', 'Blocks'] };
const DLOOK_SAY = { glass: ['框架半透明、有高光，正文在接近不透明的底上', 'A translucent frame with highlights; text on a nearly solid ground'], paper: ['暖灰底，平，细线分隔', 'Warm grey, flat, hairlines'],
  block: ['靠色块分层，圆角大，主色是蓝灰', 'Layers by blocks of colour, large corners, a slate blue-grey as the key colour'] };
// (one look for every page. Paper is the look the session pages always had, in the colours chosen for them; glass and
// blocks bring colours of their own, so under those the pages' own choice of colours rests)
function applyLook() {
  const v = DLOOK[store.get('deck.look', 'glass')] ? store.get('deck.look', 'glass') : 'glass', skin = store.get('deck.skin', 'graphite');
  document.documentElement.dataset.look = v;
  document.documentElement.dataset.skin = v === 'paper' && SKIN[skin] ? skin : 'graphite';
}
const applySkin0 = applySkin;
window.applySkin = function () { applySkin0(); applyLook(); };
applyLook();
const DST = { go: ['在动', 'Moving'], you: ['停在你这', 'Waits on you'], done: ['刚做完', 'Just done'], idle: ['停着', 'Still'], idea: ['想法', 'Idea'] };
const DSTAGE = { idea: ['没开始', 'Not begun'], wait: ['等着', 'Waiting'], doing: ['在做', 'Under way'], done: ['做完，没发', 'Done, not released'], out: ['已发布', 'Released'] };
const DSTAGES = ['idea', 'wait', 'doing', 'done', 'out'];
const DHOW = { steps: ['这一轮动了它的文件', 'this turn touched its files'], carry: ['接着同一条会话的上一句', 'it follows the word before it in the session'], home: ['会话开在它的文件夹里', 'the session was opened in its folder'],
  lead: ['这条会话接下来做的就是它', 'it is what the session went on to work in'], talk: ['没动过任何仓库，这条会话自己算一件事', 'no repository was touched: the session itself is the matter'],
  named: ['你提到了它的名字', 'you named it'], said: ['你自己放的', 'you put it there'], placed: ['你把整条会话归到了这里', 'you put the whole session here'], start: ['这条会话是为它开的', 'the session was opened for it'], judged: ['模型判断的', 'a model judged it'] };
const DWST = { held: ['还没发出', 'Not sent yet', 'you'], on: ['做着时你又说了下一句', 'Next word came mid-work', 'idle'], asking: ['在查记录', 'Reading the record', 'go'], asked: ['答了', 'Answered', 'idle'], failed: ['没答上来', 'No answer', 'you'], go: ['在做', 'Under way', 'go'], done: ['做完了', 'Done', 'done'], cut: ['中断了，没有答完', 'Broken off', 'you'], with: ['和下一句一起', 'With the next', 'idle'], none: ['没有回音', 'No answer', 'idle'], idea: ['收着了', 'Kept', 'idea'], used: ['用上了', 'Used', 'done'], dropped: ['放下了', 'Dropped', 'idle'], next: ['下一步等你定', 'Next step is yours', 'you'], handed: ['交出去了', 'Handed on', 'done'] };
const DI = {
  gear: KI.gear, find: KI.find, x: KI.x,
  out: '<svg viewBox="0 0 20 20"><path d="M11 4h5v5M16 4l-7 7M8 5H5.5A1.5 1.5 0 0 0 4 6.5v8A1.5 1.5 0 0 0 5.5 16h8a1.5 1.5 0 0 0 1.5-1.5V12"/></svg>',
  pin: '<svg viewBox="0 0 20 20"><path d="M7.5 3.5h5l-.6 4.2 2.6 2.8H5.500l2.600-2.800zM10 10.500v6"/></svg>',
  split: '<svg viewBox="0 0 20 20"><rect x="3.5" y="5.5" width="8" height="10" rx="1.8"/><path d="M8.5 5.5V5A1.5 1.5 0 0 1 10 3.5h5A1.5 1.5 0 0 1 16.500 5v7a1.5 1.5 0 0 1-1.5 1.5h-.5"/></svg>',
  again: '<svg viewBox="0 0 20 20"><path d="M15.5 10a5.5 5.5 0 1 1-1.700-3.970M15.500 4v3.200h-3.200"/></svg>',
  win: '<svg viewBox="0 0 20 20"><rect x="3.5" y="4.5" width="13" height="11" rx="2"/><path d="M3.5 8h13M6 6.300h.01M8 6.300h.01"/></svg>',
  way: '<svg viewBox="0 0 20 20"><path d="M3.5 7.500h10M11 5l2.500 2.500L11 10M16.500 12.500h-10M9 10l-2.500 2.500L9 15"/></svg>',
};
// (the pages of this frame. On a phone they are the same, in one column; only the reports keep the phone's own page)
const DKP = ['desk', 'matter', 'said', 'answer', 'mem', 'flows', 'learned', 'sync', 'team', 'model', 'product'];
// (what a script after this one adds to a matter where the matter is shown: a line on its card, a piece of its own
// page, and what each is drawn from; `hold`: whether that piece is not to be written anew just now; `reach`: what is to
// be said of the service that N documents of its material lie with ({ say, tip, warn, href }, or null). pack.js gives the
// project's package)
const DKX = { line: () => '', lineSig: () => 0, brief: () => '', briefSig: () => 0, hold: () => false, reach: () => null };
// (what a built-in plugin adds to this frame while it is on (plug.js loads its scripts): `tabs`, its way in on the top
// bar after the overview ({ key, href, zh, en, at: the route names it is open at, more: what stands after its name });
// `here`, the addresses that are this side's and not the sessions' (tested on the hash); `cards`, its kinds of cards on
// the desk (tested on a card's key; drawn from DKC like any card); `parts`, a section of its own on a page of the frame,
// below the page's own ({ view: the route's name, key: one word, load: asks for what it needs, sig: what it is drawn
// from, html, or `mount` for one that draws itself into its box, at: its place among them }: dkPlugParts); `figs`, a group
// of figures of 统计 (figures.js); `rows`, by the plugin's id, what it adds under its row in the settings; `docks`, a card
// of its own among what can be called up on the desk ({ key: the card's, href: its page, zh, en, if: whether it is there
// now }). A plugin that is off adds nothing: its way in is not there, and a card of its kind is not a card)
const DKPLUG = { tabs: [], here: [], cards: [], parts: [], figs: [], rows: {}, chips: [], pages: {}, docks: [], unsent: [] };
const dkKey = k => DKS_KEY.test(k) || DKPLUG.cards.some(re => re.test(k));
// (when each section's `load` was last called from a draw, and how often it may be: no more than once in five seconds,
// whatever the section does, so that no plugin's script can make the page ask in a loop)
const DKPLUG_LOADED = new Map(), DKPLUG_EVERY = 5000;
// (what names a control across two drawings of a section: what it is, where it leads and what it says of itself in
// `data-…`; of several named alike, the one in the same place among them)
const DK_CTRL = 'button, a, input, select, textarea, summary, [tabindex]';
const dkCtrl = x => JSON.stringify([x.tagName, x.getAttribute('href') || '', { ...x.dataset }]);
// (a section drawn by FN, and the control in it that the person was on has the focus again)
function dkKeepFocus(el, fn) {
  const act = document.activeElement, on = act && act !== el && el.contains && el.contains(act) ? dkCtrl(act) : '';
  const n = on ? [...el.querySelectorAll(DK_CTRL)].filter(x => dkCtrl(x) === on).indexOf(act) : -1;
  fn();
  if (!on) return;
  const same = [...el.querySelectorAll(DK_CTRL)].filter(x => dkCtrl(x) === on), again = same[n] || same[0];
  if (again) again.focus({ preventScroll: true });
}
// (the sections built-in plugins add to the page VIEW, each in a box of its own inside BOX, drawn when what it is drawn
// from changed; one that fails is left out, and the page is drawn all the same. ONLY: the key of the one that is shown)
function dkPlugParts(view, box, only = '') {
  if (!box) return;
  const now = Date.now();
  for (const p of DKPLUG.parts) {
    if (!p || p.view !== view || typeof p.key !== 'string' || !/^[a-z0-9-]{1,32}$/.test(p.key) || typeof (p.mount || p.html) !== 'function' || (only && (typeof only === 'function' ? !only(p) : p.key !== only))) continue;
    const k = `plug-${view}-${p.key}`, last = DKPLUG_LOADED.get(k);
    let el = box.querySelector(`:scope > [data-plug-part="${p.key}"]`);
    if (!el) {
      el = document.createElement('div'); el.dataset.plugPart = p.key; delete sig[k];
      // (in its place, whichever plugin's script came first)
      if (p.at) el.dataset.at = p.at;
      const next = p.at ? [...box.children].find(x => +x.dataset.at > p.at) : null;
      if (next) box.insertBefore(el, next); else box.appendChild(el);
    }
    try {
      if (typeof p.load === 'function' && (last === undefined || Math.abs(now - last) >= DKPLUG_EVERY)) { DKPLUG_LOADED.set(k, now); p.load(); }
      if (p.mount) p.mount(el); else draw(k, [p.sig ? p.sig() : 0, LANG], () => stayPut(el, () => dkKeepFocus(el, () => { el.innerHTML = p.html(); })));
    } catch (e) { console.error(e); }
  }
}
const dkDocks = () => DKPLUG.docks.filter(p => !p.if || p.if());
const dkPlugSig = () => DKPLUG.tabs.map(p => [p.key, p.more ? p.more() : '']);
const dkOn = () => (phone() ? DKP : [...DKP, 'review']).includes(route.name);
const dkDur = s => (s < 3600 ? tt(`${Math.max(1, Math.round(s / 60))} 分钟`, `${Math.max(1, Math.round(s / 60))} min`) : s < 86400 ? tt(`${Math.floor(s / 3600)} 小时`, `${Math.floor(s / 3600)} h`) : tt(`${Math.floor(s / 86400)} 天`, `${Math.floor(s / 86400)} d`));
const dkClock = ts => { const d = new Date(ts * 1000), p = n => String(n).padStart(2, '0'); return `${p(d.getHours())}:${p(d.getMinutes())}`; };
// (a day begins at four by the clock on the wall, also on the day the clocks change)
const dkDay = ts => { const d = new Date(ts * 1000), p = n => String(n).padStart(2, '0'); if (d.getHours() < 4) d.setDate(d.getDate() - 1); return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}`; };
const dkDate = ts => { const d = new Date(ts * 1000); return tt(`${d.getMonth() + 1}月${d.getDate()}日`, d.toLocaleDateString('en', { month: 'short', day: 'numeric' })); };
const dkMatter = id => ((DK.d || {}).cards || []).find(c => c.id === id);
const dkHref = id => `#/m/${encodeURIComponent(id)}`;
const dkK = id => kHref({ id });  // (the way to a session by the id it is kept under)
const dkChip = (st, text) => `<span class="dk-chip st-${st}">${esc(text)}</span>`;
const dkDot = st => `<i class="dk-dot st-${st}" aria-hidden="true"></i>`;
// (a matter's way as one bar: each stage that has parts, wider with more of them but never out of sight)
function dkBar(bar, ships) {
  if (!bar || !bar.length) return '';
  const w = bar.map(([s, n]) => [s, Math.log2(n + 1) + .6]), sum = w.reduce((a, x) => a + x[1], 0);
  let at = 0;
  const stops = w.map(([s, x]) => { const a = Math.round(at / sum * 100); at += x; const b = Math.round(at / sum * 100); return `var(--dk-g-${s === 'done' && !ships ? 'out' : s}) ${a}% ${b}%`; });
  return `<span class="dk-way" aria-hidden="true" style="background: linear-gradient(90deg, ${stops.join(', ')})"></span>`;
}
const dkStageName = (s, ships) => (s === 'done' && !ships ? tt('做完', 'Done') : tt(...DSTAGE[s]));

// ---------- addresses ----------
window.parseRoute = function () {
  const h = location.hash.replace(/^#/, '');
  let m;
  {
    if (h === '/desk') return { name: 'desk' };
    if (h === '/align') return { name: 'sync', id: '' };
    if (h === '/board') return { name: 'matter', id: '', tab: 'board', sel: null };
    if ((m = h.match(/^\/m\/([^/]+)\/product$/))) return { name: 'product', id: decodeURIComponent(m[1]) };
    if ((m = h.match(/^\/m\/([^/]+)\/team(?:\/(t-[0-9a-f]{8}))?$/))) return { name: 'team', id: decodeURIComponent(m[1]), job: m[2] || '' };
    if ((m = h.match(/^\/m\/([^/]+)(?:\/(board)|\/(w|p|c|d)\/(.+))?$/))) return { name: 'matter', id: decodeURIComponent(m[1]), tab: m[2] || 'tree', sel: m[3] ? [m[3], decodeURIComponent(m[4])] : null };
    if (h === '/said') return { name: 'said' };
    if ((m = h.match(/^\/a\/(a-[0-9a-f]{6,16})$/))) return { name: 'answer', id: m[1] };
    if (h === '/model') return { name: 'model' };
    if (h === '/mem') return { name: 'mem' };
    if (h === '/flows') return { name: 'flows', key: '' };
    if ((m = h.match(/^\/flows\/(.+)$/))) { try { return { name: 'flows', key: decodeURIComponent(m[1]) }; } catch { return { name: 'flows', key: '' }; } }
    if (h === '/learned') return { name: 'learned' };
    if ((m = h.match(/^\/sync\/([^/]+)$/))) return { name: 'sync', id: decodeURIComponent(m[1]) };
  }
  return K2.parseRoute();
};

// ---------- what the deck knows of the matters ----------
async function dkGet(path, most, said) {  // (MOST: as api's; SAID is told the answer's status)
  const r = await fetch(path, { cache: 'no-store', ...(most ? { signal: within(most) } : {}) });
  if (r.status === 401) { location.reload(); return null; }
  if (said) said(r.status);
  return r.ok ? r.json() : null;
}
// (a page of the Bot's opened afresh: the desk's data is asked for as the page starts, beside the deck's state and not
// after it has come, so the desk is there one answer sooner. The first loading takes that answer; none, it asks itself)
DK.early = /^#\/(desk|m\/|review|said|align|mem|flows|learned|model|a\/|board|sync)/.test(location.hash) ? fetch('/api/desk', { cache: 'no-store' }).catch(() => null) : null;
// (`said`: the overview has the desk's line and its news and not its cards, so it asks for them without the releases, for
// which the deck asks every repository. The cards keep what they had of those (`unread`: nothing yet, which is not "none"),
// and the next of the desk's other pages asks for the whole. `DK.lean`: that is what was asked for last)
async function dkLoad(force) {
  const said = route.name === 'over', kind = !!DK.lean !== said;
  if (DK.busy || document.hidden || (!force && !(kind && !said) && Date.now() - DK.at < 4000)) return;
  DK.busy = true; DK.lean = said;
  if (kind) DK.mark = '';
  // (the desk as the page has it is named by its mark: not changed, it stays, and only the deck's clock is taken anew)
  try {
    const early = DK.early; DK.early = null;
    const r = (early && await early) || await fetch(said ? '/api/desk?said=1' : '/api/desk', { cache: 'no-store', headers: DK.d && DK.mark ? { 'If-None-Match': DK.mark } : {} });
    if (r.status === 401) location.reload();  // (signed out: the sign-in page)
    else if (r.status === 304 && DK.d) { const now = Number(r.headers.get('X-Apart')); if (now) DK.d.now = now; DK.err = ''; dkShows(DK.d.shows, DK.d.now); }
    else if (r.ok) { const d = await r.json(); if (said) for (const c of d.cards || []) { const { bar, ships, ahead, unread } = dkMatter(c.id) || { ...c, unread: true }; Object.assign(c, { bar, ships, ahead, unread }); } DK.d = d; DK.mark = r.headers.get('ETag') || ''; DK.err = ''; dkShows(d.shows, d.now); }
    else DK.err = 'x';
  } catch (e) { DK.err = e.message; }
  DK.at = Date.now(); DK.busy = false;
  if (dkOn()) render();
}
// (`asked`: when what is there was asked for; `bad`: the deck could not say this time, and is asked again shortly. Asked
// for once more while an answer is on its way, as after something was done, that answer may be from before it: it is not
// taken, and the next one is)
async function dkLoadM(id, force) {
  const c = DK.m[id] || (DK.m[id] = { v: null, at: 0, asked: 0, busy: false, again: false, missing: false, bad: false });
  if (c.busy) { if (force) c.again = true; return; }
  if (document.hidden || (!force && Date.now() - c.at < 5000)) return;
  c.busy = true;
  do {
    const asked = Date.now();
    let st = 0, v = null;
    c.again = false;
    try { v = await dkGet(`/api/matter?id=${encodeURIComponent(id)}`, 0, n => { st = n; }); } catch {}
    if (c.again && c.v) continue;
    if (v) Object.assign(c, { v, asked });
    c.missing = st === 404; c.bad = !v && !c.missing;
  } while (c.again);
  c.at = Date.now() - (c.bad ? 3000 : 0); c.busy = false;
  if (dkOn()) render();
}
// (as the project ID has it: what was read when it was another one's, or is another one's since, is not its own)
const dkV = id => { const { v } = DK.m[id] || {}; return v && v.id === id ? v : null; };
const dkStale = () => { for (const c of Object.values(DK.m)) { c.at = 0; c.again = c.busy; } };  // (something was done: read anew where it is shown)
const dkWaitSay = c => (c && c.missing ? tt('没有这件事了。', 'This matter is gone.') : c && c.bad ? tt('这次没读到，正在重试……', 'Not read this time: trying again…') : tt('读取中……', 'Loading…'));
// (a thread pulled: read once, kept while the page is open)
async function dkPull(key, path) {
  if (DK.orig[key]) return;
  DK.orig[key] = { busy: true, v: null };
  try { DK.orig[key] = { busy: false, v: await dkGet(path), none: false }; if (!DK.orig[key].v) DK.orig[key].none = true; } catch { DK.orig[key] = { busy: false, v: null, none: true }; }
  if (dkOn()) render();
}
async function dkAct(body, quiet) {
  let j;
  try { j = await api('matter', body); } catch (e) { toast(tt(`没连上 sturnus 服务：${e.message}`, `Could not reach the sturnus service: ${e.message}`), false); return { ok: false }; }
  if (j.msg && (!quiet || j.left)) toast(j.msg, j.ok);  // (what was left undone is said even where the caller says the rest)
  DK.at = 0; dkStale();
  DK.saidAt = 0;
  dkLoad(true);
  if ((route.name === 'matter' || pjOn()) && route.id) dkLoadM(route.id, true);
  if (route.name === 'said') dkLoadSaid(true);
  return j;
}

// ---------- what is going on now: sessions at work, what was just sent, the bot reading, teams, and the deck's own work by the clock ----------
// One band, on the bot's page, that moves while something does: each thing a card that leads to where it is done. With
// nothing going on it is not there. What was just said at the line shows here at once, so that saying something is seen
// to have been taken, and where it went.
DK.sent = [];
// (what an add-on calls itself and its tasks comes in both languages, {zh, en}: said in the page's one. Not yet escaped.)
const dkSay = v => v && typeof v === 'object' ? String((LANG === 'en' ? v.en : v.zh) || v.zh || v.en || '') : String(v == null ? '' : v);
const dkAdTask = (a, t) => [dkSay(a.name), dkSay(t.name) || t.id].filter(Boolean).join(' · ');
// (a team a session started (amail team start) says so, with the name the session gave: always after the fixed word
// 会话 / session, so that no name reads as the person. Not yet escaped)
const dkTeamBy = j => { const by = typeof j.started_by === 'string' ? j.started_by : typeof j.by === 'string' ? j.by : ''; return by ? tt(`会话 ${dkSee(by)} 派的`, `started by session ${dkSee(by)}`) : ''; };
function dkLiveItems() {
  const out = [], d = DK.d || {}, now = Date.now() / 1000, ses = S.sessions || [], name = id => { const s = ses.find(x => x.id === id); return s ? titleOf(s) : ''; };
  const work = new Set();
  for (const k of S.kept || []) {
    const s = k.live && !k.archived && ses.find(x => x.id === k.live);
    if (!s || (s.state !== 'working' && !s.busy_back)) continue;
    work.add(k.id);
    out.push({ k: 'session', key: 's:' + k.id, label: tt('会话在干活', 'A session at work'), title: k.title || titleOf(s), line: s.summary || '', href: dkK(k.id), since: s.since || s.at, st: 'go' });
  }
  DK.sent = DK.sent.filter(x => now - x.at < 25 && !(x.kept && work.has(x.kept)));  // (shown for a moment; one whose session is seen at work has become that card)
  for (const x of DK.sent) out.unshift({ k: 'sent', key: 'x:' + x.at, label: x.label, title: x.to, line: x.text, href: x.href || '', since: x.at, st: x.st || 'go', fresh: true });
  for (const w of d.today || []) if (w.ask && w.st === 'asking') out.push({ k: 'bot', key: 'a:' + w.ask, label: tt('bot 在读记录回答', 'The bot is reading the record'), title: w.text, line: '', href: `#/a/${w.ask}`, since: w.at, st: 'idea' });
  for (const j of d.teams || []) out.push({ k: 'team', key: 't:' + j.id, label: { planning: tt('一队在规划', 'A team is planning'), working: tt('一队在做', 'A team at work'), accepting: tt('一队在验收', 'A team is being accepted') }[j.state] || '', title: (j.goal || '').split('\n')[0], line: [j.np ? tt(`${j.nm}/${j.np} 块合进去了`, `${j.nm}/${j.np} pieces merged`) : '', dkTeamBy(j)].filter(Boolean).join(' · '), href: `${dkHref(j.matter)}/team/${j.id}`, since: j.made, st: 'go' });
  // (the deck's own work: what it writes by itself, and what add-ons do by the clock)
  const own = (key, label, title, href) => out.push({ k: 'deck', key, label, title, line: '', href, since: 0, st: 'idle' });
  const sm = (S.summarizer || {}).busy, rv = (S.review || {}).busy, dg = (S.digest || {}).busy;
  if (sm) own('sum:' + sm, tt('在写摘要', 'Writing a summary'), name(sm) || tt('一条会话', 'a session'), `#/s/${encodeURIComponent(sm)}`);
  for (const id of S.reporting || []) own('rep:' + id, tt('在写会话的报告', 'Writing a session’s report'), name(id) || tt('一条会话', 'a session'), `#/s/${encodeURIComponent(id)}/report`);
  for (const id of S.storying || []) own('sto:' + id, tt('在理这条会话的来龙去脉', 'Working out a session’s story'), name(id) || tt('一条会话', 'a session'), `#/s/${encodeURIComponent(id)}`);
  if (Array.isArray(rv) && rv.length === 2) {  // (what is being written: [span, key], or ['look', week] for the week's look ahead)
    const span = RSPAN[rv[0]] ? rv[0] : 'week', what = rv[0] === 'look' ? tt('往前看', 'The look ahead') : tt(...RSPAN[span]);
    let day = String(rv[1]);
    try { day = rvName(span, rv[1]); } catch (e) { /* (a key this page cannot read is shown as it came) */ }
    own('rv', tt('在写简报', 'Writing a briefing'), `${what} · ${day}` + ((S.review || {}).left ? tt(`，后面还有 ${S.review.left} 份`, `, ${S.review.left} more after it`) : ''), `#/review/${span}/${encodeURIComponent(rv[1])}`);
  }
  if (dg) { const w = (S.workspaces || []).find(x => x.key === dg); own('dg:' + dg, tt('在把工作区的会话按事归在一起', 'Sorting a workspace’s sessions by what they do'), w ? w.name : tt('一个工作区', 'a workspace'), w ? `#/w/${encodeURIComponent(w.key)}` : '#/'); }
  for (const a of S.addons || []) for (const t of a.tasks || []) if (t.busy) own(`ad:${a.id}:${t.id}`, tt('定时任务在跑', 'A task by the clock is running'), dkAdTask(a, t), '#/plans');
  return out;
}
// (the next thing done by the clock, said quietly: what is to come, beside what is going on. Both kinds count: what the
// person set (a session started at a time) and what an add-on does by itself.)
function dkNextByClock() {
  const now = Date.now() / 1000, all = [];
  for (const p of S.plans || []) if (p.live && p.next > now) all.push({ at: p.next, name: p.title || '' });
  for (const a of S.addons || []) if (a.on) for (const t of a.tasks || []) if (!t.busy && t.next > now) all.push({ at: t.next, name: dkAdTask(a, t) });
  return all.sort((a, b) => a.at - b.at)[0] || null;
}
// (a time to come: the clock alone when it is today, the day with it when it is not)
function dkWhen(ts) {
  const d = new Date(ts * 1000), n = new Date(), tm = new Date(n.getFullYear(), n.getMonth(), n.getDate() + 1);
  return d.toDateString() === n.toDateString() ? dkClock(ts) : d.toDateString() === tm.toDateString() ? tt('明天 ', 'tomorrow ') + dkClock(ts) : `${d.getMonth() + 1}/${d.getDate()} ${dkClock(ts)}`;
}
const dkTicks = s => { const n = Math.max(0, Math.floor(Date.now() / 1000 - s)); return n < 60 ? `${n}s` : n < 3600 ? `${Math.floor(n / 60)}:${String(n % 60).padStart(2, '0')}` : `${Math.floor(n / 3600)}:${String(Math.floor(n % 3600 / 60)).padStart(2, '0')}:${String(n % 60).padStart(2, '0')}`; };
// What is going on is shown as a monitor does: a thin track for each thing that runs, with its name, what it is doing,
// a line that grows as it goes on (a third of the track in the first minute, two thirds by ten, all of it by the
// hour) with a light that goes along it now and then, and its clock. Four of them at most; more are a line that opens the rest. A
// track leads to where the thing is done.
const dkPace = since => Math.min(1, Math.log10(1 + Math.max(0, Date.now() / 1000 - since) / 10) / Math.log10(361)).toFixed(3);
function dkLiveHtml(items, next) {
  if (!items.length && !next) return '';
  const row = x => {
    const what = [x.k === 'session' ? '' : x.label, x.line].filter(Boolean).join(' · ') || x.label;
    return `<${x.href ? `a href="${esc(x.href)}"` : 'div'} class="dk-now st-${x.st}${x.fresh ? ' fresh' : ''} k-${x.k}" title="${esc([x.label, x.title, x.line].filter(Boolean).join(' · '))}"><i class="dk-ping" aria-hidden="true"></i><span class="w"><b>${esc(x.title || x.label)}</b>${x.title ? `<span class="s">${esc(what)}</span>` : ''}</span><span class="tk${x.since ? '' : ' any'}" aria-hidden="true"><i style="--p:${x.since ? dkPace(x.since) : 1}"><em></em></i></span><time${x.since ? ` data-dk-since="${Number(x.since)}"` : ''}>${x.since ? dkTicks(x.since) : ''}</time></${x.href ? 'a' : 'div'}>`;
  };
  const few = items.slice(0, 4), more = items.slice(4);
  return `<div class="dk-mon">${few.map(row).join('')}${more.length ? `<button type="button" class="dk-now more" data-dk-monall aria-expanded="${!!DK.monAll}">${DK.monAll ? tt('收起', 'Fewer') : tt(`还有 ${more.length} 项在跑`, `${more.length} more running`)}</button>${DK.monAll ? `<div class="dk-monx">${more.map(row).join('')}</div>` : ''}` : ''}
    ${next && items.length < 4 ? `<a href="#/plans" class="dk-now next" title="${esc(tt('下一个定时任务', 'Next by the clock'))}"><i class="clk" aria-hidden="true"></i><span class="w"><b>${esc(next.name)}</b><span class="s">${tt('下一个定时任务', 'Next by the clock')}</span></span><span class="tk none" aria-hidden="true"></span><time>${dkWhen(next.at)}</time></a>` : ''}</div>`;
}
function dkDrawLive() {
  const el = $('#dkLive');
  if (!el) return;
  const items = dkLiveItems(), next = dkNextByClock();
  FL.energy = items.filter(x => x.k !== 'sent').length;
  if (items.length <= 4) DK.monAll = false;
  draw('dk-live', [items.map(x => [x.key, x.label, x.title, x.line, x.st]), next && [next.at, next.name], !!DK.monAll, LANG], () => { el.innerHTML = dkLiveHtml(items, next); el.hidden = !items.length && !next; dkBeat(); });
}
// (time that runs is seen to run: once a second, without drawing anything else again. What runs shows it by a light
// that goes along its line and a ring at its mark, once every `DK_BEAT` seconds and all of them together: something
// that moves without end has the whole window drawn sixty times a second, with all that is blurred in it)
const DK_BEAT = 5, DK_GLIDE = 1700;  // (seconds; and ms, as long as `dk-glide` goes in desk.css)
let dkBeats = 0, dkBeatAt = -1e9;
// (what is drawn anew while the light goes takes it up where it is)
function dkBeat() {
  const gone = performance.now() - dkBeatAt, on = gone < DK_GLIDE;
  for (const el of document.querySelectorAll('.dk-now, .dk-pill.live')) {
    if (on && !el.classList.contains('beat')) { el.style.setProperty('--beat', `${-Math.round(gone)}ms`); el.classList.add('beat'); }
    else if (!on) el.classList.remove('beat');
  }
}
setInterval(() => {
  if (document.hidden) return;
  if (dkBeats++ % DK_BEAT === 0) dkBeatAt = performance.now();
  dkBeat();
  for (const el of document.querySelectorAll('[data-dk-since]')) {
    el.textContent = dkTicks(Number(el.dataset.dkSince));
    const tk = el.previousElementSibling;  // (a track's line grows with its clock)
    if (tk && tk.classList.contains('tk') && tk.firstElementChild) tk.firstElementChild.style.setProperty('--p', dkPace(Number(el.dataset.dkSince)));
  }
  if (DK.sent.length && S && route.name === 'desk') dkDrawLive();
}, 1000);

// ---------- the frame: a bar above, the page, one line below ----------
function dkCrumb() {
  if (route.name === 'matter') {
    if (!route.id) return tt('看板', 'Board');
    const c = dkMatter(route.id) || dkV(route.id);
    return (c ? c.title : tt('一件事', 'A matter')) + (route.tab === 'board' ? ' · ' + tt('看板', 'Board') : '');
  }
  if (route.name === 'team' || route.name === 'product') { const c = dkMatter(route.id) || dkV(route.id); return (c ? c.title : tt('一件事', 'A matter')) + ' · ' + (route.name === 'team' ? tt('派一队', 'A team') : tt('产品', 'The product')); }
  if (route.name === 'pack') return pkCrumb();  // (a project's package: pack.js, which knows its name)
  return { answer: tt('一句话的去向', 'What became of words') }[route.name] || '';
}
// (the last way in: what the deck knows. Six pages of it: what became of everything said, aligning on a matter, what
// is remembered (rules, skills, tools), the workflows a team can follow, what sessions learned for the next one, and
// how the back is organised. The projects are the overview's: over.js)
const DKI = { said: 'said', sync: 'align', mem: 'mem', flows: 'flows', learned: 'learned', model: 'model' };
function dkIntelNav() {
  const at = DKI[route.name] || '', due = dkDue();
  return [['said', '#/said', tt('落实', 'Carried out'), ''], ['align', '#/align', tt('对齐', 'Align'), due ? '<i class="dk-due"></i>' : ''], ['mem', '#/mem', tt('记住的', 'Remembered'), ''], ['flows', '#/flows', tt('工作流', 'Workflows'), ''], ['learned', '#/learned', tt('学到的', 'Learned'), ''], ['model', '#/model', tt('后台', 'Back'), '']]
    .map(([k, h, l, more]) => `<a href="${h}" class="${k === at ? 'on' : ''}"${k === at ? ' aria-current="page"' : ''}>${l}${more}</a>`).join('');
}
// (the two sides: the bot's, and the inside, where every session is with its conversation and its terminal. The way from
// one to the other stands at the same place on both, the inside is come back to where it was left, and one key (B) goes
// across)
const DK_INSIDE = /^#\/(?!(desk|over|said|align|mem|learned|model|board|packs)$|(review|sync|a|m|flows)(\/|$))/;
// (a project's pages stand on the inside)
const DK_PROJECT = /^#\/(m|sync)\/[^/]/;
const dkIsInside = h => (DK_INSIDE.test(h) || DK_PROJECT.test(h)) && !DKPLUG.here.some(re => re.test(h));
const dkInside = () => { const h = store.get('deck.inside', '#/'); return typeof h === 'string' && h.length < 400 && dkIsInside(h) ? h : '#/'; };
// (a report written since the reports were last looked at: a dot on 「简报」 here, and nowhere else; meanwhile it leads to
// that report, whichever span was looked at last)
const dkRvNew = () => ((S && S.review || {}).new || 0) > store.get('deck.rvSeen', 0) && route.name !== 'review';
function dkTabs() {
  const at = { desk: 'desk', over: 'over', review: 'review' }[route.name] || (DKPLUG.tabs.find(p => p.at.includes(route.name)) || {}).key || (DKI[route.name] ? 'intel' : ''), due = dkDue(), crumb = at && !DKPLUG.tabs.some(p => p.key === at) ? '' : dkCrumb();
  const dueSay = due && (due.days ? tt(`${due.title} ${Math.floor(due.days)} 天没对过了`, `${due.title}: not gone through for ${Math.floor(due.days)} d`) : tt(`${due.title} 还没对过`, `${due.title}: never gone through`));
  return [['desk', '#/desk', tt('桌面', 'Desk'), ''], ['over', '#/over', tt('总览', 'Overview'), ''], ...DKPLUG.tabs.map(p => [p.key, p.href, tt(p.zh, p.en), p.more ? p.more() : '']), ['review', dkRvNew() && rvNewest()[0] ? `#/review/${rvNewest().join('/')}` : '#/review', tt('简报', 'Briefings'), dkRvNew() ? `<i class="dk-due" title="${tt('有新写好的报告', 'A new report')}"></i>` : ''], ['intel', '#/said', tt('情报', 'Intel'), due ? `<i class="dk-due" title="${esc(dueSay)}"></i>` : '']]
    .map(([k, h, l, more]) => `<a href="${h}" class="${k === at ? 'on' : ''}"${k === at ? ' aria-current="page"' : ''}>${l}${more}</a>`).join('') + dkInsideTab() + (crumb ? `<span class="dk-here">${esc(crumb)}</span>` : '');
}
function dkInsideTab() {
  const live = ((S && S.kept) || []).filter(k => k.live && !k.archived).length, need = ((S && S.sessions) || []).filter(s => attention(s)).length;
  return `<i class="sep" aria-hidden="true"></i><a href="${esc(dkInside())}" class="in" title="${tt('会话：每条会话、它的对话和终端。回到你上次看的地方（按 B 来回切换）', 'Sessions: every session, its conversation and terminal, where you last were (B goes across)')}">${tt('会话', 'Sessions')}<b>${live}</b>${need ? `<i class="st-you">${need}</i>` : ''}</a>`;
}
function dkFrame(body) {
  if (pjOn()) return pjFrame(body);
  return `<div class="dk${phone() ? ' ph' : ''}"><header class="dk-bar"><a class="dk-brand" href="#/desk" title="Sturnus"><img class="logo" src="icon.svg" alt=""><b>Sturnus</b></a>
    <nav class="dk-tabs" id="dkTabs" aria-label="${tt('看哪一面', 'Views')}"></nav><span class="sp"></span><span id="dkBarR" class="dk-bar-r"></span></header>
    <nav class="dk-intel" id="dkIntel" aria-label="${tt('情报的几页', 'The pages of what the deck knows')}" hidden></nav>
    <div class="dk-body" id="dkBody">${body}</div>
    <form class="dk-line" id="dkLine" autocomplete="off"></form></div>`;
}
function dkDrawBar() {
  if (pjOn()) return pjDrawBar();
  if (!$('#dkTabs')) return;
  const live = (S.kept || []).filter(k => k.live && !k.archived).length, need = (S.sessions || []).filter(s => attention(s)).length;
  const due = dkDue();
  draw('dk-tabs', [route.name, route.tab, route.id, dkCrumb(), LANG, due && [due.id, due.title, Math.floor(due.days)], live, need, dkInside(), dkRvNew() && rvNewest(), dkPlugSig()], () => {
    $('#dkTabs').innerHTML = dkTabs();
    const nav = $('#dkIntel');
    if (nav) { nav.hidden = !DKI[route.name]; nav.innerHTML = nav.hidden ? '' : dkIntelNav(); }
  });
  const run = dkLiveItems().filter(x => x.k !== 'sent').length;
  const dark = document.documentElement.dataset.theme === 'dark';
  draw('dk-barr', [live, need, run, dark, LANG, CK.bad], () => {
    $('#dkBarR').innerHTML = `${ckPill()}${briefHtml()}${run ? `<a class="dk-pill live" href="#/desk" title="${tt('正在进行的：会话、队伍、bot 和定时任务。点开看', 'What is going on: sessions, teams, the bot and tasks by the clock')}"><i class="dk-ping"></i><b>${run}</b>${tt('在跑', 'running')}</a>` : ''}
      <button type="button" class="dk-ib" data-dk-find title="${tt('搜索（/）', 'Search (/)')}" aria-label="${tt('搜索', 'Search')}">${DI.find}</button>
      <button type="button" class="dk-ib" data-dk-theme title="${dark ? tt('换成浅色', 'Switch to light') : tt('换成深色', 'Switch to dark')}" aria-label="${dark ? tt('换成浅色', 'Switch to light') : tt('换成深色', 'Switch to dark')}" aria-pressed="${dark}">${dark ? I.moon : I.sun}</button>
      <button type="button" class="dk-ib" data-dk-set title="${tt('设置', 'Settings')}" aria-label="${tt('设置', 'Settings')}">${DI.gear}</button>`;
    dkBeat();
  });
  dkStripSee();
  dkDrawLine();
  dkPendDraw();
  dkAnsDraw();
}
// (the ways in are a strip that slides when they do not all fit, as on a phone: the one that is open is brought into
// sight when another page is opened or the strip gets another width; also when what is in it gets another width (a
// count that came in), unless the person has moved the strip on this page: it is theirs then, and stays where they
// put it)
function dkStripSee() {
  const strip = $('#dkTabs'), open = strip && strip.querySelector('a.on');
  if (!open) return;
  // (a strip built anew stands at its beginning, wherever the one before it was moved to)
  if (DK.stripEl !== strip) { DK.stripEl = strip; DK.strip = ''; DK.stripHis = false; }
  const page = `${route.name}|${strip.clientWidth}|`, key = page + strip.scrollWidth;
  if (key === DK.strip) return;
  const his = DK.stripHis && String(DK.strip || '').startsWith(page);
  DK.strip = key;
  if (his) return;
  DK.stripHis = false;
  const s = strip.getBoundingClientRect(), o = open.getBoundingClientRect();
  if (o.left < s.left || o.right > s.right) strip.scrollLeft += o.left - s.left - (s.width - o.width) / 2;
}
addEventListener('resize', dkStripSee);
for (const ev of ['touchstart', 'wheel', 'pointerdown']) document.addEventListener(ev, e => { if (e.target.closest && e.target.closest('#dkTabs')) DK.stripHis = true; }, { passive: true });
// (the matter most worth going through: said in since it was last gone through, and that three days or more ago)
function dkDues() {
  const d = DK.d;
  if (!d) return [];
  // (said in since it was last gone through, and that three days ago or more; or never, with a good deal said in it. The one said in last comes first)
  return d.cards.filter(x => x.active && x.said_at > (x.synced || 0) && (x.synced ? (d.now - x.synced) / 86400 >= 3 : x.words >= 10)).sort((a, b) => b.said_at - a.said_at)
    .map(c => ({ id: c.id, title: c.title, days: c.synced ? (d.now - c.synced) / 86400 : 0 }));
}
function dkDue() { return dkDues()[0] || null; }
// (the line: what is said goes to the matter it is for — the one picked, the one this page is, the one named — else it is kept)
// (the matter whose own page this is: its brief, its product, its team, its package, its pages and files)
const dkOwn = () => ((['matter', 'product', 'team', 'pack', 'files'].includes(route.name) || pjOn()) && route.id && plId(route.id)) || '';
// (a project's pages have a line of their own, the bot's pages one between them, OWN. What is written in it for another,
// the one the person picked, { to }, or to be kept, { to: null }, is a draft of its own: whom it is for is in its key, so
// that no draft goes to another than it was written for. DK.lines: which of them the line has in sight, by OWN; none said,
// the one for its own)
const dkLineKey = (own, pick) => `l:${own}${pick ? `>${pick.to || '-'}` : ''}`;
const dkLineOf = key => { const [own, to] = key.slice(2).split('>'); return { own, pick: to ? { to: to === '-' ? null : to } : undefined }; };
const dkPick = () => DK.lines.get(dkOwn());
const dkLineAt = () => dkLineKey(dkOwn(), dkPick());
function dkLineSee(own, pick) { if (pick && pick.to !== own) DK.lines.set(own, pick); else DK.lines.delete(own); }
function dkPickSet(to) { const was = dkLineAt(); dkLineSee(dkOwn(), { to: to || null }); wordsTake(was, dkLineAt()); }
// (those with something written in them, the one for its own first; and what the one KEY is for is called)
const dkDrafts = own => [...WORDS.keys()].filter(k => (k === `l:${own}` || k.startsWith(`l:${own}>`)) && wordsOf(k).trim()).sort((a, b) => a.length - b.length);
const dkName = id => (dkMatter(id) || dkV(id) || plProj(id)).title || id;
const dkLineFor = key => { const { own, pick } = dkLineOf(key), to = pick ? pick.to : own; return to ? dkName(to) : pick ? tt('先收着', 'to be kept') : 'Bot'; };
WORDS_OPEN.l = key => { const { own, pick } = dkLineOf(key); if (own === dkOwn()) { dkLineSee(own, pick); dkDrawLine(); } };
// (a new state may call what things go by something else: two projects are made one, a repository became a project, a session
// got the name that lasts. What was begun is by the new name at once, whatever page is up; the draft that is in sight
// stays in sight)
function dkSettle() {
  const box = $('#dkSay'), seen = box && box.dataset.words && wordsOf(box.dataset.words).trim() ? [box.dataset.words] : [];
  DK.lines = new Map([...[...DK.lines].map(([own, pick]) => dkLineKey(own, pick)), ...seen].map(key => { const { own, pick } = dkLineOf(plKeyNow(key)); return [own, pick]; }));
  for (const [own, pick] of DK.lines) if (!pick) DK.lines.delete(own);
  kNewSettle();
  wordsSettle(plKeyNow);
}
function dkLineTo() {
  const pick = dkPick();
  if (pick) return pick.to;
  if (dkOwn()) return dkOwn();
  const text = wordsOf('l:').toLowerCase(), hits = new Set();
  for (const c of (DK.d || {}).cards || []) {
    const t = (c.title || '').toLowerCase();
    if (t.length < 3) continue;
    if (/^[\x00-\x7f]+$/.test(t) ? new RegExp(`(^|[^a-z0-9_-])${t.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}($|[^a-z0-9_-])`).test(text) : text.includes(t)) hits.add(c.id);
  }
  return hits.size === 1 ? [...hits][0] : null;
}
function dkDrawLine() {
  const f = $('#dkLine');
  if (!f) return;
  if (!$('#dkSay')) {
    f.innerHTML = `<button type="button" class="dk-to" id="dkTo" aria-haspopup="menu"></button><div class="dk-to-menu" id="dkToMenu" role="menu" hidden></div>
      <label for="dkSay" class="dk-hide">${tt('说点什么', 'Say something')}</label>
      <input id="dkSay" type="text" enterkeyhint="send" placeholder="${tt('跟 bot 说点什么', 'Say something to the bot')}">
      <button type="button" class="dk-also" id="dkAlso" hidden></button>
      <button type="submit" class="dk-key" id="dkGo" aria-label="${tt('说', 'Say')}" title="${tt('说（回车）', 'Say (Enter)')}"><svg viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M10 16V4.5M4.8 9.6 10 4.4l5.2 5.2"/></svg></button>`;
    // (Enter says it; not the Enter that only ends a word being composed, which some browsers also send to the form)
    $('#dkSay').addEventListener('keydown', e => { if (e.key !== 'Enter') return; e.preventDefault(); if (!e.isComposing && e.keyCode !== 229 && !e.shiftKey && !e.altKey) dkSend(); });
  }
  const own = dkOwn();
  // (a page that was just built: a draft that waits is what its line shows)
  if ($('#dkSay').dataset.words === undefined && !wordsOf(dkLineAt()).trim() && dkDrafts(own).length) dkLineSee(own, dkLineOf(dkDrafts(own)[0]).pick);
  wordsBind($('#dkSay'), dkLineAt());
  for (const [x, p] of [...DK.lines]) if (x !== own && !wordsOf(dkLineKey(x, p)).trim()) DK.lines.delete(x);  // (picked on a page that was left with nothing written: its own again)
  const pick = dkPick(), to = dkLineTo(), c = to && (dkMatter(to) || dkV(to)), fixed = own && !pick, also = dkDrafts(own).filter(k => k !== dkLineAt());
  const reads = !to && !pick && store.get('deck.judge', true);  // (no matter named, and nothing picked: the bot reads the words)
  draw('dk-to', [own, to, c && c.title, !!pick, DK.menu, DK.sending, DK.sendingTo, DK.sendingSay, also, LANG, ((DK.d || {}).cards || []).length, reads], () => {
    // (what is on its way stands behind the field, in grey, until something else is written or it is there)
    $('#dkSay').placeholder = DK.sending ? DK.sendingSay : pjOn() && fixed ? tt('说一句，交给做它的会话', 'Say something to the session that works on it') : tt('跟 bot 说点什么', 'Say something to the bot');
    // (words begun in this line for another, too, which are not in sight: the way to them)
    $('#dkAlso').hidden = !also.length;
    $('#dkAlso').textContent = tt(`另有 ${also.length} 句`, `${also.length} more`);
    $('#dkAlso').title = also.length ? tt(`这里还有没发出去的话，给：${also.map(dkLineFor).join('、')}。点一下换到它`, `Also begun here and not sent, for: ${also.map(dkLineFor).join(', ')}. A click brings it into the line`) : '';
    // (what the line shows is what it does: with a matter to send to, it never says it will only keep the words)
    $('#dkTo').innerHTML = to ? `<small>${tt('对', 'To')}</small><b>${esc(c ? c.title : tt('这件事', 'this matter'))}</b>` : `<b>${reads ? 'Bot' : tt('先收着', 'Keep it')}</b>`;
    $('#dkTo').className = 'dk-to' + (to ? ' on' : '');
    $('#dkTo').title = to ? (fixed ? tt('这句话发给这件事的会话', 'This goes to the session that works on this matter') : pick ? tt('你选的', 'Your pick') : tt('提到了它的名字', 'Named in what you wrote'))
      : reads ? tt('没提到哪件事：bot 读一遍，是给哪件事的就先给你看再发，是问题就读记录回答，其余的先收着。点这里可以自己选', 'No matter named: the bot reads it. Words for a matter are shown to you before they go, a question is answered from the record, the rest is kept. Click to pick yourself')
        : tt('没提到哪件事：存成一条想法，不发给任何会话', 'No matter named: kept as an idea, sent to no session');
    $('#dkGo').disabled = DK.sending;
    f.classList.toggle('busy', !!DK.sending);
    if (DK.sending) $('#dkTo').innerHTML = `<b class="dk-dots">${DK.sendingTo ? tt(`发往 ${esc(DK.sendingTo)}`, `Sending to ${esc(DK.sendingTo)}`) : reads ? tt('bot 在读', 'The bot is reading') : tt('在收', 'Keeping')}</b>`;
    const menu = $('#dkToMenu');
    menu.hidden = !DK.menu;
    if (DK.menu) menu.innerHTML = `<button type="button" role="menuitem" data-dk-to="">${tt('先收着（存成想法）', 'Keep it (as an idea)')}</button>` + ((DK.d || {}).cards || []).filter(x => x.active).map(x => `<button type="button" role="menuitem" data-dk-to="${esc(x.id)}">${dkDot(x.st)}<span>${esc(x.title)}</span></button>`).join('');
  });
}
WORDS_SHOW.dkSay = () => dkDrawLine();
// (words a button puts into the line, for the person to finish or to send: TO is the project they are for, or none. They
// stand before what is there, when that is for the same; words for another that are in sight are not put away for these)
function dkPutFor(to, words) {
  const own = dkOwn(), pick = dkPick(), el = $('#dkSay');
  if (wordsOf(dkLineAt()).trim() && ((pick ? pick.to : own) || '') !== (to || '')) return void toast(tt('输入框里还有没发出去的话：先发出去或清掉，再放这句。', 'The line holds words not sent yet: send or clear them, then put these in.'), false);
  dkLineSee(own, to ? { to } : undefined);
  const key = dkLineAt(), had = wordsOf(key);
  wordsPut(key, words + (had ? ` ${had}` : ''));
  dkDrawLine();
  if (el) { el.focus(); el.selectionStart = el.selectionEnd = words.length; }
}
const dkOverturn = (to, what) => dkPutFor(to, tt(`「${what}」不要这样，改成：`, `Not “${what}”. Instead: `));  // (a decision that is to be another)
// ---------- what the bot can call up by name: pages and views that are there, each filling itself from the record ----------
const DCARD = { brief: ['简报', 'the brief'], board: ['看板', 'the board'], sync: ['对齐', 'aligning'], said: ['说过的', 'what was said'], review: ['简报', 'the briefing'], mem: ['记住的', 'what is remembered'], model: ['后台怎么组织', 'how the back is organised'], desk: ['桌面', 'the desk'], sessions: ['会话', 'the sessions'], team: ['队伍', 'the team'], product: ['产品', 'the product'] };
function dkCardHref(card, matter, span) {
  const m = matter ? encodeURIComponent(matter) : '';
  if (card === 'sessions' && m) return `#/m/${m}`;  // (a matter's session, called up earlier: the matter, where its sessions are)
  return { brief: `#/m/${m}`, board: m ? `#/m/${m}/board` : '#/board', sync: m ? `#/sync/${m}` : '#/align', team: `#/m/${m}/team`, product: `#/m/${m}/product`, said: '#/said', review: `#/review/${['day', 'week', 'month'].includes(span) ? span : 'day'}`, mem: '#/mem', model: '#/model', desk: '#/desk', sessions: '#/' }[card] || '#/desk';
}
function dkCardSay(card, matter, span) {
  const c = matter && ['brief', 'board', 'sync', 'team', 'product', 'sessions'].includes(card) && dkMatter(matter), name = tt(...(DCARD[card] || DCARD.desk));
  return (c ? tt(`${c.title} 的${name}`, `${name} of ${c.title}`) : name) + (card === 'review' ? tt({ day: '（日报）', week: '（周报）', month: '（月报）' }[span] || '', ` (${span || 'day'})`) : '');
}
// ---------- words the bot took to be for a matter: shown before they go, and a moment to change that ----------
// One strip at a time. Its clock runs only while it is in front of the person: on a page that has the line, in a
// window that is shown, with no hand on it. Whatever is done with it names the words it was drawn for.
const DK_WAIT = 6000;  // (P.back puts its words into the line they were said in: app.js's wordsReturn)
function dkPendSet(p, auto = true) { DK.pend = { ...p, auto, until: Date.now() + DK_WAIT, over: false, focus: false, busy: false, shown: false }; dkPendDraw(); }
const dkPendHeld = p => !p.auto || p.over || p.focus || p.busy;
function dkPendDraw() {
  let el = $('#dkPend');
  if (!DK.pend || !$('#dkLine')) { if (el) el.remove(); if (DK.pend) DK.pend.shown = false; return; }
  const p = DK.pend, c = dkMatter(p.matter);
  if (!el || el.dataset.pid !== p.id) {  // (built once for these words: a button or a list in use is never replaced under the hand)
    if (el) el.remove();
    const cards = ((DK.d || {}).cards || []).filter(x => x.active || x.id === p.matter);
    $('#dkLine').insertAdjacentHTML('beforebegin', `<div class="dk-pend" id="dkPend" role="status" data-pid="${esc(p.id)}"><span class="q" title="${esc(p.text)}">${esc(p.text)}</span>
      <span class="to"><span>${tt('发给', 'To')} <b>${esc(c ? c.title : tt('这件事', 'this matter'))}</b></span>${p.why ? `<small>${tt('模型判断：', 'A model’s reading: ')}${esc(p.why)}</small>` : ''}</span><span class="n"></span>
      <button type="button" class="dk-btn key" data-dk-pend="now" data-pid="${esc(p.id)}">${tt('现在发', 'Send now')}</button>
      <select class="dk-sel" data-dk-pendto data-pid="${esc(p.id)}" aria-label="${tt('改发给哪件事', 'Send to another matter')}"><option value="">${tt('改发给……', 'Send elsewhere…')}</option>${cards.filter(x => x.id !== p.matter).map(x => `<option value="${esc(x.id)}">${esc(x.title)}</option>`).join('')}</select>
      <button type="button" class="dk-btn" data-dk-pend="keep" data-pid="${esc(p.id)}">${tt('先收着', 'Keep it')}</button><button type="button" class="dk-btn" data-dk-pend="back" data-pid="${esc(p.id)}" title="Esc">${tt('取消', 'Cancel')}</button></div>`);
    el = $('#dkPend');
    p.until = Date.now() + DK_WAIT;  // (the clock starts when the strip is there to be seen)
  }
  p.shown = true;
  const left = Math.max(0, Math.ceil((p.until - Date.now()) / 1000));
  const say = p.busy ? tt('正在发……', 'Sending…') : dkPendHeld(p) ? tt('停着，等你定', 'Held: yours to say') : tt(`${left} 秒后发出`, `Goes in ${left} s`);
  if (el.querySelector('.n').textContent !== say) el.querySelector('.n').textContent = say;
}
// (what did not go is in the line it was said in, for whom it was said, before anything else written there: BACK puts it
// there. Where that is, is said on a page that has another line, or none, and where something else is being written)
function dkBack(back) {
  const free = !wordsOf(dkLineAt()).trim(), key = back(), { own, pick } = dkLineOf(key), here = own === dkOwn() && !!$('#dkSay');
  if (here && free) dkLineSee(own, pick);
  if (here) dkDrawLine();
  if (here && dkLineAt() === key) return;
  toast(here ? tt('没发出去的那句，在输入框旁边的「另有」里', 'What was not sent is behind “more”, beside the line') : own ? tt(`没发出去的那句，在「${dkName(own)}」那一页的输入框里`, `What was not sent is in the line on the page of ${dkName(own)}`) : tt('没发出去的那句，在桌面的输入框里', 'What was not sent is in the line on the desk'), false);
}
async function dkPendDo(how, to, pid) {
  const p = DK.pend;
  if (!p || p.busy || (pid && pid !== p.id)) return;  // (a control drawn for other words does nothing to these)
  p.busy = true; dkPendDraw();
  const m = to || p.matter, c = dkMatter(m);
  const j = await dkAct(how === 'back' ? { do: 'unsay', judged: p.id } : how === 'keep' ? { do: 'idea', text: p.text, judged: p.id } : { do: 'say', id: m, text: p.text, judged: p.id }, how === 'back');
  if (DK.pend === p) { DK.pend = null; dkPendDraw(); }
  // (the words are the person's again whenever they did not end where asked: nothing typed is left nowhere)
  if (how === 'back' || !j.ok) return dkBack(p.back);
  if (how === 'now' && !j.msg) toast(tt(`发给了 ${[c && c.title, j.session].filter(Boolean).join(' · ')}`, `Sent to ${[c && c.title, j.session].filter(Boolean).join(' · ')}`));
}
setInterval(() => {
  const p = DK.pend;
  if (!p) return;
  const seen = p.shown && !document.hidden && document.hasFocus() && !!$('#dkPend');
  if (!seen || dkPendHeld(p)) { p.until = Math.max(p.until, Date.now() + (seen ? 3000 : DK_WAIT)); return dkPendDraw(); }  // (out of sight, or held: the clock does not run down)
  if (Date.now() >= p.until) dkPendDo('now', null, p.id); else dkPendDraw();
}, 250);

// ---------- a question answered from the record: the card it comes up as ----------
function dkSrcHref(x) {
  if (x.kind === 'turn') return x.matter ? `${dkHref(x.matter)}/w/${encodeURIComponent(`${x.kept}.${x.seg}.${x.n}`)}` : dkK(x.kept);
  if (x.kind === 'review') return `#/review/${x.span}/${encodeURIComponent(x.key)}`;
  if (x.kind === 'task') return x.matter ? `${dkHref(x.matter)}/p/${encodeURIComponent('t:' + x.task)}` : '#/tasks';
  return '#/desk';
}
// (a source in the person's words: what it is, of which matter, when)
function dkSrcSay(x) {
  const when = x.at ? `${dkDate(x.at)} ${dkClock(x.at)}` : '';
  if (x.kind === 'turn') return [when, x.of, x.session, x.who === 'user' ? tt('你说的', 'what you said') : tt('它的回答', 'its answer')].filter(Boolean).join(' · ');
  if (x.kind === 'review') return tt(`${x.key} 的日报`, `the report of ${x.key}`);
  if (x.kind === 'task') return [tt('任务', 'Task'), x.of, x.title].filter(Boolean).join(' · ');
  return x.label || '';
}
// (an answer is a model's writing over text from the record: the only links in it are those to its sources. An address
// it wrote out is shown as text, and a source's mark is replaced where it stands in the words, never inside a tag)
function dkAnsMd(text, by) {
  let html;
  try { html = md(text); } catch (e) { html = `<p>${esc(text)}</p>`; }  // (text that cannot be made into markup is shown as it is, and the card is still there)
  // (an answer's own links are not links: whatever their address and however they are written, the words and the address stand
  // as text. So do a link's to a file: its words, and where the file is)
  html = html.replace(/<a class="mf"[^>]*>([\s\S]*?)<\/a>(?:<span class="mf-p"> \(([^<]*)\)<\/span>)?/g, (m0, t, at) => (at ? `${t.replace(/<i>:\d+<\/i>$/, '')} <span class="dk-url">${at}</span>` : `<span class="dk-url">${t}</span>`)).replace(/<a\b[^>]*>([\s\S]*?)<\/a>/g, (m0, t) => { const u = (/\bhref="([^"]*)"/.exec(m0) || [])[1] || ''; return !u || t === u ? `<span class="dk-url">${t}</span>` : `${t} <span class="dk-url">${u}</span>`; }).replace(/<\/?a\b[^>]*>/g, '');
  // (a source's mark keeps to the word before it (and the space between) and to the stop after it: a line never begins with the
  // mark or with a lone 「。」. The character before is never one of an entity's, so an escaped 「&amp;」 is not cut in two)
  const mark = k => (by[k] ? `<a class="dk-srcm" href="${dkSrcHref(by[k])}" title="${esc(dkSrcSay(by[k]))}">${k.slice(1)}</a>` : '');
  return html.split(/(<[^>]*>)/).map(part => (part.startsWith('<') ? part : part.replace(/([^\s<>&;]?\s?)(\[S\d{1,3}\](?:\s?\[S\d{1,3}\])*)([。，、；：！？,.;:!?）)」』]*)/g, (m0, pre, marks, post) => {
    const ms = [...marks.matchAll(/\[(S\d{1,3})\]/g)].map(m => mark(m[1])).join('');
    return ms ? `<span class="dk-srcg">${pre}${ms}${post}</span>` : pre + post;
  }))).join('');
}
// ---------- an answer's blocks: an interface put together on demand, out of fixed templates ----------
// The model gives what goes into a block, as text; how a block looks is here, and nothing a model wrote is markup. A
// choice is a question the person may ask next: clicked, it is asked.
function dkBlocksHtml(blocks, by) {
  const src = k => (k && by[k] ? `<a class="dk-srcm" href="${dkSrcHref(by[k])}" title="${esc(dkSrcSay(by[k]))}">${esc(k.slice(1))}</a>` : '');
  const head = t => (t ? `<h4>${esc(t)}</h4>` : '');
  const one = b => {
    if (b.kind === 'numbers') return `<div class="dk-blk nums"><div class="dk-nums">${b.items.map(x => `<div><b>${esc(x.value)}</b><span>${esc(x.label)}</span>${x.note ? `<small>${esc(x.note)}</small>` : ''}</div>`).join('')}</div></div>`;
    if (b.kind === 'table') return `<div class="dk-blk">${head(b.title)}<div class="dk-tblw"><table class="dk-tbl"><thead><tr>${b.columns.map(c => `<th>${esc(c)}</th>`).join('')}</tr></thead><tbody>${b.rows.map(r => `<tr>${r.map(c => `<td>${esc(c)}</td>`).join('')}</tr>`).join('')}</tbody></table></div></div>`;
    if (b.kind === 'timeline') return `<div class="dk-blk">${head(b.title)}<ol class="dk-tl">${b.items.map(x => `<li><time>${esc(x.when)}</time><span>${esc(x.text)}${x.note ? `<small>${esc(x.note)}</small>` : ''}${src(x.s)}</span></li>`).join('')}</ol></div>`;
    if (b.kind === 'list') return `<div class="dk-blk">${head(b.title)}<ul class="dk-bl">${b.items.map(x => `<li><span>${esc(x.text)}${x.note ? `<small>${esc(x.note)}</small>` : ''}${src(x.s)}</span></li>`).join('')}</ul></div>`;
    if (b.kind === 'page' && typeof b.url === 'string') return `<div class="dk-blk dk-open"><button type="button" class="dk-btn key" data-dk-web="${esc(b.url)}">${tt('在卡片里打开', 'Open in a card')}</button><span class="dk-url">${esc(b.url)}</span>${b.title ? `<small>${esc(b.title)}</small>` : ''}</div>`;
    if (b.kind === 'choices') return `<div class="dk-blk ask">${b.question ? `<h4>${esc(b.question)}</h4>` : ''}<div class="os">${b.options.map(o => `<button type="button" class="dk-o" data-dk-askmore="${esc(o)}">${esc(o)}</button>`).join('')}</div></div>`;
    return '';
  };
  // (a block that cannot be drawn is left out: one bad entry does not take the answer with it)
  return (Array.isArray(blocks) ? blocks : []).map(b => { try { return b && typeof b === 'object' ? one({ items: [], columns: [], rows: [], options: [], ...b }) : ''; } catch { return ''; } }).join('');
}
async function dkAskLoad(id, force) {
  const c = DK.asks[id] || (DK.asks[id] = { v: null, at: 0, busy: false, none: false, again: false });
  if (c.busy) { c.again = c.again || !!force; return; }  // (asked for while it is being read: read once more after, so that what was read before a change is not what stays)
  // (read again while something is on its way: often while the record is looked through, now and then while words wait to be sent; once settled, seldom)
  const v = c.v, wait = !v || v.state === 'answering' || (v.next && v.next.state === 'going') ? 1200 : ['judged', 'sending'].includes(v.state) ? 4000 : 30000;
  if (!force && (document.hidden || Date.now() - c.at < wait)) return;
  c.busy = true;
  try { const v = await dkGet(`/api/ask?id=${encodeURIComponent(id)}`); c.v = v || c.v; c.none = !v; } catch {}
  c.at = Date.now(); c.busy = false;
  if (c.again) { c.again = false; return dkAskLoad(id, true); }
  if (dkOn()) render();
}
function dkAnsHtml(id, closable) {
  const c = DK.asks[id], v = c && c.v;
  if (!v) return `<div class="dk-wait">${c && c.none ? tt('没有这一条了。', 'This one is gone.') : tt('读取中……', 'Loading…')}</div>`;
  const f = DFATE[dkFate(v)];
  return `<div class="dk-ans-h"><span class="k st-${f[2]}">${tt(f[0], f[1])}</span>${closable ? `<button type="button" class="dk-ib" data-dk-ansx aria-label="${tt('收起', 'Close')}">${DI.x}</button>` : ''}</div>${dkTraceHtml('a:' + id, dkTraceSteps(v))}`;
}
// (what an answer's card is drawn anew for: its record, how the session it went to stands, and a step being taken)
const dkWhereSig = () => [((DK.d || {}).cards || []).map(x => [x.id, x.title, x.active]), (S.spaces || []).map(w => [w.name, w.archived, (w.places || []).map(p => [p.path, p.there])])];
const dkAnsSig = (id, v) => [id, v, v && dkTraceLive(v), DK.nextOpen.has(id), DK.nexting === id, v && v.next && ['open', 'kept', 'dropped'].includes(v.next.state) && dkWhereSig(), LANG];
// (a step's form drawn anew keeps what the person wrote and picked in it)
function dkKeepForm(el, fill) {
  const ta = el.querySelector('[data-dk-nexttext]'), sel = el.querySelector('[data-dk-nextto]'), was = ta && [ta.id, ta.value, ta.defaultValue, sel && sel.value];
  const more = ['[data-dk-nextn]', '[data-dk-nextcheck]'].map(k => { const x = el.querySelector(k); return x && [k, x.value]; }).filter(Boolean);
  fill();
  const ta2 = was && el.querySelector('[data-dk-nexttext]'), sel2 = was && el.querySelector('[data-dk-nextto]');
  if (ta2 && ta2.id === was[0] && was[1] !== was[2]) ta2.value = was[1];
  if (sel2 && was[3] && [...sel2.options].some(o => o.value === was[3])) sel2.value = was[3];
  if (ta2 && ta2.id === was[0]) for (const [k, v] of more) { const x = el.querySelector(k); if (x) x.value = v; }  // (the team's head count and check, as they left them)
}
// (fields drawn anew keep what the person wrote in them, and the keyboard its place. SELS: the fields, looked for in EL)
function dkKeepTyped(el, sels, fill) {
  const had = sels.map(s => { const x = el.querySelector(s); return x && [s, x.value, x.defaultValue, x === document.activeElement && [x.selectionStart, x.selectionEnd]]; }).filter(Boolean);
  fill();
  for (const [s, value, was, at] of had) { const x = el.querySelector(s); if (!x) continue; if (value !== was) x.value = value; if (at) { x.focus({ preventScroll: true }); x.setSelectionRange(at[0], at[1]); } }
}
function dkAnsOpen(id) { DK.ans = id; delete DK.asks[id]; dkAnsDraw(); }
function dkAnsDraw() {
  let el = $('#dkAns');
  if (!DK.ans || !$('#dkLine') || route.name === 'answer') { if (el) el.remove(); return; }
  if (!el) { ($('#dkPend') || $('#dkLine')).insertAdjacentHTML('beforebegin', '<section class="dk-panel dk-ans up" id="dkAns"></section>'); el = $('#dkAns'); }
  dkAskLoad(DK.ans);
  const v = (DK.asks[DK.ans] || {}).v;
  if (el.contains(document.activeElement) && /^(TEXTAREA|SELECT)$/.test(document.activeElement.tagName)) return;  // (what is being typed in it is not drawn over)
  draw('dk-ans', dkAnsSig(DK.ans, v), () => dkKeepForm(el, () => { el.innerHTML = dkAnsHtml(DK.ans, true); }));
}
function dkBuildAnswer() { $('#view').innerHTML = dkFrame(`<div class="dk-page"><div class="dk-panel dk-ans" id="dkAnsPage"><div class="dk-wait">${tt('读取中……', 'Loading…')}</div></div></div>`); delete DK.asks[route.id]; dkAskLoad(route.id); }
function dkDrawAnswer() {
  dkLoad(); dkAskLoad(route.id);
  const c = DK.asks[route.id], v = c && c.v;
  if ($('#dkAnsPage').contains(document.activeElement) && /^(TEXTAREA|SELECT)$/.test(document.activeElement.tagName)) return;
  draw('dk-ansp', [c && c.none, ...dkAnsSig(route.id, v)], () => dkKeepForm($('#dkAnsPage'), () => { $('#dkAnsPage').innerHTML = dkAnsHtml(route.id, false); }));
}
async function dkSend() {
  const own = dkOwn(), key = dkLineAt(), pick = dkPick(), text = wordsOf(key).trim();  // (which line it is, and who was picked for it, as they are now: another page may be up when the answer comes)
  if (!text || DK.sending) return;
  // (words that are nothing but a web address, at the bot's own line on the desk with no matter picked: that page, in a
  // card. Looked for before a matter's name is looked for in the words: an address may hold one)
  const addr = !pick && !own && dkSurfOn() && /^(?:(?:打开|看看|显示|open|show)\s*)?(https?:\/\/\S+)$/i.exec(text), web = addr && 'web:' + addr[1].replace(/^https?/i, x => x.toLowerCase());
  const to = web && dkKey(web) ? null : dkLineTo();
  if (DK.pend) return toast(tt('上一句还没发出：先定它（现在发、改发、收着或取消）', 'The words before are not sent yet: settle them first (send, send elsewhere, keep or cancel)'), false);
  if (web && dkKey(web)) { wordsPut(key, ''); dkPush(web, '', $('#dkLine').getBoundingClientRect()); return dkDrawLine(); }
  const c = to && (dkMatter(to) || dkV(to));
  // (it leaves the line at once: what is written from now on is the next one's)
  const back = wordsOut(key, text);
  DK.sending = true; DK.sendingTo = (c && c.title) || ''; DK.sendingSay = text; dkDrawLine();
  // (a matter named, picked, or the page's own: sent there. None: the bot reads it, unless the person would
  // rather have such words only kept)
  // … and "keep it" picked by the person is kept, whatever a model would make of the words)
  // (… and a matter the words only name, on a page that is no matter's and with nothing picked: said so, since such words may be a page's name and no more)
  const j = await dkAct(to ? { do: 'say', id: to, text, named: !pick && !own } : store.get('deck.judge', true) && !pick ? { do: 'tell', text } : { do: 'idea', text });
  DK.sending = false;
  if (!j.ok) dkBack(back);
  const desk = dkSurfOn();  // (on the desk, what comes of the words is a card put on it; elsewhere, the strip above the line or the page itself)
  const line = desk && j.ok ? $('#dkLine').getBoundingClientRect() : null;  // (the card these words bring is seen to come from the line)
  if (j.ok && j.kind === 'say') { dkPendSet({ back, id: j.judged, text, matter: j.matter, why: j.why }); if (desk && j.matter) dkPush('m:' + j.matter, '', line); }
  if (j.ok && (j.kind === 'ask' || j.kind === 'work')) { if (desk) { DK.botOpen = j.ask; dkPush('bot', '', line); } else dkAnsOpen(j.ask); }
  if (j.ok && desk && !to && (!j.kind || j.kind === 'idea') && j.idea && !j.matter) dkPush('bot', '', line);  // (kept as a thought of no matter, by a model's reading or with none asked: it lies in the bot's card)
  if (j.ok && desk) dkFlockRelease();
  if (j.ok && j.kind === 'show') {
    // (the session of one matter: that session's own page, where the person goes on with it; a matter with none: the matter)
    const sess = j.card === 'sessions' && j.matter, to = sess ? (j.kept ? dkK(j.kept) : dkHref(j.matter)) : dkCardHref(j.card, j.matter, j.span), card = desk && !sess ? dkCardKey(to) : '';
    if (j.card === 'product' && j.matter) { if (j.page) dkProdPick(dkProdState(j.matter), j.page); dkLoadProd(j.matter, true); }  // (the page of it that was named; the pages are read anew: one may have come since)
    toast(tt(`调出了：${dkCardSay(j.card, j.matter, j.span)}${j.page ? ' · ' + j.page : ''}`, `Called up: ${dkCardSay(j.card, j.matter, j.span)}${j.page ? ' · ' + j.page : ''}`) + (j.note ? ' — ' + j.note : ''));
    if (card) dkPush(card, '', line); else if (location.hash !== to) location.hash = to;
  }
  if (j.ok) {
    // (the one picked was for these words: the line is its own again, unless more is written for that one by now)
    const was = dkLineOf(back.at.key);
    if (was.pick && dkLineKey(was.own, DK.lines.get(was.own)) === back.at.key && !wordsOf(back.at.key).trim()) DK.lines.delete(was.own);
    // (words that went into a session cannot be taken back: say where they went, every time)
    const went = (label, toName, more = {}) => { DK.sent.unshift({ at: Date.now() / 1000, text, label, to: toName, ...more }); DK.flash = Date.now(); };
    if (to && !j.kind) {  // (they went into its session: a reading of them by the bot (a page, a question, words shown before they go) is not that)
      went(j.how === 'start' ? tt('开了一条会话去做', 'A session was started for it') : tt('送进会话了', 'Typed into its session'), [c && c.title, j.session].filter(Boolean).join(' · '), { kept: j.kept, href: j.kept ? dkK(j.kept) : '' });
      if (desk) dkPush('m:' + to, '', line);  // (they lie in the matter's card, with what else was said to it today)
    }
    else if (!to && (!j.kind || j.kind === 'idea')) went(tt('先收着了', 'Kept as an idea'), j.matter && dkMatter(j.matter) ? dkMatter(j.matter).title : tt('还没归到哪件事', 'of no matter yet'), { href: '#/said', st: 'idea' });
    if (route.name === 'desk') dkDrawLive();
    if (to && !j.msg && !j.kind && route.name !== 'desk') toast(tt(`发给了 ${[c && c.title, j.session].filter(Boolean).join(' · ')}`, `Sent to ${[c && c.title, j.session].filter(Boolean).join(' · ')}`));
  }
  else if (j.kept && !j.msg) location.hash = dkK(j.kept);
  dkDrawLine();
}

// ---------- the desk ----------
// (wide enough for two columns: a thread pulled on the left brings what is on it to the right. Narrower: it opens in place)
const DKW = matchMedia('(min-width: 1040px)');
const dkWide = () => !phone() && DKW.matches;
DKW.addEventListener('change', () => { if (S && route.name === 'desk') { build(); render(); } });  // (the desk in a wide window is another page than the column of a narrow one)
const dkFoot = () => `<span>${tt('也可以直接说，或者点：', 'Say its name, or go to: ')}</span><a href="#/board">${tt('看板', 'Board')}</a><a href="#/said">${tt('说过的', 'Said')}</a><a href="#/mem">${tt('记住的', 'Remembered')}</a>${dkDocks().map(p => `<a href="${p.href}">${esc(tt(p.zh, p.en))}</a>`).join('')}<a href="#/model">${tt('后台', 'Back')}</a>`;
function dkBuildDesk() {
  if (dkWide()) return void ($('#view').innerHTML = dkFrame(`<div class="dk-cmd"><canvas class="dk-flock" id="dkFlock" aria-hidden="true"></canvas><canvas class="dk-flock top" id="dkFlockTop" aria-hidden="true"></canvas>
    <header class="dk-sky"><div class="dk-says" id="dkTop" aria-label="Bot"></div><div class="dk-liveband" id="dkLive" hidden></div></header>
    <div class="dk-surf" id="dkSurf" aria-label="${tt('台面', 'The desk')}"></div><nav class="dk-dock" id="dkDock" aria-label="${tt('可以调出来的', 'What can be called up')}"></nav></div>`));
  $('#view').innerHTML = dkFrame(`<div class="dk-bot"><div class="dk-liveband" id="dkLive" hidden></div><div class="dk-botc"><div class="dk-botl" id="dkBot"><header class="dk-says" id="dkHero" aria-label="Bot"></header>
    <section class="dk-threads" id="dkMatters" aria-label="${tt('事', 'Matters')}"></section>
    <nav class="dk-foot" aria-label="${tt('别的页面', 'Other pages')}">${dkFoot()}</nav></div>
    <aside class="dk-aux" id="dkAux" aria-live="polite"></aside></div></div>`);
}
// (a thread: one line that says there is more, and gives it where it stands when pulled. Nothing is listed that was not asked for)
function dkThread(key, head, body, cls = '', inline = true) {
  const open = DK.th.has(key);
  return `<div class="dk-pull ${cls}${open ? ' on' : ''}${inline ? '' : ' far'}"><button type="button" class="dk-pullh" data-dk-th="${esc(key)}" aria-expanded="${open}">${head}<span class="chev">${I.chev}</span></button>${open && inline ? `<div class="dk-pullb">${body()}</div>` : ''}</div>`;
}
// (a matter's thread pulled once: how it stands, its next step, what is open; and the ways further in)
function dkThreadHtml(c) {
  const v = dkV(c.id), stages = Object.fromEntries(c.bar || []), nxt = v && dkNextOf(v);
  const note = [c.ships && c.ahead ? tt(`${c.ahead} 个提交没发`, `${c.ahead} commits not released`) : '', stages.doing ? tt(`在做 ${stages.doing}`, `${stages.doing} under way`) : '', stages.wait ? tt(`等着 ${stages.wait}`, `${stages.wait} waiting`) : ''].filter(Boolean).join(' · ');
  return `<div class="dk-thl">${dkChip(c.st, tt(...DST[c.st]))}${dkBar(c.bar, c.ships) || ''}<small>${esc(note)}</small></div>${DKX.line(c)}
    ${nxt ? `<a class="dk-next st-${nxt[2]}" href="${nxt[3]}"><b>${nxt[0]}</b><span>${esc(nxt[1])}</span></a>` : ''}
    ${c.last ? `<div class="dk-thq">${tt('你上次说：', 'You last said: ')}${esc(c.last)}</div>` : ''}
    ${v ? v.open.slice(0, 3).map(p => `<a class="dk-thp" href="${dkHref(c.id)}/p/${encodeURIComponent(p.id)}"><span class="dk-chip st-sg-${p.stage}">${dkStageName(p.stage, v.ships)}</span><span class="w">${esc(p.title)}</span></a>`).join('') + (v.open.length > 3 ? `<a class="dk-thp more" href="${dkHref(c.id)}/board">${tt(`还有 ${v.open.length - 3} 个开着的部分`, `${v.open.length - 3} more open parts`)}</a>` : '') : ''}
    <div class="dk-acts"><a class="dk-btn key" href="${dkHref(c.id)}">${tt('打开这件事', 'Open this matter')}</a><a class="dk-btn" href="${dkHref(c.id)}/board">${tt('看板', 'Board')}</a><a class="dk-btn" href="#/sync/${encodeURIComponent(c.id)}">${tt('对齐', 'Align')}</a><a class="dk-btn" href="${dkHref(c.id)}/product">${tt('产品', 'Product')}</a><a class="dk-btn" href="${dkHref(c.id)}/pack">${tt('档案', 'Package')}</a>${c.kind === 'repo' ? `<a class="dk-btn" href="${dkHref(c.id)}/team">${tt('派一队', 'A team')}</a>` : ''}</div>`;
}
// (what the bot looked at before it decided, one word each, and what it said to the person: under the words it read)
const DLOOKED = { matters: ['所有事情', 'every matter'], matter: ['「{a}」的详情', '{a} in full'], pages: ['「{a}」的网页', 'where {a} can be seen'], sessions: ['会话', 'the sessions'],
  search: ['记录里的「{a}」', '“{a}” in the record'], remembered: ['定下的规则', 'what was settled'] };
function dkLooked(l, wrap = 'div') {
  if (!l || (!(l.steps || []).length && !l.note)) return '';
  const say = x => { const [zh, en] = DLOOKED[x.tool] || [x.tool, x.tool]; return tt(zh, en).replace('{a}', x.arg || ''); };
  const steps = [...new Set((l.steps || []).map(say))];
  return `<${wrap} class="dk-looked">${steps.length ? `<span class="q">${tt('查了：', 'Looked at: ')}${steps.map(x => `<i>${esc(x)}</i>`).join('')}</span>` : ''}${l.note ? `<span class="n">${esc(l.note)}</span>` : ''}</${wrap}>`;
}
function dkWordRow(w, withMatter = true) {
  const [zh, en, st] = DWST[w.st] || DWST.none, label = w.st === 'done' && !w.steps ? tt('答了', 'Answered') : tt(zh, en), m = w.matter && dkMatter(w.matter);
  if (w.held) return `<a class="dk-word" href="#/desk" data-dk-held="${esc(w.held)}" data-text="${esc(w.text)}" data-matter="${esc(w.matter)}" data-why="${esc(w.why || '')}">${dkDot('you')}<span class="b"><span class="t">${esc(w.text)}</span><span class="s">${dkChip('you', tt('还没发出', 'Not sent yet'))}<span class="w">${esc(tt(`判断是给 ${m ? m.title : '一件事'} 的，点这里定`, `Read as being for ${m ? m.title : 'a matter'}: click to settle`))}</span><time>${dkClock(w.at)}</time></span></span></a>`;
  if (w.show) { const [card, span] = String(w.card || '').split(':'); return `<a class="dk-word" href="${dkCardHref(card, w.matter, span)}">${dkDot('idle')}<span class="b"><span class="t">${esc(w.text)}</span><span class="s">${dkChip('idle', tt('调出来了', 'Called up'))}<span class="w">${esc(dkCardSay(card, w.matter, span))}</span><time>${dkClock(w.at)}</time></span>${dkLooked(w.looked, 'span')}</span></a>`; }
  if (w.work) return `<a class="dk-word" href="#/a/${esc(w.work)}">${dkDot(st)}<span class="b"><span class="t">${esc(w.text)}</span><span class="s">${dkChip(st, w.st === 'idea' ? tt('记着了', 'Kept') : label)}<span class="w">${esc(tt('没对上哪件事：查了记录', 'Fits no matter: worked out from the record'))}</span><time>${dkClock(w.at)}</time></span></span></a>`;
  const went = w.ask ? tt('读记录答的，没叫醒会话', 'Answered from the record; no session woken') : w.idea ? (m ? m.title : tt('想法 · 还没变成事', 'An idea, no matter yet')) : [withMatter && m ? m.title : '', w.session].filter(Boolean).join(' · ');
  const to = w.ask ? `#/a/${w.ask}` : w.idea ? (m ? dkHref(w.matter) : '#/said') : `${dkHref(w.matter)}/w/${encodeURIComponent(`${w.kept}.${w.seg}.${w.n}`)}`;
  const fresh = DK.flash && Date.now() - DK.flash < 3000 && w === ((DK.d || {}).today || [])[0];  // (the one just said: seen to have landed)
  return `<a class="dk-word${fresh ? ' new' : ''}" href="${to}">${dkDot(st)}<span class="b"><span class="t">${esc(w.text)}</span><span class="s">${dkChip(st, label)}<span class="w">${esc(went)}</span><time>${dkDay(w.at) === dkDay(Date.now() / 1000) ? '' : dkDate(w.at) + ' '}${dkClock(w.at)}</time></span></span></a>`;
}
function dkDrawDesk() {
  dkLoad();
  const d = DK.d;
  if (!d) { draw('dk-wait', [DK.err], () => { ($('#dkHero') || $('#dkTop')).innerHTML = `<div class="dk-wait">${DK.err ? tt('读不到数据，稍后再试', 'It could not be read; it is tried again shortly') : tt('读取中……', 'Loading…')}</div>`; }); return; }
  dkDrawLive();
  if ($('#dkSurf')) return dkDrawCmd(d);  // (a wide window: the desk with its piles of cards)
  const cards = d.cards, act = cards.filter(c => c.active), wide = dkWide(), th = [...DK.th];
  for (const k of th) if (k.startsWith('m:')) dkLoadM(k.slice(2));  // (a matter's thread that is pulled is kept as it now is)
  // (what is on each of the threads above the matters: only what is his to look at. What was decided for him is gone through under Align)
  const { lists, listed } = dkLists(d), hd = dkHead(d), go = hd.go;
  draw('dk-hero', [d.fresh, d.asks, d.fresh_n, go, Math.floor(hd.away / 600), th, wide, LANG, new Date().getHours()], () => {
    const wd = hd.k, part = '', head = hd.head;
    const rows = Object.entries(lists).filter(([, x]) => x[2].length).map(([key, x]) => dkThread(key, `${dkDot(x[1])}<b>${x[0]}</b><span class="n">${Math.max(x[4], x[2].length)}</span>`, () => listed(x), '', !wide)).join('');
    $('#dkHero').innerHTML = `<div class="k">${wd}${part}</div><h1>${esc(head)}</h1>${rows ? `<div class="dk-ths">${rows}</div>` : ''}`;
  });
  // (the matters: what waits on him first, then what moves, then what was just done, then the rest by when it last moved. A
  // few are shown; one whose thread is pulled stays in sight whatever becomes of it; the rest come when asked for)
  const rank = c => ({ you: 0, go: 1, done: 2 }[c.st] ?? 3), open = c => DK.th.has('m:' + c.id);
  const all = cards.slice().sort((a, b) => rank(a) - rank(b) || b.at - a.at), near = all.filter(c => c.active), few = wide ? 9 : 6;
  const shown = DK.rest.has('all') ? all : all.filter(c => open(c) || near.indexOf(c) > -1 && near.indexOf(c) < few);
  draw('dk-matters', [shown.map(c => [c.id, c.title, c.st, c.text, c.last, c.bar, c.ahead, Math.floor((d.now - c.at) / 3600)]), all.length, DK.rest.has('all'), th, wide, th.map(k => k.startsWith('m:') && [(DK.m[k.slice(2)] || {}).at, DKX.lineSig(k.slice(2))]), LANG], () => {
    const el = $('#dkMatters'), top = $('#dkBot') ? $('#dkBot').scrollTop : 0;
    const line = c => {
      const age = d.now - c.at, text = c.text || (c.last ? tt(`你上次说：${c.last}`, `You last said: ${c.last}`) : '');
      return dkThread('m:' + c.id, `${dkDot(c.st)}<b>${esc(c.title)}</b><span class="t">${esc(text)}</span><time>${age > 3600 ? dkDur(age) : tt('刚刚', 'now')}</time>`, () => dkThreadHtml(c), `mt st-${c.st}${c.st === 'idle' ? ' rest' : ''}`, !wide);
    };
    const rest = all.length - shown.length;
    el.innerHTML = `<h2 class="dk-h">${tt('事', 'Matters')}<small>${tt(`${near.length} 件这一周动过${go ? `，${go} 件正在动` : ''}`, `${near.length} moved this week${go ? `, ${go} moving now` : ''}`)}</small></h2>
      ${all.length ? `<div class="dk-sheet">${shown.map(line).join('')}${rest > 0 || DK.rest.has('all') && all.length > few ? `<button type="button" class="dk-pullh more" data-dk-rest="all"><b>${DK.rest.has('all') ? tt('只看最近的几件', 'Only the latest few') : tt(`另外 ${rest} 件`, `${rest} more`)}</b></button>` : ''}</div>`
        : `<div class="dk-none">${tt('还没有事。在一个项目文件夹里开一条会话、说一句话，它就出现在这里。', 'No matters yet. Start a session in a project folder and say something: it appears here.')}</div>`}`;
    if ($('#dkBot')) $('#dkBot').scrollTop = top;
  });
  // (the other column: what the pulled thread brings; with none pulled, or where threads open in place, what was said today)
  const key = wide ? th.find(k => k in lists && lists[k][2].length || k.startsWith('m:') && dkMatter(k.slice(2))) : '', m = key && key.startsWith('m:') ? dkMatter(key.slice(2)) : null;
  draw('dk-aux', [key || '', wide, m ? [m.id, m.title, m.st, m.text, m.last, m.bar, m.ahead, (DK.m[m.id] || {}).at, DKX.lineSig(m.id)] : key ? [lists[key][2], lists[key][4]] : [d.today.map(w => [w.kept, w.seg, w.n, w.idea, w.ask, w.held, w.show, w.st, w.matter, w.steps]), DK.th.has('today')], LANG], () => {
    const el = $('#dkAux'), body = el.querySelector('.dk-auxb'), top = body && el.dataset.key === (key || '') ? body.scrollTop : 0;
    const shut = `<button type="button" class="dk-ib" data-dk-th="${esc(key)}" aria-label="${tt('收起', 'Close')}" title="${tt('收起', 'Close')}">${DI.x}</button>`;
    if (m) el.innerHTML = `<div class="dk-auxh">${dkDot(m.st)}<h2>${esc(m.title)}</h2>${shut}</div><div class="dk-auxb">${m.text ? `<p class="dk-auxt">${esc(m.text)}</p>` : ''}${dkThreadHtml(m)}</div>`;
    else if (key) el.innerHTML = `<div class="dk-auxh">${dkDot(lists[key][1])}<h2>${lists[key][0]}</h2><span class="n">${Math.max(lists[key][4], lists[key][2].length)}</span>${shut}</div><div class="dk-auxb">${listed(lists[key])}</div>`;
    else {
      const more = wide || DK.th.has('today'), list = more ? d.today : d.today.slice(0, 3);
      el.innerHTML = `<div class="dk-auxh"><h2>${tt('今天你说的', 'What you said today')}</h2><span class="n">${d.today.length || ''}</span></div>
        <div class="dk-auxb"><div class="dk-words wide">${list.map(w => dkWordRow(w)).join('') || `<div class="dk-none">${tt('今天还没说过话。说的每一句，去了哪、后来怎么样，都列在这里。', 'Nothing said yet today. Each thing you say is listed here with where it went and what became of it.')}</div>`}</div>
        ${!wide && d.today.length > 3 ? `<button type="button" class="dk-lnk" data-dk-th="today">${more ? tt('只看最近 3 句', 'Only the latest 3') : tt(`更早的 ${d.today.length - 3} 句`, `${d.today.length - 3} earlier`)}</button>` : ''}</div>`;
    }
    el.dataset.key = key || '';
    if (el.querySelector('.dk-auxb')) el.querySelector('.dk-auxb').scrollTop = top;
  });
}

// ---------- what became of words said to the bot: a line drawn from the words to their end ----------
// Nothing said to the bot is left lying. Each sentence is followed step by step: what the bot took it for, what it
// looked through, what that connected it to, and where it ended: something found, something started, or a step that
// waits on the person. The steps are read from the record of the words (/api/ask) and from how the session they went
// to stands; none of them is kept by the page.
const DFATE = { found: ['找到了', 'Found', 'done'], done: ['交出去了', 'Handed on', 'done'], go: ['在办', 'Under way', 'go'], you: ['等你定', 'Yours to settle', 'you'], kept: ['只记着', 'Kept as a thought', 'idea'], off: ['放下了', 'Dropped', 'idle'], failed: ['没成', 'Failed', 'you'] };
function dkFate(v) {
  if (v.kind === 'show') return 'found';
  if (v.kind === 'say') return { judged: 'you', sending: 'go', sent: 'done', changed: 'done', kept: 'kept', dropped: 'off' }[v.state] || 'go';
  if (v.state === 'answering') return 'go';
  if (v.next) return { open: 'you', going: 'go', done: 'done', kept: 'kept', dropped: 'off' }[v.next.state] || 'you';
  return v.state === 'failed' ? 'failed' : 'found';
}
// (the word of today's list that these words became once they were in a session: by the session and the words themselves)
const dkSame = (a, b) => String(a || '').replace(/\s+/g, ' ').trim().slice(0, 200) === String(b || '').replace(/\s+/g, ' ').trim().slice(0, 200);
// (… and when: said in that session at the handing on or after it, the first such. Words said there before, alike or not, are other words)
function dkWordIn(words, kid, text, at) {
  const got = (words || []).filter(w => w.kept === kid && !w.idea && !w.ask && !w.work && !w.held && !w.show && dkSame(w.text, text) && (!at || (w.at || 0) >= at - 30));
  return got.sort((a, b) => (a.at || 0) - (b.at || 0))[0] || null;
}
const dkWordOf = (kid, text, at) => dkWordIn((DK.d || {}).today, kid, text, at);
// (how the session they went to stands now: the step the line goes on with)
function dkSesStep(kid, text, at) {
  const k = (S.kept || []).find(x => x.id === kid), s = k && k.live && (S.sessions || []).find(x => x.id === k.live), w = dkWordOf(kid, text, at);
  if (!kid) return null;
  const into = `<a class="dk-btn" href="${dkK(kid)}" data-dk-full>${tt('进入会话', 'Open the session')}</a>`;
  if (s && attention(s)) return { st: 'you', label: tt('会话停在一个提示上，等你回答', 'The session is stopped at a prompt: it waits on you'), text: s.needs_you || '', more: into };
  if (w && w.st === 'done') return { st: 'done', label: w.steps ? tt('做完了', 'Done') : tt('答了', 'Answered'), text: (s && s.summary) || '', more: `<a class="dk-btn" href="${dkHref(w.matter)}/w/${encodeURIComponent(`${w.kept}.${w.seg}.${w.n}`)}" data-dk-full>${tt('看这一轮', 'See the turn')}</a>${into}` };
  if (s && (s.state === 'working' || s.busy_back)) return { st: 'go', label: tt('会话在干活', 'The session is at work'), text: s.summary || '', more: into, since: s.since || s.at };
  if (w && DWST[w.st]) return { st: DWST[w.st][2], label: tt(DWST[w.st][0], DWST[w.st][1]), text: (s && s.summary) || '', more: into };
  if (s) return { st: 'idle', label: tt('会话停着', 'The session is still'), text: s.summary || '', more: into };
  return { st: 'idle', label: k ? tt('会话没在跑', 'The session is not running') : tt('会话刚开，还没认出来', 'The session has just begun'), text: '', more: k ? into : '' };
}
// (what changes in a line without its record changing: how the session stands)
function dkTraceLive(v) {
  const w = (v.went && v.went.kept && v.went) || (v.next && v.next.kept && v.next) || null, x = w && dkSesStep(w.kept, (v.next && v.next.prompt) || v.text, w.at);
  return x ? [x.st, x.label, x.text] : null;
}
function dkWhere(sel) {  // (where a session may begin on words: a matter's folder, or a folder of a workspace)
  const ms = ((DK.d || {}).cards || []).filter(c => c.active || c.id === sel);
  const places = (S.spaces || []).filter(w => !w.archived).flatMap(w => (w.places || []).filter(p => p.there).map(p => [p.path, `${w.name} · ${p.show}`]));
  return `<option value=""${sel ? '' : ' selected'}>${tt('在哪做……', 'Where…')}</option>${ms.length ? `<optgroup label="${tt('交给一件事（它的会话，或在它的文件夹里开一条）', 'A matter (its session, or a new one in its folder)')}">${ms.map(c => `<option value="m:${esc(c.id)}"${c.id === sel ? ' selected' : ''}>${esc(c.title)}</option>`).join('')}</optgroup>` : ''}
    ${places.length ? `<optgroup label="${tt('新开一件事：在这个文件夹里开一条会话', 'New work: a session started in this folder')}">${places.map(([p, say]) => `<option value="p:${esc(p)}">${esc(say)}</option>`).join('')}</optgroup>` : ''}`;
}
// (what the record was found to hold for words, as leaves on the step that looks: each joined to the line by a branch
// that draws itself. While they are being read, something runs along each branch into the line; once the answer is
// there, the ones it rests on stay, and how many more were read is said in a word)
function dkLeaves(v, reading) {
  const found = (v.found && v.found.length ? v.found : v.sources) || [], used = new Set((v.sources || []).map(x => x.id));
  const list = reading ? found.slice(0, 8) : (v.sources || []), more = reading ? found.length - list.length : found.filter(x => !used.has(x.id)).length;
  const was = DK.leafN[v.id] || 0;
  DK.leafN[v.id] = list.length;
  if (!list.length && more <= 0) return '';
  return `<div class="dk-fan${reading ? ' reading' : ''}">${list.map((x, i) => `<a class="dk-leaf${i >= was && reading ? ' new' : ''}" href="${dkSrcHref(x)}" style="--i:${Math.max(0, i - was)}" title="${esc(x.label || '')}"><svg class="w" viewBox="0 0 24 32" aria-hidden="true"><path d="M2 0 C2 17 7 16 23 16" pathLength="1"/>${reading ? `<circle r="1.7"><animateMotion dur="1.5s" begin="${((i * .37) % 1.5).toFixed(2)}s" repeatCount="indefinite" path="M23 16 C7 16 2 17 2 0"/></circle>` : ''}</svg><i>${esc(x.id.slice(1))}</i><span>${esc(dkSrcSay(x))}</span></a>`).join('')}${more > 0 ? `<span class="dk-leafmore">${reading ? tt(`还有 ${more} 条`, `${more} more`) : tt(`另外读了 ${more} 条，没用上`, `${more} more were read and not used`)}</span>` : ''}</div>`;
}
function dkTraceSteps(v) {
  const out = [], put = (st, label, text = '', more = '', x = {}) => out.push({ st, label, text, more, ...x });
  const name = id => (dkMatter(id) || {}).title || tt('一件事', 'a matter'), by = Object.fromEntries((v.sources || []).map(x => [x.id, x]));
  const went = (w, mid, text) => {
    put('done', w.how === 'start' ? tt('开了一条会话去做', 'A session was started for it') : tt('送进会话了', 'Typed into its session'), [mid && name(mid), w.session].filter(Boolean).join(' · '), '', { at: w.at });
    const s = dkSesStep(w.kept, text, w.at);
    if (s) out.push(s);
  };
  put('said', tt('你说', 'You said'), v.text, '', { at: v.at });
  if (v.kind === 'show') {
    const [card, span] = String(v.why || '').split(':');
    put('done', tt('调出来了', 'Called up'), dkCardSay(card, v.matter, span), `<a class="dk-btn" href="${dkCardHref(card, v.matter, span)}">${tt('再打开', 'Open it again')}</a>`);
  } else if (v.kind === 'say') {
    put('idle', tt('bot 读了：是给一件事的', 'The bot read it: for a matter'), name(v.matter) + (v.why ? ` · ${v.why}` : ''));
    if (v.state === 'judged') put('you', tt('还没发出，等你定', 'Not sent yet: yours to settle'), tt('发、改发给别的事、先收着，或者取消', 'Send it, send it elsewhere, keep it, or cancel'), `<button type="button" class="dk-btn key" data-dk-held="${esc(v.id)}" data-text="${esc(v.text)}" data-matter="${esc(v.matter)}" data-why="${esc(v.why || '')}">${tt('定一下', 'Settle it')}</button>`);
    else if (v.state === 'sending') put('go', tt('正在发', 'Sending'));
    else if (v.state === 'kept') put('idea', tt('你让它先收着', 'You had it kept'), '', `<a class="dk-btn" href="#/said">${tt('在说过的里看', 'See it under what you said')}</a>`);
    else if (v.state === 'dropped') put('idle', tt('你取消了', 'You cancelled it'));
    else if (v.went && v.went.kept) went(v.went, v.final || v.matter, v.text);
    else put('done', v.state === 'changed' ? tt('你改发给了', 'You sent it instead to') : tt('发出去了', 'Sent'), name(v.final || v.matter));
  } else {
    const ask = v.kind === 'ask', nx = v.next;
    put('idle', ask ? tt('bot 读了：是个问题', 'The bot read it: a question') : tt('bot 读了：没有对上哪件事', 'The bot read it: it fits no matter'), ask ? tt('读记录回答，不叫醒会话', 'Answered from the record; no session is woken') : tt('不放着：查记录，看它连着什么、下一步怎么办', 'Not left lying: the record is looked through for what it connects to and what to do next'));
    if (v.state === 'answering') { const f = (v.found || []).length; put('go', f ? tt(`找到 ${f} 条可能相关的，在读`, `${f} found that may bear on it: being read`) : tt('在查记录', 'Looking through the record'), f ? '' : tt('找相关的话、日报和任务', 'The words, reports and tasks that bear on it'), f ? dkLeaves(v, true) : '<span class="dk-dots"></span>', { seek: true }); }
    else {
      const n = (v.sources || []).length;
      if (v.state === 'failed') put('you', tt('没查成', 'It could not be worked out'), v.answer);
      else put(n ? 'done' : 'idle', n ? tt(`连到了 ${n} 条记录`, `Connected to ${n} in the record`) : tt('记录里没有相关的', 'Nothing in the record bears on it'), '', `${dkLeaves(v, false)}<div class="dk-ans-b">${dkAnsMd(v.answer, by)}${dkBlocksHtml(v.blocks, by)}</div>`);
      if (nx && nx.do === 'team' && (nx.state === 'open' || (DK.nextOpen.has(v.id) && ['kept', 'dropped'].includes(nx.state)))) {
        put('you', tt('下一步：派一队，等你定', 'Next: a team, yours to settle'), tt('先由一个 agent 读代码、分工；每一块由一个 agent 在自己的 worktree 里做，合并前在合并后的代码上跑检查，过了才合；全部合进去后再由一个 agent 验收。', 'One agent reads the code and splits the work; each piece is done by an agent in a worktree of its own and merged only when the check passes on the merged tree; once all are in, one agent accepts the result.'), dkTeamDraft(v, nx, DK.nexting === v.id));
      } else if (nx && (nx.state === 'open' || (DK.nextOpen.has(v.id) && ['kept', 'dropped'].includes(nx.state)))) {
        const busy = DK.nexting === v.id;
        put('you', tt('下一步，等你定', 'The next step is yours'), nx.maybe ? tt('上次点了「开始做」之后没有记下结果（deck 当时停了或出了错），这句话可能已经发出去了。先到那件事的会话里看一眼，再决定要不要再发。', 'The last time this was begun, what became of it was not written down (the deck stopped, or failed): the words may have gone. Look in that matter’s session before sending them again.') : nx.why || '', `<div class="dk-nextf"><label class="dk-hide" for="dkNx-${esc(v.id)}">${tt('交给 agent 的话', 'What the agent is told')}</label>
          <textarea class="dk-area" id="dkNx-${esc(v.id)}" data-dk-nexttext rows="2"${busy ? ' disabled' : ''}>${esc(nx.prompt || v.text)}</textarea>
          <div class="r"><select class="dk-sel" data-dk-nextto aria-label="${tt('在哪做', 'Where')}"${busy ? ' disabled' : ''}>${dkWhere(nx.matter)}</select>
            <button type="button" class="dk-btn key" data-dk-next="go" data-ask="${esc(v.id)}"${busy ? ' disabled' : ''}>${busy ? tt('正在交出去……', 'Handing it on…') : nx.maybe ? tt('再发一次', 'Send it again') : tt('开始做', 'Begin')}</button>
            ${nx.state === 'open' ? `<button type="button" class="dk-btn" data-dk-next="keep" data-ask="${esc(v.id)}"${busy ? ' disabled' : ''}>${tt('只记着', 'Only keep it')}</button><button type="button" class="dk-btn" data-dk-next="drop" data-ask="${esc(v.id)}"${busy ? ' disabled' : ''}>${tt('放下', 'Drop it')}</button>` : ''}</div></div>`);
      } else if (nx && nx.state === 'going') put('go', tt('正在交出去', 'Handing it on'));
      else if (nx && nx.state === 'done' && nx.do === 'team') put('done', tt('派出去了', 'The team is on it'), `${tt(`${nx.n || ''} 个 agent`, `${nx.n || ''} agents`)} · ${name(nx.matter)}`, `<a class="dk-btn" href="${dkHref(nx.matter)}/team/${esc(nx.team || '')}">${tt('看这一队', 'See the team')}</a>`, { at: nx.at });
      else if (nx && nx.state === 'done') { if (nx.kept) went(nx, nx.matter, nx.prompt); else put('done', tt('交出去了', 'Handed on'), nx.matter ? name(nx.matter) : ''); }
      else if (nx) put(nx.state === 'kept' ? 'idea' : 'idle', nx.state === 'kept' ? tt('记着了：一个想法，没有要做的', 'Kept: a thought, with nothing to be done') : tt('放下了', 'Dropped'), nx.matter ? tt(`和 ${name(nx.matter)} 有关`, `It bears on ${name(nx.matter)}`) : (nx.why || ''), `<button type="button" class="dk-btn" data-dk-nextopen="${esc(v.id)}">${tt('还是要做', 'Have it done after all')}</button>`);
    }
  }
  return out;
}
function dkTraceHtml(key, steps) {
  const was = DK.traceN[key] ?? steps.length;
  DK.traceN[key] = steps.length;
  return `<ol class="dk-trace">${steps.map((x, i) => `<li class="st-${x.st}${x.seek ? ' seek' : ''}${i >= was ? ' new' : ''}${i === steps.length - 1 ? ' last' : ''}" style="--i:${i}"><i class="nd" aria-hidden="true"></i><div class="b"><div class="l"><b>${x.label}</b>${x.since ? `<time data-dk-since="${Number(x.since)}">${dkTicks(x.since)}</time>` : x.at ? `<time>${dkClock(x.at)}</time>` : ''}</div>${x.text ? `<div class="t">${esc(x.text)}</div>` : ''}${x.more ? `<div class="dk-tm">${x.more}</div>` : ''}</div></li>`).join('')}</ol>`;
}
async function dkNextDo(el) {
  const box = el.closest('.dk-sc, .dk-ans'), id = el.dataset.ask, how = el.dataset.dkNext;
  if (DK.nexting || !id) return;
  const sel = box && box.querySelector('[data-dk-nextto]'), ta = box && box.querySelector('[data-dk-nexttext]'), to = sel ? sel.value : '';
  const tn = box && box.querySelector('[data-dk-nextn]'), tc = box && box.querySelector('[data-dk-nextcheck]');
  if (how === 'go' && tn) {  // (a team: the repository, the goal, how many, the check)
    if (!to) return toast(tt('先选在哪个仓库：一件有仓库的事', 'Pick the repository first: a matter with one'), false);
    if (ta && !ta.value.trim()) return toast(tt('先写要这一队做成什么', 'Write what the team is to do first'), false);
    if (!tc.value.trim()) return toast(tt('要给一条检查命令：每次合并前都在合并后的代码上跑它，过了才合', 'A check is needed: it is run on the merged tree before each merge, and only what passes is merged'), false);
    DK.nexting = id; render();
    const mid = to.slice(2), j = await dkAct({ do: 'next', ask: id, how, matter: mid, text: ta.value.trim(), n: Number(tn.value), check: tc.value.trim() }, true);
    DK.nexting = '';
    if (j.ok) {
      DK.nextOpen.delete(id); delete DK.team[mid];
      if (dkSurfOn()) dkPush('team:' + mid, box && box.dataset.card ? box.dataset.card : '', el.getBoundingClientRect());
      else location.hash = `${dkHref(mid)}/team/${j.team || ''}`;
    } else toast(j.msg || tt('没派成', 'The team was not started'), false);
    dkAskLoad(id, true); render();
    return;
  }
  if (how === 'go' && !to) return toast(tt('先选在哪做：一件事，或者一个文件夹', 'Pick where first: a matter, or a folder'), false);
  if (how === 'go' && ta && !ta.value.trim()) return toast(tt('先写要交给它的话', 'Write what it is to be told first'), false);
  DK.nexting = id; render();
  const j = await dkAct({ do: 'next', ask: id, how, ...(how === 'go' ? { matter: to.startsWith('m:') ? to.slice(2) : '', place: to.startsWith('p:') ? to.slice(2) : '', text: ta ? ta.value.trim() : '' } : {}) }, true);
  DK.nexting = '';
  if (j.ok) DK.nextOpen.delete(id); else toast((j.msg || tt('没做成', 'It was not done')), false);
  const page = j.ok && how === 'go' && dkSurfOn() && (((DK.asks[id] || {}).v || {}).blocks || []).find(b => b && b.kind === 'page' && typeof b.url === 'string');
  if (page && dkKey('web:' + page.url)) dkPush('web:' + page.url, box && box.dataset.card ? box.dataset.card : '', el.getBoundingClientRect());
  if (j.ok && how === 'go') { DK.sent.unshift({ at: Date.now() / 1000, text: ta ? ta.value.trim() : '', label: j.how === 'start' ? tt('开了一条会话去做', 'A session was started for it') : tt('送进会话了', 'Typed into its session'), to: j.session || '', kept: j.kept, href: j.kept ? dkK(j.kept) : '' }); DK.flash = Date.now(); }
  dkAskLoad(id, true); render();
}

// ---------- the flock: starlings in flight behind the desk ----------
// Sturnus is the starling, and starlings fly as one. Behind the desk a flock is in flight: a few hundred birds, each
// drawn as the stroke of its own way through the air, long where it is fast and gone where it has been, so that what is
// seen is the flight itself: bands of strokes that sweep across the sky, bank, fold over one another and part. In the
// page's own ink and nothing else: no colour, no shade, no light of its own. Its sheet is the whole window, so that it
// comes in over the window's edge and not over the edge of some box. It flies behind the cards (they cover it) and under
// the bar and the line, and is seen in the sky above the cards and in the gaps between. It answers to what goes on: an easy cruise while nothing
// does, faster, closer and more of them the more sessions are at work; it swerves round the pointer when that moves
// through the open sky. What is said at the line is let go as a few birds that rise and join it, and the flock
// quickens for a moment; while the bot looks through the record for words, birds come down, one after another, to the
// step that is looking, and a ring opens where each lands (those few are drawn above the cards). No click is taken;
// nothing is drawn for one who asked their machine for less motion or switched it off (Settings → Display).
// A picture is taken thirty times a second and no more, on a screen of any pace: everything behind glass is blurred
// anew with each. The flight itself goes in steps of a sixtieth of a second, as many to a picture as have passed, so
// that it is as quick on every screen and with every number of pictures.
const FL = { cv: null, cx: null, top: null, tx: null, w: 0, h: 0, P: [], L: [], D: [], rings: [], calm: null, roof: 0, sky: 120, raf: 0, f: 0, energy: 0, ink: '#000', extra: 0, kick: 0, fit: 1, slow: 0, last: 0, owed: 0, dirty: false, px: -1e4, py: -1e4, pt: 0 };
const FL_TAIL = 16;  // (the places a bird's stroke goes back through: where it was at each of its last few moments)
const FL_STEP = 1000 / 60, FL_WAIT = 26, FL_APART = 31;  // (one step of the flight; how long after a picture the browser is asked for the next, which comes with the screen's next turn; and how far apart two are at least: every second turn at 60 a second, every fourth at 120, every fifth at 144)
const FL_MOST = 5;  // (steps to one picture at most: a machine that needs more for each has fewer birds to draw)
const dkFlockOn = () => !dkStill() && store.get('deck.flock', true);
function dkFlockStart() {
  const cv = $('#dkFlock'), top = $('#dkFlockTop');
  if (!cv || !dkFlockOn()) { if (cv) cv.hidden = true; if (top) top.hidden = true; return; }
  cv.hidden = false; if (top) top.hidden = false;
  if (FL.cv !== cv) { FL.cv = cv; FL.cx = cv.getContext('2d'); FL.top = top || null; FL.tx = top ? top.getContext('2d') : null; FL.P = []; FL.D = []; FL.rings = []; FL.L = []; FL.w = 0; FL.dpr = 0; FL.last = 0; }
  if (!FL.cx) { FL.cv = null; cv.hidden = true; if (top) top.hidden = true; return; }  // (a browser that gives no surface to draw on: no flock)
  if (!FL.raf) FL.raf = requestAnimationFrame(dkFlockTick);
}
function dkFlockFit() {
  const dpr = Math.min(2, window.devicePixelRatio || 1);
  FL.w = FL.cv.clientWidth; FL.h = FL.cv.clientHeight; FL.dpr = window.devicePixelRatio || 1;
  for (const [c, g] of [[FL.cv, FL.cx], [FL.top, FL.tx]]) if (c && g) { c.width = Math.round(FL.w * dpr); c.height = Math.round(FL.h * dpr); g.setTransform(dpr, 0, 0, dpr, 0, 0); }
  dkFlockInk();
}
function dkFlockInk() {
  FL.ink = getComputedStyle(FL.cv).color;
  // (what is written in the sky is read through the flock: there it is drawn fainter)
  const b = FL.cv.getBoundingClientRect(), h1 = document.querySelector('#dkTop h1'), r = h1 && h1.getBoundingClientRect(), sky = document.querySelector('.dk-sky'), k = sky && sky.getBoundingClientRect(), bar = document.querySelector('.dk-bar'), u = bar && bar.getBoundingClientRect();
  FL.calm = r && r.width ? { x: r.left - b.left - 14, y: r.top - b.top - 22, w: r.width + 28, h: r.height + 34 } : null;
  // (the sheet is the whole window; the open sky is the part of it between the bar and the cards: where it begins, and where it ends)
  FL.roof = u && u.height ? Math.max(0, u.bottom - b.top) : 0;
  FL.sky = k && k.height ? Math.max(FL.roof + 70, k.bottom - b.top) : FL.roof + 120;
}
// (a flock's way: wide sweeps from one side of the window to the other and out past its edge, where it turns unseen and comes
// back: what is seen of it is always in full flight. High in the sky, and now and then down behind the cards and up again)
function dkFlockLead(l, t) {
  const at = tt => {
    const dip = Math.max(0, Math.sin(tt * l.c * .29 + l.r) - .8) / .2;
    return [FL.w * (.5 + l.rx * Math.sin(tt * l.a + l.p) * (.82 + .18 * Math.cos(tt * l.b + l.q))), FL.roof + (FL.sky - FL.roof) * (.52 + .3 * Math.sin(tt * l.c + l.r)) + dip * dip * FL.h * .46];
  };
  const [x, y] = at(t), [x2, y2] = at(t + 16), dx = x2 - x, dy = y2 - y, d = Math.hypot(dx, dy) || 1;
  l.x = x; l.y = y; l.vx = dx; l.vy = dy;                                      // (how far it goes in one frame)
  l.hx += (dx / d - l.hx) * .08; l.hy += (dy / d - l.hy) * .08;                // (the way it heads: turned smoothly, as a flock banks)
}
const dkFlockBird = (k, x, y, vx = 0, vy = 0) => { const a = Math.random() * 6.283, r = Math.pow(Math.random(), .7), tail = new Float32Array(FL_TAIL * 2); for (let i = 0; i < FL_TAIL; i++) { tail[i * 2] = x; tail[i * 2 + 1] = y; } return { k, x, y, vx, vy, u: Math.cos(a) * r, v: Math.sin(a) * r, s: Math.random(), tail, n: 0, life: 0 }; };
// (what was said is let go at the line: a few birds rise from it, above the cards, and join the flock, which quickens for a moment)
function dkFlockRelease() {
  const line = $('#dkLine');
  if (!FL.cv || !FL.raf || !line) return;
  const b = FL.cv.getBoundingClientRect(), r = line.getBoundingClientRect();
  for (let i = 0; i < 7; i++) FL.D.push({ x: r.left - b.left + r.width * (.2 + Math.random() * .6), y: r.top - b.top, vx: (Math.random() - .5) * 2.6, vy: -3.4 - Math.random() * 2.4, to: null, trail: [], life: 0 });
  FL.extra = Math.min(40, FL.extra + 10); FL.kick = 1;
}
// (a bird comes down to a place on the page: the one of the flock nearest it)
function dkFlockDive(el) {
  if (!FL.cv || !FL.raf || !el || !el.isConnected || FL.D.length > 24) return;
  const b = FL.cv.getBoundingClientRect(), r = el.getBoundingClientRect(), to = { x: r.left - b.left + r.width / 2, y: r.top - b.top + r.height / 2 };
  let best = -1, d2 = Infinity;
  for (let i = 0; i < FL.P.length; i++) { const o = FL.P[i], d = (o.x - to.x) ** 2 + (o.y - to.y) ** 2; if (d < d2) { d2 = d; best = i; } }
  if (best < 0) return;
  const o = FL.P.splice(best, 1)[0];
  FL.D.push({ x: o.x, y: o.y, vx: o.vx, vy: o.vy, to, trail: [], life: 0 });
}
// (the pointer moving through the open sky: the flock swerves round it)
document.addEventListener('mousemove', e => { if (!FL.raf || !FL.cv) return; const b = FL.cv.getBoundingClientRect(); FL.px = e.clientX - b.left; FL.py = e.clientY - b.top; FL.pt = performance.now(); }, { passive: true });
function dkFlockTick(t = performance.now()) {
  FL.raf = 0;
  const cv = FL.cv;
  if (!cv || !cv.isConnected || !dkSurfOn() || !dkFlockOn()) { FL.cv = null; return; }  // (off the desk: nothing runs. The desk starts it again)
  if (FL.last && t > FL.last && t - FL.last < FL_APART) { FL.raf = requestAnimationFrame(dkFlockTick); return; }  // (a turn too soon)
  FL.raf = setTimeout(() => requestAnimationFrame(dkFlockTick), FL_WAIT);
  FL.f++;
  if (document.hidden) return;
  if (cv.clientWidth !== FL.w || cv.clientHeight !== FL.h || (window.devicePixelRatio || 1) !== FL.dpr) dkFlockFit();  // (the window resized, or moved to a screen of another density)
  if (FL.f % 30 === 1) dkFlockInk();
  if (!FL.w || !FL.h) return;
  const tight = Math.min(6, FL.energy) / 6, gone = FL.last ? Math.max(0, t - FL.last) : FL_STEP;
  // (a machine that cannot keep up gets fewer birds, not a slower page)
  if (FL.last) { FL.slow = FL.slow * .9 + (gone > (FL_MOST - 1) * FL_STEP + 2 ? 1 : 0) * .1; if (FL.slow > .4 && FL.fit > .35) { FL.fit *= .85; FL.slow = 0; } }
  FL.last = t;
  if (FL.f % 150 === 0 && FL.extra) FL.extra--;
  // (what does not make a whole step is kept for the next picture; after a long stop it goes on from where it was)
  FL.owed = Math.min(FL_MOST, FL.owed + gone / FL_STEP);
  for (; FL.owed >= 1; FL.owed--) dkFlockStep(t, tight);
  dkFlockDraw(tight);
}
// (one step of the flight: a sixtieth of a second)
function dkFlockStep(t, tight) {
  const P = FL.P, D = FL.D;
  FL.kick *= .985;
  const pace = .72 + .5 * tight + .55 * FL.kick;  // (how fast its time runs: an easy cruise, quicker with work, quickest just after something was said)
  FL.clock = (FL.clock || t) + FL_STEP * pace;
  if (!FL.L.length) for (let i = 0; i < 2; i++) FL.L.push({ a: .00047 + i * .00013, b: .00019 + i * .00007, c: .00061 + i * .00023, p: i * 2.6 + Math.random(), q: i * 1.3 + Math.random(), r: i * 2.9 + Math.random() * 2, rx: .74 - i * .07, ph: i * 2, x: 0, y: 0, vx: 0, vy: 0, hx: 1, hy: 0 });
  for (const l of FL.L) dkFlockLead(l, FL.clock);
  // (how many: by the room there is, and by how much goes on)
  const want = Math.round(Math.max(240, Math.min(640, FL.w / 2.7)) * (.74 + .26 * tight) * FL.fit) + FL.extra * 2;
  for (let i = 0; i < 6 && P.length < want; i++) { const k = Math.floor(Math.random() * FL.L.length), l = FL.L[k]; P.push(dkFlockBird(k, l.x - l.hx * 260 * Math.random() + (Math.random() - .5) * 80, l.y - l.hy * 80 * Math.random() + (Math.random() - .5) * 60, l.vx, l.vy)); }
  if (P.length > want + 6) P.splice(Math.floor(Math.random() * P.length), 3);
  // (each bird has a place of its own in its flock: far along the way the flock goes and close across it, the whole band
  // bending as a wave runs down its length. It flies with the flock and for its place in it; the air turns it a little;
  // and where the pointer has just moved it swerves round)
  const R = (118 - 34 * tight) * Math.min(1.3, Math.max(.72, FL.w / 1300)), pull = .012 + .01 * tight, flow = .09 + .05 * tight, turn = .0021 * pace, cs = Math.cos(turn), sn = Math.sin(turn);
  const near = t - FL.pt < 1500, tc = FL.clock;
  for (let i = 0; i < P.length; i++) {
    const o = P[i], l = FL.L[o.k];
    o.life++;
    const u = o.u * cs - o.v * sn, v = o.u * sn + o.v * cs;
    o.u = u; o.v = v;
    const along = u * R * 2.7, across = v * R * .3 + Math.sin(u * 2.4 - tc * .0016 + l.ph) * R * .26;
    const tx = l.x + along * l.hx - across * l.hy, ty = l.y + along * l.hy + across * l.hx;
    const a = Math.sin(o.x * .0058 + tc * .00042) * 1.6 + Math.cos(o.y * .0071 - tc * .00033) * 1.8 + o.s * 6.283;
    let ax = (tx - o.x) * pull + Math.cos(a) * flow, ay = (ty - o.y) * pull + Math.sin(a) * flow;
    if (near) { const dx = o.x - FL.px, dy = o.y - FL.py, d2 = dx * dx + dy * dy; if (d2 < 19600 && d2 > 1) { const d = Math.sqrt(d2), f = (1 - d / 140) * 1.5; ax += (dx / d - dy / d * .8) * f; ay += (dy / d + dx / d * .8) * f; } }
    // (it keeps the flock's own speed and heading, and the rest is what it adds of its own)
    o.vx += (l.vx * pace - o.vx) * .09 + ax; o.vy += (l.vy * pace - o.vy) * .09 + ay;
    o.vx *= .965; o.vy *= .965;
    o.x += o.vx; o.y += o.vy;
    o.n = (o.n + 1) % FL_TAIL; o.tail[o.n * 2] = o.x; o.tail[o.n * 2 + 1] = o.y;
  }
  // (flocks that meet pass birds to one another)
  for (let n = Math.max(1, P.length >> 7); n > 0 && P.length; n--) {
    const o = P[Math.floor(Math.random() * P.length)], k = Math.floor(Math.random() * FL.L.length), l = FL.L[k];
    if (k !== o.k && (o.x - l.x) ** 2 + (o.y - l.y) ** 2 < R * R * 2.2) o.k = k;
  }
  // ---- the few that are on an errand, above the cards: let go at the line, or coming down to a step that is looking
  if (!FL.tx) { for (const o of D.splice(0)) P.push(dkFlockBird(0, o.x, o.y, o.vx, o.vy)); return; }
  for (let i = 0; i < D.length; i++) {
    const o = D[i];
    o.life++;
    o.trail.push(o.x, o.y); if (o.trail.length > 22) o.trail.splice(0, 2);
    if (o.to) {  // (on its way down: straight, quickening, gone when it is there, where a ring opens)
      const dx = o.to.x - o.x, dy = o.to.y - o.y, d = Math.hypot(dx, dy) || 1, sp = Math.min(12, 4 + o.life * .24);
      if (d < 10 || o.life > 400) { FL.rings.push({ x: o.to.x, y: o.to.y, n: 0 }); D.splice(i--, 1); continue; }
      o.vx += (dx / d * sp - o.vx) * .14; o.vy += (dy / d * sp - o.vy) * .14;
    } else {  // (let go: it rises, slows, and is one of the flock once it is up in the sky)
      const l = FL.L[i % FL.L.length];
      o.vx += (l.x - o.x) * .0009; o.vy += (l.y - o.y) * .0011; o.vx *= .985; o.vy *= .985;
      if (o.life > 46 && (o.y < FL.sky + 40 || o.life > 160)) { P.push(dkFlockBird(i % FL.L.length, o.x, o.y, o.vx, o.vy)); D.splice(i--, 1); continue; }
    }
    o.x += o.vx; o.y += o.vy;
  }
  for (let i = 0; i < FL.rings.length; i++) if (++FL.rings[i].n > 28) FL.rings.splice(i--, 1);
}
function dkFlockDraw(tight) {
  // ---- each bird's stroke in three parts, the part it has just flown the darkest and widest, all birds' parts of a kind in one go
  const g = FL.cx, calm = FL.calm, P = FL.P;
  g.clearRect(0, 0, FL.w, FL.h);
  g.strokeStyle = FL.ink; g.lineCap = 'round'; g.lineJoin = 'round';
  const cut = [[FL_TAIL - 1, 10, .055, .75], [10, 4, .15, 1], [4, 0, .4, 1.4]];  // (from how many moments ago to how many; how dark; how wide)
  for (const [from, to, alpha, width] of cut) {
    g.globalAlpha = alpha * (.8 + .2 * tight); g.lineWidth = width;
    g.beginPath();
    for (const o of P) {
      if (o.life < FL_TAIL || (to < 10 && calm && o.x > calm.x && o.x < calm.x + calm.w && o.y > calm.y && o.y < calm.y + calm.h)) continue;  // (over what is written: only the faintest of its stroke)
      for (let j = from; j >= to; j--) { const q = ((o.n - j) % FL_TAIL + FL_TAIL) % FL_TAIL * 2; if (j === from) g.moveTo(o.tail[q], o.tail[q + 1]); else g.lineTo(o.tail[q], o.tail[q + 1]); }
    }
    g.stroke();
  }
  g.globalAlpha = 1;
  // ---- and the few on an errand, on the sheet above the cards
  const x = FL.tx, D = FL.D;
  if (!x) return;
  if (!D.length && !FL.rings.length) { if (FL.dirty) { x.clearRect(0, 0, FL.w, FL.h); FL.dirty = false; } return; }  // (nothing on an errand: the sheet above the cards is clear, and is left alone)
  x.clearRect(0, 0, FL.w, FL.h); FL.dirty = true;
  x.strokeStyle = FL.ink; x.fillStyle = FL.ink; x.lineCap = 'round'; x.lineJoin = 'round';
  for (const o of D) {
    const n = o.trail.length;
    for (let j = 2; j < n; j += 2) { x.globalAlpha = .55 * (j / n) * Math.min(1, o.life / 10); x.lineWidth = .6 + 1.2 * (j / n); x.beginPath(); x.moveTo(o.trail[j - 2], o.trail[j - 1]); x.lineTo(o.trail[j], o.trail[j + 1]); x.stroke(); }
    x.globalAlpha = .8; x.beginPath(); x.arc(o.x, o.y, 1.4, 0, 6.283); x.fill();
  }
  for (const r of FL.rings) {
    const k = r.n / 28;
    x.globalAlpha = .4 * (1 - k) * (1 - k); x.lineWidth = 1.1; x.beginPath(); x.arc(r.x, r.y, 3 + 16 * (1 - (1 - k) * (1 - k)), 0, 6.283); x.stroke();
  }
  x.globalAlpha = 1;
}
// (while a step is looking through the record, a bird comes down to it every little while)
setInterval(() => { if (FL.raf && !document.hidden) for (const nd of document.querySelectorAll('#dkSurf .dk-sc:not([hidden]) .dk-trace li.seek .nd')) dkFlockDive(nd); }, 420);
// ---------- a web page in a card: asked for once it answers and lets itself be shown inside; until then, why not ----------
DK.web = {};
function dkWebState(url) { return DK.web[url] || (DK.web[url] = { v: null, at: 0, busy: false }); }
async function dkWebProbe(url, force) {
  const c = dkWebState(url);
  if (c.busy || document.hidden || (!force && Date.now() - c.at < (c.v && c.v.ok ? 120000 : 4000))) return;  // (one that does not answer is tried again every few seconds: it is shown the moment it is up)
  c.busy = true;
  try { c.v = (await dkGet(`/api/web?url=${encodeURIComponent(url)}&from=${encodeURIComponent(location.origin)}`)) || c.v; } catch {}
  c.at = Date.now(); c.busy = false;
  // (a page of the deck's machine, seen from elsewhere, that the deck can pass on: it is asked to, by itself and once; not one the person said to stop passing on)
  if (dkFar(url) && c.v && c.v.relay === 'can' && !c.v.through && !c.tried && !dkRelayStopped(url)) dkRelay(url, true);
  if (dkOn()) render();
}
// (which pages the person said not to pass on, in this browser: by scheme, host and port)
const dkRelayKey = url => { try { return new URL(url).origin; } catch { return ''; } };
const dkRelayStopped = url => (v => Array.isArray(v) && v.includes(dkRelayKey(url)))(store.get('deck.dkNoRelay', []));
async function dkRelay(url, on) {
  const c = dkWebState(url), was = (v => (Array.isArray(v) ? v.filter(x => typeof x === 'string' && x !== dkRelayKey(url)) : []))(store.get('deck.dkNoRelay', []));
  if (c.relaying) return;
  store.set('deck.dkNoRelay', (on ? was : [...was, dkRelayKey(url)]).slice(-40));
  c.relaying = true; c.tried = true; c.relayErr = '';
  if (!on && c.v) c.v = { ...c.v, through: '', mine: false, relay: 'can' };  // (no longer passed on: the page is taken out of its card first, so that it is not asked for once more by a way that is just being closed)
  if (dkOn()) render();
  const j = await dkAct({ do: 'relay', url, on, from: location.origin }, true);
  c.relaying = false; c.relayErr = j.ok ? '' : j.msg || tt('没有转成', 'Not passed on');
  dkWebProbe(url, true);
}
// (ASK: this address is not to be loaded yet, with the words and the buttons that say why: nothing is asked of it, not
// even whether it answers. Whether that is so is not this function's to remember: it is told every time)
// (whether a page answers and lets itself be shown here: as the deck found it for this browser's address for the deck; or,
// for a page that comes by the deck's passing on, for any address of the deck's, as the passing on says who the deck is)
function dkWebOk(url) { const v = dkWebState(url).v; return !!(v && (v.ok || (v.own && dkFar(url) && dkWebSrc(url)))); }
function dkWebMount(body, url, more = '', lead = '', ask = '') {
  if (!ask && briefHolds(url)) ask = briefFrame(url);
  const bar = dkProdBar(url), src = dkWebSrc(url), far = dkFar(url), c = dkWebState(url), v = c.v, k = JSON.stringify(['web', url, bar, src, v && [v.ok, v.own, v.why, v.relay, v.mine], c.relaying, c.tried, more, lead, ask, LANG]);
  if ((!bar || far) && !ask) dkWebProbe(url);  // (a page of the deck's machine seen from elsewhere: asked about all the same, as the answer says by which way it comes)
  if (body._sig === k) return;
  body._sig = k;
  if (ask) return void (body.innerHTML = `<div class="dk-cprod"><div class="u">${lead}<span class="a" title="${esc(url)}">${esc(url)}</span><span class="acts">${more}</span></div><div class="dk-webwait ask">${ask}</div></div>`);
  const why = bar || (!v || dkWebOk(url) ? '' : v.why === 'down' ? tt('这个地址现在连不上：那边的服务可能还没起来。起来了这里自己会显示。', 'Nothing answers at this address now: what serves it may not be up yet. It is shown here by itself once it is.')
    : v.why === 'framing' ? tt('这个网站不让别的页面把它嵌进来。用「新窗口打开」。', 'This site does not let itself be shown inside another page. Open it in a new window.')
    : v.why === 'cert' ? tt('这个网站的证书浏览器不认，这里显示不了。用「新窗口打开」。', 'A browser does not take this site’s certificate, so it cannot be shown here. Open it in a new window.') : tt('这不是一个完整的网址。', 'This is not a whole address.'));
  const out = dkWebOut(url), tip = (zh, en) => `title="${tt(zh, en)}" aria-label="${tt(zh, en)}"`;
  // (passed on: said by a small mark, which is also where it is stopped; then again, and in a window of its own. In a narrow card the mark keeps its sign and loses its words)
  const way = far && src ? `<span class="thru${v && v.mine ? '' : ' theirs'}" title="${esc(src)}">${DI.way}<i>${v && v.mine ? tt('经 Sturnus 转过来', 'passed on by Sturnus') : tt('经 Tailscale', 'by way of Tailscale')}</i>${v && v.mine ? `<button type="button" data-dk-relayoff="${esc(url)}" ${tip('不再转', 'Stop passing it on')}>${DI.x}</button>` : ''}</span>` : '';
  body.innerHTML = `<div class="dk-cprod"><div class="u">${lead}<span class="a" title="${esc(url)}">${esc(url)}</span><span class="acts">${way}<button type="button" class="dk-ib" data-dk-webre="${esc(url)}" ${tip('刷新', 'Reload')}>${DI.again}</button>${out ? `<a class="dk-ib" href="${esc(out)}" target="_blank" rel="noopener noreferrer" ${tip('新窗口打开', 'Open in a new window')}>${DI.win}</a>` : ''}${more}</span></div>
    ${why ? `<div class="dk-webwait${v && v.why === 'down' && !bar ? ' down' : ''}"><i class="dk-ping" aria-hidden="true"></i><p>${bar ? esc(why) : why}</p>${bar ? dkRelayHtml(url) : ''}</div>` : !v ? `<div class="dk-webwait"><p>${tt('在看这个地址能不能打开……', 'Seeing whether this address can be opened…')}</p></div>`
      : `<iframe title="${esc(url)}" sandbox="allow-scripts allow-same-origin allow-forms allow-popups allow-downloads" referrerpolicy="no-referrer" loading="eager" src="${esc(src)}"></iframe>`}</div>`;
}
// ---------- the surface: what is said, pulled and called up lies there as cards, in piles ----------
// The bot's page in a wide window is a desk with one line to speak at. What the person says, what they pull out of a
// card, and what they call up by name is put on the desk as a card. Cards lie in piles: the one last put on a pile is
// on top, in full; those under it show their tabs, as folders in a drawer do, and a tab taken hold of is the top one. A
// card closed is gone from the desk and still where it was in the record. Which cards lie where is this browser's to
// remember: it is how the person left their desk.
const DKS_KEY = /^(matters|today|bot|you|done|clock|terms|agents|figures|said|mem|learned|model|(m|board|prod|a|team|pack):[^\s]{1,160}|(web|ask):https?:\/\/[^\s<>"'`\\]{1,1992})$/;
const dkSurfOn = () => route.name === 'desk' && dkWide();
function dkSurfRead() {
  const raw = store.get('deck.dkSurf', null), seen = new Set(), had = raw && typeof raw === 'object' && Array.isArray(raw.piles);
  const ok = k => typeof k === 'string' && dkKey(k) && !seen.has(k) && !!seen.add(k);
  const piles = had ? raw.piles.filter(Array.isArray).map(p => p.filter(ok).slice(-24)).filter(p => p.length).slice(0, 8) : [['matters'], ['bot'], ['today']];
  return { piles, on: had ? Math.min(Math.max(0, Math.floor(Number(raw.on)) || 0), Math.max(0, piles.length - 1)) : 1, pins: had && Array.isArray(raw.pins) ? [...new Set(raw.pins.filter(k => seen.has(k)))] : [] };
}
DK.surf = dkSurfRead(); DK.jlog = new Set(); DK.surfMore = new Set(); DK.surfIn = ''; DK.surfFrom = null; DK.nextOpen = new Set(); DK.nexting = ''; DK.traceN = {}; DK.leafN = {}; DK.drag = ''; DK.botOpen = '';
function dkSurfKeep() { DK.surfKept = true; DK.surf.pins = DK.surf.pins.filter(dkSurfHas); store.set('deck.dkSurf', { piles: DK.surf.piles, on: DK.surf.on, pins: DK.surf.pins }); }
// (a plugin's script comes a moment after this one, and the desk was read without its kinds of cards: it is read again
// as it was left, unless the person has changed it in that moment; and the frame is drawn with what the plugin added)
function dkPlugged() {
  if (!DK.surfKept) DK.surf = dkSurfRead();
  const foot = $('.dk-foot');
  if (foot) foot.innerHTML = dkFoot();
  if (S && dkOn()) render();
}
const dkSurfHas = key => DK.surf.piles.some(p => p.includes(key));
const dkSurfFit = () => Math.max(2, Math.floor((($('#dkSurf') || {}).clientWidth || innerWidth) / 430));
// Some cards are there for the while a thing lasts: a matter pulled out, one sentence's line, the lists of what waits on
// the person and of what is done. Such a card is used up when its thing is over (the matter has nothing under way and
// nothing waiting on the person, the sentence has its end, the list is empty). Used up, and not touched for three
// minutes, it takes itself off the desk; what it showed is still in the record, and it is said that it went. A card the
// person pinned, or moved by hand, stays until they close it. The other cards stand until closed.
const DK_PASSING = /^(m|a):|^(you|done)$/, DK_PASS_MS = 180000;
DK.touch = {}; DK.doneAt = {}; DK.leaving = new Set();
function dkCardDone(key) {
  const d = DK.d;
  if (!d) return false;
  if (key === 'you') return !d.asks.length;
  if (key === 'done') return !(d.fresh_n || d.fresh.length);
  if (key.startsWith('a:')) { const v = (DK.asks[key.slice(2)] || {}).v, live = v && dkTraceLive(v); return !!v && ['found', 'done', 'kept', 'off'].includes(dkFate(v)) && !(live && ['go', 'you'].includes(live[0])); }
  if (key.startsWith('m:')) { const c = dkMatter(key.slice(2)); return !!c && !['go', 'you'].includes(c.st) && !d.today.some(w => w.matter === c.id && (w.held || ['go', 'next', 'asking'].includes(w.st))); }
  return false;
}
// (the cards that are to go now. NOW is the clock's; a card with a hand or an unsent word in it counts as touched)
function dkTidy(now = Date.now()) {
  const s = DK.surf, out = [];
  for (const p of s.piles) for (const k of p) {
    if (!DK_PASSING.test(k) || s.pins.includes(k) || !dkCardDone(k)) { delete DK.doneAt[k]; continue; }
    DK.doneAt[k] = DK.doneAt[k] || now;
    if (now - Math.max(DK.doneAt[k], DK.touch[k] || 0) >= DK_PASS_MS && !DK.leaving.has(k)) out.push(k);
  }
  return out;
}
function dkLeave(keys) {
  const el = $('#dkSurf'), names = keys.map(k => dkCard(k).title).filter(Boolean);
  for (const k of keys) {
    DK.leaving.add(k);
    const art = el && [...el.querySelectorAll('.dk-sc:not([hidden])')].find(a => a.dataset.card === k), end = () => { DK.leaving.delete(k); if (dkSurfHas(k)) dkShut(k); };
    if (art && art.animate && !dkStill()) art.animate([{ opacity: 1, transform: 'none' }, { opacity: 0, transform: 'translateY(12px) scale(.98)' }], { duration: 300, easing: 'ease-in', fill: 'forwards' }).onfinish = end; else setTimeout(end, 0);
  }
  if (names.length) toast(tt(`用完了，收起了：${names.slice(0, 3).join('、')}${names.length > 3 ? ` 等 ${names.length} 张` : ''}`, `Used up and put away: ${names.slice(0, 3).join(', ')}${names.length > 3 ? ` and ${names.length - 3} more` : ''}`));
}
for (const ev of ['pointerdown', 'keydown', 'wheel', 'input']) document.addEventListener(ev, e => { const a = e.target && e.target.closest && e.target.closest('.dk-sc'); if (a && a.dataset.card) DK.touch[a.dataset.card] = Date.now(); }, { passive: true, capture: true });
// (a card put on the desk: one already there is brought to the top of its pile; one pulled out of a card goes on the
// pile to its right, a new pile while there is room for one; anything else goes on the pile last used)
function dkPush(key, from = '', rect = null) {
  DK.surfFrom = rect;  // (where this card is seen to come from; none given, none: never the place another card came from)
  if (!dkKey(key)) return;
  const s = DK.surf, at = s.piles.findIndex(p => p.includes(key));
  if (at >= 0) { const p = s.piles[at]; p.splice(p.indexOf(key), 1); p.push(key); s.on = at; }
  else {
    const src = from ? s.piles.findIndex(p => p.includes(from)) : -1;
    let to = src >= 0 ? src + 1 : s.on;
    if (to >= s.piles.length || to < 0) { if (!s.piles.length || s.piles.length < Math.min(8, dkSurfFit())) s.piles.push([]); to = s.piles.length - 1; }
    s.piles[to].push(key); s.on = to;
    // (a pile holds two dozen: with one more, the one at its bottom is taken off the desk, as closing it would; what is read back from the browser is cut the same way)
    while (s.piles[to].length > 24) delete DK.traceN[s.piles[to].shift()];
  }
  DK.surfIn = key; DK.touch[key] = Date.now(); dkSurfKeep();
  if (S && dkOn()) render();
}
function dkShut(key) {
  const s = DK.surf, act = s.piles[s.on];
  for (const p of s.piles) if (p.includes(key)) p.splice(p.indexOf(key), 1);
  s.piles = s.piles.filter(p => p.length);
  s.on = Math.max(0, s.piles.includes(act) ? s.piles.indexOf(act) : Math.min(s.on, s.piles.length - 1));
  s.pins = s.pins.filter(k => k !== key);
  delete DK.traceN[key]; delete DK.touch[key]; delete DK.doneAt[key];
  dkSurfKeep(); render();
}
// (a card moved by hand: onto another pile, or to a pile of its own at the end)
function dkMove(key, to) {
  const s = DK.surf, from = s.piles.find(p => p.includes(key)), dest = to === 'new' ? [] : s.piles[to];
  if (!from || !dest || dest === from || (to === 'new' && from.length === 1 && s.piles[s.piles.length - 1] === from)) return;
  // (no room for one more pile, or for one more card on that pile: nothing is moved, and nothing falls off)
  if ((to === 'new' && from.length > 1 && s.piles.length >= 8) || dest.length >= 24) return toast(to === 'new' ? tt('台面上最多 8 叠：先收起一叠，或者叠到别的上面', 'The desk holds 8 piles: close one first, or put it on another') : tt('这一叠满了（24 张）', 'This pile is full (24 cards)'), false);
  from.splice(from.indexOf(key), 1);
  dest.push(key);
  if (to === 'new') s.piles.push(dest);
  s.piles = s.piles.filter(p => p.length);
  s.on = Math.max(0, s.piles.indexOf(dest));
  if (DK_PASSING.test(key) && !s.pins.includes(key)) s.pins.push(key);  // (put somewhere by hand: it stays there)
  DK.surfIn = key; DK.touch[key] = Date.now(); dkSurfKeep(); render();
}
// (the card an address of the desk comes up as, or '' when it is a page to go to)
function dkCardKey(href) {
  const h = String(href || '').replace(/^[^#]*#/, '');
  let m;
  if ((m = h.match(/^\/a\/(a-[0-9a-f]{6,16})$/))) return 'a:' + m[1];
  if ((m = h.match(/^\/m\/([^/]+)(?:\/(board|product))?$/))) return ({ board: 'board:', product: 'prod:' }[m[2]] || 'm:') + decodeURIComponent(m[1]);
  if ((m = h.match(/^\/m\/([^/]+)\/team(?:\/t-[0-9a-f]{8})?$/))) return 'team:' + decodeURIComponent(m[1]);  // (a team on the desk: its card)
  if ((m = h.match(/^\/m\/([^/]+)\/pack(?:\/.*)?$/))) return 'pack:' + decodeURIComponent(m[1]);  // (a project's package: its card, drawn by pack.js)
  if (h === '/board') { const last = store.get('deck.dkBoard', ''), c = ((DK.d || {}).cards || []), pick = c.find(x => x.id === last) || c.slice().sort((a, b) => b.at - a.at)[0]; return pick ? 'board:' + pick.id : ''; }
  return { '/said': 'said', '/mem': 'mem', '/learned': 'learned', '/model': 'model' }[h] || '';
}
// (what the lists of what waits on the person and of what is done hold, and how a line of each is drawn)
function dkLists(d) {
  const of = x => [(dkMatter(x.matter) || {}).title, x.title].filter(Boolean).join(' · ');
  const lists = { you: [tt('停在你这', 'Waiting on you'), 'you', d.asks, x => `<a class="dk-ask" href="${dkK(x.kept)}"><b>${esc(of(x))}</b><small>${esc(x.ask || tt('停在一个提示上，等你回答', 'Stopped at a prompt, waiting for your answer'))}</small></a>`, d.asks.length],
    done: [tt('做完了，还没看', 'Done, not read'), 'done', d.fresh, x => `<a class="dk-thp" href="${dkK(x.kept)}"><span class="w"><b>${esc(of(x))}</b> ${esc(x.line || '')}</span></a>`, d.fresh_n || d.fresh.length] };
  // (the number on a thread is how many there are; a list shorter than its number says so)
  const listed = ([, , list, item, all]) => list.map(item).join('') + (all > list.length ? `<div class="dk-none">${tt(`只列了最近 ${list.length} 条，一共 ${all} 条。`, `The latest ${list.length} of ${all} are listed.`)}</div>` : '');
  return { lists, listed };
}
// (the sentence the page opens with: how things stand, or what happened while they were away)
function dkHead(d) {
  const act = d.cards.filter(c => c.active), go = act.filter(c => c.st === 'go').length, done = d.fresh_n || d.fresh.length, you = d.asks.length;
  const since = Math.max(DK.was, d.spoke || 0), away = since && since < DK.came ? DK.came - since : 0, hr = new Date().getHours();
  const wd = tt('周' + '日一二三四五六'[new Date().getDay()], new Date().toLocaleDateString('en', { weekday: 'long' }));
  const part = hr < 5 ? tt('深夜', 'night') : hr < 12 ? tt('上午', 'morning') : hr < 18 ? tt('下午', 'afternoon') : tt('晚上', 'evening');
  const head = away >= 1200
    ? tt(`你离开了 ${dkDur(away)}。${done ? `做完了 ${done} 件` : '没有新做完的'}${you ? `，${you} 件停在你这。` : go ? `，${go} 件还在动。` : '。'}`,
      `You were away ${dkDur(away)}. ${done ? `${done} done` : 'Nothing new is done'}${you ? `, ${you} waiting on you.` : go ? `, ${go} still moving.` : '.'}`)
    : tt(`${go ? `${go} 件在动` : '现在没有在动的'}${you ? `，${you} 件停在你这。` : done ? `，${done} 件做完了还没看。` : '。'}`,
      `${go ? `${go} moving` : 'Nothing is moving'}${you ? `, ${you} waiting on you.` : done ? `, ${done} done and not read.` : '.'}`);
  return { k: tt(wd + part, `${wd} ${part}`), head, away, go, done, you, n: act.length };  // (周五深夜; Friday night)
}
// The kinds of card. Each says what it is called, what it shows (as text built from what the deck gave, or by a page's
// own drawing where one is there already), what must be read for it, and the page it is a part of.
const DKC = {
  matters(_, d) {
    const rank = c => ({ you: 0, go: 1, done: 2 }[c.st] ?? 3), all = d.cards.slice().sort((a, b) => rank(a) - rank(b) || b.at - a.at), near = all.filter(c => c.active);
    const shown = DK.rest.has('all') ? all : near.slice(0, 8), rest = all.length - shown.length, on = shown.map(c => dkSurfHas('m:' + c.id));
    return { title: tt('事', 'Matters'), n: near.length || '', sig: () => [shown.map(c => [c.id, c.title, c.st, c.text, c.last, Math.floor((d.now - c.at) / 3600)]), on, rest, DK.rest.has('all'), LANG],
      html: () => (all.length ? `<div class="dk-sheet in">${shown.map((c, i) => {
        const age = d.now - c.at, text = c.text || (c.last ? tt(`你上次说：${c.last}`, `You last said: ${c.last}`) : '');
        return `<div class="dk-pull mt st-${c.st}${c.st === 'idle' ? ' rest' : ''}${on[i] ? ' on' : ''}"><a class="dk-pullh" href="${dkHref(c.id)}">${dkDot(c.st)}<b>${esc(c.title)}</b><span class="t">${esc(text)}</span><time>${age > 3600 ? dkDur(age) : tt('刚刚', 'now')}</time><span class="chev">${I.chev}</span></a></div>`;
      }).join('')}${rest > 0 || (DK.rest.has('all') && all.length > near.slice(0, 8).length) ? `<button type="button" class="dk-pullh more" data-dk-rest="all"><b>${DK.rest.has('all') ? tt('只看这一周动过的', 'Only those that moved this week') : tt(`另外 ${rest} 件`, `${rest} more`)}</b></button>` : ''}</div>`
        : `<div class="dk-none">${tt('还没有事。在一个项目文件夹里开一条会话、说一句话，它就出现在这里。', 'No matters yet. Start a session in a project folder and say something: it appears here.')}</div>`) };
  },
  today(_, d) {
    const few = DK.rest.has('today') ? d.today : d.today.slice(0, 6);
    return { title: tt('今天你说的', 'What you said today'), n: d.today.length || '', href: '#/said', sig: () => [few.map(w => [w.kept, w.seg, w.n, w.idea, w.ask, w.work, w.held, w.show, w.st, w.matter, w.steps]), d.today.length, LANG],
      html: () => `<div class="dk-words wide">${few.map(w => dkWordRow(w)).join('') || `<div class="dk-none">${tt('今天还没说过话。说的每一句，去了哪、后来怎么样，都列在这里。', 'Nothing said yet today. Each thing you say is listed here with where it went and what became of it.')}</div>`}${d.today.length > 6 ? `<button type="button" class="dk-lnk" data-dk-rest="today">${DK.rest.has('today') ? tt('只看最近 6 句', 'Only the latest 6') : tt(`更早的 ${d.today.length - 6} 句`, `${d.today.length - 6} earlier`)}</button>` : ''}</div>` };
  },
  you(_, d) { const { lists, listed } = dkLists(d), x = lists.you; return { title: x[0], dot: 'you', n: Math.max(x[4], x[2].length) || '', sig: () => [x[2], x[4], LANG], html: () => listed(x) || `<div class="dk-none">${tt('现在没有停在你这的。', 'Nothing waits on you now.')}</div>` }; },
  done(_, d) { const { lists, listed } = dkLists(d), x = lists.done; return { title: x[0], dot: 'done', n: Math.max(x[4], x[2].length) || '', sig: () => [x[2], x[4], LANG], html: () => listed(x) || `<div class="dk-none">${tt('做完的都看过了。', 'All that is done has been read.')}</div>` }; },
  m(id) {
    const c = dkMatter(id);
    if (!c) return { title: tt('一件事', 'A matter'), sig: () => [DK.d ? 1 : 0, LANG], html: () => `<div class="dk-none">${DK.d ? tt('没有这件事了。', 'This matter is gone.') : tt('读取中……', 'Loading…')}</div>` };
    // (what was said to it today lies in its card, one line each in the order said, with how each stands: under way, said on top of
    // the one before and waiting its turn, done. Words for a matter are not a card each)
    const said = ((DK.d || {}).today || []).filter(w => w.matter === id && !w.show && !w.ask), few = DK.rest.has('t:' + id) ? said : said.slice(0, 4);
    return { title: c.title, dot: c.st, href: dkHref(id), load: () => dkLoadM(id), sig: () => [c.id, c.title, c.st, c.text, c.last, c.bar, c.ahead, (DK.m[id] || {}).at, DKX.lineSig(id), few.map(w => [w.kept, w.seg, w.n, w.held, w.work, w.idea, w.st, w.steps, w.text]), said.length, DK.flash && Date.now() - DK.flash < 3000, LANG],
      html: () => {
        const base = dkThreadHtml(c), thread = said.length ? `<div class="dk-thr"><div class="dk-thrh">${tt('今天说给它的', 'Said to it today')}<span>${said.length}</span></div>${few.map(w => dkWordRow(w, false)).join('')}${said.length > 4 ? `<button type="button" class="dk-lnk" data-dk-rest="t:${esc(id)}">${DK.rest.has('t:' + id) ? tt('只看最近 4 句', 'Only the latest 4') : tt(`更早的 ${said.length - 4} 句`, `${said.length - 4} earlier`)}</button>` : ''}</div>` : '';
        const body = thread ? base.replace(/<div class="dk-thq">[\s\S]*?<\/div>/, '') : base, at = thread ? Math.min(...['<a class="dk-thp"', '<div class="dk-acts">'].map(k => body.indexOf(k)).filter(n => n >= 0)) : -1;
        return `${c.text ? `<p class="dk-auxt">${esc(c.text)}</p>` : ''}${at >= 0 ? body.slice(0, at) + thread + body.slice(at) : body}`;
      } };
  },
  board(id) {
    const c = dkMatter(id), x = DK.m[id] || {}, v = dkV(id);
    return { title: `${c ? c.title : tt('一件事', 'A matter')} · ${tt('看板', 'Board')}`, dot: c ? c.st : '', wide: true, full: true, href: `${dkHref(id)}/board`, load: () => dkLoadM(id), sig: () => [v && [v.parts, v.ships], x.missing, LANG],
      html: () => (v ? `<div class="dk-cboard">${dkBoardHtml(v)}</div>` : `<div class="dk-wait">${x.missing ? tt('没有这件事了。', 'This matter is gone.') : tt('读取中……', 'Loading…')}</div>`) };
  },
  // (the team on a matter: the one at work, else the last one; with none yet, the way to put one on it)
  team(id) {
    const c = dkMatter(id), t = dkTeamState(id), j = t.job;
    return { title: `${c ? c.title : tt('一件事', 'A matter')} · ${tt('一队', 'Team')}`, dot: j ? (DJOB[j.state] || DJOB.stopped)[2] : '', wide: true, href: `${dkHref(id)}/team${j ? '/' + j.id : ''}`, load: () => dkLoadTeam(id),
      sig: () => [j, t.list && t.list.length, t.none, DK.jlog.has(j && j.id), (S.kept || []).length, LANG],
      html: () => (j ? dkJobView(j, id, true) : `<div class="dk-wait">${t.none ? tt('没有这件事了。', 'This matter is gone.') : t.list ? `${tt('这件事还没有派过队。', 'No team has been put on this matter yet.')} <a class="dk-lnk" href="${dkHref(id)}/team">${tt('派一队', 'Put a team on it')}</a>` : tt('读取中……', 'Loading…')}</div>`) };
  },
  // (a matter's product, where it is a web page: shown in the card, to be used there. With no address yet, the card asks
  // for one. What is remarked on it and turned into work is its own page's to take)
  prod(id) {
    const c = dkMatter(id), st = dkProdState(id), v = st.v;
    const shown = !!(v && v.url && !v.ask && dkWebOk(v.url)) && !dkProdBar(v.url);
    return { title: `${c ? c.title : tt('一件事', 'A matter')} · ${(v && v.page) || tt('产品', 'Product')}`, dot: c ? c.st : '', wide: shown, full: shown, web: shown, href: `${dkHref(id)}/product`, load: () => dkLoadProd(id),
      mount: body => {
        const own = body.querySelector('[data-dk-purl] [name=url]');
        if (own && own === document.activeElement && own.value.trim()) return;  // (a page has come while an address is being written: it is shown when the keyboard is off that)
        if (v && v.url) return dkWebMount(body, v.url, v.ask ? '' : `<a class="dk-ib" href="${dkHref(id)}/product" data-dk-full title="${tt('指着说、安排工作', 'Remark on it and arrange work')}" aria-label="${tt('指着说、安排工作', 'Remark on it and arrange work')}">${DI.pin}</a>`, dkProdTabs(v), v.ask ? dkAskHtml(v.url, v.by, `data-dk-pgok="${esc(v.page)}" data-id="${esc(id)}"`) : '');
        if (v) dkProdFind(id);  // (no address yet: where it can be seen is looked for, with no model asked)
        const k = JSON.stringify([!!v, st.none, st.found && st.found.map(x => x.url), LANG]);
        if (body._sig === k) return;
        body._sig = k;
        const found = own && v && body.querySelector('.dk-pfs');
        if (found && found.dataset.in === LANG) return void (found.innerHTML = dkFoundHtml(id));  // (what the search found is put over the form, which stays as it is, with what is written in it)
        body.innerHTML = !v ? `<div class="dk-wait">${st.none ? tt('没有这件事了。', 'This matter is gone.') : tt('读取中……', 'Loading…')}</div>`
          : `<div class="dk-pfs" data-in="${LANG}">${dkFoundHtml(id)}</div><form class="dk-purl" data-dk-purl="${esc(id)}" autocomplete="off"><label for="dkPu-${esc(id)}">${tt('也可以自己填一个网址：在这张卡片里打开、直接用。', 'Or give an address yourself: it opens in this card, to be used here.')}</label>
            <div class="r"><input class="dk-in" id="dkPu-${esc(id)}" name="url" type="url" inputmode="url" placeholder="http://localhost:3000" required><button type="submit" class="dk-btn key">${tt('打开', 'Open')}</button></div></form>`;
      } };
  },
  // (an address a session put on the desk that is of no matter and not of this machine or its network: a small card
  // that says so. It is a page's card once the person says to open it; until then nothing is asked of the address)
  ask(url) {
    let host = url;
    try { host = new URL(url).host || url; } catch {}
    return { title: host, mount: body => dkWebMount(body, url, '', '', dkAskHtml(url, DK.askFrom[url] || '', `data-dk-askgo="${esc(url)}"`)) };
  },
  // (any web page, by its address: called up by saying the address, or from an answer that found it in the record)
  web(url) {
    let host = url;
    try { host = new URL(url).host || url; } catch {}
    const shown = dkWebOk(url) && !dkProdBar(url);  // (a page that cannot be shown yet says why in a small card: it takes the room of a page once it is one)
    return { title: host, wide: shown, full: shown, web: shown, mount: body => dkWebMount(body, url) };
  },
  a(id) {
    const c = DK.asks[id], v = c && c.v;
    return { title: v ? v.text : tt('一句话', 'Words'), dot: v ? DFATE[dkFate(v)][2] : '', n: v ? tt(...DFATE[dkFate(v)]) : '', href: `#/a/${encodeURIComponent(id)}`, load: () => dkAskLoad(id),
      sig: () => [c && c.none, ...dkAnsSig(id, v)],
      html: () => (v ? dkTraceHtml('a:' + id, dkTraceSteps(v)) : `<div class="dk-wait">${c && c.none ? tt('没有这一条了。', 'This one is gone.') : tt('读取中……', 'Loading…')}</div>`) };
  },
  // (what was said to the bot itself today: questions, words that fit no matter, pages called up. One card for them all:
  // a line each, and the one being worked on, or picked, open with the line drawn for it)
  bot(_, d) {
    const rows = d.today.filter(w => w.ask || w.work || w.show || (w.idea && !w.matter)), id = w => (w && (w.ask || w.work)) || '', picked = DK.botOpen && DK.botOpen !== '-' ? rows.findIndex(w => id(w) === DK.botOpen) : -1, few = DK.rest.has('bot') ? rows : rows.slice(0, Math.max(6, picked + 1));
    const open = DK.botOpen === '-' ? '' : picked >= 0 ? DK.botOpen : id(few.find(id)), c = open && DK.asks[open], v = c && c.v;
    return { title: tt('和 bot 说的', 'Said to the bot'), n: rows.length || '', href: '#/said', load: () => { if (open) dkAskLoad(open); },
      sig: () => [few.map(w => [id(w) || w.show || w.idea, w.text, w.st, w.card, w.looked && w.looked.note]), rows.length, open, open && [c && c.none, ...dkAnsSig(open, v)], LANG],
      html: () => (rows.length ? `<div class="dk-thr bot">${few.map(w => {
        const k = id(w), on = k && k === open, f = on && v ? DFATE[dkFate(v)] : null, [zh, en, st] = f || (w.show ? ['调出来了', 'Called up', 'idle'] : DWST[w.st] || DWST.none);
        const head = `${dkDot(st)}<span class="t">${esc(w.text)}</span>${dkChip(st, !f && w.work && w.st === 'idea' ? tt('记着了', 'Kept') : tt(zh, en))}<time>${dkClock(w.at)}</time>`;
        if (w.show) { const [card, span] = String(w.card || '').split(':'); return `<div class="dk-be"><a class="h" href="${dkCardHref(card, w.matter, span)}">${head}</a>${dkLooked(w.looked)}</div>`; }
        if (!k) return `<div class="dk-be"><a class="h" href="#/said">${head}</a></div>`;
        return `<div class="dk-be${on ? ' on' : ''}"><button type="button" class="h" data-dk-bot="${esc(k)}" aria-expanded="${on}">${head}</button>${on ? `<div class="bd">${v ? dkTraceHtml('a:' + k, dkTraceSteps(v).slice(1)) : `<div class="dk-wait">${c && c.none ? tt('没有这一条了。', 'This one is gone.') : tt('读取中……', 'Loading…')}</div>`}</div>` : ''}</div>`;
      }).join('')}${rows.length > few.length || DK.rest.has('bot') && rows.length > 6 ? `<button type="button" class="dk-lnk" data-dk-rest="bot">${DK.rest.has('bot') ? tt('只看最近 6 句', 'Only the latest 6') : tt(`更早的 ${rows.length - few.length} 句`, `${rows.length - few.length} earlier`)}</button>` : ''}</div>`
        : `<div class="dk-none">${tt('今天还没跟 bot 说过话。在下面说一句：问一件事，或者交代一件事。', 'Nothing said to the bot yet today. Say something below: ask about something, or hand something over.')}</div>`) };
  },
  clock() {
    const rows = [];
    for (const p of S.plans || []) rows.push({ name: p.title || '', on: !!p.live, next: p.live ? p.next || 0 : 0, busy: false });
    for (const a of S.addons || []) for (const t of a.tasks || []) rows.push({ name: dkAdTask(a, t), on: !!a.on, next: a.on ? t.next || 0 : 0, busy: !!t.busy });
    rows.sort((a, b) => b.busy - a.busy || b.on - a.on || (a.next || Infinity) - (b.next || Infinity));
    return { title: tt('定时', 'By the clock'), n: rows.filter(r => r.on).length || '', href: '#/plans', sig: () => [rows.map(r => [r.name, r.on, r.busy, Math.floor(r.next / 60)]), new Date().toDateString(), LANG],
      html: () => rows.map(r => `<div class="dk-clk${r.on ? '' : ' off'}">${dkDot(r.busy ? 'go' : 'idle')}<span class="w">${esc(r.name)}</span><small>${r.busy ? tt('正在做', 'At work now') : !r.on ? tt('关着', 'Off') : r.next ? tt('下一次 ', 'next ') + dkWhen(r.next) : ''}</small></div>`).join('')
        || `<div class="dk-none">${tt('还没有定时的事。', 'Nothing is set by the clock yet.')}</div>` };
  },
  // (where the sessions run. Every Zellij and tmux group there is, with the sessions in its panes and whether a terminal is
  // attached to it; then the sessions in no terminal at all, with what started each (an app of its own, a run with no
  // window) and its process. A group, or one pane of it, is entered from here: its terminal, in the page. A window that
  // only looks at a session another app runs is said to be that, and is not taken for the session's terminal)
  terms() {
    const t = dkTerms(), n = t.groups.length + t.bare.length;
    return { title: tt('终端和进程', 'Terminals and processes'), n: n || '', sig: () => [t.groups.map(g => [g.g, g.clients, g.rows.map(r => [r.id, r.title, r.st, r.pane, r.kind, r.subs]), g.looks.map(r => [r.title, r.pane, r.where])]), t.bare.map(r => [r.id, r.title, r.st, r.kind, r.where, r.pid, r.subs]), LANG],
      html: () => {
        const row = r => `<div class="dk-bk">${dkDot(r.st)}${r.href ? `<a class="w" href="${r.href}">${esc(r.title)}</a>` : `<span class="w">${esc(r.title)}</span>`}<small>${esc([r.kind, r.pane ? tt(`窗格 ${r.pane}`, `pane ${r.pane}`) : r.where, r.subs ? tt(`${r.subs} 个子 agent`, `${r.subs} sub-agent${r.subs > 1 ? 's' : ''}`) : '', r.pid ? tt(`进程 ${r.pid}`, `process ${r.pid}`) : ''].filter(Boolean).join(' · '))}</small>${r.term ? `<a class="go" href="${r.term}">${tt('进入', 'Enter')}</a>` : ''}</div>`;
        const look = r => `<div class="dk-bk look">${dkDot('idle')}<span class="w">${esc(tt(`只读的窗口：开着「${r.title}」`, `A read-only window on “${r.title}”`))}</span><small>${esc(tt(`窗格 ${r.pane}`, `pane ${r.pane}`))}</small>${r.term ? `<a class="go" href="${r.term}">${tt('进入', 'Enter')}</a>` : ''}<p>${esc(tt(`这条会话开在「${r.where || '别的应用'}」里。Codex 同一时间只让一个应用操作一条会话，所以这个窗口是锁住的，在这里说的话发不出去；用不着它了，进去按 q 关掉。`, `The session runs in ${r.where || 'another app'}. Codex lets one app drive a session at a time, so this window is locked and sends nothing; when it is of no use, enter it and press q to close it.`))}</p></div>`;
        const groups = t.groups.map(g => `<section class="dk-bkg"><header><b>${esc(g.mux === 'tmux' ? 'tmux' : 'Zellij')}</b><span class="g">${esc(g.name)}</span><small>${g.clients ? tt(`${g.clients} 个终端连着`, `${g.clients} terminal${g.clients > 1 ? 's' : ''} attached`) : tt('没有终端连着', 'no terminal attached')}</small><a class="go" href="${g.term}" title="${esc(g.cmd)}">${tt('进入终端', 'Open terminal')}</a></header>${g.rows.map(row).join('')}${g.looks.map(look).join('')}${g.rows.length || g.looks.length ? '' : `<div class="dk-bk none">${tt('里面没有会话', 'No session in it')}</div>`}</section>`).join('');
        const bare = t.bare.length ? `<section class="dk-bkg"><header><b>${tt('不在终端里', 'In no terminal')}</b><small>${tt('由一个应用或后台进程自己跑着', 'run by an app or a process of their own')}</small></header>${t.bare.map(row).join('')}</section>` : '';
        return groups + bare || `<div class="dk-none">${tt('现在没有终端，也没有在跑的会话。', 'No terminal and no session is running now.')}</div>`;
      } };
  },
  // (the agents on this machine: which are here, who each is signed in as, its plan, how much of it is used and what it has
  // cost. The same list as on the sessions' side, drawn by the same hand)
  agents() {
    const here = kAgents().filter(g => g.here).length;
    return { title: 'Agent', n: here || '', href: '#/agents', sig: () => kAgentsSig(), html: () => `<div class="ag-list">${kAgentsHtml()}</div>` };
  },
  // (pages that draw themselves: the card's inside is given the page's own place, and the page fills it as it fills itself)
  said() { return { title: tt('说过的', 'What you said'), href: '#/said', wide: true, full: true, mount: body => { if (body.id !== 'dkSaid') { body.id = 'dkSaid'; body.classList.add('dk-said'); delete sig['dk-said']; dkLoadSaid(true); } dkDrawSaid(); } }; },
  mem() { return { title: tt('记住的', 'What is remembered'), href: '#/mem', wide: true, full: true, mount: body => { if (body.id !== 'dkMem') { body.id = 'dkMem'; body.classList.add('dk-mem'); delete sig['dk-mem']; dkLoadMem(true); } dkDrawMem(); } }; },
  learned() { return { title: tt('学到的', 'What was learned'), href: '#/learned', wide: true, full: true, mount: body => { if (body.id !== 'dkLearned') { body.id = 'dkLearned'; body.classList.add('dk-learned'); delete sig['dk-learned']; dkLoadLearned(true); } dkDrawLearned(); } }; },
  model() { return { title: tt('后台怎么组织', 'How the back is organised'), href: '#/model', wide: true, full: true, mount: body => { if (body.id !== 'dkModel') { body.id = 'dkModel'; body.classList.add('dk-model'); delete sig['dk-model']; dkGet('/api/model').then(j => { DK.model = j; if (dkOn()) render(); }).catch(() => {}); } dkDrawModel(); } }; },
};
// (the backends as they are now, from what the page is told of sessions and groups: {groups: [{g, name, mux, clients,
// term, cmd, rows, looks}], bare: [row]}. A row: a session with how it stands, what it is, where, and where to go)
function dkTerms() {
  const ses = (S.sessions || []).filter(x => !['gone', 'ended'].includes(x.state) && !x.sub), kinds = { claude: 'Claude Code', codex: 'Codex' };
  const st = x => ({ working: 'go', waiting: 'you' }[x.state] || (x.busy_back ? 'go' : 'idle'));
  const term = (g, pane) => `#/term/${encodeURIComponent(g)}${pane ? '/' + encodeURIComponent(pane) : ''}`;
  const row = x => { const k = (S.kept || []).find(y => y.live === x.id), loc = x.loc || null;
    return { id: x.id, title: (k && k.title) || titleOf(x), st: st(x), kind: kinds[x.kind] || x.kind || '', pane: loc ? String(loc.pane || '') : '', where: loc ? '' : originT(x.origin || '') || '',
      pid: loc ? 0 : x.pid || 0, subs: (S.sessions || []).filter(y => y.sub && y.parent === x.name && !['gone', 'ended'].includes(y.state)).length, href: k ? dkK(k.id) : '', term: loc && loc.pane ? term(loc.session, loc.pane) : '' }; };
  const groups = Object.keys(S.groups || {}).map(g => ({ g, name: groupName(g), mux: muxOf(g), clients: ((S.groups[g] || {}).clients || []).length, term: term(g), cmd: attachCmd(g),
    rows: ses.filter(x => (x.loc || {}).session === g).map(row),
    looks: ses.filter(x => x.looks && (x.looks.loc || {}).session === g).map(x => ({ ...row(x), pane: String(x.looks.loc.pane || ''), where: originT(x.origin || '') || '', term: x.looks.loc.pane ? term(g, x.looks.loc.pane) : '' })) }));
  groups.sort((a, b) => (b.rows.length + b.looks.length > 0) - (a.rows.length + a.looks.length > 0) || a.name.localeCompare(b.name));
  return { groups, bare: ses.filter(x => !x.loc).map(row) };
}
function dkCard(key) {
  const i = key.indexOf(':'), kind = i < 0 ? key : key.slice(0, i), arg = i < 0 ? '' : key.slice(i + 1), d = DK.d || { cards: [], today: [], asks: [], fresh: [], now: Date.now() / 1000 };
  return { key, kind, title: '', dot: '', n: '', href: '', wide: false, full: false, load: null, mount: null, sig: () => [], html: () => '', ...(DKC[kind] ? DKC[kind](arg, d) : {}) };
}
// (the piles as they lie. A card's own element is kept while it lies on the desk, whatever is moved about it: a page
// shown in it is not read anew, and what was scrolled or typed in it stays)
function dkSurfBuild(el, cards) {
  const s = DK.surf, have = new Map([...el.querySelectorAll('.dk-sc')].map(a => [a.dataset.card, a])), piles = [...el.querySelectorAll(':scope > .dk-pile:not(.drop)')];
  let none = el.querySelector(':scope > .dk-surf0');
  // (where each card and tab was before this drawing: a card is then seen to move from there, not to jump)
  const still = dkStill(), was = new Map(), from = DK.surfFrom;
  DK.surfFrom = null;
  if (!still) for (const a of el.querySelectorAll('.dk-sc:not([hidden]), .dk-ptab[data-dk-drag]')) was.set(a.dataset.card || a.dataset.dkDrag, a.getBoundingClientRect());
  const moved = [];
  cards.forEach((pile, i) => {
    let sec = piles[i];
    if (!sec) { sec = document.createElement('section'); sec.innerHTML = '<div class="dk-ptabs"></div>'; el.insertBefore(sec, el.querySelector(':scope > .dk-surf0, :scope > .dk-pile.drop')); }
    const top = pile[pile.length - 1], under = pile.slice(0, -1), few = DK.surfMore.has(top.key) ? under : under.slice(-4);
    sec.className = `dk-pile${i === s.on && cards.length > 1 ? ' on' : ''}${top.wide ? ' wide' : ''}${top.full ? ' full' : ''}${top.web ? ' web' : ''}`;
    sec.dataset.pile = i;
    sec.setAttribute('aria-label', tt(`第 ${i + 1} 叠，最上面是 ${top.title}`, `Pile ${i + 1}, with ${top.title} on top`));
    sec.querySelector('.dk-ptabs').innerHTML = (under.length > few.length ? `<button type="button" class="dk-ptab more" data-dk-pmore="${esc(top.key)}">${tt(`下面还有 ${under.length - few.length} 张`, `${under.length - few.length} more under these`)}</button>` : '')
      + few.map((c, j) => `<div class="dk-ptab" style="--d:${few.length - j}" draggable="true" data-dk-drag="${esc(c.key)}"><button type="button" class="t" data-dk-front="${esc(c.key)}" title="${tt('拿到最上面', 'Bring it to the top')}">${c.dot ? dkDot(c.dot) : ''}<span>${esc(c.title)}</span></button><button type="button" class="x" data-dk-shut="${esc(c.key)}" aria-label="${esc(tt(`收起 ${c.title}`, `Close ${c.title}`))}" title="${tt('收起', 'Close')}">${DI.x}</button></div>`).join('')
      + (DK.surfMore.has(top.key) && under.length > 4 ? `<button type="button" class="dk-ptab more" data-dk-pmore="${esc(top.key)}">${tt('只露出最近 4 张', 'Show the latest 4 only')}</button>` : '');
    for (const c of pile) {
      let art = have.get(c.key);
      have.delete(c.key);
      if (!art) { art = document.createElement('article'); art.dataset.card = c.key; art.innerHTML = '<header class="dk-sch" draggable="true"></header><div class="dk-scb"></div>'; art.querySelector('.dk-sch').dataset.dkDrag = c.key; }
      if (art.parentNode !== sec) sec.appendChild(art);
      art.className = `dk-sc k-${c.kind}${c.mount ? ' own' : ''}`;
      art.hidden = c !== top;
      if (c !== top) continue;
      art.querySelector('.dk-sch').innerHTML = `${c.dot ? dkDot(c.dot) : ''}<h2 title="${esc(c.title)}">${esc(c.title)}</h2>${c.n !== '' ? `<span class="n">${esc(c.n)}</span>` : ''}<span class="sp"></span>
        ${c.href ? `<a class="dk-ib" href="${esc(c.href)}" data-dk-full title="${tt('打开整页', 'Open the whole page')}" aria-label="${tt('打开整页', 'Open the whole page')}">${DI.out}</a>` : ''}
        ${DK_PASSING.test(c.key) ? `<button type="button" class="dk-ib pin${s.pins.includes(c.key) ? ' on' : ''}" data-dk-pin="${esc(c.key)}" aria-pressed="${s.pins.includes(c.key)}" title="${s.pins.includes(c.key) ? tt('留在台面上了：点一下，用完后让它自己收起', 'Kept on the desk: press to let it put itself away once used up') : tt('这张卡用完后过三分钟会自己收起：点一下留在台面上', 'This card puts itself away three minutes after it is used up: press to keep it on the desk')}" aria-label="${tt('留在台面上', 'Keep on the desk')}">${DI.pin}</button>` : ''}
        ${pile.length > 1 ? `<button type="button" class="dk-ib" data-dk-alone="${esc(c.key)}" title="${tt('单独放一叠', 'A pile of its own')}" aria-label="${tt('单独放一叠', 'A pile of its own')}">${DI.split}</button>` : ''}
        <button type="button" class="dk-ib" data-dk-shut="${esc(c.key)}" title="${tt('收起：从台面拿走，记录里还在', 'Close: off the desk, still in the record')}" aria-label="${esc(tt(`收起 ${c.title}`, `Close ${c.title}`))}">${DI.x}</button>`;
      if (DK.surfIn === c.key) { art.classList.remove('in'); void art.offsetWidth; art.classList.add('in'); moved.push([art, was.get(c.key) || from || null, true]); DK.surfIn = ''; }
      else if (was.has(c.key)) moved.push([art, was.get(c.key), false]);
    }
  });
  for (const a of have.values()) a.remove();
  piles.slice(cards.length).forEach(p => p.remove());
  if (!cards.length && !none) el.insertAdjacentHTML('beforeend', `<div class="dk-surf0">${tt('台面是空的。说点什么，或者从上面调出一张。', 'The desk is clear. Say something, or call a card up from above.')}</div>`);
  if (cards.length && none) none.remove();
  if (!el.querySelector(':scope > .dk-pile.drop')) el.insertAdjacentHTML('beforeend', `<div class="dk-pile drop" data-pile="new"><span>${tt('放这里：单独成一叠', 'Here: a pile of its own')}</span></div>`);
  else el.appendChild(el.querySelector(':scope > .dk-pile.drop'));
  // (seen to move: from where it lay, from the tab it was, from the thing that was clicked, or from the line it was said at;
  // a card that is new and came from nowhere in sight rises into its place)
  if (!still) for (const [art, r0, fresh] of moved) {
    const r1 = art.getBoundingClientRect();
    if (!r1.width || !art.animate) continue;
    if (!r0) { if (fresh) art.animate([{ transform: 'translateY(22px) scale(.97)', opacity: 0 }, { transform: 'none', opacity: 1 }], { duration: 420, easing: 'cubic-bezier(.2, .85, .25, 1)' }); continue; }
    const dx = r0.left - r1.left, dy = r0.top - r1.top, sx = Math.min(1.6, Math.max(.12, r0.width / r1.width)), sy = Math.min(1.6, Math.max(.06, r0.height / Math.max(1, r1.height)));
    if (Math.abs(dx) < 2 && Math.abs(dy) < 2 && Math.abs(sx - 1) < .02) continue;
    art.animate([{ transformOrigin: '0 0', transform: `translate(${dx}px, ${dy}px) scale(${sx}, ${sy})`, opacity: fresh ? .25 : .85 }, { transformOrigin: '0 0', transform: 'none', opacity: 1 }], { duration: fresh ? 520 : 380, easing: 'cubic-bezier(.22, 1, .3, 1)' });
  }
}
const dkStill = () => !!(window.matchMedia && matchMedia('(prefers-reduced-motion: reduce)').matches);
function dkDrawSurf() {
  const el = $('#dkSurf');
  if (!el || DK.drag) return;  // (while a card is in the hand the piles stay as they are: the tab taken is still there to end the drag on)
  for (const p of DK.surf.piles) for (const k of p.slice(0, -1)) if (k.startsWith('a:')) dkAskLoad(k.slice(2));  // (words under other cards are still read: their tabs say what they are and how they stand)
  const cards = DK.surf.piles.map(p => p.map(dkCard));
  draw('dk-surf', [DK.surf.piles, DK.surf.on, DK.surf.pins, cards.map(p => p.map(c => [c.title, c.dot, c.n, c.wide, c.full, !!c.href])), [...DK.surfMore], DK.surfIn, LANG], () => dkSurfBuild(el, cards));
  // (what is being typed in a card is a hand on it; then the cards that are used up and were left alone go)
  const hand = document.activeElement && document.activeElement.closest && document.activeElement.closest('#dkSurf .dk-sc');
  if (hand && /^(TEXTAREA|SELECT|INPUT)$/.test(document.activeElement.tagName)) DK.touch[hand.dataset.card] = Date.now();
  const gone = dkTidy();
  if (gone.length) dkLeave(gone);
  for (const p of cards) {
    const c = p[p.length - 1], art = [...el.querySelectorAll('.dk-sc')].find(a => a.dataset.card === c.key), body = art && art.querySelector('.dk-scb');
    if (!body) continue;
    if (c.load) c.load();
    if (c.mount) { if (!body.firstChild || !underPress()) c.mount(body); continue; }  // (a card that draws itself is not drawn under a press either)
    // (what is being typed or picked in a card is not drawn over: it is drawn again when the hand is off it)
    if (body.contains(document.activeElement) && /^(TEXTAREA|SELECT|INPUT)$/.test(document.activeElement.tagName)) continue;
    const k = JSON.stringify(c.sig());
    if (body._sig === k || (body._sig && underPress())) continue;
    const top = body.scrollTop;
    let html;
    try { html = c.html(); } catch (e) { html = `<div class="dk-none">${tt('这张卡画不出来：', 'This card could not be drawn: ')}${esc(String(e && e.message || e).slice(0, 160))}</div>`; }
    dkKeepFocus(body, () => dkKeepForm(body, () => { body.innerHTML = html; }));  // (who stands on a control of it with the keyboard goes on standing there)
    body._sig = k; body.scrollTop = top;
  }
}
// (the desk in a wide window: a sentence on how things stand, what can be called up, what is going on, and the piles)
function dkDrawCmd(d) {
  const h = dkHead(d);
  draw('dk-top', [h.head, h.k, LANG], () => { $('#dkTop').innerHTML = `<div class="k">${h.k}</div><h1>${esc(h.head)}</h1>`; });
  draw('dk-dock', [h.n, h.you, h.done, d.today.length, DK.surf.piles, Object.keys(S.groups || {}).length, (t => t && Math.round(t.pct))(kAgentsTop()), dkDocks().length, LANG], () => {
    const call = (key, label, n = '', st = '') => `<button type="button" class="dk-call${dkSurfHas(key) || (key === 'board' && DK.surf.piles.some(p => p.some(k => k.startsWith('board:')))) ? ' on' : ''}" data-dk-card="${key}">${st ? dkDot(st) : ''}<span>${label}</span>${n ? `<b>${n}</b>` : ''}</button>`;
    $('#dkDock').innerHTML = `${h.you ? call('you', tt('停在你这', 'Waiting on you'), h.you, 'you') : ''}${h.done ? call('done', tt('做完了，还没看', 'Done, not read'), h.done, 'done') : ''}${h.you || h.done ? '<i class="sep"></i>' : ''}
      ${call('matters', tt('事', 'Matters'), h.n)}${call('bot', tt('和 bot 说的', 'Said to the bot'))}${call('today', tt('今天说的', 'Said today'), d.today.length)}${call('board', tt('看板', 'Board'))}${call('clock', tt('定时', 'By the clock'))}${call('terms', tt('终端', 'Terminals'), Object.keys(S.groups || {}).length)}${call('agents', 'Agent', (t => (t ? Math.round(t.pct) + '%' : ''))(kAgentsTop()))}${dkDocks().map(p => call(p.key, tt(p.zh, p.en))).join('')}<i class="sep"></i>${call('said', tt('说过的', 'Said'))}${call('mem', tt('记住的', 'Remembered'))}${call('model', tt('后台', 'Back'))}`;
  });
  dkDrawSurf();
  dkFlockStart();
}

// (a page of a project that stays up while another thing of it is opened, or while the window turns: in the frame of the
// window as it is now, a phone's or a wide one's)
function dkStays(page) {
  if (!page || !!page.closest('.dk.ph') === phone()) return;
  $('#view').innerHTML = dkFrame('');
  $('#dkBody').appendChild(page);
}

// ---------- what was said and settled in a project: the tree and the original (its other pages: project.js) ----------
function dkBuildMatter() {
  if (!route.id) {  // (the board with no matter named: the one last looked at, else the one that moved last)
    const last = store.get('deck.dkBoard', ''), c = ((DK.d || {}).cards || []);
    const id = (c.find(x => x.id === last) || c.slice().sort((a, b) => b.at - a.at)[0] || {}).id;
    if (id) return location.replace(`${dkHref(id)}/board`);
    $('#view').innerHTML = dkFrame(`<div class="dk-wait" id="dkNoM">${tt('读取中……', 'Loading…')}</div>`);
    return dkLoad(true);
  }
  if (route.tab === 'board') store.set('deck.dkBoard', route.id);
  if (pjOn() && pjBuildMatter()) return;
  const up = $('#dkTree') && $('#dkTree').closest('.dk-m');
  if (up && up.dataset.for === route.id) dkStays(up);  // (another thing of the same record: the tree stays where it was scrolled to)
  else $('#view').innerHTML = dkFrame(`<div class="dk-m" data-for="${esc(route.id)}"><aside class="dk-panel dk-tree" id="dkTree" aria-label="${tt('这个项目的记录里有什么', 'What the record of this project holds')}"></aside><main class="dk-panel dk-orig" id="dkOrig"></main></div>`);
  dkLoadM(route.id, true);
}
const dkOpen = k => !!DK.open[`${route.id}|${k}`];
function dkToggle(k) { const key = `${route.id}|${k}`; if (DK.open[key]) delete DK.open[key]; else DK.open[key] = 1; const ks = Object.keys(DK.open); if (ks.length > 400) delete DK.open[ks[0]]; store.set('deck.dkOpen', DK.open); }
function dkTreeHtml(v) {
  const sel = route.sel ? route.sel.join(':') : '', base = dkHref(v.id);
  const node = (key, depth, label, n, kids, dot) => `<button type="button" class="dk-tr d${depth}" data-dk-node="${esc(key)}" aria-expanded="${dkOpen(key)}"><i class="tw${dkOpen(key) ? ' open' : ''}">${I.chev}</i>${dot || ''}<span class="el">${label}</span>${n != null ? `<span class="cnt">${n}</span>` : ''}</button>${dkOpen(key) ? kids() : ''}`;
  const leaf = (kind, id, depth, label, extra, dot) => `<a class="dk-tr d${depth}${sel === `${kind}:${id}` ? ' cur' : ''}" href="${base}/${kind}/${encodeURIComponent(id)}"><i class="tw"></i>${dot || ''}<span class="el">${label}</span>${extra || ''}</a>`;
  const word = (w, depth) => leaf('w', `${w.kept}.${w.seg}.${w.n}`, depth, esc(w.text), `<time>${dkDate(w.at)}</time>`, dkDot((DWST[w.st] || DWST.none)[2]));
  const partKids = (p, depth) => {
    const c = DK.parts[`${v.id}|${p.id}`];
    if (!c || c.busy) { dkPart(v.id, p.id); return `<div class="dk-tr d${depth} dim">${tt('读取中……', 'Loading…')}</div>`; }
    const x = c.v;
    if (!x) return `<div class="dk-tr d${depth} dim">${tt('读不到', 'Could not be read')}</div>`;
    let out = leaf('p', p.id, depth, tt('它现在到哪了', 'Where it stands'), '');
    if (x.said && x.said.length) out += node(`${p.id}/said`, depth, tt('你说过的', 'What you said'), x.said.length, () => x.said.map(w => word(w, depth + 1)).join(''));
    const made = (x.commits || []).length + (x.results || []).length;
    if (made) out += node(`${p.id}/made`, depth, tt('做出来的', 'What was made'), made, () => (x.commits || []).map(k => leaf('c', k.id, depth + 1, `<code>${esc(k.h)}</code> ${esc(k.text)}`)).join('') + (x.results || []).map(r => `<div class="dk-tr d${depth + 1} txt"><i class="tw"></i><span class="el">${esc(r)}</span></div>`).join(''));
    if (x.sessions && x.sessions.length) out += node(`${p.id}/who`, depth, tt('里面是谁在做', 'Who works on it'), x.sessions.length, () => x.sessions.map(s => `<a class="dk-tr d${depth + 1}" href="${dkK(s.kept)}"><i class="tw"></i>${mark(s.agent, '', 'xs')}<span class="el">${esc(s.title)}</span><span class="go">${DI.out}</span></a>`).join(''));
    return out;
  };
  const stages = DSTAGES.filter(s => v.ships || s !== 'out').map(s => {
    const ps = v.parts.filter(p => p.stage === s || (!v.ships && s === 'done' && p.stage === 'out'));
    if (!ps.length) return `<div class="dk-tr d1 dim"><i class="tw"></i><i class="dk-dot sg-${s}"></i><span class="el">${dkStageName(s, v.ships)}</span><span class="cnt">0</span></div>`;
    return node(`s/${s}`, 1, dkStageName(s, v.ships), ps.length, () => ps.slice(0, 60).map(p => node(`p/${p.id}`, 2, esc(p.kind === 'ahead' ? tt(`${p.n} 个提交，在 ${p.since} 之后`, `${p.n} commits since ${p.since}`) : p.title), null, () => partKids(p, 3))).join('') +
      (ps.length > 60 ? `<div class="dk-tr d2 dim">${tt(`还有 ${ps.length - 60} 个`, `${ps.length - 60} more`)}</div>` : ''), `<i class="dk-dot sg-${s === 'done' && !v.ships ? 'out' : s}"></i>`);
  }).join('');
  return node('way', 0, `<b>${tt('路线', 'The way')}</b>`, v.parts.length, () => stages || `<div class="dk-tr d1 dim">${tt('还没有分出部分', 'No parts yet')}</div>`) +
    node('said', 0, `<b>${tt('你说过的', 'What you said')}</b>`, v.words, () => v.said.map(w => word(w, 1)).join('') + (v.words > v.said.length ? `<a class="dk-tr d1 dim" href="#/said">${tt(`更早的 ${v.words - v.said.length} 句，在「说过的」里`, `${v.words - v.said.length} earlier ones, under Said`)}</a>` : '')) +
    node('settled', 0, `<b>${tt('已定的', 'Settled')}</b>`, v.settled.length, () => v.settled.map(d => leaf('d', d.id, 1, esc(d.what), `<span class="by ${d.by}">${d.by === 'you' ? tt('你定的', 'you') : tt('替你定的', 'for you')}</span>`)).join('')) +
    node('open', 0, `<b>${tt('还开着的', 'Still open')}</b>`, v.open.length, () => v.open.map(p => leaf('p', p.id, 1, esc(p.title), '', `<i class="dk-dot sg-${p.stage}"></i>`)).join('')) +
    node('who', 0, `<b>${tt('会话', 'Sessions')}</b>`, v.sessions.length, () => v.sessions.map(s => `<a class="dk-tr d1${s.archived ? ' dim' : ''}" href="${dkK(s.kept)}" title="${tt('打开这条会话：它的对话和终端', 'Open this session: its conversation and terminal')}"><i class="tw"></i>${dkDot({ prompt: 'you', working: 'go', unseen: 'done' }[s.st] || 'idle')}<span class="el">${esc(s.title)}</span><span class="go">${DI.out}</span></a>`).join('')) +
    (v.ideas.length ? node('ideas', 0, `<b>${tt('想法', 'Ideas')}</b>`, v.ideas.length, () => v.ideas.map(i => `<div class="dk-tr d1 txt"><i class="tw"></i>${dkDot('idea')}<span class="el">${esc(i.text)}</span></div>`).join('')) : '');
}
async function dkPart(mid, pid) {
  const key = `${mid}|${pid}`;
  if (DK.parts[key]) return;
  DK.parts[key] = { busy: true, v: null };
  try { DK.parts[key] = { busy: false, v: await dkGet(`/api/matter/part?id=${encodeURIComponent(mid)}&p=${encodeURIComponent(pid)}`) }; } catch { DK.parts[key] = { busy: false, v: null }; }
  if (dkOn()) render();
}
// (a decision by its id, which stays as others come; an address of before had its place in the list)
const dkDecided = (v, id) => v.settled.find(d => d.id === id) || (/^\d{1,2}$/.test(id) ? v.settled[Number(id)] : null) || null;
function dkOrigHtml(v) {
  const sel = route.sel, up = pjOn() ? [pjWay(v.id, 'said'), tt('记录', 'Record')] : [dkHref(v.id), esc(v.title)], crumb = t => `<div class="dk-crumb"><a href="${up[0]}">${up[1]}</a>${I.chev}<span>${t}</span></div>`;
  if (!sel) {
    return `<div class="dk-oh"><h2>${tt('最近在这个项目里说过的', 'Lately said in this project')}</h2><span class="hint">${tt('点一句，看它那一轮的原样', 'Click one to see its turn as it was')}</span></div>
      <div class="dk-words wide">${v.said.map(w => dkWordRow(w, false)).join('') || `<div class="dk-none">${tt('这个项目里你还没说过话。', 'You have said nothing in this project yet.')}</div>`}</div>`;
  }
  const [kind, id] = sel;
  if (kind === 'w') {
    const [kept, seg, n] = id.split('.'), key = `w|${id}`;
    dkPull(key, `/api/matter/turn?kept=${encodeURIComponent(kept)}&seg=${seg}&n=${n}`);
    const o = DK.orig[key], t = o && o.v;
    if (!t) return crumb(tt('一轮对话', 'A turn')) + `<div class="dk-wait">${o && o.none ? tt('这句话不在记录里了', 'This word is no longer in the record') : tt('读取中……', 'Loading…')}</div>`;
    const how = t.went && DHOW[t.went.how], why = t.went && t.went.why ? Object.entries(JSON.parse(t.went.why)).map(([k, c]) => `${k} ×${c}`).join('，') : '';
    let steps = [], out = '';
    const flush = () => { if (steps.length) { out += `<details class="dk-steps"><summary>${tt(`做了 ${steps.length} 步`, `${steps.length} steps`)}</summary>${steps.map(s => `<code>${esc(s)}</code>`).join('')}</details>`; steps = []; } };
    for (const it of t.items) { if (it.who === 'tool') { if (it.text) steps.push(it.text); } else { flush(); out += `<div class="dk-say ${it.who === 'user' ? 'me' : 'it'}">${md(it.text)}</div>`; } }
    flush();
    return crumb(tt('一轮对话', 'A turn')) + `<div class="dk-turn"><div class="dk-say me"><div class="md">${esc(t.text).replace(/\n/g, '<br>')}</div><time>${dkDate(t.at)} ${dkClock(t.at)}</time></div>
      <div class="dk-why">${tt('去了这件事，因为', 'It went to this matter because ')}${how ? tt(...how) : ''}${why ? `（${esc(why)}）` : ''}。<a href="${dkK(t.kept)}">${tt('打开这条会话', 'Open this session')}：${esc(t.session)}</a></div>
      ${out || `<div class="dk-none">${tt('这句话之后还没有回音。', 'Nothing has come after this word yet.')}</div>`}${t.more ? `<div class="dk-none">${tt('这一轮很长，后面的在会话里看。', 'A long turn: the rest is in the session.')}</div>` : ''}</div>`;
  }
  if (kind === 'c') {
    const key = `c|${v.id}|${id}`;
    dkPull(key, `/api/matter/commit?id=${encodeURIComponent(v.id)}&h=${encodeURIComponent(id)}`);
    const o = DK.orig[key], c = o && o.v;
    if (!c) return crumb(tt('提交', 'A commit')) + `<div class="dk-wait">${o && o.none ? tt('仓库里找不到这个提交', 'This commit is not in the repository') : tt('读取中……', 'Loading…')}</div>`;
    return crumb(`${tt('提交', 'Commit')} ${esc(c.h)}`) + `<div class="dk-commit"><h2>${esc(c.text)}</h2><div class="meta">${esc(c.by)} · ${c.at ? `${dkDate(c.at)} ${dkClock(c.at)}` : ''} · ${tt(`${c.files.length} 个文件`, `${c.files.length} files`)}</div>
      ${c.body ? `<pre class="body">${esc(c.body)}</pre>` : ''}<div class="files">${c.files.map(f => `<div><code>${esc(f.path)}</code><span class="add">${f.add == null ? '' : '+' + f.add}</span><span class="del">${f.del == null ? '' : '−' + f.del}</span></div>`).join('')}</div></div>`;
  }
  if (kind === 'p') {
    const p = v.parts.find(x => x.id === id), c = DK.parts[`${v.id}|${id}`];
    if (!c) dkPart(v.id, id);
    const x = c && c.v;
    if (!p && !x) return crumb(tt('一个部分', 'A part')) + `<div class="dk-wait">${c && !c.busy ? tt('没有这个部分了', 'This part is gone') : tt('读取中……', 'Loading…')}</div>`;
    const title = p && p.kind === 'ahead' ? tt(`做完没发：${p.n} 个提交，在 ${p.since} 之后`, `Done, not released: ${p.n} commits since ${p.since}`) : (p || x).title;
    return crumb(tt('一个部分', 'A part')) + `<div class="dk-part"><h2>${esc(title)}</h2>${p ? `<div class="meta">${dkChip('sg-' + (p.stage === 'done' && !v.ships ? 'out' : p.stage), dkStageName(p.stage, v.ships))}${p.at ? `<span>${dkDate(p.at)}</span>` : ''}</div>` : ''}
      ${(p && p.now) || (x && x.now) ? `<h3>${tt('现在', 'Now')}</h3><p>${esc((x && x.now) || p.now)}</p>` : ''}${(x && x.next) || (p && p.next) ? `<h3>${tt('下一步', 'Next')}</h3><p>${esc((x && x.next) || p.next)}</p>` : ''}
      ${x && x.decisions && x.decisions.length ? `<h3>${tt('定下来的', 'Decided')}</h3>${x.decisions.map(d => `<div class="row"><span class="by ${d.by}">${d.by === 'you' ? tt('你定的', 'you') : tt('替你定的', 'for you')}</span><span>${esc(d.what)}</span></div>`).join('')}` : ''}
      ${x && x.results && x.results.length ? `<h3>${tt('做出来的', 'Made')}</h3>${x.results.map(r => `<div class="row"><span>${esc(r)}</span></div>`).join('')}` : ''}
      ${x && x.commits && x.commits.length ? `<h3>${tt('提交', 'Commits')}</h3>${x.commits.map(k => `<a class="row" href="${dkHref(v.id)}/c/${esc(k.id)}"><code>${esc(k.h)}</code><span>${esc(k.text)}</span></a>`).join('')}` : ''}
      ${x && x.said && x.said.length ? `<h3>${tt('你为它说过的', 'What you said for it')}</h3><div class="dk-words wide">${x.said.map(w => dkWordRow(w, false)).join('')}</div>` : ''}${!x ? `<div class="dk-wait">${tt('读取中……', 'Loading…')}</div>` : ''}</div>`;
  }
  if (kind === 'd') {
    const d = dkDecided(v, id);
    if (!d) return crumb(tt('一个决定', 'A decision')) + `<div class="dk-wait">${tt('没有这一条了', 'This one is gone')}</div>`;
    return crumb(tt('一个决定', 'A decision')) + `<div class="dk-part"><h2>${esc(d.what)}</h2><div class="meta"><span class="by ${d.by}">${d.by === 'you' ? tt('你定的', 'You decided') : tt('替你定的', 'Decided for you')}</span>${d.at ? `<span>${dkDate(d.at)}</span>` : ''}${d.topic ? `<span>${esc(d.topic)}</span>` : ''}</div>
      ${d.why ? `<h3>${tt('依据', 'Why')}</h3><p>${esc(d.why)}</p>` : ''}<h3>${tt('记在哪个部分', 'Kept with the part')}</h3><a class="row" href="${dkHref(v.id)}/p/${encodeURIComponent('t:' + d.task)}"><span>${esc(d.in)}</span></a>
      ${d.by !== 'you' ? `<div class="acts"><button type="button" class="dk-btn" data-dk-overm="${esc(d.id)}">${tt('推翻这一条', 'Overturn this')}</button></div>` : ''}</div>`;
  }
  return '';
}
function dkNextOf(v) {
  const ask = v.sessions.find(s => s.st === 'prompt' && !s.archived), go = v.sessions.find(s => s.st === 'working' && !s.archived), fr = v.sessions.find(s => s.st === 'unseen' && !s.archived);
  return ask ? [tt('下一步是你的', 'The next step is yours'), ask.ask || tt('有一条会话停在提示上，等你回答', 'A session is stopped at a prompt, waiting for your answer'), 'you', dkK(ask.kept)]
    : v.ships && v.ahead.length ? [tt('做完了，没发', 'Done, not released'), tt(`${v.branch} 上有 ${v.ahead.length} 个提交在 ${v.since_tag} 之后。发不发是你的事。`, `${v.ahead.length} commits on ${v.branch} since ${v.since_tag}. Releasing is yours to say.`), 'you', `${dkHref(v.id)}/p/${encodeURIComponent('a:' + v.since_tag)}`]
      : go ? [tt('正在做', 'Being worked on'), go.line || go.title, 'go', dkK(go.kept)] : fr ? [tt('做完了，还没看', 'Done, not read'), fr.line || fr.title, 'done', dkK(fr.kept)]
        : v.open[0] ? [tt('还开着', 'Still open'), v.open[0].next || v.open[0].now || v.open[0].title, 'idle', `${dkHref(v.id)}/p/${encodeURIComponent(v.open[0].id)}`] : null;
}
function dkBoardHtml(v) {
  const cols = DSTAGES.filter(s => v.ships || s !== 'out').map(s => {
    const ps = v.parts.filter(p => p.stage === s || (!v.ships && s === 'done' && p.stage === 'out')), g = s === 'done' && !v.ships ? 'out' : s;
    return `<section class="dk-colm sg-${g}${s === 'done' && v.ships && ps.length ? ' hot' : ''}" data-stage="${s}"><h3><i class="dk-dot sg-${g}"></i>${dkStageName(s, v.ships)}<span class="cnt">${ps.length}</span></h3><div class="cs">${ps.slice(0, 40).map(p =>
      `<a class="dk-pc" href="${dkHref(v.id)}/p/${encodeURIComponent(p.id)}"><b>${esc(p.kind === 'ahead' ? tt(`${p.n} 个提交，在 ${p.since} 之后`, `${p.n} commits since ${p.since}`) : p.title)}</b>${p.now ? `<span>${esc(p.now)}</span>` : ''}<small>${p.kind === 'tag' ? tt('发布', 'release') : p.kind === 'ahead' ? tt('没发', 'not released') : ''}${p.at ? ` ${dkDate(p.at)}` : ''}</small></a>`).join('')}
      ${ps.length > 40 ? `<div class="dk-none">${tt(`还有 ${ps.length - 40} 个，在树里看`, `${ps.length - 40} more, in the tree`)}</div>` : ''}${ps.length ? '' : `<div class="dk-none">${tt('空', 'None')}</div>`}</div></section>`;
  }).join('');
  return cols;
}
function dkDrawMatter() {
  dkLoad();
  if (!route.id) { if (DK.d) { const c = DK.d.cards.slice().sort((a, b) => b.at - a.at)[0]; if (c) location.replace(`${dkHref(c.id)}/board`); else if ($('#dkNoM')) $('#dkNoM').textContent = tt('还没有事。', 'No matters yet.'); } return; }
  dkLoadM(route.id);
  const c = DK.m[route.id], v = dkV(route.id);
  if (pjOn() && pjDrawMatter(v)) return;
  if (!v) { const el = $('#dkOrig'); if (el) draw('dk-m-wait', [dkWaitSay(c)], () => { el.innerHTML = `<div class="dk-wait">${dkWaitSay(c)}</div>`; }); return; }
  if (!$('#dkTree')) return;
  // (a decision named by its place in the list, as an address of before has it: from now on by its own name, for others come before it)
  const d = route.sel && route.sel[0] === 'd' && dkDecided(v, route.sel[1]);
  if (d && d.id !== route.sel[1]) { route.sel = ['d', d.id]; readdress(`${dkHref(v.id)}/d/${encodeURIComponent(d.id)}`); }
  const pulled = Object.keys(DK.parts).filter(k => k.startsWith(v.id + '|')).map(k => [k, DK.parts[k].busy]), osig = route.sel ? [DK.orig[`w|${route.sel[1]}`], DK.orig[`c|${v.id}|${route.sel[1]}`], DK.parts[`${v.id}|${route.sel[1]}`]].map(o => o && [o.busy, !!o.v]) : [];
  const keep = (el, fn) => { const top = el.scrollTop, by = dkRowSeen(el); fn(); el.scrollTop = top; if (by()) el.scrollTop += by(); };  // (a list stays where the person scrolled it)
  const put = dkInSight();
  draw('dk-tree', [v.parts, v.said.map(w => [w.kept, w.seg, w.n, w.st]), v.settled, v.open, v.sessions, v.ideas, route.sel, Object.keys(DK.open).filter(k => k.startsWith(route.id + '|')), pulled, LANG], () => keep($('#dkTree'), () => { $('#dkTree').innerHTML = dkTreeHtml(v); }));
  draw('dk-orig', [route.sel, osig, route.sel ? null : v.said.map(w => [w.kept, w.seg, w.n, w.st]), route.sel && (route.sel[0] === 'p' ? v.parts.find(p => p.id === route.sel[1]) : route.sel[0] === 'd' ? dkDecided(v, route.sel[1]) : null), LANG], () => {
    const el = $('#dkOrig'), same = el.dataset.sel === String(route.sel), top = el.scrollTop;
    el.innerHTML = dkOrigHtml(v); el.dataset.sel = String(route.sel); el.scrollTop = same ? top : 0;
  });
  put();
}
// (the first row in sight of the list EL, which M scrolls: what says by how much it has moved since, as when rows came in
// above it; null, when it is not there any more, or the list stood at its top)
function dkRowSeen(el, m = el) {
  const at = x => x.getBoundingClientRect(), rows = to => [...el.querySelectorAll('a[href]')].filter(x => x.getAttribute('href') === to);
  const r = m.scrollTop ? [...el.querySelectorAll('a[href]')].find(x => at(x).height && at(x).bottom > at(m).top) : null;
  if (!r) return () => null;
  const to = r.getAttribute('href'), n = rows(to).indexOf(r), was = at(r).top;
  return () => { const same = rows(to)[n]; return same ? at(same).top - was : null; };
}
// (where there is no room for the two side by side, as on a phone, the original stands under the tree and they scroll as one.
// Written anew they stay on what was in sight, the tree or the original; what is picked in the tree is brought into sight, and
// the way back to the record is back to the row it was picked at, where that stood. What was in sight is asked before they
// are written: a browser may move them by itself meanwhile. To be called when they are)
function dkInSight() {
  const el = $('#dkOrig'), m = el.parentElement, y = x => x.getBoundingClientRect().top - m.getBoundingClientRect().top, by = dkRowSeen($('#dkTree'), m);
  const row = href => [...$('#dkTree').querySelectorAll('a[href]')].find(x => x.getAttribute('href') === href), sel = route.sel ? `${dkHref(route.id)}/${route.sel[0]}/${encodeURIComponent(route.sel[1])}` : '';
  const was = el.dataset.sel, top = m.scrollTop, at = y(el), tree = at > 40, r = sel && row(sel), h = r ? y(r) : 0;
  return () => {
    const t = $('#dkTree').getBoundingClientRect(), other = el.dataset.sel !== was;
    if (!t.height || el.getBoundingClientRect().top < t.bottom - 1) return;
    if (other && sel && tree) Object.assign(m.dataset, { top, row: r ? sel : '', h });  // (picked in the tree, not in the original that was open)
    const back = other && !sel && m.dataset.row && row(m.dataset.row);
    const to = other ? (sel ? m.scrollTop + y(el) : back ? m.scrollTop + y(back) - m.dataset.h : +m.dataset.top || 0) : tree ? (by() === null ? top : m.scrollTop + by()) : m.scrollTop + y(el) - at;
    if (Math.abs(m.scrollTop - to) > 1) m.scrollTop = to;  // (not touched for nothing: a list gliding on under a finger would stop)
  };
}

// ---------- what was said, by day ----------
async function dkLoadSaid(force) {
  if (DK.saidBusy || document.hidden || (!force && Date.now() - DK.saidAt < 6000)) return;
  DK.saidBusy = true;
  try { const j = await dkGet(`/api/words?since=${Math.floor(Date.now() / 1000 - DK.saidDays * 86400)}&limit=1000`); if (j) DK.said = j; } catch {}
  DK.saidAt = Date.now(); DK.saidBusy = false;
  if (dkOn()) render();
}
// (how what was said stands, in a word: carried out, under way, the person's to settle, only kept, failed, dropped. A
// sentence worked out and handed on stands as the words it became stand in the session they went to)
const DLEDGER = { done: ['落实了', 'Carried out', 'done'], go: ['在办', 'Under way', 'go'], you: ['等你定', 'Yours to settle', 'you'], kept: ['只记着', 'Only kept', 'idea'], failed: ['没成', 'Failed', 'you'], off: ['放下了', 'Dropped', 'idle'] };
// (how a step stands: as the words it became stand in the session they went to, by when they were handed on; as the
// thought it was kept as stands now, which may have been used or dropped elsewhere since)
function dkStepFate(nx, state, words, ideas) {
  if (state === 'answering') return 'go';
  if (!nx) return state === 'failed' ? 'failed' : 'done';
  if (nx.state === 'done') { const x = nx.kept && dkWordIn(words, nx.kept, nx.prompt, nx.at); return x && x.st === 'go' ? 'go' : x && ['cut', 'none'].includes(x.st) ? 'failed' : 'done'; }
  const i = ['kept', 'dropped'].includes(nx.state) && nx.idea && (ideas || []).find(y => y.id === nx.idea);
  if (i) return { open: 'kept', used: 'done', dropped: 'off' }[i.state] || 'kept';
  return { open: 'you', going: 'go', kept: 'kept', dropped: 'off' }[nx.state] || 'failed';
}
function dkRowFate(w, words, ideas) {
  if (w.work || (w.ask && w.next)) return dkStepFate(w.next, w.state, words, ideas);  // (a question the record had nothing on stands as the step offered for it)
  if (w.gone) return 'off';
  if (w.held) return 'you';
  if (w.show) return 'done';
  if (w.ask) return { asking: 'go', failed: 'failed' }[w.st] || 'done';
  if (w.idea) return { idea: 'kept', used: 'done', dropped: 'off' }[w.st] || 'kept';
  return { go: 'go', cut: 'failed', none: 'failed', failed: 'failed' }[w.st] || 'done';  // (a word the next one was said on top of is carried on by that one)
}
function dkBuildSaid() { $('#view').innerHTML = dkFrame(`<div class="dk-page"><div class="dk-panel dk-said" id="dkSaid"><div class="dk-wait">${tt('读取中……', 'Loading…')}</div></div></div>`); dkLoadSaid(true); }
function dkDrawSaid() {
  dkLoad(); dkLoadSaid();
  const j = DK.said;
  if (!j) return;
  draw('dk-said', [j.words.map(w => [w.kept, w.seg, w.n, w.st, w.matter, w.how]), j.ideas.map(i => [i.id, i.state, i.matter]), (j.asks || []).map(a => [a.id, a.state, a.kind]), [...(j.work || []), ...(j.asks || [])].map(a => [a.id, a.state, a.next && [a.next.state, a.next.kept, a.next.matter, a.next.idea]]), (j.unsaid || []).map(a => a.id), DK.saidFate, (j.shown || []).length, DK.move, DK.saidDays, LANG], () => {
    const ms = j.matters.filter(m => !m.into && !m.hidden), name = id => (j.matters.find(m => m.id === id) || {}).title || '';
    // (a sentence worked out and handed on is one line, its own: not a second one for the words it became in the session, nor for the thought it was kept as)
    // (… the very words: the ones said in that session when the sentence was handed on, not others that only read alike)
    const work = j.work || [], stepped = [...work, ...(j.asks || []).filter(a => a.kind === 'ask' && a.next)], kept = new Set(stepped.map(a => a.next && a.next.idea).filter(Boolean));
    const gone = new Set(stepped.map(a => a.next && a.next.state === 'done' && a.next.kept && dkWordIn(j.words, a.next.kept, a.next.prompt, a.next.at)).filter(Boolean).map(w => `${w.kept}.${w.seg}.${w.n}`));
    const all = [...work.map(a => ({ work: a.id, key: a.id, text: a.text, at: a.at, matter: (a.next && a.next.matter) || a.matter, next: a.next, state: a.state })),
      ...(j.unsaid || []).map(a => ({ gone: a.id, key: a.id, text: a.text, at: a.at, matter: a.matter, st: 'dropped' })),
      ...j.words.filter(w => !gone.has(`${w.kept}.${w.seg}.${w.n}`)).map(w => ({ ...w, key: `${w.kept}.${w.seg}.${w.n}` })), ...(j.asks || []).filter(a => a.kind === 'ask').map(a => ({ ask: a.id, key: a.id, text: a.text, at: a.at, matter: (a.next && a.next.matter) || '', next: a.next, state: a.state, st: { answering: 'asking', failed: 'failed' }[a.state] || 'asked' })),
      ...(j.shown || []).map(a => ({ ...a, key: a.show, st: 'shown' })),
      ...(j.asks || []).filter(a => a.kind === 'say').map(a => ({ held: a.id, key: a.id, text: a.text, at: a.at, matter: a.matter, why: a.why, st: 'held' })), ...j.ideas.filter(i => i.at >= Date.now() / 1000 - DK.saidDays * 86400 && !kept.has(i.id)).map(i => ({ idea: i.id, key: i.id, text: i.text, at: i.at, matter: i.matter, st: i.state === 'open' ? 'idea' : i.state, how: i.how, used: i.used }))].sort((a, b) => b.at - a.at);
    for (const w of all) w.fate = dkRowFate(w, j.words, j.ideas);
    const n = Object.fromEntries(Object.keys(DLEDGER).map(k => [k, all.filter(w => w.fate === k).length])), pick = DLEDGER[DK.saidFate] ? DK.saidFate : '';
    const days = new Map();
    for (const w of all) { if (pick && w.fate !== pick) continue; const k = dkDay(w.at); if (!days.has(k)) days.set(k, []); days.get(k).push(w); }
    const row = w => {
      if (w.gone) return `<div class="dk-srow"><time>${dkClock(w.at)}</time>${dkDot('idle')}<div class="b"><div class="t">${esc(w.text)}</div><div class="s">${dkChip('idle', tt('放下了', 'Dropped'))}<span class="to">${esc(tt(`判断是给 ${name(w.matter) || '一件事'} 的，你取消了，没有发出`, `Read as being for ${name(w.matter) || 'a matter'}; you cancelled it, and it was not sent`))}</span><a class="dk-lnk" href="#/a/${esc(w.gone)}">${tt('看来龙去脉', 'See what became of it')}</a></div></div></div>`;
      if (w.work || (w.ask && w.next)) {
        const nx = w.next || {}, f = DLEDGER[w.fate], idea = nx.idea && j.ideas.find(i => i.id === nx.idea), none = w.ask ? tt('记录里没有', 'The record has nothing on it') : tt('没对上哪件事', 'It fits no matter');
        const how = w.state === 'answering' ? tt(`${none}，在查记录`, `${none}: the record is being read`) : nx.state === 'done' ? tt(`交给了 ${[name(nx.matter), nx.session].filter(Boolean).join(' · ') || '一条会话'}`, `Handed to ${[name(nx.matter), nx.session].filter(Boolean).join(' · ') || 'a session'}`)
          : nx.state === 'open' ? tt(`${none}：下一步等你定`, `${none}: the next step is yours`) : idea && idea.state === 'used' ? tt('记成了想法，后来用上了', 'Kept as a thought, and used since') : idea && idea.state === 'dropped' ? tt('记成了想法，后来放下了', 'Kept as a thought, and dropped since')
            : nx.state === 'kept' ? tt('没有要做的，记成了想法', 'Nothing to be done: kept as a thought') : nx.state === 'dropped' ? tt('你放下了', 'You dropped it') : nx.state === 'going' ? tt('正在交出去', 'Being handed on') : tt('没查成', 'It could not be worked out');
        return `<div class="dk-srow"><time>${dkClock(w.at)}</time>${dkDot(f[2])}<div class="b"><div class="t">${esc(w.text)}</div><div class="s">${dkChip(f[2], tt(f[0], f[1]))}<span class="to">${esc(how)}</span><a class="dk-lnk" href="#/a/${esc(w.work || w.ask)}">${tt('看来龙去脉', 'See what became of it')}</a>${nx.state === 'done' && nx.kept ? `<a class="dk-lnk" href="${dkK(nx.kept)}" data-dk-full>${tt('进入会话', 'Open the session')}</a>` : ''}</div></div></div>`;
      }
      const [zh, en, st] = DWST[w.st] || DWST.none, label = w.st === 'done' && !w.steps ? tt('答了', 'Answered') : tt(zh, en), how = DHOW[w.how];
      if (w.held) return `<div class="dk-srow"><time>${dkClock(w.at)}</time>${dkDot('you')}<div class="b"><div class="t">${esc(w.text)}</div><div class="s">${dkChip('you', tt('还没发出', 'Not sent yet'))}<span class="to">${esc(tt(`判断是给 ${name(w.matter) || '一件事'} 的`, `Read as being for ${name(w.matter) || 'a matter'}`))}</span><a class="dk-lnk" href="#/desk" data-dk-held="${esc(w.held)}" data-text="${esc(w.text)}" data-matter="${esc(w.matter)}" data-why="${esc(w.why || '')}">${tt('现在定', 'Settle it')}</a></div></div></div>`;
      if (w.show) { const [card, span] = String(w.card || '').split(':'); return `<div class="dk-srow"><time>${dkClock(w.at)}</time>${dkDot('idle')}<div class="b"><div class="t">${esc(w.text)}</div><div class="s">${dkChip('idle', tt('调出来了', 'Called up'))}<span class="to">${esc(dkCardSay(card, w.matter, span))}</span><a class="dk-lnk" href="${dkCardHref(card, w.matter, span)}">${tt('再打开', 'Open it again')}</a></div>${dkLooked(w.looked)}</div></div>`; }
      if (w.ask) return `<div class="dk-srow"><time>${dkClock(w.at)}</time>${dkDot((DWST[w.st] || DWST.asked)[2])}<div class="b"><div class="t">${esc(w.text)}</div><div class="s">${dkChip((DWST[w.st] || DWST.asked)[2], tt(...(DWST[w.st] || DWST.asked)))}<span class="to">${tt('读记录答的，没叫醒会话', 'Answered from the record; no session woken')}</span><a class="dk-lnk" href="#/a/${esc(w.ask)}">${tt('看答案', 'See the answer')}</a></div></div></div>`;
      const pick = DK.move === w.key ? `<select class="dk-sel" data-dk-moveto="${esc(w.key)}" aria-label="${tt('改到哪件事', 'Move to which matter')}"><option value="">${w.idea ? tt('不属于哪件事', 'No matter') : tt('按数出来的', 'As counted')}</option>${ms.map(m => `<option value="${esc(m.id)}"${m.id === w.matter ? ' selected' : ''}>${esc(m.title)}</option>`).join('')}</select>`
        : `<button type="button" class="dk-lnk" data-dk-move="${esc(w.key)}">${tt('改', 'Change')}</button>`;
      const open = w.idea ? '' : `<a class="dk-lnk" href="${dkHref(w.matter)}/w/${encodeURIComponent(w.key)}">${tt('看这一轮', 'See the turn')}</a>`;
      const fate = w.idea && w.st === 'idea' ? `<button type="button" class="dk-lnk" data-dk-idea="${esc(w.idea)}" data-to="dropped">${tt('放下', 'Drop')}</button>` : w.idea ? `<button type="button" class="dk-lnk" data-dk-idea="${esc(w.idea)}" data-to="open">${tt('捡回来', 'Take up again')}</button>` : '';
      return `<div class="dk-srow"><time>${dkClock(w.at)}</time>${dkDot(st)}<div class="b"><div class="t">${esc(w.text)}</div><div class="s">${dkChip(st, label)}<span class="to">${w.matter ? `<a href="${dkHref(w.matter)}">${esc(name(w.matter))}</a>` : tt('想法 · 还没变成事', 'An idea, no matter yet')}${w.session ? ` · ${esc(w.session)}` : ''}</span>
        ${how ? `<span class="how" title="${tt('凭什么算到这件事', 'Why it counts as this matter')}">${tt(...how)}</span>` : ''}${pick}${open}${fate}</div></div></div>`;
    };
    const open = n.you + n.failed;
    $('#dkSaid').innerHTML = `<div class="dk-ph"><h2>${tt('说过的话，落实了没有', 'What you said, and what became of it')}</h2><span class="hint">${tt(`最近 ${DK.saidDays} 天 ${all.length} 句${open ? `，${open} 句还没有下文` : '，每一句都有下文'}。每句写着去了哪、怎么落实的；归错了事就改，改了以后都按你说的算。`, `${all.length} in the last ${DK.saidDays} days${open ? `, ${open} of them with no end yet` : ', each with its end'}. Each says where it went and how it was carried out; change one that went to the wrong matter and your word stands.`)}</span></div>
      <div class="dk-fates" role="group" aria-label="${tt('按落实情况看', 'By how they stand')}"><button type="button" class="dk-fate${pick ? '' : ' on'}" data-dk-fate="" aria-pressed="${!pick}">${tt('全部', 'All')}<b>${all.length}</b></button>${Object.entries(DLEDGER).filter(([k]) => n[k] || k === pick).map(([k, f]) => `<button type="button" class="dk-fate st-${f[2]}${k === pick ? ' on' : ''}" data-dk-fate="${k}" aria-pressed="${k === pick}">${dkDot(f[2])}${tt(f[0], f[1])}<b>${n[k]}</b></button>`).join('')}</div>
      ${[...days].map(([k, ws]) => `<h3 class="dk-dayh">${k === dkDay(Date.now() / 1000) ? tt('今天', 'Today') : k}<span>${ws.length}</span></h3>${ws.map(row).join('')}`).join('') || `<div class="dk-none">${tt('这几天没说过话。', 'Nothing said in these days.')}</div>`}
      <div class="dk-more"><button type="button" class="dk-btn" data-dk-days>${tt('再往前 7 天', '7 more days back')}</button></div>`;
  });
}

// ---------- a sync on a matter: what happened, what was thrown in, a check, what is open ----------
function dkSyncState(id) { return DK.sync[id] || (DK.sync[id] = { v: null, at: 0, busy: false, again: false, none: false, cid: '', answers: {}, result: null, sending: false }); }
// (what a reading brings. Its questions are the ones being answered: other questions, and the answers are for nothing. A
// reading begun before the answers went in knows no result, and takes none away)
function dkSyncTake(c, v) {
  c.none = !v;
  if (!v) return;
  if (v.check !== c.cid) { c.cid = v.check; c.answers = {}; c.result = null; }
  if (v.result) c.result = v.result;
  c.v = v;
}
async function dkLoadSync(id, force) {
  const c = dkSyncState(id);
  if (c.busy) { if (force) c.again = true; return; }  // (asked anew while a reading is out, which may be from before the change: read once more after it)
  if (document.hidden || (!force && Date.now() - c.at < 20000)) return;
  c.busy = true;
  try { const v = await dkGet(`/api/sync?id=${encodeURIComponent(id)}${c.cid ? `&check=${encodeURIComponent(c.cid)}` : ''}`); if (v && v.id && v.id !== id) c.v = null; else dkSyncTake(c, v); } catch {}  // (made one with another since: that one's, on its own page)
  c.at = Date.now(); c.busy = false;
  if (c.again) { c.again = false; return dkLoadSync(id, true); }
  if (dkOn()) render();
}
// (the matter aligned on: the one the address names; else the one most due, else the one last said in)
function dkSyncId() {
  if (route.id) return route.id;
  const d = DK.d;
  if (!d) return '';
  // (the pick stands while its matter is there. A new one: the one most due that was not gone through on this visit;
  // with none due, the one last said in, unless something was gone through just now: then nothing is left to do)
  if (DK.align && d.cards.some(c => c.id === DK.align)) return DK.align;
  const due = dkDues().find(c => !DK.aligned.has(c.id));
  DK.align = due ? due.id : DK.aligned.size ? '' : ((d.cards.filter(c => c.active).sort((a, b) => (b.said_at || 0) - (a.said_at || 0))[0] || d.cards[0] || {}).id || '');
  return DK.align;
}
// (the matter the page shows: what a button on it acts on, whatever has been picked since it was drawn)
function dkSyncShown() { const el = $('#dkSync'); return (el && el.dataset.mid) || ''; }
function dkBuildSync() {
  DK.align = '';
  $('#view').innerHTML = dkFrame(`<div class="dk-al${pjOn() ? ' one' : ''}"><div class="dk-all" id="dkAlignL"${pjOn() ? ' hidden' : ''}></div><div class="dk-panel dk-sync" id="dkSync"><div class="dk-wait">${tt('读取中……', 'Loading…')}</div></div></div>`);
  if (dkSyncId()) dkLoadSync(dkSyncId(), true);
}
// (the left of the page: what the bot found across every matter, each kind a thread; and which matter to go through)
const dkUnread = d => d.cards.some(c => c.active && c.kind === 'repo' && c.unread);
function dkAlignTop(id) {
  const d = DK.d;
  if (!d) return '';
  const of = x => [(dkMatter(x.matter) || {}).title, x.title].filter(Boolean).join(' · '), day = c => (c.synced ? (d.now - c.synced) / 86400 : 0);
  // (each kind a thread: how many there are is said; the list comes when it is pulled)
  const kind = (key, st, label, list) => (list.length ? dkThread('a:' + key, `${dkDot(st)}<b>${label}</b><span class="n">${list.length}</span>`, () => `<div class="dk-decs">${list.join('')}</div>`) : '');
  const due = dkDues();
  const finds = kind('you', 'you', tt('等你回答', 'Waiting on you'), d.asks.map(x => `<a class="dk-decr two" href="${dkK(x.kept)}"><span class="w">${esc(of(x))}</span><small>${esc(x.ask || tt('停在一个提示上', 'Stopped at a prompt'))}</small></a>`))
    + kind('dec', 'idea', tt('这一天替你定的', 'Decided for you in the last day'), d.decided.map(x => `<div class="dk-decr two"><span class="w">${esc(x.what)}</span><small>${esc([(dkMatter(x.matter) || {}).title, x.in].filter(Boolean).join(' · '))}</small><span><button type="button" class="dk-lnk" data-dk-over data-m="${esc(x.matter || '')}" data-what="${esc(x.what)}">${tt('推翻', 'Overturn')}</button></span></div>`).concat(d.decided_n > d.decided.length ? [`<div class="dk-none">${tt(`只列了最近 ${d.decided.length} 条，一共 ${d.decided_n} 条。`, `The latest ${d.decided.length} of ${d.decided_n} are listed.`)}</div>`] : []))
    + kind('rel', 'done', tt('做完了，没发', 'Done, not released'), d.cards.filter(c => c.active && c.ships && c.ahead).map(c => `<a class="dk-decr two" href="${dkHref(c.id)}"><span class="w">${esc(c.title)}</span><small>${tt(`${Number(c.ahead).toLocaleString()} 个提交在上次发布之后`, `${Number(c.ahead).toLocaleString()} commits since the last release`)}</small></a>`))
    + kind('due', 'idle', tt('说过话，还没对过', 'Spoken in, not gone through'), due.map(x => dkMatter(x.id)).filter(Boolean).map(c => `<a class="dk-decr two" href="#/sync/${encodeURIComponent(c.id)}"><span class="w">${esc(c.title)}</span><small>${c.synced ? tt(`${Math.floor(day(c))} 天没对过了`, `not gone through for ${Math.floor(day(c))} d`) : tt('说了不少话，还没对过', 'much was said in it; never gone through')}</small></a>`));
  // (which are not released is not known yet: said, and not that there is none)
  const rel = dkUnread(d) ? `<div class="dk-none">${DK.err ? tt('有没有做完了还没发的，这次没读到，过一会儿会再读。', 'Whether anything is done and not released could not be read this time, and is read again shortly.') : tt('在看有没有做完了还没发的……', 'Looking for what is done and not released…')}</div>` : '';
  // (the matters to align on: the one in hand and those last said in; the rest behind a thread)
  const act = d.cards.filter(c => c.active).sort((a, b) => (b.id === id) - (a.id === id) || (b.said_at || 0) - (a.said_at || 0)), dueIds = new Set(due.map(x => x.id));
  const pick = c => `<a class="dk-pullh pick${c.id === id ? ' cur' : ''}" href="#/sync/${encodeURIComponent(c.id)}">${dkDot(c.st)}<b>${esc(c.title)}</b><span class="t">${dueIds.has(c.id) ? tt('该对一下了', 'due') : ''}</span></a>`;
  const more = DK.th.has('a:more'), list = more ? act : act.slice(0, 7);
  return `<header class="dk-says"><div class="k">${tt('对齐', 'Align')}</div><h1>${tt('bot 把发现的摆出来，再和你对一件事。', 'The bot shows what it found, then goes through one matter with you.')}</h1></header>
    <section><h2 class="dk-h">${tt('发现的', 'Found')}<small>${tt('所有的事里，数出来的', 'across every matter, counted')}</small></h2>
      ${finds ? `<div class="dk-sheet">${finds}</div>` : rel ? '' : `<div class="dk-none">${tt('现在没有要你知道的问题。', 'Nothing that you need to know of just now.')}</div>`}${rel}</section>
    <section><h2 class="dk-h">${tt('对哪件事', 'Align on')}</h2><div class="dk-sheet">${list.map(pick).join('')}${act.length > 7 ? `<button type="button" class="dk-pullh more" data-dk-th="a:more"><b>${more ? tt('只看最近的几件', 'Only the latest few') : tt(`另外 ${act.length - 7} 件`, `${act.length - 7} more`)}</b></button>` : ''}</div></section>`;
}
// (an answer picked or taken back: not once they are on their way, and not after)
function dkSyncAnswer(c, qid, o) { if (!c || c.result || c.sending) return; if (c.answers[qid] === o) delete c.answers[qid]; else c.answers[qid] = o; }
// (the answers handed in, once: what comes back is what the record made of those, and it is what is shown)
async function dkSyncCheck(c, id) {
  if (!c || c.result || c.sending || !Object.keys(c.answers).length) return;
  c.sending = true; render();
  const j = await dkAct({ do: 'check', id, check: c.cid, answers: { ...c.answers } }, true);
  c.sending = false;
  if (j.ok && j.results) c.result = j;
  else { toast(j.msg || tt('这几题变了，重新读一下', 'These questions have changed: reading them again'), false); dkLoadSync(id, true); }
  render();
}
// (a question of the check, in words: what is asked, what each answer says, and what the record gives)
function dkCheckSay(q, title) {
  if (q.kind === 'release') return { q: tt(`${title} 做完的东西发出去了吗？`, `Has what is done in ${title} been released?`), o: { released: tt(`已经发了（最新发布 ${q.tag}）`, `Yes (the latest release is ${q.tag})`), unreleased: tt('做完了，还没发', 'Done, not released'), unsure: tt('不清楚', 'Not sure') },
    t: { released: tt(`已经发了：最新发布是 ${q.tag}，之后没有新的提交`, `released: the latest is ${q.tag}, with no commit since`), unreleased: tt(`还没发：${q.tag} 之后有 ${Number(q.n || 0).toLocaleString()} 个提交`, `not released: ${Number(q.n || 0).toLocaleString()} commits since ${q.tag}`) } };
  if (q.kind === 'decided') return { q: tt(`「${q.what}」是谁定的？`, `Who decided “${q.what}”?`), o: { you: tt('我定的', 'I did'), agent: tt('替我定的', 'It was decided for me'), none: tt('不记得定过', 'I do not recall it') }, t: { you: tt('你定的', 'you decided it'), agent: tt('替你定的', 'it was decided for you') } };
  if (q.kind === 'open') return { q: tt('这几件里，哪一件还开着？', 'Which of these is still open?'), o: q.titles, t: q.titles };
  return { q: tt('现在有会话停在提示上等你回答吗？', 'Is a session stopped at a prompt, waiting for your answer?'), o: { yes: tt('有', 'Yes'), no: tt('没有', 'No') }, t: { yes: tt('有', 'yes, one is'), no: tt('没有', 'no, none is') } };
}
function dkSyncHtml(v, c) {
  const n = x => Number(x || 0).toLocaleString(), open = c.open || (c.open = new Set());
  const none = t => `<div class="dk-none">${t}</div>`;
  // (a number is how many there are; a list that is shorter than its number says so)
  const rest = (shown, all) => (all > shown ? none(tt(`只列了最近 ${n(shown)} 条，一共 ${n(all)} 条。`, `The latest ${n(shown)} of ${n(all)} are listed.`)) : '');
  // (a list is a line with its number until it is pulled: what is gone through is chosen, not poured out)
  const fold = (key, label, count, body) => (count ? `<div class="dk-pull${open.has(key) ? ' on' : ''}"><button type="button" class="dk-pullh" data-dk-fold="${key}" aria-expanded="${open.has(key)}"><b>${label}</b><span class="n">${n(count)}</span><span class="chev">${I.chev}</span></button>${open.has(key) ? `<div class="dk-pullb"><div class="dk-decs">${body()}</div></div>` : ''}</div>` : '');
  const sec = (title, hint, body) => `<section class="dk-ss"><h2 class="dk-h">${title}<small>${hint}</small></h2>${body}</section>`;
  const quiet = !(v.said_n || v.commits_n || v.tags_n || v.moved_n || v.decided_n);
  const stat = (num, label, more = '') => `<div><b>${n(num)}${more}</b><span>${label}</span></div>`;
  const lists = fold('tags', tt('发布', 'Releases'), v.tags_n, () => v.tags.map(t => `<a class="dk-decr two" href="${dkHref(v.id)}/p/${encodeURIComponent('g:' + t.name)}"><span class="w">${esc(t.name)}</span><small>${esc(t.text)}</small><time>${dkDate(t.at)}</time></a>`).join('') + rest(v.tags.length, v.tags_n))
    + fold('moved', tt('动过的部分', 'Parts that moved'), v.moved_n, () => v.moved.map(p => `<a class="dk-decr" href="${dkHref(v.id)}/p/${encodeURIComponent(p.id)}"><span class="dk-chip st-sg-${p.stage === 'done' && !v.ships ? 'out' : p.stage}">${dkStageName(p.stage, v.ships)}</span><span class="w">${esc(p.title)}</span><small>${esc(p.now)}</small><time>${p.at ? dkDate(p.at) : ''}</time></a>`).join('') + rest(v.moved.length, v.moved_n))
    + fold('decided', tt('定下来的', 'Decided'), v.decided_n, () => v.decided.map(d => `<a class="dk-decr" href="${dkHref(v.id)}/p/${encodeURIComponent('t:' + d.task)}"><span class="by ${d.by === 'you' ? 'you' : d.by === 'agent' ? 'agent' : ''}">${d.by === 'you' ? tt('你定的', 'you') : d.by === 'agent' ? tt('替你定的', 'for you') : tt('定下来的', 'decided')}</span><span class="w">${esc(d.what)}</span><small>${esc(d.in)}</small><time>${d.at ? dkDate(d.at) : ''}</time></a>`).join('') + rest(v.decided.length, v.decided_n))
    + fold('ideas', tt('你扔进来的', 'What you threw in'), v.ideas_n || v.ideas.length, () => v.ideas.map(i => `<div class="dk-decr"><span class="by ${i.state === 'open' ? '' : 'you'}">${i.state === 'open' ? tt('收着', 'kept') : i.state === 'used' ? tt('用上了', 'used') : tt('放下了', 'dropped')}</span><span class="w">${esc(i.text)}</span><small>${i.matter ? esc(v.title) : tt('还没归到哪件事', 'of no matter yet')}</small><span>${i.state === 'open' ? `${i.matter ? '' : `<button type="button" class="dk-lnk" data-dk-ideato="${esc(i.id)}">${tt('归到这件事', 'It is for this')}</button> `}<button type="button" class="dk-lnk" data-dk-idea="${esc(i.id)}" data-to="used">${tt('用上了', 'Used')}</button> <button type="button" class="dk-lnk" data-dk-idea="${esc(i.id)}" data-to="dropped">${tt('放下', 'Drop')}</button>` : ''}</span></div>`).join('') + rest(v.ideas.length, v.ideas_n))
    + fold('open', tt('开着的事', 'What is open'), v.open.length, () => v.open.map(p => `<div class="dk-decr"><span class="dk-chip st-sg-${p.stage}">${dkStageName(p.stage, v.ships)}</span><a class="w" href="${dkHref(v.id)}/p/${encodeURIComponent(p.id)}">${esc(p.title)}</a><small>${esc(p.next || p.now || '')}</small><span><button type="button" class="dk-lnk" data-dk-task="${esc(p.id.slice(2))}" data-to="done">${tt('做完了', 'Done')}</button> <button type="button" class="dk-lnk" data-dk-task="${esc(p.id.slice(2))}" data-to="backlog">${tt('先搁着', 'Put aside')}</button></span></div>`).join(''));
  const happened = `<div class="dk-stats5">${stat(v.said_n, tt('你说的话', 'Words of yours'))}${stat(v.commits_n, tt('提交', 'Commits'), v.commits_more ? '+' : '')}${stat(v.tags_n, tt('发布', 'Releases'))}${stat(v.moved_n, tt('动过的部分', 'Parts that moved'))}${stat(v.decided_n, tt('定下来的', 'Decided'))}</div>
    ${quiet ? none(tt('这段时间这件事没有动静。', 'Nothing happened in this matter meanwhile.')) : ''}${lists ? `<div class="dk-sheet in">${lists}</div>` : ''}`;
  const R = c.result, res = R && Object.fromEntries(R.results.map(r => [r.id, r])), lock = !!(R || c.sending);
  const checks = v.checks.map(q => {
    const r = res && res[q.id], w = dkCheckSay(r || q, v.title), mine = r ? r.yours : c.answers[q.id];  // (once answered: the answer the record was handed, not what the buttons last showed)
    const told = !r ? '' : r.moved ? `<small class="r">${tt('你答的时候记录变了，这一题不算。', 'The record changed while you answered: this one is not counted.')}</small>`
      : r.right ? `<small class="r">${tt('和记录一样', 'As the record has it')}</small>`
        : `<small class="r">${tt('记录里是：', 'The record says: ')}${esc(w.t[r.truth] || r.truth)}${r.kind === 'decided' ? ` · <a href="${dkHref(v.id)}/p/${encodeURIComponent('t:' + r.task)}">${tt('看这条决定', 'see where')}</a>` : ''}</small>`;
    return `<div class="dk-q${r ? (r.moved ? ' moved' : r.right ? ' ok' : ' bad') : ''}"><p>${esc(w.q)}</p><div class="os">${q.options.map(o => `<button type="button" class="dk-o${mine === o ? ' on' : ''}" data-dk-ans="${esc(q.id)}" data-o="${esc(o)}" ${lock ? 'disabled' : ''}>${esc(w.o[o] || o)}</button>`).join('')}</div>${told}</div>`;
  }).join('');
  const checkFoot = !v.checks.length ? none(tt('这件事现在没有可对的题。', 'Nothing to check in this matter just now.'))
    : R ? `<div class="dk-res ${R.wrong ? 'bad' : 'ok'}">${!R.asked ? tt('你答的时候记录变了，这次没有可比的。', 'The record changed while you answered: nothing could be compared.') : R.wrong ? tt(`${R.asked} 题里有 ${R.wrong} 处和记录不一样，上面标出来了。`, `${R.wrong} of ${R.asked} differ from the record; they are marked above.`) : tt(`${R.asked} 题都和记录一样。`, `All ${R.asked} are as the record has them.`)}${R.asked && R.moved ? tt(`另有 ${R.moved} 题答的时候记录变了，不算。`, ` ${R.moved} more changed in the record meanwhile and are not counted.`) : ''}</div>`
      : `<div class="dk-more"><button type="button" class="dk-btn key" data-dk-check ${Object.keys(c.answers).length && !c.sending ? '' : 'disabled'}>${c.sending ? tt('在对……', 'Checking…') : tt('对一下', 'Check')}</button><span class="hint">${tt('答几题都行。只告诉你哪里和记录不一样。', 'Answer as many as you like. Only what differs from the record is told.')}</span></div>`;
  return `<header class="dk-synh"><h1><a href="${dkHref(v.id)}">${esc(v.title)}</a></h1><span class="hint">${v.last ? tt(`上次对过是 ${dkDate(v.last)}，下面是那之后的事。`, `Last gone through on ${dkDate(v.last)}: what follows is since then.`) : tt('这件事还没对过，下面是最近 7 天的事。', 'Never gone through yet: what follows is the last 7 days.')}</span></header>
      ${sec(tt('这段时间', 'Meanwhile'), tt('数出来的，点一行看它里面的', 'counted; pull a line to see what is on it'), happened)}
      ${sec(tt('对一下', 'A check'), tt('看看你的印象和记录是不是一样', 'your picture against the record'), `${checks}${checkFoot}`)}
      <div class="dk-more"><button type="button" class="dk-btn key" data-dk-synced>${tt('这件事对齐完了', 'Done aligning on this')}</button><span class="hint">${tt('下次对齐从这一页读到的地方算起。', 'The next time begins where this page was read.')}</span></div>`;
}
function dkDrawSync() {
  dkLoad();
  const id = dkSyncId(), d = DK.d, el = $('#dkSync');
  if (id) dkLoadSync(id);
  const c = DK.sync[id], v = c && c.v;
  draw('dk-alignl', [id, d && [d.asks, d.decided, d.decided_n, d.cards.map(x => [x.id, x.title, x.st, x.active, x.ahead, x.synced, x.said_at, x.words]), dkDues().map(x => [x.id, Math.floor(x.days)]), dkUnread(d) && [DK.err]], [...DK.th], LANG], () => { const l = $('#dkAlignL'), top = l.scrollTop; l.innerHTML = dkAlignTop(id); l.scrollTop = top; });
  if (!v) {  // (nothing of another matter is left standing while this one is read: its buttons would act on what is no longer shown)
    const say = c && c.none ? tt('没有这件事了。', 'This matter is gone.') : d && !d.cards.length ? tt('还没有事可以对齐。', 'There is no matter to align on yet.')
      : d && !id ? tt('现在没有要对齐的了。左边可以挑一件再对。', 'Nothing is left to align on just now. Pick one on the left to go through it again.') : tt('读取中……', 'Loading…');
    draw('dk-sync', ['wait', id, say, LANG], () => { el.dataset.mid = ''; el.innerHTML = `<div class="dk-wait">${say}</div>`; });
    return;
  }
  draw('dk-sync', [v.id, v.now, v.check, c.answers, c.result, c.sending, [...(c.open || [])], LANG], () => {
    const top = el.dataset.mid === v.id ? el.scrollTop : 0;
    el.dataset.mid = v.id; el.innerHTML = dkSyncHtml(v, c); el.scrollTop = top;
  });
}

// ---------- a matter's product, where it is a page: shown inside, remarked on, and the remarks turned into work ----------
// The product stays a page of its own origin in a frame that may run its scripts and keep its own sign-in, and may not
// move this window; nothing of it is read from here (a browser does not let one origin read another), so a remark is put
// at a spot of what is in view, and says so. A page of this deck's own origin is never framed: it could act as the person.
const DNOTE = { open: ['开着', 'Open', 'idle'], sent: ['发给会话了', 'Sent to its session', 'go'], task: ['记成待办了', 'Kept as a task', 'done'] };
function dkProdState(id) { return DK.prod[id] || (DK.prod[id] = { v: null, at: 0, busy: false, none: false, mark: false, draft: null, sending: false, page: null, adding: false }); }
// (a matter has pages, each by the name it was given. The one in view: the one picked here (NAME given: picked now), else
// the one last given or shown, which is what the server says. `url`, `page`, `ask` and `by` of what was read are then that one's)
function dkProdPick(c, name) {
  if (name !== undefined) { c.page = name; c.adding = false; }
  const v = c.v;
  if (!v) return;
  if (v.last === undefined) v.last = v.page || '';
  const ps = v.pages || [], same = (a, b) => String(a).trim().toLowerCase() === String(b).trim().toLowerCase();
  const cur = (c.page !== null && ps.find(p => same(p.name, c.page))) || ps.find(p => p.name === v.last) || ps[0] || null;
  v.url = cur ? cur.url : ''; v.page = cur ? cur.name : ''; v.ask = !!(cur && cur.ask); v.by = cur ? cur.by || '' : '';
}
// (a page's name as it is shown: the one it was given, or where it is)
function dkPageName(p) { if (p.name) return p.name; try { return new URL(p.url).host || p.url; } catch { return p.url; } }
function dkProdTabs(v, add = false) {
  const ps = v.pages || [];
  if (ps.length < 2 && !add) return '';
  return `<div class="dk-pgs" role="tablist" aria-label="${tt('这件事的页面', 'The pages of this matter')}">${ps.map(p => `<button type="button" role="tab" class="dk-pgt${p.name === v.page ? ' on' : ''}" aria-selected="${p.name === v.page}" data-dk-pg="${esc(p.name)}" data-id="${esc(v.id)}" title="${esc(p.url)}">${esc(dkPageName(p))}</button>`).join('')}${add ? `<button type="button" class="dk-pgt add" data-dk-pgadd title="${tt('再加一个页面', 'Add another page')}">+</button>` : ''}</div>`;
}
// (an address a session put in front of the person that is out on the web: why it is not open, and the two ways to open it. GO: what the button that opens it here carries)
function dkAskHtml(url, who, go) {
  return `<p>${who ? esc(tt(`会话「${who}」想让你看这个地址。它不在这台电脑上，也不在你的网络里，所以没有直接打开。`, `The session “${who}” wants you to see this address. It is not on this machine or your network, so it was not opened by itself.`)) : tt('一条会话想让你看这个地址。它不在这台电脑上，也不在你的网络里，所以没有直接打开。', 'A session wants you to see this address. It is not on this machine or your network, so it was not opened by itself.')}</p>
    <div class="r"><button type="button" class="dk-btn key" ${go}>${tt('在这里打开', 'Open it here')}</button><a class="dk-btn" href="${esc(url)}" target="_blank" rel="noopener noreferrer">${tt('新窗口打开', 'Open in a new window')}</a></div>`;
}
// ---------- a page a session put in front of the person (`amail show`): a card on the desk ----------
// Those not yet seen in this browser are put on the desk, the page of the matter it belongs to picked; with the desk
// not open, they are said once and put there when it next is. Which were seen is told by the deck's own clock (NOW, of
// the same answer; each has a moment of its own): never by this machine's. An address that is not of this machine or
// its network is not loaded by being put there: a matter's page of it waits for the person's word, which the deck
// keeps (`ask`); one of no matter is a card that only asks (`ask:` in the key itself), until they open it.
DK.showTold = new Set(); DK.showSeen = 0; DK.askFrom = {};
function dkShows(list, now) {
  if (!Array.isArray(list) || !list.length || !Number.isFinite(now)) return;
  let seen = Math.max(Number(store.get('deck.dkShowAt', 0)) || 0, DK.showSeen);
  if (!Number.isFinite(seen) || seen <= 0 || seen > now + 1) seen = now - 600;  // (none kept, or one that cannot be: those of the last ten minutes)
  const fresh = list.filter(x => x && Number.isFinite(x.at) && x.at > seen && x.at <= now + 1 && typeof x.url === 'string' && typeof x.id === 'string').sort((a, b) => a.at - b.at);
  if (!fresh.length) return;
  const say = x => { const m = x.matter && dkMatter(x.matter), what = [m && m.title, x.name].filter(Boolean).join(' · ') || x.url, who = x.title || x.from; return who ? tt(`「${who}」把页面放到了台面上：${what}`, `“${who}” put a page on the desk: ${what}`) : tt(`台面上多了一个页面：${what}`, `A page was put on the desk: ${what}`); };
  const told = x => { if (!DK.showTold.has(x.id)) { DK.showTold.add(x.id); toast(say(x)); } };
  if (!dkSurfOn()) return void fresh.forEach(told);
  DK.showSeen = fresh[fresh.length - 1].at; store.set('deck.dkShowAt', DK.showSeen);  // (marked seen before anything is drawn: drawn once, whatever the drawing does)
  for (const x of fresh) {
    const key = x.matter ? 'prod:' + x.matter : (x.near === true || dkSurfHas('web:' + x.url) ? 'web:' : 'ask:') + x.url;
    if (!dkKey(key)) continue;
    if (x.matter) { dkProdPick(dkProdState(x.matter), typeof x.name === 'string' ? x.name : ''); dkLoadProd(x.matter, true); }
    else if (key.startsWith('ask:')) DK.askFrom[x.url] = String(x.title || x.from || '').slice(0, 80);
    dkPush(key);
    told(x);
  }
}
async function dkLoadProd(id, force) {
  const c = dkProdState(id);
  if (c.busy) { c.again = c.again || !!force; return; }  // (shown when it comes, and read once more: what was read before a change is not what stays)
  if (document.hidden || (!force && Date.now() - c.at < 8000)) return;
  c.busy = true;
  try { const v = await dkGet(`/api/product?id=${encodeURIComponent(id)}`); c.v = v || c.v; c.none = !v; dkProdPick(c); } catch {}
  c.at = Date.now(); c.busy = false;
  if (dkOn()) render();
  if (c.again) { c.again = false; dkLoadProd(id, true); }
}
// (a page this browser cannot show by its own address, though the deck's machine reaches it: one of that machine's
// loopback, which to a browser on another device is that device; a plain http one, inside a deck opened by https; one
// with a certificate of its own making. It comes another way: the deck passes it on itself, by one port more beside
// its own, to the one signed in to it; the deck says by which address, and whether it can)
const dkLoop = h => (x => ['localhost', '[::1]', '::1'].includes(x) || /^127(\.\d{1,3}){3}$/.test(x))(String(h).replace(/\.$/, ''));
function dkFar(url) {
  let u;
  try { u = new URL(url); } catch { return false; }
  if (dkLoop(u.hostname)) return !dkLoop(location.hostname);
  if (location.protocol === 'https:' && u.protocol === 'http:') return true;
  return (dkWebState(url).v || {}).cert === 'own';
}
// (the address this browser loads for a page: its own, or the way through; '' while there is none. A way through is one
// more port of the very name the deck was reached by, by https where the deck was: nothing else is taken for one)
function dkWebSrc(url) {
  if (!dkFar(url)) return url;
  const v = dkWebState(url).v, t = v && typeof v.through === 'string' ? v.through : '';
  try { const w = new URL(t); return /^https?:$/.test(w.protocol) && (location.protocol !== 'https:' || w.protocol === 'https:') && w.hostname === location.hostname && w.origin !== location.origin && !/[\s<>"'`\\]/.test(t) ? t : ''; } catch { return ''; }
}
// (the address a page is opened by in a window of its own: the way through; else its own, unless that is another place to this browser)
function dkWebOut(url) { const src = dkWebSrc(url); try { return src || (dkLoop(new URL(url).hostname) ? '' : url); } catch { return ''; } }
// (a matter with no page yet: where its product can be seen, as the deck finds it with no model asked: servers running
// from its folder, pages built in it, addresses its files name that something listens at. One picked is kept among its
// pages and opens in the card; a built page is served on this machine first)
function dkProdFind(id, again = false) {
  const st = dkProdState(id);
  if (st.finding || (st.found && !again)) return;
  st.finding = true;
  dkAct({ do: 'product_find', id }, true).then(j => { st.finding = false; st.found = j.ok ? j.found || [] : []; if (dkOn()) render(); });
}
const DFOUND = { running: ['在跑的服务', 'Running now'], built: ['打包好的页面', 'Built page'], named: ['文件里写的地址', 'Named in its files'] };
function dkFoundHtml(id) {
  const st = dkProdState(id);
  if (!st.found) return `<p class="dk-pfound wait">${tt('在找这件事的页面……', 'Looking for where it can be seen…')}</p>`;
  if (!st.found.length) return `<p class="dk-pfound none">${tt('这件事还没有网页地址。它的文件夹里也没有在跑的服务或打包好的页面。', 'This matter has no page address yet, and nothing runs from its folder or is built in it.')}</p>`;
  return `<div class="dk-pfound"><p>${tt('这件事还没有网页地址。找到这些，点一个就在这张卡片里打开：', 'This matter has no page address yet. Found these; pick one to open it in this card:')}</p>${st.found.map(x => `<button type="button" class="dk-pick" data-dk-ptake="${esc(x.url)}" data-id="${esc(id)}"><b>${esc(tt(...(DFOUND[x.kind] || ['', ''])))}</b><span>${esc(x.url.replace(/^file:/, ''))}</span>${x.what || x.bar ? `<small>${esc(x.what || '')}${x.bar === 'framing' ? tt('（它不让嵌进卡片：选了以后用「新窗口打开」）', ' (it refuses to be shown inside a card: once picked, open it in a new window)') : ''}</small>` : ''}</button>`).join('')}</div>`;
}
function dkRelayHtml(url) {
  const c = dkWebState(url), v = c.v;
  return dkFar(url) && !dkWebSrc(url) && v && v.relay === 'can' && !c.relaying && (c.tried || dkRelayStopped(url)) ? `<div class="r"><button type="button" class="dk-btn key" data-dk-relay="${esc(url)}">${tt('转过来，在这里打开', 'Pass it on and open it here')}</button></div>` : '';
}
// (why a page cannot be shown inside, or '' when it can be tried. A failed passing on stands alone: it says what to do,
// and the standing words after it would bury that)
function dkProdBar(url) {
  let u;
  try { u = new URL(url); } catch { return tt('这不是一个完整的网址', 'This is not a whole address'); }
  if (u.origin === location.origin) return tt('不能把 Sturnus 自己嵌进来', 'Sturnus itself cannot be shown inside Sturnus');
  if (dkFar(url)) {
    if (dkWebSrc(url)) return '';
    const c = dkWebState(url), v = c.v;
    return !v ? tt('在看这个页面能不能在这台设备上打开……', 'Seeing whether this page can be opened on this device…')
      : v.relay === 'can' && (c.relaying || (!c.tried && !dkRelayStopped(url))) ? tt('这个页面这台设备直接显示不了，Sturnus 正在把它转过来……', 'This device cannot show this page directly: Sturnus is passing it on…')
      : v.relay === 'can' ? c.relayErr || tt('这个页面这台设备直接显示不了：它在运行 Sturnus 的那台电脑上，或者在那边的网络里。Sturnus 可以把它转过来：只有登录了 Sturnus 的浏览器能看到它。', 'This device cannot show this page directly: it is on the machine Sturnus runs on, or in the network there. Sturnus can pass it on: only a browser signed in to Sturnus gets to see it.')
      : dkLoop(u.hostname) ? tt('这个地址是「本机」的（localhost / 127.0.0.1），指的是运行 Sturnus 的那台机器；这个浏览器打开 Sturnus 用的地址，Sturnus 转不过来。在那台机器上打开，或者换成那台机器在网络上的地址。', 'This is an address of "this machine" (localhost / 127.0.0.1): the machine Sturnus runs on; and Sturnus cannot pass it on to the address this browser reached it by. Open it on that machine, or use that machine’s address on the network.')
      : u.protocol === 'http:' ? tt('这个地址是 http 的，浏览器不让 https 的页面嵌它：用「新窗口打开」', 'This address is http, and a browser does not let an https page show it inside: open it in a new window')
      : tt('这个页面用的是它自己签的证书，浏览器不让嵌：用「新窗口打开」', 'This page has a certificate of its own making, which a browser does not take inside another page: open it in a new window');
  }
  return '';
}
function dkBuildProd() {
  $('#view').innerHTML = dkFrame(`<div class="dk-prod"><div class="dk-prodh" id="dkPHead"></div>
    <div class="dk-prodm"><div class="dk-prodv" id="dkPView"><iframe id="dkPFrame" title="${tt('产品', 'The product')}" sandbox="allow-scripts allow-same-origin allow-forms allow-popups allow-downloads" referrerpolicy="no-referrer" loading="eager"></iframe><div class="dk-pins" id="dkPins"></div><div class="dk-prodx" id="dkPNone"></div></div>
    <aside class="dk-prodn dk-panel" id="dkPNotes"></aside></div></div>`);
  dkLoadProd(route.id, true);
}
// (where a click fell in what is in view, as parts of it: all that can be known of a page of another origin)
function dkPinAt(e, box) { const r = box.getBoundingClientRect(); return { x: Math.min(1, Math.max(0, (e.clientX - r.left) / r.width)), y: Math.min(1, Math.max(0, (e.clientY - r.top) / r.height)), w: Math.round(r.width), h: Math.round(r.height) }; }
function dkNotesHtml(v, c) {
  const open = v.notes.filter(n => n.state === 'open'), num = new Map(v.notes.slice().reverse().map((n, i) => [n.id, i + 1]));
  const row = n => { const [zh, en, st] = DNOTE[n.state] || DNOTE.open; return `<div class="dk-note${n.state === 'open' ? '' : ' past'}"><span class="k" title="${n.x !== null && n.url !== v.url ? esc(tt(`指的是另一个地址上的位置：${n.url}`, `Points at a spot of another address: ${n.url}`)) : ''}">${n.x === null || n.url !== v.url ? '·' : num.get(n.id)}</span><div class="b"><p>${esc(n.text)}</p><div class="s">${dkChip(st, tt(zh, en))}<time>${dkDate(n.at)} ${dkClock(n.at)}</time>
    ${n.state === 'open' ? `<button type="button" class="dk-lnk" data-dk-nsend="${esc(n.id)}" data-how="say">${tt('发给会话', 'Tell its session')}</button>${v.repo ? `<button type="button" class="dk-lnk" data-dk-nsend="${esc(n.id)}" data-how="task">${tt('记成待办', 'Keep as a task')}</button>` : ''}<button type="button" class="dk-lnk" data-dk-ndrop="${esc(n.id)}">${tt('删掉', 'Drop')}</button>` : ''}</div></div></div>`; };
  return `<div class="dk-ph"><h2>${tt('评论', 'Remarks')}</h2><span class="hint">${open.length ? tt(`${open.length} 条开着`, `${open.length} open`) : ''}</span></div>
    <form class="dk-notef" id="dkNoteF" autocomplete="off"><input id="dkNoteT" type="text" maxlength="2000" placeholder="${c.draft ? tt('写下这个位置的问题，回车保存', 'What is it about this spot? Enter to keep it') : tt('对整页说一句，回车保存', 'A remark on the page as a whole. Enter to keep it')}">${c.draft ? `<button type="button" class="dk-lnk" data-dk-nodraft>${tt('不指位置', 'No spot')}</button>` : ''}</form>
    <div class="dk-notes">${v.notes.map(row).join('') || `<div class="dk-none">${tt('还没有评论。点上面的「指着说」，再点页面上的一个位置；或者直接在这里写一句。', 'No remarks yet. Press “Point and say” above and click a spot of the page; or write one here.')}</div>`}</div>
    ${open.length ? `<div class="dk-more"><button type="button" class="dk-btn key" data-dk-nsend="all" data-how="say" ${c.sending ? 'disabled' : ''}>${tt(`把开着的 ${open.length} 条发给会话`, `Tell its session the ${open.length} open`)}</button>${v.repo ? `<button type="button" class="dk-btn" data-dk-nsend="all" data-how="task" ${c.sending ? 'disabled' : ''}>${tt('都记成待办', 'Keep them as tasks')}</button>` : ''}</div>
      <span class="hint">${tt('发给会话：合成一条话，交给做这件事的会话，它会接着干。', 'Told to its session: as one message to the session that works on this matter, which goes on with it.')}</span>` : ''}`;
}
function dkDrawProd() {
  dkLoad(); dkLoadProd(route.id);
  const c = dkProdState(route.id), v = c.v && c.v.id === route.id ? c.v : null;  // (one read while it was made one with another: those pages are that one's)
  const at = document.activeElement;
  if (at && (at.id === 'dkPUrl' || at.id === 'dkPName') && at.value !== at.defaultValue) return;  // (being written: what has come since, another page among it, is shown when the keyboard is off that)
  if (!v) { if (c.none) draw('dk-prod', ['none', LANG], () => { $('#dkPHead').innerHTML = `<div class="dk-wait">${tt('没有这件事了。', 'This matter is gone.')}</div>`; }); return; }
  if (v.url && !v.ask && dkFar(v.url)) dkWebProbe(v.url);  // (a page of the deck's machine seen from another device: by which way it comes)
  const bar = v.url ? dkProdBar(v.url) : '', src = v.url ? dkWebSrc(v.url) : '', wv = (v.url && dkWebState(v.url).v) || {}, hold = !v.ask && !bar && briefHolds(v.url);
  draw('dk-prodh', [v.id, v.title, v.url, v.page, v.ask, (v.pages || []).map(p => [p.name, p.url]), c.adding, c.mark, bar, src, wv.mine, hold, LANG], () => {
    const more = (v.pages || []).length > 0;  // (a name is asked for once there is a page: the first is simply the product)
    const head = $('#dkPHead'), of = JSON.stringify([v.id, v.page, c.adding]), sels = head.dataset.of === of ? ['#dkPName', '#dkPUrl'] : [];
    head.dataset.of = of;
    dkKeepTyped(head, sels, () => { head.innerHTML = `<a class="dk-prodt" href="${dkHref(v.id)}">${esc(v.title)}</a>${dkProdTabs(v, more)}
      <form class="dk-urlf" id="dkPUrlF" autocomplete="off">${more ? `<input id="dkPName" class="n" type="text" maxlength="40" spellcheck="false" value="${c.adding ? '' : esc(v.page)}" placeholder="${tt('名字，如 控制台', 'A name, as “console”')}" aria-label="${tt('这个页面的名字', 'The name of this page')}">` : ''}<input id="dkPUrl" type="url" inputmode="url" spellcheck="false" value="${c.adding ? '' : esc(v.url)}" placeholder="${c.adding ? tt('再加一个页面：它的网址，回车', 'One more page: its address, then Enter') : tt('这件事的产品在哪：一个网址，线上的或本机的（http://localhost:3000）', 'Where this matter’s product is: an address, on the web or on this machine (http://localhost:3000)')}"><button type="submit" hidden></button></form>
      ${v.url && !bar && !v.ask && !hold ? `<button type="button" class="dk-btn${c.mark ? ' key' : ''}" data-dk-pmark aria-pressed="${c.mark}">${c.mark ? tt('点页面上的一个位置……', 'Click a spot of the page…') : tt('指着说', 'Point and say')}</button>` : ''}
      ${v.url && src && src !== v.url && wv.mine ? `<button type="button" class="dk-btn" data-dk-relayoff="${esc(v.url)}" title="${esc(src)}">${tt('不再转', 'Stop passing it on')}</button>` : ''}
      ${v.url && dkWebOut(v.url) ? `<a class="dk-btn" href="${esc(dkWebOut(v.url))}" target="_blank" rel="noopener noreferrer">${tt('新窗口打开', 'Open in a new window')}</a>` : ''}`; });
  });
  // (the frame is made once and its address set only when it changes: a redraw never loads the product anew)
  const frame = $('#dkPFrame'), shown = v.url && !bar && !v.ask && !hold ? src : '';
  if (frame && frame.dataset.url !== shown) { frame.dataset.url = shown; if (shown) frame.src = shown; else frame.removeAttribute('src'); frame.hidden = !shown; c.draft = null; c.mark = false; }
  draw('dk-pnone', [v.url, bar, v.ask, hold, v.by, v.page, wv.relay, v.url && dkRelayHtml(v.url), LANG], () => {
    $('#dkPNone').hidden = !!shown;
    if (!v.url) dkProdFind(v.id);
    $('#dkPNone').innerHTML = shown ? '' : hold ? briefFrame(v.url) : v.url && !bar && v.ask ? dkAskHtml(v.url, v.by, `data-dk-pgok="${esc(v.page)}" data-id="${esc(v.id)}"`) : v.url || bar ? `<b>${esc(bar)}</b>${dkRelayHtml(v.url)}`
      : `${dkFoundHtml(v.id)}<span>${tt('也可以在上面填它的网址，回车。它会在这里显示，你可以指着页面写评论，再把评论交给会话去改，或者记成待办。', 'Or give its address above and press Enter. It is shown here; you can point at the page and remark on it, then hand the remarks to its session or keep them as tasks.')}</span>`;
  });
  draw('dk-pins', [v.notes.map(n => [n.id, n.x, n.y, n.state, n.url]), v.url, c.mark, c.draft, LANG], () => {
    const num = new Map(v.notes.slice().reverse().map((n, i) => [n.id, i + 1])), el = $('#dkPins');
    el.className = 'dk-pins' + (c.mark ? ' on' : '');
    el.innerHTML = v.notes.filter(n => n.x !== null && n.state === 'open' && n.url === v.url).map(n => `<i class="dk-pin" style="left:${(n.x * 100).toFixed(2)}%;top:${(n.y * 100).toFixed(2)}%" title="${esc(n.text)}">${num.get(n.id)}</i>`).join('')
      + (c.draft ? `<i class="dk-pin new" style="left:${(c.draft.x * 100).toFixed(2)}%;top:${(c.draft.y * 100).toFixed(2)}%">+</i>` : '');
  });
  // (what is being written is left alone: the list beside it is drawn anew only when it changed)
  draw('dk-pnotes', [v.notes.map(n => [n.id, n.state, n.text]), v.repo, !!c.draft, c.sending, LANG], () => {
    const was = $('#dkNoteT') ? $('#dkNoteT').value : '', had = document.activeElement && document.activeElement.id === 'dkNoteT';
    $('#dkPNotes').innerHTML = dkNotesHtml(v, c);
    $('#dkNoteT').value = was; if (had || c.draft) $('#dkNoteT').focus();
  });
}
async function dkNoteKeep(id) {
  const c = dkProdState(id), el = $('#dkNoteT'), text = el ? el.value.trim() : '';
  if (!text || !c.v || c.keeping) return;  // (once: a second Enter while the first is out keeps nothing twice)
  const draft = c.draft;
  c.keeping = true;
  const j = await dkAct({ do: 'note', id, text, url: c.v.url, ...(draft || {}) }, true);
  c.keeping = false;
  if (!j.ok) return toast(j.msg || tt('没有保存', 'Not kept'), false);
  // (what was kept is taken out of the field it came from, if it still stands there as it was: not what was written since, and not another matter's)
  const now = $('#dkNoteT');
  if (route.name === 'product' && route.id === id && now && now.value.trim() === text) now.value = '';
  if (c.draft === draft) { c.draft = null; c.mark = false; }
  dkLoadProd(id, true); render();
}
async function dkNoteSend(id, which, how) {
  const c = dkProdState(id);
  if (c.sending || !c.v) return;
  const notes = which === 'all' ? c.v.notes.filter(n => n.state === 'open').map(n => n.id) : [which];
  c.sending = true; render();
  const j = await dkAct({ do: 'note_send', id, notes, how });
  c.sending = false;
  if (j.ok && how === 'say' && !j.msg) toast(tt(`发给了 ${[c.v.title, j.session].filter(Boolean).join(' · ')}`, `Sent to ${[c.v.title, j.session].filter(Boolean).join(' · ')}`));
  dkLoadProd(id, true); render();
}

// ---------- a team on a matter: a goal, a head count, and the sessions that do it between them ----------
const DJOB = { planning: ['在规划', 'Planning', 'go'], working: ['在做', 'At work', 'go'], accepting: ['在验收', 'Being accepted', 'go'], done: ['做完了', 'Done', 'done'], failed: ['没做成', 'Failed', 'you'], stopped: ['停掉了', 'Stopped', 'idle'] };
const DPIECE = { todo: ['等着', 'Waiting', 'idle'], doing: ['在做', 'Being done', 'go'], checking: ['在检查', 'Being checked', 'idea'], merged: ['合进去了', 'Merged', 'done'], failed: ['没成', 'Failed', 'you'] };
const dkJobLive = j => ['planning', 'working', 'accepting'].includes(j.state);
function dkTeamState(id) { return DK.team[id] || (DK.team[id] = { list: null, flows: [], job: null, at: 0, busy: false, sending: false, form: { goal: '', n: 3, check: store.get('deck.teamCheck', {})[id] || '', flow: store.get('deck.teamFlow', {})[id] || '', inputs: {} } }); }
// (what a workflow's file says, as a page shows it: a text only where it is a text, a whole number only where it is
// one, a list only of its texts, a table only where it is one, a word of the page's own tables only where it is one of
// their own. A file may be a repository's: what is of another kind is left out, never put in as it is nor drawn as
// "[object Object]"; what is shown goes through esc all the same)
const dkWfTxt = v => (typeof v === 'string' ? v : '');
const dkWfInt = v => (Number.isInteger(v) ? v : null);
const dkWfTxts = v => (Array.isArray(v) ? v.filter(x => typeof x === 'string') : []);
const dkWfObj = v => (v && typeof v === 'object' && !Array.isArray(v) ? v : {});
const dkWfOwn = (table, k) => (typeof k === 'string' && Object.prototype.hasOwnProperty.call(table, k) ? table[k] : null);
// (a name, an id, a title or a path as a page shows it: a control character (a new line above all), one that turns the
// reading order and one that shows nothing (sturnus_base::text::unseen's) each shown as �, so that a name hides nothing,
// shows as no other name and turns nothing after it, such as 「（这个项目的）」. A path is copied only when it has none)
const DKUNSEEN = /[\u0000-\u001f\u007f-\u009f\u00ad\u034f\u061c\u115f\u1160\u17b4\u17b5\u180b-\u180f\u200b-\u200f\u2028-\u202e\u2060-\u206f\u3164\ufe00-\ufe0f\ufeff\uffa0\ufff0-\ufffb\u{e0000}-\u{e007f}\u{e0100}-\u{e01ef}]/gu;
const dkSee = v => dkWfTxt(v).replace(DKUNSEEN, '\ufffd');
const dkClean = v => typeof v === 'string' && v !== '' && dkSee(v) === v;
// (a workflow in the form is its layer and its name: a project's own may have the name of another)
const dkFlowKey = f => `${dkWfTxt(f.from)}:${dkWfTxt(f.id)}`;
// (a workflow the form cannot take: its file has a fault, or says nothing of its faults)
const dkFlowBad = f => !Array.isArray(f.faults) || f.faults.length > 0;
// (the workflow the form has picked: the one picked, when it is there and its file is right; else the standard one.
// A project's own is never picked for the person: only by them)
function dkFlowOf(c) { const fs = (Array.isArray(c.flows) ? c.flows : []).filter(f => f && typeof f === 'object'), ok = f => !dkFlowBad(f), mine = f => f.from !== 'project'; return fs.find(f => dkFlowKey(f) === c.form.flow && ok(f)) || fs.find(f => f.id === 'build' && mine(f) && ok(f)) || fs.find(f => mine(f) && ok(f)) || null; }
const DFLOWFROM = { project: ['这个项目的', "this project's"], own: ['你自己的', 'your own'], shipped: ['', ''] };
const DFLOWSTEP = { plan: ['规划', 'plan'], piece: ['实现', 'pieces'], accept: ['验收', 'acceptance'] };
// (what a workflow settles, in one line; its rules and its tools pulled open under it)
function dkFlowLine(f) {
  const how = Object.entries(dkWfObj(f.steps)).filter(([k, h]) => dkWfOwn(DFLOWSTEP, k) && h && typeof h === 'object')
    .map(([k, h]) => ({ k, model: dkWfTxt(h.model), effort: dkWfTxt(h.effort), mode: dkWfTxt(h.mode), allow: dkWfTxts(h.allow), deny: dkWfTxts(h.deny) }));
  const models = how.filter(h => h.model).map(h => `${tt(...DFLOWSTEP[h.k])} ${h.model}`), rules = dkWfTxts(f.rules), [pieces, tries, rounds] = [f.max_pieces, f.tries, f.rounds].map(dkWfInt);
  const parts = [models.join(tt('，', ', ')), pieces !== null ? tt(`最多 ${pieces} 块`, `${pieces} pieces at most`) : '', tries !== null ? tt(`每块退回 ${tries} 次`, `${tries} tries a piece`) : '', rounds !== null ? tt(`补做 ${rounds} 轮`, `${rounds} round${rounds === 1 ? '' : 's'} of fixes`) : '', rules.length ? tt(`规则 ${rules.length} 条`, `${rules.length} rule${rules.length === 1 ? '' : 's'}`) : ''].filter(Boolean);
  const tools = how.filter(h => h.model || h.mode || h.allow.length || h.deny.length || h.effort);
  const more = [rules.length ? `<h4>${tt('规则（每一步的 agent 都会被告知）', 'Rules (told to the agent of every step)')}</h4><ul>${rules.map(r => `<li>${esc(r)}</li>`).join('')}</ul>` : '',
    tools.length ? `<h4>${tt('每一步的 agent 怎么启动', 'How the agent of each step is started')}</h4><ul>${tools.map(h => `<li><b>${tt(...DFLOWSTEP[h.k])}</b>${[h.model ? esc(tt(`模型 ${h.model}`, `model ${h.model}`)) : '', h.effort ? esc(tt(`思考 ${h.effort}`, `effort ${h.effort}`)) : '', h.mode ? esc(tt(`权限模式 ${h.mode}`, `permission mode ${h.mode}`)) : '', h.allow.length ? `${tt('直接允许', 'allowed')} <code>${h.allow.map(esc).join('</code> <code>')}</code>` : '', h.deny.length ? `${tt('禁止', 'denied')} <code>${h.deny.map(esc).join('</code> <code>')}</code>` : ''].filter(Boolean).map(x => `<span>${x}</span>`).join('')}</li>`).join('')}</ul>` : ''].join('');
  const line = `<span class="about">${esc(tt(dkWfTxt(f.about), dkWfTxt(f.about_en) || dkWfTxt(f.about)))}</span><span class="sets">${esc(parts.join(' · '))}</span>`;
  return more ? `<details class="dk-tflow"><summary>${line}</summary><div class="more">${more}</div></details>` : `<div class="dk-tflow"><div class="line">${line}</div></div>`;
}
async function dkLoadTeam(id, force) {
  const c = dkTeamState(id);
  if (c.busy || document.hidden || (!force && Date.now() - c.at < 4000)) return;
  c.busy = true;
  try {
    const v = await dkGet(`/api/team?matter=${encodeURIComponent(id)}`);
    c.none = !v;
    // (the one the address names; else the one under way, else the latest)
    if (v && !c.form.check && v.check && !$('#dkTCheck')) c.form.check = v.check;  // (the repository's own check, until they write another)
    if (v) c.flows = v.flows || [];
    if (v) { c.draft = v.draft && typeof v.draft === 'object' && dkWfTxt(v.draft.id) ? v.draft : null; dkTeamDraftIn(c); }
    if (v && c.form.repin) { c.form.repin = false; c.form.sumOf = ''; }  // (told that the file changed: what is shown from now on is what they send)
    if (v) { c.list = v.teams; const cur = (route.name === 'team' && route.job && (v.teams.find(x => x.id === route.job) || { id: route.job })) || v.teams.find(dkJobLive) || v.teams[0]; c.job = cur ? await dkGet(`/api/team?id=${encodeURIComponent(cur.id)}`) : null; }
  } catch {}
  c.at = Date.now(); c.busy = false;
  if (dkOn()) render();
}
// (the team a session drafted with a workflow no session starts, this project's own or the person's own as they never
// started one with it: put into the form once, when
// the person has written nothing there yet; what they then send is theirs to send. A draft that is gone takes nothing
// they typed)
function dkTeamDraftIn(c, force) {
  const d = c.draft, g = $('#dkTGoal');
  if (!d || c.sending || c.form.draft === d.id || (!force && c.form.draftSeen === d.id)) return;
  if (!force && (c.form.goal.trim() || (g && g.value.trim()))) return;
  c.form = { ...c.form, flow: `${d.from === 'own' || d.from === 'shipped' ? d.from : 'project'}:${dkWfTxt(d.workflow)}`, goal: dkWfTxt(d.goal), n: dkWfInt(d.n) || c.form.n, nOwn: true, check: dkWfTxt(d.check), inputs: { ...dkWfObj(d.inputs) }, draft: d.id, draftSeen: d.id, sumOf: '' };
  delete sig['dk-team'];
}
function dkTeamDraftNote(c) {
  const d = c.draft;
  if (!d) return '';
  const who = esc(dkSee(d.who)), wf = esc(dkSee(d.workflow)), when = typeof d.at === 'number' ? `${dkDate(d.at)} ${dkClock(d.at)}` : '', own = d.from === 'own';
  const shipped = d.from === 'shipped', why = String(dkWfTxt(d.why)).split(' '), check = esc(dkSee(dkWfTxt(d.check)));
  const which = own ? tt(`你自己的流程「${wf}」`, `your own workflow “${wf}”`) : shipped ? tt(`自带的流程「${wf}」`, `the shipped workflow “${wf}”`) : tt(`这个项目自己的流程「${wf}」`, `this project’s own workflow “${wf}”`);
  // (the form holding an older draft another took the place of: what it holds is that one's, which says so)
  const older = c.form.draft && c.form.draft !== d.id ? tt('表单里还是之前那份草稿，它已经被新的顶替了。', 'The form still holds the earlier draft, which a newer one has taken the place of. ') : '';
  if (c.form.draft !== d.id) return `<div class="dk-tdraftnote"><span>${older}${tt(`会话 ${who} 在 ${when} 用${which}替你起草了一队，在等你。`, `Session ${who} drafted a team at ${when} with ${which}: it waits for you.`)}</span><button type="button" class="dk-btn" data-dk-tdraftuse>${tt('填进表单', 'Put it in the form')}</button></div>`;
  // (the draft's workflow gone or faulty since: the form has another in its place, and says so here)
  const fl = dkFlowOf(c), gone = !fl || dkFlowKey(fl) !== c.form.flow;
  const goneSaid = gone ? `<span class="dk-tdraftgone">${tt(`「${wf}」现在用不了（不在了，或者有问题），表单里换成了${fl ? `「${esc(dkSee(fl.name || fl.id))}」` : '别的流程'}：派之前看清楚。`, `“${wf}” cannot be used now (gone, or something is wrong with it): the form has ${fl ? `“${esc(dkSee(fl.name_en || fl.name || fl.id))}”` : 'another'} in its place. Look before you send it.`)}</span>` : '';
  return `<div class="dk-tdraftnote on"><b>${tt('这一队是会话起草的，要你来派', 'A session drafted this team: it is yours to start')}</b>${goneSaid}<span>${tt(`会话 ${who} 在 ${when} 请求，用的是${which}。`, `Session ${who} asked for it at ${when}, with ${which}. `)}${!own && !shipped ? tt('项目自己的流程能决定 agent 做什么、不问就用哪些工具，所以会话不能自己派这种队。', 'A project’s own workflow can say what agents do and which tools they use without asking, so a session may not start such a team. ') : ''}${why.includes('unseen') && own ? tt('这个流程是新的，或者在你上次让会话用它之后改过（它的技能也算）；流程能决定 agent 做什么、不问就用哪些工具，所以会话不能自己用它派队。你从这份草稿派出以后，会话就能直接用这一版。', 'It is new, or it (or a skill of it) changed since you let sessions use it; a workflow can say what agents do and which tools they use without asking, so a session may not start a team with it. Once you have started this draft, sessions may start teams with it as it reads now. ') : ''}${why.includes('unseen') && shipped ? tt('它有技能读的是你目录里的文件，不是程序自带的，你还没让会话用这一版，所以会话不能自己用它派队。你从这份草稿派出以后，会话就能直接用这一版。', 'A skill of it is read from your own files, not the program’s, and you have not let sessions use it as it reads now, so a session may not start one with it. Once you have started this draft, sessions may start teams with it as it reads now. ') : ''}${why.includes('check') ? tt(`检查命令「${check}」是会话给的。检查命令由面板自己在每次合并前运行，不受会话的限制，所以要你看过再派。`, `The check “${check}” is the session’s. The deck runs the check itself before each merge, outside any session’s bounds, so it is yours to see first. `) : ''}${tt('看一遍，改什么都行，再派出去；不要就放下。', 'Read it through, change what you like, and send it; or drop it.')}</span><button type="button" class="dk-btn" data-dk-tdraftdrop="${esc(d.id)}">${tt('放下这份草稿', 'Drop this draft')}</button></div>`;
}
function dkBuildTeam() { $('#view').innerHTML = dkFrame(`<div class="dk-page"><div class="dk-panel dk-team" id="dkTeam"><div class="dk-wait">${tt('读取中……', 'Loading…')}</div></div></div>`); dkLoadTeam(route.id, true); }
// (what the person fills in to put a team on a matter. What they typed is kept in the page's own state: a redraw never takes it)
function dkTeamForm(c) {
  const f = c.form, opt = (v, l, cur) => `<option value="${v}"${String(cur) === String(v) ? ' selected' : ''}>${l}</option>`;
  const fl = dkFlowOf(c);
  // (the picked workflow as it was when it was first before the person: that is what a team is asked for, also when the
  // page has read a changed file since and shows its new words. Then the deck refuses and says so)
  if (fl && f.sumOf !== dkFlowKey(fl)) { f.sumOf = dkFlowKey(fl); f.sum = fl.sum; }
  c.flowDrawn = fl ? [dkFlowKey(fl), fl.sum] : null;  // (the card now drawn: what is sent is this, or nothing)
  const all = (Array.isArray(c.flows) ? c.flows : []).filter(x => x && typeof x === 'object');
  const nm = x => dkSee(tt(dkWfTxt(x.name), dkWfTxt(x.name_en) || dkWfTxt(x.name)) || dkWfTxt(x.id));
  const fname = x => { const from = tt(...(dkWfOwn(DFLOWFROM, x.from) || DFLOWFROM.shipped)); return esc(nm(x)) + (from ? `（${esc(from)}）` : '') + (dkFlowBad(x) ? tt('：文件有问题', ': its file is not right') : ''); };
  const most = (fl && dkWfInt(fl.n_max)) || 8, heads = [1, 2, 3, 4, 5, 6, 8].filter(k => k < most).concat(most);
  // (the workflow first: it settles how the rest is done. Its inputs are asked for under the goal)
  const flows = all.length ? `<div class="row"><label class="grow"><span>${tt('流程（步骤、每一步用的模型和工具、规则，放在一个文件里，可以反复用）', 'Workflow (the steps, each step’s model and tools, the rules: one file, used again and again)')}</span><select id="dkTFlow">${all.map(x => `<option value="${esc(dkFlowKey(x))}"${fl && dkFlowKey(x) === dkFlowKey(fl) ? ' selected' : ''}${dkFlowBad(x) ? ' disabled' : ''}>${fname(x)}</option>`).join('')}</select></label><a class="dk-lnk dk-tflowall" href="#/flows">${tt('全部工作流', 'All workflows')}</a></div>${fl ? dkFlowLine(fl) : ''}${all.filter(dkFlowBad).map(x => `<p class="dk-tflowbad">${esc(nm(x))}${tt('：', ': ')}${esc(dkWfTxts(x.faults)[0] || '')}</p>`).join('')}` : '';
  const ins = fl ? (Array.isArray(fl.inputs) ? fl.inputs : []).filter(i => i && typeof i === 'object' && dkWfTxt(i.name)) : [];
  const inputs = ins.map(i => { const [name, label, labelEn, about, aboutEn, dflt] = [i.name, i.label, i.label_en, i.about, i.about_en, i.default].map(dkWfTxt); return `<label><span>${esc(tt(label || name, labelEn || label || name))}${i.required === true ? tt('（必填）', ' (needed)') : ''}${about ? ` · ${esc(tt(about, aboutEn || about))}` : ''}</span><input type="text" class="plain" data-dk-tin="${esc(name)}" value="${esc(Object.prototype.hasOwnProperty.call(f.inputs, name) ? f.inputs[name] : dflt)}"></label>`; }).join('');
  return `<form class="dk-tform" id="dkTeamForm" autocomplete="off">${flows}
    <label><span>${tt('要做成什么', 'What is to be done')}</span><textarea id="dkTGoal" rows="4" placeholder="${tt('用你自己的话写目标：要做成什么、什么算做完。写得越具体，分工越准', 'The goal in your own words: what is to be done and what counts as done. The more exact, the better the split')}">${esc(f.goal)}</textarea></label>${inputs}
    <div class="row"><label><span>${tt('几个 agent 同时做', 'Agents at work at once')}</span><select id="dkTN">${heads.map(k => opt(k, k, Math.min(f.n, heads[heads.length - 1]))).join('')}</select></label>
      <label class="grow"><span>${tt('检查命令（每次合并前在合并后的代码上跑，过了才合）', 'The check (run on the merged tree before each merge; merged only if it passes)')}</span><input id="dkTCheck" type="text" spellcheck="false" value="${esc(f.check)}" placeholder="${tt('例如 python3 -m unittest discover -s tests', 'e.g. python3 -m unittest discover -s tests')}"></label></div>
    <div class="dk-more"><button type="submit" class="dk-btn key" ${c.sending ? 'disabled' : ''}>${c.sending ? tt('在派……', 'Starting…') : tt('派出去', 'Put the team on it')}</button>
      <span class="hint">${tt('会真的启动这么多条 Claude Code 会话（外加规划和验收各一条），花你的额度。它们只在队伍自己的分支上合并，主分支等你点头。检查每次都在一个全新的 worktree 里跑：要用的依赖得由检查命令自己装。', 'This really starts that many Claude Code sessions (and one each to plan and to accept), on your allowance. They merge on the team’s own branch only; the main branch waits for your word. The check runs in a fresh worktree each time: what it depends on, it must install itself.')}</span></div></form>`;
}
// ---------- a team at work, as it is seen ----------
// The way it goes (plan, the pieces side by side, each checked as it is merged, acceptance), the pieces as a graph of
// what needs what, every agent with what it is at (each a session: opened by a click), and what happened as one stream.
const DSTEP = [['planning', '规划', 'Plan'], ['working', '分头做', 'Pieces'], ['accepting', '验收', 'Acceptance'], ['done', '完成', 'Done']];
const DJLOG = { made: ['派出去了', 'Put on it'], plan: ['开始规划', 'Planning began'], accept: ['开始验收', 'Acceptance began'], planned: ['分好了工', 'Split into pieces'],
  started: ['开工', 'Begun'], 'ignored files brought over': ['带过来 git 不管的文件', 'Files git ignores brought over'], merged: ['检查通过，合进去了', 'Passed its check: merged'], 'sent back': ['没过检查，退回给它', 'Failed its check: sent back'],
  'to be taken up again': ['没人在做了，等新的 agent 接手', 'Nobody on it any more: waits for a new agent'], 'piece failed': ['这一块没做成', 'This piece failed'],
  'asked again': ['又问了一次', 'Asked again'], 'another round': ['验收发现缺的，补一轮', 'Acceptance found gaps: one more round'], 'nothing to do': ['这一块没什么要改的', 'Nothing to change in this piece'],
  done: ['做完了', 'Done'], failed: ['没做成', 'Failed'], stopped: ['停掉了', 'Stopped'] };
const dkWho = sid => ((S.kept || []).find(k => k.id === sid) || {}).title || tt('一条会话', 'a session');
function dkJobStages(j) {
  const at = { planning: 0, working: 1, accepting: 2, done: 3 }[j.state], ended = at === undefined;
  const reached = ended ? (j.pieces.length ? (j.pieces.every(p => p.state === 'merged') ? 2 : 1) : 0) : at;
  return `<ol class="dk-jst${ended ? ' ended' : ''}">${DSTEP.map(([, zh, en], i) => `<li class="${i < reached || j.state === 'done' ? 'past' : i === reached ? (ended ? 'stop' : 'now') : ''}"><i aria-hidden="true"></i><span>${tt(zh, en)}${i === 1 && j.round ? tt(` · 补第 ${j.round} 轮`, ` · round ${j.round}`) : ''}</span></li>`).join('')}</ol>`;
}
// (the pieces in columns by what they need: a piece stands right of every piece it waits for, and a line runs from each
// of those to it. A piece at work breathes; one being checked has its line drawn as it goes)
function dkJobGraph(j) {
  const ps = j.pieces;
  if (!ps.length) return '';
  const by = Object.fromEntries(ps.map(p => [p.id, p])), depth = {};
  const d = (id, path = new Set()) => {
    if (depth[id] !== undefined) return depth[id];
    if (path.has(id)) return 0;  // (a plan that names a ring of needs: drawn, not followed round)
    path.add(id);
    const deps = (by[id] ? by[id].deps : []).filter(x => by[x] && x !== id);
    return (depth[id] = deps.length ? 1 + Math.max(...deps.map(x => d(x, new Set(path)))) : 0);
  };
  ps.forEach(p => d(p.id));
  const cols = [];
  ps.forEach(p => (cols[depth[p.id]] = cols[depth[p.id]] || []).push(p));
  const W = 200, H = 98, GX = 44, GY = 12, P = 6, pos = {};
  cols.forEach((c, ci) => c.forEach((p, ri) => { pos[p.id] = { x: P + ci * (W + GX), y: P + ri * (H + GY) }; }));
  const width = P * 2 + cols.length * W + (cols.length - 1) * GX, height = P * 2 + Math.max(...cols.map(c => c.length)) * (H + GY) - GY;
  const edge = (a, b) => { const x1 = pos[a].x + W, y1 = pos[a].y + H / 2, x2 = pos[b].x, y2 = pos[b].y + H / 2, m = (x1 + x2) / 2; return `M${x1},${y1} C${m},${y1} ${m},${y2} ${x2},${y2}`; };
  const edges = ps.flatMap(p => p.deps.filter(x => pos[x] && x !== p.id).map(x => `<path class="st-${(DPIECE[by[x].state] || DPIECE.todo)[2]}${['doing', 'checking'].includes(p.state) ? ' live' : ''}" d="${edge(x, p.id)}"/>`));
  const node = p => {
    const [zh, en, st] = DPIECE[p.state] || DPIECE.todo, q = pos[p.id];
    return `<div class="dk-jn st-${st}${['doing', 'checking'].includes(p.state) ? ' live' : ''}" style="left:${q.x}px;top:${q.y}px;width:${W}px;height:${H}px" title="${esc(p.brief || p.title)}">
      <div class="h"><b>${esc(p.id)}</b>${dkChip(st, tt(zh, en))}${p.tries ? `<em>${tt(`退回 ${p.tries} 次`, `back ${p.tries}×`)}</em>` : ''}</div>
      <div class="t">${esc(p.title)}</div>${p.by ? `<a class="who" href="${dkK(p.by)}">${esc(dkWho(p.by))}</a>` : `<span class="who">${p.deps.length && p.state === 'todo' ? tt(`等 ${p.deps.join('、')}`, `needs ${p.deps.join(', ')}`) : ''}</span>`}</div>`;
  };
  return `<div class="dk-jg"><div class="in" style="width:${width}px;height:${height}px"><svg width="${width}" height="${height}" aria-hidden="true">${edges.join('')}</svg>${ps.map(node).join('')}</div></div>`;
}
function dkJobAgents(j) {
  const ses = j.sessions || {}, ids = Object.keys(ses);
  if (!ids.length) return '';
  const what = f => (f === 'plan' ? tt('规划', 'Planning') : f === 'accept' ? tt('验收', 'Acceptance') : f);
  const ST = { working: ['go', '在干活', 'at work'], prompt: ['you', '在等你回答', 'waits on you'], unseen: ['done', '做完一轮', 'replied'], idle: ['idle', '歇着', 'at rest'], stopped: ['idle', '停了', 'stopped'] };
  return `<div class="dk-ja">${ids.map(sid => { const x = ses[sid], [st, zh, en] = ST[x.st] || ST.idle;
    return `<a class="dk-jag st-${st}" href="${dkK(sid)}" title="${esc(dkWho(sid))}">${dkDot(st)}<b>${esc(what(x.for))}</b><span>${esc(x.line || tt(zh, en))}</span></a>`; }).join('')}</div>`;
}
function dkJobStream(j) {
  const log = (j.log || []).slice().reverse(), open = DK.jlog.has(j.id), shown = open ? log : log.slice(-8);
  const say = x => { const t = DJLOG[x.what] || (x.what.startsWith('merged into ') ? [`合进了 ${x.what.slice(12)}`, `Brought into ${x.what.slice(12)}`] : [x.what, x.what]); return tt(...t); };
  const text = x => (['plan', 'accept'].includes(x.what) ? dkWho(x.text) : x.text);
  return `<div class="dk-jl">${log.length > shown.length ? `<button type="button" class="dk-lnk" data-dk-jlog="${esc(j.id)}">${tt(`更早的 ${log.length - shown.length} 条`, `${log.length - shown.length} earlier`)}</button>` : open && log.length > 8 ? `<button type="button" class="dk-lnk" data-dk-jlog="${esc(j.id)}">${tt('只看最近的', 'Only the latest')}</button>` : ''}
    ${shown.map(x => `<div class="w-${esc(x.what.split(' ')[0])}"><time>${dkClock(x.at)}</time><b>${esc(say(x))}</b><span>${esc(text(x))}</span></div>`).join('')}</div>`;
}
function dkJobView(j, mid, card) {
  const [zh, en, st] = DJOB[j.state] || DJOB.stopped, ses = j.sessions || {};
  const n = s => j.pieces.filter(p => p.state === s).length, lead = j.lead && ses[j.lead];
  const acts = [dkJobLive(j) ? `<button type="button" class="dk-btn" data-dk-team="team_stop" data-id="${esc(j.id)}" data-m="${esc(mid)}">${tt('停掉这一队', 'Stop this team')}</button>` : '',
    j.state === 'done' && !j.merged ? `<button type="button" class="dk-btn key" data-dk-team="team_merge" data-id="${esc(j.id)}" data-m="${esc(mid)}">${tt('合进主分支', 'Bring it into the main branch')}</button>` : '',
    !dkJobLive(j) ? `<button type="button" class="dk-btn" data-dk-team="team_clear" data-id="${esc(j.id)}" data-m="${esc(mid)}">${tt('清理它的 worktree 和分支', 'Tidy away its worktrees and branches')}</button>` : ''].join('');
  const since = j.made ? `${dkDate(j.made)} ${dkClock(j.made)}` : '';
  return `<div class="dk-job${card ? ' in-card' : ''}">
    <div class="dk-jh"><h2 title="${esc(j.goal)}">${esc(j.goal.split('\n')[0].slice(0, 160))}</h2>${dkChip(st, tt(zh, en))}${j.merged ? dkChip('done', tt(`已合进 ${j.merged}`, `in ${j.merged}`)) : ''}</div>
    <div class="dk-sub">${tt(`${j.n} 个 agent`, `${j.n} agents`)}${since ? ` · ${tt('派出于', 'since')} ${since}` : ''}${dkTeamBy(j) ? ` · <b class="dk-tby">${esc(dkTeamBy(j))}</b>` : ''}${j.drafted && typeof j.drafted.who === 'string' ? ` · ${esc(tt(`会话 ${dkSee(j.drafted.who)} 起草、你派出的`, `drafted by session ${dkSee(j.drafted.who)}, started by you`))}` : ''} · ${tt('分支', 'branch')} <code>${esc(j.branch)}</code> · ${tt('检查', 'check')} <code>${esc(j.check)}</code>${j.flow ? ` · ${tt('流程', 'workflow')} ${esc(dkSee(tt(j.flow.name, j.flow.name_en || j.flow.name) || j.workflow))}` : ''}${Object.entries(j.inputs || {}).filter(([, v]) => v).map(([k, v]) => { const i = ((j.flow || {}).inputs || []).find(x => x.name === k) || {}; return ` · ${esc(tt(i.label || k, i.label_en || i.label || k))} <code>${esc(v)}</code>`; }).join('')}</div>
    ${dkJobStages(j)}
    ${j.note ? `<div class="dk-next st-${st}"><b>${tt(zh, en)}</b><span>${esc(j.note)}</span></div>` : ''}
    ${lead && dkJobLive(j) && j.state !== 'working' ? dkJobAgents({ sessions: { [j.lead]: lead } }) : ''}
    ${j.pieces.length ? `<div class="dk-nums wide">${['todo', 'doing', 'checking', 'merged', 'failed'].map(s => `<div><b>${n(s)}</b><span>${tt(...DPIECE[s])}</span></div>`).join('')}</div>${dkJobGraph(j)}`
      : `<div class="dk-none">${j.state === 'planning' ? tt('规划的那个 agent 在读代码、分工。分好了这里画出每一块和它们谁等谁。', 'The planning agent is reading the code and splitting the work. Once it has, every piece and what it waits for is drawn here.') : tt('没有分出任何一块。', 'No piece was made.')}</div>`}
    ${j.state === 'working' ? dkJobAgents(j) : ''}
    <h3 class="dk-th">${tt('经过', 'What happened')}</h3>${dkJobStream(j)}
    <div class="dk-acts">${acts}${card ? `<a class="dk-btn" href="${dkHref(mid)}/team/${esc(j.id)}" data-dk-full>${tt('整页看', 'Whole page')}</a>` : ''}</div></div>`;
}
const dkJobHtml = (j, mid) => dkJobView(j, mid, false);
// (a team step the bot drafted: the goal written out, the repository, how many, the check; the person's to change and send)
function dkTeamDraft(v, nx, busy) {
  const ms = (DK.d || {}).repos || ((DK.d || {}).cards || []).filter(c => c.kind === 'repo'), dis = busy ? ' disabled' : '';  // (every matter with a repository, quiet ones too)
  return `<div class="dk-tform dk-tdraft">
    <label><span>${tt('要这一队做成什么（bot 按你的话和记录写的，可以改）', 'What the team is to do (written by the bot from your words and the record; change it as you like)')}</span><textarea id="dkNx-${esc(v.id)}" data-dk-nexttext rows="7"${dis}>${esc(nx.prompt || v.text)}</textarea></label>
    <div class="row"><label><span>${tt('在哪个仓库', 'In which repository')}</span><select data-dk-nextto${dis}><option value="">${tt('选一件有仓库的事……', 'A matter with a repository…')}</option>${ms.map(c => `<option value="m:${esc(c.id)}"${c.id === nx.matter ? ' selected' : ''}>${esc(c.title)}</option>`).join('')}</select></label>
      <label><span>${tt('几个 agent 同时做', 'Agents at once')}</span><select data-dk-nextn${dis}>${[1, 2, 3, 4, 5, 6, 7, 8].map(k => `<option value="${k}"${k === (nx.n || 3) ? ' selected' : ''}>${k}</option>`).join('')}</select></label>
      <label class="grow"><span>${tt('每次合并前跑的检查', 'The check every merge must pass')}</span><input type="text" spellcheck="false" data-dk-nextcheck value="${esc(nx.check || '')}" placeholder="${tt('例如 npm test', 'e.g. npm test')}"${dis}></label></div>
    <div class="dk-more"><button type="button" class="dk-btn key" data-dk-next="go" data-ask="${esc(v.id)}"${dis}>${busy ? tt('在派……', 'Starting…') : tt('派出去', 'Put the team on it')}</button>
      ${nx.state === 'open' ? `<button type="button" class="dk-btn" data-dk-next="keep" data-ask="${esc(v.id)}"${dis}>${tt('只记着', 'Only keep it')}</button><button type="button" class="dk-btn" data-dk-next="drop" data-ask="${esc(v.id)}"${dis}>${tt('放下', 'Drop it')}</button>` : ''}
      <span class="hint">${tt('会真的启动这么多条 Claude Code 会话（外加规划和验收各一条），花你的额度。它们只在队伍自己的分支上合并，主分支等你点头。', 'This really starts that many Claude Code sessions (and one each to plan and to accept), on your allowance. They merge on the team’s own branch only; the main branch waits for your word.')}</span></div></div>`;
}
function dkDrawTeam() {
  dkLoad(); dkLoadTeam(route.id);
  const c = dkTeamState(route.id), m = dkMatter(route.id) || dkV(route.id);
  if (!c.list) { if (c.none) draw('dk-team', ['none', LANG], () => { $('#dkTeam').innerHTML = `<div class="dk-wait">${tt('没有这件事了。', 'This matter is gone.')}</div>`; }); return; }
  if (c.shown !== (route.job || '')) { c.shown = route.job || ''; c.at = 0; dkLoadTeam(route.id, true); }  // (another one asked for by the address: read at once)
  const j = c.job, live = j && dkJobLive(j);
  // (the form is drawn once and left alone while they write in it; only what is beside it is drawn anew)
  draw('dk-team', [route.id, route.job, live, !!j, c.sending, LANG, m && m.title, (c.flows || []).map(x => [x.id, x.from, x.sum, (x.faults || []).length]), c.draft && c.draft.id, c.form.draft], () => {
    delete sig['dk-tjob']; delete sig['dk-told'];  // (what is inside is made anew with it)
    $('#dkTeam').innerHTML = `<div class="dk-ph"><h2>${tt('派一队', 'A team')} · <a href="${dkHref(route.id)}">${esc(m ? m.title : '')}</a></h2><span class="hint">${tt('把一个目标交给几个 agent：先规划分工，各自在自己的 worktree 里做，每次合并前跑检查，最后验收。', 'A goal handed to several agents: planned and split, each piece in a worktree of its own, a check before each merge, then acceptance.')}</span></div>
      <div id="dkTJob"></div>${live || route.job ? '' : dkTeamDraftNote(c) + dkTeamForm(c)}<div id="dkTOld"></div>`;
  });
  draw('dk-tjob', [j, LANG], () => { const el = $('#dkTJob'); if (el) el.innerHTML = j ? dkJobHtml(j, route.id) : ''; });
  draw('dk-told', [c.list.map(x => [x.id, x.state, x.nm, x.np]), j && j.id, LANG], () => {
    const old = c.list.filter(x => !j || x.id !== j.id), el = $('#dkTOld');
    if (el) el.innerHTML = old.length ? `<h3 class="dk-th">${tt('别的几队', 'The other ones')}</h3><div class="dk-decs">${old.map(x => `<a class="dk-decr" href="${dkHref(route.id)}/team/${esc(x.id)}"><span class="dk-chip st-${(DJOB[x.state] || DJOB.stopped)[2]}">${tt(...(DJOB[x.state] || DJOB.stopped))}</span><span class="w">${esc(x.goal.split('\n')[0])}</span><small>${tt(`${x.nm}/${x.np} 块合进去了`, `${x.nm}/${x.np} pieces merged`)}${dkTeamBy(x) ? ` · ${esc(dkTeamBy(x))}` : ''}</small><time>${dkDate(x.made)}</time></a>`).join('')}</div>` : '';
  });
}
// (what is in the form, read into the page's state before anything is done with it)
function dkTeamRead(c) {
  const g = $('#dkTGoal');
  if (g) { const fl = $('#dkTFlow'), inputs = { ...c.form.inputs }; document.querySelectorAll('#dkTeamForm [data-dk-tin]').forEach(el => { inputs[el.dataset.dkTin] = el.value; }); c.form = { goal: g.value, n: Number($('#dkTN').value), nOwn: c.form.nOwn, sum: c.form.sum, sumOf: c.form.sumOf, repin: c.form.repin, check: $('#dkTCheck').value, flow: fl ? fl.value : c.form.flow, inputs, draft: c.form.draft, draftSeen: c.form.draftSeen }; }
  return c.form;
}
// (another workflow picked: what it offers for the head count and the check is taken where the person has not written
// their own, and the form is drawn anew with what it asks for; what was typed stays)
function dkTeamFlow(id) {
  const c = dkTeamState(id), was = dkFlowOf(c), f = dkTeamRead(c), now = dkFlowOf(c), d = dkWfObj(now && now.defaults), wd = dkWfObj(was && was.defaults);
  const n = dkWfInt(d.n), check = dkWfTxt(d.check);
  if (n && !f.nOwn) f.n = n;
  if (check && (!f.check.trim() || f.check.trim() === dkWfTxt(wd.check))) f.check = check;
  delete sig['dk-team']; render();
}
async function dkTeamSend(id) {
  const c = dkTeamState(id), f = dkTeamRead(c);
  if (c.sending) return;
  if (!f.goal.trim() || !f.check.trim()) return toast(tt('目标和检查命令都要写', 'The goal and the check are both needed'), false);
  const fl = dkFlowOf(c), ins = fl ? (Array.isArray(fl.inputs) ? fl.inputs : []).filter(i => i && typeof i === 'object' && dkWfTxt(i.name)) : [];
  const inputs = Object.fromEntries(ins.map(i => [i.name, String(Object.prototype.hasOwnProperty.call(f.inputs, i.name) ? f.inputs[i.name] : dkWfTxt(i.default)).trim()]));
  const lacks = ins.find(i => i.required === true && !inputs[i.name]);
  if (lacks) return toast(tt(`这个流程还要填「${dkWfTxt(lacks.label) || lacks.name}」`, `This workflow needs “${dkWfTxt(lacks.label_en) || dkWfTxt(lacks.label) || lacks.name}” filled in`), false);
  // (the workflow's file changed while it was before the person, though it may read as it first did again: what is
  // shown now is what they look at, and then send)
  // (and what was read since the card was drawn, not yet drawn, is not sent: the page draws it first)
  if (fl && (!c.flowDrawn || c.flowDrawn[0] !== dkFlowKey(fl) || c.flowDrawn[1] !== fl.sum || (f.sumOf === dkFlowKey(fl) && f.sum !== fl.sum))) { f.sumOf = ''; delete sig['dk-team']; render(); return toast(tt('这个流程在你看的时候改过了，现在显示的是新的：看一遍再派。', 'This workflow changed while it was before you: what is shown now is the new one. Look at it, then send it.'), false); }
  c.sending = true; render();
  const draft = c.draft && f.draft === c.draft.id ? { draft: f.draft } : {};
  const j = await dkAct({ do: 'team', id, goal: f.goal.trim(), n: f.n, check: f.check.trim(), ...(fl ? { workflow: fl.id, from: fl.from, sum: f.sumOf === dkFlowKey(fl) ? f.sum : fl.sum, inputs } : {}), ...draft });
  c.sending = false;
  if (!j.ok) c.form.repin = true;
  if (j.ok) { store.set('deck.teamCheck', { ...store.get('deck.teamCheck', {}), [id]: f.check.trim() }); if (fl) store.set('deck.teamFlow', { ...store.get('deck.teamFlow', {}), [id]: dkFlowKey(fl) }); c.form.goal = ''; c.form.draft = ''; c.draft = null; toast(tt('派出去了：先规划', 'The team is on it: planning first')); }
  delete sig['dk-team']; dkLoadTeam(id, true); render();
}

// ---------- what is remembered: rules, decisions, what was learned, skills, tools ----------
const DRTYPE = { feedback: ['怎么干活', 'How to work'], user: ['关于你', 'About you'], project: ['项目的事', 'Project facts'], reference: ['去哪找', 'Where to look'], instruction: ['常设指令', 'Standing instructions'], other: ['别的', 'Other'] };
async function dkLoadMem(force) {
  if (DK.memBusy) { DK.memAgain = DK.memAgain || !!force; return; }
  if (document.hidden || (!force && Date.now() - DK.memAt < 15000)) return;
  DK.memBusy = true;
  try { const j = await dkGet('/api/mem'); if (j && !DK.memAgain) DK.mem = j; } catch {}
  DK.memAt = Date.now(); DK.memBusy = false;
  if (DK.memAgain) { DK.memAgain = false; return dkLoadMem(true); }
  if (dkOn()) render();
}
function dkBuildMem() { $('#view').innerHTML = dkFrame(`<div class="dk-page"><div class="dk-panel dk-mem" id="dkMem"><div class="dk-wait">${tt('读取中……', 'Loading…')}</div></div></div>`); dkLoadMem(true); }
function dkDrawMem() {
  dkLoad(); dkLoadMem(); dkLoadFlows();
  const j = DK.mem;
  if (!j) return;
  draw('dk-mem', [j.rules.map(r => [r.id, r.on, r.at]), j.decided_n, j.learned.map(x => x.id), j.skills.map(k => [k.name, k.text, k.scope]), j.tools, DK.memShow, DK.memBy, DK.memRule, DK.wfV, LANG], () => {
    const el = $('#dkMem'), top = el.scrollTop;
    const types = Object.keys(DRTYPE).map(t => [t, j.rules.filter(r => r.type === t).length]).filter(x => x[1]);
    const seg = (attr, cur, items) => `<span class="dk-seg">${items.map(([k, l, n]) => `<button type="button" ${attr}="${k}" class="${cur === k ? 'on' : ''}">${l}${n != null ? `<i>${n}</i>` : ''}</button>`).join('')}</span>`;
    const rules = j.rules.filter(r => DK.memShow === 'all' || r.type === DK.memShow).sort((a, b) => (a.on - b.on) || (b.at - a.at));
    const rule = r => `<div class="dk-rule${r.on ? '' : ' off'}"><div class="h"><b>${esc(r.name)}</b>${r.file ? `<button type="button" class="dk-sw${r.on ? ' on' : ''}" role="switch" aria-checked="${r.on}" data-dk-rule="${esc(r.id)}" data-on="${r.on ? 0 : 1}" ${DK.memRule ? 'disabled' : ''} title="${r.on ? tt('放到一边：agent 不再读到它', 'Put aside: agents no longer read it') : tt('放回来', 'Put back')}"><i></i></button>` : ''}</div>
      <p>${esc(r.text)}</p><div class="rmeta">${dkChip(r.type === 'feedback' ? 'go' : r.type === 'user' ? 'idea' : r.type === 'instruction' ? 'done' : 'idle', tt(...DRTYPE[r.type]))}<span class="dk-chip">${esc(r.scope_name || tt('所有地方', 'Everywhere'))}</span><span class="dk-chip">${r.agent === 'codex' ? 'Codex' : 'Claude Code'}</span>
        <time>${dkDate(r.at)}</time>${r.origin ? `<a class="dk-lnk" href="${dkK(r.origin)}">${tt('来自这条会话', 'From this session')}</a>` : ''}</div></div>`;
    const decided = j.decided.filter(d => DK.memBy === 'all' || d.by === DK.memBy).slice(0, 200);
    const maxTool = Math.max(1, ...j.tools.map(t => t[1]));
    el.innerHTML = `<div class="dk-ph"><h2>${tt('记住的', 'Remembered')}</h2><span class="hint">${tt('agent 从一条会话带到下一条的东西，读自它们自己存的地方。这里只能看，除了一样：把一条记忆放到一边，或放回来。', 'What the agents carry from one session to the next, read where they keep it. Looking only, but for one thing: putting a memory aside, or back.')}</span></div>
      <h3 class="dk-th">${tt(`规矩 ${j.rules.length} 条`, `${j.rules.length} rules`)}${seg('data-dk-memshow', DK.memShow, [['all', tt('全部', 'All'), j.rules.length], ...types.map(([t, n]) => [t, tt(...DRTYPE[t]), n])])}</h3>
      <div class="dk-rules2">${rules.slice(0, 150).map(rule).join('')}</div>${rules.length > 150 ? `<div class="dk-none">${tt(`还有 ${rules.length - 150} 条，先用上面的分类缩小范围`, `${rules.length - 150} more: narrow by kind above`)}</div>` : ''}
      <h3 class="dk-th">${tt(`决定 ${j.decided_n} 条`, `${j.decided_n} decisions`)}${seg('data-dk-memby', DK.memBy, [['all', tt('全部', 'All'), j.decided_n], ['you', tt('你定的', 'By you'), j.decided_you], ['agent', tt('替你定的', 'For you'), j.decided_n - j.decided_you]])}</h3>
      <div class="dk-decs">${decided.map(d => `<a class="dk-decr" href="${d.matter ? `${dkHref(d.matter)}/p/${encodeURIComponent('t:' + d.task)}` : '#/tasks'}"><span class="by ${d.by}">${d.by === 'you' ? tt('你定的', 'you') : tt('替你定的', 'for you')}</span><span class="w">${esc(d.what)}</span><small>${esc([d.of, d.in].filter(Boolean).join(' · '))}</small><time>${d.at ? dkDate(d.at) : ''}</time></a>`).join('') || `<div class="dk-none">${tt('还没有。', 'None yet.')}</div>`}</div>
      <h3 class="dk-th">${tt('从你改发的话里学到的', 'Learned from where you sent your words')}</h3>
      <div class="dk-decs">${j.learned.map(x => `<div class="dk-decr"><span class="by ${x.state === 'sent' ? 'you' : ''}">${x.state === 'changed' ? tt('你改过', 'changed') : x.state === 'kept' ? tt('你收着', 'kept') : tt('照发了', 'sent')}</span><span class="w">${esc(x.text)}</span><small>${esc(x.state === 'changed' ? tt(`判断是 ${x.was}，你发给了 ${x.to}`, `read as ${x.was}; you sent it to ${x.to}`) : x.state === 'kept' ? tt(`判断是 ${x.was}，你没发，收着了`, `read as ${x.was}; you kept it`) : tt(`发给了 ${x.to}`, `sent to ${x.to}`))}</small><button type="button" class="dk-lnk" data-dk-forget="${esc(x.id)}">${tt('忘掉', 'Forget')}</button></div>`).join('') || `<div class="dk-none">${tt('还没有。底下那条线上说的话被模型判断过、你发出或改过之后，会记在这里，下一次判断时告诉它。', 'None yet. Once words at the line were read by the model and you sent or changed them, they are noted here and told to the next reading.')}</div>`}</div>
      <h3 class="dk-th">${tt(`技能 ${j.skills.length} 个`, `${j.skills.length} skills`)}</h3>
      <div class="dk-rules2">${j.skills.map(k => `<div class="dk-rule"><div class="h"><b>${esc(k.name)}</b></div><p>${esc(k.text)}</p><div class="rmeta"><span class="dk-chip">${k.agent === 'codex' ? 'Codex' : 'Claude Code'}</span><span class="dk-chip">${esc(k.scope_name || tt('这台机器', 'This machine'))}</span>${dkSkillFlows(k)}</div></div>`).join('')}</div>
      <h3 class="dk-th">${tt('工具：最近 30 天各用了多少次', 'Tools: uses in the last 30 days')}</h3>
      <div class="dk-tools">${j.tools.map(([n, c]) => `<div><code>${esc(n)}</code><span class="meter"><i style="width: ${Math.max(1, Math.round(c / maxTool * 100))}%"></i></span><b>${Number(c).toLocaleString()}</b></div>`).join('') || `<div class="dk-none">${tt('没有记录。', 'Nothing recorded.')}</div>`}</div>`;
    el.scrollTop = top;
  });
}

// ---------- the workflows: every one of every layer, with what each step uses ----------
// A workflow is one file that says how a team works: its steps, each step's agent with its model and tools, the skill
// each step is told, the rules every agent is told, the limits, and what it asks for beside the goal. Here are all of
// them as they are kept: what the program ships, the person's own, each project's own (GET /api/flows). Looking only:
// one is picked on a matter's 「派一队」, and made or changed by a session with amail workflow. A file may be a
// repository's: every value of it is shown only when it is of its kind (dkWfTxt, dkWfInt, dkWfTxts), and escaped
// wherever it is put.
DK.wf = null; DK.wfV = 0; DK.wfText = ''; DK.wfAt = 0; DK.wfOpen = new Set(); DK.wfGo = '';
const DWFGROUP = { shipped: ['自带的', 'Shipped'], own: ['你自己的', 'Yours'] };
// (why a project's workflows were not read: its folder of them is a link, or lies under one; or it cannot be read)
const DWFWHY = { link: ['放工作流的文件夹（或它上面的一层）是一个链接：仓库带来的东西只从仓库里面读，不跟着链接去别处，所以一个也没有读。', 'Its folder of workflows (or one above it) is a link: what a repository brings is read from the repository itself, never from where a link in it points, so none was read.'], unread: ['放工作流的文件夹读不了。', 'Its folder of workflows cannot be read.'] };
const DWFSTEP = { plan: ['规划', 'Plan'], piece: ['实现', 'Pieces'], back: ['退回', 'Sent back'], accept: ['验收', 'Acceptance'] };
const DWFSTEPSAY = { plan: ['读代码，把目标分成几块', 'reads the code and splits the goal into pieces'], piece: ['每一块一个 agent，各在自己的 worktree 里做', 'an agent a piece, each in a worktree of its own'], back: ['一块没合进去或检查没过时，说给做这一块的那个 agent', 'said to the agent of a piece whose merge or check failed'], accept: ['全部合进去以后，对照目标验收', 'once all is merged, tries the result against the goal'] };
const dkWfName = f => dkSee(tt(dkWfTxt(f.name), dkWfTxt(f.name_en) || dkWfTxt(f.name)) || dkWfTxt(f.id));
const dkWfHref = f => `#/flows/${encodeURIComponent(dkWfTxt(f.key))}`;
async function dkLoadFlows(force) {
  if (DK.wfBusy) { DK.wfAgain = DK.wfAgain || !!force; return; }
  if (document.hidden || (!force && Date.now() - DK.wfAt < 15000)) return;
  DK.wfBusy = true;
  try { const j = await dkGet('/api/flows'); const t = j && JSON.stringify(j); if (j && !DK.wfAgain && t !== DK.wfText) { DK.wf = j; DK.wfText = t; DK.wfV += 1; } } catch {}
  DK.wfAt = Date.now(); DK.wfBusy = false;
  if (DK.wfAgain) { DK.wfAgain = false; return dkLoadFlows(true); }
  if (dkOn()) render();
}
function dkBuildFlows() {
  // (come by a link to one: that one is opened, and brought into sight once it is drawn)
  if (route.key) { DK.wfOpen.add(route.key); DK.wfGo = route.key; }
  $('#view').innerHTML = dkFrame(`<div class="dk-page"><div class="dk-panel dk-flows" id="dkFlows"><div class="dk-wait">${tt('读取中……', 'Loading…')}</div></div></div>`);
  dkLoadFlows(true);
}
// (a workflow's steps as given: each a table of its own, of a step the page knows)
const dkWfSteps = f => (Array.isArray(f.step_list) ? f.step_list : []).filter(s => s && typeof s === 'object' && dkWfOwn(DWFSTEP, s.step));
// (a workflow closed, in a few words: the models of its steps and its limits; or, of a file not shown here, why)
function dkWfSets(f) {
  if (f.too_large === true) return tt('文件超过 1 MiB，太大，这里不显示它的内容', 'Over 1 MiB: too large to be shown here');
  if (f.unread) return tt('没有读：这一页最多读 64 MB 的文件', 'Not read: this page reads 64 MB of files at most');
  if (f.partial) return tt('没有完整列出：这一页最多 4 MB', 'Not shown in full: this page holds 4 MB at most');
  const st = dkWfSteps(f).filter(s => s.starts === true);
  if (!st.length) return '';
  const models = st.filter(s => dkWfTxt(s.model)).map(s => `${tt(...DWFSTEP[s.step])} ${dkWfTxt(s.model)}`), [pieces, tries, rounds] = [f.max_pieces, f.tries, f.rounds].map(dkWfInt);
  return [models.length ? models.join(tt('，', ', ')) : tt('模型按你的设置', 'models as your settings'), pieces !== null ? tt(`最多 ${pieces} 块`, `${pieces} pieces at most`) : '', tries !== null ? tt(`每块退回 ${tries} 次`, `${tries} tries a piece`) : '', rounds !== null ? tt(`补做 ${rounds} 轮`, `${rounds} round${rounds === 1 ? '' : 's'} of fixes`) : ''].filter(Boolean).join(' · ');
}
// (one step pulled open: the agent and how it is started, its tools, and its skill, whose sentence is pulled open again)
function dkWfStep(f, s) {
  const k = `${dkWfTxt(f.key)}|${s.step}`, open = DK.wfOpen.has('s|' + k), code = l => l.map(x => `<code>${esc(x)}</code>`).join(' ');
  const [model, effort, mode, skill, file, about] = [s.model, s.effort, s.mode, s.skill, s.skill_file, s.about].map(dkWfTxt), allow = dkWfTxts(s.allow), deny = dkWfTxts(s.deny);
  const how = [model ? tt(`模型 ${model}`, `model ${model}`) : '', effort ? tt(`思考 ${effort}`, `effort ${effort}`) : '', mode ? tt(`权限模式 ${mode}`, `permission mode ${mode}`) : ''].filter(Boolean);
  const agent = s.starts === true ? [s.agent === 'claude' ? 'Claude Code' : dkWfTxt(s.agent), ...(how.length ? how : [tt('按你的设置启动', 'started as your settings say')])].filter(Boolean) : [tt('还是做这一块的那个 agent', 'the same agent as the piece’s')];
  const tools = [allow.length ? `<span>${tt('直接允许', 'Allowed')} ${code(allow)}</span>` : '', deny.length ? `<span>${tt('禁止', 'Denied')} ${code(deny)}</span>` : ''].filter(Boolean).join('');
  const sk = `<button type="button" class="dk-wfsk" data-dk-wfsk="${esc(k)}" aria-expanded="${open}">${tt('技能', 'Skill')} <code>${esc(dkSee(skill) || '—')}</code>${file ? '' : `<em>${tt('找不到这个文件', 'no such file')}</em>`}</button>`
    + (open ? `<div class="dk-wfskb">${about ? `<p>${esc(about)}</p>` : ''}${file ? `<code>${esc(dkSee(file))}</code>` : `<p>${tt('在这个流程能用的几个地方都没找到这个技能文件。', 'This skill file is in none of the places this workflow can use.')}</p>`}</div>` : '');
  return `<li><b class="k">${tt(...DWFSTEP[s.step])}</b><div class="w"><span class="say">${tt(...DWFSTEPSAY[s.step])}</span>
    <span class="m">${agent.map(x => `<span>${esc(x)}</span>`).join('')}</span>${tools ? `<span class="m">${tools}</span>` : ''}<div class="sk">${sk}</div></div></li>`;
}
// (one workflow: a line, pulled open for its steps, its rules, what it asks for, its file and its faults)
function dkWfHtml(f) {
  const key = dkWfTxt(f.key), id = dkSee(f.id), name = dkWfName(f), open = DK.wfOpen.has(key), faults = dkWfTxts(f.faults), sets = dkWfSets(f), about = tt(dkWfTxt(f.about), dkWfTxt(f.about_en) || dkWfTxt(f.about));
  const chips = [faults.length ? `<span class="dk-chip">${tt('文件有问题', 'Its file is not right')}</span>` : '', f.covered ? `<span class="dk-chip">${tt('用的是你自己的同名流程', 'Yours of the same name is used')}</span>` : ''].join('');
  const head = `<button type="button" class="dk-wfh" data-dk-wf="${esc(key)}" aria-expanded="${open}"><i class="chev" aria-hidden="true">›</i><span class="n">${esc(name)}${name !== id ? `<code>${esc(id)}</code>` : ''}</span><span class="a">${esc(about)}</span><span class="s">${esc(sets)}</span><span class="c">${chips}</span></button>`;
  if (!open) return `<div class="dk-wf" id="dkwf-${esc(key)}">${head}</div>`;
  const steps = dkWfSteps(f), rules = dkWfTxts(f.rules), file = dkWfTxt(f.file);
  const inputs = (Array.isArray(f.inputs) ? f.inputs : []).filter(i => i && typeof i === 'object' && dkWfTxt(i.name));
  const d = dkWfObj(f.defaults), n = dkWfInt(d.n), check = dkWfTxt(d.check), [pieces, tries, rounds, most] = [f.max_pieces, f.tries, f.rounds, f.n_max].map(dkWfInt);
  const offers = [n !== null ? esc(tt(`人数默认 ${n}`, `${n} agents unless you say`)) : '', check ? `${tt('检查命令默认', 'Its check unless you say')} <code>${esc(check)}</code>` : ''].filter(Boolean);
  const limits = [pieces !== null ? tt(`一个计划最多 ${pieces} 块`, `${pieces} pieces in a plan at most`) : '', tries !== null ? tt(`每块最多退回 ${tries} 次`, `${tries} tries a piece`) : '', rounds !== null ? tt(`验收后最多补做 ${rounds} 轮`, `${rounds} round${rounds === 1 ? '' : 's'} of fixes after acceptance`) : '', most !== null ? tt(`一队最多 ${most} 个 agent`, `${most} agents a team at most`) : ''].filter(Boolean);
  const input = i => { const [name, label, labelEn, ab, abEn, dflt] = [i.name, i.label, i.label_en, i.about, i.about_en, i.default].map(dkWfTxt); return `<li><b>${esc(tt(label || name, labelEn || label || name))}</b>${i.required === true ? tt('（必填）', ' (needed)') : ''}${ab || abEn ? ` · ${esc(tt(ab || abEn, abEn || ab))}` : ''}${dflt ? ` · ${tt('默认', 'default')} ${esc(dflt)}` : ''} <code>{{${esc(name)}}}</code></li>`; };
  const body = [
    faults.length ? `<div class="dk-wfbad"><b>${tt('这个文件有问题，派一队时选不了它：', 'Its file is not right: a team cannot be put on it until it is:')}</b><ul>${faults.map(x => `<li>${esc(x)}</li>`).join('')}</ul></div>` : '',
    f.covered ? `<p class="dk-wfnote">${tt('你自己的流程里有一个同名的，派一队时用的是你的那个。', 'One of yours has the same name: a team asking for it gets yours.')}</p>` : '',
    f.from === 'project' ? `<p class="dk-wfnote">${tt('这个项目自己的：只在「派一队」里把它选作这个项目的流程时才用；只说名字派的队不会用它。', 'This project’s own: used only when it is picked as the project’s on a team’s form, never for its name alone.')}</p>` : '',
    steps.length ? `<h4>${tt('步骤', 'Steps')}</h4><ol class="dk-wfsteps">${steps.map(s => dkWfStep(f, s)).join('')}</ol>` : '',
    rules.length ? `<h4>${tt('规则（每一步的 agent 都会被告知）', 'Rules (told to the agent of every step)')}</h4><ul>${rules.map(r => `<li>${esc(r)}</li>`).join('')}</ul>` : '',
    steps.length && limits.length ? `<h4>${tt('上限', 'Limits')}</h4><p>${esc(limits.join(' · '))}</p>` : '',
    steps.length ? `<h4>${tt('派的时候要填', 'Asked for when a team is put on it')}</h4><ul><li>${tt('要做成什么、几个 agent、检查命令（每一队都要）', 'What is to be done, how many agents, the check (every team)')}</li>${inputs.map(input).join('')}${offers.length ? `<li>${offers.join(tt('；', '; '))}</li>` : ''}</ul>` : '',
    file ? `<h4>${tt('文件', 'File')}</h4><div class="dk-wffile"><code>${esc(dkSee(file))}</code>${dkClean(file) ? `<button type="button" class="dk-lnk" data-dk-wfcopy="${esc(file)}">${tt('复制路径', 'Copy the path')}</button>` : ''}</div>` : '',
  ].join('');
  return `<div class="dk-wf open" id="dkwf-${esc(key)}">${head}<div class="dk-wfb">${body}</div></div>`;
}
// (what was removed from a group (amail workflow remove): moved aside into .removed, never deleted; each by its name and
// when, folded at the group's end, quietly. A session puts one back with amail workflow restore)
const dkWfRemoved = g => (Array.isArray(g.removed) ? g.removed : []).filter(r => r && typeof r === 'object' && dkWfTxt(r.id));
function dkWfRemovedHtml(g) {
  const rm = dkWfRemoved(g);
  if (!rm.length) return '';
  const at = r => (typeof r.at === 'number' && r.at > 0 ? `${dkDate(r.at)} ${dkClock(r.at)}` : '');
  return `<details class="dk-wfrm"><summary>${tt(`移走的 ${rm.length} 个`, `${rm.length} removed`)}</summary><ul>${rm.map(r => `<li><span class="n">${esc(dkSee(r.id))}</span><time>${esc(tt(`${at(r)} 移走`, `removed ${at(r)}`))}</time>${dkClean(r.file) ? `<code>${esc(r.file)}</code>` : ''}</li>`).join('')}</ul><p>${tt('移走的放在旁边的 .removed 文件夹里，没有删掉。会话用 <code>amail workflow restore 名字</code> 放回最新移走的那一个。', 'Kept aside in the .removed folder beside them, not deleted. A session puts the newest removed one of a name back with <code>amail workflow restore NAME</code>.')}</p></details>`;
}
function dkFlowsHtml(j) {
  const flowsOf = g => (Array.isArray(g.flows) ? g.flows : []).filter(f => f && typeof f === 'object');
  const all = (Array.isArray(j.groups) ? j.groups : []).filter(g => g && typeof g === 'object'), groups = all.filter(g => flowsOf(g).length || dkWfInt(g.more) || dkWfOwn(DWFWHY, g.why) || dkWfRemoved(g).length);
  const byName = fs => fs.slice().sort((a, b) => dkWfName(a).localeCompare(dkWfName(b), LANG === 'en' ? 'en' : 'zh') || dkWfTxt(a.id).localeCompare(dkWfTxt(b.id)));
  const n = k => tt(`${k} 个`, `${k}`);
  const group = g => {
    const fs = flowsOf(g), more = dkWfInt(g.more), why = dkWfOwn(DWFWHY, g.why);
    const head = g.from === 'project' ? `<a href="${dkHref(dkWfTxt(g.matter))}">${esc(dkSee(g.title))}</a><small>${tt('这个项目自己的', 'This project’s own')} · ${n(fs.length)}</small>` : `${tt(...(dkWfOwn(DWFGROUP, g.from) || ['', '']))}<small>${n(fs.length)}</small>`;
    return `<section class="dk-wfg"><h3 class="dk-th">${head}</h3><div class="dk-wfs">${byName(fs).map(dkWfHtml).join('')}</div>${why ? `<div class="dk-none">${tt(...why)}</div>` : ''}${more ? `<div class="dk-none">${tt(`还有 ${more} 个文件没有读：一个文件夹最多看 100 个。`, `${more} more files were not read: 100 of a folder at most.`)}</div>` : ''}${dkWfRemovedHtml(g)}</section>`;
  };
  const mine = all.some(g => g.from !== 'shipped' && flowsOf(g).length), unlisted = dkWfInt(j.unlisted);
  return `<div class="dk-ph"><h2>${tt('工作流', 'Workflows')}</h2><span class="hint">${tt('一个工作流是一个文件，说一队 agent 怎么干活：几个步骤，每一步的 agent 用什么模型和工具、照哪个技能做，所有 agent 都要守的规则，上限，派的时候要你填什么。在一件事的「派一队」里选用。这里只能看。', 'A workflow is one file that says how a team of agents works: its steps, the model and tools of each step’s agent and the skill it follows, the rules every agent keeps, its limits, and what it asks you for. It is picked on a matter’s team form. Looking only.')}</span></div>
    ${groups.map(group).join('')}${unlisted ? `<div class="dk-none">${tt(`还有 ${unlisted} 个工作流没有列出：这一页最多 4 MB。`, `${unlisted} more workflows are not listed: this page holds 4 MB at most.`)}</div>` : ''}${mine ? '' : `<div class="dk-none dk-wfhow">${tt('还没有你自己的或哪个项目自己的工作流：在一条会话里用 <code>amail workflow new 名字</code> 复制一份来改，加 <code>--project</code> 就放进那个项目的仓库。', 'None of yours or of a project yet: in a session, <code>amail workflow new NAME</code> copies one to change; with <code>--project</code> it goes into the project’s repository.')}</div>`}`;
}
function dkDrawFlows() {
  dkLoad(); dkLoadFlows();
  const j = DK.wf;
  if (!j) return;
  draw('dk-flows', [DK.wfV, [...DK.wfOpen], LANG], () => {
    const el = $('#dkFlows');
    if (!el) return;
    const top = el.scrollTop;
    el.innerHTML = dkFlowsHtml(j);
    el.scrollTop = top;
    // (come by a link to one: brought into sight once, where the person asked to go)
    const go = DK.wfGo && document.getElementById('dkwf-' + DK.wfGo);
    if (go) { DK.wfGo = ''; go.scrollIntoView({ block: 'start' }); }
  });
}
// (the workflows that call on an agent's skill: by /NAME in a step's skill, or Skill(NAME) among a step's tools; a
// rule only names it. A team's agents are Claude Code's: a Codex skill is called on by none; one a repository carries,
// only by the workflows a team on that repository can follow)
function dkSkillFlows(k) {
  if (!DK.wf || k.agent === 'codex') return '';
  const uses = (Array.isArray(DK.wf.groups) ? DK.wf.groups : []).flatMap(g => (g && Array.isArray(g.flows) ? g.flows : [])).filter(f => f && typeof f === 'object' && dkWfTxts(f.calls).includes(k.name) && (!k.scope || f.from !== 'project' || f.repo === k.scope));
  return uses.length ? `<span class="dk-skwf">${tt('用在', 'Used by')} ${uses.map(f => `<a href="${dkWfHref(f)}">${esc(dkWfName(f))}</a>`).join(tt('、', ', '))}</span>` : '';
}

// ---------- what was learned: the notes sessions left for the next one (amail learn) ----------
// A note stands once a session writes it, and agents find it with amail find: there is no queue to go through. The
// person sets one aside, puts one back (held: no session changes it; the note that stood in its place is set aside),
// lets go of that hold, or rewrites one in place (it is then theirs: no session changes it). Every string of a note is
// a session's words: escaped wherever it is put.
const DNKIND = { lesson: ['经验', 'Lesson'], howto: ['做法', 'How-to'], decision: ['决定', 'Decision'] };
DK.nOpen = new Set(); DK.nFold = new Set(); DK.nEdit = null; DK.nDraft = ''; DK.nBusy = null; DK.learnedAt = 0;
async function dkLoadLearned(force) {
  if (DK.nEdit) return;  // (while a note is being rewritten, the list stays as it is)
  if (DK.learnedBusy) { DK.learnedAgain = DK.learnedAgain || !!force; return; }
  if (document.hidden || (!force && Date.now() - DK.learnedAt < 15000)) return;
  DK.learnedBusy = true;
  try { const j = await dkGet('/api/know?learned=1'); if (j && j.ok && !DK.learnedAgain) DK.learned = j; } catch {}
  DK.learnedAt = Date.now(); DK.learnedBusy = false;
  if (DK.learnedAgain) { DK.learnedAgain = false; return dkLoadLearned(true); }
  if (dkOn()) render();
}
function dkBuildLearned() { $('#view').innerHTML = dkFrame(`<div class="dk-page"><div class="dk-panel dk-learned" id="dkLearned"><div class="dk-wait">${tt('读取中……', 'Loading…')}</div></div></div>`); dkLoadLearned(true); }
const dkNoteOf = id => ((DK.learned || {}).groups || []).flatMap(g => g.notes).find(n => n.id === id);
// (a session's name is its own word: it always comes after the fixed word 会话 / session, so that no name, 「你」 or
// 「你改写过」 among them, reads as the person. Only a note with no session's name is the person's: 你)
function dkNoteWho(n) {
  if (!n.by) return tt('你', 'You');
  return n.mine ? tt(`你改写过（原来是会话 ${n.by} 写的）`, `Rewritten by you (first written by session ${n.by})`) : tt(`会话 ${n.by}`, `Session ${n.by}`);
}
function dkNoteHtml(n) {
  const open = DK.nOpen.has(n.id), editing = DK.nEdit === n.id, busy = DK.nBusy === n.id, id = esc(n.id);
  const long = n.text.length > 160 || n.text.split('\n').length > 3;
  const used = n.uses ? tt(`用过 ${n.uses} 次`, `used ${n.uses} time${n.uses > 1 ? 's' : ''}`) : tt('还没人用过', 'not used yet');
  const state = n.state === 'replaced' ? tt(`被新的一条替换了${n.replaced_line ? '：' + n.replaced_line : ''}`, `Replaced by a newer note${n.replaced_line ? ': ' + n.replaced_line : ''}`)
    : n.state === 'wrong' ? tt(`会话 ${n.wrong_by} 说它有错：${n.wrong_why}`, `Found wrong by session ${n.wrong_by}: ${n.wrong_why}`)
    : n.state === 'aside' && n.aside_for ? tt(`你恢复了它替换掉的那条，这条就搁置了${n.aside_line ? '：' + n.aside_line : ''}`, `Set aside: you put back the note it stood in the place of${n.aside_line ? ': ' + n.aside_line : ''}`)
    : n.state === 'aside' ? tt('你搁置了', 'Set aside by you') : '';
  const text = editing ? `<textarea id="dkNEdit" rows="4" maxlength="2400" aria-label="${tt('改写这一条', 'Rewrite this note')}">${esc(DK.nDraft)}</textarea>` : `<p class="dk-ntext${open ? ' open' : ''}">${esc(n.text)}</p>`;
  const acts = editing
    ? `<button type="button" class="dk-btn key" data-dk-nsave="${id}"${busy ? ' disabled' : ''}>${tt('保存', 'Save')}</button><button type="button" class="dk-btn" data-dk-ncancel>${tt('取消', 'Cancel')}</button>`
    : `${long ? `<button type="button" class="dk-lnk" data-dk-nopen="${id}" aria-expanded="${open}">${open ? tt('收起', 'Less') : tt('展开全文', 'Whole text')}</button>` : ''}`
      + (n.state === 'stands' ? `<button type="button" class="dk-lnk" data-dk-nact="aside" data-id="${id}"${busy ? ' disabled' : ''} title="${tt('agent 不再查到它；可以恢复', 'Agents no longer find it; it can be put back')}">${tt('搁置', 'Set aside')}</button>`
        : `<button type="button" class="dk-lnk" data-dk-nact="back" data-id="${id}"${busy ? ' disabled' : ''} title="${tt('重新算数，agent 又能查到它', 'It stands again, and agents find it')}">${tt('恢复', 'Put back')}</button>`)
      + (n.held ? `<button type="button" class="dk-lnk" data-dk-nact="free" data-id="${id}"${busy ? ' disabled' : ''} title="${tt('不再拦着会话：它们又可以替换它或说它有错（你改写过的仍然只有你能改）', 'Sessions may replace it or call it wrong again (one you rewrote stays yours)')}">${tt('放开', 'Let go')}</button>` : '')
      + `<button type="button" class="dk-lnk" data-dk-nedit="${id}"${busy ? ' disabled' : ''} title="${tt('改写后这一条就是你的，会话不能再改', 'Once rewritten it is yours, and no session changes it')}">${tt('改写', 'Rewrite')}</button>`;
  // (a note the person put back: a quiet word that no session changes it now, and that the note which stood in its
  // place was set aside)
  const pushed = (n.put_aside || []).length ? tt('；替换它的那条搁置了', '; the note that stood in its place is set aside') : '';
  const held = n.held && !n.mine && n.state === 'stands' ? `<span>${tt('你恢复的，会话不能再改', 'put back by you; no session changes it')}${pushed}</span>` : '';
  return `<div class="dk-note${n.state === 'stands' ? '' : ' off'}"><div class="h">${dkChip('idle', tt(...(DNKIND[n.kind] || DNKIND.lesson)))}${state ? `<span class="st">${esc(state)}</span>` : ''}</div>
    ${text}<div class="nmeta"><span class="who">${esc(dkNoteWho(n))}</span><time>${dkDate(n.at)}</time><span>${esc(used)}</span>${held}<code>${id}</code><span class="sp"></span>${acts}</div></div>`;
}
function dkDrawLearned() {
  dkLoad(); dkLoadLearned();
  const j = DK.learned;
  if (!j) return;
  draw('dk-learned', [j.groups.map(g => [g.id, g.title, g.notes.map(n => [n.id, n.state, n.text, n.uses, n.mine, n.held, n.replaced_line, n.wrong_why, n.wrong_by, n.aside_for, n.aside_line, (n.put_aside || []).join()])]), j.n, j.more, [...DK.nOpen], [...DK.nFold], DK.nEdit, DK.nBusy, LANG], () => {
    const el = $('#dkLearned');
    if (!el) return;
    const top = el.scrollTop, all = j.groups.reduce((a, g) => a + g.notes.length, 0);
    const group = g => {
      const on = g.notes.filter(n => n.state === 'stands'), off = g.notes.filter(n => n.state !== 'stands'), shut = !DK.nFold.has(g.id);
      const head = g.id ? `<a href="${dkHref(g.id)}">${esc(g.title)}</a>` : esc(tt('不属于哪件事', 'In no matter'));
      return `<section class="dk-ngroup"><h3 class="dk-th">${head}<small>${tt(`${on.length} 条算数`, `${on.length} standing`)}</small></h3>
        <div class="dk-notes">${on.map(dkNoteHtml).join('') || `<div class="dk-none">${tt('这里没有算数的了。', 'None here stands now.')}</div>`}</div>
        ${off.length ? `<button type="button" class="dk-nfold" data-dk-nfold="${esc(g.id)}" aria-expanded="${!shut}">${shut ? '▸' : '▾'} ${tt(`另外 ${off.length} 条不再算数：被替换、有错或搁置的`, `${off.length} more no longer stand: replaced, found wrong or set aside`)}</button>${shut ? '' : `<div class="dk-notes">${off.map(dkNoteHtml).join('')}</div>`}` : ''}</section>`;
    };
    el.innerHTML = `<div class="dk-ph"><h2>${tt('学到的', 'Learned')}</h2><span class="hint">${tt('会话用 amail learn 留给下一条会话的经验、做法和决定，写下就算数，agent 用 amail find 查得到。不对的就搁置或改写；你改写或恢复过的，会话不能再改，恢复的可以再放开。', 'What sessions left for the next one with amail learn: lessons, ways of doing things, decisions. A note stands once written and agents find it with amail find. Set aside or rewrite what is wrong; one you rewrote or put back no session changes, and one you put back you can let go.')}</span></div>
      ${all ? j.groups.map(group).join('') : `<div class="dk-none">${tt('还没有。会话学到值得留给下一条会话的东西时，会用 amail learn 写在这里。', 'None yet. When a session learns something the next one should know, it writes it here with amail learn.')}</div>`}
      ${j.more ? `<div class="dk-none">${tt(`只列了最新的 ${all} 条，一共 ${j.n} 条。`, `The newest ${all} of ${j.n} are listed.`)}</div>` : ''}`;
    el.scrollTop = top;
    const ed = $('#dkNEdit');
    if (ed && document.activeElement !== ed) { ed.focus(); ed.setSelectionRange(ed.value.length, ed.value.length); }
  });
}
async function dkNoteDo(body) {
  if (DK.nBusy) return;
  DK.nBusy = body.id; render();
  let j;
  try { j = await api('know', body); } catch (e) { j = { ok: false, msg: tt(`没连上 sturnus 服务：${e.message}`, `Could not reach the sturnus service: ${e.message}`) }; }
  DK.nBusy = null;
  if (j.msg) toast(j.msg, j.ok);
  if (j.ok && body.do === 'rewrite') { DK.nEdit = null; DK.nDraft = ''; }
  dkLoadLearned(true);
  render();
}

// ---------- how the back is organised ----------
const DCON = { word: ['你的话', 'Your words', '你说过的每一句，原样存着。一切从这里起头', 'Each thing you said, as said. Everything starts here'], rule: ['决定和规矩', 'Decisions and rules', '定下来的事，写着谁定的、记在哪个部分', 'What was decided, by whom, and with which part'],
  idea: ['想法', 'Ideas', '扔进来、还没变成事的', 'Thrown in, no matter yet'], check: ['对一下的结果', 'Checks', '你的印象和记录哪里不一样', 'Where your picture and the record differ'],
  scope: ['范围', 'Scopes', '工作区，和它下面的文件夹', 'A workspace and its folders'], matter: ['事', 'Matters', '有目标、有状态的一桩工作，有固定的位置', 'A piece of work with an aim and a state, at a fixed place'],
  part: ['部分', 'Parts', '一件事路线上的一步，在五个阶段里的一个', 'A step on a matter’s way, in one of five stages'], brief: ['简报', 'Briefs', '算出来的，不单独存', 'Computed, never kept'],
  session: ['会话', 'Sessions', '一个 agent 的一段工作；可以换，不影响事', 'An agent’s stretch of work; replaceable without touching the matter'], turn: ['一轮对话', 'Turns', '你的一句话，到它的回答', 'A word of yours up to its answer'],
  step: ['步骤', 'Steps', '一轮里用过的每个工具、跑过的每条命令', 'Each tool used and command run in a turn'], made: ['做出来的', 'What was made', '提交、发布、文件，指向原件', 'Commits, releases, files: pointers to the originals'],
  review: ['简报', 'Briefings', '日、周、月、年', 'Day, week, month, year'], card: ['界面模板', 'Templates', '每个概念的一种摆法', 'One way to show each concept'], skill: ['技能和工具', 'Skills and tools', '会话干活时能用的', 'What sessions can use at work'] };
const DLAYER = { yours: ['你这边的：你说的、你定的', 'Yours: what you said and decided'], shape: ['事的结构：稳定的东西在这一层', 'The shape of the work: what stays is here'], raw: ['干活的原件：只追加，不改写', 'The originals: only added to, never rewritten'], own: ['秘书自己的：怎么看、怎么做', 'The secretary’s own: how to look, how to act'] };
const DVERB = { went: ['去了', 'went to'], became: ['记成', 'became'], covers: ['管到', 'covers'], has: ['分成', 'has'], done_by: ['由它做', 'is done by'], holds: ['包含', 'holds'], made: ['做出', 'made'], changed: ['改了', 'changed'] };
function dkBuildModel() {
  $('#view').innerHTML = dkFrame(`<div class="dk-page"><div class="dk-panel dk-model" id="dkModel"><div class="dk-wait">${tt('读取中……', 'Loading…')}</div></div></div>`);
  dkGet('/api/model').then(j => { DK.model = j; if (dkOn()) render(); }).catch(() => {});
}
function dkDrawModel() {
  const j = DK.model;
  if (!j) return;
  draw('dk-model', [j, LANG], () => {
    const n = x => (x == null ? '' : Number(x).toLocaleString());
    const bands = Object.keys(DLAYER).map(l => `<div class="dk-band l-${l}"><h3>${tt(...DLAYER[l])}</h3><div class="cs">${j.concepts.filter(c => c.layer === l).map(c => { const [zh, en, szh, sen] = DCON[c.id] || [c.id, c.id, '', '']; return `<div class="dk-con"><b>${tt(zh, en)}</b>${c.n != null ? `<i>${n(c.n)}</i>` : ''}<span>${tt(szh, sen)}</span><code>${esc(LANG === 'en' ? c.where : c.where.split(':')[0])}</code></div>`; }).join('')}</div></div>`).join('');
    const ties = j.ties.map(t => {
      const how = t.how ? Object.entries(t.how).sort((a, b) => b[1] - a[1]).map(([k, c]) => `${tt(...(DHOW[k] || [k, k]))} ${n(c)}`).join('；') : '';
      return `<div class="dk-tie"><b>${tt(DCON[t.from][0], DCON[t.from][1])}</b><span class="v">${tt(...DVERB[t.verb])}</span><b>${tt(DCON[t.to][0], DCON[t.to][1])}</b>${dkChip(t.known === 'counted' ? 'done' : 'idea', t.known === 'counted' ? tt('数出来的', 'Counted') : tt('模型判断', 'Judged by a model'))}${t.n != null ? `<i>${n(t.n)}</i>` : '<i></i>'}<small>${esc(how)}</small></div>`;
    }).join('');
    $('#dkModel').innerHTML = `<div class="dk-ph"><h2>${tt('后台怎么组织', 'How the back is organised')}</h2><span class="hint">${tt('十五个概念，分四层；九种连接。前台每一屏都只是从这里取出来的一种看法。数字是现在记录里的。', 'Fifteen concepts in four layers; nine ties. Every screen in front is one way of looking at this. The numbers are what the record holds now.')}</span></div>
      ${bands}<div class="dk-rules"><div><b>${tt('每样东西只存一处', 'Each thing is kept once')}</b><span>${tt('别处出现的都是指过去的，所以不会两边对不上。', 'Whatever shows it elsewhere points there, so two places cannot disagree.')}</span></div>
      <div><b>${tt('每个连接都写明凭什么连的', 'Each tie says how it is known')}</b><span>${tt('数出来的每次都一样；模型判断的可以改；你说的谁也改不了。', 'Counted is the same every time; judged can be overturned; what you said stands.')}</span></div>
      <div><b>${tt('原件不动，摘要可以重算', 'Originals stay, summaries can be made again')}</b><span>${tt('每件事的简报、日报周报、话去了哪，都能从原件再算一遍。', 'Briefs, reports and where a word went can all be made again from the originals.')}</span></div></div>
      <h3 class="dk-th">${tt('谁连着谁', 'What is tied to what')}</h3><div class="dk-ties">${ties}</div>`;
  });
}

// ---------- the frame ----------
window.build = function () {
  // (the window was made as narrow as a phone while a page of the desk was up: its address is read again as a phone
  // reads it, before the phone's pages are built for it)
  const on = dkOn(), pj = pjOn();
  document.documentElement.classList.toggle('dk-on', on && !pj);
  document.documentElement.classList.toggle('pj-on', pj);
  if (!on) return K2.build();
  if (pj) kMenusShut();
  closeOverlays();
  for (const k in sig) if (k.startsWith('dk-') || k.startsWith('pj')) delete sig[k];
  DK.menu = false; DK.move = null;
  if (route.name !== 'sync') DK.aligned = new Set();  // (what was gone through on a visit to the aligning page is remembered while on it)
  if (route.name === 'answer') DK.ans = null;
  if (route.name === 'review') {  // (the reports keep their page: it is put under this frame's bar)
    K2.build();
    const rv = $('#view .rv');
    if (rv) { rv.remove(); $('#view').innerHTML = dkFrame('<div class="dk-page"><div class="dk-panel dk-rv" id="dkRv"></div></div>'); $('#dkRv').appendChild(rv); }
    return;
  }
  if (route.name === 'desk') dkBuildDesk();
  else if (route.name === 'matter') dkBuildMatter();
  else if (route.name === 'said') dkBuildSaid();
  else if (route.name === 'model') dkBuildModel();
  else if (route.name === 'answer') dkBuildAnswer();
  else if (route.name === 'mem') dkBuildMem();
  else if (route.name === 'flows') dkBuildFlows();
  else if (route.name === 'learned') dkBuildLearned();
  else if (route.name === 'sync') dkBuildSync();
  else if (route.name === 'team') dkBuildTeam();
  else if (route.name === 'product') dkBuildProd();
};
function dkSidePatch() {  // (the frame inside: its mark leads back to the desk, and the way across stands at its top, as it does on the bot's side)
  const logo = document.querySelector('#ks .ks-logo');
  if (logo && logo.getAttribute('href') !== '#/desk') { logo.setAttribute('href', '#/desk'); logo.title = tt('回到 Bot', 'Back to the bot'); logo.setAttribute('aria-label', logo.title); }
  const top = document.querySelector('#ks:not(.strip) .ks-top');
  if (top && !document.querySelector('#ks .dk-swap')) top.insertAdjacentHTML('afterend', `<nav class="dk-swap" aria-label="${tt('桌面和会话', 'The desk and the sessions')}"><a href="#/desk" title="${tt('桌面：所有的事从这里进，也在这里跟 Bot 说话（按 B 来回切换）', 'The desk: the way in to every matter, and where the bot is spoken to (B goes across)')}">${tt('桌面', 'Desk')}</a><span class="on" aria-current="page">${tt('会话', 'Sessions')}</span></nav>`);
  const show = document.querySelector('#ks.strip #ksShow');  // (folded to its strip of icons: the desk's is the first below the unfold button)
  if (show && !document.querySelector('#ks .dk-back')) show.insertAdjacentHTML('afterend', `<a class="kr-b dk-back" href="#/desk" title="${tt('桌面：所有的事从这里进（B）', 'The desk: the way in to every matter (B)')}" aria-label="${tt('桌面', 'Desk')}">${I.grid}</a>`);
}
KV.sideMore = () => { if (!phone()) dkSidePatch(); };
window.render = function () {
  if (!S) return;
  if (DK.settled !== S) { DK.settled = S; dkSettle(); }
  // (where the person is on the inside: come back to from the bot's side)
  if ((!dkOn() || pjOn()) && dkIsInside(location.hash) && DK.insideAt !== location.hash) { DK.insideAt = location.hash; store.set('deck.inside', location.hash); }
  if (!dkOn()) return K2.render();
  if (KV.blind) { KV.blind = false; for (const k in sig) delete sig[k]; route = parseRoute(); routedAt = location.hash; build(); }
  if (!document.hidden) store.set('deck.dkHere', Date.now() / 1000);
  if (route.name === 'review') { K2.render(); return dkDrawBar(); }
  if (pjOn() && !phone()) kDrawSide();
  kNotify();
  dkDrawBar();
  if (route.name === 'desk') dkDrawDesk();
  else if (route.name === 'matter') dkDrawMatter();
  else if (route.name === 'said') dkDrawSaid();
  else if (route.name === 'model') dkDrawModel();
  else if (route.name === 'answer') dkDrawAnswer();
  else if (route.name === 'mem') dkDrawMem();
  else if (route.name === 'flows') dkDrawFlows();
  else if (route.name === 'learned') dkDrawLearned();
  else if (route.name === 'sync') dkDrawSync();
  else if (route.name === 'team') dkDrawTeam();
  else if (route.name === 'product') dkDrawProd();
  if (ASST.open) draw('asst-head', [S.models && S.models.assist && S.models.assist.label, S.voice && S.voice.on], () => drawAsst(true));
  if (!$('#palette').hidden) drawPalette();
};
// (the look of the new frame, and which page comes first: with the other display settings)
window.drawSettings = function () {
  K2.drawSettings();
  const skin = document.querySelector('#settingsBody .skin-pick, .modal .skin-pick');
  if (!skin || document.querySelector('.dk-look-opt')) return;
  const cur = store.get('deck.look', 'glass'), first = store.get('deck.first', 'desk');
  skin.closest('.opt').hidden = cur !== 'paper';  // (the pages' own colours are paper's: the other looks bring theirs)
  const looks = phone() ? '' : `<div class="opt dk-look-opt"><div><h4>${tt('外观', 'Look')}</h4><p>${tt('同一套布局的三种样子，Bot 这几页和会话页面都跟着变。只换颜色、圆角和阴影。', 'Three looks of one layout, for the bot’s pages and the session pages alike: only colours, corners and shadows change.')}</p></div>
      <div class="dk-looks">${Object.entries(DLOOK).map(([k, l]) => `<button type="button" class="wsc-card${cur === k ? ' on' : ''}" data-dk-look="${k}" aria-pressed="${cur === k}"><span class="dk-look-prev" data-look="${k}"><i></i><i></i><i></i></span><b>${tt(...l)}</b><small>${tt(...DLOOK_SAY[k])}</small></button>`).join('')}</div></div>`;
  skin.closest('.opt').insertAdjacentHTML('beforebegin', `${looks}
    <div class="opt dk-look-opt"><div><h4>${tt('打开时先看什么', 'What comes first')}</h4><p>${tt('Bot 按事来看，是主入口；会话是里面，每条会话和它的终端。', 'The bot shows the matters and is the way in; sessions are the inside, each with its terminal.')}</p></div>
      <div class="seg">${[['desk', tt('桌面', 'Desk')], ['sessions', tt('会话', 'Sessions')]].map(([k, l]) => `<button type="button" data-dk-first="${k}" class="${first === k ? 'on' : ''}">${l}</button>`).join('')}</div></div>
    <div class="opt dk-look-opt"><div><h4>${tt('跟 bot 说的话：没提到哪件事的', 'Words to the bot that name no matter')}</h4><p>${tt('让模型判断：是给哪件事的（发出去之前有几秒可以改）、是个问题（读记录回答，不叫醒会话）、还是先收着。关掉就一律先收着。', 'A model reads them: for which matter (a few seconds to change it before they go), a question (answered from the record, no session woken), or to be kept. Off: they are always kept.')}</p></div>
      <div class="seg">${[[true, tt('让模型判断', 'A model reads them')], [false, tt('一律先收着', 'Always kept')]].map(([k, l]) => `<button type="button" data-dk-judge="${k ? 1 : 0}" class="${store.get('deck.judge', true) === k ? 'on' : ''}">${l}</button>`).join('')}</div></div>
    ${phone() ? '' : `<div class="opt dk-look-opt"><div><h4>${tt('Bot 页上方的椋鸟群', 'The flock over the bot’s page')}</h4><p>${tt('一小群鸟在台面上方飞：没事的时候慢而散，会话干活越多飞得越紧；bot 查记录时一只只落到正在查的那一步上。只是看的，不占点击；系统设了「减少动态效果」时本来就不画。', 'A small flock flies over the desk: slow and loose while nothing goes on, closer the more sessions are at work; while the bot looks through the record, birds come down to the step that is looking. It is only to look at and takes no click; it is not drawn at all when the system asks for less motion.')}</p></div>
      <div class="seg">${[[true, tt('开', 'On')], [false, tt('关', 'Off')]].map(([k, l]) => `<button type="button" data-dk-flock="${k ? 1 : 0}" class="${store.get('deck.flock', true) === k ? 'on' : ''}">${l}</button>`).join('')}</div></div>`}`);
};

document.addEventListener('click', e => {
  const q = s => e.target.closest(s);
  let el;
  if ((el = q('[data-dk-look]'))) { store.set('deck.look', el.dataset.dkLook); applyLook(); document.querySelectorAll('.dk-look-opt').forEach(x => x.remove()); return drawSettings(); }
  if ((el = q('[data-dk-first]'))) { store.set('deck.first', el.dataset.dkFirst); document.querySelectorAll('.dk-look-opt').forEach(x => x.remove()); return drawSettings(); }
  if ((el = q('[data-dk-judge]'))) { store.set('deck.judge', el.dataset.dkJudge === '1'); document.querySelectorAll('.dk-look-opt').forEach(x => x.remove()); return drawSettings(); }
  if ((el = q('[data-dk-flock]'))) { store.set('deck.flock', el.dataset.dkFlock === '1'); for (const [c, g] of [[$('#dkFlock'), FL.cx], [$('#dkFlockTop'), FL.tx]]) if (c) { c.hidden = !dkFlockOn(); if (g && FL.w) g.clearRect(0, 0, FL.w, FL.h); } dkFlockStart(); document.querySelectorAll('.dk-look-opt').forEach(x => x.remove()); return drawSettings(); }
  if (!dkOn()) return;
  if (q('[data-dk-find]')) return $('#searchBtn').click();
  if ((el = q('[data-dk-next]'))) return void dkNextDo(el);
  if (q('[data-dk-monall]')) { DK.monAll = !DK.monAll; return render(); }
  if (DK.monAll && !q('.dk-monx')) { DK.monAll = false; render(); }
  if ((el = q('[data-dk-nextopen]'))) { DK.nextOpen.add(el.dataset.dkNextopen); return render(); }
  if ((el = q('[data-dk-web]'))) { const url = el.dataset.dkWeb, art = el.closest('.dk-sc'); if (dkSurfOn() && dkKey('web:' + url)) return dkPush('web:' + url, art ? art.dataset.card : '', el.getBoundingClientRect()); if (/^https?:\/\//i.test(url)) window.open(url, '_blank', 'noopener'); return; }
  if ((el = q('[data-dk-relay], [data-dk-relayoff]'))) return void dkRelay(el.dataset.dkRelay || el.dataset.dkRelayoff, !!el.dataset.dkRelay);  // (the person's own word: passed on, or no longer, and so it stays in this browser)
  if ((el = q('[data-dk-askgo]'))) {  // (the person's word for an address of no matter: its card is the page's card from now on, where it lies)
    const url = el.dataset.dkAskgo, from = 'ask:' + url, to = 'web:' + url;
    if (!dkKey(to)) return;
    if (dkSurfHas(to)) dkShut(from); else for (const p of DK.surf.piles) if (p.includes(from)) p[p.indexOf(from)] = to;
    DK.surf.pins = DK.surf.pins.map(k => (k === from ? to : k)); delete DK.askFrom[url]; dkSurfKeep();
    return dkPush(to);
  }
  if ((el = q('[data-dk-ptake]'))) {  // (a place found for a matter's product, picked: kept among its pages, and opened)
    const id = el.dataset.id, st = dkProdState(id);
    el.disabled = true;
    return void dkAct({ do: 'product_take', id, url: el.dataset.dkPtake }).then(j => { if (j.ok) { st.found = null; if (j.page) dkProdPick(st, j.page); } else { el.disabled = false; dkProdFind(id, true); } dkLoadProd(id, true); });
  }
  if ((el = q('[data-dk-pgok]'))) { const id = el.dataset.id; return void dkAct({ do: 'product_ok', id, name: el.dataset.dkPgok }, true).then(() => dkLoadProd(id, true)); }  // (… and for a page of a matter: the deck keeps it)
  if ((el = q('[data-dk-pg]'))) { const c = dkProdState(el.dataset.id); dkProdPick(c, el.dataset.dkPg); c.mark = false; c.draft = null; return render(); }
  if (q('[data-dk-pgadd]') && route.name === 'product') { const c = dkProdState(route.id); c.adding = !c.adding; render(); const f = $(c.adding ? '#dkPName' : '#dkPUrl'); if (f) f.focus(); return; }
  if ((el = q('[data-dk-webre]'))) { const f = el.closest('.dk-cprod') && el.closest('.dk-cprod').querySelector('iframe'); if (f) f.src = f.getAttribute('src'); return void dkWebProbe(el.dataset.dkWebre, true); }
  if ((el = q('[data-dk-bot]'))) { DK.botOpen = el.getAttribute('aria-expanded') === 'true' ? '-' : el.dataset.dkBot; return render(); }
  if (dkSurfOn()) {
    if ((el = q('[data-dk-shut]'))) return dkShut(el.dataset.dkShut);
    if ((el = q('[data-dk-pin]'))) { const k = el.dataset.dkPin, at = DK.surf.pins.indexOf(k); if (at >= 0) DK.surf.pins.splice(at, 1); else DK.surf.pins.push(k); DK.touch[k] = Date.now(); dkSurfKeep(); return render(); }
    if ((el = q('[data-dk-alone]'))) return dkMove(el.dataset.dkAlone, 'new');
    if ((el = q('[data-dk-front]'))) return dkPush(el.dataset.dkFront);
    if ((el = q('[data-dk-pmore]'))) { const k = el.dataset.dkPmore; if (DK.surfMore.has(k)) DK.surfMore.delete(k); else DK.surfMore.add(k); return render(); }
    if ((el = q('[data-dk-card]'))) { const k = el.dataset.dkCard === 'board' ? dkCardKey('#/board') : el.dataset.dkCard; if (k) dkPush(k, '', el.getBoundingClientRect()); else toast(tt('还没有事，所以还没有看板', 'No matters yet, so no board yet'), false); return; }
    // (a link on the desk to something that is a card there: the card is put on the desk, to the right of the one it was
    // pulled from. A link to the card's own page, one marked as leaving, or one opened with a key held, goes there)
    if ((el = q('#dkSurf a[href]')) && !el.hasAttribute('data-dk-full') && !el.target && !e.metaKey && !e.ctrlKey && !e.shiftKey && !e.altKey) {
      let key = dkCardKey(el.getAttribute('href'));
      const art = el.closest('.dk-sc');
      if (key.startsWith('a:') && ((DK.d || {}).today || []).some(w => (w.ask || w.work) === key.slice(2))) { DK.botOpen = key.slice(2); key = 'bot'; if (art && art.dataset.card === 'bot') { e.preventDefault(); return render(); } }
      if (key && !(art && art.dataset.card === key)) { e.preventDefault(); return dkPush(key, art ? art.dataset.card : '', el.getBoundingClientRect()); }
    }
  }
  if (route.name === 'product') {
    const id = route.id, c = dkProdState(id);
    if (q('[data-dk-pmark]')) { c.mark = !c.mark; c.draft = null; return render(); }
    if (q('#dkPins.on')) { c.draft = dkPinAt(e, $('#dkPView')); c.mark = false; return render(); }  // (a spot of what is in view: the remark is written beside)
    if (q('[data-dk-nodraft]')) { c.draft = null; return render(); }
    if ((el = q('[data-dk-nsend]'))) return void dkNoteSend(id, el.dataset.dkNsend, el.dataset.how);
    if ((el = q('[data-dk-ndrop]'))) return void dkAct({ do: 'note_set', id, note: el.dataset.dkNdrop, state: 'dropped' }, true).then(() => dkLoadProd(id, true));
  }
  if (route.name === 'team' && q('[data-dk-tdraftuse]')) { const c = dkTeamState(route.id); dkTeamRead(c); dkTeamDraftIn(c, true); return void render(); }
  if (route.name === 'team' && (el = q('[data-dk-tdraftdrop]'))) { const id = route.id, c = dkTeamState(id); return void dkAct({ do: 'team_draft_drop', id, draft: el.dataset.dkTdraftdrop }).then(j => { if (j.ok) { c.draft = null; c.form = { ...c.form, draft: '', goal: '', inputs: {}, flow: store.get('deck.teamFlow', {})[id] || '', nOwn: false, sumOf: '' }; delete sig['dk-team']; } dkLoadTeam(id, true); }); }
  if ((el = q('[data-dk-team]')) && (route.name === 'team' || el.dataset.m)) { const id = route.name === 'team' ? route.id : el.dataset.m; return void dkAct({ do: el.dataset.dkTeam, team: el.dataset.id }).then(() => dkLoadTeam(id, true)); }
  if ((el = q('[data-dk-jlog]'))) { const k = el.dataset.dkJlog; DK.jlog.has(k) ? DK.jlog.delete(k) : DK.jlog.add(k); return void render(); }
  if ((el = q('[data-dk-th]'))) {
    const k = el.dataset.dkTh, was = DK.th.has(k), one = route.name === 'desk' && dkWide() && k !== 'today';
    if (one) for (const x of [...DK.th]) if (x !== 'today' && !x.startsWith('a:')) DK.th.delete(x);  // (one thread at a time in the other column)
    if (was) DK.th.delete(k); else { DK.th.add(k); if (k.startsWith('m:')) dkLoadM(k.slice(2), true); }
    return render();
  }
  if ((el = q('[data-dk-pend]'))) return void dkPendDo(el.dataset.dkPend, null, el.dataset.pid);
  if ((el = q('[data-dk-held]'))) {  // (words read earlier and never sent: the strip again, held until the person says)
    if (DK.pend) return;
    e.preventDefault();
    return dkPendSet({ back: wordsReturn(`l:${dkOwn()}`, el.dataset.text), id: el.dataset.dkHeld, text: el.dataset.text, matter: el.dataset.matter, why: el.dataset.why }, false);
  }
  if (q('[data-dk-ansx]')) { DK.ans = null; return dkAnsDraw(); }
  // (a choice an answer offers is the next question: asked of the record as the first was)
  if ((el = q('[data-dk-askmore]'))) {
    if (DK.asking) return;
    const at = location.hash, was = DK.ans;  // (where they were when they asked: the answer is brought there, and not to where they went since)
    const from = (el.closest('.dk-sc') || { dataset: {} }).dataset.card || '';  // (asked from a card on the desk: the answer is put beside it)
    DK.asking = true;
    return void dkAct({ do: 'ask', text: el.dataset.dkAskmore }, true).then(j => {
      DK.asking = false;
      if (!j.ok || !j.ask) return toast(j.msg || tt('没问成', 'It could not be asked'), false);
      if (location.hash !== at || DK.ans !== was) return toast(tt('刚才追问的已经在答了，在「说过的」里能找到', 'The question you asked next is being answered: it is under what you said'));
      if (route.name === 'answer') location.hash = `#/a/${j.ask}`; else if (dkSurfOn()) { DK.botOpen = j.ask; dkLoad(true); dkPush('bot', from === 'bot' ? '' : from); } else dkAnsOpen(j.ask);
    });
  }
  if (q('[data-dk-theme]')) { store.set('deck.theme', document.documentElement.dataset.theme === 'dark' ? 'light' : 'dark'); applyTheme(); return render(); }
  if (q('[data-dk-set]')) return $('#settingsBtn').click();
  if (q('#dkTo')) { DK.menu = !DK.menu; return dkDrawLine(); }
  if ((el = q('[data-dk-to]'))) { dkPickSet(el.dataset.dkTo); DK.menu = false; dkDrawLine(); return $('#dkSay').focus(); }
  if (q('#dkAlso')) {  // (the next of what was begun in this line, round and round)
    const own = dkOwn(), all = dkDrafts(own), next = all[(all.indexOf(dkLineAt()) + 1) % all.length];
    if (next) dkLineSee(own, dkLineOf(next).pick);
    DK.menu = false; dkDrawLine();
    return $('#dkSay').focus();
  }
  if (DK.menu) { DK.menu = false; dkDrawLine(); }
  if ((el = q('[data-dk-rest]'))) { const k = el.dataset.dkRest; if (DK.rest.has(k)) DK.rest.delete(k); else DK.rest.add(k); return render(); }
  if ((el = q('[data-dk-over]'))) return dkOverturn(el.dataset.m, el.dataset.what);  // (the words for it, to the matter it is in, for the person to finish)
  if ((el = q('[data-dk-overm]'))) { const v = dkV(route.id), d = v && dkDecided(v, el.dataset.dkOverm); return d ? dkOverturn(v.id, d.what) : undefined; }
  if ((el = q('[data-dk-node]'))) { dkToggle(el.dataset.dkNode); return render(); }
  if (q('[data-dk-rename]')) {  // (a name that was not taken is what is asked for the next time)
    const id = route.id, at = `n:${id}`, name = (prompt(tt('这件事叫什么', 'What is this matter called'), wordsOf(at) || pjWho(id).title) || '').trim();
    if (!name) return;
    wordsPut(at, name);
    return void dkAct({ do: 'set', id, title: name }).then(j => { if (j.ok && wordsOf(at) === name) wordsPut(at, ''); });
  }
  if ((el = q('[data-dk-hide]'))) return void dkAct({ do: 'set', id: route.id, hidden: el.dataset.dkHide === '1' });
  if ((el = q('[data-dk-unmerge]'))) return void dkAct({ do: 'set', id: el.dataset.dkUnmerge, into: '', from: route.id });  // (out of this one: one that went to another meanwhile stays there)
  if ((el = q('[data-dk-move]'))) { DK.move = el.dataset.dkMove; return render(); }
  if ((el = q('[data-dk-idea]'))) return void dkAct({ do: 'idea_set', idea: el.dataset.dkIdea, state: el.dataset.to }).then(() => { if (route.name === 'sync' && dkSyncShown()) dkLoadSync(dkSyncShown(), true); });
  if ((el = q('[data-dk-fold]')) && route.name === 'sync') { const c = DK.sync[dkSyncShown()]; if (c) { c.open = c.open || new Set(); if (c.open.has(el.dataset.dkFold)) c.open.delete(el.dataset.dkFold); else c.open.add(el.dataset.dkFold); } return render(); }
  if ((el = q('[data-dk-ans]')) && route.name === 'sync') { dkSyncAnswer(DK.sync[dkSyncShown()], el.dataset.dkAns, el.dataset.o); return render(); }
  if (q('[data-dk-check]') && route.name === 'sync') return void dkSyncCheck(DK.sync[dkSyncShown()], dkSyncShown());
  // (gone through up to what this page was shown, not up to the click: what came in between is for the next time)
  if (q('[data-dk-synced]') && route.name === 'sync') { const id = dkSyncShown(), c = DK.sync[id]; if (!c || !c.v) return; return void dkAct({ do: 'synced', id, at: c.v.now }, true).then(j => { if (j.ok) { delete DK.sync[id]; DK.aligned.add(id); DK.align = ''; toast(tt('对齐完了，下次从这里算起', 'Aligned: the next time begins from here')); if (route.id) location.hash = '#/align'; else render(); } }); }
  if ((el = q('[data-dk-ideato]')) && route.name === 'sync') { const id = dkSyncShown(); if (!id) return; return void dkAct({ do: 'idea_set', idea: el.dataset.dkIdeato, matter: id }).then(() => dkLoadSync(id, true)); }
  if ((el = q('[data-dk-task]')) && route.name === 'sync') return void api('task', { do: 'set', id: el.dataset.dkTask, status: el.dataset.to }).then(j => { if (j.msg) toast(j.msg, j.ok); dkStale(); if (dkSyncShown()) dkLoadSync(dkSyncShown(), true); });
  if ((el = q('[data-dk-memshow]'))) { DK.memShow = el.dataset.dkMemshow; return render(); }
  if ((el = q('[data-dk-memby]'))) { DK.memBy = el.dataset.dkMemby; return render(); }
  if ((el = q('[data-dk-rule]'))) {
    // (done at once, and said: it can be put back with the same switch, so nothing is asked first)
    const on = el.dataset.on === '1';
    if (DK.memRule) return;  // (one at a time, and the switches rest until the list is read again)
    DK.memRule = el.dataset.dkRule; render();
    return void dkAct({ do: 'rule', rule: el.dataset.dkRule, on }, true).then(j => { DK.memRule = null; if (!j.ok) toast(j.msg || tt('没改成', 'It was not changed'), false); if (j.ok) toast(on ? tt('放回来了：agent 又能读到它', 'Back: agents read it again') : tt('放到一边了：文件改了名，目录里那一行拿掉了，agent 不再读到它。同一个开关可以放回来', 'Put aside: its file is renamed and its line is out of the index, so agents no longer read it. The same switch puts it back')); dkLoadMem(true); });
  }
  if ((el = q('[data-dk-forget]'))) return void dkAct({ do: 'forget', judged: el.dataset.dkForget }).then(() => dkLoadMem(true));
  // (a workflow pulled open, a step's skill pulled open, a file's path copied)
  if ((el = q('[data-dk-wf]'))) { const k = el.dataset.dkWf; if (DK.wfOpen.has(k)) DK.wfOpen.delete(k); else DK.wfOpen.add(k); return render(); }
  if ((el = q('[data-dk-wfsk]'))) { const k = 's|' + el.dataset.dkWfsk; if (DK.wfOpen.has(k)) DK.wfOpen.delete(k); else DK.wfOpen.add(k); return render(); }
  if ((el = q('[data-dk-wfcopy]'))) { const p = el.dataset.dkWfcopy; if (!dkClean(p)) return toast(tt('这个路径里有看不见的字符或换行，不复制', 'This path holds a line break or a character that shows nothing: it is not copied'), false); return void toClipboard(p).then(ok => toast(ok ? tt('路径复制好了', 'The path is copied') : tt('浏览器不让复制', 'The browser would not copy'), ok)); }
  // (a learned note: pulled open, its folded ones shown, set aside, put back, let go, rewritten in place)
  if ((el = q('[data-dk-nopen]'))) { const id = el.dataset.dkNopen; if (DK.nOpen.has(id)) DK.nOpen.delete(id); else DK.nOpen.add(id); return render(); }
  if ((el = q('[data-dk-nfold]'))) { const id = el.dataset.dkNfold; if (DK.nFold.has(id)) DK.nFold.delete(id); else DK.nFold.add(id); return render(); }
  if ((el = q('[data-dk-nedit]'))) { const n = dkNoteOf(el.dataset.dkNedit); if (!n || DK.nBusy) return; DK.nEdit = n.id; DK.nDraft = n.text; return render(); }
  if (q('[data-dk-ncancel]')) { DK.nEdit = null; DK.nDraft = ''; dkLoadLearned(true); return render(); }
  if ((el = q('[data-dk-nsave]'))) { const ed = $('#dkNEdit'); return void dkNoteDo({ do: 'rewrite', id: el.dataset.dkNsave, text: ed ? ed.value : DK.nDraft }); }
  if ((el = q('[data-dk-nact]'))) return void dkNoteDo({ do: el.dataset.dkNact, id: el.dataset.id });
  if (q('[data-dk-days]')) { DK.saidDays += 7; DK.saidAt = 0; return dkLoadSaid(true); }
  if ((el = q('[data-dk-fate]'))) { DK.saidFate = el.dataset.dkFate; return render(); }
});
document.addEventListener('change', e => { const el = e.target.closest('[data-dk-pendto]'); if (el && el.value) dkPendDo('now', el.value, el.dataset.pid); });
// (a hand on the strip holds the words back, the pointer and the keyboard each for itself: they go a moment after both let go)
for (const [ev, key, on] of [['pointerover', 'over', true], ['pointerout', 'over', false], ['focusin', 'focus', true], ['focusout', 'focus', false]]) document.addEventListener(ev, e => {
  const p = DK.pend, el = $('#dkPend');
  if (!p || !el || !el.contains(e.target) || (!on && e.relatedTarget && el.contains(e.relatedTarget))) return;
  p[key] = on;
  if (!p.over && !p.focus) p.until = Date.now() + 3000;
  dkPendDraw();
});
document.addEventListener('change', e => {
  const el = e.target.closest('[data-dk-moveto]');
  if (!el || !dkOn()) return;
  const key = el.dataset.dkMoveto;
  DK.move = null;
  if (key.startsWith('i-')) return void dkAct({ do: 'idea_set', idea: key, matter: el.value });
  const [kept, seg, n] = key.split('.');
  dkAct({ do: 'move', kept, seg: Number(seg), n: Number(n), to: el.value });
});
document.addEventListener('submit', e => { if (e.target.id === 'dkLine') { e.preventDefault(); dkSend(); } });
// (a card taken by its head or its tab and put on another pile, or on the place for a pile of its own)
document.addEventListener('dragstart', e => {
  const el = e.target.closest && e.target.closest('[data-dk-drag]');
  if (!el || !dkSurfOn()) return;
  DK.drag = el.dataset.dkDrag;
  e.dataTransfer.effectAllowed = 'move';
  e.dataTransfer.setData('text/plain', DK.drag);
  requestAnimationFrame(() => { const s = $('#dkSurf'); if (s && DK.drag) s.classList.add('moving'); });
});
document.addEventListener('dragover', e => {
  const el = DK.drag && e.target.closest && e.target.closest('#dkSurf .dk-pile');
  if (!el) return;
  e.preventDefault();
  e.dataTransfer.dropEffect = 'move';
  for (const p of document.querySelectorAll('#dkSurf .dk-pile.over')) if (p !== el) p.classList.remove('over');
  el.classList.add('over');
});
document.addEventListener('drop', e => {
  const el = DK.drag && e.target.closest && e.target.closest('#dkSurf .dk-pile');
  if (!el) return;
  e.preventDefault();
  const key = DK.drag, to = el.dataset.pile === 'new' ? 'new' : Number(el.dataset.pile);
  dkDragOff();  // (here, not only when the dragging ends: the tab that was taken is drawn anew by the move, and what ends on an element that is gone is not heard)
  if (to !== 'new' && DK.surf.piles[to] && DK.surf.piles[to].includes(key)) return dkPush(key);  // (onto its own pile: on top of it)
  dkMove(key, to);
});
function dkDragOff() { DK.drag = ''; const s = $('#dkSurf'); if (s) s.classList.remove('moving'); for (const p of document.querySelectorAll('#dkSurf .dk-pile.over')) p.classList.remove('over'); }
document.addEventListener('dragend', dkDragOff);
document.addEventListener('keydown', e => {
  if (!dkOn()) return;
  if (e.key === 'Escape' && DK.menu) { DK.menu = false; dkDrawLine(); }
  else if (e.key === 'Escape' && DK.pend && $('#dkPend')) { e.preventDefault(); e.stopPropagation(); dkPendDo('back', null, DK.pend.id); }
  else if (e.key === 'Escape' && DK.ans && $('#dkAns')) { DK.ans = null; dkAnsDraw(); }
  // (Enter with nothing in focus goes to the line: it is the one place to speak. A link or a button in focus keeps its Enter)
  const a = document.activeElement, nowhere = !a || a === document.body;
  if (nowhere && e.key === 'Enter' && !e.isComposing && e.keyCode !== 229 && $('#dkSay') && $('#settings').hidden && $('#palette').hidden) { e.preventDefault(); $('#dkSay').focus(); }
}, true);
// (B, with nothing being typed and nothing open over the page: across to the other side)
document.addEventListener('keydown', e => {
  if (phone() || e.metaKey || e.ctrlKey || e.altKey || e.isComposing || e.key.toLowerCase() !== 'b') return;
  const a = document.activeElement;
  if ((a && (/^(INPUT|TEXTAREA|SELECT)$/.test(a.tagName) || a.isContentEditable)) || ['#palette', '#settings', '#newSess', '#taskPanel', '#phoneMenu'].some(id => $(id) && !$(id).hidden)) return;
  e.preventDefault();
  location.hash = dkOn() && !pjOn() ? dkInside() : '#/desk';
});
document.addEventListener('visibilitychange', () => { if (!document.hidden && dkOn()) { dkLoad(true); render(); } });
// (opened with no page named: the desk, unless the person would rather begin inside)
if ((location.hash === '' || location.hash === '#') && store.get('deck.first', 'desk') === 'desk') location.replace('#/desk');
else { for (const k in sig) delete sig[k]; route = parseRoute(); build(); render(); }  // (the deck may have answered before this script was read: what was drawn then went with the frame)
setInterval(() => { if (dkOn() && !document.hidden && S) render(); }, 4000);

// (the team's form: sent by its button or Enter in a one-line field; what is typed is kept as it is typed)
document.addEventListener('submit', e => {
  if (e.target.id === 'dkTeamForm') { e.preventDefault(); dkTeamSend(route.id); }
  if (e.target.id === 'dkNoteF') { e.preventDefault(); dkNoteKeep(route.id); }
  if (e.target.id === 'dkPUrlF') {  // (the page in view given another address or name, or taken away (no address); or one more page added)
    e.preventDefault();
    const id = route.id, c = dkProdState(id), name = $('#dkPName') ? $('#dkPName').value.trim() : (c.v && c.v.page) || '', had = !c.adding && c.v && (c.v.pages || []).length > 0;
    dkAct({ do: 'product', id, url: $('#dkPUrl').value.trim(), name, ...(had ? { was: c.v.page } : {}) }).then(j => { if (j.ok) { for (const x of e.target.elements) x.blur(); delete c.v.last; dkProdPick(c, name); } dkLoadProd(id, true); });
  }
  if (e.target.matches && e.target.matches('[data-dk-purl]')) {
    e.preventDefault();
    const id = e.target.dataset.dkPurl, at = e.target.elements.url;
    dkAct({ do: 'product', id, url: at.value.trim() }).then(j => { if (j.ok) at.blur(); dkLoadProd(id, true); });  // (kept: the keyboard is let off its field, and the page takes its place)
  }
});
document.addEventListener('input', e => { if (route.name === 'team' && e.target.closest && e.target.closest('#dkTeamForm')) dkTeamRead(dkTeamState(route.id)); });
document.addEventListener('input', e => { if (e.target && e.target.id === 'dkNEdit') DK.nDraft = e.target.value; });
document.addEventListener('change', e => {
  if (route.name === 'team' && e.target.id === 'dkTFlow') dkTeamFlow(route.id);
  if (route.name === 'team' && e.target.id === 'dkTN') dkTeamState(route.id).form.nOwn = true;  // (their own head count: a workflow picked after does not replace it)
});
