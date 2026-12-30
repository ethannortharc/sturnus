// Sturnus — the page's frame since sessions last (the deck's kept.py): loaded after app.js, whose pages it keeps.
// One sidebar: a new session, search, the places (what needs you, tasks, discussions, …), then the sessions — the
// person's own, running or stopped — by workspace, or as one list. Beside it: the new-session page, which is also the
// first page (#/); a session (#/k/<id>): its conversations one after another with a line where its terminal changed,
// words for it, and what it is and has run in on the right; a workspace (#/w/<id>): its sessions, tasks, discussions
// and folders; every session, the archived too (#/all). A phone keeps the pages app.js draws for it.
'use strict';
const OLD = { parseRoute, build, render, drawRail, drawSide, palPlaces, palItems, drawSettings };
const KV = { view: store.get('deck.kView', 'space'), open: new Set(store.get('deck.kOpen', [])), places: false, info: store.get('deck.kInfo', true),
  full: {}, all: null, allAt: 0, chatAt: 0, menu: false, rename: false, go: '', blind: !S, spTab: {}, allShow: 'open', allQ: '', hits: [], hitsQ: '', hitsT: 0, seen: {}, pane: 'info', diff: { id: '', at: 0, data: null, files: {} } };
KV.shut = new Set(store.get('deck.kShut', []));  // (the workspaces folded shut in the sidebar: each shows its name and its counts only)
KV.mshut = new Set(store.get('deck.kMShut', []));  // (the projects folded shut inside a workspace's list: 'workspace|matter')
KV.mopen = new Set(store.get('deck.kMOpen', []));  // (those opened although nothing in them stirred for days)
KV.mold = new Set();  // (those whose older sessions are brought out)
const KNEED = ['waiting'];  // (stopped at a prompt: the one standing that waits on the person)
// (how the sidebar's sessions are grouped, and how they are ordered inside a group: each the person's choice, kept in this browser)
const KGROUP = { space: ['工作区', 'Workspace'], state: ['状态', 'Status'], kind: ['Agent', 'Agent'], day: ['时间', 'Date'], flat: ['不分组', 'No groups'] };
const KSORT = { state: ['等你的在前', 'Needs you first'], at: ['最近活动', 'Last active'], made: ['创建时间', 'Created'], name: ['名字', 'Name'] };
if (!KGROUP[KV.view]) KV.view = 'space';
KV.sort = store.get('deck.kSort', 'state');
if (!KSORT[KV.sort]) KV.sort = 'state';
KV.arr = false;  // (the menu of those two, open)
// (what the keyboard was in when the page was read anew, a name being written, or on a phone the first words of a session,
// stands in a row or in a form that is only there when it is asked for)
WORDS_OPEN.n = key => { const id = key.slice(2); if (id !== route.kept && id !== route.key) return; KV.rename = id; delete sig.khead; delete sig.sphead; };
WORDS_OPEN.r = key => { const s = S.sessions.find(x => x.id === key.slice(2)); if (s) { KV.nameEd = s.kept; delete sig.kinfo; } };
WORDS_OPEN.k = key => { const id = key.slice(2); if (!phone() || id.includes('|')) return; if (/^m-/.test(id)) kNewPhone(id); else if (id) newAt(id); else openNew(''); };
// (the box of the new session's form: `words`, begun for what the form stands at, and `of`, whose they are, a plugin's own
// mark that comes back to it with the session started from them: emptied, they are nobody's)
const knKey = () => `k:${KN.on || KN.at || ''}`;
Object.defineProperties(KV, {
  words: { get: () => wordsOf(knKey()), set: text => wordsPut(knKey(), text || '') },
  of: { get: () => (WORDS.get(knKey()) || {}).of || null, set: of => { if (of || WORDS.has(knKey())) WORDS.set(knKey(), { text: '', back: [], ...WORDS.get(knKey()), of }); } },
});
KV.resuming = new Set();  // (the sessions being gone on with now)
// (what the person sent from a session's page and its conversation does not show yet: shown at once, under the conversation)
Object.assign(KV, { sent: {}, sentN: 0, chatFast: 0, take: '' });
const KSENT = { sending: ['发送中……', 'Sending…'], type: ['已送到它的终端', 'In its terminal'], wait: ['已送到它的终端，它做完手上这一步就读', 'In its terminal: read once it is through with the step in hand'],
  mail: ['已放进它的信箱，它下一步就会看到', 'In its mailbox: it sees it next'], start: ['终端起来后送到', 'Delivered once its terminal is up'] };
const KN = { kind: store.get('deck.newKind', 'claude'), space: store.get('deck.kSpace', null), dir: '', wt: store.get('deck.kWt', false) };  // (space: null until the person has picked one, or none)
// (the setup command of the folder's repository, as the deck keeps it: asked for when a worktree is, for the folder
// picked. at: the folder asked for; repo: its repository's main checkout, '' when it is in none; text: what the field holds)
KN.su = { at: '', repo: null, show: '', text: '' };
const KI = {
  watch: '<svg viewBox="0 0 20 20"><path d="M2.8 10h3.2l2.1-5 3.6 10 2-5h3.5"/></svg>',
  back: '<svg viewBox="0 0 20 20"><path d="M4.2 6.2A6.6 6.6 0 1 1 3.4 10M4 3.2v3.2h3.2M10 6.6V10l2.4 1.6"/></svg>',
  side: '<svg viewBox="0 0 20 20"><rect x="3.5" y="4.5" width="13" height="11" rx="2"/><path d="M8 4.5v11"/></svg>',
  find: '<svg viewBox="0 0 20 20"><circle cx="8.8" cy="8.8" r="5.6"/><path d="m13 13 4 4"/></svg>',
  bell: '<svg viewBox="0 0 20 20"><path d="M5 8.2a5 5 0 0 1 10 0c0 3.6 1.6 4.8 1.6 4.8H3.4S5 11.8 5 8.2M8.4 15.5a1.7 1.7 0 0 0 3.2 0"/></svg>',
  pin: '<svg viewBox="0 0 20 20"><path d="M7.5 3.5h5l-.8 5 2.5 2.5H5.8l2.5-2.5zM10 11v5.5"/></svg>',
  dots: '<svg viewBox="0 0 20 20"><path d="M5 10h.01M10 10h.01M15 10h.01" stroke-width="2.6"/></svg>',
  copy: '<svg viewBox="0 0 20 20"><rect x="7.5" y="7.5" width="8" height="8" rx="1.6"/><path d="M4.5 12.5V6A1.5 1.5 0 0 1 6 4.5h6.5"/></svg>',
  pen: '<svg viewBox="0 0 20 20"><path d="M4.5 15.5l.7-3.2 7.9-7.9a1.4 1.4 0 0 1 2 0l.5.5a1.4 1.4 0 0 1 0 2l-7.9 7.9zM11.8 5.7l2.5 2.5"/></svg>',
  play: '<svg viewBox="0 0 20 20"><path d="M7.5 5v10l8-5z"/></svg>',
  gear: '<svg viewBox="0 0 20 20"><path d="M8.6 2.8h2.8l.4 2 1.6.9 1.9-.7 1.4 2.4-1.5 1.3v1.8l1.5 1.3-1.4 2.4-1.9-.7-1.6.9-.4 2H8.6l-.4-2-1.6-.9-1.9.7-1.4-2.4 1.5-1.3V9.1L3.3 7.8l1.4-2.4 1.9.7 1.6-.9z"/><circle cx="10" cy="10" r="2.3"/></svg>',
  x: '<svg viewBox="0 0 20 20"><path d="m5.5 5.5 9 9M14.5 5.5l-9 9"/></svg>',
  clock: '<svg viewBox="0 0 20 20"><circle cx="10" cy="10" r="6.5"/><path d="M10 6.5V10l2.5 1.5"/></svg>',
  shut: '<svg viewBox="0 0 20 20"><path d="m6.5 4 3.5 3 3.5-3M6.5 16l3.5-3 3.5 3"/></svg>',
  unshut: '<svg viewBox="0 0 20 20"><path d="m6.5 7.5 3.5-3 3.5 3M6.5 12.5l3.5 3 3.5-3"/></svg>',
};
const KNOT = { on: store.get('deck.kNotify', false), sound: store.get('deck.kSound', false), was: null };
const KWAY = { 'zellij-tab': ['Zellij：工作区那一组里的一个标签', 'Zellij: a tab in the workspace’s group'], 'tmux-window': ['tmux：工作区那一组里的一个窗口', 'tmux: a window in the workspace’s group'],
  'tmux-own': ['tmux：每条会话一个自己的 tmux 会话', 'tmux: a tmux session of its own for each session'] };
const KWHY = { restart: ['机器重启', 'the machine restarted'], closed: ['它的终端被关掉了', 'its terminal was closed'], exited: ['agent 退出了，窗格还在', 'the agent quit, its pane is still there'],
  moved: ['换到了另一个窗格', 'it moved to another pane'], stopped: ['你停了它', 'you stopped it'], ended: ['终端结束了', 'its terminal ended'],
  rested: ['很久没用，Sturnus 关了它的终端', 'unused for long, so Sturnus closed its terminal'] };
// (what a session's page held when it was left — its conversation as read, how far it was scrolled, the steps opened, its
// changes as read — kept in memory for the forty sessions last looked at: coming back shows it at once and reads on from
// there. The words begun in its boxes are kept beside, app.js's WORDS)
KV.pages = new Map();
function kPage(id) {
  let p = KV.pages.get(id);
  if (p) KV.pages.delete(id);
  else p = { hand: null, items: null, sig: '', n: 200, more: false, moreBusy: false, hold: null, top: 0, atEnd: true, aim: null, put: 0, eye: null, html: null, steps: new Set(), tools: new Set(), turns: new Map(), diff: { at: 0, data: null, files: {}, filesAt: 0, open: new Set(), busy: false } };
  KV.pages.set(id, p);
  if (KV.pages.size > 40) for (const [x, y] of KV.pages) if (y !== p && !y.hand) { KV.pages.delete(x); break; }  // (the one longest not opened, but none with a handover being written)
  return p;
}

// ---------- what the record holds, as the page reads it ----------
const kSpace = id => (S.spaces || []).find(w => w.id === id) || null;
const kOf = id => (S.kept || []).find(k => k.id === id) || (KV.full[id] || {}).kept || (KV.all || []).find(k => k.id === id) || null;
const kLive = k => (k && k.live && S.sessions.find(s => s.id === k.live)) || null;
const kTitle = k => { const s = kLive(k); return k.title || (s && !s.starting ? s.title : '') || k.name || (s && s.name) || tt('还没有名字', 'Not named yet'); };
const kStand = k => { const s = kLive(k); return s ? standing(s) : ['stopped', tt('已停止', 'Stopped')]; };
const kHref = k => `#/k/${encodeURIComponent(k.id)}`;
// (a session another session asked the deck for: which one, in a few words. `how`: `own`, the work was handed over to it;
// `pass`, it was passed on from another project; else it answers the one that asked)
const kBy = k => { const { name: n, how } = k.by || {}; return !n ? '' : how === 'own' ? tt(`会话 ${n} 交过来的`, `Handed over by session ${n}`) : how === 'pass' ? tt(`会话 ${n} 转过来的`, `Passed on by session ${n}`) : tt(`由会话 ${n} 启动`, `Started by session ${n}`); };
const KBYHOW = { own: ['（它把这件事交给了这条会话，由这条会话自己往下做）', ' (it handed the work over: it is this session’s own now)'], pass: ['（这件事属于这个项目，它转过来的）', ' (this is this project’s work, so it passed it on)'], answer: ['（这条会话做完要回答它）', ' (this session answers it when it is done)'] };
// (a session started to go on from another one: said on its row and its page)
const kAfter = k => k.after && k.after.kept ? tt(`接着「${k.after.title || '…'}」做`, `Goes on from “${k.after.title || '…'}”`) : '';
// (which matters of a list get a line of their own: those two or more of its sessions are on. Matter id -> its rows)
function kLined(all) {
  const of = new Map();
  for (const k of all) if (k.matter) { if (!of.has(k.matter.id)) of.set(k.matter.id, []); of.get(k.matter.id).push(k); }
  for (const [id, rows] of of) if (rows.length < 2) of.delete(id);
  return of;
}
// (The sessions of one project stand together. ROWS, those of the list ALL that are in sight, in the list's order:
// those whose work is on the same matter are brought to the place of the first of them, as one part with the matter
// and with all the list's sessions that are on it (`all`). Only where two or more of the list are on it: a session
// alone on its project stays a part of its own, as one of no project does.)
function kTogether(rows, all = rows) {
  const of = kLined(all), at = new Map(), out = [];
  for (const k of rows) {
    const id = k.matter && of.has(k.matter.id) ? k.matter.id : '';
    if (!id) { out.push({ m: null, rows: [k] }); continue; }
    if (!at.has(id)) { at.set(id, out.length); out.push({ m: k.matter, rows: [], all: of.get(id) }); }
    out[at.get(id)].rows.push(k);
  }
  return out;
}
// (the projects the sessions listed are on, for placing one: those of the workspace SPACE first, then by name)
function kProjects(space) {
  const seen = new Map();
  for (const k of S.kept || []) if (k.matter && !k.archived) { const m = seen.get(k.matter.id) || { ...k.matter, here: false }; m.here = m.here || k.space === space; seen.set(m.id, m); }
  return [...seen.values()].sort((a, b) => (b.here - a.here) || String(a.title).localeCompare(String(b.title), LANG === 'zh' ? 'zh-Hans-CN' : 'en', { numeric: true, sensitivity: 'base' })).slice(0, 40);
}
// (done, with a way back for a few seconds: the person's word is carried out at once, and taken back as easily)
function kUndo(text, back) {
  const el = document.createElement('div');
  el.className = 'toast ask';
  el.innerHTML = `<i>✓</i><span>${esc(text)}</span><button type="button" class="btn">${tt('撤销', 'Undo')}</button>`;
  const gone = () => { el.style.transition = 'opacity .3s'; el.style.opacity = 0; setTimeout(() => el.remove(), 300); };
  el.querySelector('button').addEventListener('click', () => { el.remove(); back(); });
  $('#toasts').appendChild(el);
  setTimeout(gone, 7000);
}
// (the person says which project a whole session belongs to; '' gives it back to what its work says)
async function kPlace(k, to, named = '') {
  k = kOf(k.id) || k;  // (as it stands now: an undo undone puts it back where the undo took it from)
  // (the project's name: as given by the undo, which may put the session back on a project no other listed is on)
  const was = k.matter, name = to ? (named || (kProjects(k.space).find(m => m.id === to) || {}).title || tt('这个项目', 'that project')) : '';
  const j = await api('kept', { id: k.id, do: 'place', to }).catch(e => ({ ok: false, msg: e.message }));
  await load();
  if (!j.ok) { toast(j.msg || tt('没改成', 'Not changed'), false); return; }
  kUndo(to ? tt(`已归到 ${name}`, `Now under ${name}`) : tt('已交回自动判断', 'Back to what its work says'), () => kPlace(k, was && was.put ? was.id : '', was && was.put ? was.title : ''));
}
// (the sessions whose last turn's words the person has not read: the latest first. Read when their page is in front of
// the person, or at their word; the deck keeps it, so it is the same in every browser and on the phone)
const kUnseen = () => (S.kept || []).filter(k => k.unseen && !k.archived).sort((a, b) => (b.replied || 0) - (a.replied || 0));
function kSeen(k) {
  if (!k || !k.unseen || document.visibilityState !== 'visible' || KV.seen[k.id] === k.replied) return;
  KV.seen[k.id] = k.replied;  // (once for a reply: the list is told by the next state)
  api('kept', { id: k.id, do: 'seen' }).then(load).catch(() => { delete KV.seen[k.id]; });
}
const kAt = k => { const s = kLive(k); return (s && !s.unknown && (s.at || s.since)) || k.at || k.made || 0; };  // (when a session last did something; of a window nothing is known of, when it was opened: its own time is always now)
// (Where a session belongs in a list: at a prompt, 0; at work, 1; at rest, 2. Those at work stand above those at rest, in
// the order they were begun in, which never changes: what one of them does moves no other. At rest, the latest first, so
// that one whose turn ends goes just below those still at work. It keeps its place for half a minute from when it was last
// seen at work, however it ended: a turn that follows at once, on mail or on words that waited, moves nothing.)
const KREST = 30, KQUIET = 2 * 3600, KOLD = 3 * 86400;
const kBusy = new Map();  // (each session seen at work: when last)
const kStirred = k => Math.max(kAt(k), kBusy.get(k.id) || 0);
const kRested = k => Date.now() / 1000 - kStirred(k);  // (seconds since it last did something)
const kBand = k => {
  const st = kStand(k)[0], now = Date.now() / 1000;
  if (KNEED.includes(st) || st === 'working') { kBusy.set(k.id, now); return st === 'working' ? 1 : 0; }
  return now - (kBusy.get(k.id) || 0) < KREST ? 1 : 2;
};
const kNear = k => kBand(k) < 2 || kRested(k) < KQUIET;  // (something goes on in it, or did a short while ago: what a workspace's place goes by)
const kHeld = (a, b, x, y) => x - y || (x < 2 ? (a.made || 0) - (b.made || 0) : kStirred(b) - kStirred(a)) || (a.id < b.id ? -1 : a.id > b.id ? 1 : 0);
const kOrder = (a, b) => kHeld(a, b, kBand(a), kBand(b));
const kSorter = () => (KV.sort === 'at' ? (a, b) => kHeld(a, b, Math.max(1, kBand(a)), Math.max(1, kBand(b))) : KV.sort === 'made' ? (a, b) => (b.made || 0) - (a.made || 0)
  : KV.sort === 'name' ? (a, b) => kTitle(a).localeCompare(kTitle(b), LANG === 'zh' ? 'zh-Hans-CN' : 'en', { numeric: true, sensitivity: 'base' }) : kOrder);
// (at rest for days: in a project's part of the list, put behind one line. A project all of whose sessions are so is
// folded, until the person opens it)
const kOld = k => kBand(k) === 2 && kRested(k) > KOLD;
const kMShut = (id, all) => KV.mshut.has(id) || (all.every(kOld) && !KV.mopen.has(id));
const kTucked = (k, all) => kOld(k) && k.id !== route.kept && !all.every(kOld);
// (the session that did something last, of those on the same project in the same workspace as K: what a + goes on from)
const kNewest = k => (S.kept || []).filter(x => !x.archived && x.space === k.space && x.matter && k.matter && x.matter.id === k.matter.id).sort((a, b) => kAt(b) - kAt(a))[0] || k;
const kDay = ts => { const d = new Date(ts * 1000); return tt(`${d.getMonth() + 1}月${d.getDate()}日 `, `${d.getMonth() + 1}/${d.getDate()} `) + d.toLocaleTimeString(LANG === 'en' ? 'en-GB' : 'zh-CN', { hour: '2-digit', minute: '2-digit' }); };
const kWhere = t => (t.mux ? `${t.mux} ${t.grp.replace(/^tmux:/, '')}${tt(`，窗格 ${t.pane}`, `, pane ${t.pane}`)}` : (t.origin ? originT(t.origin) : tt('不在 Zellij 或 tmux 里', 'not in Zellij or tmux')));
const kMux = t => (t.mux === 'tmux' ? 'tmux' : t.mux === 'zellij' ? 'Zellij' : tt('别处', 'elsewhere'));
// (the keys under which a workspace's tasks and channels are kept: its own, and those of the projects in its folders)
const kHasSpace = key => !!kSpace(key) || !wsOf(key);  // (its page: the workspace's, or the one that says there is none. A folder of the settings that is no workspace has a page of its own yet)
const kInside = (sp, p) => !!p && sp.places.some(x => p === x.path || p.startsWith(x.path.replace(/\/$/, '') + '/'));
const kDepth = (sp, p) => Math.max(0, ...sp.places.filter(x => p && `${p}/`.startsWith(x.path.replace(/\/$/, '') + '/')).map(x => x.path.length));  // (how far down the nearest of its folders above P is: 0 where none is)
const kScopes = sp => new Set([sp.id, ...Object.values(S.projects || {}).filter(p => kInside(sp, p.path)).flatMap(p => [p.key, ...(p.was || [])]), ...(S.workspaces || []).filter(w => kInside(sp, w.path)).map(w => w.key)]);

async function kFull(id, k) {  // (a session with its conversations and terminals: read again when it has more of them, or now and then)
  const f = KV.full[id], sigf = k ? [k.nsegs, k.nterms, k.live, k.archived].join() : '';
  if (f && (f.busy || (f.sig === sigf && Date.now() - f.at < 20000))) return;
  KV.full[id] = { ...(f || {}), busy: true };
  try {
    const j = await (await fetch('/api/kept?id=' + encodeURIComponent(id), { cache: 'no-store' })).json();
    KV.full[id] = { kept: j.ok ? j.kept : null, missing: !j.ok, at: Date.now(), sig: sigf };
  } catch { KV.full[id] = { ...(f || {}), busy: false, at: Date.now(), sig: sigf }; }
  render();
}
async function kAll(force) {  // (every session, the archived too: for the page that lists them all)
  if (!force && Date.now() - KV.allAt < 8000) return;
  KV.allAt = Date.now();
  try { KV.all = (await (await fetch('/api/kept', { cache: 'no-store' })).json()).kept || []; render(); } catch {}
}
const kDo = async (what, body) => { const j = await api(what, body).catch(e => ({ ok: false, msg: e.message })); if (j.msg) toast(j.msg, j.ok); await load(); return j; };
const kStopLine = s => stopLine(s);  // (app.js's: why its turn ended on an error, and whether it goes on)

// ---------- addresses ----------
// (a phone's page of a session: by the row that runs it; at rest, its conversation)
function kPhone(kid, tab) { const s = S && kLive(kOf(kid)); return s ? { name: 'session', id: s.id, kept: kid, tab: tab || 'overview' } : { name: 'session', id: '', kept: kid, tab: 'chat', rest: true }; }
// (an address by the row that runs it is the session's by the name that lasts from then on: that row may be gone the next moment)
function kLasting(kid) { const m = location.hash.match(/^#\/s\/[^/]+(\/[a-z]+)?$/); if (m) readdress(`#/k/${encodeURIComponent(kid)}${m[1] || ''}`); }
// (a session's report is part of its overview now: an address that says report still leads there)
function kRoute(kid, tab, lid) { return { name: 'session', kept: kid, id: lid || '', tab: tab === 'report' ? 'overview' : tab || 'chat' }; }
window.parseRoute = function () {
  const h = location.hash.replace(/^#/, '');
  KV.blind = !S;  // (read before the first look at the deck: read again once it is there)
  let m;
  // (the reports are one page at any width)
  if ((m = h.match(/^\/review(?:\/(day|week|month|year)(?:\/([0-9W-]{4,10}))?)?$/))) return { name: 'review', span: m[1] || store.get('deck.rvSpan', 'day'), key: m[2] || '' };
  if (h === '/agents') return { name: 'agents' };
  // (the rules agents work by: everywhere, a workspace's, a project's, with the one to be pulled open; #/agents/PROJECT led there before)
  if ((m = h.match(/^\/(?:rules(?:\/([wp])\/([^/]+))?|agents\/([^/]+))(?:\/~([a-z]+))?$/))) return { name: 'rules', of: m[1] ? `${m[1]}:${decodeURIComponent(m[2])}` : m[3] ? `p:${decodeURIComponent(m[3])}` : '', to: m[4] || '' };
  // (a phone: a workspace's page and a session by the name that lasts, as anywhere; one that does not run has its conversation)
  if (phone() && (m = h.match(/^\/k\/([^/]+)(?:\/(chat|overview|report|term|msgs))?$/))) return kPhone(decodeURIComponent(m[1]), m[2]);
  if (phone() && S && (m = h.match(/^\/new\/([^/]+)$/))) return kNewRoute(decodeURIComponent(m[1]));
  if (phone() && !(S && h.startsWith('/w/') && h !== '/w/+' && kHasSpace(decodeURIComponent(h.slice(3).split('/')[0])))) {
    // (by the row that runs it: the session's own page all the same, which is still its page when that row is gone)
    const r = OLD.parseRoute(), s = S && r.name === 'session' && r.tab !== 'sub' && S.sessions.find(x => x.id === r.id);
    if (!s || !s.kept || s.parent_id) return r;
    kLasting(s.kept);
    return { ...r, kept: s.kept };
  }
  if (h === '/need') return { name: 'need' };
  if ((m = h.match(/^\/new\/([^/]+)$/))) return kNewRoute(decodeURIComponent(m[1]));  // (the new-session page, for this project, repository or workspace)
  if (h === '/all') return { name: 'all' };
  if (h === '/plans') return { name: 'plans' };
  if ((m = h.match(/^\/k\/([^/]+)(?:\/(chat|overview|report|term|msgs))?$/))) return kRoute(decodeURIComponent(m[1]), m[2]);
  if ((m = h.match(/^\/w\/([^/]+)(?:\/(sessions|dash|tasks|boards|folders|projects|works))?$/))) {
    const key = decodeURIComponent(m[1]);
    if (key === '+') return { name: 'space', key: '+', tab: 'new' };
    if (S && kHasSpace(key)) return { name: 'space', key, tab: ['tasks', 'boards', 'folders'].includes(m[2]) ? m[2] : 'projects' };
  }
  const r = OLD.parseRoute();
  if (r.name === 'session' && r.tab !== 'sub' && S) {  // (an address by the row that runs it: the session's own page)
    const s = S.sessions.find(x => x.id === r.id);
    if (s && s.kept && !s.parent_id) { kLasting(s.kept); return kRoute(s.kept, /\/(overview|report|chat|term|msgs)$/.test(h) ? r.tab : 'chat', s.id); }
  }
  return r;
};

// ---------- the sidebar ----------
// (the project whose pages are up: marked in the list, on its line or, where it has none, on its session's row)
const kHere = m => !!m && pjOn() && route.id === m.id;
function kRow(k, two, inside) {
  const [st] = kStand(k), s = kLive(k), on = route.kept === k.id, sp = kSpace(k.space);
  const need = KNEED.includes(st), fresh = k.unseen && !on;  // (the one in front of the person is being read)
  const stop = !need && st !== 'working' && kStopLine(s);
  const mv = k.moving && !['up', 'failed'].includes(k.moving.stage);
  const when = need ? tt('等你', 'You') : mv ? tt('换模型', 'Changing') : st === 'working' ? tt('工作中', 'Working') : stop ? (s.stop.kind === 'limit' ? tt('额度用完', 'Limit') : tt('出错停下', 'Error')) : ago(s ? s.at || s.since : k.at);
  const un = s && s.unread || 0;  // (mail from other sessions it has not read yet: it waits for its next step or turn)
  // (its project, said on the row itself wherever no line of the project stands over it: every session shows what it is for)
  const by = kBy(k), aft = kAfter(k), of = plOfKept(k), small = [two ? (sp ? sp.name : tt('未归入工作区', 'In no workspace')) : '', !inside && of ? of.title : '', by].filter(Boolean).join(' · ');
  const pj = of ? tt(`项目 ${of.title}`, `Project ${of.title}`) : '';
  return `<a class="ks-row${on ? ' on' : ''}${small ? ' two' : ''}${fresh ? ' new' : ''}${inside ? ' in' : ''}${!inside && kHere(k.matter) ? ' pj' : ''}" href="${kHref(k)}" title="${esc(kTitle(k))} · ${esc(FULL[k.kind] || k.kind)} · ${esc(kStand(k)[1])}${pj ? ' · ' + esc(pj) : ''}${stop ? ' · ' + esc(stop) : ''}${by ? ' · ' + esc(by) : ''}${aft ? ' · ' + esc(aft) : ''}${fresh ? esc(tt(' · 有新回复，还没看', ' · replied, not read yet')) : ''}">${mark(k.kind, st, 'xs')}
    <span class="t"><span>${esc(kTitle(k))}</span>${small ? `<small>${esc(small)}</small>` : ''}</span>${un ? `<span class="ks-mail" title="${esc(tt(`有 ${un} 条消息它还没读`, `${un} message${un > 1 ? 's' : ''} it has not read yet`))}">${I.mail}${un}</span>` : ''}${fresh ? `<i class="ks-dot" aria-label="${tt('有新回复，还没看', 'Replied, not read yet')}"></i>` : ''}<span class="w${need ? ' need' : st === 'working' ? ' work' : stop ? ' stop' : ''}">${esc(when)}</span></a>`;
}
function kGroup(key, label, lead, rows, plus = '', two = false, together = false) {
  rows = rows.slice().sort(kSorter());
  const shut = KV.shut.has(key), liveN = rows.filter(k => k.live).length, open = KV.open.has(key);
  const need = rows.filter(k => KNEED.includes(kStand(k)[0])).length, fresh = rows.filter(k => k.unseen && k.id !== route.kept).length;
  // (The cut is made on the list's own order, before the sessions of a project are brought together: no session gives
  // way to an older one of another's project. A project folded takes one place, where the first of its sessions
  // stands, so that folding one hides nothing else; so do those of a project that did nothing for days, brought out. Those
  // behind its line of older ones take none: they are where the rest of the project is, and in sight only with it.)
  const lined = together ? kLined(rows) : new Map(), place = [], first = new Map(), of = k => (k.matter && lined.get(k.matter.id)) || null;
  const tucked = k => { const all = of(k); return !!all && kTucked(k, all); };
  const away = rows.map(tucked);
  // (an older one that is being looked at stands where the first of its project does, in sight or not: a guest there)
  const guest = new Set();
  let n = 0;
  rows.forEach((k, i) => {
    if (away[i]) return;
    const all = of(k), m = all && k.matter.id, folded = all && kMShut(`${key}|${m}`, all);
    if (all && first.has(m) && (folded || kOld(k))) { place[i] = first.get(m); if (!folded) guest.add(k); return; }
    if (all && !first.has(m)) first.set(m, n);
    place[i] = n++;
  });
  rows.forEach((k, i) => { if (away[i]) place[i] = first.get(k.matter.id); });
  // (not opened out: the first six as ordered, whatever runs or is being looked at, and all that a click brings out of a project of which something is in sight)
  // (and on a project's pages the first of its rows, so that the list says where one is)
  const front = rows.findIndex((k, i) => !away[i] && kHere(k.matter)), near = rows.filter((k, i) => !away[i] && (place[i] < 6 || k.live || k.id === route.kept || i === front)), by = new Set(near.filter(of).map(k => k.matter.id)), nearOf = new Set(near);
  const few = rows.filter((k, i) => nearOf.has(k) || (of(k) && by.has(k.matter.id) && (away[i] || (of(k).every(kOld) && KV.mopen.has(`${key}|${k.matter.id}`)))));
  const shown = shut ? rows.filter(k => k.id === route.kept) : open ? rows : few;  // (shut: only the one being looked at stays in sight)
  // (how many a click on "N more" brings up: the places none of whose rows is in sight. A folded project is one)
  const fewOf = new Set(few), more = n - new Set(rows.map((k, i) => fewOf.has(k) && !away[i] && !guest.has(k) ? place[i] : -1).filter(x => x >= 0)).size;
  // (in a workspace's list the sessions of one project stand together: the rows in sight, in the order the list has them)
  const parts = together && !shut ? kTogether(shown.filter(k => !tucked(k) || KV.mold.has(`${key}|${k.matter.id}`)), rows) : null;
  const news = !open && rows.some(k => k.unseen && !fewOf.has(k) && k.id !== route.kept);
  const say = shut ? tt(`展开 ${label}`, `Unfold ${label}`) : tt(`折叠 ${label}`, `Fold ${label}`);
  return `<div class="ks-g${shut ? ' shut' : ''}"><div class="ks-gh${route.name === 'space' && route.key === key ? ' on' : ''}" data-kshut="${esc(key)}"><button class="ks-cv" aria-expanded="${!shut}" title="${esc(say)}" aria-label="${esc(say)}">${chev(!shut)}</button>${lead}
      ${shut ? `<span class="ks-cnt">${fresh ? `<i class="ks-dot" title="${esc(tt(`${fresh} 条有新回复，还没看`, `${fresh} replied, not read yet`))}"></i>` : ''}${need ? `<span class="n hot" title="${tt('停下来等你回答的', 'Stopped for your answer')}">${big(need)}</span>` : ''}<span class="n" title="${liveN ? tt(`${rows.length} 条会话，${liveN} 条在跑`, `${rows.length} sessions, ${liveN} running`) : tt(`${rows.length} 条会话`, `${rows.length} sessions`)}">${big(rows.length)}</span></span>` : ''}${plus}</div>
    ${parts ? kParts(key, parts, two) : shown.map(k => kRow(k, two)).join('')}${!shut && more > 0 ? `<button class="ks-more" data-kopen="${esc(key)}">${chev(open)}${open ? tt('收起', 'Fold') : tt(`还有 ${more} 条`, `${more} more`)}${news ? `<i class="ks-dot" title="${esc(tt('有新回复，还没看', 'Replied, not read yet'))}"></i>` : ''}</button>` : ''}</div>`;
}
// ---------- a project's own pages, one click away from wherever it is named ----------
// (each with what is there to see when the overview has been read: how many issues are open, how many files it keeps,
// how many documents kept elsewhere are listed for it)
const kGoHref = id => `#/m/${encodeURIComponent(id)}`;
function kGoWays({ id, kind }) {
  const r = ((OV.j || {}).rows || []).find(x => x.id === id) || {}, n = { files: r.kept ? (r.kept.pages || 0) + (r.kept.files || 0) : 0, 'pack/life/~issues': r.pack && r.pack.issues ? r.pack.issues[0] : 0, material: r.material || 0 };
  return [...PJ_TABS.slice(1), ['pack/life/~issues', '问题', 'Issues'], ...PJ_MORE].filter(([x]) => kind === 'repo' || !PJ_REPO.includes(x)).map(([x, zh, en]) => [pjWay(id, x), tt(zh, en), n[x] || 0]);
}
const kGoSay = m => tt(`${m.title} 的概览、档案、问题、文件……`, `${m.title}: its overview, package, issues, files…`);
const kGoHtml = (m, k) => `<nav class="ks-go" aria-label="${esc(tt(`${m.title} 的各个页面`, `The pages of ${m.title}`))}"><a class="nw" href="${kNewHref(m.id)}"${k ? ` data-kfrom="${esc(k.id)}"` : ''}>${I.plus}${tt('开新会话', 'New session')}</a>${kGoWays(m).map(([h, l, n]) => `<a href="${h}">${l}${n ? `<b>${big(n)}</b>` : ''}</a>`).join('')}</nav>`;
// (The parts of a workspace's list that are in sight. A project's sessions come under one line: its name, which
// opens the project's page; its other pages behind the three dots; and a + that starts another session on it, going on
// from the latest of them. The mark before the name folds its sessions away, all but the one being looked at; folded, the line says how
// many there are, whether one replied, and how many wait for the person.)
function kParts(key, parts, two) {
  return parts.map(p => {
    const rows = p.rows;
    if (!p.m) return rows.map(k => kRow(k, two)).join('');
    const id = `${key}|${p.m.id}`, still = p.all.every(kOld), shut = kMShut(id, p.all), older = shut ? [] : p.all.filter(k => kTucked(k, p.all)), wide = KV.mold.has(id), need = p.all.filter(k => KNEED.includes(kStand(k)[0])).length;
    if (!still && KV.mopen.delete(id)) store.set('deck.kMOpen', [...KV.mopen]);  // (at work again: next time it rests for days it is folded anew)
    // (the + goes on from the latest of the project's sessions in this workspace: a pinned one, which stands above, too)
    const last = kNewest(p.all[0]);
    const busy = p.all.filter(k => kStand(k)[0] === 'working').length;
    const say = shut ? tt(`展开 ${p.m.title}`, `Unfold ${p.m.title}`) : tt(`折叠 ${p.m.title}`, `Fold ${p.m.title}`), more = tt(`在 ${p.m.title} 上再开一条会话，接着最近那条做`, `Another session on ${p.m.title}, going on from its latest`);
    const name = esc(p.m.title), fresh = p.all.filter(k => k.unseen && k.id !== route.kept).length, out = KV.go === id, ways = kGoSay(p.m);
    return `<div class="ks-ph${kHere(p.m) ? ' on' : ''}" data-kmshut="${esc(id)}"${shut ? ' data-shut="1"' : ''}${still ? ' data-still="1"' : ''} title="${esc(tt(`项目 ${p.m.title}：这个工作区里有 ${p.all.length} 条会话在做它`, `Project ${p.m.title}: ${p.all.length} sessions of this workspace work on it`))}"><button class="ks-cv" aria-expanded="${!shut}" title="${esc(say)}" aria-label="${esc(say)}">${I.folder}${chev(!shut)}</button><a class="ks-pn" href="${kGoHref(p.m.id)}" title="${esc(tt(`打开项目 ${p.m.title}`, `Open the project ${p.m.title}`))}"><span class="nm">${name}</span></a><span class="ks-ps">${shut && fresh ? `<i class="ks-dot" title="${esc(tt(`${fresh} 条有新回复，还没看`, `${fresh} replied, not read yet`))}"></i>` : ''}${shut && need ? `<span class="n hot" title="${tt('停下来等你回答的', 'Stopped for your answer')}">${big(need)}</span>` : ''}<span class="c${busy ? ' work' : ''}"${busy ? ` title="${esc(tt(`${p.all.length} 条会话，${busy} 条在工作`, `${p.all.length} sessions, ${busy} working`))}"` : ''}>${p.all.length}</span></span><span class="ks-pa"><button class="ks-ib" data-kgo="${esc(id)}" aria-expanded="${out}" title="${esc(ways)}" aria-label="${esc(ways)}">${KI.dots}</button><a class="ks-ib" href="${kNewHref(p.m.id)}" data-kfrom="${esc(last.id)}" title="${esc(more)}" aria-label="${esc(more)}">${I.plus}</a></span></div>${out ? kGoHtml(p.m, last) : ''}
      ${(shut ? rows.filter(k => k.id === route.kept) : rows).map(k => kRow(k, two, true)).join('')}${older.length ? `<button class="ks-more in" data-kmold="${esc(id)}" aria-expanded="${wide}" title="${esc(tt('三天以上没动过的会话', 'Sessions that did nothing for three days or more'))}">${chev(wide)}${wide ? tt('收起更早的', 'Fold the older ones') : tt(`更早的 ${older.length} 条`, `${older.length} older`)}${!wide && older.some(k => k.unseen) ? `<i class="ks-dot" title="${esc(tt('有新回复，还没看', 'Replied, not read yet'))}"></i>` : ''}</button>` : ''}`;
  }).join('');
}
// (a workspace's mark where there is room for no name: two letters of a Latin name, one character of any other)
const kAbbr = name => { const n = String(name || '').trim(), m = n.match(/^[A-Za-z0-9][A-Za-z0-9]?/); return m ? m[0][0].toUpperCase() + m[0].slice(1).toLowerCase() : [...n][0] || '?'; };
// ---------- the sidebar's list keeps its place ----------
// (The list stands where the person left it. All of the sidebar is written again each time it is drawn, so the place is
// read first and put back after: the full list's and the strip's each, so folding the sidebar and opening it again loses
// neither. Grouped or ordered another way it begins at its top. The row of a session just opened stays where it was
// clicked, though rows above it came or went; so does the line of a project. By itself the list moves in one case only:
// one was opened that is out of sight there, and then no further than brings it in.)
const kFront = () => route.kept || (pjOn() && route.id) || '';
const kSideList = () => $('#ks .ks-list, #ks .kr-list');
function kSideHold(list) {  // (before it is written again: where it stands, and where the row of what is being opened is)
  const to = list && kFront() && KV.sideAt !== kFront() && [...list.querySelectorAll(route.kept ? '.ks-row' : '.ks-ph')].find(r => (route.kept ? r.getAttribute('href') === kHref({ id: route.kept }) : r.dataset.kmshut.endsWith(`|${route.id}`)));
  return list ? { top: list.scrollTop, y: to ? to.getBoundingClientRect().top : null } : null;
}
function kSidePut(list, cur, drawn, held) {  // (after: the list as it is now, the row of what is open, whether it was written again, what was held)
  if (drawn && list) {
    const order = `${KV.view} ${KV.sort}`, kind = list.className, was = KV.side || {};
    const tops = was.order === order ? was.tops : {};
    if (held && was.order === order) tops[was.kind] = held.top;
    list.scrollTop = tops[kind] || 0;
    if (cur && held && held.y != null && was.kind === kind) list.scrollTop += cur.getBoundingClientRect().top - held.y;
    KV.side = { order, kind, tops };
  }
  // (which row was brought into sight is not kept in sig: that is emptied to draw things again, and the list would go back to this row each time)
  if (cur && KV.sideAt !== kFront()) { KV.sideAt = kFront(); cur.scrollIntoView({ block: 'nearest' }); }
}
// (the places built-in plugins have in the row over the list, `DKPLUG.chips` (desk.js): its name, its mark, its address, the
// pages it is on for, and as it stands now a line on it and whether it wants a look, '' or 'warn' or 'bad')
function kChips() {
  return (typeof DKPLUG === 'undefined' ? [] : DKPLUG.chips).map(c => ({ key: c.key, href: c.href, at: c.at, icon: c.icon, zh: c.zh, en: c.en, name: tt(c.zh, c.en), say: (c.say && c.say()) || tt(c.zh, c.en), dot: (c.dot && c.dot()) || '' }));
}
// (a page of a built-in plugin's that opens on this side, `DKPLUG.pages`, by its route's name: { zh, en, build, draw })
const kPlugPage = name => (typeof DKPLUG !== 'undefined' && Object.prototype.hasOwnProperty.call(DKPLUG.pages, name) ? DKPLUG.pages[name] : null);
// (a ··· menu opened or shut with the keyboard: its button was written anew with it, so the focus is put to its first line,
// or back to the button. By a click of the pointer, which counts its presses, nothing is focused)
function kInMenu(e, open, box, button) {
  if (e && e.detail) return;
  const el = document.querySelector(open ? `${box} [role="menuitem"]` : button);
  if (el) el.focus();
}
// (a way in as it is read out: always by the name it is seen under, then what there is to say of it)
const kNamed = (name, say) => (say.startsWith(name) ? say : `${name}${tt('：', ': ')}${say}`);
function kDrawSide() {
  const kept = (S.kept || []).filter(k => !k.archived), spaces = (S.spaces || []).filter(w => !w.archived);
  const need = S.sessions.filter(attention).length + (S.inbox || []).length + (S.lock_issues || []).length;
  const boards = Object.values(S.boards || {}), bCalls = boards.reduce((n, b) => n + (b.calls || 0), 0);
  // (what Tasks says when it is pointed at: those a session is waiting on the person for. One that waits with no session
  // left to hear the answer asks for nothing now: the Tasks page lists those, and offers to put them aside)
  const tNeed = TASKX.thin ? 0 : (S.tasks || []).filter(x => x.shown === 'needs' && !x.orphan).length, tSay = tNeed ? tt(`任务：${tNeed} 件有会话在等你回答`, `Tasks: ${tNeed} with a session waiting for your answer`) : tt('任务', 'Tasks'), qReady = (S.queue || []).filter(i => i.status === 'ready').length;
  const off = Date.now() - lastOk > 6000;
  const narrow = sideOff && !phone();
  $('#ks').classList.toggle('strip', narrow);  // (not 'rail': that is the old frame's, and hidden here)
  let held = null;
  const drawn = draw('ks', [route, narrow, KV.view, KV.sort, KV.arr, kept.map(k => (kBand(k) < 2 ? kBand(k) : Math.floor(kStirred(k) / 60))), [...KV.mopen], [...KV.mold], [...KV.open], [...KV.shut], KV.go, KV.go && OV.at, KV.places, kept.map(k => [k.id, kTitle(k), k.space, k.pinned, k.live, k.kind, kStand(k), (kLive(k) || {}).unread || 0, k.unseen, kBy(k), kStopLine(kLive(k)), k.matter && [k.matter.id, k.matter.title], kAfter(k), (k.moving || {}).stage]), [...KV.mshut], spaces.map(w => [w.id, w.name, w.places.length]),
    need, bCalls, tNeed, qReady, off, S.version, kChips().map(c => [c.key, c.dot, c.say]), Math.floor(Date.now() / 60000), LANG, document.documentElement.dataset.theme, (t => t && [t.k, t.kind, Math.round(t.pct)])(kAgentsTop())], () => {
    held = kSideHold(kSideList());
    // (the row over the list, four places at most: the agents, what built-in plugins put there, the tasks; the rest under
    // ···. Names alone, always whole: a count would push them out of the row as it grew. How many wait is said when a
    // place is pointed at, and on its page; a dot says that something under ··· waits. The briefings are on the desk's
    // side, in its bar. Messages, reports and the queue are out of the row: a session's own page has the first two, and
    // the queue is in ··· while something queued waits. Search finds each by name)
    const at = route.name, more = ['talk', 'reports', 'queue', 'plans', 'boards', 'board'].includes(at), plans = (S.plans || []).filter(x => x.live).length, moreHot = bCalls + qReady;
    const agTop = kAgentsTop(), agSay = agTop ? tt(`Agent：账号、额度、费用和规则（用得最多的是${acctName(agTop)} ${Math.round(agTop.pct)}%）`, `Agents: accounts, limits, cost and rules (most used: ${acctName(agTop)}, ${Math.round(agTop.pct)}%)`) : tt('Agent：账号、额度、费用和规则', 'Agents: accounts, limits, cost and rules');
    const agRing = acctRing(agTop ? kAgents().flatMap(g => g.accts).sort((x, y) => Math.max(0, ...y.wins.map(w => w.pct)) - Math.max(0, ...x.wins.map(w => w.pct)))[0].wins : []);
    const here = at === 'space' ? route.key : at === 'session' ? ((kOf(route.kept) || {}).space || '~none') : '';
    const none = kept.filter(k => !kSpace(k.space) || kSpace(k.space).archived);
    // (the workspaces in the order chosen for sessions: those with a session under way, by name, then the one with the latest; the one with the newest session first; by name; or those that need the person, then those at work)
    const mineOf = w => kept.filter(k => k.space === w.id), byName = (a, b) => a.name.localeCompare(b.name);
    const lead = new Map(spaces.map(w => [w.id, KV.sort === 'at' ? (mineOf(w).some(kNear) ? Infinity : Math.max(0, ...mineOf(w).map(kStirred))) : KV.sort === 'made' ? Math.max(0, ...mineOf(w).map(k => k.made || 0))
      : KV.sort === 'name' ? 0 : (mineOf(w).some(k => KNEED.includes(kStand(k)[0])) ? 2 : 0) + (w.live > 0 ? 1 : 0)]));
    const byLive = spaces.slice().sort((a, b) => (lead.get(a.id) === lead.get(b.id) ? 0 : lead.get(b.id) - lead.get(a.id)) || byName(a, b));
    if (narrow) {  // (folded to a strip of marks: every place still one click away, each workspace a tile that says whether it needs the person)
      const rb = (href, on, icon, label, n, hot) => `<a href="${href}" class="kr-b${on ? ' on' : ''}" title="${esc(label)}" aria-label="${esc(label)}">${icon}${n ? `<span class="n${hot ? ' hot' : ''}">${big(n)}</span>` : ''}</a>`;
      const tile = (id, name, mine, href, cls = '') => {
        const n = mine.filter(k => KNEED.includes(kStand(k)[0])).length, live = mine.filter(k => k.live).length, fresh = mine.filter(k => k.unseen && k.id !== route.kept).length;
        const say = `${name}${n ? tt(`：${n} 条等你回答`, `: ${n} waiting for your answer`) : fresh ? tt(`：${fresh} 条有新回复`, `: ${fresh} replied`) : live ? tt(`：${live} 条在跑`, `: ${live} running`) : ''}`;
        return `<a class="kr-b kr-w${here === id ? ' on' : ''}" href="${href}" title="${esc(say)}" aria-label="${esc(say)}"><span class="ks-tile${cls}">${cls ? '' : esc(kAbbr(name))}</span>${n ? `<span class="n hot">${big(n)}</span>` : fresh ? '<i class="new"></i>' : live ? '<i></i>' : ''}</a>`;
      };
      $('#ks').innerHTML = `<button class="kr-b" id="ksShow" title="${tt('展开侧栏（⌘B）', 'Show the sidebar (⌘B)')}" aria-label="${tt('展开侧栏', 'Show the sidebar')}">${KI.side}</button>
        <a class="kr-b kr-new" href="#/" title="${tt('新会话（N）', 'New session (N)')}" aria-label="${tt('新会话', 'New session')}">${I.plus}</a>
        <button class="kr-b" id="ksFind" title="${tt('搜索会话、工作区（⌘K）', 'Search sessions, workspaces (⌘K)')}" aria-label="${tt('搜索', 'Search')}">${KI.find}</button>
        <span class="kr-sep"></span>
        <a href="#/agents" class="kr-b${at === 'agents' || at === 'rules' ? ' on' : ''}" title="${esc(agSay)}" aria-label="${esc(agSay)}">${agRing}</a>${kChips().map(c => `<a href="${c.href}" class="kr-b${c.at.includes(at) ? ' on' : ''}" title="${esc(c.say)}" aria-label="${esc(kNamed(c.name, c.say))}">${c.icon}${c.dot ? `<i class="new ${c.dot}"></i>` : ''}</a>`).join('')}
        ${rb('#/tasks', at === 'tasks', I.check, tSay)}
        ${at === 'boards' || at === 'board' || bCalls ? rb('#/boards', at === 'boards' || at === 'board', I.chat, tt('讨论', 'Discussions'), bCalls, true) : ''}${at === 'queue' || qReady ? rb('#/queue', at === 'queue', I.list, tt('排队', 'Queue'), qReady, true) : ''}
        ${at === 'talk' ? rb('#/talk', true, I.mail, tt('消息', 'Messages')) : at === 'reports' ? rb('#/reports', true, I.doc, tt('报告', 'Reports')) : at === 'plans' ? rb('#/plans', true, KI.clock, tt('定时', 'By the clock'), plans) : ''}
        <span class="kr-sep"></span>
        <div class="kr-list">${byLive.map(w => tile(w.id, w.name, kept.filter(k => k.space === w.id), `#/w/${encodeURIComponent(w.id)}`)).join('')}${none.length ? tile('~none', tt('未归入工作区', 'In no workspace'), none, '#/all', ' none') : ''}</div>
        <div class="kr-foot"><span class="ks-conn${off ? ' off' : ''}" title="${off ? tt('连接中断，重试中', 'Reconnecting') : tt('实时', 'Live')} · Sturnus ${esc(S.version || '')}"><i></i></span>
          <button class="kr-b" id="ksAsst" title="${tt('助手：问各个会话的事（⌘J）', 'Assistant: ask about the sessions (⌘J)')}" aria-label="${tt('助手', 'Assistant')}">${I.spark}</button>
          <button class="kr-b" id="ksSet" title="${tt('设置', 'Settings')}" aria-label="${tt('设置', 'Settings')}">${KI.gear}</button></div>`;
      return;
    }
    const chip = (href, on, label, full, dot = '', lead = '', id = '') => `<a class="ks-chip${on ? ' on' : ''}"${id && ` id="${id}"`} href="${href}" title="${esc(full)}" aria-label="${esc(kNamed(label, full))}">${lead}<span>${esc(label)}</span>${dot && `<i class="ks-dot ${dot}"></i>`}</a>`;
    const place = (href, on, icon, label, n) => `<a role="menuitem" href="${href}"${on ? ' class="on" aria-current="page"' : ''}>${icon}<span>${label}</span>${n ? `<span class="n hot">${big(n)}</span>` : ''}</a>`;
    const moreSay = [bCalls ? tt(`讨论里有 ${bCalls} 条叫你`, `${bCalls} for you in the discussions`) : '', qReady ? tt(`${qReady} 件排队的事等你发`, `${qReady} queued, waiting for you to send`) : ''].filter(Boolean).join(tt('；', '; ')) || tt('更多：讨论、定时', 'More: discussions, by the clock');
    // (each session stays where it belongs, whatever its standing: a list that moves rows about as they stop and go is
    // a flow, and half of it is out of date. One that waits says so on its own row and in the count above.)
    const pinned = kept.filter(k => k.pinned), rest = kept.filter(k => !k.pinned);
    const two = KV.view !== 'space', plain = x => `<span class="nm">${esc(x)}</span>`;
    let groups = [];  // ([key, its name, what its head shows, its sessions, what follows its head])
    if (KV.view === 'space') {
      const loose = rest.filter(k => !kSpace(k.space) || kSpace(k.space).archived);
      groups = byLive.map(w => [w.id, w.name, `<span class="ks-tile">${esc(w.name.slice(0, 1).toUpperCase())}</span>
            <a class="nm" href="#/w/${encodeURIComponent(w.id)}" title="${esc(w.places.map(p => p.show).join('\n'))}">${esc(w.name)}</a>`, rest.filter(k => k.space === w.id),
            `<a class="ks-ib" href="${kNewHref(w.id)}" title="${esc(tt(`在 ${w.name} 里开新会话`, `New session in ${w.name}`))}" aria-label="${esc(tt(`在 ${w.name} 里开新会话`, `New session in ${w.name}`))}">${I.plus}</a>`]);
      if (loose.length) groups.push(['~none', tt('未归入工作区', 'In no workspace'), `<span class="ks-tile none"></span>${plain(tt('未归入工作区', 'In no workspace'))}`, loose, '']);
    } else if (KV.view === 'state') {
      const of = k => { const st = kStand(k)[0]; return KNEED.includes(st) ? 'need' : st === 'stopped' ? 'stopped' : st === 'idle' ? 'idle' : 'working'; };
      groups = [['need', tt('等你', 'Needs you')], ['working', tt('工作中', 'Working')], ['idle', tt('空闲', 'Idle')], ['stopped', tt('已停止', 'Stopped')]].map(([x, name]) => [`~st:${x}`, name, plain(name), rest.filter(k => of(k) === x), '']);
    } else if (KV.view === 'kind') {
      const kinds = [...new Set(['claude', 'codex', ...rest.map(k => k.kind)])];
      groups = kinds.map(x => [`~k:${x}`, FULL[x] || x, `${mark(x, '', 'xs')}${plain(FULL[x] || x)}`, rest.filter(k => k.kind === x), '']);
    } else if (KV.view === 'day') {  // (by the day of what the order goes by: when it was made, else when it last did something)
      const d0 = new Date(); d0.setHours(0, 0, 0, 0);
      const t0 = d0 / 1000, when = k => (KV.sort === 'made' ? k.made || 0 : kAt(k));
      const of = k => { const t = when(k); return t >= t0 ? 'today' : t >= t0 - 86400 ? 'yday' : t >= t0 - 6 * 86400 ? 'week' : t >= t0 - 29 * 86400 ? 'month' : 'old'; };
      groups = [['today', tt('今天', 'Today')], ['yday', tt('昨天', 'Yesterday')], ['week', tt('最近 7 天', 'Last 7 days')], ['month', tt('最近 30 天', 'Last 30 days')], ['old', tt('更早', 'Earlier')]].map(([x, name]) => [`~d:${x}`, name, plain(name), rest.filter(k => of(k) === x), '']);
    }
    if (KV.view !== 'space') groups = groups.filter(g => g[3].length);
    if (pinned.length) groups.unshift(['~pin', tt('置顶', 'Pinned'), `<span class="nm sub">${tt('置顶', 'Pinned')}</span>`, pinned, '']);
    const keys = KV.view === 'flat' ? [] : groups.map(g => g[0]);
    let list = groups.map(g => kGroup(g[0], g[1], g[2], g[3], g[4], two, KV.view === 'space' && g[0] !== '~pin')).join('');
    if (KV.view === 'flat') {
      const all = rest.slice().sort(kSorter()), wide = KV.open.has('~flat');
      list += `<div class="ks-g">${all.slice(0, wide ? 400 : 40).map(k => kRow(k, true)).join('')}
          ${all.length > 40 ? `<button class="ks-more" data-kopen="~flat">${chev(wide)}${wide ? tt('收起', 'Fold') : tt(`还有 ${all.length - 40} 条`, `${all.length - 40} more`)}</button>` : ''}</div>`;
    }
    const allShut = keys.length > 0 && keys.every(x => KV.shut.has(x));
    $('#ks').innerHTML = `<div class="ks-top"><a href="#/" class="ks-logo" title="Sturnus" aria-label="Sturnus"><img class="logo" src="icon.svg" alt=""></a>
        <a class="ks-new${at === 'home' ? ' on' : ''}" href="#/">${I.plus}<span>${tt('新会话', 'New session')}</span><kbd>N</kbd></a>
        <button class="ks-ib" id="ksFind" title="${tt('搜索会话、工作区（⌘K）', 'Search sessions, workspaces (⌘K)')}" aria-label="${tt('搜索', 'Search')}">${KI.find}</button>
        <button class="ks-ib" id="ksFold" title="${tt('收成一条图标栏（⌘B）', 'Fold to a strip of icons (⌘B)')}" aria-label="${tt('收起侧栏', 'Fold the sidebar')}">${KI.side}</button></div>
      <nav class="ks-nav">${chip('#/agents', at === 'agents' || at === 'rules', 'Agent', agSay, '', agRing, 'ksAgents')}${kChips().map(c => chip(c.href, c.at.includes(at), c.name, c.say, c.dot)).join('')}${chip('#/tasks', at === 'tasks', tt('任务', 'Tasks'), tSay)}
        <div class="ks-pl"><button class="ks-chip ic${KV.places || more ? ' on' : ''}" data-kplaces aria-haspopup="menu" aria-expanded="${KV.places}" title="${esc(moreSay)}" aria-label="${esc(kNamed(tt('更多', 'More'), moreSay))}">${KI.dots}${moreHot ? '<i class="ks-dot warn"></i>' : ''}</button>
          ${KV.places ? `<div class="ks-menu" role="menu" aria-label="${tt('更多', 'More')}">${place('#/boards', at === 'boards' || at === 'board', I.chat, tt('讨论', 'Discussions'), bCalls)}${place('#/plans', at === 'plans', KI.clock, tt('定时', 'By the clock'), 0)}${qReady || at === 'queue' ? place('#/queue', at === 'queue', I.list, tt('排队', 'Queue'), qReady) : ''}</div>` : ''}</div></nav>
      <div class="ks-h"><span>${tt('会话', 'Sessions')}</span>${keys.length ? `<button class="ks-ib" data-kshutall="${allShut ? 0 : 1}" data-keys="${esc(keys.join(' '))}" title="${allShut ? tt('全部展开', 'Unfold all') : tt('全部折叠', 'Fold all')}" aria-label="${allShut ? tt('全部展开', 'Unfold all') : tt('全部折叠', 'Fold all')}">${allShut ? KI.unshut : KI.shut}</button>` : ''}
        <div class="ks-arr"><button class="ks-arrb" data-karr aria-haspopup="menu" aria-expanded="${KV.arr}" title="${tt('分组和排序', 'Grouping and order')}"><span class="ks-arrt">${tt(...KGROUP[KV.view])}<i>·</i>${tt(...KSORT[KV.sort])}</span>${chev(true)}</button>
          ${KV.arr ? `<div class="ks-menu" role="menu" aria-label="${tt('分组和排序', 'Grouping and order')}"><div class="ks-mh">${tt('分组', 'Group by')}</div>${Object.keys(KGROUP).map(x => `<button role="menuitemradio" aria-checked="${KV.view === x}" data-kview="${x}">${KV.view === x ? I.check : '<span class="no"></span>'}${tt(...KGROUP[x])}</button>`).join('')}
            <div class="ks-mh">${tt('排序', 'Order')}</div>${Object.keys(KSORT).map(x => `<button role="menuitemradio" aria-checked="${KV.sort === x}" data-ksort="${x}">${KV.sort === x ? I.check : '<span class="no"></span>'}${tt(...KSORT[x])}</button>`).join('')}</div>` : ''}</div></div>
      <div class="ks-list" id="ksList">${list}
        <a class="ks-more" href="#/w/+">${I.plus}${tt('新建工作区', 'New workspace')}</a>
        <a class="ks-more${at === 'all' ? ' on' : ''}" href="#/all">${I.list}${tt('查看全部会话和已归档的', 'All sessions, and the archived')}</a></div>
      <div class="ks-foot"><span class="ks-conn${off ? ' off' : ''}"><i></i>${off ? tt('连接中断，重试中', 'Reconnecting') : tt('实时', 'Live')}</span><span class="v">Sturnus ${esc(S.version || '')}</span>
        <button class="ks-ib" id="ksAsst" title="${tt('助手：问各个会话的事（⌘J）', 'Assistant: ask about the sessions (⌘J)')}" aria-label="${tt('助手', 'Assistant')}">${I.spark}</button>
        <button class="ks-ib" id="ksTheme" title="${tt('主题', 'Theme')}" aria-label="${tt('主题', 'Theme')}">${document.documentElement.dataset.theme === 'dark' ? I.moon : I.sun}</button>
        <button class="ks-ib" id="ksSet" title="${tt('设置', 'Settings')}" aria-label="${tt('设置', 'Settings')}">${KI.gear}</button></div>`;
  });
  if (KV.sideMore) KV.sideMore();  // (a row more over the list is room less for it: it is there before the list is put back where it stood)
  kSidePut(kSideList(), $(route.kept ? '#ks .ks-row.on' : '#ks .ks-ph.on, #ks .ks-row.pj'), drawn, held);
}

// ---------- the new session page: also the first page ----------
// (A new session for a project: `KN.on`, its id, in the address too (`#/new/<id>`). It starts in the project's own
// folder and goes on from the latest of the project's sessions, unless the person picks another of them or none:
// `KN.from`, null until they do, '' for none. The projects and their folders are what the deck says with the agents'
// models (agents.js); one made one with another is that one. Or for a workspace, or a repository no session has worked on:
// `KN.at`, its id or its key, in the address as well (`#/new/<that>`): the form starts at its folder. What is written in it
// is that one's, as a project's is; the first page's form is nobody's.)
const kNewHref = id => `#/new/${encodeURIComponent(id)}`;
const kNewRoute = id => (/^m-/.test(id) ? { name: 'home', on: id } : { name: 'home', at: id });
// (one made one with another is that one, as the deck's state has it now: read before the two were made one, or taken
// apart again, the folder may be another project's, and is read anew)
const kNewProj = id => {
  const a = AG.j || {}, real = plIs(id) || (a.into || {})[id] || id, p = (a.projects || []).find(x => x.id === real), at = p && p.path && Object.values(S.projects || {}).find(x => x.path === p.path);
  return !p || (at && at.matter && at.matter !== p.id) ? null : p;
};
const kOnRows = id => (id ? (S.kept || []).filter(k => !k.archived && k.matter && k.matter.id === id).sort((a, b) => kAt(b) - kAt(a)) : []);
const kOnFrom = () => { const rows = kOnRows(KN.on); return KN.from === '' ? null : (KN.from && rows.find(k => k.id === KN.from)) || rows[0] || null; };
// (a phone: its own form for a new session, in the folder of the project ID, with what else OPTS says; a project whose
// folder is not known leaves the folder open, and it has to be picked)
async function kNewPhone(id, opts = {}) {
  const at = location.hash, n = ++nsAsked;
  if (!kNewProj(id)) {
    toast(tt('正在读这个项目的目录，稍等一下', 'Reading the project’s folder: a moment'));
    await agAsk(true);
    // (tapped again, for this or for another, or another page gone to meanwhile: what was asked for last is what opens)
    if (n !== nsAsked || !$('#newSess').hidden || location.hash !== at) return;
    if (!kNewProj(id) && AG.bad) { toast(tt('没读到，再点一次', 'It could not be read: tap again'), false); return; }
  }
  const p = kNewProj(id);
  if (!p || !p.path) toast(tt('没找到这个项目的目录：先选一个', 'This project’s folder is not known here: pick one'), false);
  openNew('', { ...opts, on: p ? p.id : id, cwd: (p && p.path) || '' });
}
// (`cwd`: the folder written in the form by hand, or the repository's it was opened for; none, the one used last)
function kOn(id, from = null, at = '') { Object.assign(KN, { on: id, at, from, dir: '', cwd: '', put: false, sought: false }); }
const kNewCwd = () => ($('#knCwd') ? $('#knCwd').value : KN.cwd || store.get('deck.newCwd', ''));
// (the form stands at the project ID, or at none, so that its words are the ones read and written: before a plugin puts its own there)
const kWordsFor = id => { if ((KN.on || KN.at || '') !== (id || '')) kOn(id || ''); };
// (a new state: what the form stands at may be a project by another id now)
function kNewSettle() { const was = KN.on || KN.at, now = was && plId(was); if (now !== was) kNewIs(now); }
// (it is the project ID now: the form is that one's with all that is in it, and its address says so)
function kNewIs(id) {
  const was = KN.on || KN.at, key = knKey(), p = KN.on ? null : projNoted(was);
  Object.assign(KN, { on: id, at: '', put: false, sought: false }, p && KN.dir === '+' && kNewCwd() === home(p.path) ? { dir: '', cwd: '' } : {});
  wordsMove(key, knKey());
  if (route.name === 'home' && (route.on || route.at) === was) { route.on = id; route.at = undefined; readdress(kNewHref(id)); }
}
// (the workspace of a project: the one the session gone on from is in, else the one with the nearest folder above it)
function kOnSpace(p) {
  const has = w => kDepth(w, p.path), from = kOnFrom(), all = (S.spaces || []).filter(w => !w.archived), near = all.filter(has).sort((a, b) => has(b) - has(a))[0];
  return from && all.some(w => w.id === from.space) ? from.space : near ? near.id : '';
}
// (what the form stands at: its workspace and its project, the folders to pick from, and the one picked. WAIT: the
// project's folder is not read yet)
function kNewAt() {
  const sp = kSpace(KN.space), on = KN.on ? kNewProj(KN.on) : null, last = on && kOnRows(on.id)[0];
  // (the folders of those made one with it, too: but not of one that is another project's by now, as the deck's state has it)
  const own = on ? [...new Set([on.path, ...(on.paths || [])].filter(Boolean))].filter(path => !Object.values(S.projects || {}).some(p => p.path === path && p.matter && p.matter !== on.id)) : [];
  const places = on ? (own.length ? own : last ? [last.folder] : []).map((path, i) => ({ path, show: home(path), main: !i })) : sp && !KN.on ? sp.places : [];
  const wait = !!KN.on && !on, other = !wait && (!(sp || on) || KN.dir === '+');
  return { sp, on, places, wait, other };
}
// (the projects to pick from: those of the workspace picked first)
function kNewProjs(sp) {
  const all = ((AG.j || {}).projects || []).filter(p => p.path || p.id === KN.on || kOnRows(p.id).length), under = p => sp && (sp.places.some(x => p.path && (p.path + '/').startsWith(x.path + '/')) || kOnRows(p.id).some(k => k.space === sp.id));
  const by = (a, b) => String(a.title).localeCompare(String(b.title), LANG === 'zh' ? 'zh-Hans-CN' : 'en', { numeric: true, sensitivity: 'base' });
  return [all.filter(under).sort(by), all.filter(p => !under(p)).sort(by)];
}
function kNewProjPick(sp) {
  const [here, rest] = kNewProjs(sp), opt = p => `<option value="${esc(p.id)}"${p.id === KN.on ? ' selected' : ''}>${esc(p.title)}</option>`;
  return here.length + rest.length ? `<label class="kn-pick"><span>${tt('项目', 'Project')}</span><select id="knOn"><option value="">${tt('不指定', 'None')}</option>${here.length && rest.length ? `<optgroup label="${tt('这个工作区的', 'In this workspace')}">${here.map(opt).join('')}</optgroup><optgroup label="${tt('其他', 'Others')}">${rest.map(opt).join('')}</optgroup>` : [...here, ...rest].map(opt).join('')}</select></label>` : '';
}
// (which of the project's sessions the new one goes on from)
function kNewFromPick() {
  const rows = kOnRows(KN.on).slice(0, 20), from = kOnFrom();
  if (!rows.length) return '';
  if (from && !rows.includes(from)) rows.push(from);
  return `<span class="l">${tt('接着做', 'From')}</span><div class="kn-ch"><label class="kn-pick kn-from"><select id="knFrom" aria-label="${tt('接着哪条会话做', 'Which session it goes on from')}">${rows.map(k => `<option value="${esc(k.id)}"${from === k ? ' selected' : ''}>${esc(`${kTitle(k)}  ·  ${FULL[k.kind] || k.kind}  ·  ${ago(kAt(k))}`)}</option>`).join('')}<option value=""${from ? '' : ' selected'}>${tt('从头开始，不接着哪条', 'From the start, from none of them')}</option></select></label>
        <span class="hint">${from ? tt('它先读到那条会话的交接说明（做什么、定了什么、到哪一步），再做上面写的事；上面不写，它就先说打算怎么接着做，等你确认。那条会话照常留着。', 'It first reads a note of where that session stands (what it is for, what was settled, how far it is), then does what is written above; with nothing written, it says how it means to go on and waits for you. That session stays as it is.')
          : tt('它只知道自己在这个项目的目录里，和上面写的话。', 'It knows only that it is in this project’s folder, and what is written above.')}</span></div>`;
}
function kBuildHome() {
  if (route.on) { if (!anew || KN.on !== route.on) kOn(route.on, KV.from || null); } else if ((KN.on || KN.at || '') !== (route.at || '')) kOn('', null, route.at || '');
  KV.from = '';
  $('#view').innerHTML = `<div class="kn"><div class="kn-in">
    <h1 id="knH">${tt('要做什么？', 'What needs doing?')}</h1>
    <form class="kn-box" id="knForm" autocomplete="off"><textarea id="knText" rows="3"${KN.busy ? ' readonly' : ''} aria-label="${tt('这条会话要做的事', 'What this session is to do')}" placeholder="${tt('说说这条会话要做的事（也可以先不说，开起来再讲）。Enter 发送，Shift+Enter 换行', 'Say what this session is to do (or leave it empty and say it once it is up). Enter sends, Shift+Enter for a new line')}"></textarea>
      <div class="kn-row" id="knRow"></div></form>
    <div class="kn-opts" id="knOpts"></div><div id="knRecover"></div>
    <section class="entry" id="knRv" hidden></section>
    <section class="entry"><div class="h-title"><h2>${tt('等你处理', 'Needs you')}</h2><span class="sub" id="attnSub"></span></div><div id="attn"></div></section>
  </div></div>`;
  // (what was being written for this project, whatever page was looked at meanwhile; under it, words handed over from a report: an idea to start on)
  if (KV.seed) KV.words = [KV.words, KV.seed].filter(Boolean).join('\n');
  KV.seed = '';
  wordsBind($('#knText'), knKey());
  $('#knForm').addEventListener('submit', e => { e.preventDefault(); kStart(); });
  $('#knForm').addEventListener('input', e => { if (e.target.id === 'knCwd') KN.cwd = e.target.value; });
  // (Enter starts it once something is written; an empty box, which this page opens on, starts one only by ⌘/Ctrl+Enter or the button)
  $('#knText').addEventListener('keydown', e => { if (kEnter(e)) { e.preventDefault(); if (e.target.value.trim() || e.metaKey || e.ctrlKey) kStart(); } });
  kFirst('#knText');
}
// (the keyboard goes to the field a page is for as it opens; not when it is drawn anew, nor when it is in a field by then, or
// about to be put back into the one it was in before the page was read anew)
function kFirst(sel) { if (!anew) setTimeout(() => { if ($(sel) && !heldOnce && !inField()) $(sel).focus(); }, 40); }
function kDrawHome() {
  const spaces = (S.spaces || []).filter(w => !w.archived);
  const rv = S.review || {}, rows = ['day', 'week', 'month'].filter(x => rv[x]).map(x => [x, rv[x]]);
  draw('knrv', [rows, LANG], () => {  // (the last finished day, week and month in a line each: the way into the reports)
    $('#knRv').hidden = !rows.length;
    $('#knRv').innerHTML = rows.length ? `<div class="h-title"><h2>${tt('简报', 'Briefings')}</h2><a class="lnk" href="#/review">${tt('全部', 'All')}</a></div>
      <div class="rv-lines">${rows.map(([x, r]) => `<a class="rv-line" href="#/review/${x}/${r.key}"><span class="k">${tt(...RSPAN[x])}</span><span class="d">${esc(rvName(x, r.key))}</span><span class="t">${esc(r.head)}</span></a>`).join('')}</div>` : '';
  });
  if (KN.on && AG.j) {
    const p = kNewProj(KN.on);
    // (one not among the projects read last may have been found since: they are read again and Start waits; when the deck did not answer, until it does)
    if (!p && !KN.sought) { if (!AG.busy) { KN.sought = true; agAsk(true); } }
    else if (!p) { if (!AG.busy && !AG.bad) { toast(tt('没找到这个项目：它可能已经并到别的项目里，或者删掉了', 'No such project here: it may have been made one with another, or removed'), false); kOnGo(''); } }
    else {
      if (KN.on !== p.id) kNewIs(p.id);  // (made one with another, as only the agents' answer says of one that has no folder)
      if (!KN.put) { KN.space = kOnSpace(p); KN.put = true; }
      if (KN.from && !kOnRows(p.id).some(k => k.id === KN.from)) KN.from = null;  // (put away, or placed elsewhere, meanwhile)
    }
  } else if (KN.at) {
    const p = projNoted(KN.at), w = p ? pjSpace(plProj(p.key)) : kSpace(KN.at);
    if (!p && !w) kOnGo('');  // (there is none such: what was written goes to the form that is for nobody)
    else if (!KN.put) { KN.space = w ? w.id : ''; KN.put = true; if (p) Object.assign(KN, { dir: '+', cwd: home(p.path) }); }
  }
  if (KN.space === null || (KN.space && !spaces.some(w => w.id === KN.space))) KN.space = (spaces.slice().sort((a, b) => b.live - a.live || b.n - a.n)[0] || { id: '' }).id;  // (not picked yet: the busiest one)
  agAsk();
  const kinds = Object.keys(S.launch || {}).filter(k => FULL[k]);
  if (kinds.length && !kinds.includes(KN.kind)) KN.kind = kinds[0];  // (the one last used may be one there is no more)
  let { sp, on, places, wait, other } = kNewAt();
  if ((on || (sp && !wait)) && KN.dir !== '+' && !places.some(p => p.path === KN.dir)) { KN.dir = (places.find(p => p.main) || places[0] || {}).path || '+'; other = KN.dir === '+'; }
  draw('knh', [on && on.title, LANG], () => { $('#knH').textContent = on ? tt(`在 ${on.title} 上做什么？`, `What needs doing on ${on.title}?`) : tt('要做什么？', 'What needs doing?'); });
  if (!document.activeElement || !document.activeElement.closest || !document.activeElement.closest('#knRow')) draw('knrow', [KN, places, wait, kNewProjs(sp).map(x => x.map(p => [p.id, p.title])), spaces.map(w => [w.id, w.name, w.places.map(p => p.path)]), (S.dirs || []).length, LANG, S.voice && S.voice.on], () => {
    const keep = kNewCwd();
    $('#knRow').innerHTML = `<label class="kn-pick"><span>${tt('工作区', 'Workspace')}</span><select id="knSpace">${spaces.map(w => `<option value="${esc(w.id)}"${w.id === KN.space ? ' selected' : ''}>${esc(w.name)}</option>`).join('')}<option value=""${sp ? '' : ' selected'}>${tt('不归入工作区', 'No workspace')}</option></select></label>
      ${kNewProjPick(sp)}
      ${on || (sp && !wait) ? `<label class="kn-pick"><span>${tt('目录', 'Folder')}</span><select id="knDir">${places.map(p => `<option value="${esc(p.path)}"${p.path === KN.dir ? ' selected' : ''}>${esc(p.show)}</option>`).join('')}<option value="+"${KN.dir === '+' ? ' selected' : ''}>${tt('其他目录…', 'Another folder…')}</option></select></label>` : ''}
      ${other ? `<input class="field" id="knCwd" list="knDirs" value="${esc(keep)}" placeholder="~/projects/…" aria-label="${tt('目录', 'Folder')}"><datalist id="knDirs">${(S.dirs || []).map(d => `<option value="${esc(d)}">`).join('')}</datalist>` : ''}
      <span id="knMic">${micBtn('knText')}</span><span class="sp"></span><button class="btn primary" type="submit" id="knGo"${KN.busy || wait ? ' disabled' : ''}>${tt('开始', 'Start')}${I.arrow}</button>`;
  });
  const cwdNow = other ? kNewCwd().trim() : KN.dir;
  if (KN.wt && cwdNow && cwdNow !== KN.su.at) kSetupLook(cwdNow);
  const inSetup = document.activeElement && document.activeElement.id === 'knSetup';
  const use = agNewHtml(KN.kind, cwdNow, on ? on.id : '', sp ? sp.id : '');
  if (!inSetup && !(document.activeElement && document.activeElement.closest && document.activeElement.closest('.ag-use, .kn-from'))) draw('knopts', [kNewFromPick(), KN.kind, KN.wt, kinds, S.terminal && [S.terminal.way, S.terminal.usable], KN.su.repo, KN.su.at, LANG, use], () => {
    const way = (S.terminal || {}).way;
    $('#knOpts').innerHTML = `${kNewFromPick()}<span class="l">${tt('用哪个', 'With')}</span><div class="kn-ch">${kinds.map(k => `<button type="button" data-knkind="${k}" aria-pressed="${KN.kind === k}" class="${KN.kind === k ? 'on' : ''}">${mark(k, '', 'xs')}${FULL[k]}</button>`).join('')}
        <span class="hint">${tt('各自用自己的命令行和登录，Sturnus 不代它们说话', 'Each runs its own CLI with its own sign-in; Sturnus never speaks for them')}</span></div>
      ${use}
      <span class="l">${tt('在哪改', 'Where')}</span><div class="kn-ch"><button type="button" data-knwt="0" aria-pressed="${!KN.wt}" class="${KN.wt ? '' : 'on'}">${tt('直接在这个目录里', 'Right in this folder')}</button><button type="button" data-knwt="1" aria-pressed="${!!KN.wt}" class="${KN.wt ? 'on' : ''}">${tt('新开一个 worktree', 'A worktree of its own')}</button>
        <span class="hint">${tt('worktree：在仓库的 .claude/worktrees/ 下给这条会话单开一个分支和目录，它只改自己的那份；做完在会话页的「改动」里合并进 main 并清掉。目录要在 git 仓库里。', 'A worktree: a branch and folder of its own under the repository’s .claude/worktrees/, so it changes only its own copy; when done, merge it into main and clear it away from the session’s Changes. The folder must be in a git repository.')}</span></div>
      ${KN.wt ? `<span class="l">${tt('准备命令', 'Setup')}</span><div class="kn-setup"><input class="field mono" id="knSetup" value="${esc(KN.su.text)}" ${KN.su.repo ? '' : 'disabled'} maxlength="1000" autocomplete="off" spellcheck="false" placeholder="${tt('比如 npm ci；不填就不跑', 'e.g. npm ci; empty for none')}" aria-label="${tt('新 worktree 的准备命令', 'Setup command for the new worktree')}">
        <span class="hint">${KN.su.repo ? tt(`在新 worktree 里、agent 开始前，在它的终端里跑一次；按仓库记住（${esc(KN.su.show)}）。仓库顶上的 .worktreeinclude 列出的、git 不管的文件（.env 这类），会先从主工作区带过来。`, `Runs once in its terminal, in the new worktree, before the agent starts; remembered for the repository (${esc(KN.su.show)}). Files git ignores that the repository’s .worktreeinclude names (.env and the like) are brought over from the main checkout first.`)
          : KN.su.repo === '' ? tt('这个目录不在 git 仓库里，开不了 worktree。', 'This folder is in no git repository, so no worktree can be made.') : tt('正在看这个目录的仓库…', 'Looking up the folder’s repository…')}</span></div>` : ''}
      <span class="l">${tt('终端', 'Terminal')}</span><div class="kn-term"><b>${esc(tt(...(KWAY[way] || [way, way])))}</b><button type="button" class="lnk" data-kset="terminal">${tt('换一种', 'Change')}</button>
        <span class="hint">${tt('会话在自己的终端里跑，在这台机器上随时能进去：sturnus open。终端关了、机器重启了，会话都还在，继续的时候换一个新终端。', 'A session runs in a terminal of its own; get to it on this machine at any time: sturnus open. Closed, or the machine restarted, the session stays, and goes on in a new terminal.')}</span></div>`;
  });
  draw('knrec', [S.recover, (S.recover || []).map(id => (kOf(id) || {}).title), LANG], () => {
    const ids = (S.recover || []).filter(kOf);
    $('#knRecover').innerHTML = ids.length ? `<div class="kstop"><div><b>${tt(`机器重启前有 ${ids.length} 条会话在跑`, `${ids.length} session${ids.length > 1 ? 's were' : ' was'} running before the machine restarted`)}</b>
      <span>${ids.slice(0, 6).map(id => esc(kTitle(kOf(id)))).join(tt('、', ', '))}${ids.length > 6 ? tt(' 等', ' and more') : ''}</span></div>
      <button class="btn" data-krecover="off">${tt('不用', 'No need')}</button><button class="btn primary" data-krecover="all">${KI.play}${tt('全部继续', 'Go on with all')}</button></div>` : '';
  });
  drawAttn('');
}
// (the setup command kept for the repository of the folder CWD: the field shows it, and what the person writes there
// is sent with the start, to run and to be remembered)
async function kSetupLook(cwd) {
  KN.su = { at: cwd, repo: null, show: '', text: '' };
  let j = null;
  try { j = await api('terminal', { setup_of: cwd }); } catch {}
  if (KN.su.at !== cwd) return;  // (another folder was picked meanwhile)
  KN.su = j && j.ok ? { at: cwd, repo: j.repo, show: j.show, text: j.setup || '' } : { at: cwd, repo: '', show: '', text: '' };
  render();
}
// (another project picked in the form, or a workspace, AT, or none: the address says it, so that a reload keeps it, and what
// was written goes along)
function kOnGo(id, at = '') {
  const was = knKey();
  kOn(id, null, at); wordsTake(was, knKey()); wordsBind($('#knText'), knKey());
  Object.assign(route, { on: id || undefined, at: at || undefined });
  readdress(id || at ? kNewHref(id || at) : '#/');
}
async function kStart() {
  if (KN.busy) return;  // (one under way: its note is being written, or its terminal opened)
  const { sp, on, wait, other } = kNewAt(), from = on ? kOnFrom() : null;
  if (wait) { toast(tt('正在读这个项目的目录，稍等一下', 'Reading the project’s folder: a moment'), false); return; }
  const cwd = other ? ($('#knCwd') ? $('#knCwd').value.trim() : '') : KN.dir;
  if (!cwd) { toast(tt('先选一个目录', 'Pick a folder first'), false); if ($('#knCwd')) $('#knCwd').focus(); return; }
  // (what is started is what is shown: a menu that is open is not written over while the deck's word on it changes)
  const as = { knSpace: sp ? sp.id : '', knOn: on ? on.id : '', knDir: KN.dir, knFrom: from ? from.id : '' };
  if (Object.keys(as).some(x => $('#' + x) && $('#' + x).value !== as[x]) || (from && !/id="knFrom"/.test($('#knOpts').innerHTML))) {
    if (document.activeElement && document.activeElement.blur) document.activeElement.blur();
    delete sig.knrow; delete sig.knopts; render();
    toast(tt('表单里的内容刚变了，看一眼再开始', 'The form has just changed: look at it, then start'), false); return;
  }
  $('#knGo').disabled = true;
  const key = wordsAt(knKey()), words = KV.words.trim(), of = KV.of;
  const body = { kind: KN.kind, cwd, prompt: words, space: sp ? sp.id : '', worktree: !!KN.wt, ...(on ? { matter: on.id } : {}), ...(from ? { after: from.id } : {}) };
  // (only what the field showed for this very folder: one not looked up yet leaves the kept command as it is)
  if (KN.wt && KN.su.repo && KN.su.at === cwd) body.setup = ($('#knSetup') ? $('#knSetup').value : KN.su.text).trim();
  if (KN.use && KN.use.kind === KN.kind) for (const x of ['model', 'effort']) if (KN.use[x]) body[x] = KN.use[x];
  KN.busy = $('#knText').readOnly = true;  // (what is written now would be in neither the note nor the form)
  let j;
  try {
    if (from) {  // (what it reads first: the deck's note of where that session stands, with the words written here as what comes next)
      const h = await api('handover', { id: from.id, kind: body.kind, beside: true, text: words }).catch(x => ({ ok: false, msg: x.message }));
      if (!h.ok || !h.note) { toast(h.msg || tt('交接说明没写出来，再试一次', 'The note could not be written: try again'), false); return; }
      // (it went over to another project a moment ago, or was taken out of this one: the note is not about this one)
      if (h.project !== undefined && h.project !== on.id) { await load(); agAsk(true); toast(tt('那条会话刚刚不在这个项目上了，看一眼表单再开始', 'That session is no longer on this project: look at the form, then start'), false); return; }
      body.prompt = h.note;
    }
    j = await kDo('new', body);
  } finally { KN.busy = false; if ($('#knGo')) $('#knGo').disabled = false; if ($('#knText')) $('#knText').readOnly = false; }
  if (!j.ok) return;
  KN.use = null;  // (the model picked there was for that one)
  if (j.kept && words && !from) kSent({ id: j.kept }, words, 'start');
  if (j.kept && words) document.dispatchEvent(new CustomEvent('kstarted', { detail: { kept: j.kept, text: words, of } }));  // (what it was given, and by whom)
  store.set('deck.newKind', KN.kind); store.set('deck.kSpace', KN.space); store.set('deck.kWt', !!KN.wt); if (other) store.set('deck.newCwd', cwd);
  wordsGone(key.key, words);  // (what was sent leaves the box; words that came in meanwhile, dictated ones, stay)
  if (j.kept) location.hash = `#/k/${encodeURIComponent(j.kept)}`;
}

// ---------- what needs the person, on a page of its own (with the box for something to get done) ----------
function kBuildNeed() {
  const was = route;
  route = { name: 'home' };  // (the frame app.js builds for its first page: what needs you, and something to get done)
  OLD.build();
  route = was;
  for (const el of document.querySelectorAll('#view .sec-block')) el.remove();
}

// ---------- a session ----------
function kBuildKept() {
  sessTab = route.tab === 'overview' ? 'report' : route.tab;  // (the timeline is on the overview: app.js goes to one of its turns in place when it reads 'report')
  KV.menu = KV.model = KV.acct = KV.place = KV.over = false;
  for (const x of ['rename', 'nameEd']) if (KV[x] !== route.kept) KV[x] = false;  // (a new name being written for this very session is there again)
  KV.chatAt = 0;
  $('#view').innerHTML = `<div class="kp${kInfoOn() ? '' : ' no-info'}" id="kp"><section class="kp-main"><header class="kp-head" id="kpHead"></header>
    <div class="kp-scroll" id="sess"><div id="hero" hidden></div><div id="tabBody"></div></div><footer class="kp-foot" id="kpFoot"></footer></section>
    <div class="kp-edge" id="kpEdge" role="separator" aria-orientation="vertical" title="${tt('拖动调整宽度，双击恢复', 'Drag to resize, double-click to reset')}"></div>
    <aside class="kp-info" id="kpInfo" aria-label="${tt('会话信息', 'About this session')}"></aside></div>`;
  kInfoW();
}
// (the side panel's width: the person's own, within what leaves the conversation room; kept in this browser)
function kInfoW(w) {
  const kp = $('#kp');
  if (!kp) return;
  if (w !== undefined) store.set('deck.kInfoW', Math.round(w));
  const v = store.get('deck.kInfoW', 0);
  kp.style.setProperty('--kinfo-w', v ? `${Math.round(Math.min(Math.max(v, 280), Math.max(300, kp.clientWidth - 420)))}px` : '');
}
// (a session that runs where the page cannot reach — a terminal window outside Zellij and tmux, the Codex app — has no terminal to show: said plainly, with the way to bring it here)
function kDrawNoTerm(k, s) {
  if (!$('#kNoTerm')) delete sig.knoterm;
  const app = s.kind === 'codex' && !s.proc, busy = KV.take === k.id, where = originT(s.origin || '');
  draw('knoterm', [k.id, s.origin, s.kind, !!s.proc, s.state, backOwn(s), busy, LANG], () => {
    $('#tabBody').innerHTML = `<div class="knt" id="kNoTerm"><h3>${tt('这条会话没有能在这里打开的终端', 'This session has no terminal that can be opened here')}</h3>
      <p>${app ? tt('它是在 Codex 桌面应用里开的，一直在那个应用里跑，不在终端里。', 'It was started in the Codex desktop app and runs inside that app, not in a terminal.')
        : esc(tt(`它跑在${where || '一个终端窗口'}里，不在 Zellij 或 tmux 里，页面接不进去。`, `It runs in ${where ? where.charAt(0).toLowerCase() + where.slice(1) : 'a terminal window'}, outside Zellij and tmux, where the page cannot get in.`))}
        ${tt('在这里仍然能看它的对话；发给它的话会放进它的信箱，它下一步才看到。', 'Its conversation can still be read here; words sent to it go to its mailbox, and it sees them at its next step.')}</p>
      <p>${app ? tt('要在终端里用它：把它搬过来，会在 Sturnus 的终端里用 codex resume 接上同一段对话。搬过来以后只在一处接着说（这里，或者 Codex 应用）：两边同时用，记录会混在一起。', 'To use it in a terminal: bring it here, and a Sturnus terminal goes on with the same conversation by codex resume. After that, go on in one place only (here, or the Codex app): used in both, the record gets mixed.')
        : tt('要在这里用它的终端：把它搬过来。会先结束它现在的进程，再在 Sturnus 的终端里接上同一段对话。', 'To use its terminal here: bring it here. Its present process is ended first, then a Sturnus terminal goes on with the same conversation.')}</p>
      <button class="btn primary" data-ktake ${busy || s.state === 'working' ? 'disabled' : ''}>${I.term}${busy ? tt('正在搬……', 'Bringing it here…') : tt('搬到这里的终端', 'Bring it to a terminal here')}</button>
      ${s.state === 'working' ? `<p class="hint">${tt('它正在工作：等它停下来再搬。', 'It is at work: bring it here once it has come to rest.')}</p>` : backOwn(s) ? `<p class="hint">${esc(tt(`它后台还有 ${backOwn(s)} 项在跑：现在搬，它们会一起结束。`, `${backOwn(s)} of what it started still run in the background: bring it here now, and they end with it.`))}</p>` : ''}</div>`;
  });
}
function kDrawKept() {
  const k = kOf(route.kept), f = KV.full[route.kept];
  if (!k) {
    if (!f || (!f.missing && !f.kept)) kFull(route.kept);
    draw('khead', ['none', f && f.missing], () => {
      $('#kpHead').innerHTML = `<div class="kh-l"><h1>${f && f.missing ? tt('找不到这条会话', 'Session not found') : tt('读取中……', 'Loading…')}</h1></div>`; $('#tabBody').innerHTML = f && f.missing ? `<div class="s-body"><a class="btn" href="#/">${I.back}${tt('回到首页', 'Back to the first page')}</a></div>` : '';
      if (f && f.missing) { $('#kpFoot').innerHTML = $('#kpInfo').innerHTML = ''; KV.none = route.kept; }
    });
    return;
  }
  if (KV.none) { const was = KV.none; KV.none = ''; if (was === k.id) return buildAnew(route); }  // (there after all: its page anew)
  kFull(k.id, k);
  kSeen(k);
  const s = kLive(k), up = s && !s.starting, past = up ? null : kPast(k), tab = up ? route.tab : past && route.tab === 'overview' ? 'overview' : 'chat';
  route.id = s ? s.id : past ? past.id : '';
  $('#kp').className = `kp tab-${tab}${kInfoOn() ? '' : ' no-info'}`;
  kDrawHead(k, s, tab);
  if (kNarrow.matches && KV.over) $('#kp').style.setProperty('--kover-top', $('#kpHead').offsetHeight + 'px');  // (over the page, under its head: what opened it stays in reach)
  if (tab === 'chat') kDrawChat(k, s);
  else if (tab === 'overview') kDrawOver(k, up ? s : past, up);
  else if (tab === 'term') (s.loc ? drawTerm(s) : kDrawNoTerm(k, s));
  else drawMsgs(s);
  kDrawFoot(k, s, tab);
  kDrawInfo(k, s);
}
// (a phone: a session that does not run now: its conversation, and the way to go on with it)
function kBuildRest() {
  KV.chatAt = 0;
  $('#view').innerHTML = `<div class="ph-sess"><div class="ph-head" id="phHead"></div><div class="ph-scroll" id="sess"><div id="tabBody"></div></div><div class="ph-reply" id="phRest" hidden></div></div>`;
}
function kDrawRest() {
  const k = kOf(route.kept), f = KV.full[route.kept];
  $('#crumbs').innerHTML = `${I.chev}<b>${k ? esc(kTitle(k)) : ''}</b>`;
  if (!k) {
    if (!f || (!f.missing && !f.kept)) kFull(route.kept);
    draw('phhead', ['none', f && f.missing], () => { $('#phHead').innerHTML = `<div class="ph-hrow">${plUp([['#/', tt('总览', 'Overview')]])}</div><div class="ph-id"><h1>${f && f.missing ? tt('找不到这条会话', 'Session not found') : tt('读取中……', 'Loading…')}</h1></div>`; });
    return;
  }
  kFull(k.id, k); kSeen(k);
  draw('phhead', [k.id, kTitle(k), k.archived, k.at && ago(k.at), plUpOf(k), LANG], () => {
    $('#phHead').innerHTML = `<div class="ph-hrow">${plUp(plUpOf(k))}</div><div class="ph-id ${esc(k.kind)}">${mark(k.kind, 'stopped', 'lg')}<div class="ph-t"><h1>${esc(kTitle(k))}</h1><span>${k.archived ? tt('已归档', 'Archived') : tt('已停止', 'Stopped')}${k.at ? ' · ' + ago(k.at) : ''}</span></div></div>`;
  });
  draw('phrest', [k.id, k.archived, kLone(k), LANG], () => {  // (what is written in it stays while the rest of the page is drawn anew)
    const el = $('#phRest');
    el.hidden = !k.archived && kLone(k);
    el.innerHTML = k.archived ? `<div class="ph-hint"><span>${tt('已经归档。取消归档后可以继续', 'Archived. Unarchive it to go on')}</span><button type="button" class="chip" data-kdo="unarchive" data-kid="${esc(k.id)}">${tt('取消归档', 'Unarchive')}</button></div>`
      : `<div class="ph-hint"><span>${tt('它停着。写一句，或者直接按发送，就接着做', 'At rest. Send words, or none, and it goes on')}</span></div><div class="ph-line"><textarea id="kText" data-words="s:${esc(k.id)}" rows="1" placeholder="${tt('写下一步……', 'What is next…')}" aria-label="${tt('对这条会话说话', 'Words for this session')}"></textarea><button type="button" class="ph-send" data-kresume="say" data-kid="${esc(k.id)}" aria-label="${tt('发送并继续', 'Send and go on')}">${I.arrow}</button></div>`;
    wordsFill(el);
  });
  kDrawChat(k, null);
}
// (a stopped session's report and timeline were kept under its last conversation: a row to read them by, when there is either)
function kPast(k) {
  const id = k && k.conv ? `${k.kind}:${k.conv}` : '';
  return id && ((S.reports || {})[id] || (S.stories || {})[id]) ? { id, kind: k.kind, name: k.name || '', title: kTitle(k), state: 'ended', past: true } : null;
}
// (a session at a glance, on one page: what it is doing, its report, what was settled by topic, its timeline. What it
// is and where it runs are beside it, under About it; words for it go from its conversation)
function kRepHtml(s, rep, live) {
  const r = rep && rep.r, busy = (S.reporting || []).includes(s.id);
  const list = (h, xs) => (xs && xs.length ? `<h5>${h}</h5><ul>${xs.map(x => `<li>${mdInline(x)}</li>`).join('')}</ul>` : '');
  return `<div class="panel rep kov-rep"><h4>${tt('报告', 'Report')}<span class="r">${rep && rep.at ? `<span class="hint">${t('{t}前更新', { t: ago(rep.at) })}</span>` : ''}
      ${live ? `<button class="btn" data-report="${esc(s.id)}" ${busy ? 'disabled' : ''}>${busy ? t('正在写…') : r ? t('更新') : t('写报告')}</button>` : ''}</span></h4>
    ${r ? `${r.goal ? `<p class="goal">${mdInline(r.goal)}</p>` : ''}${list(t('做成了'), r.done)}${r.now ? `<h5>${t('现在')}</h5><p>${mdInline(r.now)}</p>` : ''}${list(t('接下来'), r.next)}
        ${r.refs && r.refs.length ? `<h5>${t('产出')}</h5><div class="refs">${r.refs.map(refChip).join('')}</div>` : ''}`
      : `<p class="hint">${busy ? t('正在读它的对话，大约半分钟。') : live ? tt('还没有报告。点「写报告」，会读它的对话写一份：目标、做成了什么、现在到哪了、接下来做什么。', 'No report yet. Write one reads its conversation and says what it is for, what got done, where it stands and what is next.') : t('还没有报告。')}</p>`}</div>`;
}
function kDrawOver(k, s, live) {
  const st = storyOf(s), rep = (S.reports || {})[s.id], now = live ? s.summary : k.note;
  draw('tab', ['over', k.id, s.id, live, now, live && s.summary_at && Math.floor(s.summary_at / 30), rep && rep.at, S.reporting, S.storying, st && [st.at, st.left, st.busy, st.asked, st.loading], tlAll, tick(), LANG], () => {
    $('#tabBody').innerHTML = `<div class="s-body kov">
      ${now ? `<div class="kov-now"><b>${live ? tt('现在在做', 'Doing now') : tt('停下时在做', 'Doing when it stopped')}</b><p>${esc(now)}</p>${live && s.summary_at ? `<time>${t('总结于 {t}前', { t: ago(s.summary_at) })}</time>` : ''}</div>` : ''}
      <div class="kov-grid"><div class="kov-a">${kRepHtml(s, rep, live)}</div><div class="kov-b">${decPanel(s, st, true)}</div><div class="kov-c">${timeline(s, st)}</div></div></div>`;
  });
  const el = wantTurn && $('#turn-' + wantTurn);
  if (el) { el.scrollIntoView({ block: 'center' }); el.classList.add('flash'); wantTurn = 0; }
}
// (the model a session runs on, said the way its maker says it: claude-fable-5-2 is Fable 5.2; any other name stays as it is)
const kModelName = id => { const m = String(id || '').match(/^claude-([a-z]+)-(\d+)(?:-(\d{1,2}))?(?:-\d{6,8})?(\[1m\])?$/); return m ? `${m[1][0].toUpperCase()}${m[1].slice(1)} ${m[2]}${m[3] ? '.' + m[3] : ''}${m[4] ? ' 1M' : ''}` : String(id || ''); };
const kFast = md => ['fast', 'priority'].includes((md || {}).speed);
// (which project a session belongs to: the projects the listed sessions are on, the one it is on now marked; and,
// where the person put it there themselves, the way back to what its work says)
function kPlaceMenu(k) {
  const all = kProjects(k.space), cur = k.matter ? k.matter.id : '';
  return `<div class="ks-menu kplace-menu" role="menu" aria-label="${tt('这条会话算哪个项目的', 'Which project this session belongs to')}">
    <div class="ks-mh">${tt('这条会话算哪个项目的', 'Which project this session belongs to')}</div>${all.length ? all.map(m => `<button role="menuitemradio" aria-checked="${m.id === cur}" data-kplaceto="${esc(m.id)}" title="${esc(m.id === cur && !k.matter.put ? tt('现在是按它做的事自动判断的；点一下，把整条会话固定在这个项目上', 'Judged from its work for now; click to keep the whole session on this project') : m.title)}"><span class="nm">${esc(m.title)}</span>${m.id === cur ? I.check : ''}</button>`).join('') : `<p class="hint">${tt('还没有哪条会话在做某个项目。', 'No session works on a project yet.')}</p>`}
    ${k.matter && k.matter.put ? `<hr><button role="menuitem" data-kplaceto="">${tt('交回自动判断', 'Back to what its work says')}</button>` : ''}</div>`;
}
// (the choice of a session's model, effort and speed, kModelMenu: agents.js)
// ---------- the account a session runs on: who it is signed in as, how much of its limits is used, the agent's version ----------
// (all of it read by the deck from the agents' own files; a window whose time has come has started anew and is not shown)
const kAcct = k => (S.accounts || {})[k.acct || k.kind] || null;
const acctLv = p => p >= 90 ? 'bad' : p >= 75 ? 'warn' : '';
const acctWins = a => ((a && a.limits) || []).filter(w => !w.resets || w.resets * 1000 > Date.now());
const acctSig = (k, a = kAcct(k)) => a && [a.who, a.plan, a.at, a.latest, a.tap, (k.model || {}).ver, acctWins(a).map(w => [w.k, Math.round(w.pct), w.resets])];
function acctRing(wins) {  // (two windows: the longer one outside, the shorter inside; one: a single ring; none known: an empty one)
  const ws = wins.slice().sort((x, y) => y.mins - x.mins).slice(0, 2), R = ws.length > 1 ? [6.7, 3.4] : [6.2];
  const arc = (r, w) => { const L = 2 * Math.PI * r, p = w ? Math.max(0, Math.min(100, w.pct)) : 0; return `<circle class="tr" cx="8" cy="8" r="${r}"></circle>${p ? `<circle class="v ${acctLv(p)}" cx="8" cy="8" r="${r}" stroke-dasharray="${(L * p / 100).toFixed(2)} ${L.toFixed(2)}"></circle>` : ''}`; };
  return `<svg class="acct-ring" viewBox="0 0 16 16" aria-hidden="true">${R.map((r, i) => arc(r, ws[i])).join('')}</svg>`;
}
const acctName = w => ({ '5h': tt('5 小时额度', '5-hour limit'), '7d': tt('7 天额度', '7-day limit') })[w.k] || tt(`${w.k} 额度`, `${w.k} limit`);
function acctWhen(w) {  // (when a window starts anew: in how long within a day, else the day and the hour)
  if (!w.resets) return '';
  const left = w.resets - Date.now() / 1000, d = new Date(w.resets * 1000), hm = String(d.getHours()).padStart(2, '0') + ':' + String(d.getMinutes()).padStart(2, '0');
  if (left < 86400) { const h = Math.floor(left / 3600), m = Math.max(1, Math.round(left % 3600 / 60)); return h ? tt(`${h} 小时 ${m} 分后重置`, `starts anew in ${h} h ${m} min`) : tt(`${m} 分钟后重置`, `starts anew in ${m} min`); }
  return left < 7 * 86400 ? tt(`${['周日', '周一', '周二', '周三', '周四', '周五', '周六'][d.getDay()]} ${hm} 重置`, `starts anew ${['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat'][d.getDay()]} ${hm}`)
    : tt(`${d.getMonth() + 1}月${d.getDate()}日 ${hm} 重置`, `starts anew ${d.getMonth() + 1}/${d.getDate()} ${hm}`);
}
const verNewer = (a, b) => { const p = v => String(v || '').split('.').map(n => parseInt(n, 10) || 0), x = p(a), y = p(b); for (let i = 0; i < 3; i++) if ((x[i] || 0) !== (y[i] || 0)) return (x[i] || 0) > (y[i] || 0); return false; };
function acctBody(k) {
  const a = kAcct(k), wins = acctWins(a), ver = (k.model || {}).ver || '';
  const bar = w => `<span class="acct-bar"><i class="${acctLv(w.pct)}" style="width:${Math.max(0, Math.min(100, w.pct))}%"></i></span>`;
  const none = a.kind !== 'claude' ? tt('还没有读到额度：这个账号的 Codex 回复一次后就有。', 'No limits read yet: they are there once Codex has answered on this account.')
    : a.tap === 'on' ? tt('还没有读到额度：这个账号的 Claude Code 回复一次后就有。', 'No limits read yet: they are there once Claude Code has answered on this account.')
    : a.tap === 'off' ? tt('还没有读到额度。Claude Code 只把它交给状态栏：重新运行一次 sturnus install，就会接在你的状态栏前面，状态栏显示的不变。', 'No limits read yet. Claude Code gives them to its status line only: run sturnus install again, and they are noted in front of your status line, which shows what it showed.')
    : tt('读不到额度：Claude Code 只把它交给状态栏，而这里没有配置状态栏。在它的设置里把 statusLine 的命令设成 amail statusline 就有了。', 'The limits cannot be read: Claude Code gives them to its status line only, and none is set here. Set the statusLine command to amail statusline in its settings, and they are there.');
  return `<div class="acct-who">${mark(a.kind, '', 'xs')}<b title="${esc(a.name && a.who ? a.name + ' · ' + a.who : a.who || a.name)}">${esc(a.who || a.name || tt('已登录', 'Signed in'))}</b>${a.plan ? `<span class="acct-plan">${esc(a.plan)}</span>` : ''}</div>
    <div class="acct-lims">${wins.length ? wins.map(w => `<div class="acct-lim"><div class="top"><span>${acctName(w)}</span><b class="${acctLv(w.pct)}">${Math.round(w.pct)}%</b></div>${bar(w)}<div class="when">${esc(acctWhen(w))}</div></div>`).join('') : `<p class="acct-none">${none}</p>`}</div>
    ${ver || a.latest ? `<div class="acct-ver"><div class="l"><span>${esc(FULL[a.kind] || a.kind)}</span><span class="mono">${esc(ver || a.latest)}</span></div>${ver && a.latest && verNewer(a.latest, ver) ? `<div class="up">${tt(`已装 ${a.latest}，重开会话后用上`, `${a.latest} is installed, and runs once the session is started again`)}</div>` : ''}</div>` : ''}
    ${wins.length && a.at ? `<div class="acct-src">${a.src === 'statusline' ? tt('额度来自 Claude Code 的状态栏', 'Limits as Claude Code’s status line was told') : tt('额度来自 Codex 的对话文件', 'Limits as Codex’s conversation files say')} · ${esc(agoT(a.at))}</div>` : ''}`;
}
// ---------- the agents on this machine: which are here, who each is signed in as, its plan, how much of it is used, what it cost ----------
// (all of it as the deck read it from the agents' own files: S.agents, S.accounts; how many of its sessions run is counted here)
function kAgents() {
  const live = (S.sessions || []).filter(x => !['gone', 'ended'].includes(x.state) && !x.sub && !x.unknown);
  return (S.agents || []).map(g => {
    const mine = live.filter(x => x.kind === g.kind);
    const accts = Object.entries(S.accounts || {}).filter(([, a]) => a && a.kind === g.kind).map(([key, a]) => ({ ...a, key, wins: acctWins(a), running: mine.filter(x => (x.acct || x.kind) === key).length }));
    return { ...g, accts, running: mine.length, working: mine.filter(x => x.state === 'working' || x.busy_back).length };
  });
}
// (the window used most of all, of any account: what a small mark of it shows)
function kAgentsTop() { let top = null; for (const g of kAgents()) for (const a of g.accts) for (const w of a.wins) if (!top || w.pct > top.pct) top = { ...w, kind: g.kind }; return top; }
const kAgentsSig = () => [kAgents().map(g => [g.kind, g.here, g.version, g.running, g.working, g.accts.map(a => [a.key, a.who, a.plan, a.signed, a.tap, a.at, a.running, a.cost && [a.cost.today, a.cost.week, a.cost.month], a.wins.map(w => [w.k, Math.round(w.pct), w.resets])])]), Math.floor(Date.now() / 60000), LANG];
const usd = v => '$' + (Number(v) || 0).toFixed(2);
function kAgentsHtml(up) {  // (up: with each program's update, on the page of the agents)
  const bar = w => `<span class="acct-bar"><i class="${acctLv(w.pct)}" style="width:${Math.max(0, Math.min(100, w.pct))}%"></i></span>`;
  const runs = (n, w) => n ? tt(`${n} 条会话在跑${w ? `，${w} 条在干活` : ''}`, `${n} session${n > 1 ? 's' : ''} running${w ? `, ${w} at work` : ''}`) : tt('没有会话在跑', 'no session running');
  const account = (g, a) => {
    const none = g.kind !== 'claude' ? tt('还没有读到额度：这个账号的 Codex 回复一次后就有。', 'No limits read yet: they are there once Codex has answered on this account.')
      : !a.signed ? tt('没有订阅额度可读：这里的 Claude Code 没有登录账号（用的是 API key 或别的入口）。', 'No plan limits to read: Claude Code is not signed in to an account here (it runs by an API key, or by another way in).')
      : a.tap === 'on' ? tt('还没有读到额度：这个账号的 Claude Code 回复一次后就有。', 'No limits read yet: they are there once Claude Code has answered on this account.')
      : tt('读不到额度：Claude Code 只把它交给状态栏。重新运行一次 sturnus install 就会接上。', 'The limits cannot be read: Claude Code gives them to its status line only. Run sturnus install again to have them noted.');
    const cost = g.kind === 'claude'
      ? (a.cost ? `<div class="ag-cost"><span>${a.signed ? tt('按 API 标价折算', 'At API list price') : tt('API 费用（按标价估算）', 'API cost (estimated at list price)')}</span><b>${tt('今天', 'today')} ${usd(a.cost.today)}</b><b>${tt('近 7 天', '7 days')} ${usd(a.cost.week)}</b><b>${tt('近 30 天', '30 days')} ${usd(a.cost.month)}</b></div>${a.signed ? `<p class="ag-note">${tt('订阅不按这个收费；这是同样的用量按 API 价格算下来的数，由 Claude Code 自己估算，从这一版装上起开始记。', 'A subscription is not billed this: it is what the same use would cost at API prices, as Claude Code itself estimates it, noted from the day this version was installed.')}</p>` : ''}`
        : `<p class="ag-note">${tt('费用还没有记录：Claude Code 的状态栏刷新后开始记（从这一版装上起）。', 'No cost noted yet: it is noted once Claude Code’s status line is drawn again (from the day this version was installed).')}</p>`)
      : `<p class="ag-note">${tt('Codex 自己不给出费用数字，这里只有额度用量。', 'Codex gives no figure of cost itself: only how much of its limits is used.')}</p>`;
    return `<div class="ag-a"><div class="acct-who"><b title="${esc(a.name && a.who ? a.name + ' · ' + a.who : a.who || a.name)}">${esc(a.who || a.name || (a.signed ? tt('已登录', 'Signed in') : tt('没有登录账号', 'No account signed in')))}</b>${a.plan ? `<span class="acct-plan">${esc(a.plan)}</span>` : ''}</div>
      <div class="acct-lims">${a.wins.length ? a.wins.map(w => `<div class="acct-lim"><div class="top"><span>${acctName(w)}</span><b class="${acctLv(w.pct)}">${Math.round(w.pct)}%</b></div>${bar(w)}<div class="when">${esc(acctWhen(w))}</div></div>`).join('') : `<p class="acct-none">${none}</p>`}</div>
      ${cost}${a.wins.length && a.at ? `<div class="acct-src">${a.src === 'statusline' ? tt('额度来自 Claude Code 的状态栏', 'Limits as Claude Code’s status line was told') : tt('额度来自 Codex 的对话文件', 'Limits as Codex’s conversation files say')} · ${esc(agoT(a.at))}</div>` : ''}</div>`;
  };
  return kAgents().map(g => { const line = up ? agUpHtml(g, g.running ? tt(`${g.running} 条在跑${g.working ? `，${g.working} 条干活` : ''}`, `${g.running} running${g.working ? `, ${g.working} at work` : ''}`) : runs(0)) : ''; return `<section class="ag${g.here ? '' : ' off'}"><header>${FULL[g.kind] ? mark(g.kind, '', 'xs') : '<i class="ag-dot"></i>'}<b>${esc(g.name)}</b>${g.version ? `<span class="mono">${esc(g.version)}</span>` : ''}${line ? '' : `<small>${g.here ? (FULL[g.kind] ? runs(g.running, g.working) : tt('装着', 'installed')) : tt('这台机器上没有装', 'not installed on this machine')}</small>`}</header>${line}
    ${!g.here ? '' : g.accts.length ? g.accts.map(a => account(g, a)).join('')
      : g.kind === 'pi' ? `<p class="ag-note">${tt('Sturnus 不跟踪它的会话；在 设置 → 助手与模型 里可以选它做摘要等模型的来源。它的账号和用量这里读不到。', 'Sturnus does not follow its sessions; it can be chosen as the source of a model in Settings → Assistant & models. Its account and use cannot be read here.')}</p>`
      : `<p class="ag-note">${tt('装着，还没有登录账号（或者读不到它的登录信息）。', 'Installed, with no account signed in (or its sign-in cannot be read).')}</p>`}</section>`; }).join('')
    || `<p class="ag-note">${tt('还没有读到这台机器上的 agent。', 'The agents on this machine have not been read yet.')}</p>`;
}
// (the page of the agents, kBuildAgents and kDrawAgents: agents.js)
function acctChip(k) {  // (beside the model: a ring; the number too once a window is three quarters used)
  const a = kAcct(k);
  if (!a) return '';
  const wins = acctWins(a), top = wins.slice().sort((x, y) => y.pct - x.pct)[0], lv = top ? acctLv(top.pct) : '';
  const say = wins.length ? wins.map(w => `${acctName(w)} ${Math.round(w.pct)}%`).join(' · ') : tt('账号与用量', 'Account and limits');
  return `<button class="kh-acct ${lv}" data-kacct aria-haspopup="dialog" aria-expanded="${!!KV.acct}" title="${esc(say)}" aria-label="${esc(tt('账号与用量', 'Account and limits') + (wins.length ? '：' + say : ''))}">${acctRing(wins)}${lv ? `<span>${esc(top.k)} ${Math.round(top.pct)}%</span>` : ''}</button>`;
}
// (how the setup command run before its agent failed, or that it ran past its bound and was ended: one line, in the
// page's language, its command cut to a line)
function kSetupSaid(su) {
  const cmd = String(su.cmd || ''), line = cmd.length > 120 ? cmd.slice(0, 120) + '…' : cmd;
  return su.late ? tt(`准备命令跑了超过 ${su.late} 分钟，被结束了，agent 没有开始：${line}`, `The setup command ran more than ${su.late} minutes and was ended; the agent did not start: ${line}`)
    : tt(`准备命令以 ${su.code} 结束：${line}`, `The setup command ended with ${su.code}: ${line}`);
}
// (a session of an agent there is no more, Cursor's that an earlier version kept: read as any other, and gone on with by
// another agent)
// (the panel beside a session: open or shut by the person's choice, kept; on a window too narrow for it, it comes over
// the page when asked for, and goes at a click beside it)
const kNarrow = matchMedia('(max-width: 1040px)');
const kInfoOn = () => (kNarrow.matches ? !!KV.over : KV.info);
const kLone = k => !!k.kind && !FULL[k.kind];
function kDrawHead(k, s, tab) {
  if ((document.activeElement && document.activeElement.id === 'kTitle') || plBusy()) return;
  const [st, label] = kStand(k), sp = kSpace(k.space), up = s && !s.starting, past = !up && !!kPast(k);
  if (sp) PL.space = sp.id;  // (the workspace one is in: a project that is in several is shown as this one's)
  const way = plLine({ at: 'session', space: sp, proj: plOfKept(k), kept: k }, KV.rename === k.id ? `<input class="field" id="kTitle" data-words="n:${esc(k.id)}" aria-label="${tt('会话的名字', 'Session title')}" placeholder="${tt('留空：回到自动起的名字', 'Empty: back to the name it is given')}">` : `<h1 data-krename title="${tt('点一下改名', 'Click to rename')}">${esc(kTitle(k))}</h1>`);
  const md = k.model || {}, su = ((KV.full[k.id] || {}).kept || {}).setup;
  draw('khead', [k.id, kTitle(k), st, label, k.pinned, k.archived, tab, up, past, sp && [sp.id, sp.name], k.kind, k.folder, k.branch, kBy(k), kAfter(k), way, kInfoOn(), backN(s), KV.pane, KV.menu, KV.rename, [md.model, md.effort, md.speed], KV.model, KV.model && [s && sayHow(s), AG.j && [AG.j.old, AG.j.cannot, agModels(k.kind).length]], k.moving, acctSig(k), KV.acct, KV.acct && Math.floor(Date.now() / 60000), su && [su.code, su.cmd, su.late], LANG, kStopLine(s), s && s.stop && s.stop.cancel], () => {
    // (the conversation and the terminal are what a session is opened for; its overview and its messages are called up from
    // ···, and stand beside those two while one of them is what is open)
    const all = up ? [['chat', tt('对话', 'Conversation')], ['term', tt('终端', 'Terminal')], ['overview', tt('概览', 'Overview')], ['msgs', tt('消息', 'Messages')]]
      : past ? [['chat', tt('对话', 'Conversation')], ['overview', tt('概览', 'Overview')]] : [];
    const aside = all.filter(([x]) => x === 'overview' || x === 'msgs'), tabs = all.filter(x => !aside.includes(x) || x[0] === tab);
    plStrip($('#kpHead'), () => { $('#kpHead').innerHTML = `<div class="kh-l">${way}
        <div class="sub">${mark(k.kind, '', 'xs')}<span>${esc(FULL[k.kind] || k.kind)}</span>${md.model ? `<button class="kh-model" data-kmodel aria-haspopup="menu" aria-expanded="${!!KV.model}" title="${tt('它用的模型、思考强度和速度；点开可以换', 'Its model, effort and speed; open to change them')}">${esc(kModelName(md.model))}${md.effort ? `<em>${esc(md.effort)}</em>` : ''}${kFast(md) ? `<em class="fast">↯ ${tt('快速', 'fast')}</em>` : ''}${chev(true)}</button>` : ''}${acctChip(k)}${kBy(k) ? `<i>·</i><span>${esc(kBy(k))}</span>` : ''}<i>·</i><span class="mono kh-where" title="${esc(k.show)}">${esc(folder(k.folder))}${k.branch ? ' / ' + esc(k.branch) : ''}</span></div>${kStopLine(s) ? `<div class="kh-stop ${esc(s.stop.kind)}" role="status"><span title="${esc(s.stop.text || '')}">${esc(kStopLine(s))}</span>${s.stop.cancel ? `<button type="button" class="kh-stop-no" data-kgoon="${esc(s.id)}" data-kgoonat="${esc(String(s.stop.at))}">${tt('不继续', 'Don’t continue')}</button>` : ''}</div>` : ''}${agHeadLine(k)}${su ? `<div class="kh-setup">${esc(kSetupSaid(su))}</div>` : ''}${KV.model && md.model ? kModelMenu(k, s, md) : ''}${KV.acct && kAcct(k) ? `<div class="acct-card" role="dialog" aria-label="${tt('账号与用量', 'Account and limits')}">${acctBody(k)}</div>` : ''}</div>
      <div class="r"><span class="kchip ${st}"><i></i>${esc(k.archived ? tt('已归档', 'Archived') : label)}</span>
        ${backN(s) ? `<button class="kback${kInfoOn() && KV.pane === 'back' ? ' on' : ''}" data-kback title="${tt('后台在跑的命令、子 agent，和它在等的会话：点开看', 'Commands and sub-agents running in the background, and sessions it waits for: click to see them')}">${KI.watch}${tt('后台', 'Background')}<b>${backN(s)}</b></button>` : ''}
        ${!s && !k.archived ? `<button class="btn primary" ${kLone(k) ? 'data-khand' : 'data-kresume'}>${KI.play}${kLone(k) ? tt('换 agent 接着做', 'Go on with another agent') : tt('继续', 'Go on')}</button>` : ''}
        ${tabs.length > 1 ? `<nav class="seg ktabs">${tabs.map(([x, l]) => `<a href="${kHref(k)}${x === 'chat' ? '' : '/' + x}" class="${tab === x ? 'on' : ''}">${l}</a>`).join('')}</nav>` : ''}
        <button class="ks-ib${k.pinned ? ' on' : ''}" data-kpin aria-pressed="${!!k.pinned}" title="${k.pinned ? tt('取消置顶', 'Unpin') : tt('置顶', 'Pin')}" aria-label="${k.pinned ? tt('取消置顶', 'Unpin') : tt('置顶', 'Pin')}">${KI.pin}</button>
        <button class="ks-ib${kInfoOn() ? ' on' : ''}" data-kinfo aria-pressed="${kInfoOn()}" title="${tt('会话信息', 'About this session')}" aria-label="${tt('会话信息', 'About this session')}">${I.panel}</button>
        <div class="kmenu"><button class="ks-ib" data-kmenu aria-expanded="${KV.menu}" title="${tt('更多', 'More')}" aria-label="${tt('更多', 'More')}">${KI.dots}</button>${KV.menu ? `<div class="kmenu-list" role="menu">
          ${aside.length ? `${aside.map(([x, l]) => `<a role="menuitem" href="${kHref(k)}/${x}"${x === tab ? ' class="on" aria-current="page"' : ''}>${l}</a>`).join('')}<hr>` : ''}
          <button role="menuitem" data-krename>${tt('改名', 'Rename')}</button>
          ${up ? `<button role="menuitem" data-kdo="stop">${tt('停止（终端里的 agent 会结束）', 'Stop (its agent ends)')}</button>` : ''}
${k.archived || (s && s.starting) ? '' : `<button role="menuitem" data-khand>${s ? tt('另开一条会话接着做…', 'Another session goes on from here…') : tt('换一个 agent 继续…', 'Go on with another agent…')}</button>`}
          <button role="menuitem" data-kdo="${k.archived ? 'unarchive' : 'archive'}">${k.archived ? tt('取消归档', 'Unarchive') : tt('归档', 'Archive')}</button>
          ${k.archived ? `<button role="menuitem" class="bad" data-kdo="delete">${tt('删除', 'Delete')}</button>` : ''}</div>` : ''}</div></div>`; });
    wordsFill($('#kpHead'));
    if (KV.renameNew && $('#kTitle')) { KV.renameNew = false; $('#kTitle').focus(); $('#kTitle').select(); }
  });
}
// (a line across the conversation where the session's terminal changed, and where another conversation began)
function kTermLine(terms, i) {
  const t0 = terms[i], prev = terms[i - 1];
  return `<div class="kdiv"><span><b>${tt('换了终端', 'Another terminal')}</b>${esc(kDay(t0.began))}${prev && prev.why ? esc(tt(`，${KWHY[prev.why] ? KWHY[prev.why][0] : prev.why}`, `, ${KWHY[prev.why] ? KWHY[prev.why][1] : prev.why}`)) : ''}${tt(`；在第 ${t0.n} 个终端（${kMux(t0)}）里接着做`, `; going on in terminal ${t0.n} (${kMux(t0)})`)}</span></div>`;
}
function kSegLine(seg) {
  if (!seg || !['clear', 'handover'].includes(seg.how)) return '';
  return `<div class="kdiv"><span>${seg.how === 'clear' ? `<b>${tt('清空了对话', 'Conversation cleared')}</b>${tt('上面的不再在它的上下文里，记录都还在', 'What is above is out of its context; the record is all here')}` : `<b>${esc(tt(`换成 ${FULL[seg.kind] || seg.kind} 继续`, `${FULL[seg.kind] || seg.kind} takes it on`))}</b>`}</span></div>`;
}
// (a turn is what follows the person's words up to their next ones. Its last words from the agent are the answer; the
// lines of progress and the steps before them are the way there, folded into one line that says how much it was and how
// long it took. The turn it is still at stays open until it has its answer. What the person opened or shut themselves
// stays so: OPEN holds it by the turn's key.
// An agent also works without a word from the person: another session's message wakes it, a background task reports.
// Those begin no line here, so a turn is taken to have ended where it said something and then rested: half a minute
// before its next words, five minutes before its next step (it thinks for a minute or two between its words and a
// step; in the conversations kept here one step in twenty came later than that, most of them after a background
// task's notice). What it said there is an answer and stays in sight. Taken wrongly, a line of progress is shown in full.)
const KTURN_REST = { assistant: 30, steps: 300 };
// What was made to be looked at, a page or a chart (OUT), stands outside of the fold, where it came: the way is folded up to
// it and on from it.
function kTurns(nodes, working, open) {
  const out = [];
  let i = 0, t = 0;
  const edge = x => x.type === 'user' || x.type === 'line';
  const shut = (way, from, ended, live, part) => {
    if (way.length < 2) { out.push(...way.map(x => x.row)); return; }  // (one line of progress, or one run of steps, is a line already)
    const began = from || way[0].from || way[0].at || 0;
    const steps = way.reduce((n, x) => n + (x.steps || 0), 0), pics = way.reduce((n, x) => n + (x.pics || 0), 0), said = way.filter(x => x.type === 'assistant').length;
    const bits = [steps ? tt(`做了 ${steps} 步`, `${steps} step${steps > 1 ? 's' : ''}`) : '', said ? tt(`${said} 句进度`, `${said} note${said > 1 ? 's' : ''}`) : '', pics ? tt(`${pics} 张图`, `${pics} picture${pics > 1 ? 's' : ''}`) : '',
      began && ended > began ? tt(`用时 ${kSpan(Math.round(ended - began))}`, `took ${kSpan(Math.round(ended - began))}`) : ''].filter(Boolean);
    const key = (began ? `t${began}` : `i${t}`) + (part ? '-' + part : ''), held = open && open.get(key);
    out.push({ k: key, h: `<details class="kturn" data-k="${key}"><summary></summary><div class="kturn-b"></div></details>`, sum: `${chev(false)}<span>${esc(bits.join(' · '))}</span>`, def: live ? 1 : 0, on: held == null ? live : held, kids: way.map(x => x.row) });
  };
  const fold = (way, rest, asked, live) => {
    let run = [], from = (asked && asked.at) || 0, part = 0;
    for (const x of way) if (x.out) { shut(run, from, x.at || 0, false, part++); out.push(x.row); run = []; from = x.at || 0; } else run.push(x);
    shut(run, from, (rest[0] && rest[0].at) || 0, live, part);
    out.push(...rest.map(x => x.row));
    t++;
  };
  while (i < nodes.length) {
    if (edge(nodes[i])) { out.push(nodes[i++].row); continue; }
    let j = i;
    while (j < nodes.length && !edge(nodes[j])) j++;
    const run = nodes.slice(i, j), last = j === nodes.length;
    let asked = nodes[i - 1] && nodes[i - 1].type === 'user' ? nodes[i - 1] : null, from = 0;
    for (let x = 0; x < run.length; x++) {  // (each place it came to rest inside the run: a turn up to there, its answer the words before the rest)
      const next = run[x + 1], rested = run[x].type === 'assistant' && next && run[x].at && (next.from || next.at) && (next.from || next.at) - run[x].at >= (KTURN_REST[next.type] || 1e9);
      if (rested) { fold(run.slice(from, x), [run[x]], asked, false); from = x + 1; asked = null; }
    }
    const tail = run.slice(from), live = last && working;  // (the turn it is still at: all of it is the way, so far)
    let ans = -1;
    for (let x = tail.length - 1; x >= 0 && !live; x--) if (tail[x].type === 'assistant') { ans = x; break; }
    if (tail.length) fold(ans < 0 ? tail : tail.slice(0, ans), ans < 0 ? [] : tail.slice(ans), asked, live);
    i = j;
  }
  return out;
}
// (a step's tool, by the line the record has of it, `Read(/a/b)`; whether it, or a message, holds what was made to be looked at)
const kToolOf = text => (/^([A-Za-z_][\w.:-]*)\(/.exec(text || '') || [])[1] || '';
const kOutTool = text => { const name = kToolOf(text), row = name && shRow('tool', name), out = row && row.out; return out && (out === true || out(text)) ? row : null; };
const kOutSaid = text => [['mark', '\ue200', /\ue200([\w.:-]+)\ue202/g], ['dir', '{', /(?:^|[^\w:]):{1,3}([a-z][\w-]*)(?:\[[^\]\n]*\])?\{/g]].some(([by, has, re]) => text.includes(has) && [...text.matchAll(re)].some(m => (shRow(by, m[1]) || {}).out));
// (the conversation as rows for `keyed`, each known by where the record has it: a message, a run of steps, a turn's way. The
// HTML of a message is made once: PG.html)
function kChatRows(k, items, full, pg) {
  const terms = (full.terms || []).slice().sort((a, b) => a.n - b.n), segs = full.segs || [];
  const at = it => (it.at ? (typeof it.at === 'string' ? Date.parse(it.at) / 1000 : it.at) : 0);
  const id = (it, i) => (it.n == null ? `i${i}` : `${it.seg}:${it.n}`), from = it => (it.n == null || it.seg == null ? '' : ` data-from="said:${esc(k.id)}:${+it.seg}:${+it.n}" data-when="${esc(it.at || '')}"`);  // (when: read anew, another may stand in its place with the same words)
  const held = pg.html || (pg.html = new Map()), used = new Set();
  const once = (key, it, as, make) => { const mark = `${as}|${it.at}|${(it.pics || []).map(p => `${p.h} ${p.w} ${p.ht}`).join()}|${LANG}`, was = held.get(key); used.add(key); if (was && was.t === it.text && was.mark === mark) return was.h; const h = make(); held.set(key, { t: it.text, mark, h }); return h; };
  let ti = 0, seg = null, tools = [], i = 0;
  const nodes = [], put = (type, key, h, { row, ...more } = {}) => { if (h) nodes.push({ type, row: { k: key, h, ...row }, ...more }); };
  const first = items.length ? at(items[0]) : 0;
  while (ti < terms.length && (terms[ti].n === 1 || (first && terms[ti].began <= first))) ti++;  // (the first terminal changed nothing; one from before what is shown is above it)
  // (the steps between two things said are folded into one line, which says how many they were and how many pictures they showed the agent)
  // (a step can be opened to what it was given and what came of it, where its agent's own file has it)
  const step = ([it, key]) => {
    const name = from(it) && kToolOf(it.text), open = !!name && pg.steps.has(key);
    return { k: `s${key}`, h: once(`s${key}`, it, `step${open ? 1 : 0}`, () => `<div class="kst"${from(it)}>${!it.text ? '' : name ? `<button type="button" class="bub tool" data-kstep="${key}" aria-expanded="${open}">${esc(it.text)}</button>` : `<div class="bub tool">${esc(it.text)}</div>`}${picsHtml(k.id, it)}${open ? `<x-show kind="step" data-name="${esc(name)}"><span class="hint"><i class="kspin sm"></i>${tt('读这一步……', 'Reading this step…')}</span></x-show>` : ''}</div>`) };
  };
  const flush = () => {
    if (!tools.length) return;
    const steps = tools.filter(([x]) => x.text).length, pics = picsCount(tools.map(x => x[0])), key = `r${tools[0][1]}`;
    put('steps', key, `<details class="ktools" data-k="${key}"><summary></summary><div class="ktools-b"></div></details>`, { steps, pics, from: at(tools[0][0]), at: at(tools[tools.length - 1][0]),
      row: { on: pg.tools.has(key), kids: tools.map(step), sum: `${chev(false)}${steps ? tt(`做了 ${steps} 步`, `${steps} step${steps > 1 ? 's' : ''}`) : ''}${pics ? `<b class="np">${steps ? ' · ' : ''}${tt(`${pics} 张图`, `${pics} picture${pics > 1 ? 's' : ''}`)}</b>` : ''}` } });
    tools = [];
  };
  for (const it of items) {
    const a = at(it), key = id(it, i++);
    while (ti < terms.length && a && terms[ti].began <= a) { flush(); put('line', `term${terms[ti].n}`, kTermLine(terms, ti++)); }
    if (seg !== null && it.seg !== seg) { flush(); put('line', `seg${it.seg}`, kSegLine(segs.find(x => x.n === it.seg))); }
    seg = it.seg;
    if (it.who === 'tool') {
      const row = from(it) && kOutTool(it.text);
      if (!row) { tools.push([it, key]); continue; }
      flush();
      put('out', `o${key}`, once(`o${key}`, it, 'out', () => `<div class="kout"${from(it)}><x-show kind="step" data-name="${esc(kToolOf(it.text))}"><span class="hint"><i class="kspin sm"></i>${esc(shName(row))}</span><span class="bub tool">${esc(it.text)}</span></x-show>${picsHtml(k.id, it)}</div>`), { at: a, out: true });  // (its line as any step has it: in sight where it cannot be drawn)
      continue;
    }
    flush();
    put(it.who, `m${key}`, once(`m${key}`, it, `${it.who} ${it.kind || k.kind}`, () => `<div class="bub ${it.who}${it.who === 'assistant' ? ' ' + (it.kind || k.kind) : ''}"${from(it)}>${md(it.text)}${picsHtml(k.id, it)}${it.at ? `<time>${clock(it.at)}</time>` : ''}</div>`), { at: a, out: it.who === 'assistant' && kOutSaid(it.text) });
  }
  flush();
  for (const key of held.keys()) if (!used.has(key)) held.delete(key);
  while (ti < terms.length) put('line', `term${terms[ti].n}`, kTermLine(terms, ti++));
  const out = kTurns(nodes, kWorking(kLive(k)), pg.turns), last = terms[terms.length - 1];
  if (last && last.ended && !k.live) out.push({ k: 'over', h: `<div class="kdiv"><span><b>${tt('终端结束了', 'Its terminal ended')}</b>${esc(kDay(last.ended))}${tt(`，${(KWHY[last.why] || KWHY.ended)[0]}。对话都还在`, `, ${(KWHY[last.why] || KWHY.ended)[1]}. The conversation is all here`)}</span></div>` });
  return out.length ? out : [{ k: 'none', h: `<div class="hint">${k.live ? tt('还没有说过话。', 'Nothing said yet.') : tt('读不到它的对话记录。', 'Its conversation cannot be read.')}</div>` }];
}
// (what was sent from this page and the conversation does not show yet. One is let go once its words are there — once
// more often than when it was sent, so the same words said twice count — or once it has waited as long as its way takes)
const kNorm = x => String(x || '').replace(/\s+/g, ' ').trim().slice(0, 300);
const kSaidN = (items, text) => { const n = kNorm(text); return items.filter(it => it.who === 'user' && kNorm(it.text) === n).length; };
function kPending(k) {
  const items = kPage(k.id).items || [], now = Date.now();
  const list = (KV.sent[k.id] || []).filter(p => p.state === 'sending' || (kSaidN(items, p.text) <= p.seen && now - p.t < ({ queue: 900000, wait: 900000, start: 180000 }[p.how] || 45000)));
  if (list.length) KV.sent[k.id] = list; else delete KV.sent[k.id];
  return list;
}
function kSent(k, text, how, state = 'sent') {
  const p = { n: ++KV.sentN, text, how, state, t: Date.now(), seen: kSaidN(kPage(k.id).items || [], text) };
  (KV.sent[k.id] = KV.sent[k.id] || []).push(p);
  KV.chatFast = Date.now() + 30000;
  return p;
}
// (its agent is at work: said under the conversation with what it is doing and for how long, so words just sent are seen to have arrived)
const kSpan = n => (n < 60 ? tt(`${n} 秒`, `${n}s`) : n < 3600 ? tt(`${Math.floor(n / 60)} 分 ${n % 60} 秒`, `${Math.floor(n / 60)}m ${n % 60}s`) : tt(`${Math.floor(n / 3600)} 小时 ${Math.floor(n % 3600 / 60)} 分`, `${Math.floor(n / 3600)}h ${Math.floor(n % 3600 / 60)}m`));
const kWorking = s => !!s && !s.starting && s.state === 'working';
function kBackPill(s) {
  const b = backOf(s), names = s && s.state === 'idle' ? [...b.asked.map(kTitle), ...b.subs.map(a => a.task || a.type), ...b.kids.map(titleOf), ...b.jobs.map(jobName)] : [];
  if (!names.length) return '';
  const more = names.length - 2, still = !s.busy_back, only = b.asked.length === names.length;  // (only: another session works for it, and nothing else goes on)
  return `<button class="kwork kbg${still ? ' still' : ''}" data-kback title="${esc(names.join('\n'))}">${still ? '' : '<i class="kspin"></i>'}<b>${still ? tt('后台在跑', 'Running in the background') : only ? tt('这一轮答完了，在等另一个会话回答', 'This turn is over; waiting for another session’s answer') : tt('这一轮答完了，后台还在跑', 'This turn is over; still running in the background')}</b>${names.slice(0, 2).map(c => `<span class="tool">${esc(c)}</span>`).join('')}${more > 0 ? `<span>${tt(`等 ${names.length} 项`, `and ${more} more`)}</span>` : ''}</button>`;
}
function kWorkHtml(s) {
  // (its turn is over and what it started goes on: said so, with what that is, so that nobody waits for words of it)
  if (!kWorking(s)) return phone() ? '' : kBackPill(s);  // (a phone's page has no place it would open)
  const tool = s.tool && (s.tool_at || 0) > (s.tool_end || 0) ? toolName(s.tool) : '';
  return `<div class="kwork" role="status"><i class="kspin"></i><b>${tt('工作中', 'Working')}</b><span id="kWorkT" data-since="${s.since || 0}"></span>${tool ? `<span class="tool">${esc(tool)}</span>` : ''}</div>`;
}
function kWorkTick() { const el = $('#kWorkT'); if (el && +el.dataset.since) el.textContent = kSpan(Math.max(0, Math.round(Date.now() / 1000 - el.dataset.since))); }
function kChatPaint(k, stick) {
  if (route.kept !== k.id || !$('#convo') || $('#convo').of !== `kept ${k.id}`) return;
  const pg = kPage(k.id), full = (KV.full[k.id] || {}).kept || {}, items = pg.items || [], pend = kPending(k), s = kLive(k);
  if (!pg.items && !pend.length) return;  // (not read yet, and nothing to show meanwhile: the line that says so stays)
  draw('kc', [k.id, pg.sig, items.length, items.length && items[items.length - 1].text.slice(0, 60), picsCount(items), (full.terms || []).map(t => [t.n, t.ended, t.why]), (full.segs || []).length, k.live, pend.map(p => [p.n, p.state, p.how]),
    kWorking(s) && [s.since, s.tool, (s.tool_at || 0) > (s.tool_end || 0)], !kWorking(s) && kBackPill(s), pg.more, pg.moreBusy, pg.n, [...pg.steps], LANG], () => {
    const sess = $('#sess'), box = $('#convo'), first = sig.kcFirst !== k.id, atEnd = !first && kAtEnd(sess, pg), eye = first || atEnd ? null : pg.aim ? (pg.aim !== 'end' && pg.aim) || kEye(sess, box) : pg.eye && Math.abs(sess.scrollTop - pg.eye.at) < 1 ? pg.eye : kEye(sess, box);  // (by what it was read by, unless it was moved since)
    // (a turn that got its answer is folded, but not over what is being read in it)
    const read = eye && eye.way[eye.way.length - 1].el, way = read && read.closest('details.kturn');
    if (way && way.open && way.dataset.def === '1' && !kWorking(s)) pg.turns.set(way.dataset.k, true);
    // (what is shown is the last of it: the words before are a click away, and where the session begins is said once it is reached)
    const top = !items.length ? '' : pg.more ? `<div class="kmore">${pg.moreBusy ? `<span class="hint"><i class="kspin sm"></i>${tt('正在读更早的对话……', 'Reading earlier words…')}</span>` : `<button class="btn" data-kearlier>${tt('显示更早的对话', 'Show earlier words')}</button>`}</div>`
      : pg.n > 200 ? `<div class="kdiv"><span>${tt('这条会话从这里开始', 'This session begins here')}</span></div>` : '';
    const work = kWorkHtml(s), low = !!stick || (first ? pg.atEnd : atEnd);
    keyed(box, [...(top ? [{ k: 'top', h: top }] : []), ...(items.length || !pend.length ? kChatRows(k, items, full, pg) : []),
      ...pend.map(p => ({ k: `p${p.n}`, h: `<div class="bub user pend${p.state === 'sending' ? ' going' : ''}">${md(p.text)}<time>${p.state === 'sending' ? '<i class="kspin sm"></i>' : ''}${esc(tt(...KSENT[p.state === 'sending' ? 'sending' : p.how] || KSENT.type))}</time></div>` })), ...(work ? [{ k: 'work', h: work }] : [])]);
    kWorkTick();
    if (pg.hold != null && !pg.moreBusy) { sess.scrollTop = Math.max(0, sess.scrollHeight - pg.hold); pg.hold = pg.aim = null; sig.kcFirst = k.id; pg.eye = kEye(sess, box); }  // (earlier words came in above: what was being read stays where it was)
    else {
      if (first) { sig.kcFirst = k.id; pg.aim = null; if (!low) sess.scrollTop = pg.top; }  // (back where it was left, or at its end)
      kAim(sess, pg, low ? 'end' : first ? pg.eye : eye);
    }
    shAgain(box);
    shNow(box, sess);
    kAim(sess, pg, pg.aim || pg.eye);
    if (!pg.aim && !(pg.eye && pg.eye.way[pg.eye.way.length - 1].el)) pg.eye = kEye(sess, box);  // (what was read is not there any more, or was nothing yet)
  });
}

// ---------- where one is in a conversation ----------
// What is drawn after its words are there changes how long it is. One that was put at its end is kept there; where the person
// has moved it, it stays by what is read. AIM is where it is to be: 'end', or by something that was read, for as long as the
// page is too short to get there; null where it is simply left to the person. PUT is how far down it was put for that. The
// browser tells of a move later, when the page may have changed again: it is the person's only when it is further up. AWAY:
// the person went up from its end, be it by a line: that is no place to be taken from, until they are at its end again.
function kAim(sess, pg, aim) {
  if (!aim) return;
  let short = false;
  if (aim === 'end') { sess.scrollTop = sess.scrollHeight; pg.away = false; }
  else {
    const by = kEyeBy(sess, aim);
    if (Math.abs(by) >= 1) { sess.scrollTop += by; short = Math.abs(kEyeBy(sess, aim)) >= 1; }
    pg.eye = aim; aim.at = sess.scrollTop;
  }
  pg.put = sess.scrollTop;
  pg.aim = aim === 'end' || short ? aim : null;
}
const kBelow = sess => sess.scrollHeight - sess.scrollTop - sess.clientHeight;
const kAtEnd = (sess, pg) => (pg.aim === 'end' && sess.scrollTop >= pg.put - 1) || (!pg.aim && kBelow(sess) < (pg.away ? 4 : 80));
// (where one leaves it, for when it is opened again: when it was moved, and when it grew, which may leave its end far below)
const kLeft = (sess, pg) => { if (!phone()) { pg.top = sess.scrollTop; pg.atEnd = kAtEnd(sess, pg); } };

// (what comes after EL in the conversation, be it after what EL stands in)
function kFollows(el) {
  while (el && el.id !== 'convo') {
    const next = el.nextElementSibling;
    if (next && next.getClientRects().length) return next;
    el = next || el.parentElement;
  }
  return null;
}
// (what is read: the first piece in sight and how far from the top it stands, a paragraph or a line of a list rather than its
// message, in which a picture further up may still be on its way; with it all that it stands in. A thing that begins above and
// is drawn stays by its own head, whatever the person does in it. One that is not drawn yet (LATE) grows, and is read by what
// comes after it: THEN, where that is in sight)
function kEye(sess, box) {
  const at = sess.getBoundingClientRect(), y = x => x.getBoundingClientRect(), way = [];
  for (let into = box; into && way.length < 9;) {
    const all = [...into.children], n = all.findIndex(x => y(x).bottom > at.top + 1), el = all[n];
    if (!el) break;
    const top = y(el).top - at.top, next = top < 0 && el.matches('x-show') ? kFollows(el) : null, then = next ? y(next).top - at.top : 0;
    way.push({ el, key: el.rowKey, top, n, late: el.dataset.on === undefined, then: next && then < at.bottom - at.top ? then : null });
    into = top < 0 && el.matches('div, ul, ol, li, blockquote, table, tbody, details[open]') ? el : null;
  }
  return way.length ? { way, at: sess.scrollTop } : null;
}
// (how far it stands from where it stood. What was written anew meanwhile is found by its row's key and by its place within
// that, and what was drawn in it is not there yet)
function kEyeBy(sess, eye) {
  const rows = $('#convo').rows || new Map(), top = el => el.getBoundingClientRect().top - sess.getBoundingClientRect().top;
  let up = null;
  for (const x of eye.way) {
    if (!x.el || !x.el.isConnected) { const row = rows.get(x.key); x.el = row ? row.el : (up && up.children[x.n]) || null; x.late = true; }
    up = x.el;
  }
  const on = eye.way.filter(x => x.el && x.el.getClientRects().length).pop(), next = on && on.late && on.then !== null ? kFollows(on.el) : null;
  return !on ? 0 : next ? top(next) - on.then : top(on.el) - on.top;
}
// (as it grows or shrinks; once the person has opened something in it, or is in a page it shows, by what is read. And how wide
// the page is, for what may be wider than the words)
const kGrow = typeof ResizeObserver === 'function' ? new ResizeObserver(() => {
  const sess = $('#sess'), box = $('#convo'), pg = route.kept && KV.pages.get(route.kept);
  if (!sess || !box || !pg || !sess.clientHeight || sig.kcFirst !== route.kept) return;
  const room = `${sess.clientWidth - 56}px`;
  if (box.room !== room) { box.room = room; box.style.setProperty('--kc-room', room); setTimeout(shfRoom); }
  const at = document.activeElement, own = underPress() || Date.now() - pressed[1] < 1500 && pressed[0].includes(box) || at && at.classList.contains('sh-f') && box.contains(at);
  if (own && (pg.aim || pg.eye && pg.eye.way.some(x => x.late && x.then !== null))) { pg.aim = null; pg.eye = kEye(sess, box); }
  kAim(sess, pg, pg.aim || pg.eye);
  kLeft(sess, pg);
}) : null;
// Keep earlier pages while polling only the latest 200 messages. A rewritten
// conversation or a gap bigger than one page invalidates the old cursor.
function kMergeHistory(pg, j, earlier) {
  if (j.same) { if (pg.n === 200) pg.more = !!j.more; return; }
  if (earlier && !j.reset) {
    pg.items = j.items.concat(pg.items);
    pg.more = !!j.more && !!j.items.length;
    pg.n = pg.items.length;
    return;
  }
  pg.sig = j.reset ? '' : j.sig;
  const first = j.items[0];
  const overlap = !j.reset && pg.n > 200 && first && first.n != null
    ? pg.items.findIndex(x => x.seg === first.seg && x.n === first.n && x.text === first.text && x.who === first.who) : -1;
  if (overlap > 0) {
    pg.items = pg.items.slice(0, overlap).concat(j.items);
    pg.n = pg.items.length;
  } else {
    pg.items = j.items;
    pg.more = !!j.more;
    pg.n = Math.max(200, pg.items.length);
  }
}
// (HELD: its box stands on the page already, among other things of the session's: a phone's page)
async function kDrawChat(k, s, held) {
  const pg = kPage(k.id);
  if (sig.kcFor !== k.id) {
    sig.kcFor = k.id; sig.kc = null; KV.chatAt = 0;
    if (!held) $('#tabBody').innerHTML = '<div class="kc convo" id="convo"></div>'; else $('#convo').classList.add('kc');
    $('#convo').innerHTML = pg.items ? '' : `<div class="hint">${tt('读取对话……', 'Reading the conversation…')}</div>`;
    $('#convo').rows = null; $('#convo').of = `kept ${k.id}`;
    for (const p of KV.pages.values()) for (const eye of [p.eye, p.aim]) if (eye && eye.way) for (const x of eye.way) x.el = null;  // (what was read in the ones before is found by its row; the page that was drawn then is not held for it)
    if (kGrow) { kGrow.disconnect(); kGrow.observe($('#convo')); kGrow.observe($('#sess')); }
  }
  kChatPaint(k);  // (what is held is shown at once, and again when how it stands changes; what is new is read below)
  kWorkTick();
  // (how soon it is read again: at once while something sent is still on its way, soon while it works, now and then at rest)
  const soon = (KV.sent[k.id] || []).length || Date.now() < KV.chatFast;
  if (pg.loading || (!pg.moreBusy && Date.now() - KV.chatAt < (soon ? 650 : s && s.state === 'working' ? 1400 : 4000))) return;
  KV.chatAt = Date.now(); pg.loading = true;
  const earlier = pg.moreBusy && pg.items && pg.items[0];
  try {
    const query = earlier ? `&before=${earlier.seg}:${earlier.n}` : pg.sig ? '&have=' + pg.sig : '';
    const j = await (await fetch(`/api/transcript?kept=${encodeURIComponent(k.id)}&page=1${query}`, { cache: 'no-store' })).json();
    if (j.ok === false || (!j.same && !Array.isArray(j.items))) throw new Error(j.msg || 'No transcript');
    kMergeHistory(pg, j, !!earlier);
  } catch (err) {
    if (earlier && route.kept === k.id) toast(err.message, false);
  } finally {
    pg.loading = false;
    // A tail refresh can finish after "earlier" was clicked and remove its cursor.
    if (earlier || !pg.more || !pg.items?.length) pg.moreBusy = false;
    if (route.kept === k.id && $('#convo')) {
      kChatPaint(k);
      if (pg.moreBusy) kDrawChat(k, s, held);
    }
  }
}
// (words for a session, from its page. They are under its conversation before they have left; how they went is said
// beside them; if they could not be sent they are back in the box)
async function kSay(k, s, text, now) {
  const how = now ? 'type' : sayHow(s), p = kSent(k, text, how === 'type' && s.state === 'working' ? 'wait' : how, 'sending'), back = wordsOut(wordsSess(s), text);
  if ($('#rText')) $('#rText').focus();
  kChatPaint(k, true);
  const j = await api('say', { id: s.id, text, now }).catch(() => ({ ok: false, msg: tt('没连上服务', 'The service could not be reached') }));
  if (!j.ok) {
    KV.sent[k.id] = (KV.sent[k.id] || []).filter(x => x !== p);
    back();
    toast(j.msg || tt('没发出去', 'Not sent'), false);
  } else {
    p.state = 'sent'; p.t = Date.now();
    if (j.how && j.how !== 'type') p.how = j.how;
  }
  KV.chatAt = 0;
  kChatPaint(k, true);
  load();
}
// ---------- a prompt of the person's: what an agent is stopped at, shown where the words go, with its answers ----------
// What the prompt is for comes with the session's row, as the agent's hook said it. The answers that can be given from
// here, and whether a key typed for them would reach this very prompt, are the deck's to say: the items a phone is
// given (a permission prompt of Claude Code's: yes or no; one question with one answer: its options). Everything else
// is shown and answered in the terminal.
const askSig = s => !!s && sayHow(s) === 'menu' && [s.asking && [s.asking.use, s.asking.at, s.asking.tool, s.asking.many], s.tool, s.waiting_for, s.since,
  (it => it && [it.id, it.actions.length])(promptItem(s)), justAnswered(s), !!s.loc, PI.at > 0, Math.floor(Date.now() / 60000)];
const askCut = (t, lines = 14) => { const l = String(t || '').split('\n'); return l.length > lines ? l.slice(0, lines).join('\n') + '\n…' : l.join('\n'); };
function askSaid(tool, inp) {  // (what a permission prompt is for, as much as a person needs to judge it)
  const v = k => (inp[k] === undefined || inp[k] === null ? '' : String(inp[k])), why = v('description') ? `<p class="qa-why">${esc(v('description'))}</p>` : '';
  const file = (zh, en, path) => `<p class="qa-what">${tt(zh, en)}<code>${esc(path)}</code></p>`;
  if (tool === 'Bash') return `<p class="qa-what">${tt('运行这条命令', 'Run this command')}</p><pre class="qa-cmd"><i>$</i>${esc(askCut(v('command')))}</pre>${why}`;
  if (tool === 'apply_patch') return `<p class="qa-what">${tt('改文件', 'Change files')}</p><pre class="qa-cmd">${esc(askCut(v('command'), 24))}</pre>${why}`;
  if (['Edit', 'MultiEdit', 'NotebookEdit'].includes(tool)) {
    const diff = inp.old_string || inp.new_string ? `<pre class="qa-diff">${inp.old_string ? `<span class="d">${esc(askCut(inp.old_string, 8).replace(/^/gm, '- '))}</span>` : ''}${inp.new_string ? `<span class="a">${esc(askCut(inp.new_string, 8).replace(/^/gm, '+ '))}</span>` : ''}</pre>` : '';
    return file('改文件 ', 'Edit ', v('file_path') || v('notebook_path')) + diff;
  }
  if (tool === 'Write') return file('写文件 ', 'Write ', v('file_path')) + (inp.content ? `<pre class="qa-cmd">${esc(askCut(inp.content, 10))}</pre>` : '');
  if (tool === 'Read') return file('读文件 ', 'Read ', v('file_path'));
  if (tool === 'WebFetch') return file('打开网页 ', 'Fetch ', v('url')) + (v('prompt') ? `<p class="qa-why">${esc(v('prompt'))}</p>` : '');
  if (tool === 'WebSearch') return file('搜索 ', 'Search for ', v('query'));
  const m = /^mcp__(.+?)__(.+)$/.exec(tool), rest = JSON.stringify(inp, null, 1);
  return `<p class="qa-what">${m ? tt('调用工具 ', 'Call the tool ') + `<code>${esc(m[1])} · ${esc(m[2])}</code>` : tt('用工具 ', 'Use ') + `<code>${esc(tool)}</code>`}</p>${rest && rest !== '{}' ? `<pre class="qa-cmd">${esc(askCut(rest, 16))}</pre>` : ''}${why}`;
}
function askCard(k, s) {
  const a = s.asking || {}, tool = a.tool || (asking(s) ? s.tool : '') || '', inp = a.input && typeof a.input === 'object' ? a.input : {};
  const it = promptItem(s), acts = (it && it.actions) || [], done = justAnswered(s), who = FULL[s.kind] || s.kind, term = webOk(s);
  const qs = tool === 'AskUserQuestion' && Array.isArray(inp.questions) ? inp.questions.filter(q => q && typeof q === 'object') : [];
  const pick = acts.length && acts.every(x => /^o\d+$/.test(x.id)), yesno = acts.some(x => x.id === 'allow');
  const btn = (c, label, cls = '') => `<button class="btn${cls}" data-qa="${esc(it.id)}" data-qc="${esc(c)}" data-qs="${esc(s.id)}">${label}</button>`;
  let what, body, note;
  if (qs.length) {
    what = qs.length > 1 ? tt(`问了你 ${qs.length} 个问题`, `asks you ${qs.length} questions`) : tt('问了你一个问题', 'asks you a question');
    body = qs.map(q => `<div class="qa-q">${q.header ? `<span class="qa-tag">${esc(q.header)}</span>` : ''}<p>${esc(q.question || '')}</p>${q.multiSelect ? `<small>${tt('可以选几个', 'More than one may be picked')}</small>` : ''}
      <div class="qa-opts">${(Array.isArray(q.options) ? q.options : []).map((o, i) => { const lab = `<span class="tx"><b>${esc((o && o.label) || '')}</b>${o && o.description ? `<span>${esc(o.description)}</span>` : ''}</span>`;
        return pick && !done && qs.length === 1 ? `<button class="qa-opt" data-qa="${esc(it.id)}" data-qc="o${i + 1}" data-qs="${esc(s.id)}"><i>${i + 1}</i>${lab}</button>` : `<div class="qa-opt off"><i>${i + 1}</i>${lab}</div>`; }).join('')}</div></div>`).join('');
    note = pick ? tt('点一个选项就是回答。要自己写答案，去终端。', 'Click an option to answer. To write an answer of your own, use the terminal.')
      : qs.length > 1 || qs.some(q => q.multiSelect) ? tt('几个问题、或能选几项的问题，要在终端里回答。', 'Several questions, or one with several answers, are answered in the terminal.') : '';
  } else if (tool === 'ExitPlanMode') {
    what = tt('做好了计划，等你批准', 'has a plan for you to approve');
    body = `<div class="qa-plan md">${md(String(inp.plan || '')) || esc(s.waiting_for || '')}</div>`;
    note = tt('批准、让它接着改计划，都在终端里选。', 'Approving it, or having it plan on, is chosen in the terminal.');
  } else if (tool) {
    what = tt('要你确认一步操作', 'needs your OK for a step');
    body = askSaid(tool, inp);
    note = yesno ? tt('「以后都允许」这类选项在终端里。', 'Choices such as “always allow” are in the terminal.') : '';
  } else {
    what = tt('停在一个提示上', 'is stopped at a prompt');
    body = `<p class="qa-what">${esc(s.waiting_for || tt('它在终端里等你回答。', 'It waits for your answer in its terminal.'))}</p>`;
    note = '';
  }
  // (no answer offered here, though it is a kind that can have one: say why, as far as can be told)
  if (!acts.length && !note) note = s.kind !== 'claude' ? tt(`${who} 的提示要在它自己的界面里回答。`, `A prompt of ${who} is answered where it runs.`)
    : !it && !PI.at ? tt('正在看这里能不能直接回答……', 'Seeing whether it can be answered from here…')
    : tool ? tt('这里现在不能直接回答：按键送不到这个提示（它的终端没有连着，或同时开着几个提示）。', 'It cannot be answered from here just now: a key would not reach this prompt (no terminal attached to it, or several prompts open at once).') : '';
  if (a.many) note = tt('同时开着几个提示，这里是最近的一个：去终端一个个回答。', 'Several prompts are open at once, and this is the latest: answer them one by one in the terminal.');
  const far = term ? '' : tt('它不在 Zellij 或 tmux 里：到它所在的窗口里回答。', 'It is not in Zellij or tmux: answer it in the window it runs in.');
  const goTerm = term ? `<button class="btn${acts.length ? '' : ' primary'}" data-tab-go="term">${I.term}${acts.length ? tt('去终端', 'To the terminal') : tt('去终端回答', 'Answer in the terminal')}</button>` : '';
  return `<div class="qa" role="group" aria-label="${esc(who + ' ' + what)}"><div class="qa-h"><i></i><b>${esc(who)} ${what}</b><time>${esc(agoT(a.at || s.since))}</time></div>
    <div class="qa-b">${body}</div>
    <div class="qa-f">${done ? `<span class="qa-done">${I.check}${tt('已回答，等它接着做', 'Answered: waiting for it to go on')}</span>`
      : `${yesno ? btn('allow', tt('允许', 'Allow'), ' primary') + btn('deny', tt('拒绝', 'Deny'), ' danger') : ''}${goTerm}`}<span class="qa-n">${esc([note, far].filter(Boolean).join(' '))}</span></div></div>`;
}
function kDrawFoot(k, s, tab) {
  const pg = kPage(k.id);
  // (A stopped session came alive while the panel stood open on "in this session": started from another tab or the
  // phone, by words on the desk, or in a terminal of its own. It can only be gone on beside now. With nothing picked
  // in the panel yet, the panel goes, as it always did. With an agent picked, what the person has there stays, the
  // note as they changed it: the panel says what happened (`late`), and that picking the agent again writes the note
  // anew, for a session beside. Not while what the panel asked for is under way: the session it takes on comes alive
  // by that very asking, and the panel goes with it.)
  if (s && pg.hand && !pg.hand.beside && !pg.hand.busy) pg.hand = pg.hand.kind ? { ...pg.hand, beside: true, late: true } : null;
  // (the panel for another agent: on a stopped session, and on one that runs, which a new session then goes on beside)
  const mode = tab !== 'chat' ? 'none' : !s ? (k.archived ? 'archived' : pg.hand ? 'hand' : 'stopped') : s.starting && !(pg.hand && pg.hand.late) ? 'starting' : pg.hand && !k.archived ? 'hand' : 'live';
  if (mode !== 'hand' && tab === 'chat') pg.hand = null;
  const beside = mode === 'hand' && (!!s || !!pg.hand.beside);  // (one that runs is left as it is: only beside it)
  const ask = mode === 'live' && sayHow(s) === 'menu';  // (stopped at a prompt of the person's: that is shown where the words go, since words typed now would answer it)
  if (ask) phoneInbox();
  const a = document.activeElement, had = a && a.closest && a.closest('#kpFoot') ? wordsHeld() : null;
  draw('kfoot', [k.id, mode, s && s.id, mode === 'starting' && [s.summary, s.needs_you, s.loc], pg.hand && [pg.hand.kind, pg.hand.busy, pg.hand.file, beside, !!s, pg.hand.late], ask && askSig(s), s && s.silent && [s.silent.why, s.silent.home], LANG], () => {
    $('#kpFoot').innerHTML = mode === 'none' ? ''
      : mode === 'hand' ? `<div class="khand"><div class="kn-ch"><b>${tt('换谁来接着做', 'Who takes it on')}</b>${Object.keys(S.launch || {}).filter(x => FULL[x] && (beside || x !== k.kind)).map(x => `<button type="button" data-khandkind="${x}" aria-pressed="${pg.hand.kind === x}" class="${pg.hand.kind === x ? 'on' : ''}">${mark(x, '', 'xs')}${FULL[x]}</button>`).join('')}
            ${s ? '' : `<span class="seg khand-way" role="group" aria-label="${tt('在哪里接着做', 'Where it goes on')}"><button type="button" data-khandway="same" aria-pressed="${!beside}" class="${beside ? '' : 'on'}">${tt('在这条会话里', 'In this session')}</button><button type="button" data-khandway="beside" aria-pressed="${beside}" class="${beside ? 'on' : ''}">${tt('另开一条会话', 'In a new session')}</button></span>`}</div>
          ${pg.hand.late ? `<p class="khand-late">${tt('这条会话刚才又开起来了，所以改成另开一条会话接着做。下面的说明是按「在这条会话里换 agent」写的：可以直接用，也可以再点一次上面的 agent，按另开会话重写。', 'This session is open again, so a new session will go on beside it. The note below was written for taking this session on: use it as it is, or pick the agent again to have it written for a session beside.')}</p>` : ''}
          <textarea id="kNote" data-owner="${esc(k.id)}"${pg.hand.busy ? ' readonly' : ''} aria-label="${tt('交接说明', 'The handover')}" placeholder="${pg.hand.busy ? tt('正在写交接说明……', 'Writing the handover…') : tt('先选一个 agent', 'Pick an agent first')}">${esc(pg.hand.note || '')}</textarea>
          <div class="row"><span class="hint">${beside ? tt(`这是新会话开头读到的话，可以改。新会话归到同一个项目，开在同一个目录（那条会话不在任何仓库里时，开在项目自己的目录）；${s ? '这条会话照常开着' : '这条会话原样留着'}。`, `The new session reads this first; change it as you like. It starts on the same project, in the same folder (in the project’s own, where that session is in no repository); this one ${s ? 'stays open' : 'stays as it is'}.`)
              : tt('这是新 agent 开头读到的话，可以改。它换不走原来那个 agent 的上下文，只能靠这份说明和完整记录文件接上；之前的对话仍然留在这条会话里。', 'This is what the new agent reads first; change it as you like. It cannot take over the other agent’s context: this note and the full record file are how it picks up. What was said before stays in this session.')}</span>
            <button class="btn" data-khandoff>${tt('取消', 'Cancel')}</button><button class="btn primary" data-khandgo ${pg.hand.kind && !pg.hand.busy ? '' : 'disabled'}>${KI.play}${!pg.hand.kind ? tt('继续', 'Go on') : beside ? tt(`另开一条 ${FULL[pg.hand.kind]} 会话`, `Start a ${FULL[pg.hand.kind]} session`) : tt(`用 ${FULL[pg.hand.kind]} 继续`, `Go on with ${FULL[pg.hand.kind]}`)}</button></div></div>`
      : ask ? `<div class="kp-ask">${askCard(k, s)}</div>`
      : mode === 'live' ? `${s.silent ? `<div class="kp-note">${esc(silentText(s))}</div>` : ''}<div class="chat-say kp-say">${replyBox(s)}</div>`
      : mode === 'starting' ? `<div class="kstop"><div><b>${esc(s.summary || tt('正在启动……', 'Starting…'))}</b><span>${esc(s.needs_you || tt('它的 agent 起来以后，这里就能说话了。', 'Once its agent is up, you can talk to it here.'))}</span></div>${s.loc ? `<a class="btn dark" href="#/term/${encodeURIComponent(s.loc.session)}/${encodeURIComponent(s.loc.pane)}">${I.term}${tt('看它的终端', 'See its terminal')}</a>` : ''}</div>`
      : mode === 'archived' ? `<div class="kstop"><div><b>${tt('这条会话已经归档', 'This session is archived')}</b><span>${tt('对话都还在。取消归档后可以继续。', 'The conversation is all here. Unarchive it to go on.')}</span></div><button class="btn" data-kdo="unarchive">${tt('取消归档', 'Unarchive')}</button></div>`
      : kLone(k) ? `<div class="kstop"><div><b>${esc(tt(`Sturnus 不再支持 ${k.kind}`, `Sturnus no longer supports ${k.kind}`))}</b><span>${tt('对话都还在。可以换 Claude Code 或 Codex 接着做。', 'The conversation is all here. Claude Code or Codex can go on from here.')}</span></div><button class="btn primary" data-khand>${KI.play}${tt('换 agent 接着做', 'Go on with another agent')}</button></div>`
      // (stopped: the line above the box already says its terminal ended, and the page's head has Go on; so only the box,
      // whose one button goes on — with what is written, or without a word)
      : `<div class="reply"><textarea id="kText" data-words="s:${esc(k.id)}" aria-label="${tt('对这条会话说话', 'Words for this session')}" placeholder="${tt('这条会话停着。写下一步：发送后会新开一个终端，接着上面的对话做。Enter 发送，Shift+Enter 换行', 'This session is stopped. Say what is next: it gets a new terminal and goes on from the conversation above. Enter sends, Shift+Enter for a new line')}"></textarea>
          <div class="row">${micBtn('kText')}<span class="sp"></span><button class="btn" data-khand title="${tt('让另一个 agent 带着交接说明接着做：在这条会话里，或另开一条', 'Another agent goes on with a note of where this stands: in this session, or in a new one')}">${tt('换 agent 接着做', 'Go on with another agent')}</button><button class="btn primary" data-kresume="say" id="kGo"></button></div></div>`;
    wordsFill($('#kpFoot'));
  });
  if (mode === 'live') drawSay(s);
  if (had && !had.el.isConnected) wordsBack(had);  // (it stopped, or came alive, under the person's hands)
  kGoLabel();
}
WORDS_SHOW.kText = () => kGoLabel();
// (what a session changed in its folder: the files against where its branch left main, each one's diff on asking)
const kDiffHtml = d => esc(d).split('\n').map(l => `<span class="${l.startsWith('+') && !l.startsWith('+++') ? 'a' : l.startsWith('-') && !l.startsWith('---') ? 'd' : l.startsWith('@@') ? 'h' : ''}">${l || ' '}</span>`).join('');
async function kDiffLoad(k, force) {
  const D = kPage(k.id).diff;
  if (D.busy || (!force && Date.now() - D.at < 8000)) return;
  D.busy = true;
  try { D.data = await (await fetch('/api/diff?kept=' + encodeURIComponent(k.id), { cache: 'no-store' })).json(); } catch { }
  D.busy = false; D.at = Date.now();
  if (route.kept === k.id) render();
}
function kDrawDiff(k, s, box) {
  kDiffLoad(k);
  const pg = kPage(k.id), D = pg.diff, d = D.data;
  draw('kinfo', ['diff', k.id, backN(s), d && [d.ok, d.branch, d.ahead, d.own, (d.files || []).map(f => [f.path, f.add, f.del, f.state, f.loose])], !!s, LANG], () => {
    const open = D.open;
    const files = (d && d.files) || [], add = files.reduce((n, f) => n + f.add, 0), del = files.reduce((n, f) => n + f.del, 0);
    box.innerHTML = kSideTabs(s) + (!d ? `<p class="hint">${tt('读取中……', 'Loading…')}</p>` : !d.ok ? `<p class="hint">${esc(d.msg || '')}</p>` : `
      <section><h3>${esc(d.branch === d.main ? tt(`${d.branch} 上还没提交的改动`, `Changes not committed on ${d.branch}`) : tt(`分支 ${d.branch} 相对 ${d.main} 的改动`, `Branch ${d.branch} against ${d.main}`))}</h3>
        <p class="hint">${files.length ? tt(`${files.length} 个文件`, `${files.length} file${files.length > 1 ? 's' : ''}`) + ` <b class="ka">+${add}</b> <b class="kd">−${del}</b>` + (d.ahead ? tt(`，${d.ahead} 个提交`, `, ${d.ahead} commit${d.ahead > 1 ? 's' : ''}`) : '') : tt('没有改动。', 'No changes.')}</p>
        ${files.map(f => `<details class="kdf" data-kdf="${esc(f.path)}"${open.has(f.path) ? ' open' : ''}><summary>${chev(false)}<span class="p" title="${esc(f.path)}">${f.old_path ? esc(f.old_path) + " → " : ""}${esc(f.path)}</span>${f.state === 'new' ? `<em>${tt('新文件', 'new')}</em>` : `<b class="ka">+${f.add}</b><b class="kd">−${f.del}</b>`}${f.loose ? `<em title="${tt('上次提交后又改过', 'Changed again since its last commit')}">${tt('未提交', 'loose')}</em>` : ''}</summary>
          <pre class="kdiffp">${D.files[f.path] !== undefined ? kDiffHtml(D.files[f.path]) : tt('读取中……', 'Loading…')}</pre></details>`).join('')}${d.more ? `<p class="hint">${tt(`还有 ${d.more} 个文件没列出`, `${d.more} more files not listed`)}</p>` : ''}</section>
      <section><h3>${tt('对这些改动有话说', 'Something to say about these')}</h3><textarea id="kDiffSay" class="area" data-words="d:${esc(k.id)}" rows="3" aria-label="${tt('对改动的意见', 'Words about the changes')}" placeholder="${s ? tt('写下来，发给这条会话', 'Write it down and send it to this session') : tt('写下来：发送后它先新开终端，再接着做', 'Write it down: it gets a new terminal first, then goes on')}"></textarea>
        <button class="btn" data-kdiffsay>${I.arrow}${tt('发给它', 'Send to it')}</button></section>
      ${d.own ? `<section><h3>${tt('它自己的 worktree', 'Its own worktree')}</h3><p class="hint mono">${esc(d.show)}</p>
        <p class="hint">${esc(tt(`做完以后：把 ${d.branch} 合进 ${d.main}（只做快进合并），再把这个 worktree 和分支清掉。要先停止会话，改动要都提交了。`, `When it is done: merge ${d.branch} into ${d.main} (fast-forward only), then clear this worktree and branch away. Stop the session first, with everything committed.`))}</p>
        <button class="btn" data-kmerge ${s ? 'disabled' : ''}>${I.branch}${esc(tt(`合并进 ${d.main} 并清理`, `Merge into ${d.main} and clear`))}</button></section>` : ''}`);
    wordsFill(box);
    for (const el of box.querySelectorAll('details.kdf[open]')) kDiffFile(k, el);
  });
}
async function kDiffFile(k, el) {
  const path = el.dataset.kdf, D = kPage(k.id).diff;
  if (D.files[path] !== undefined && Date.now() - (D.filesAt || 0) < 8000) return;
  try { const j = await (await fetch(`/api/diff?kept=${encodeURIComponent(k.id)}&file=${encodeURIComponent(path)}`, { cache: 'no-store' })).json(); D.files[path] = j.ok ? j.diff + (j.cut ? tt('\n……太长，后面的没显示', '\n… too long, the rest is not shown') : '') : (j.msg || ''); D.filesAt = Date.now(); } catch { return; }
  const pre = el.querySelector('pre');
  if (pre && route.kept === k.id) pre.innerHTML = kDiffHtml(D.files[path]);
}
// ---------- what runs in the background of a session ----------
// (its commands and watches, its sub-agents, the runs it started: those running first, then what ended lately. What the
// deck's state does not hold is asked for only while the tab is open: when each last wrote, the end of an output, what
// ended and how)
async function kBackLoad(k, s, force) {
  const B = kBackOf(k);
  if (!s || B.busy || (!force && Date.now() - B.at < 2800)) return;
  B.busy = true;
  try {
    for (const job of B.open.size ? [...B.open] : ['']) {
      const j = await (await fetch(`/api/back?id=${encodeURIComponent(s.id)}&job=${encodeURIComponent(job)}`, { cache: 'no-store' })).json();
      if (!j.ok) break;
      B.data = j;
      if (!j.job) continue;
      B.jobs[job] = j.job;
      // (it has no row any more: ended, and no longer among the latest)
      if (![...(s.jobs || []), ...(j.ended || [])].some(r => r.id === job)) { B.open.delete(job); delete B.jobs[job]; }
    }
  } catch { }
  B.busy = false; B.at = Date.now();
  if (route.kept === k.id && kInfoOn() && KV.pane === 'back') render();
}
// (of the conversation it is in now: after /clear, say, it is another, with nothing of the last one's)
const kBackOf = k => { const pg = kPage(k.id); if (pg.back && pg.back.of !== k.live) pg.back = null; return (pg.back = pg.back || { of: k.live, at: 0, busy: false, data: null, jobs: {}, open: new Set(), more: false, made: false }); };
const KHOW = { completed: ['做完了', 'Finished'], failed: ['出错', 'Failed'], killed: ['被停掉', 'Stopped'], stopped: ['被停掉', 'Stopped'] };
const kHow = r => tt(...KHOW[r.how] || ['结束了', 'Ended']) + (r.code ? tt(`，退出码 ${r.code}`, `, exit code ${r.code}`) : '');
// (what a row says under its name: broken between its parts, never inside one)
const kSegs = xs => xs.filter(Boolean).map(x => `<span>${x}</span>`).join(' · ');
const kSince = at => `<time class="kb-t" data-since="${at || 0}">${esc(kSpan(Math.max(0, Math.round(Date.now() / 1000 - (at || 0)))))}</time>`;
// (one job, pulled open for its whole command and the end of what it wrote)
function kJobRow(B, j, ended) {
  const open = B.open.has(j.id), d = B.jobs[j.id], wrote = ended ? 0 : ((B.data || {}).written || {})[j.id], cmd = (d && d.cmd) || j.cmd;
  const line = kSegs(ended ? [esc(kHow(j)), esc(agoT(j.end)), j.start && j.end > j.start && esc(tt(`跑了 ${kSpan(Math.round(j.end - j.start))}`, `ran ${kSpan(Math.round(j.end - j.start))}`))]
    : [jobKind(j), tt('已跑 ', 'for ') + kSince(j.start), wrote && Date.now() / 1000 - wrote > 60 && tt('上次输出在 ', 'last wrote ') + kSince(wrote) + tt('前', ' ago')]);
  // (one of which nothing is known but that it runs)
  if (!j.id) return `<div class="kb"><span class="kb-i">${I.term}</span><span class="kb-w"><b title="${esc(jobName(j))}">${esc(jobName(j))}</b><small>${line}</small></span></div>`;
  return `<details class="kb${ended ? ` was ${esc(j.how || '')}` : ''}" data-kb="${esc(j.id)}"${open ? ' open' : ''}><summary><span class="kb-i">${j.kind === 'watch' ? KI.watch : I.term}</span><span class="kb-w"><b title="${esc(jobName(j))}">${esc(jobName(j))}</b><small>${line}</small></span>${chev(false)}</summary>
    <div class="kb-b">${cmd ? `<label>${tt('命令', 'Command')}</label><pre class="kb-c">${esc(cmd)}</pre>` : ''}
      <label>${tt('最后的输出', 'The end of its output')}</label>${!d ? `<p class="hint">${tt('读取中……', 'Loading…')}</p>` : !d.out ? `<p class="hint">${tt('这里读不到它的输出。', 'Its output cannot be read here.')}</p>` : d.out.text ? `<pre class="kb-o">${esc(d.out.text)}</pre>` : `<p class="hint">${tt('还没有输出。', 'It has written nothing yet.')}</p>`}</div></details>`;
}
const kSubRow = (s, a) => `<button class="kb sub${subOn(a) ? '' : ' was'}" data-go="${esc(s.id)}" data-tab="sub/${esc(a.id)}"><span class="kb-i">${I.spark}</span><span class="kb-w"><b title="${esc(a.task || a.type)}">${esc(a.task || a.type)}</b><small>${kSegs([subWho(a), ...esc(subLabel(a)).split(' · ')])}</small></span>${chev(false)}</button>`;
function kKidRow(c) {
  const [cst, cl] = standing(c);
  return `<div class="kb kid${cst === 'working' ? '' : ' was'}">${mark(c.kind, cst, 'sm')}<button class="kb-w" data-go="${esc(c.id)}"><b title="${esc(titleOf(c))}">${esc(titleOf(c))}</b><small>${esc(cl)} ${ago(c.since)}${c.summary ? ' · ' + esc(c.summary) : ''}</small></button>${kidStop(c)}</div>`;
}
// (a session it started: how it stands, what it is to this one, and the way in. It is ended on its own page)
const KMADE = { own: ['交给它自己做', 'its own work now'], pass: ['转给它的项目', 'passed on to its project'], answer: ['做完回答这条会话', 'answers this session'] };
function kMadeRow(c) {
  const [cst, cl] = kStand(c);
  return `<a class="kb made${cst === 'working' ? '' : ' was'}" href="${kHref(c)}">${mark(c.kind, cst, 'sm')}<span class="kb-w"><b title="${esc(kTitle(c))}">${esc(kTitle(c))}</b><small>${kSegs([esc(cl), esc(tt(...KMADE[c.by.how] || KMADE.answer)), esc(agoT(c.by.at))])}</small></span>${chev(false)}</a>`;
}
function kDrawBack(k, s, box) {
  const B = kBackOf(k), up = s && !s.starting, b = backOf(up ? s : null), on = new Set([...b.subs, ...b.kids]), n = on.size + b.jobs.length;
  // (the sessions it started, whether it runs or not: those it waits for first, then the latest. One it waits for is its own
  // by the deck's word, also where the record did not know this session yet when it asked for that one)
  const wait = new Set(b.asked.map(c => c.id)), made = (S.kept || []).filter(c => c.by && (c.by.kept === k.id || wait.has(c.id))).sort((x, y) => wait.has(y.id) - wait.has(x.id) || (y.by.at || 0) - (x.by.at || 0));
  if (up) kBackLoad(k, s);
  // (sub-agents and runs of it that rest or are over: the latest first)
  const rest = up ? [...(s.subs || []).filter(a => !on.has(a)).map(a => ({ at: a.at || 0, html: () => kSubRow(s, a), sig: [a.id, a.state] })), ...kidsOf(s).filter(c => !on.has(c)).map(c => ({ at: c.since || 0, html: () => kKidRow(c), sig: [c.id, c.state, c.busy_back, (c.jobs || []).length, c.status, c.title, c.summary] }))].sort((x, y) => y.at - x.at) : [];
  const live = new Set(b.jobs.map(j => j.id)), ended = up && B.data ? (B.data.ended || []).filter(r => r.kind !== 'agent' && !live.has(r.id)) : [];
  // (when one last wrote, where its row says so: it may have written since and rest again)
  const wrote = Object.entries((B.data || {}).written || {}).filter(([, t]) => Date.now() / 1000 - t > 60).map(([id, t]) => [id, Math.round(t)]);
  draw('kinfo', ['back', k.id, !!up, b.jobs, wrote, b.subs.map(a => [a.id, a.state, a.task]), b.kids.map(c => [c.id, c.state, c.busy_back, (c.jobs || []).length, c.status, c.title, c.summary]), rest.map(r => r.sig), made.map(c => [c.id, c.kind, kTitle(c), kStand(c), c.by.how]), wait.size, ended.map(r => [r.id, r.how]), !!B.data, [...B.open].map(id => [id, B.jobs[id]]), B.more, B.made, Math.floor(Date.now() / 60000), LANG], () => {
    // (written again while it is read: what was scrolled and what has the keyboard stay as they were)
    const pre = new Map([...box.querySelectorAll('details.kb[open]')].map(d => [d.dataset.kb, d.querySelector('.kb-o')]).filter(x => x[1]).map(([id, p]) => [id, p.scrollHeight - p.scrollTop - p.clientHeight < 12 ? null : p.scrollTop]));
    const cmds = new Map([...box.querySelectorAll('details.kb[open]')].map(d => [d.dataset.kb, (d.querySelector('.kb-c') || {}).scrollTop || 0]));
    const HOLD = ['data-kb', 'data-kside', 'data-tab', 'data-go', 'data-stop', 'data-kbmore', 'data-kbmade', 'href'], act = document.activeElement, top = box.scrollTop;
    const at = act && box.contains(act) ? act.closest(HOLD.map(a => `[${a}]`).join()) : null, by = at && HOLD.find(a => at.hasAttribute(a)), key = by && at.getAttribute(by), part = ['.kb-o', '.kb-c'].find(q => act && act.closest(q)) || 'summary';
    box.innerHTML = kSideTabs(s) + (n ? `<section><h3>${tt('正在跑', 'Running')}</h3><div class="kb-l">${b.subs.map(a => kSubRow(s, a)).join('')}${b.kids.map(kKidRow).join('')}${b.jobs.map(j => kJobRow(B, j)).join('')}</div></section>`
      : wait.size ? '' : `<section><h3>${tt('正在跑', 'Running')}</h3><p class="hint">${up ? tt('后台没有在跑的东西。它让命令、监看或子 agent 在后台跑时，会列在这里。', 'Nothing runs in the background. Commands, watches and sub-agents it leaves running are listed here.') : tt('这条会话停着，后台没有它的东西在跑。', 'This session is stopped, with nothing of it running in the background.')}</p></section>`)
      + (made.length ? `<section><h3>${tt('它启动的会话', 'Sessions it started')}<span class="n">${made.length}</span></h3><div class="kb-l">${made.slice(0, B.made ? made.length : 5).map(kMadeRow).join('')}</div>${made.length > 5 ? `<button class="lnk" data-kbmade>${B.made ? tt('只看最近 5 个', 'The latest 5 only') : tt(`还有 ${made.length - 5} 个`, `${made.length - 5} more`)}</button>` : ''}</section>` : '')
      + (rest.length ? `<section><h3>${tt('其他子 agent', 'Other sub-agents')}<span class="n">${rest.length}</span></h3><div class="kb-l">${rest.slice(0, B.more ? rest.length : 5).map(r => r.html()).join('')}</div>${rest.length > 5 ? `<button class="lnk" data-kbmore>${B.more ? tt('只看最近 5 个', 'The latest 5 only') : tt(`还有 ${rest.length - 5} 个`, `${rest.length - 5} more`)}</button>` : ''}</section>` : '')
      + (ended.length ? `<section><h3>${tt('最近结束的命令', 'Commands that ended lately')}</h3><div class="kb-l">${ended.map(r => kJobRow(B, r, true)).join('')}</div></section>` : '');
    for (const d of box.querySelectorAll('details.kb[open]')) { const p = d.querySelector('.kb-o'), was = pre.get(d.dataset.kb); if (p) p.scrollTop = was == null ? p.scrollHeight : was; const c = d.querySelector('.kb-c'); if (c) c.scrollTop = cmds.get(d.dataset.kb) || 0; }
    box.scrollTop = top;
    if (by) { const el = [...box.querySelectorAll(`[${by}]`)].find(x => x.getAttribute(by) === key); if (el) ((by === 'data-kb' && (el.querySelector(part) || el.querySelector('summary'))) || el).focus({ preventScroll: true }); }
  });
  for (const el of box.querySelectorAll('.kb-t')) { const x = kSpan(Math.max(0, Math.round(Date.now() / 1000 - el.dataset.since))); if (el.textContent !== x) el.textContent = x; }
}
// (the panel's tabs; what runs in the background is counted on its own)
const kSideTabs = s => { const n = backN(s), b = (id, label, more = '') => `<button data-kside="${id}" class="${KV.pane === id ? 'on' : ''}" aria-pressed="${KV.pane === id}">${label}${more}</button>`; return `<div class="seg kside" role="group">${b('info', tt('会话信息', 'About it'))}${b('back', tt('后台', 'Background'), n ? `<b class="n" title="${esc(tt(`${n} 项在跑`, `${n} running`))}">${n}</b>` : '')}${b('diff', tt('改动', 'Changes'))}</div>`; };
function kDrawInfo(k, s) {
  const box = $('#kpInfo');
  if (!box || !kInfoOn()) return;
  if (KV.pane === 'back') return kDrawBack(k, s, box);  // (nothing is written there: drawn again whatever has the keyboard)
  if (document.activeElement && box.contains(document.activeElement)) return;
  if (KV.pane === 'diff') return kDrawDiff(k, s, box);
  const full = (KV.full[k.id] || {}).kept, sp = kSpace(k.space), a = s && attention(s);
  const up = s && !s.starting, tasks = (S.tasks || []).filter(x => taskOpen(x) && x.sessions.some(l => (s && l.sid === s.id) || (k.name && l.name === k.name)));
  // (tasks of its project it could be linked to: picked here, as its overview had it)
  const scope = up ? s.project || s.workspace || '' : '', pick = up && !TASKX.thin ? (S.tasks || []).filter(x => taskOpen(x) && !tasks.includes(x) && (x.scope === scope || (s.workspace && taskIn(x, s.workspace)))).sort(taskOrder) : [];
  const par = up && parentOf(s), terms = full ? (full.terms || []).slice().sort((x, y) => y.n - x.n) : [];
  draw('kinfo', ['info', k.id, backN(s), k.space, k.spaced, k.kind, k.show, k.branch, k.name, k.note, k.conv, a, k.by && [k.by.name, k.by.kept, !!kOf(k.by.kept)], s && [s.id, s.summary, needOf(s), asksSig(s), s.loc, s.origin, par && [par.id, par.name], s.project, s.workspace, s.attrib],
    tasks.map(x => [x.id, x.title, x.shown, x.now, x.next]), pick.map(x => [x.id, x.title]), KV.nameEd, Object.keys(S.projects || {}).length,
    (S.spaces || []).map(w => [w.id, w.name]), terms.map(t => [t.n, t.ended, t.why, t.pane]), full && (full.segs || []).length, full && full.setup && [full.setup.code, full.setup.cmd, full.setup.late], Math.floor(Date.now() / 60000), acctSig(k), kAfter(k), LANG], () => {
    const title = kTitle(k), cmd = `sturnus open ${/^[^\s"'$`\\!]+$/.test(title) ? title : /["$`\\!]/.test(title) ? k.id : `"${title}"`}`;
    const open = terms.find(t => !t.ended);
    stayPut(box, () => { box.innerHTML = kSideTabs(s) + (a ? `<div class="need-box ${ATT[a][1]}"><div class="k">${t(ATT[a][0])}</div><p>${esc(needOf(s) || (s.prompting ? tt('它停在终端里的一个提示上：进终端看一眼。', 'It is stopped at a prompt in its terminal: take a look there.') : s.summary || ''))}</p></div>` : '')
      + `<section><h3>${tt('这条会话', 'This session')}</h3><dl class="kv">
          <dt>${tt('工作区', 'Workspace')}</dt><dd><select class="sel" data-kspace="${esc(k.id)}" aria-label="${tt('它在哪个工作区', 'Which workspace it is in')}"><option value="">${k.spaced ? tt('改回按目录归', 'Back to where its folder puts it') : esc(sp ? sp.name : tt('未归入（目录不在任何工作区里）', 'None (its folder is in no workspace)'))}</option>
            ${(S.spaces || []).filter(w => !w.archived).map(w => `<option value="${esc(w.id)}"${k.spaced && k.space === w.id ? ' selected' : ''}>${tt('放到 ', 'Put in ')}${esc(w.name)}</option>`).join('')}</select></dd>
          ${up && Object.keys(S.projects || {}).length ? `<dt title="${tt('这条会话自己记的任务和项目频道算哪个项目的', 'The project this session’s own notes of tasks and its channel count under')}">${tt('记录归到', 'Notes under')}</dt><dd>${projSelect(s)}</dd>` : ''}
          ${k.after && k.after.kept ? `<dt>${tt('接着做', 'Goes on from')}</dt><dd><a href="${kHref({ id: k.after.kept })}">${esc(k.after.title || tt('那条会话', 'that session'))}</a></dd>` : ''}
          <dt>Agent</dt><dd>${esc(FULL[k.kind] || k.kind)}</dd>
          <dt>${tt('目录', 'Folder')}</dt><dd class="mono">${esc(k.show)}</dd>
          ${k.branch ? `<dt>${tt('分支', 'Branch')}</dt><dd class="mono">${esc(k.branch)}</dd>` : ''}
          ${full && full.setup ? `<dt>${tt('准备命令', 'Setup')}</dt><dd class="ksu-bad">${esc(kSetupSaid(full.setup))}</dd>` : ''}
          ${par ? `<dt>${tt('启动者', 'Started by')}</dt><dd><a data-go="${esc(par.id)}">${esc(titleOf(par))}</a></dd>` : k.by && k.by.name ? `<dt>${tt('启动者', 'Started by')}</dt><dd class="kby">${k.by.kept && kOf(k.by.kept) ? `<a href="${kHref({ id: k.by.kept })}">${esc(k.by.name)}</a>` : esc(k.by.name)}<span class="hint">${esc(tt(...KBYHOW[k.by.how] || KBYHOW.answer))}</span></dd>` : up && s.origin ? `<dt>${tt('启动方式', 'Started from')}</dt><dd>${esc(originT(s.origin))}</dd>` : ''}
          ${k.name ? `<dt>${tt('名字', 'Name')}</dt><dd class="mono kname" title="${tt('会话之间写信用的名字', 'Its name when sessions write to each other')}">${KV.nameEd === k.id && up ? `<span class="inline"><input class="field" id="rName" data-words="r:${esc(s.id)}" aria-label="${tt('新名字', 'New name')}" placeholder="${t('新名字（字母、数字、_ . -）')}"><button class="btn" data-act="rename">${t('改名')}</button></span>`
            : `${esc(k.name)}${up ? `<button class="kv-ed" data-kname title="${k.kind === 'claude' ? tt('Claude 会话的名字由它自己定：点一下看怎么改', 'A Claude session names itself: click to see how') : tt('改这个名字', 'Change this name')}" aria-label="${tt('改名字', 'Change the name')}">${KI.pen}</button>` : ''}`}</dd>` : ''}
          ${k.conv ? `<dt>${tt('对话 ID', 'Conversation')}</dt><dd class="mono kconv"><span title="${esc(k.conv)}">${esc(k.conv)}</span><button class="kv-ed" data-kcopy="${esc(k.conv)}" title="${tt('复制', 'Copy')}" aria-label="${tt('复制对话 ID', 'Copy the conversation id')}">${KI.copy}</button></dd>` : ''}</dl></section>`
      + (kAcct(k) ? `<section class="acct-sec"><h3>${tt('账号与用量', 'Account and limits')}</h3>${acctBody(k)}</section>` : '')
      + (s && s.summary ? `<section><h3>${tt('现在在做', 'Doing now')}</h3><p class="now">${esc(s.summary)}</p></section>` : !s && k.note ? `<section><h3>${tt('停下时在做', 'Doing when it stopped')}</h3><p class="now">${esc(k.note)}</p></section>` : '')
      + (s && ((s.asks || []).length || (S.inbox || []).some(m => m.from === s.name)) ? asksPanel(s) : '')
      + TASKX.session(k) + (tasks.length || pick.length ? `<section><h3>${TASKX.name()}<a class="lnk" href="#/tasks${scope ? '/' + encodeURIComponent(scope) : ''}">${tt('全部', 'All')}</a></h3>
          ${tasks.length ? `<div class="ktasks">${tasks.map(taskMini).join('')}</div>` : `<p class="hint">${tt('还没关联任务。它自己可以用 amail task 记，助手也会从总结里补上。', 'No task linked yet. It can note its own with amail task, and the assistant fills in from its summaries.')}</p>`}
          ${pick.length ? `<div class="inline tkp-pick"><select class="sel" id="stPick" aria-label="${tt('选一个任务', 'Pick a task')}">${pick.map(x => `<option value="${esc(x.id)}">${esc(x.title)}</option>`).join('')}</select><button type="button" class="btn" data-st-link="${esc(s.id)}">${tt('关联', 'Link')}</button></div>` : ''}</section>` : '')
      + `<section><h3>${terms.length ? tt(`用过的终端，共 ${terms.length} 个`, `Terminals it has run in: ${terms.length}`) : tt('用过的终端', 'Terminals it has run in')}</h3>${terms.length ? terms.map((t, i) => `
          <div class="kt${t.ended ? '' : ' on'}"><div class="rail2"><i></i>${i < terms.length - 1 ? '<span></span>' : ''}</div><div class="kt-b"><div><b>${tt(`第 ${t.n} 个`, `No. ${t.n}`)}</b>${t.ended ? '' : `<em>${tt('正在用', 'in use')}</em>`}</div>
            <div class="kt-m">${esc(kWhere(t))}</div><div class="kt-d">${t.ended ? tt(`${kDay(t.began)} 到 ${kDay(t.ended)}`, `${kDay(t.began)} to ${kDay(t.ended)}`) : tt(`${kDay(t.began)} 起`, `since ${kDay(t.began)}`)}</div>
            ${t.ended ? `<div class="kt-d">${tt('结束原因：', 'Ended: ')}${esc(tt(...(KWHY[t.why] || KWHY.ended)))}</div>` : ''}</div></div>`).join('') : `<p class="hint">${full ? tt('还没有在终端里跑过。', 'It has not run in a terminal yet.') : tt('读取中……', 'Loading…')}</p>`}
          ${full && (full.segs || []).length > 1 ? `<p class="hint">${tt(`先后有 ${full.segs.length} 段对话（清空或换 agent 时另起一段），都在左边按顺序连着。`, `${full.segs.length} conversations in a row (a new one at each clear or change of agent), all joined in order on the left.`)}</p>` : ''}</section>`
      + (kLone(k) ? '' : `<section><h3>${tt('在机器的终端里打开', 'Open it in a terminal on the machine')}</h3><div class="kcmd"><i>$</i><span id="kCmd">${esc(cmd)}</span><button data-kcopy="${esc(cmd)}" title="${tt('复制这条命令', 'Copy this command')}" aria-label="${tt('复制这条命令', 'Copy this command')}">${KI.copy}</button></div>
          <p class="hint">${open ? tt('在这台机器的任何一个终端里运行，就进到这条会话正在用的终端：看到的和这里是同一场对话。', 'Run it in any terminal on this machine to get to the terminal this session is in: the same conversation as here.') : tt('这条会话没有终端在跑时，这条命令会先新开一个终端，接着上次的对话，再进去。', 'While no terminal runs this session, the command opens a new one first, on with its conversation, then goes in.')}</p>
          ${open && open.words ? `<p class="hint">${tt('或者直接进它那一组：', 'Or straight to its group: ')}<code>${esc(open.words)}</code></p>` : ''}
          ${s && s.loc ? `<button class="btn" data-act="jump">${I.jump}${tt('让本机终端切过去', 'Switch my terminal to it')}</button>` : ''}</section>`); wordsFill(box); TASKX.fill(box); });
  });
}
// (the button under a stopped session's box says what it will do: go on, or send what is written and go on)
function kGoLabel() {
  const b = $('#kGo'), say = !!String(($('#kText') || {}).value ?? '').trim();
  if (b && b.dataset.say !== String(say)) { b.dataset.say = String(say); b.innerHTML = say ? `${I.arrow}${tt('发送并继续', 'Send and go on')}` : `${KI.play}${tt('继续', 'Go on')}`; }
}
// (withText: what is in the box goes with it; 'key' is Enter in the box, which does nothing while the box is empty —
// a key pressed by mistake starts no agent. They leave the box as they go, and are back in it when they did not get there)
async function kResume(k, withText, key) {
  const at = `s:${k.id}`, text = withText ? wordsOf(at).trim() : '', buttons = document.querySelectorAll('[data-kresume]');
  if (withText && !text && key) { if ($('#kText')) $('#kText').focus(); return; }
  if (KV.resuming.has(k.id)) return;
  KV.resuming.add(k.id);
  const back = text && wordsOut(at, text), p = text && kSent(k, text, 'start', 'sending');
  if (p) kChatPaint(k, true);
  for (const b of buttons) b.disabled = true;
  let j;
  try { j = await kDo('resume', { id: k.id, text }); }
  finally { KV.resuming.delete(k.id); for (const b of buttons) b.disabled = false; }
  if (p && j.ok) { p.state = 'sent'; p.t = Date.now(); }
  if (p && !j.ok) { KV.sent[k.id] = (KV.sent[k.id] || []).filter(x => x !== p); back(); }
  KV.chatAt = 0;
  if (p) kChatPaint(k, true);
}

// ---------- a workspace ----------
function kBuildSpace() {
  if (route.key === '+') {
    // (a name and a folder, as one card in the middle of the page; folders sessions already run in, and not yet in a workspace, are offered to pick)
    const taken = d => (S.spaces || []).some(w => (w.places || []).some(p => d === p.show || d.startsWith(p.show + '/')));
    const dirs = ((S && S.dirs) || []).filter(d => !taken(d)), base = d => d.replace(/\/+$/, '').split('/').pop() || '';
    $('#view').innerHTML = `<div class="kn"><div class="kn-in wkn"><div class="wkn-h"><h1>${tt('新建工作区', 'New workspace')}</h1>
        <p>${tt('一个名字，加上它管的目录。在这个目录（包括子目录）里开的会话，自动归到它下面。', 'A name, and the folder it covers. Sessions opened in that folder, or below it, are in it.')}</p></div>
      <form class="wkn-card" id="spNew" autocomplete="off">
        <div class="wkn-f"><label for="spName">${tt('名字', 'Name')}</label><input class="field" id="spName" data-words="f:+name" maxlength="60" placeholder="${tt('比如 Sturnus', 'Sturnus, say')}"></div>
        <div class="wkn-f"><label for="spPath">${tt('目录', 'Folder')}</label><input class="field mono" id="spPath" data-words="f:+path" list="spDirs" spellcheck="false" placeholder="~/projects/…"><datalist id="spDirs">${dirs.map(d => `<option value="${esc(d)}">`).join('')}</datalist>
          ${dirs.length ? `<div class="wkn-dirs" role="group" aria-label="${tt('这台机器上用过的目录', 'Folders used on this machine')}">${dirs.slice(0, 8).map(d => `<button type="button" data-spdir="${esc(d)}" title="${esc(d)}">${I.folder}<span>${esc(d)}</span></button>`).join('')}</div>` : ''}
          <p class="hint">${tt('建好以后还能再加目录，也能拿掉。', 'More folders can be added later, and taken out.')}</p></div>
        <div class="wkn-foot"><a class="btn" href="#/">${tt('取消', 'Cancel')}</a><button class="btn primary" type="submit">${tt('建好工作区', 'Create workspace')}</button></div></form></div></div>`;
    const name = $('#spName'), path = $('#spPath'), hint = () => { name.placeholder = base(path.value.trim()) || tt('比如 Sturnus', 'Sturnus, say'); };
    wordsFill($('#spNew')); hint();
    path.addEventListener('input', hint);
    $('#spNew').addEventListener('click', e => {
      const el = e.target.closest('[data-spdir]');
      if (!el) return;
      wordsPut('f:+path', el.dataset.spdir); hint();
      for (const b of document.querySelectorAll('[data-spdir]')) b.classList.toggle('on', b === el);
      name.focus();
    });
    $('#spNew').addEventListener('submit', async e => {
      e.preventDefault();
      const p = path.value.trim(), n = name.value.trim() || base(p);  // (no name given: the folder's own)
      if (!n) { name.focus(); return; }
      const go = e.target.querySelector('[type=submit]'), sent = ['f:+name', 'f:+path'].map(x => [x, wordsOf(x)]);
      go.disabled = true;
      const j = await kDo('space', { do: 'add', name: n, paths: [p].filter(Boolean) });
      go.disabled = false;
      if (!j.ok) return;
      const more = sent.some(([x, was]) => wordsOf(x) !== was);  // (another one was begun in it meanwhile: it is not taken from under their hands)
      for (const [x, was] of sent) if (wordsOf(x) === was) wordsPut(x, '');
      if (!more && name.isConnected) location.hash = `#/w/${encodeURIComponent(j.id)}/folders`;
    });
    kFirst('#spName');
    return;
  }
  plBuildSpace();
}
function kDrawSpace() {
  if (route.key === '+') return;
  const sp = kSpace(route.key);
  if (sp && !$('#spHead')) { for (const x of ['spgone', 'sphead', 'spbody', 'plnoted']) delete sig[x]; plBuildSpace(); }  // (there again, after the page said it was gone)
  if (!sp) return draw('spgone', [route.key, LANG], () => { $('#view').innerHTML = `<div class="page"><div class="h-title"><h2>${tt('没有这个工作区了', 'That workspace is gone')}</h2></div><a class="btn" href="#/">${I.back}${tt('回到首页', 'Back to the first page')}</a></div>`; });
  const tab = route.tab, scopes = kScopes(sp);
  const tasks = (S.tasks || []).filter(x => scopes.has(x.scope)), boards = Object.values(S.boards || {}).filter(b => scopes.has(b.key));
  PL.space = sp.id;
  plSpaceHead(sp, boards.reduce((n, b) => n + (b.unread || 0), 0));
  if (tab === 'projects') return plSpaceProjects(sp);
  const body = $('#spBody');
  if (!body || (tab !== 'folders' && document.activeElement && body.contains(document.activeElement) && ['INPUT', 'TEXTAREA'].includes(document.activeElement.tagName))) return;
  if (tab === 'tasks') {
    const main = Object.values(S.projects || {}).find(p => p.path === (sp.places.find(x => x.main) || {}).path), scope = (main && main.key) || [...scopes].find(x => projOf(x)) || (wsOf(sp.id) ? sp.id : '');
    plSpaceTasks(sp, tasks, scope);
  } else if (tab === 'boards') {
    draw('spbody', ['boards', sp.id, boards.map(b => [b.key, b.unread, b.calls, b.last && b.last.at, b.name]), LANG], () => {
      stayPut(body, () => { body.innerHTML = boards.length ? `<div class="wk-rows">${boards.sort((a, b) => ((b.last || {}).at || 0) - ((a.last || {}).at || 0)).map(b => `<a class="wk-row" href="#/boards/${encodeURIComponent(b.key)}">
          <span class="mark sm pj">${I.chat}</span><span class="t"><b>${esc(b.name)}</b><small>${b.last ? `${esc(b.last.from)}：${esc(b.last.text.slice(0, 80))}` : tt('还没有人发言', 'Nothing posted yet')}</small></span>
          ${b.unread ? `<span class="n hot">${big(b.unread)}</span>` : ''}<span class="w">${b.last ? ago(b.last.at) : ''}</span></a>`).join('')}</div>`
        : `<div class="calm">${I.chat}${tt('这个工作区的目录里还没有讨论区：有会话在一个项目里发言后，那个项目的讨论区会出现在这里。', 'No discussions in this workspace’s folders yet: once a session posts in a project, its channel shows up here.')}</div>`; });
    });
  } else if (tab === 'folders') {
    draw('spbody', ['folders', sp.id, sp.places, LANG], () => {
      const had = wordsHeld();
      body.innerHTML = `<div class="h-title"><h2>${tt('关联的位置', 'What it covers')}</h2><span class="sub">${tt('在这些目录里开的会话（包括子目录），自动归到这个工作区；开新会话时也从这里选目录。', 'Sessions opened in these folders (or below them) are in this workspace; a new session picks its folder from here.')}</span></div>
        <div class="wk-rows">${sp.places.map(p => `<div class="wk-row"><span class="mark sm pj">${I.folder}</span><span class="t"><b class="mono">${esc(p.show)}</b><small>${tt('本机目录', 'A folder on this machine')}${p.there ? '' : tt('，现在不在了', ', no longer there')}</small></span>
            ${p.main ? `<span class="tag">${tt('新会话默认开在这里', 'New sessions open here')}</span>` : `<button class="btn" data-spmain="${esc(p.path)}">${tt('设为默认', 'Make default')}</button>`}
            <button class="ks-ib" data-spdrop="${esc(p.path)}" title="${tt('把这个目录从工作区里拿掉', 'Take this folder out of the workspace')}" aria-label="${esc(tt(`把 ${p.show} 从工作区里拿掉`, `Take ${p.show} out of the workspace`))}">${KI.x}</button></div>`).join('')}
          <form class="wk-row add" id="spAdd" autocomplete="off"><input class="field" id="spAddPath" data-words="f:${esc(sp.id)}" list="spDirs" placeholder="${tt('再加一个本机目录：~/projects/…', 'Another folder on this machine: ~/projects/…')}" aria-label="${tt('要加的目录', 'Folder to add')}"><datalist id="spDirs">${(S.dirs || []).map(d => `<option value="${esc(d)}">`).join('')}</datalist>
            <button class="btn" type="submit">${I.plus}${tt('添加', 'Add')}</button><span class="hint">${tt('远程存储以后再支持', 'Remote storage comes later')}</span></form></div>
        <p class="hint">${tt('拿掉一个目录不会动磁盘上的任何东西；开在里面的会话会变成「未归入工作区」。', 'Taking a folder out touches nothing on disk; sessions opened in it are then in no workspace.')}</p>
        <div class="wk-danger"><button class="btn" data-spdel>${tt('删除这个工作区', 'Delete this workspace')}</button><span class="hint">${tt('只删这个分组：目录、会话和对话都留着，会话变成「未归入工作区」。', 'Only the grouping goes: folders, sessions and conversations stay; its sessions are then in no workspace.')}</span></div>`;
      wordsFill(body);
      $('#spAdd').addEventListener('submit', async e => {
        e.preventDefault();
        const key = `f:${sp.id}`, path = wordsOf(key).trim();
        if (!path) return $('#spAddPath').focus();
        const back = wordsOut(key, path), j = await kDo('space', { do: 'place_add', id: sp.id, path });
        if (!j.ok) back();
      });
      if (had && !had.el.isConnected) wordsBack(had);
    });
  }
}
// (a session as a row of a page's list: what it is, how it stands, where, when; and what can be done with it at once)
function kLine(k, inside) {
  const [st, label] = kStand(k), s = kLive(k), sp = kSpace(k.space);
  return `<div class="wk-row${inside ? ' in' : ''}">${mark(k.kind, st, 'sm')}<a class="t" href="${kHref(k)}"><b>${esc(kTitle(k))}</b><small>${esc(plSays(k))}</small></a>
    <span class="w where">${route.name === 'all' ? esc(sp ? sp.name : tt('未归入', 'None')) + ' · ' : ''}${k.matter && !inside && k.matter.title !== folder(k.folder) ? esc(k.matter.title) + ' · ' : ''}<span class="mono">${esc(folder(k.folder))}${k.branch ? ' / ' + esc(k.branch) : ''}</span></span>
    <span class="kchip ${st}"><i></i>${esc(k.archived ? tt('已归档', 'Archived') : label)}</span><span class="w">${ago(s ? s.at || s.since : k.at)}</span>
    ${k.archived ? `<button class="btn" data-kdo="unarchive" data-kid="${esc(k.id)}">${tt('取消归档', 'Unarchive')}</button><button class="btn" data-kdo="delete" data-kid="${esc(k.id)}">${tt('删除', 'Delete')}</button>` : !s ? `<button class="btn" data-kresume data-kid="${esc(k.id)}">${KI.play}${tt('继续', 'Go on')}</button>` : ''}</div>`;
}

// ---------- every session, the archived too ----------
function kBuildAll() {
  $('#view').innerHTML = `<div class="page"><div class="h-title"><h2>${tt('全部会话', 'All sessions')}</h2><span class="sub" id="allSub"></span>
    <div class="right"><div class="seg" id="allShow"></div></div></div>
    <input class="field" id="allQ" type="search" value="${esc(KV.allQ)}" placeholder="${tt('按名字、工作区、目录找', 'Find by title, workspace, folder')}" aria-label="${tt('找会话', 'Find a session')}" autocomplete="off"><div id="allList"></div></div>`;
  $('#allQ').addEventListener('input', e => { KV.allQ = e.target.value; delete sig.all; render(); });
  kAll(true);
}
function kDrawAll() {
  kAll();
  const all = KV.all || S.kept || [], q = KV.allQ.trim().toLowerCase();
  const hit = k => !q || [kTitle(k), k.name, k.show, (kSpace(k.space) || {}).name, FULL[k.kind] || k.kind].some(x => String(x || '').toLowerCase().includes(q));
  const rows = all.filter(k => (KV.allShow === 'archived' ? k.archived : !k.archived) && hit(k));
  draw('all', [KV.allShow, q, rows.map(k => [k.id, kTitle(k), kStand(k), kBand(k), kBand(k) < 2 ? 0 : kStirred(k), k.at, k.archived, k.matter && k.matter.title]), all.length, LANG, Math.floor(Date.now() / 60000)], () => {
    $('#allSub').textContent = tt(`${all.filter(k => !k.archived).length} 条在用，${all.filter(k => k.archived).length} 条已归档`, `${all.filter(k => !k.archived).length} open, ${all.filter(k => k.archived).length} archived`);
    $('#allShow').innerHTML = [['open', tt('在用的', 'Open')], ['archived', tt('已归档', 'Archived')]].map(([x, l]) => `<button data-allshow="${x}" class="${KV.allShow === x ? 'on' : ''}">${l}</button>`).join('');
    $('#allList').innerHTML = rows.length ? `<div class="wk-rows">${rows.slice().sort(kOrder).slice(0, 400).map(k => kLine(k)).join('')}</div>`
      : `<div class="calm">${I.check}${KV.allShow === 'archived' ? tt('没有归档的会话。归档是你自己点的，不会按时间自动归档。', 'Nothing archived. Archiving is your own doing; nothing is archived by time.') : tt('没有找到。', 'Nothing found.')}</div>`;
  });
}

// ---------- what runs by the clock ----------
const kEvery = e => { const m = String(e).match(/^(daily|weekdays|hours) (.+)$/) || []; return m[1] === 'hours' ? tt(`每隔 ${m[2]} 小时`, `every ${m[2]} h`) : m[1] === 'weekdays' ? tt(`工作日 ${m[2]}`, `weekdays at ${m[2]}`) : tt(`每天 ${m[2]}`, `every day at ${m[2]}`); };
function kBuildPlans() {
  const spaces = (S && S.spaces || []).filter(w => !w.archived), kinds = Object.keys((S && S.launch) || {}).filter(k => FULL[k]);
  $('#view').innerHTML = `<div class="page narrow"><div class="h-title"><h2>${tt('定时', 'By the clock')}</h2></div><p class="pl-lead">${tt('到点就开一条新会话去做一件事。做完后空闲半小时，它的终端会自动停掉；会话留着，随时能看、能继续。你在里面说过话、或者把它置顶了，就不会自动停。', 'When its time comes, a new session is started to do one thing. Half an hour after it comes to rest its terminal is stopped; the session stays, to read and to go on with. One you have spoken in, or pinned, is not stopped.')}</p>
    <form class="pl-new" id="plNew" autocomplete="off"><input class="field" id="plTitle" aria-label="${tt('名字', 'Name')}" placeholder="${tt('名字，比如：每天早上看一眼构建', 'A name: Look at the build every morning, say')}">
      <textarea class="area" id="plPrompt" rows="3" aria-label="${tt('到点时交给它的话', 'What it is told when the time comes')}" placeholder="${tt('到点时交给它的话', 'What it is told when the time comes')}"></textarea>
      <div class="row"><select class="sel" id="plWhere" aria-label="${tt('在哪个目录做', 'In which folder')}">${spaces.flatMap(w => w.places.map(p => `<option value="${esc(w.id)}|${esc(p.path)}">${esc(w.name)} · ${esc(p.show)}</option>`)).join('') || `<option value="">${tt('先建一个工作区', 'Make a workspace first')}</option>`}</select>
        <select class="sel" id="plKind" aria-label="Agent">${kinds.map(k => `<option value="${k}">${FULL[k]}</option>`).join('')}</select>
        <select class="sel" id="plType" aria-label="${tt('什么时候做', 'When')}"><option value="daily">${tt('每天', 'Every day')}</option><option value="weekdays">${tt('工作日', 'Weekdays')}</option><option value="hours">${tt('每隔几小时', 'Every few hours')}</option></select>
        <input class="field" id="plTime" type="time" value="09:00" aria-label="${tt('几点', 'At')}"><input class="field" id="plHours" type="number" min="1" max="999" value="6" hidden aria-label="${tt('几小时一次', 'Hours between')}">
        <span class="sp"></span><button class="btn primary" type="submit">${I.plus}${tt('加上', 'Add')}</button></div></form>
    <div id="plList"></div></div>`;
  $('#plType').addEventListener('change', e => { $('#plHours').hidden = e.target.value !== 'hours'; $('#plTime').hidden = e.target.value === 'hours'; });
  $('#plNew').addEventListener('submit', async e => {
    e.preventDefault();
    const [space, folder] = ($('#plWhere').value || '|').split('|'), type = $('#plType').value;
    const j = await kDo('plan', { do: 'add', title: $('#plTitle').value.trim(), prompt: $('#plPrompt').value.trim(), kind: $('#plKind').value, space, folder, every: type === 'hours' ? `hours ${parseInt($('#plHours').value, 10) || 0}` : `${type} ${$('#plTime').value}` });
    if (j.ok) { $('#plTitle').value = ''; $('#plPrompt').value = ''; }
  });
}
function kDrawPlans() {
  const plans = S.plans || [];
  const sys = (S.addons || []).filter(a => !a.error && a.tasks.length);  // (what add-ons do by the clock: shown under the person's own list)
  draw('plans', [plans, (S.kept || []).map(k => [k.id, k.title]), LANG, Math.floor(Date.now() / 60000), sys], () => {
    $('#plList').innerHTML = plans.length ? `<div class="wk-rows">${plans.map(p => `<div class="wk-row pl${p.live ? '' : ' off'}"><span class="mark sm pj">${KI.clock}</span>
      <div class="t"><b>${esc(p.title)}</b><small>${esc(kEvery(p.every))} · ${esc(FULL[p.kind] || p.kind)} · <span class="mono">${esc(home(p.folder))}</span></small>
        <small>${p.live && p.next ? tt('下一次：', 'Next: ') + esc(kDay(p.next)) : tt('已关掉', 'Switched off')}${p.runs.length ? tt('；做过的：', '; runs: ') + p.runs.slice(0, 5).map(r => kOf(r.kept) ? `<a class="lnk" href="#/k/${encodeURIComponent(r.kept)}">${esc(kDay(r.at))}</a>` : esc(kDay(r.at))).join(tt('、', ', ')) : ''}</small></div>
      <label class="check"><input type="checkbox" data-plon="${esc(p.id)}" ${p.live ? 'checked' : ''}> ${tt('开着', 'On')}</label>
      <button class="btn" data-plrun="${esc(p.id)}">${KI.play}${tt('现在做一次', 'Run now')}</button>
      <button class="ks-ib" data-pldel="${esc(p.id)}" title="${tt('删除', 'Delete')}" aria-label="${esc(tt(`删除「${p.title}」`, `Delete “${p.title}”`))}">${KI.x}</button></div>`).join('')}</div>`
      : `<div class="calm">${KI.clock}${tt('还没有定时的事。', 'Nothing is set by the clock yet.')}</div>`;
    if (sys.length) $('#plList').innerHTML += `<h3 class="pl-sys">${tt('插件按时做的', 'What add-ons do by the clock')}</h3>
      <div class="wk-rows">${sys.map(a => a.tasks.map(k => `<div class="wk-row pl${a.on ? '' : ' off'}"><span class="mark sm pj">${KI.clock}</span>
        <div class="t"><b>${aw(a.name)} · ${aw(k.name)}</b><small>${adEvery(k.every)}${aw(k.about) ? ' · ' + aw(k.about) : ''}</small>
          <small>${a.on ? (k.busy ? tt('正在做', 'At work now') : k.next ? tt('下一次：', 'Next: ') + esc(kDay(k.next)) : '') : tt('插件关着（在 设置 → 插件 里打开）', 'The add-on is off (switch it on under Settings → Add-ons)')}${!k.busy && adLast(k) ? tt('；', '; ') + adLast(k) : ''}</small></div>
        <button class="btn" data-ad-task="${esc(a.id)}:${esc(k.id)}" ${k.busy || !a.on ? 'disabled' : ''}>${KI.play}${tt('现在做一次', 'Run now')}</button></div>`).join('')).join('')}</div>`;
  });
}

// ---------- telling the person, when the page is not in front: a session needs them, or has finished its turn ----------
function kBeep() {
  try {
    const ac = new (window.AudioContext || window.webkitAudioContext)(), o = ac.createOscillator(), g = ac.createGain();
    o.connect(g); g.connect(ac.destination); o.frequency.value = 660; g.gain.setValueAtTime(.0001, ac.currentTime);
    g.gain.exponentialRampToValueAtTime(.12, ac.currentTime + .02); g.gain.exponentialRampToValueAtTime(.0001, ac.currentTime + .35);
    o.start(); o.stop(ac.currentTime + .4); o.onended = () => ac.close();
  } catch {}
}
function kNotify() {
  const now = {}, first = !KNOT.was;
  // (by its turn: one that has answered is told of then, whatever it left running)
  for (const k of S.kept || []) now[k.id] = (kLive(k) || {}).busy_back ? 'idle' : kStand(k)[0];
  const was = KNOT.was || {};
  KNOT.was = now;
  if (first || !KNOT.on || !('Notification' in window) || Notification.permission !== 'granted') return;
  const NEED = KNEED;  // (stopped at a prompt of its own; a turn that has ended is told as that)
  for (const k of S.kept || []) {
    const a = was[k.id], b = now[k.id], s = kLive(k);
    if (!a || a === b || (document.hasFocus() && route.kept === k.id)) continue;
    const title = NEED.includes(b) && !NEED.includes(a) ? tt(`${kTitle(k)}：停下来等你回答`, `${kTitle(k)}: stopped for your answer`) : a === 'working' && b === 'idle' ? (s && s.busy_back ? (s.awaits || []).length && !backOwn(s) ? tt(`${kTitle(k)}：这一轮答完了，在等另一个会话回答`, `${kTitle(k)}: finished its turn, and waits for another session’s answer`) : tt(`${kTitle(k)}：这一轮答完了，后台还在跑`, `${kTitle(k)}: finished its turn, with something still running`) : tt(`${kTitle(k)}：这一轮做完了`, `${kTitle(k)}: finished its turn`)) : '';
    if (!title) continue;
    try {
      const n = new Notification(title, { body: (s && (needOf(s) || s.summary)) || '', tag: k.id, icon: 'icon-180.png' });
      n.onclick = () => { window.focus(); location.hash = kHref(k); n.close(); };
    } catch {}
    if (KNOT.sound) kBeep();
  }
}

// ---------- looking back: the report of a day, a week, a month, a year ----------
// (Written by the deck itself once a day, a week, a month, a year is over (review.py); the page only shows them. One whose
// time still runs is written when it is opened. Looking back: what was done, what is left, what went wrong, what was
// learnt. Looking forward: ideas, what could be a project of its own, what is worth going deeper into; and, for a week,
// what was found outside on its subjects.)
const RV = { v: null, at: 0, want: '', news: 0, n: 0, got: 0, drawn: null };  // (n, got: how many times it was asked for, and which of them was answered last; drawn: the report that stands on the page)
const RSPAN = { day: ['日报', 'Day'], week: ['周报', 'Week'], month: ['月报', 'Month'], year: ['年报', 'Year'] };
const RMON = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'], RWD = ['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat'];
function rvDays(span, key) {  // (the first and the last day of a span, each at noon)
  if (span === 'week') {
    const [y, w] = key.split('-W').map(Number), j4 = new Date(y, 0, 4, 12), a = new Date(y, 0, 4 - ((j4.getDay() + 6) % 7) + (w - 1) * 7, 12);
    return [a, new Date(a.getFullYear(), a.getMonth(), a.getDate() + 6, 12)];
  }
  const [y, m, d] = key.split('-').map(Number);
  return span === 'day' ? [new Date(y, m - 1, d, 12), new Date(y, m - 1, d, 12)] : span === 'month' ? [new Date(y, m - 1, 1, 12), new Date(y, m, 0, 12)] : [new Date(y, 0, 1, 12), new Date(y, 11, 31, 12)];
}
function rvName(span, key, short) {  // (a span as the person reads it; SHORT: as one of a row of them)
  const [a, b] = rvDays(span, key), wd = d => tt('周' + '日一二三四五六'[d.getDay()], RWD[d.getDay()]), md = d => tt(`${d.getMonth() + 1}月${d.getDate()}日`, `${RMON[d.getMonth()]} ${d.getDate()}`);
  if (span === 'day') return short ? `${a.getMonth() + 1}/${a.getDate()}` : tt(`${md(a)} ${wd(a)}`, `${wd(a)}, ${md(a)}`);
  if (span === 'week') return short ? `${a.getMonth() + 1}/${a.getDate()}–${a.getMonth() === b.getMonth() ? '' : b.getMonth() + 1 + '/'}${b.getDate()}` : `${md(a)} – ${a.getMonth() === b.getMonth() ? tt(`${b.getDate()}日`, b.getDate()) : md(b)}`;
  if (span === 'month') return short ? tt(`${a.getMonth() + 1}月`, RMON[a.getMonth()]) : tt(`${a.getFullYear()}年${a.getMonth() + 1}月`, `${RMON[a.getMonth()]} ${a.getFullYear()}`);
  return tt(`${a.getFullYear()}年`, `${a.getFullYear()}`);
}
async function rvLoad(span, key) {
  const want = `${span}/${key}`, n = ++RV.n;
  const news = (S && S.review || {}).new || 0;
  RV.want = want; RV.at = Date.now(); RV.news = news;
  try {
    const v = await (await fetch(`/api/review?span=${span}&key=${encodeURIComponent(key || '')}`, { cache: 'no-store' })).json();
    if (RV.want !== want || n < RV.got || !v.span) return;  // (asked for before the one that was answered last: an older report may be in it)
    RV.got = n;
    v.news = news;
    RV.v = v;
    // (an address that names no span was answered with the one that runs now: the address is put right, not asked for again and again)
    if (route.name === 'review' && route.key && v.key !== route.key) return location.replace(`#/review/${v.span}/${v.key}`);
    render();
  } catch {}
}
// (the report written last, of the latest of each span: its span and its key. What was found outside is its week's)
function rvNewest() {
  const rv = (S && S.review) || {}, all = Object.keys(RSPAN).filter(x => rv[x] && rv[x].key).sort((a, b) => (rv[b].made || 0) - (rv[a].made || 0)), at = all.length && (rv.new || 0) > (rv[all[0]].made || 0) && rv.week ? 'week' : all[0];
  return at ? [at, rv[at].key] : ['', ''];
}
const rvKey = () => route.key || (((S || {}).review || {})[route.span] || {}).key || '';  // (no span named: the last one that is finished)
function kBuildReview() {
  $('#view').innerHTML = `<div class="rv"><div class="rv-top" id="rvTop"></div><div id="rvBody"></div><div class="rv-plug" id="rvPlug"></div></div>`;
  RV.v = RV.drawn = null;
  store.set('deck.rvSpan', route.span);
  rvLoad(route.span, rvKey());
}
// (the sessions an item came from: each a way to its conversation; one that is gone from the record by its title alone)
function rvFrom(ids, titles) {
  const out = (ids || []).map(id => { const k = kOf(id), name = k ? kTitle(k) : (titles || {})[id]; const to = k && (phone() ? (kLive(k) ? `#/s/${encodeURIComponent(kLive(k).id)}` : '') : kHref(k)); return name ? (to ? `<a class="rv-s" href="${to}" title="${esc(name)}">${esc(name)}</a>` : `<span class="rv-s" title="${esc(name)}">${esc(name)}</span>`) : ''; }).filter(Boolean);
  return out.length ? `<div class="rv-ss">${out.slice(0, 3).join('')}${out.length > 3 ? `<span class="rv-s more">+${out.length - 3}</span>` : ''}</div>` : '';
}
function rvDoc(v) {
  const b = v.body, T = b.sessions, st = b.stats || {}, n = x => Number(x || 0).toLocaleString();
  const go = text => `<button class="ks-ib rv-go" data-rvgo="${esc(text)}" title="${tt('开一条新会话做这件事', 'Start a session on this')}" aria-label="${tt('开一条新会话做这件事', 'Start a session on this')}">${I.plus}</button>`;
  const sec = (cls, name, rows, none) => `<section class="rv-sec ${cls}"><h3>${name}${rows.length ? `<i>${rows.length}</i>` : ''}</h3>${rows.join('') || `<p class="rv-none">${none}</p>`}</section>`;
  const STN = { done: tt('做完了', 'Done'), going: tt('还在做', 'Under way'), stuck: tt('卡住了', 'Stuck') };
  const work = b.work.map(x => `<div class="rv-w"><div class="rv-wh"><b>${esc(x.thing)}</b>${x.project ? `<span class="rv-pj">${esc(x.project)}</span>` : ''}<span class="rv-st ${x.state}">${STN[x.state]}</span></div>
    ${x.did.length ? `<ul>${x.did.map(d => `<li>${esc(d)}</li>`).join('')}</ul>` : ''}${rvFrom(x.s, T)}</div>`);
  const open = b.open.map(x => `<div class="rv-o"><span class="rv-who${x.who === 'me' ? ' me' : ''}">${x.who === 'me' ? tt('等你', 'You') : 'agent'}</span><div><b>${esc(x.what)}</b>${x.next ? `<p>${esc(x.next)}</p>` : ''}${rvFrom(x.s, T)}</div></div>`);
  const probs = b.problems.map(x => `<div class="rv-o"><span class="rv-who${x.fixed ? ' ok' : ' bad'}">${x.fixed ? tt('解决了', 'Fixed') : tt('没解决', 'Open')}</span><div><b>${esc(x.what)}</b>${x.cause ? `<p>${tt('原因：', 'Cause: ')}${esc(x.cause)}</p>` : ''}${rvFrom(x.s, T)}</div></div>`);
  const less = b.lessons.map(x => `<div class="rv-l"><p>${esc(x.what)}</p>${rvFrom(x.s, T)}</div>`);
  const ideas = b.ideas.map(x => `<div class="rv-i"><div><p>${esc(x.what)}</p><small>${x.by === 'user' ? tt('你提的', 'Yours') : tt('agent 提的', 'An agent’s')}</small>${rvFrom(x.s, T)}</div>${go(x.what)}</div>`);
  const projs = b.projects.map(x => `<div class="rv-i"><div><b>${esc(x.name)}</b><p>${esc(x.why)}</p>${rvFrom(x.s, T)}</div>${go(`${x.name}：${x.why}`)}</div>`);
  const digs = b.dig.map(x => `<div class="rv-i"><div><b>${esc(x.what)}</b><p>${esc(x.why)}</p>${rvFrom(x.s, T)}</div>${go(`${x.what}。${x.why}`)}</div>`);
  const all = (st.spaces || []).reduce((a, x) => a + x[1], 0) || 1, sp = (st.spaces || []).filter(x => x[1] * 100 / all >= 1);  // (a share under one in a hundred is not drawn)
  return `<header class="rv-h"><h1>${esc(b.headline)}</h1>${b.shape ? `<p class="rv-shape">${esc(b.shape)}</p>` : ''}
      <div class="rv-nums"><span><b>${n(st.sessions)}</b>${tt('条会话', 'sessions')}</span><span><b>${n(st.asks)}</b>${tt('次你说的话', 'times you spoke')}</span><span><b>${n(st.steps)}</b>${tt('步 agent 的操作', 'agent steps')}</span><span><b>${n(st.done)}</b>${tt('件任务做完', 'tasks done')}</span>${v.span !== 'day' ? `<span><b>${n(st.days)}</b>${tt('天有活动', 'days at work')}</span>` : ''}</div>
      ${sp.length > 1 ? `<div class="rv-bar" title="${tt('这段时间的对话落在哪些工作区', 'Which workspaces the talk of this span was in')}">${sp.map(([name, c], i) => `<span style="flex:${c}" class="c${i % 6}"></span>`).join('')}</div>
        <div class="rv-keys">${sp.map(([name, c], i) => `<span><i class="c${i % 6}"></i>${esc(name || tt('未归入工作区', 'In no workspace'))}<small>${Math.round(c * 100 / all)}%</small></span>`).join('')}</div>` : ''}</header>
    <div class="rv-grid">${sec('work', tt('做了什么', 'What was done'), work, tt('没有记下做成的事。', 'Nothing done was noted.'))}
      ${sec('open', tt('没结束，要跟进的', 'Not finished, to follow up'), open, tt('没有留下要跟进的事。', 'Nothing was left to follow up.'))}
      ${sec('probs', tt('遇到的问题', 'Problems met'), probs, tt('没有记下问题。', 'No problems were noted.'))}
      ${sec('less', tt('经验', 'Lessons'), less, tt('这段时间没有值得单独记的经验。', 'No lesson worth noting in this span.'))}</div>
    <h2 class="rv-part">${tt('往前看', 'Looking forward')}</h2>
    <div class="rv-grid three">${sec('ideas', tt('想法', 'Ideas'), ideas, tt('没有新想法。', 'No new ideas.'))}${sec('projs', tt('可以单独做成项目的', 'Could be a project of its own'), projs, tt('没有看出来。', 'None seen.'))}${sec('digs', tt('值得继续挖的', 'Worth going deeper into'), digs, tt('没有看出来。', 'None seen.'))}</div>`;
}
function rvLook(v) {  // (a week's look outside: by subject, what was found; or how to get one)
  if (v.span !== 'week' || !v.body) return '';
  const L = v.look, host = u => { try { return new URL(u).hostname.replace(/^www\./, ''); } catch { return ''; } };
  const head = `<h2 class="rv-part">${tt('外面的新东西', 'From outside')}<small>${tt('按这一周在做的事，到网上找来的', 'Found on the web, by what this week was about')}</small></h2>`;
  const again = v.can_look && !v.looking ? `<button class="btn" data-rvdo="look">${L ? tt('重新找一遍', 'Look again') : tt('现在去找', 'Look now')}</button>` : '';
  if (v.looking) return `${head}<div class="rv-wait"><i class="spin"></i>${tt('正在找：先从周报里定题目，再去搜索，要一两分钟。', 'Looking: subjects are drawn from the report, then searched for; a minute or two.')}</div>`;
  if (v.look_error) return `${head}<div class="rv-wait bad">${tt('没找成：', 'It failed: ')}${esc(v.look_error)}${again}</div>`;
  if (!L) return `${head}<div class="rv-wait">${v.can_look ? ((S.review || {}).look ? tt('这一周还没有找过。刚结束的那一周会自己去找；别的周要找，点右边。', 'Not looked for yet. The week that has just ended is looked for by itself; for another, ask here.') : tt('周报写好后自动去找的开关关着（设置 → 助手与模型）。', 'Looking by itself is switched off (Settings → Assistant & models).')) : tt('简报模型用 Claude Code 时才能搜索（设置 → 助手与模型）。', 'Searching needs Claude Code as the review model (Settings → Assistant & models).')}${again}</div>`;
  const topics = L.topics.map(t => `<div class="rv-t"><div class="rv-th"><span class="rv-fl">${esc(t.name)}</span><b>${esc(t.topic)}</b><p>${esc(t.why)}</p><small title="${tt('交给搜索的词', 'The words searched for')}">${KI.find}${t.queries.map(esc).join(' · ')}</small></div>
    <div class="rv-fs">${t.finds.filter(f => /^https?:\/\//.test(f.url)).map(f => `<a class="rv-f" href="${esc(f.url)}" target="_blank" rel="noopener noreferrer"><b>${esc(f.title)}</b><small>${esc(host(f.url))}${f.when ? ' · ' + esc(f.when) : ''}</small><p>${esc(f.what)}</p>${f.use ? `<p class="use">${esc(f.use)}</p>` : ''}</a>`).join('') || `<p class="rv-none">${tt('没搜到合适的。', 'Nothing fitting was found.')}</p>`}</div></div>`);
  return `${head}${topics.join('') || `<div class="rv-wait">${tt('这一周没有定出要找的题目。', 'No subjects were drawn from this week.')}</div>`}
    <div class="rv-foot"><span>${tt('交给搜索的只有上面这些题目和搜索词；其中带有你的工作区、项目目录名字的，事先去掉了。网上的内容没有核对过，点开原文再信。', 'Only the subjects and search words above were given to the search; those naming a workspace or project folder of yours were taken out first. What is on the web was not checked: read the source.')}</span>${again}</div>`;
}
function kDrawReview() {
  const span = route.span, v = RV.v && RV.v.span === span && (!route.key || RV.v.key === route.key) ? RV.v : null, rv = S.review || {};
  const waiting = v && (v.asked || v.looking);
  if (Date.now() - RV.at > (!v || waiting ? 2500 : 90000) || (v && (rv.new || 0) > RV.news)) rvLoad(span, v ? v.key : rvKey());
  const key = v ? v.key : route.key, busy = rv.busy;
  // (as many of the spans beside this one as the row has room for, this one in their middle)
  const cnt = Math.max(3, Math.min(11, Math.floor(((($('#rvTop') || {}).clientWidth || 900) - 76) / { day: 58, week: 96, month: 58, year: 70 }[span])));
  draw('rv-top', [span, key, v && [v.before, v.after, v.keys], busy, rv.left, LANG, cnt], () => {
    const ks = v ? v.keys : [], i = Math.max(0, ks.findIndex(x => x.key === key)), from = Math.max(0, Math.min(i - Math.floor(cnt / 2), ks.length - cnt)), win = ks.slice(from, from + cnt);
    const arrow = (k, d) => `<a class="ks-ib${k ? '' : ' off'}" ${k ? `href="#/review/${span}/${k}"` : 'aria-disabled="true"'} title="${d < 0 ? tt('前一份', 'The one before') : tt('后一份', 'The one after')}" aria-label="${d < 0 ? tt('前一份', 'The one before') : tt('后一份', 'The one after')}"><span class="chev ${d < 0 ? 'l' : 'r'}">${I.chev}</span></a>`;
    $('#rvTop').innerHTML = `<div class="rv-bar1"><h2>${tt('简报', 'Briefings')}</h2><div class="seg">${Object.keys(RSPAN).map(x => `<a class="${x === span ? 'on' : ''}" href="#/review/${x}">${tt(...RSPAN[x])}</a>`).join('')}</div><span class="sp"></span>
        ${busy ? `<span class="rv-busy"><i class="spin"></i>${busy[0] === 'look' ? tt(`正在找外面的新东西：${rvName('week', busy[1])}`, `Looking outside: ${rvName('week', busy[1])}`) : tt(`正在写${RSPAN[busy[0]][0]}：${rvName(busy[0], busy[1])}`, `Writing the ${RSPAN[busy[0]][1].toLowerCase()}: ${rvName(busy[0], busy[1])}`)}</span>` : rv.left ? `<span class="rv-busy">${tt(`还有 ${rv.left} 份等着写`, `${rv.left} more to write`)}</span>` : ''}</div>
      <div class="rv-strip">${arrow(v && v.before, -1)}<div class="rv-ps">${win.map(x => `<a class="rv-p${x.key === key ? ' on' : ''}${x.made ? '' : ' no'}" href="#/review/${span}/${x.key}" title="${esc(x.head || rvName(span, x.key))}">${esc(rvName(span, x.key, true))}${span === 'day' ? `<small>${tt('日一二三四五六'[rvDays(span, x.key)[0].getDay()], RWD[rvDays(span, x.key)[0].getDay()])}</small>` : ''}</a>`).join('')}</div>${arrow(v && v.after, 1)}</div>`;
  });
  draw('rv-body', [v, LANG, v && v.body && Object.keys(v.body.sessions || {}).map(id => { const k = kOf(id); return k && kTitle(k); }), rv.on, rv.look], () => {
    if (!v) { $('#rvBody').innerHTML = `<div class="rv-wait"><i class="spin"></i>${tt('正在读…', 'Reading…')}</div>`; return; }
    const when = `<div class="rv-when"><b>${esc(rvName(v.span, v.key))}</b>${v.running ? `<span class="rv-tag">${tt('还没结束，到现在为止', 'Still running: so far')}</span>` : ''}${v.made && v.body ? `<span class="hint">${tt('写于 ', 'Written ')}${esc(kDay(v.made))}</span>` : ''}
      ${v.body && !waiting && !v.error ? `<button class="btn" data-rvdo="anew" title="${tt('按现在的记录重新写这一份', 'Write this one again from the record as it is now')}">${tt('重新写', 'Write again')}</button>` : ''}</div>`;
    const what = tt(...RSPAN[v.span]);
    const failed = v.error && !v.asked ? `<div class="rv-wait bad${v.body ? ' slim' : ''}"><span>${v.body ? tt('重新写没写成，下面还是原来那份：', 'Writing it again failed; below is the earlier one: ') : tt(`这份${what}没写成：`, `This report was not written: `)}${esc(v.error)}</span><button class="btn" data-rvdo="anew">${tt('再试一次', 'Try again')}</button></div>` : '';
    let body;
    RV.drawn = null;
    if (failed && !v.body) body = failed;
    else if (!v.has || v.empty) body = `<div class="rv-wait">${tt('这段时间没有记录。', 'Nothing was said in this span.')}</div>`;
    else if (waiting && !v.body) body = `<div class="rv-wait"><i class="spin"></i>${v.busy && v.busy[0] !== 'look' && (v.busy[0] !== v.span || v.busy[1] !== v.key) ? tt(`正在写这份${what}，先写它要读的：${RSPAN[v.busy[0]][0]} ${rvName(v.busy[0], v.busy[1])}`, `Writing this report; first what it is read from: ${rvName(v.busy[0], v.busy[1])}`) : tt(`正在写这份${what}，一般不到一分钟。`, 'Writing this report: under a minute as a rule.')}</div>`;
    else if (!v.body) body = `<div class="rv-wait">${tt(`这份${what}还没写。`, 'This report is not written yet.')}<button class="btn" data-rvdo="anew">${tt('现在写', 'Write it now')}</button></div>`;
    else body = `${failed}${v.asked ? `<div class="rv-wait slim"><i class="spin"></i>${tt('正在按新的记录重新写，写好后这里会换成新的。', 'Being written again from the newer record; this page changes when it is done.')}</div>` : ''}${rvDoc(v)}${rvLook(v)}`;
    $('#rvBody').innerHTML = `<article class="rv-doc">${when}${body}</article>`;
    if (v.body && !v.empty && v.has) RV.drawn = { is: [v.span, v.key].join(), news: v.news };
  });
  // (looked at: the report written last stands on the page, read since it was written, and the page is in sight. One that
  // waits to be drawn, an older one, or a page left open in a tab behind, has not shown it)
  if (RV.drawn && RV.drawn.news >= (rv.new || 0) && RV.drawn.is === rvNewest().join() && !document.hidden && (rv.new || 0) > store.get('deck.rvSeen', 0)) store.set('deck.rvSeen', rv.new);
  // (what built-in plugins add below the report: desk.js)
  if (window.dkPlugParts) dkPlugParts('review', $('#rvPlug'));
}

// ---------- the frame ----------
window.drawRail = function () { if (phone()) OLD.drawRail(); };
window.drawSide = function () { if (phone()) OLD.drawSide(); };
// (another page: the small menus of the one before are shut, however one came here. The desk is built without this side:
// one left open behind it would take that page's Escape, which calls back what is about to be sent)
const kMenusShut = () => { KV.places = KV.menu = KV.arr = KV.model = KV.place = KV.acct = false; PL.way = PL.q = ''; };
window.build = function () {
  kMenusShut();
  if (phone() && route.name === 'review') { closeOverlays(); $('#crumbs').innerHTML = `${I.chev}<b>${tt('简报', 'Briefings')}</b>`; return kBuildReview(); }
  if (phone() && ['agents', 'rules'].includes(route.name)) { closeOverlays(); $('#crumbs').innerHTML = `${I.chev}<b>Agent</b>`; return route.name === 'rules' ? kBuildRules() : kBuildAgents(); }
  const mine = kPlugPage(route.name);
  if (phone() && mine) { closeOverlays(); $('#crumbs').innerHTML = `${I.chev}<b>${esc(tt(mine.zh, mine.en))}</b>`; return mine.build(); }
  if (phone() && (route.on || route.at)) {  // (a new session's page, by its address: the page of what it is for, and the form over it)
    const { on, at } = route;
    readdress(on ? `#/m/${encodeURIComponent(on)}` : projOf(at) ? `#/p/${encodeURIComponent(at)}` : kSpace(at) ? `#/w/${encodeURIComponent(at)}` : '#/');
    route = parseRoute(); window.build();
    return void (on ? kNewPhone(on) : newAt(at));
  }
  if (phone() && route.name === 'space') { closeOverlays(); return kBuildSpace(); }
  if (phone() && route.rest) { closeOverlays(); return kBuildRest(); }
  if (phone()) return OLD.build();
  closeOverlays();
  const r = route;
  if (r.name === 'home') kBuildHome();
  else if (r.name === 'need') kBuildNeed();
  else if (r.name === 'session' && r.kept) kBuildKept();
  else if (r.name === 'space') kBuildSpace();
  else if (r.name === 'all') kBuildAll();
  else if (r.name === 'plans') kBuildPlans();
  else if (r.name === 'agents') kBuildAgents();
  else if (r.name === 'rules') kBuildRules();
  else if (r.name === 'review') kBuildReview();
  else if (mine) mine.build();
  else OLD.build();
};
window.render = function () {
  if (!S) return;
  // (the address may be another's now, a project's by the key of its repository: all of the page draws it, not this side alone)
  if (KV.blind) { KV.blind = false; for (const k in sig) delete sig[k]; route = parseRoute(); build(); return window.render(); }
  if (phone() && route.name === 'review') { OLD.drawRail(); OLD.drawSide(); return kDrawReview(); }
  if (phone() && ['agents', 'rules'].includes(route.name)) { OLD.drawRail(); OLD.drawSide(); return route.name === 'rules' ? kDrawRules() : kDrawAgents(); }
  const mine = kPlugPage(route.name);
  if (phone() && mine) { OLD.drawRail(); OLD.drawSide(); return mine.draw(); }
  // (a session that got the name that lasts while its page was up: its own page from then on. Not while its terminal is up, which would be shut)
  if (route.name === 'session' && !route.kept && !['sub', 'term'].includes(route.tab)) { const s = S.sessions.find(x => x.id === route.id); if (s && s.kept && !s.parent_id) { wordsSess(s); return buildAnew(); } }
  // (a session by the name that lasts, that stopped, came alive, or runs anew while its page was up: the page it has now)
  if (phone() && route.name === 'session' && route.kept) { const s = kLive(kOf(route.kept)); if (route.rest ? s : !s || s.id !== route.id) return buildAnew(kPhone(route.kept, route.tab)); }
  if (phone() && route.name === 'space') { OLD.drawRail(); OLD.drawSide(); return kDrawSpace(); }
  if (phone() && route.rest) { OLD.drawRail(); OLD.drawSide(); return kDrawRest(); }
  if (phone()) return OLD.render();
  kDrawSide();
  kNotify();
  const r = route;
  if (r.name === 'home') kDrawHome();
  else if (r.name === 'need') { drawAttn(''); drawTodoProjects((S.workspaces || []).flatMap(w => w.projects.filter(k => S.sessions.some(s => s.project === k)))); }
  else if (r.name === 'session' && r.kept) kDrawKept();
  else if (r.name === 'space') kDrawSpace();
  else if (r.name === 'all') kDrawAll();
  else if (r.name === 'plans') kDrawPlans();
  else if (r.name === 'agents') kDrawAgents();
  else if (r.name === 'rules') kDrawRules();
  else if (r.name === 'review') kDrawReview();
  else if (kPlugPage(r.name)) kPlugPage(r.name).draw();
  else return OLD.render();
  if (ASST.open) draw('asst-head', [S.models && S.models.assist && S.models.assist.label, S.voice && S.voice.on], () => drawAsst(true));
  if (!$('#palette').hidden) drawPalette();
};
// (what was said, found in conversations: one row a session, with the first line found and how many places there are;
// the line as plain words — what an agent wrote to mark its text up is not shown — with the words looked for marked)
function kHitRows(hits, q) {
  const by = new Map();
  for (const h of hits) { const g = by.get(h.kept); if (g) g.n++; else by.set(h.kept, { h, n: 1 }); }
  const plain = x => String(x || '').replace(/\*+|__|~~|`/g, '').replace(/(^|\s)#{1,6}\s+/g, '$1').replace(/\[([^\]\n]+)\]\(https?:\/\/[^\s)]+\)/g, '$1').replace(/\s*\|\s*/g, ' ').replace(/(^|\s):?-{3,}:?(?=\s|$)/g, '$1').replace(/\s+/g, ' ').trim();
  const lit = x => { const e = esc(x), i = e.toLowerCase().indexOf(esc(q).toLowerCase()); return i < 0 ? e : `${e.slice(0, i)}<mark>${e.slice(i, i + esc(q).length)}</mark>${e.slice(i + esc(q).length)}`; };
  return [...by.values()].slice(0, 10).map(({ h, n }) => ({ href: `#/k/${encodeURIComponent(h.kept)}`, label: h.title || tt('没有名字的会话', 'Unnamed session'), said: true,
    loc: n > 1 ? tt(`${n} 处`, `${n} places`) : '',
    subHtml: `${h.archived ? tt('已归档 · ', 'Archived · ') : ''}${h.who === 'user' ? tt('你说过', 'You said') : tt('它说过', 'It said')}${tt('：', ': ')}${lit(plain(h.line))}` }));
}
// (the pages of this side by their names, those with no way in on the row among them: only when looked for)
function kPalPages(q) {
  if (!q) return [];
  const pages = [['#/agents', I.grid, 'Agent', 'Agents', '账号 额度 模型 用量 accounts limits models'], ['#/rules', I.doc, 'agent 的规则', 'Rules for agents', '偏好 复查 轮 子 agent 模型 强度 记忆 claude.md agents.md preferences reviews sub-agents models effort memory'], ...kChips().map(c => [c.href, c.icon, c.zh, c.en, c.key]), ['#/tasks', I.check, '任务', 'Tasks', ''], ['#/review', KI.back, '简报', 'Briefings', '日报 周报'], ['#/boards', I.chat, '讨论', 'Discussions', '频道 channels'],
    ['#/talk', I.mail, '消息', 'Messages', '信 mail'], ['#/reports', I.doc, '报告', 'Reports', ''], ['#/queue', I.list, '排队', 'Queue', ''], ...(phone() ? [] : [['#/plans', KI.clock, '定时', 'By the clock', '计划 plans'], ['#/all', KI.shut, '全部会话', 'All sessions', '归档 archived']])];
  return pages.filter(([, , ...words]) => words.some(x => x.toLowerCase().includes(q))).map(([href, icon, zh, en]) => ({ href, icon, label: tt(zh, en), sub: tt('页面', 'Page') }));
}
// (search: the workspaces and the sessions that last, the stopped ones too; then app.js's own places)
window.palPlaces = function () {
  const q = $('#paletteQ').value.trim().toLowerCase();
  if (phone()) return [...kPalPages(q), ...OLD.palPlaces()];
  const hit = (...x) => !q || x.some(v => String(v || '').toLowerCase().includes(q));
  return [...kPalPages(q), ...(q ? (S.spaces || []).filter(w => !w.archived && hit(w.name, ...w.places.map(p => p.show))).map(w => ({ href: `#/w/${encodeURIComponent(w.id)}`, label: w.name, sub: tt('工作区 · ', 'Workspace · ') + w.places.map(p => p.show).join('、'), ws: { key: w.id } })) : []),
    ...(q ? plAll().filter(x => hit(x.title)).slice(0, 6).map(x => ({ href: plHref(x), label: x.title, sub: [tt('项目', 'Project'), x.n ? tt(`${x.n} 条会话`, `${x.n} session${x.n > 1 ? 's' : ''}`) : '', x.path ? home(x.path) : ''].filter(Boolean).join(' · ') })) : []),
    ...(S.kept || []).filter(k => !k.archived && hit(kTitle(k), k.name, k.show, (kSpace(k.space) || {}).name, FULL[k.kind] || k.kind, (kLive(k) || {}).summary)).sort(kOrder).slice(0, 30)
      .map(k => ({ href: kHref(k), label: kTitle(k), mk: [k.kind, kStand(k)[0]], sub: `${(kSpace(k.space) || {}).name || tt('未归入工作区', 'In no workspace')} · ${kStand(k)[1]} · ${FULL[k.kind] || k.kind}` })),
    ...(q && KV.hitsQ === q ? kHitRows(KV.hits, q) : [])];
};
$('#paletteQ').addEventListener('input', () => {  // (what was said in any session's conversations: looked up a moment after the typing stops)
  clearTimeout(KV.hitsT);
  const q = $('#paletteQ').value.trim().toLowerCase();
  if (q.length < 2 || phone()) { KV.hits = []; KV.hitsQ = ''; return; }
  KV.hitsT = setTimeout(async () => {
    try {
      const j = await (await fetch('/api/search?q=' + encodeURIComponent(q), { cache: 'no-store' })).json();
      if ($('#paletteQ').value.trim().toLowerCase() !== q) return;
      KV.hitsQ = q; KV.hits = j.hits || [];
      if (!$('#palette').hidden) drawPalette();
    } catch {}
  }, 260);
});
window.palItems = function () { return phone() ? OLD.palItems() : []; };
// (settings: the way new terminals are opened, a pane of its own)
window.drawSettings = function () {
  for (const [x, zh, en] of [['terminal', '终端', 'Terminals'], ['notify', '通知', 'Notifications']]) { const b = document.querySelector(`#settingsNav [data-pane="${x}"]`); if (b) b.textContent = tt(zh, en); }
  $('#setRules').textContent = tt('agent 的规则', 'Rules for agents');
  if (pane !== 'terminal' && pane !== 'notify') return OLD.drawSettings();
  document.querySelectorAll('#settingsNav button').forEach(b => b.classList.toggle('on', b.dataset.pane === pane));
  if (pane === 'notify') {
    const can = 'Notification' in window, perm = can ? Notification.permission : 'denied';
    $('#settingsBody').innerHTML = `<h3>${tt('通知', 'Notifications')}</h3>
      <p class="lead">${tt('这个页面不在眼前时，有会话停下来等你回答、或者做完了一轮，浏览器会弹一条通知；点它就回到那条会话。只对这一个浏览器生效。', 'While this page is not in front of you, the browser tells you when a session is stopped for your answer or has finished its turn; clicking it takes you to that session. This browser only.')}</p>
      <div class="kset-col"><label class="check"><input type="checkbox" id="kNotOn" ${KNOT.on && perm === 'granted' ? 'checked' : ''} ${can && perm !== 'denied' ? '' : 'disabled'}> ${tt('弹通知', 'Show notifications')}</label>
      <label class="check"><input type="checkbox" id="kNotSound" ${KNOT.sound ? 'checked' : ''}> ${tt('同时响一声', 'With a sound')}</label></div>
      <p class="hint">${!can ? tt('这个浏览器不支持通知。', 'This browser has no notifications.') : perm === 'denied' ? tt('浏览器里已经拒绝了这个页面的通知：在浏览器的网站设置里改回来。', 'Notifications are blocked for this page in the browser: allow them in its site settings.') : !window.isSecureContext ? tt('通知要在 https 或本机（127.0.0.1）打开的页面上才有。', 'Notifications need the page opened over https or on this machine (127.0.0.1).') : ''}</p>`;
    return;
  }
  const cur = (S.terminal || {}).way, usable = (S.terminal || {}).usable || [], rest = +((S.terminal || {}).rest_days ?? 7);
  $('#settingsBody').innerHTML = `<h3>${tt('终端', 'Terminals')}</h3>
    <p class="lead">${tt('一条会话在自己的终端里跑。这里定的是新终端怎么开：新会话、和停下的会话「继续」时，都按这个来。会话比终端活得久，所以随时可以换：已经开着的不动，下一个终端起按新的方式。', 'A session runs in a terminal of its own. This is how a new one is opened, for a new session and when a stopped one goes on. A session outlasts its terminals, so this can change at any time: those open stay as they are, and the next one opens the new way.')}</p>
    <div class="choice kway">${Object.keys(KWAY).map(w => `<button type="button" data-kway="${w}" class="${cur === w ? 'on' : ''}" ${usable.includes(w) ? '' : 'disabled'}><div><b>${esc(tt(...KWAY[w]))}</b>
      <span>${usable.includes(w) ? { 'zellij-tab': tt('组的名字取自工作区；zellij attach <组> 能看到这个工作区的所有会话', 'The group is named after the workspace; zellij attach <group> shows all its sessions'), 'tmux-window': tt('组的名字取自工作区；tmux attach -t <组> 能看到这个工作区的所有会话', 'The group is named after the workspace; tmux attach -t <group> shows all its sessions'), 'tmux-own': tt('每条会话自己一个 tmux 会话（st-…），进出互不影响', 'Each session has a tmux session to itself (st-…)') }[w] : tt('这台机器上没装它', 'Not installed on this machine')}</span></div></button>`).join('')}</div>
    <p class="hint">${tt('在这台机器的终端里：sturnus ls 列出会话，sturnus open 编号或名字 进到那条会话的终端。', 'In a terminal on this machine: sturnus ls lists the sessions, sturnus open NUMBER or TITLE goes to that session’s terminal.')}</p>
    <h3 class="kset-h">${tt('很久没用的会话', 'Sessions not used for long')}</h3>
    <p class="lead">${tt('一条会话空闲太久，就自动关掉它的终端：agent 进程退出，不再占内存和窗格。会话和对话都留着，下次点「继续」（或直接发一句话）会新开终端接上。只关空闲、没有提示等着回答、没人正在看的；置顶的不关。', 'A session idle for too long has its terminal closed: its agent quits and no longer holds memory and a pane. The session and its conversation stay, and Go on (or just sending words) takes it up in a new terminal. Only one that is idle, with no prompt waiting and nobody looking at it; a pinned one is left alone.')}</p>
    <label class="kset-row">${tt('空闲多久后关掉终端', 'Close its terminal after')} <select class="sel" id="kRestDays">${[[0, tt('从不', 'Never')], [1, tt('1 天', '1 day')], [3, tt('3 天', '3 days')], [7, tt('7 天', '7 days')], [14, tt('14 天', '14 days')], [30, tt('30 天', '30 days')]]
      .concat([0, 1, 3, 7, 14, 30].includes(rest) ? [] : [[rest, tt(`${rest} 天`, `${rest} days`)]]).map(([v, l]) => `<option value="${v}" ${v === rest ? 'selected' : ''}>${l}</option>`).join('')}</select></label>
    <h3 class="kset-h">${tt('新 worktree', 'New worktrees')}</h3>
    <p class="lead">${tt('Sturnus 开的每个 worktree（新会话自己的、一队 agent 每一块的、队伍跑检查用的），都会先从主工作区带过来 git 不管、又被仓库顶上 .worktreeinclude（写法同 .gitignore）列出的文件，比如 .env；最多 2000 个文件、100 MB。', 'Every worktree Sturnus makes (a new session’s own, each piece of a team’s, the one a team’s check runs in) first gets the files of the main checkout that git ignores and that the .worktreeinclude at the repository’s top names (written as .gitignore is), such as .env; 2,000 files and 100 MB at most.')}</p>
    <p class="lead">${tt('下面是按仓库记住的准备命令：新 worktree 里的会话开始时，在它自己的终端里、agent 开始前跑一次（队伍跑检查用的 worktree 不跑：检查命令自己准备）。没成也照样开 agent，会话页上会说一句。最多跑 30 分钟，超过就结束它，agent 不开始。', 'Below are the setup commands kept for each repository: when a session starts in a new worktree, it runs once in that session’s own terminal, before the agent (not in the worktree a team’s check runs in: the check prepares for itself). The agent starts even if it fails, and the session’s page says so. It may run 30 minutes at most: past that it is ended, and the agent does not start.')}</p>
    ${(S.terminal || {}).setups && S.terminal.setups.length ? `<div class="ksu-list">${S.terminal.setups.map(x => `<div class="ksu"><span class="mono ksu-repo" title="${esc(x.repo)}">${esc(x.show)}</span><input class="field mono" data-ksu="${esc(x.repo)}" value="${esc(x.setup)}" maxlength="1000" autocomplete="off" spellcheck="false" aria-label="${tt('准备命令', 'Setup command')}"><button type="button" class="btn" data-ksu-save="${esc(x.repo)}">${tt('保存', 'Save')}</button><button type="button" class="btn" data-ksu-clear="${esc(x.repo)}">${tt('清掉', 'Clear')}</button></div>`).join('')}</div>`
      : `<p class="hint">${tt('还没有。新建会话时选「新开一个 worktree」，就能给那个仓库填一条。', 'None yet. Pick “A worktree of its own” when starting a session to give that repository one.')}</p>`}
    <h3 class="kset-h">${tt('额度用完以后', 'After a usage limit')}</h3>
    <p class="lead">${tt('会话因为 5 小时或 7 天的额度用完而停下，额度重置后让它接着做：Claude Code 新版本自己会接着做；Codex 和旧版本由 Sturnus 在它的终端里输入下面这句话。每条会话一天最多 3 次；你之后跟它说过话、它停在提示上、或者项目在总览里暂停着，就不替它接着做。会话那一行上也可以只这一次说「不继续」。', 'A session stopped by its 5-hour or 7-day usage limit goes on once the limit resets: a recent Claude Code does so by itself; for Codex and older versions Sturnus types the words below into its terminal. At most 3 times a day for a session; not when you spoke to it since, while it stands at a prompt, or while its project is held on the overview. Its row also lets you say “don’t continue” for that one time.')}</p>
    <div class="kset-col"><label class="check"><input type="checkbox" id="kGoOn" ${(S.go_on || {}).on !== false ? 'checked' : ''}> ${tt('额度重置后让会话接着做', 'Have sessions go on after the reset')}</label></div>
    <label class="kset-row">${tt('输入的话', 'The words typed')} <input class="field" id="kGoOnWords" maxlength="200" value="${esc((S.go_on || {}).words || 'continue')}"></label>`;
};

// ---------- what is clicked, typed, changed ----------
// (in a box of words to send, Enter sends and Shift+Enter makes a new line — ⌘/Ctrl+Enter sends as it always did; an
// Enter that only ends an input method's composing sends nothing)
const kEnter = e => e.key === 'Enter' && (e.metaKey || e.ctrlKey || (!e.shiftKey && !e.altKey && !e.isComposing && e.keyCode !== 229));
document.addEventListener('click', async e => {
  const q = sel => e.target.closest(sel);
  let el;
  if (phone()) {  // (a phone: its own form for a new session, at the project's folder. Of what follows, it has what stands on its pages)
    if ((el = q('a[href^="#/new/"]'))) { e.preventDefault(); return kNewPhone(decodeURIComponent(el.getAttribute('href').slice(6))); }
    if (!KV.menu && !q('[data-kmenu], [data-kresume], [data-kdo], [data-kearlier], [data-kstep], [data-kcopy], [data-sprename], [data-spmain], [data-spdrop], [data-spdel]')) return;
  }
  const cur = () => kOf((el && el.dataset.kid) || route.kept);
  if (KV.menu && !q('.kmenu')) { KV.menu = false; delete sig.khead; render(); }
  if (KV.arr && !q('.ks-arr')) { KV.arr = false; render(); }
  if (KV.places && !q('[data-kplaces]')) { KV.places = false; render(); }
  if ((el = q('[data-kgoon]'))) { await kDo('go_on', { id: el.dataset.kgoon, stop: +el.dataset.kgoonat }); delete sig.khead; render(); return; }  // (the person's no to its going on, for this stop)
  if ((el = q('[data-qa]'))) {  // (an answer to the prompt shown: the deck types its key, only if it is still this very prompt)
    el.closest('.qa').querySelectorAll('[data-qa]').forEach(b => { b.disabled = true; });
    phoneAnswer(el.dataset.qa, el.dataset.qc, el.dataset.qs); return;
  }
  if (KV.model && !q('.kmodel-menu, [data-kmodel]')) { KV.model = false; render(); }
  if (KV.place && !q('.kplace-menu, [data-kplace]')) { KV.place = false; render(); }
  if (q('[data-kplace]')) { KV.place = !KV.place; KV.model = KV.acct = false; render(); return; }
  if ((el = q('[data-kplaceto]'))) {  // (the person's word on which project the whole session belongs to)
    const k = cur(), to = el.dataset.kplaceto;
    KV.place = false; PL.way = ''; render();
    if (k && !(to && k.matter && k.matter.id === to && k.matter.put)) await kPlace(k, to);  // (where the person put it already: nothing to change. Where its work says so: now kept there whole)
    return;
  }
  if ((el = q('[data-kmold]'))) { const x = el.dataset.kmold; KV.mold.has(x) ? KV.mold.delete(x) : KV.mold.add(x); render(); return; }
  if ((el = q('[data-kfrom]'))) { const k = kOf(el.dataset.kfrom); KV.from = k ? kNewest(k).id : '';
    // (the form for this very project is in front already: no address changes, so nothing else makes it anew)
    if (route.name === 'home' && el.getAttribute('href') === location.hash) { e.preventDefault(); kOn(route.on, KV.from || null); KV.from = ''; render(); if ($('#knText')) $('#knText').focus(); }
    return; }  // (a project's +: its link goes to the new-session page, which goes on from its latest session in this workspace)
  if ((el = q('[data-kgo]'))) {  // (a project's pages, brought out under its line)
    KV.go = KV.go === el.dataset.kgo ? '' : el.dataset.kgo;
    if (KV.go) ovLoad();
    render(); return;
  }
  if ((el = q('[data-kmshut]')) && !q('.ks-ph a')) {  // (a project's line: anywhere on it but its name and what stands at its end folds its sessions away, or brings them back)
    const x = el.dataset.kmshut, shut = !!el.dataset.shut;
    if (shut) { KV.mshut.delete(x); if (el.dataset.still) KV.mopen.add(x); } else { if (!el.dataset.still) KV.mshut.add(x); KV.mopen.delete(x); }  // (one with nothing new in it is folded by itself: to fold it again is to take the opening back)
    if (KV.go === x) KV.go = '';
    store.set('deck.kMShut', [...KV.mshut]); store.set('deck.kMOpen', [...KV.mopen]); render(); return;
  }
  if (KV.acct && !q('.acct-card, [data-kacct]')) { KV.acct = false; render(); }
  if (q('[data-kmodel]')) { KV.model = !KV.model; KV.acct = false; render(); return; }
  if (q('[data-kacct]')) { KV.acct = !KV.acct; KV.model = false; render(); return; }
  if ((el = q('[data-kmset]'))) {  // (a model, an effort or a speed: for a Claude Code session at its prompt the command for it, typed into its terminal)
    const k = cur(), s = k && kLive(k), at = el.dataset.kmset.indexOf(':'), what = el.dataset.kmset.slice(0, at), v = el.dataset.kmset.slice(at + 1);
    if (!k) return;
    if (!agTyped(k, s)) {  // (not one a command can be typed to now: ended when its turn is over, and gone on with on the new one)
      KV.model = false; render();
      if (['model', 'effort'].includes(what)) await agDo('move', { do: 'start', ids: [k.id], [what]: v });
      return;
    }
    if (what === 'fast' && v === 'on' && !confirm(tt('快速模式不在订阅额度里，按用量额度另外计费。给这条会话打开？', 'Fast mode is not part of the plan: it is billed from usage credits. Turn it on for this session?'))) return;
    const text = `/${what === 'fast' ? 'fast' : what} ${v}`;
    KV.model = false; render();
    const j = await api('type', { id: s.id, text, enter: true, clear: true }).catch(() => ({ ok: false, msg: tt('没连上服务', 'The service could not be reached') }));
    toast(j.ok ? tt(`已在它的终端里输入 ${text}`, `Typed ${text} into its terminal`) : (j.msg || tt('没发出去', 'Not sent')), !!j.ok);
    return;
  }
  if ((el = q('[data-act="say"], [data-act="say-now"]')) && route.kept) {  // (words for a session, from its page: shown in its conversation at once)
    const k = kOf(route.kept), s = kLive(k), text = $('#rText') ? $('#rText').value.trim() : '';
    if (k && s && text) { e.stopPropagation(); e.preventDefault(); kSay(k, s, text, el.dataset.act === 'say-now'); return; }
  }
  if (q('#ksFold')) { setSide(true); render(); return; }
  if (q('#ksShow')) { setSide(false); render(); return; }
  if (q('#ksFind')) { openPalette(); return; }
  if (q('#ksAsst')) { asstToggle(); return; }
  if (q('#ksSet')) { openSettings(); return; }
  if (q('#ksTheme')) { const o = ['auto', 'light', 'dark'], v = store.get('deck.theme', 'auto'); store.set('deck.theme', o[(o.indexOf(v) + 1) % 3]); applyTheme(); render(); return; }
  if (q('[data-karr]')) { KV.arr = !KV.arr; render(); return; }
  if (q('[data-ktake]')) {
    const k = cur(), s = k && kLive(k);
    if (!k || !s || KV.take) return;
    if (s.proc && !confirm(tt(`结束「${kTitle(k)}」现在的进程，搬到这里的终端接着做？`, `End the present process of “${kTitle(k)}” and go on in a terminal here?`))) return;
    KV.take = k.id; render();
    await kDo('kept', { id: k.id, do: 'take' });
    KV.take = ''; render();
    return;
  }
  if ((el = q('[data-kview]'))) { KV.view = el.dataset.kview; store.set('deck.kView', KV.view); render(); return; }
  if ((el = q('[data-ksort]'))) { KV.sort = el.dataset.ksort; store.set('deck.kSort', KV.sort); render(); return; }
  if ((el = q('[data-kopen]'))) { const x = el.dataset.kopen; KV.open.has(x) ? KV.open.delete(x) : KV.open.add(x); store.set('deck.kOpen', [...KV.open]); render(); return; }
  if (q('[data-kplaces]')) { KV.places = !KV.places; render(); kInMenu(e, KV.places, '.ks-pl', '[data-kplaces]'); return; }
  if ((el = q('[data-rvdo]'))) {  // (a report written again, or a week's look outside made)
    const v = RV.v; if (!v) return;
    el.disabled = true;
    const j = await api('review', { span: v.span, key: v.key, how: el.dataset.rvdo }).catch(e => ({ ok: false, msg: e.message }));
    if (j.msg) toast(j.msg, j.ok);
    rvLoad(v.span, v.key); return;
  }
  if ((el = q('[data-rvgo]'))) { KV.seed = el.dataset.rvgo; location.hash = '#/'; return; }  // (an idea, taken to the box a new session starts from)
  if ((el = q('[data-kshutall]'))) {  // (every group folded shut at once, or all open again)
    for (const x of el.dataset.keys.split(' ')) el.dataset.kshutall === '1' ? KV.shut.add(x) : KV.shut.delete(x);
    store.set('deck.kShut', [...KV.shut]); render(); return;
  }
  if ((el = q('[data-kshut]')) && !q('.ks-gh a')) {  // (a group's head: anywhere on it but its name and its + folds it or opens it)
    const x = el.dataset.kshut; KV.shut.has(x) ? KV.shut.delete(x) : KV.shut.add(x); store.set('deck.kShut', [...KV.shut]); render(); return;
  }

  if ((el = q('[data-kway]'))) { const w = el.dataset.kway, j = await kDo('terminal', { way: w }); if (j.ok && S.terminal) S.terminal.way = w; drawSettings(); return; }
  if ((el = q('[data-ksu-save], [data-ksu-clear]'))) {  // (a repository's setup command, changed or taken away)
    const repo = el.dataset.ksuSave || el.dataset.ksuClear, box = [...document.querySelectorAll('[data-ksu]')].find(x => x.dataset.ksu === repo);
    const j = await kDo('terminal', { setup_for: repo, setup: el.dataset.ksuClear !== undefined ? '' : (box ? box.value : '') });
    if (j.ok) { KN.su.at = ''; drawSettings(); }
    return;
  }
  if ((el = q('[data-knkind]'))) { KN.kind = el.dataset.knkind; render(); return; }
  if ((el = q('[data-kset]'))) { pane = el.dataset.kset; openSettings(); return; }
  if ((el = q('[data-kcopy]'))) { toClipboard(el.dataset.kcopy); toast(tt('已复制', 'Copied')); return; }
  if (q('[data-kearlier]')) {  // (more of the conversation, from before what is shown)
    const k = cur(), sess = $('#sess');
    if (!k || !sess) return;
    const pg = kPage(k.id);
    if (!pg.items || !pg.items.length || pg.moreBusy) return;
    pg.moreBusy = true; pg.hold = sess.scrollHeight - sess.scrollTop;
    for (const key of [...pg.turns.keys()]) if (key[0] === 'i') pg.turns.delete(key);  // (the turns that have no time to be known by are counted from the top, which moves)
    KV.chatAt = 0; render();
    return;
  }
  if ((el = q('[data-kstep]'))) {  // (one step of an agent's, opened to what it was given and what came of it)
    const k = cur(), on = k && kPage(k.id).steps;
    if (!on) return;
    if (!on.delete(el.dataset.kstep)) on.add(el.dataset.kstep);
    kChatPaint(k);
    return;
  }
  if (q('[data-kname]')) {  // (its name among the sessions: Claude Code names its own, any other is renamed here)
    const k = cur();
    if (k && k.kind === 'claude') { toast(tt('Claude 会话的名字由它自己定：在它的对话里输入 /rename 新名字，这里和 amail 会跟着变。', 'A Claude session names itself: type /rename and a new name into its conversation; this page and amail follow.')); return; }
    KV.nameEd = k ? k.id : false;
    if (document.activeElement) document.activeElement.blur();
    const s = k && kLive(k);
    if (s && !WORDS.has(`r:${s.id}`)) wordsPut(`r:${s.id}`, k.name);
    render();
    setTimeout(() => { if ($('#rName')) { $('#rName').focus(); $('#rName').select(); } }, 30);
    return;
  }

  if ((el = q('[data-kresume]'))) { e.preventDefault(); const k = cur(); if (k) kResume(k, el.dataset.kresume === 'say'); return; }
  if (q('[data-kpin]')) { const k = cur(); if (k) await kDo('kept', { id: k.id, do: 'pin', on: !k.pinned }); return; }
  // (read, at the person's word. In a row that is a link: not opened. The button lets go of the keyboard first: the list is not drawn anew while something in it has it)
  if ((el = q('[data-kseen]'))) { e.preventDefault(); el.blur(); await kDo('kept', { id: el.dataset.kseen, do: 'seen' }); return; }
  if ((el = q('[data-kseen-all]'))) { el.blur(); await kDo('kept', { do: 'seen_all' }); return; }
  if (KV.over && kNarrow.matches && q('.kp-main') && !q('.kp-head, [data-kback]')) { KV.over = false; render(); }
  if (q('[data-kback]')) {  // (from the head or from under the conversation: to the tab, and away again from the head)
    const off = kInfoOn() && KV.pane === 'back' && q('.kp-head [data-kback]');
    if (kNarrow.matches) KV.over = !off;
    else if (!KV.info) { KV.info = true; store.set('deck.kInfo', true); }
    KV.pane = off ? 'info' : 'back'; delete sig.khead; delete sig.kinfo; render(); fitTerm(); return;
  }
  if (q('[data-kbmore]')) { const k = kOf(route.kept); if (k) { const B = kBackOf(k); B.more = !B.more; render(); } return; }
  if (q('[data-kbmade]')) { const k = kOf(route.kept); if (k) { const B = kBackOf(k); B.made = !B.made; render(); } return; }
  if (q('[data-kinfo]')) { if (kNarrow.matches) KV.over = !KV.over; else { KV.info = !KV.info; store.set('deck.kInfo', KV.info); } delete sig.khead; delete sig.kinfo; render(); fitTerm(); return; }
  if (q('[data-kmenu]')) { KV.menu = !KV.menu; delete sig.khead; render(); kInMenu(e, KV.menu, '.kmenu', '[data-kmenu]'); return; }
  if (q('[data-krename], [data-sprename]')) {  // (its name as it is, to be changed; one that was written before and not taken is there still)
    const k = route.name === 'space' ? null : kOf(route.kept), sp = k ? null : kSpace(route.key), id = k ? k.id : sp && sp.id;
    if (!id) return;
    if (!WORDS.has(`n:${id}`)) wordsPut(`n:${id}`, k ? k.title || kTitle(k) : sp.name);
    KV.menu = false; KV.rename = id; KV.renameNew = true;
    delete sig.khead; delete sig.sphead; render(); return;
  }
  if ((el = q('[data-kdo]'))) {
    e.preventDefault();
    const k = cur(), what = el.dataset.kdo;
    if (!k) return;
    KV.menu = false;
    if (what === 'stop' && !confirm(tt(`停止「${kTitle(k)}」？终端里的 agent 会结束，正在做的那一步会断掉。会话和对话都留着，之后可以继续。`, `Stop “${kTitle(k)}”? Its agent ends and the step it is on is cut off. The session and its conversation stay, and it can go on later.`))) return;
    if (what === 'archive' && k.live && !confirm(tt(`归档「${kTitle(k)}」？它正在跑：归档会先停掉它。`, `Archive “${kTitle(k)}”? It is running: archiving stops it first.`))) return;
    if (what === 'delete' && !confirm(tt(`删除「${kTitle(k)}」？这条会话在 Sturnus 里的记录会删掉，不能恢复（agent 自己存的对话文件不动）。`, `Delete “${kTitle(k)}”? Its record in Sturnus is removed for good (the agent’s own conversation files are left alone).`))) return;
    const j = await kDo('kept', { id: k.id, do: what === 'unarchive' ? 'archive' : what, on: what !== 'unarchive' });
    delete KV.full[k.id]; delete sig.khead; delete sig.kfoot;
    if (route.name === 'all') kAll(true);
    if (j.ok && what === 'delete' && route.kept === k.id) location.hash = '#/all';
    return;
  }
  if ((el = q('[data-allshow]'))) { KV.allShow = el.dataset.allshow; render(); return; }
  if (q('[data-khand]')) {
    const k = cur(); if (!k) return;
    KV.menu = false; kPage(k.id).hand = { kind: '', note: '', busy: false, beside: !!kLive(k) };
    delete sig.khead; if (route.tab !== 'chat') location.hash = kHref(k); render(); return;
  }
  if ((el = q('[data-khandway]'))) {  // (in this session, or in a new one beside it: the note says which, so it is written again for the agent picked next)
    const k = cur(); if (!k || !kPage(k.id).hand) return;
    kPage(k.id).hand = { kind: '', note: '', busy: false, beside: el.dataset.khandway === 'beside' };
    render(); return;
  }
  if (q('[data-khandoff]')) { const k = cur(); if (k) kPage(k.id).hand = null; render(); return; }
  if ((el = q('[data-khandkind]'))) {
    const k = cur(), kind = el.dataset.khandkind;
    if (!k) return;
    const pg = kPage(k.id), beside = !!kLive(k) || !!(pg.hand && pg.hand.beside), request = { kind, note: '', busy: true, beside };
    pg.hand = request; render();
    const j = await api('handover', { id: k.id, kind, beside }).catch(x => ({ ok: false, msg: x.message }));
    if (pg.hand !== request) return;
    pg.hand = { kind: j.ok ? kind : '', note: j.note || '', file: j.file || '', on: j.project || '', busy: false, beside };
    if (route.kept === k.id) { if (!j.ok) toast(j.msg, false); render(); }
    return;
  }
  if (q('[data-khandgo]')) {
    const k = cur(), box = $('#kNote');
    if (!k || !box || box.dataset.owner !== k.id) return;
    const pg = kPage(k.id), hand = pg.hand;
    if (!hand || !hand.kind || hand.busy) return;
    hand.note = box.value.trim(); hand.busy = true; render();
    // (beside it: a session of its own that goes on from this one, which is left as it is, on the project the note is
    // about: this one may have gone over to another since it was written. Else the other agent takes this session on)
    const beside = !!kLive(k) || !!hand.beside;
    const j = beside ? await kDo('new', { kind: hand.kind, after: k.id, prompt: hand.note, ...(hand.on ? { matter: hand.on } : {}) }) : await kDo('resume', { id: k.id, kind: hand.kind, text: hand.note });
    if (pg.hand === hand) { hand.busy = false; if (j.ok) pg.hand = null; }
    if (beside && j.ok && j.kept) { location.hash = `#/k/${encodeURIComponent(j.kept)}`; return; }
    if (route.kept === k.id) { KV.chatAt = 0; render(); }
    return;
  }
  if ((el = q('[data-krecover]'))) { await kDo('recover', { do: el.dataset.krecover }); return; }
  if ((el = q('[data-knwt]'))) { KN.wt = el.dataset.knwt === '1'; render(); return; }
  if ((el = q('[data-plrun]'))) { const j = await kDo('plan', { do: 'run', id: el.dataset.plrun }); if (j.ok && j.kept) location.hash = `#/k/${encodeURIComponent(j.kept)}`; return; }
  if ((el = q('[data-pldel]'))) { if (confirm(tt('删除这一项？它开过的会话都留着。', 'Delete this one? The sessions it started all stay.'))) await kDo('plan', { do: 'delete', id: el.dataset.pldel }); return; }
  if ((el = q('[data-kside]'))) { KV.pane = el.dataset.kside; delete sig.kinfo; delete sig.khead; if (document.activeElement) document.activeElement.blur(); render(); return; }
  if (q('[data-kdiffsay]')) {
    const k = cur(), at = k && `d:${k.id}`, text = k ? wordsOf(at).trim() : '', s = k && kLive(k);
    if (!text) { if ($('#kDiffSay')) $('#kDiffSay').focus(); return; }
    const back = wordsOut(at, text), j = s ? await kDo('say', { id: s.id, text }) : await kDo('resume', { id: k.id, text });
    if (!j.ok) back(); else if ($('#kDiffSay')) $('#kDiffSay').blur();
    return;
  }
  if (q('[data-kmerge]')) {
    const k = cur(), d = (k && kPage(k.id).diff.data) || {};
    if (!k || !confirm(tt(`把分支 ${d.branch} 合进 ${d.main}（只做快进合并），然后清掉这条会话的 worktree 和分支？`, `Merge branch ${d.branch} into ${d.main} (fast-forward only), then clear this session’s worktree and branch away?`))) return;
    let j = await kDo('kept', { id: k.id, do: 'merge' });
    if (!j.ok && j.ask === 'ignored') {  // (files git ignores would go with the folder: only on the person's word)
      const names = j.files.join('\n') + (j.more ? tt(`\n……还有 ${j.more} 个`, `\n… and ${j.more} more`) : '');
      if (confirm(tt(`这个 worktree 里还有 git 不管的文件，目录清掉后它们就没了：\n\n${names}\n\n确定合并并清掉？`, `This worktree still holds files git ignores; they go with the folder:\n\n${names}\n\nMerge and clear it away all the same?`))) j = await kDo('kept', { id: k.id, do: 'merge', drop: true });
    }
    kDiffLoad(k, true);
    return;
  }
  if ((el = q('[data-spmain]'))) { await kDo('space', { do: 'place_main', id: route.key, path: el.dataset.spmain }); return; }
  if ((el = q('[data-spdrop]'))) { if (confirm(tt('把这个目录从工作区里拿掉？磁盘上什么都不动；开在里面的会话会变成「未归入工作区」。', 'Take this folder out of the workspace? Nothing on disk is touched; sessions opened in it are then in no workspace.'))) await kDo('space', { do: 'place_drop', id: route.key, path: el.dataset.spdrop }); return; }
  if (q('[data-spdel]')) { const sp = kSpace(route.key); if (sp && confirm(tt(`删除工作区「${sp.name}」？只删这个分组：目录、会话和对话都留着。`, `Delete workspace “${sp.name}”? Only the grouping goes: folders, sessions and conversations stay.`))) { const j = await kDo('space', { do: 'delete', id: sp.id }); if (j.ok && route.name === 'space' && route.key === sp.id) location.hash = '#/'; } return; }
}, true);
document.addEventListener('change', async e => {
  if (phone()) return;
  if (e.target.id === 'knOn') { const id = e.target.value; e.target.blur(); kOnGo(id); delete sig.knrow; render(); if ($('#knText')) $('#knText').focus(); }
  if (e.target.id === 'knFrom') { KN.from = e.target.value; e.target.blur(); render(); }
  if (e.target.id === 'knSpace') { const w = e.target.value; if (KN.on || KN.at) kOnGo('', KN.on ? '' : w); KN.space = w; KN.dir = ''; e.target.blur(); delete sig.knrow; render(); if ($('#knText')) $('#knText').focus(); }
  if (e.target.id === 'knDir') { KN.dir = e.target.value; e.target.blur(); delete sig.knrow; render(); if (KN.dir === '+' && $('#knCwd')) $('#knCwd').focus(); }
  if (e.target.dataset.plon) { await kDo('plan', { do: 'set', id: e.target.dataset.plon, on: e.target.checked }); return; }
  if (e.target.id === 'kGoOn') { await kDo('go_on', { on: e.target.checked }); drawSettings(); return; }
  if (e.target.id === 'kGoOnWords') { const v = e.target.value.trim(); if (v) await kDo('go_on', { words: v }); drawSettings(); return; }
  if (e.target.id === 'kRestDays') { const v = +e.target.value, j = await kDo('terminal', { rest_days: v }); if (j.ok && S.terminal) S.terminal.rest_days = v; drawSettings(); return; }  // (shown as set, whether or not the deck's next word is in yet)
  if (e.target.id === 'kNotOn') {
    if (e.target.checked && Notification.permission !== 'granted') await Notification.requestPermission();
    KNOT.on = e.target.checked && Notification.permission === 'granted'; store.set('deck.kNotify', KNOT.on); drawSettings(); return;
  }
  if (e.target.id === 'kNotSound') { KNOT.sound = e.target.checked; store.set('deck.kSound', KNOT.sound); if (KNOT.sound) kBeep(); return; }
  if (e.target.dataset.kspace) { await kDo('kept', { id: e.target.dataset.kspace, do: 'space', space: e.target.value }); delete sig.kinfo; e.target.blur(); render(); }
});
const kRenameDone = async (el, save) => {
  const id = KV.rename, at = `n:${id}`;  // (of the one it was begun for: another page may be up by now)
  if (!id || anew) return;  // (the page is drawn anew: it is there again as it was)
  KV.rename = false;
  const v = el.value.trim(), going = !save ? null : el.id === 'kTitle' ? kDo('kept', { id, do: 'title', title: v }) : v ? kDo('space', { do: 'rename', id, name: v }) : null, j = going && await going;
  if (j && (!j.ok || wordsOf(at).trim() !== v)) {  // (not taken, or written on meanwhile: it stays open with what is in it, unless another was begun)
    if (!KV.rename) KV.rename = id;
    if (document.activeElement !== el) { delete sig.khead; delete sig.sphead; render(); }
    return;
  }
  wordsPut(at, '');
  delete sig.khead; delete sig.sphead; el.blur(); render();
};
window.addEventListener('hashchange', kMenusShut);
document.addEventListener('keydown', e => {
  const el = document.activeElement, typing = ['INPUT', 'TEXTAREA', 'SELECT'].includes(el.tagName);
  if (phone() && el.id !== 'spRename') return;
  // (not the Enter or Escape that only ends a word being composed)
  if (el.id === 'kTitle' || el.id === 'spRename') { if ((e.key === 'Enter' || e.key === 'Escape') && !e.isComposing && e.keyCode !== 229) { e.preventDefault(); e.stopImmediatePropagation(); kRenameDone(el, e.key === 'Enter'); } return; }
  if (el.id === 'kText' && kEnter(e)) { e.preventDefault(); const k = kOf(route.kept); if (k) kResume(k, true, true); return; }
  if (e.key === 'Escape' && KV.menu) { KV.menu = false; delete sig.khead; render(); kInMenu(null, false, '.kmenu', '[data-kmenu]'); e.stopImmediatePropagation(); return; }
  if (e.key === 'Escape' && KV.arr) { KV.arr = false; render(); e.stopImmediatePropagation(); return; }
  if (e.key === 'Escape' && KV.places) { KV.places = false; render(); kInMenu(null, false, '.ks-pl', '[data-kplaces]'); e.stopImmediatePropagation(); return; }
  if (e.key === 'Escape' && KV.model) { KV.model = false; render(); e.stopImmediatePropagation(); return; }
  if (e.key === 'Escape' && KV.place) { KV.place = false; render(); e.stopImmediatePropagation(); return; }
  if (e.key === 'Escape' && KV.acct) { KV.acct = false; render(); e.stopImmediatePropagation(); return; }
  if (typing || e.metaKey || e.ctrlKey || e.altKey) return;
  const overlay = ['#palette', '#settings', '#newSess', '#taskPanel'].some(id => !$(id).hidden);
  if (overlay) return;
  if (e.key.toLowerCase() === 'n') { e.preventDefault(); e.stopImmediatePropagation(); if (route.name === 'home') { if ($('#knText')) $('#knText').focus(); } else location.hash = '#/'; return; }
  if (route.name === 'session' && route.kept && { t: 'term', c: 'chat', o: 'overview' }[e.key.toLowerCase()]) {  // (its tabs by a key: only while it runs)
    e.preventDefault(); e.stopImmediatePropagation();
    const k = kOf(route.kept), tab = { t: 'term', c: 'chat', o: 'overview' }[e.key.toLowerCase()];
    if (k && kLive(k)) location.hash = kHref(k) + (tab === 'chat' ? '' : '/' + tab);
  }
}, true);
document.addEventListener('focusout', e => { if (e.target.id === 'kTitle' || e.target.id === 'spRename') kRenameDone(e.target, true); });
document.addEventListener('toggle', e => {  // (a file's diff, a job in the background, a run of steps opened: remembered with the session, and read when it is a diff)
  const el = e.target, k = el.matches && kOf(route.kept);
  if (!k) return;
  if (el.matches('details.kdf')) { const D = kPage(k.id).diff; if (el.open) { D.open.add(el.dataset.kdf); kDiffFile(k, el); } else D.open.delete(el.dataset.kdf); }
  else if (el.matches('details.kb')) { const B = kBackOf(k), had = B.open.has(el.dataset.kb); if (!el.open) B.open.delete(el.dataset.kb); else if (!had) { B.open.add(el.dataset.kb); kBackLoad(k, kLive(k), true); } }
  else if (el.matches('#convo details.ktools')) { const t = kPage(k.id).tools; if (el.open) t.add(el.dataset.k); else t.delete(el.dataset.k); }
  // (a turn's way opened or shut by the person stays so; one left as it comes follows its turn: open while that works, shut once it has its answer)
  else if (el.matches('#convo details.kturn')) { const t = kPage(k.id).turns; if (el.open === (el.dataset.def === '1')) t.delete(el.dataset.k); else t.set(el.dataset.k, el.open); }
}, true);
document.addEventListener('input', e => {
  if (e.target.id === 'knSetup') { KN.su.text = e.target.value; return; }
  if (e.target.id === 'knCwd') { clearTimeout(KN.suT); KN.suT = setTimeout(render, 500); }  // (its repository, and what a session there is given, looked up once the typing rests)
  if (e.target.id === 'kNote') { const pg = KV.pages.get(e.target.dataset.owner); if (pg && pg.hand) pg.hand.note = e.target.value; }  // (the handover stays with its session)
}, true);
document.addEventListener('scroll', e => {  // (how far a conversation was read: where one finds it again)
  if (e.target.id !== 'sess' || !route.kept || !$('#convo') || sig.kcFirst !== route.kept) return;
  const el = e.target, pg = kPage(route.kept), was = pg.aim ? pg.put : pg.eye ? pg.eye.at : 0, up = el.scrollTop < was - 1;
  if (up && kBelow(el) <= 1) { pg.aim = pg.aim || pg.eye; pg.put = el.scrollTop; }  // (the page is shorter for now, and the browser moved it)
  else if (up || !pg.aim && Math.abs(el.scrollTop - was) >= 1) {  // (not what this page did itself, told late)
    pg.away = kBelow(el) >= 4 && (up || !!pg.away);
    const grew = !pg.eye || pg.aim ? 0 : kEyeBy(el, pg.eye) + el.scrollTop - was;
    if (Math.abs(grew) >= 1) el.scrollTop += grew;  // (more was drawn above while it was being moved)
    pg.aim = null; pg.eye = kEye(el, $('#convo'));
  }
  kLeft(el, pg);
}, true);
document.addEventListener('pointerdown', e => {  // (the side panel's edge, dragged)
  if (e.button !== 0 || !e.target.closest || !e.target.closest('#kpEdge')) return;
  e.preventDefault();
  const kp = $('#kp'), right = kp.getBoundingClientRect().right;
  const move = ev => kInfoW(right - ev.clientX);
  const up = () => { document.removeEventListener('pointermove', move); document.removeEventListener('pointerup', up); kp.classList.remove('sizing'); if (typeof fitTerm === 'function') fitTerm(); };
  kp.classList.add('sizing');
  document.addEventListener('pointermove', move); document.addEventListener('pointerup', up);
});
document.addEventListener('dblclick', e => { if (e.target.closest && e.target.closest('#kpEdge')) { store.set('deck.kInfoW', 0); kInfoW(); } });
window.addEventListener('resize', () => kInfoW());

// (the sidebar's place in the frame; folded, it is a strip of marks, and ⌘B folds and opens it)
(function () {
  const app = document.querySelector('.app');
  app.insertAdjacentHTML('afterbegin', `<nav class="ks" id="ks" aria-label="${tt('会话', 'Sessions')}"></nav>`);
  setInterval(() => {
    if (phone() || document.hidden || route.name !== 'session' || !route.kept || (route.tab || 'chat') !== 'chat' || !$('#convo')) return;
    const k = kOf(route.kept);
    if (k) kDrawChat(k, kLive(k));
  }, 350);
  document.addEventListener('keydown', e => { if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'b') setTimeout(render, 0); });
  for (const k in sig) delete sig[k];
  route = parseRoute();
  build();
  render();
})();
// (back in front of the person: what the session on the page has said by now is read)
document.addEventListener('visibilitychange', () => { if (document.visibilityState === 'visible' && route.name === 'session' && route.kept) kSeen(kOf(route.kept)); });
