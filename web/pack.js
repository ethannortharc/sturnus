// Sturnus: a project's package. It belongs to the project's matter and is opened from it: what the project is, what
// it is made of (its parts in layers, their interfaces, the lines between them, one thing followed through them),
// every interface in one table, how it is run, deployed and opened, what was asked of it and what it can do, and its
// life (how it stands, what is known to be wrong, folders, remotes, versions, how far the package is behind the code).
// The document is written by the agents that work on the project (docs/package.md) and kept by the deck, which also
// brings it up to date from the commits; what git says is read live.
//
// Loaded after desk.js: it adds its pages to that frame, wraps the three functions the scripts before it wrap, and
// gives the matter's own page and card their piece of the package (`pkBrief`, `pkLine`).

'use strict';

// (`list`: what the deck says of every project in one answer, for the package's line on a matter's card)
const PK = { m: {}, sig: {}, list: null, listAt: 0, hover: '', wired: '', play: 0 };
const PK2 = { parseRoute: window.parseRoute, build: window.build, render: window.render };
DKP.push('pack');

const PK_FORM = { call: ['函数', 'call'], http: ['HTTP', 'HTTP'], cli: ['命令', 'command'], file: ['文件', 'file'], event: ['事件', 'event'] };
const PK_LINK = { call: ['调用', 'calls'], read: ['读', 'reads'], write: ['写', 'writes'], event: ['听', 'hears'] };
const PK_LINKED = { call: ['被调用', 'called by'], read: ['被读', 'read by'], write: ['被写', 'written by'], event: ['通知', 'tells'] };
const PK_KIND = { module: ['模块', 'module'], store: ['保存的东西', 'store'], outside: ['外部', 'outside'] };
const PK_STATE = { done: ['做好了', 'done', 'done'], doing: ['在做', 'under way', 'go'], todo: ['还没做', 'not begun', 'idle'], shelved: ['搁置', 'shelved', 'idle'] };
const PK_STAGE = { building: ['在开发', 'being built', 'go'], done: ['做完了', 'finished', 'done'], live: ['在用', 'in use', 'done'], paused: ['搁置', 'put aside', 'idle'], retired: ['已废弃', 'retired', 'idle'] };
const PK_DEPLOY = { service: ['本机服务', 'service'], stack: ['容器', 'containers'], release: ['发布', 'release'], app: ['装在设备上', 'app'], site: ['网站', 'site'] };
const PK_TABS = [['over', '概览', 'Overview'], ['arch', '架构', 'Architecture'], ['api', '接口', 'Interfaces'], ['run', '运行与部署', 'Running it'], ['trace', '需求与功能', 'Needs and features'], ['life', '生命周期', 'Life']];
const PK_FORMS = ['http', 'cli', 'file', 'event', 'call'];
const PK_DOWN = '<svg viewBox="0 0 16 16" aria-hidden="true"><path d="M4 6.2 8 10l4-3.8"/></svg>';
const PK_ISSUE = { bug: ['缺陷', 'bug'], limit: ['限制', 'limit'], debt: ['技术债', 'debt'], risk: ['风险', 'risk'], question: ['待定', 'undecided'] };
const PK_ISTATE = { open: ['开着', 'open', 'you'], doing: ['在处理', 'being dealt with', 'go'], closed: ['已解决', 'closed', 'done'] };
const PK_MODE = { follow: ['跟着改动', 'As it changes'], daily: ['每天一次', 'Once a day'], off: ['不自动', 'Not by itself'] };
// (why a step kept nothing: the deck writes the reason once, in English, in the package's record; said here in the page's language by how it begins)
const PK_WHY = [['git did not answer in time', 'git 答得太慢，这一段提交没有读全'], ['git did not say what changed in the commits', 'git 没有说出这之后的提交改了什么'], ['git said nothing of the commits', 'git 没有说出这之后的提交'],
  ['the package was changed while this step was under way', '更新做到一半时档案被别处改了，这次做出来的没有盖上去'], ['the answer is too long', '模型的回答太长，没有读'],
  ['the model set for keeping packages current', '给档案更新设的模型带着工具运行（pi），不把仓库里的文字交给它：在设置里给「助手」换一个模型'], ['the deck could not write its record:', 'Sturnus 没能写下这一步的记录，先停六个小时：'], ['the model did not answer:', '模型没有回答：'],
  ['the answer holds no JSON object', '模型的回答里没有 JSON'], ['the answer is no JSON object', '模型的回答不是一个 JSON 对象'], ['the answer is no JSON:', '模型的回答不是合格的 JSON：'],
  ['the answer is no patch as its form says:', '模型的回答不是合格的补丁：'], ['the package the patch makes is not as the format says:', '照模型的回答改出来的档案不合格式：']];
function pkWhy(s) {
  s = String(s || '');
  if (LANG !== 'zh') return s;
  const big = /^more than (\d+) files changed in these commits/.exec(s);
  if (big) return `这一段提交改了 ${big[1]} 个以上的文件，这么大的改动 Sturnus 不读：让项目里的会话重新交一份档案`;
  const w = PK_WHY.find(w => s.startsWith(w[0]));
  return !w ? s : w[1] + (w[0].endsWith(':') ? s.slice(w[0].length).trim() : '');
}

const pkHref = (id, tab, sel) => `#/m/${encodeURIComponent(id)}/pack${tab && tab !== 'over' ? '/' + tab : ''}${sel ? '/' + encodeURIComponent(sel) : ''}`;
const pkDay = ts => { if (!ts) return ''; const d = new Date(ts * 1000), p = n => String(n).padStart(2, '0'); return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}`; };
const pkPct = x => `${Math.round(x * 100)}%`;
// (a path as the person reads it: their home as ~)
const pkPath = p => String(p || '').replace(/^\/(Users|home)\/[^/]+/, '~');
// (a piece of an address as it was meant; one with a stray % in it, as a hand may write, is taken as it stands)
const pkDec = x => { try { return decodeURIComponent(x); } catch { return x; } };

// ---------- addresses ----------
window.parseRoute = function () {
  const h = location.hash.replace(/^#/, '');
  let m;
  if ((m = h.match(/^\/m\/([^/]+)\/pack(?:\/(arch|api|run|trace|life))?(?:\/(.+))?$/))) return { name: 'pack', id: pkDec(m[1]), tab: m[2] || 'over', sel: m[3] ? pkDec(m[3]) : '' };
  return PK2.parseRoute();
};

// ---------- what the deck knows of a project ----------
// (a reading: its answer's status and what it said. One that never ends is given up after a while, where the page
// would wait for it for good and ask nothing more: it asks again at its next turn)
async function pkRead(url, ms) {
  const c = new AbortController(), t = setTimeout(() => c.abort(), ms || 30000);
  try { const r = await fetch(url, { cache: 'no-store', signal: c.signal }); return { status: r.status, j: r.ok ? await r.json() : null }; }
  finally { clearTimeout(t); }
}
// (an action, and what the deck says to it. One that gets no answer is given up after a while like a reading: the
// control it was pressed on is free again, and the page asks how things stand)
function pkSend(body, ms) {
  let t;
  const late = new Promise((_, no) => { t = setTimeout(() => no(new Error(tt('sturnus 服务没有回应', 'the sturnus service did not answer'))), ms || PK.wait || 30000); });
  return Promise.race([api('pack', body), late]).finally(() => clearTimeout(t));
}
// (what the list of packages said of a project before the person held it, or of every project before packages were
// switched off, is not shown on the desk's cards either; a list asked for before that word is not taken)
function pkListHush(id, off) {
  PK.listGen = (PK.listGen || 0) + 1; PK.listAt = 0;
  const l = PK.list;
  if (!l || !l.rows) return;
  if (off) l.on = false;
  for (const r of l.rows) if (off || r.id === id) { r.behind = null; r.version = ''; r.last = 0; if (!off) r.held = true; }
}
function pkState(id) { return PK.m[id] || (PK.m[id] = { v: null, at: 0, busy: false, none: false }); }
// (an answer asked for before the person changed something says what was, not what is: it is not shown, and the page
// asks again. `gen` counts the changes; `again`: a reading was wanted while one was on its way)
async function pkLoad(id, force, soon) {
  const c = pkState(id);
  if (c.busy) { if (force) c.again = true; return; }
  if (document.hidden || (!force && !soon && Date.now() - c.at < 20000)) return;
  c.busy = true; c.again = false;
  const gen = c.gen || 0;
  try {
    const r = await pkRead(`/api/pack?id=${encodeURIComponent(id)}${force ? '&fresh=1' : ''}`);
    if (r.status === 401) location.reload();
    else if (gen !== (c.gen || 0)) { /* (asked before a change) */ }
    else if (r.status === 404) { c.none = true; c.v = null; }
    else if (r.j) { c.v = r.j.matter && r.j.matter.id !== id ? null : r.j; c.none = false; c.model = null; }  // (made one with another since: the package is that one's, on its own page)
  } catch {}
  c.busy = false; c.at = Date.now();
  // (what was read of the project was let go meanwhile, on the person's word in the overview: this answer is of
  // before it, and is no one's)
  if (PK.m[id] !== c) return;
  if (c.again || gen !== (c.gen || 0)) return pkLoad(id, true);
  // (a package being brought up to date: looked at again in a few seconds, while its page is the one shown)
  if (c.v && c.v.auto && c.v.auto.state === 'running') setTimeout(() => { if (['pack', 'matter'].includes(route.name) && route.id === id) pkLoad(id, false, true); }, 4000);
  if (dkOn()) render();
}
async function pkLoadList(force) {
  if (PK.listBusy || document.hidden || (!force && Date.now() - PK.listAt < 20000)) return;
  PK.listBusy = true;
  const gen = PK.listGen || 0;
  try { const j = await dkGet('/api/packs'); if (j && gen === (PK.listGen || 0)) PK.list = j; } catch {}
  PK.listBusy = false; PK.listAt = gen === (PK.listGen || 0) ? Date.now() : 0;
  if (dkOn()) render();
}

// ---------- the document, as the drawings need it ----------
// Parts by id, each one's top-level part, the bands of the map from the outside in (who uses it; its layers; what it
// keeps; what it uses outside), and the lines between top-level parts (those of their pieces count as their own).
function pkModel(doc) {
  const parts = doc.parts || [], by = new Map(parts.map(p => [p.id, p]));
  const top = id => { let p = by.get(id), n = 0; while (p && p.in && by.get(p.in) && n++ < 4) p = by.get(p.in); return p ? p.id : id; };
  const kids = new Map();
  for (const p of parts) if (p.in && by.has(p.in)) { if (!kids.has(p.in)) kids.set(p.in, []); kids.get(p.in).push(p); }
  const edges = new Map(), uses = new Map(), used = new Map();
  for (const l of doc.links || []) {
    if (!by.has(l.from) || !by.has(l.to)) continue;
    for (const [m, k] of [[uses, l.from], [used, l.to]]) { if (!m.has(k)) m.set(k, []); m.get(k).push(l); }
    const a = top(l.from), b = top(l.to);
    if (a === b) continue;
    const k = a + '>' + b;
    if (!edges.has(k)) edges.set(k, { k, a, b, links: [] });
    edges.get(k).links.push(l);
  }
  const tops = parts.filter(p => !p.in || !by.has(p.in));
  const layers = [];
  for (const p of tops) if (p.kind === 'module' && p.layer && !layers.includes(p.layer)) layers.push(p.layer);
  // (what is outside: above the layers when it comes to the project, below them when the project goes to it)
  const outs = tops.filter(p => p.kind === 'outside'), comes = p => { let o = 0, i = 0; for (const e of edges.values()) { if (e.a === p.id) o += e.links.length; if (e.b === p.id) i += e.links.length; } return o > i; };
  const bands = [];
  const above = outs.filter(comes), below = outs.filter(p => !comes(p));
  if (above.length) bands.push({ k: 'above', title: tt('用它的', 'Who uses it'), parts: above });
  layers.forEach((l, i) => bands.push({ k: 'l' + i, title: l, parts: tops.filter(p => p.kind === 'module' && p.layer === l) }));
  const loose = tops.filter(p => p.kind === 'module' && !p.layer);
  if (loose.length) bands.push({ k: 'loose', title: tt('其他', 'Other'), parts: loose });
  const stores = tops.filter(p => p.kind === 'store');
  if (stores.length) bands.push({ k: 'store', title: tt('它保存的', 'What it keeps'), parts: stores });
  if (below.length) bands.push({ k: 'below', title: tt('它用到的外部', 'What it uses outside'), parts: below });
  pkOrder(bands, [...edges.values()]);
  const gives = new Map();
  for (const p of parts) for (const g of p.gives || []) gives.set(g.id, { ...g, part: p.id });
  // (what is known to be wrong and not settled, by the part it is in)
  const issues = new Map();
  for (const x of doc.issues || []) if (x.state !== 'closed') for (const a of x.at || []) { if (!issues.has(a)) issues.set(a, []); issues.get(a).push(x); }
  return { doc, by, top, kids, edges: [...edges.values()], uses, used, bands, gives, layers, issues };
}
// ---------- the package against the code: what came after it was last checked ----------
// (how far behind, in a few words; '' when it is level or cannot be told)
const pkLag = v => { const b = v && v.behind; return b && b.known && b.commits ? tt(`落后 ${b.commits} 次提交`, `${b.commits} commits behind`) : ''; };
// (the files of a part changed since then: its own and its pieces')
function pkTouched(v, m, id) { const b = v.behind; if (!b || !b.known || !b.parts) return 0; return (b.parts[id] || 0) + (m.kids.get(id) || []).reduce((n, k) => n + pkTouched(v, m, k.id), 0); }
// (a part the deck's own updating could not be sure of, or one of its pieces)
const pkUnsure = (v, m, id) => !!(v.unsure && (v.unsure[id] || (m.kids.get(id) || []).some(k => v.unsure[k.id])));
// (a part's open issues: its own and its pieces')
const pkIssuesAt = (m, id) => [...(m.issues.get(id) || []), ...(m.kids.get(id) || []).flatMap(k => m.issues.get(k.id) || [])].filter((x, i, a) => a.indexOf(x) === i);
const pkOpenIssues = d => (d.issues || []).filter(x => x.state !== 'closed');
// (a length of text as a person counts it)
const pkChars = n => (n >= 10000 ? tt(`${(n / 10000).toFixed(1)} 万字`, `${Math.round(n / 1000)}k characters`) : tt(`${n} 字`, `${n} characters`));
const pkTime = ts => { const d = new Date(ts * 1000), p = n => String(n).padStart(2, '0'); return `${p(d.getHours())}:${p(d.getMinutes())}`; };
// (ids are each list's own: a guide may be named as a deployment is, and both are on one page. The page's own names begin with ~)
const pkGuideAt = id => '~g:' + id;
const pkWeb = u => typeof u === 'string' && /^https?:\/\/\S+$/i.test(u);
// (a command or a line to take along: shown as it is, with a button that copies it)
const pkCmd = (text, cls = '') => `<span class="pk-cmd ${cls}"><code>${esc(text)}</code><button type="button" class="cp" data-pk-copy="${esc(text)}" title="${tt('复制', 'Copy')}" aria-label="${tt('复制', 'Copy')}">${tt('复制', 'Copy')}</button></span>`;
// (within a band the parts stand near what they are tied to above and below: each takes the mean place of its
// neighbours in the other bands, a few rounds down and up, so that fewer lines cross)
function pkOrder(bands, edges) {
  const near = new Map();
  for (const e of edges) for (const [x, y] of [[e.a, e.b], [e.b, e.a]]) { if (!near.has(x)) near.set(x, []); near.get(x).push(y); }
  const place = new Map(), put = () => bands.forEach(b => b.parts.forEach((p, i) => place.set(p.id, (i + .5) / b.parts.length)));
  put();
  for (let round = 0; round < 6; round++) {
    for (const b of round % 2 ? [...bands].reverse() : bands) {
      const own = new Set(b.parts.map(p => p.id)), was = new Map(b.parts.map((p, i) => [p.id, i]));
      const want = p => { const ns = (near.get(p.id) || []).filter(n => !own.has(n) && place.has(n)); return ns.length ? ns.reduce((s, n) => s + place.get(n), 0) / ns.length : place.get(p.id); };
      const w = new Map(b.parts.map(p => [p.id, want(p)]));
      b.parts.sort((x, y) => w.get(x.id) - w.get(y.id) || was.get(x.id) - was.get(y.id));
      b.parts.forEach((p, i) => place.set(p.id, (i + .5) / b.parts.length));
    }
  }
}
function pkM(id) { const c = pkState(id); if (c.v && c.v.pack && !c.model) c.model = pkModel(c.v.pack); return c.v && c.v.pack ? c.model : null; }

// ---------- the frame of a project's page ----------
// (what this page has drawn, and from what: its own, since an address change clears the deck's. A page that is only
// asked to pick something else on it is not built again: it stays where the person scrolled it)
// (which state of a package a drawing is of: the newest of its items, and its newest event — a list put in another
// order is an event that moves no item's time)
const pkRev = v => [v.newest, ((v.events || [])[0] || {}).n, v.behind && [v.behind.known, v.behind.commits, v.behind.head, v.behind.files], v.unsure, v.auto && [v.auto.mode, v.auto.state, v.auto.today, v.auto.next, v.auto.why, (v.auto.last || {}).at]];
// (`pk` is the page itself: drawn anew, what is filled into it after, beside the map and under the field, is filled in again)
function pkOnce(key, data, fn) { const k = JSON.stringify(data); if (PK.sig[key] === k || (key in PK.sig && underPress())) return false; if (key === 'pk') for (const x of ['pk-side', 'pk-api']) delete PK.sig[x]; PK.sig[key] = k; fn(); return true; }
function pkBuild() {
  const here = route.id + '|' + route.tab, el = $('#pk');
  if (el && el.dataset.for === here) return dkStays(el.closest('.dk-page'));
  PK.sig = {}; PK.wired = ''; PK.hover = ''; PK.picked = null;
  $('#view').innerHTML = dkFrame(`<div class="dk-page pk-page"><div class="dk-panel pk-root" id="pk" data-for="${esc(here)}"><div class="dk-wait">${tt('读取中……', 'Loading…')}</div></div></div>`);
  pkLoad(route.id, !pkState(route.id).v);
}
function pkHead(v, m) {
  const a = (v.pack && v.pack.about) || {}, life = v.life || {}, f = v.facts || {}, [szh, sen, sst] = PK_STAGE[life.stage] || PK_STAGE.building;
  const ver = (f.version && f.version.text) || '';
  const tabs = PK_TABS.map(([k, zh, en]) => `<a href="${pkHref(route.id, k)}" class="${route.tab === k ? 'on' : ''}"${route.tab === k ? ' aria-current="page"' : ''}>${tt(zh, en)}</a>`).join('');
  const lag = pkLag(v);
  return `<header class="pk-head"><div class="t">${pkUp(v)}<h1>${esc(a.title || v.matter.title)}</h1>${(a.aka || []).length ? `<span class="aka">${esc(a.aka.join(' · '))}</span>` : ''}</div>
    <nav class="pk-tabs" aria-label="${tt('档案的几页', 'The pages of the package')}">${tabs}</nav>
    <div class="r">${dkChip(sst, tt(szh, sen))}${ver ? `<span class="ver" title="${tt('代码里写的版本', 'The version the code says')}">${esc(ver)}</span>` : ''}${lag ? `<a class="lag" href="${pkHref(route.id, 'life', '~keep')}" title="${tt('档案核对之后，代码又有了提交', 'The code has commits the package was not checked against')}">${lag}</a>` : v.newest ? `<span class="upd" title="${tt('档案最后一次改动', 'When the package last changed')}">${tt('档案更新于', 'Package updated')} ${esc(pkDay(v.newest))}</span>` : ''}<a class="all" href="#/over">${tt('总览', 'Overview')}</a></div></header>`;
}
// (the way back: a package is a piece of its matter)
const pkUp = v => `<a class="up" href="${dkHref(v.matter.id)}" title="${tt('回到这件事：它的进展、说过的话、会话', 'Back to the matter: where it stands, what was said, its sessions')}">${tt('这件事', 'The matter')}</a>`;
function pkDraw() {
  dkLoad();
  const c = pkState(route.id), v = c.v, el = $('#pk');
  if (!el) return;
  pkLoad(route.id);
  if (!v) { pkOnce('pk', [c.none, LANG], () => { el.innerHTML = `<div class="dk-wait">${c.none ? tt('没有这件事了。', 'This matter is gone.') : tt('读取中……', 'Loading…')}</div>`; }); return; }
  const m = pkM(route.id);
  if (!m) { pkOnce('pk', ['none', v.matter, LANG], () => { el.innerHTML = pkEmpty(v); }); return; }
  // (while the closing check is open, with what the person has chosen and written in it, what git says is held as it
  // was when it was opened: a file changed in some worktree does not take the form away under their hands)
  const mv = dkV(route.id);   // (the matter itself, where the desk has read it: what is still open in it)
  let stay = 0;
  pkOnce('pk', [route.id, route.tab, pkRev(v), v.life, !!v.held, v.on !== false, LANG, route.tab === 'arch' ? 0 : route.sel, route.tab === 'life' ? [PK.retire === route.id ? 'held' : v.facts, PK.retire, PK.busy, mv && mv.open.length] : 0, route.tab === 'trace' ? PK.only : 0, route.tab === 'api' ? PK.form : 0], () => {
    const body = { over: pkOver, arch: pkArch, api: pkApi, run: pkRun, trace: pkTrace, life: pkLife }[route.tab](v, m);
    const was = $('.pk-body'), top = was && el.dataset.tab === route.tab ? was.scrollTop : 0;   // (a page drawn again stays where the person scrolled it)
    stay = top;
    // (a row opens where it stands, on the needs page and on the page of running it: it stays under the hand, though
    // one opened before it shuts above it)
    const rowAt = () => { if (!route.sel) return null; if (route.tab === 'run') return document.getElementById('pk-x-' + route.sel); if (route.tab !== 'trace') return null; const bs = [...el.querySelectorAll('[data-pk-t]')]; return ['n:', 'f:', 'p:'].map(k => bs.find(b => b.dataset.pkT === k + route.sel)).find(Boolean) || null; };
    const row0 = was && el.dataset.tab === route.tab ? rowAt() : null, y0 = row0 ? row0.getBoundingClientRect().top : 0;
    // (what the person has chosen and written in the closing form stays in it when the page is drawn again)
    const form0 = el.querySelector('[data-pk-retire-form]'), note0 = form0 && form0.querySelector('[name="note"]');
    const held = form0 ? { out: (form0.querySelector('input[name="outcome"]:checked') || {}).value, note: note0 ? note0.value : '', at: note0 && document.activeElement === note0 ? [note0.selectionStart, note0.selectionEnd] : null } : null;
    // (what the person is typing into the page's own field stays under their hands when the page is drawn again)
    const f = document.activeElement, typing = f && f.id === 'pkQ' ? [f.selectionStart, f.selectionEnd] : null;
    // (the keyboard's place, on a row or on the link that opens one, is on it again after the drawing)
    const hold = !f || !el.contains(f) ? null : f.dataset.pkT ? ['t', f.dataset.pkT] : f.matches('[data-pk-fold]') && f.closest('[id^="pk-x-"]') ? ['x', f.closest('[id^="pk-x-"]').id] : null;
    PK.sideAt = ($('#pkSide') || {}).scrollTop || 0;
    el.innerHTML = pkHead(v, m) + `<div class="pk-body t-${route.tab}">${body}</div>`;
    el.dataset.tab = route.tab;
    if (top) $('.pk-body').scrollTop = top;
    const row1 = row0 && rowAt();
    if (row1) { const b = $('.pk-body'); b.scrollTop += row1.getBoundingClientRect().top - y0; stay = b.scrollTop; }
    const form1 = held && el.querySelector('[data-pk-retire-form]');
    if (form1) {
      const o = held.out && [...form1.querySelectorAll('input[name="outcome"]')].find(x => x.value === held.out), n = form1.querySelector('[name="note"]');
      if (o) o.checked = true;
      if (n) { n.value = held.note; if (held.at) { n.focus(); n.setSelectionRange(held.at[0], held.at[1]); } }
    }
    const q = typing && $('#pkQ');
    if (q) { q.focus(); q.setSelectionRange(typing[0], typing[1]); }
    const back = !hold ? null : hold[0] === 't' ? [...el.querySelectorAll('[data-pk-t]')].find(x => x.dataset.pkT === hold[1]) : document.getElementById(hold[1]) && document.getElementById(hold[1]).querySelector('[data-pk-fold]');
    if (back) back.focus({ preventScroll: true });
    // (in a window too narrow for all the pages' names, the one that is open is in sight)
    const on = el.querySelector('.pk-tabs a.on'), strip = on && on.parentElement;
    if (strip && strip.scrollWidth > strip.clientWidth) strip.scrollLeft = Math.max(0, on.offsetLeft - (strip.clientWidth - on.offsetWidth) / 2);
    PK.wired = '';
  });
  // (something on a long page opened by its address: brought into sight once, and left where the person then scrolls)
  if (route.sel && (route.tab === 'run' || route.tab === 'life')) pkOnce('pk-go', [route.id, route.tab, route.sel], () => { const here = PK.from === 'page'; PK.from = ''; if (here) return; const t = document.getElementById('pk-x-' + route.sel); if (t) t.scrollIntoView({ block: 'start', behavior: matchMedia('(prefers-reduced-motion: reduce)').matches ? 'auto' : 'smooth' }); });
  else { delete PK.sig['pk-go']; if (PK.from === 'page') PK.from = ''; }
  if (route.tab === 'api') pkApiAfter(v, m);
  if (route.tab === 'arch') pkArchAfter(v, m);
  if (route.tab === 'trace') pkTraceAfter(v, m);
  if (route.tab === 'life' && typeof dkLoadM === 'function') dkLoadM(route.id);
  // (a table or a map is filled in after the drawing: only now is the page as long as it was, and can be where it was)
  if (stay) { const b = $('.pk-body'); if (b && b.scrollTop !== stay) b.scrollTop = stay; }
  // (a row picked by its name from somewhere else on the page may be out of sight: it is brought in once)
  if (route.tab === 'trace' && route.sel) pkOnce('pk-see', [route.id, route.sel, !!$('.pk-body .pk-row.is-open')], () => { const b = $('.pk-body'), r = b && b.querySelector('.pk-row.is-open'); if (!r) return; const o = b.getBoundingClientRect(), q = r.getBoundingClientRect(); if (q.top < o.top + 8 || q.bottom > o.bottom - 8) r.scrollIntoView({ block: 'center', behavior: matchMedia('(prefers-reduced-motion: reduce)').matches ? 'auto' : 'smooth' }); });
  else delete PK.sig['pk-see'];
}
function pkEmpty(v) {
  return `<header class="pk-head"><div class="t">${pkUp(v)}<h1>${esc(v.matter.title)}</h1></div><div class="r"><a class="all" href="#/over">${tt('总览', 'Overview')}</a></div></header>
    <div class="pk-empty"><h2>${tt('这个项目还没有档案', 'This project has no package yet')}</h2>
    <p>${tt('档案由在这个项目里干活的 agent 来写：它读一遍代码，按固定的格式写出模块、接口、连线、功能、需求和部署，交给 Sturnus 保存。之后每次改动，它顺手更新。', 'The package is written by the agent that works on the project: it reads the code and writes down the parts, interfaces, lines, features, needs and deployments in a fixed format, and hands it to Sturnus. With each change it keeps it current.')}</p>
    <p class="how">${tt('在这个项目的会话里说：', 'In a session of this project, say:')}<code>${tt('读 amail pack format，给这个项目写一份档案，用 amail pack 交上来', 'Read `amail pack format`, write this project’s package, and hand it in with `amail pack`')}</code></p></div>`;
}

// ---------- the architecture: a map in bands, and what is picked beside it ----------
// Every box of the map has one width and stands in the same columns in every band, so that the gaps between the
// columns and between the rows run through the whole map. At rest no line is drawn: the boxes say what there is, in
// which layer. The lines of one part are drawn when it is pointed at or picked, and those of one thing followed
// through when it is; they run in the gaps, at right angles, and never over a box.
function pkBox(p, m, v) {
  const kids = (m.kids.get(p.id) || []).length, iss = pkIssuesAt(m, p.id).length, moved = pkTouched(v, m, p.id), unsure = pkUnsure(v, m, p.id);
  const marks = `${iss ? `<i class="iss" title="${tt(`${iss} 个问题还开着`, `${iss} open issues`)}">${iss}</i>` : ''}${moved || unsure ? `<i class="chg${unsure ? ' unsure' : ''}" title="${unsure ? tt('自动更新时拿不准这一块', 'The updating could not be sure of this part') : tt(`档案核对之后，这里的代码改过 ${moved} 个文件`, `${moved} files of it changed since the package was checked`)}"></i>` : ''}`;
  return `<button type="button" class="pk-box k-${p.kind}" data-pk-part="${esc(p.id)}" aria-label="${esc(p.title)}" title="${esc(p.title)}${p.does ? esc(tt('：', ': ') + p.does) : ''}"><span class="h"><em class="steps" aria-hidden="true"></em><b>${esc(p.title)}</b>${kids ? `<i class="n" title="${tt(`里面有 ${kids} 块`, `${kids} pieces inside`)}">+${kids}</i>` : ''}${marks ? `<i class="mk">${marks}</i>` : ''}</span><span class="d">${esc(p.does || '')}</span></button>`;
}
function pkArch(v, m) {
  const flows = v.pack.flows || [];
  const bands = m.bands.map(b => `<section class="pk-band b-${b.k.replace(/\d+$/, '')}" data-band="${esc(b.k)}"><h3>${esc(b.title)}</h3><div class="row">${b.parts.map(p => pkBox(p, m, v)).join('')}</div></section>`).join('');
  return `<div class="pk-arch"><div class="pk-mapwrap">
      ${flows.length ? `<div class="pk-flows"><span class="k">${tt('跟着一件事走', 'Follow one thing through')}</span>${flows.map(f => `<a class="pk-flow" data-pk-flow="${esc(f.id)}" href="${pkHref(route.id, 'arch', '~' + f.id)}">${esc(f.title)}</a>`).join('')}</div>` : ''}
      <div class="pk-map" id="pkMap">${bands}<svg class="pk-wires" id="pkWires" aria-hidden="true"></svg><svg class="pk-hops" id="pkHops" aria-hidden="true"></svg></div>
      <div class="pk-legend"><span><i class="l out"></i>${tt('它用到谁', 'what it uses')}</span><span><i class="l in"></i>${tt('谁用到它', 'what uses it')}</span>${(v.pack.issues || []).length ? `<span><i class="mk"><i class="iss">2</i></i>${tt('开着的问题', 'open issues')}</span>` : ''}${v.behind && v.behind.known && v.behind.commits ? `<span><i class="mk"><i class="chg"></i></i>${tt('档案核对后代码改过', 'code changed since the package was checked')}</span>` : ''}<span class="h">${tt('指着一个模块，画出它连着谁；点一下固定住', 'Point at a part to draw what it is tied to; pick it to hold that')}</span></div>
      <div class="pk-seqwrap" id="pkSeq"></div>
    </div><aside class="pk-side" id="pkSide" aria-live="polite"></aside></div>`;
}
// (what is picked: a part, by its id; or one thing followed through, by `~` and the flow's id)
function pkPicked(m) {
  const s = route.sel || '';
  if (s.startsWith('~')) { const f = (m.doc.flows || []).find(x => x.id === s.slice(1)); return f ? { flow: f } : {}; }
  return m.by.has(s) ? { part: m.by.get(s) } : {};
}
function pkArchAfter(v, m) {
  const map = $('#pkMap');
  if (!map) return;
  const pick = pkPicked(m);
  pkOnce('pk-side', [route.id, route.sel, pkRev(v), LANG], () => {
    // (drawn again for the same pick: what is read there stays where it was scrolled, and nothing is brought into sight or shown moving anew)
    const side = $('#pkSide'), same = PK.picked === route.sel, top = !same ? 0 : side.innerHTML ? side.scrollTop : PK.sideAt;
    PK.picked = route.sel;
    side.innerHTML = pick.part ? pkSidePart(pick.part, v, m) : pick.flow ? pkSideFlow(pick.flow, m) : pkSideHome(v, m);
    side.scrollTop = top;
    $('#pkSeq').innerHTML = pick.flow ? pkSeq(pick.flow, m) : '';
    pkMark(m, pick);
    PK.play++;
    pkHops(m, pick.flow, !same);
    // (a part picked from beside the map, where it is out of sight on it: brought into sight, and no further. One
    // picked on the map leaves the page where it is: the box and its lines are what was asked for, also in a window
    // where what is said of it lies under the map)
    const on = pick.part && map.querySelector('.pk-box.is-on');
    if (on && !same && PK.from !== 'map') on.scrollIntoView({ block: 'nearest', behavior: matchMedia('(prefers-reduced-motion: reduce)').matches ? 'auto' : 'smooth' });
    PK.from = '';
  });
  // (the lines are laid by where the boxes came to stand: again when the map's width changes)
  if (!PK.obs) PK.obs = new ResizeObserver(() => { const el = $('#pkMap'); if (!el || route.name !== 'pack' || route.tab !== 'arch') return; const mm = pkM(route.id); if (mm) { pkWire(mm, true); pkHops(mm, pkPicked(mm).flow, false); } });
  if (PK.obsOn !== map) { PK.obs.disconnect(); PK.obs.observe(map); PK.obsOn = map; }
  pkWire(m, false);
}
// (which boxes are lit and whose lines are drawn: the picked part with what it is tied to, the part pointed at while
// none is picked, or the parts one thing passes)
function pkMark(m, pick) {
  const map = $('#pkMap');
  if (!map) return;
  const hover = !pick.part && !pick.flow && PK.hover && m.by.has(PK.hover) ? m.top(PK.hover) : '';
  const t = pick.part ? m.top(pick.part.id) : hover, near = new Set();
  if (t) for (const e of m.edges) { if (e.a === t) near.add(e.b); else if (e.b === t) near.add(e.a); }
  const steps = new Map();
  if (pick.flow) pick.flow.steps.forEach((s, i) => { const k = m.top(s.at); if (!steps.has(k)) steps.set(k, []); steps.get(k).push(i + 1); });
  map.classList.toggle('is-flow', !!pick.flow);
  map.classList.toggle('is-pinned', !!pick.part);
  for (const b of map.querySelectorAll('.pk-box')) {
    const id = b.dataset.pkPart;
    b.classList.toggle('is-on', id === t);
    b.classList.toggle('is-near', near.has(id));
    b.classList.toggle('is-step', steps.has(id));
    b.querySelector('.steps').textContent = steps.has(id) ? steps.get(id).join(' · ') : '';
    b.setAttribute('aria-pressed', String(!!pick.part && id === t));
  }
  for (const a of document.querySelectorAll('.pk-flow')) a.classList.toggle('on', !!pick.flow && a.dataset.pkFlow === pick.flow.id);
  pkLines(m, t);
}
// Where the boxes stand: each one's place, the row and the column it is in, and the gaps a line may run in: over and
// under each row, and to the right of each column. A line runs only along these.
function pkGeom(map) {
  const o = map.getBoundingClientRect(), g = new Map(), at = (xs, x) => xs.findIndex(v => Math.abs(v - x) < 3);
  for (const b of map.querySelectorAll('.pk-box')) { const r = b.getBoundingClientRect(); g.set(b.dataset.pkPart, { x: r.left - o.left, y: r.top - o.top, w: r.width, h: r.height, band: b.closest('.pk-band') }); }
  const tops = [], lefts = [];
  for (const r of g.values()) { if (at(tops, r.y) < 0) tops.push(r.y); if (at(lefts, r.x) < 0) lefts.push(r.x); }
  tops.sort((a, b) => a - b); lefts.sort((a, b) => a - b);
  const rows = tops.map(t => ({ top: t, bottom: t })), cols = lefts.map(l => ({ left: l, right: l }));
  for (const r of g.values()) { r.r = at(tops, r.y); r.c = at(lefts, r.x); rows[r.r].band = r.band; rows[r.r].bottom = Math.max(rows[r.r].bottom, r.y + r.h); cols[r.c].right = Math.max(cols[r.c].right, r.x + r.w); }
  // (a band's name beside its boxes leaves the gap between two bands free; one over its boxes stands in that gap)
  const h3 = map.querySelector('.pk-band h3'), row = map.querySelector('.pk-band .row'), over = !!h3 && !!row && h3.getBoundingClientRect().bottom <= row.getBoundingClientRect().top + 1;
  const split = i => over && i + 1 < rows.length && rows[i].band !== rows[i + 1].band;
  const below = rows.map((r, i) => (i + 1 < rows.length && !split(i) ? (r.bottom + rows[i + 1].top) / 2 : r.bottom + 9));   // (the gap under each row, as a line leaving the row meets it)
  const above = rows.map((r, i) => (i && !split(i - 1) ? (rows[i - 1].bottom + r.top) / 2 : r.top - 9));                 // (the gap over each row, as a line coming to the row meets it)
  // (the gaps between two columns; where the bands' names stand over the boxes, only those to the right of every name)
  const named = over ? Math.max(...[...map.querySelectorAll('.pk-band h3')].map(h => { const rg = document.createRange(); rg.selectNodeContents(h); return rg.getBoundingClientRect().right - o.left; })) : -Infinity;
  const gx = cols.map((col, i) => (i + 1 < cols.length ? (col.right + cols[i + 1].left) / 2 : col.right + 8)).filter((x, i, all) => x > named + 8 || i === all.length - 1);
  return { g, below, above, gx, named, w: map.scrollWidth, h: map.scrollHeight };
}
// A line from box `a` to box `b`: out of a's foot (its head, when b stands higher or in the same row), along the gap
// beside its row, along a gap between two columns when b is more than a row away, and into b's head (its foot, from
// below). `lane` moves it a little off the middle of the gaps, so that lines going the two ways lie side by side;
// `da` and `db` move its two ends along the boxes' sides; of the gaps between columns that are as short a way, the
// one nearest to `hub` (`a` or `b`) is taken, so that the lines of one part run together and part where they must.
function pkRoute(geo, a, b, lane, da, db, hub) {
  const { below, above, gx } = geo, ax = a.x + a.w / 2 + da, bx = b.x + b.w / 2 + db;
  if (a.r === b.r) { const y = above[a.r] + lane; return [[ax, a.y], [ax, y], [bx, y], [bx, b.y]]; }
  const down = b.r > a.r, y1 = (down ? below[a.r] : above[a.r]) + lane, y2 = (down ? above[b.r] : below[b.r]) + lane, from = [ax, down ? a.y + a.h : a.y], to = [bx, down ? b.y : b.y + b.h];
  if (Math.abs(y1 - y2) < 1) return [from, [ax, y1], [bx, y1], to];
  const hx = hub === 'b' ? bx : ax;
  let x = gx[0], best = Infinity;
  for (const v of gx) { const d = Math.abs(v - ax) + Math.abs(v - bx) + Math.abs(v - hx) * .01; if (d < best) { best = d; x = v; } }
  return [from, [ax, y1], [x + lane, y1], [x + lane, y2], [bx, y2], to];
}
// (the way through those points as one stroke, its corners rounded)
function pkBend(pts, r = 7) {
  const ps = pts.filter((p, i) => !i || Math.abs(p[0] - pts[i - 1][0]) > .5 || Math.abs(p[1] - pts[i - 1][1]) > .5), n = x => x.toFixed(1);
  let d = `M${n(ps[0][0])},${n(ps[0][1])}`;
  for (let i = 1; i + 1 < ps.length; i++) {
    const [x0, y0] = ps[i - 1], [x1, y1] = ps[i], [x2, y2] = ps[i + 1], l1 = Math.hypot(x1 - x0, y1 - y0), l2 = Math.hypot(x2 - x1, y2 - y1), k = Math.min(r, l1 / 2, l2 / 2);
    d += ` L${n(x1 - (x1 - x0) / l1 * k)},${n(y1 - (y1 - y0) / l1 * k)} Q${n(x1)},${n(y1)} ${n(x1 + (x2 - x1) / l2 * k)},${n(y1 + (y2 - y1) / l2 * k)}`;
  }
  return d + ` L${n(ps[ps.length - 1][0])},${n(ps[ps.length - 1][1])}`;
}
// (where the boxes stand is measured once for a width of the map, and again when that changes)
function pkWire(m, force) {
  const map = $('#pkMap');
  if (!map) return;
  const geo = pkGeom(map), key = JSON.stringify([geo.w, geo.h, Math.round(geo.named) || 0, [...geo.g.values()].map(r => [Math.round(r.x), Math.round(r.y), Math.round(r.w), Math.round(r.h)])]);
  if (!force && PK.wired === key && PK.geo) return;
  PK.wired = key; PK.geo = geo;
  pkMark(m, pkPicked(m));
}
// (the lines of one part: to what it uses, dark; from what uses it, grey. Drawn anew only when the part or the map's
// measure is another)
function pkLines(m, t) {
  const svg = $('#pkWires'), geo = PK.geo;
  if (!svg || !geo || !PK.wired) return;   // (not before this drawing of the map is measured)
  const key = (t || '') + '|' + PK.wired;
  if (svg._k === key) return;
  svg._k = key;
  const tip = ['out', 'in'].map(k => `<marker id="pkTip-${k}" viewBox="0 0 8 8" refX="6.6" refY="4" markerWidth="7" markerHeight="7" orient="auto-start-reverse"><path class="tip-${k}" d="M1,1.2 L6.8,4 L1,6.8"/></marker>`).join('');
  const ins = [], outs = [];
  if (t && geo.g.has(t)) for (const e of m.edges) {
    if (e.a !== t && e.b !== t) continue;
    const a = geo.g.get(e.a), b = geo.g.get(e.b), out = e.a === t;
    if (a && b) (out ? outs : ins).push(`<path class="${out ? 'is-out' : 'is-in'}" data-e="${esc(e.k)}" d="${pkBend(pkRoute(geo, a, b, out ? -3 : 3, out ? -9 : 0, out ? 0 : 9, out ? 'a' : 'b'))}"/>`);
  }
  svg.setAttribute('viewBox', `0 0 ${geo.w} ${geo.h}`); svg.setAttribute('width', geo.w); svg.setAttribute('height', geo.h);
  svg.innerHTML = `<defs>${tip}</defs>` + ins.join('') + outs.join('');
}
// (a flow, drawn: from each step's part to the next one's, one after another; those going down and those going up
// lie side by side)
function pkHops(m, flow, anew) {
  const map = $('#pkMap'), svg = $('#pkHops');
  if (!map || !svg) return;
  if (!flow) { svg.innerHTML = ''; return; }
  const geo = (PK.wired && PK.geo) || pkGeom(map), still = !anew || matchMedia('(prefers-reduced-motion: reduce)').matches;
  let n = 0;
  const hops = [];
  for (let i = 0; i + 1 < flow.steps.length; i++) {
    const a = m.top(flow.steps[i].at), b = m.top(flow.steps[i + 1].at), ra = geo.g.get(a), rb = geo.g.get(b);
    if (a === b || !ra || !rb) continue;
    const lane = rb.r > ra.r || (rb.r === ra.r && rb.c > ra.c) ? -3 : 3;
    hops.push(`<path data-hop="${i + 1}" pathLength="1" d="${pkBend(pkRoute(geo, ra, rb, lane, lane * 3, lane * 3, 'a'))}" style="--i:${n++}"${still ? ' class="is-still"' : ''}/>`);
  }
  svg.setAttribute('viewBox', `0 0 ${geo.w} ${geo.h}`); svg.setAttribute('width', geo.w); svg.setAttribute('height', geo.h);
  svg.innerHTML = `<defs><marker id="pkTip-hop" viewBox="0 0 8 8" refX="6.6" refY="4" markerWidth="6" markerHeight="6" orient="auto-start-reverse"><path class="tip-hop" d="M1,1.2 L6.8,4 L1,6.8"/></marker></defs>` + hops.join('');
}

// ---------- beside the map ----------
function pkSideHome(v, m) {
  const a = v.pack.about || {}, n = m.bands.reduce((s, b) => s + (b.k.startsWith('l') ? b.parts.length : 0), 0);
  return `<div class="pk-sh"><span class="k">${tt('这张图', 'This map')}</span><h2>${tt(`${n} 个模块，分 ${m.layers.length} 层`, `${n} parts in ${m.layers.length} layers`)}</h2></div>
    <p class="pk-lead">${tt('从上往下是从外到里：最上面是用它的人和程序，往下是它的各层，再往下是它保存的东西和它用到的外部程序。', 'From the top down is from the outside in: who uses it, then its layers, then what it keeps and what it uses outside.')}</p>
    <div class="pk-sec"><h4>${tt('怎么看', 'How to read it')}</h4><ul class="pk-owns"><li>${tt('指着一个模块：画出它用到谁（深色线）、谁用到它（灰线）。', 'Point at a part: what it uses is drawn dark, what uses it grey.')}</li><li>${tt('点一下：固定住，这里列出它的接口、连线和已知的问题。', 'Pick it: that is held, and its interfaces, lines and known issues are listed here.')}</li><li>${tt('上面选一件事：一步一步画出它经过哪些模块。', 'Choose one thing above: the parts it passes are drawn step by step.')}</li></ul></div>
    ${a.runs ? `<div class="pk-sec"><h4>${tt('运行起来是什么样', 'What runs')}</h4><p>${esc(a.runs)}</p></div>` : ''}`;
}
function pkTie(l, m, other, word) {
  const p = m.by.get(other), via = l.via && m.gives.get(l.via);
  return `<li><a href="${pkHref(route.id, 'arch', other)}"><i class="l k-${l.kind}"></i><span class="w">${tt(...word[l.kind])}</span><b>${esc(p ? p.title : other)}</b></a><span class="what">${esc(l.what || '')}${via ? `<code>${esc(via.name)}</code>` : ''}</span></li>`;
}
function pkSidePart(p, v, m) {
  const up = p.in && m.by.get(p.in), kids = m.kids.get(p.id) || [], uses = m.uses.get(p.id) || [], used = m.used.get(p.id) || [];
  // (the lines of its pieces are its own too, said with the piece's name)
  const deep = (map, self) => kids.flatMap(k => (map.get(k.id) || []).map(l => ({ l, piece: k })).filter(x => m.top(self ? x.l.to : x.l.from) !== m.top(p.id)));
  const at = (v.at && v.at.parts && v.at.parts[p.id]) || 0;
  const feats = (v.pack.features || []).filter(f => (f.by || []).includes(p.id));
  const iss = pkIssuesAt(m, p.id), moved = pkTouched(v, m, p.id), unsure = pkUnsure(v, m, p.id), why = (v.pack.choices || []).filter(c => (c.at || []).includes(p.id));
  return `<div class="pk-sh"><span class="k">${up ? `<a href="${pkHref(route.id, 'arch', up.id)}">${esc(up.title)}</a> › ` : ''}${tt(...PK_KIND[p.kind] || PK_KIND.module)}${p.layer ? ` · ${esc(p.layer)}` : ''}</span><h2>${esc(p.title)}</h2>
      <a class="dk-ib x" href="${pkHref(route.id, 'arch')}" title="${tt('不选了', 'Clear')}" aria-label="${tt('不选了', 'Clear')}">${DI.x || '×'}</a></div>
    <p class="pk-lead">${esc(p.does || '')}</p>
    ${p.code || (p.also || []).length ? `<p class="pk-code" title="${tt('它在代码里的位置', 'Where it is in the code')}">${[p.code, ...(p.also || [])].filter(Boolean).map(c => `<code>${esc(c)}</code>`).join('')}</p>` : ''}
    ${unsure ? `<p class="pk-note warn">${tt('自动更新时拿不准这一块：下面写的可能和代码对不上。', 'The updating could not be sure of this part: what follows may not match the code.')}<a href="${pkHref(route.id, 'life', '~keep')}">${tt('怎么办', 'What to do')}</a></p>` : moved ? `<p class="pk-note">${tt(`档案核对之后，这里的代码改过 ${moved} 个文件：下面写的可能不是最新的。`, `${moved} files of it changed since the package was checked: what follows may not be the latest.`)}<a href="${pkHref(route.id, 'life', '~keep')}">${tt('看更新', 'See the updating')}</a></p>` : ''}
    ${iss.length ? `<div class="pk-sec"><h4>${tt('已知的问题', 'Known issues')}<span>${iss.length}</span></h4><ul class="pk-iss">${iss.map(x => `<li><a href="${pkHref(route.id, 'life', x.id)}"><i class="ik k-${esc(x.kind)}">${tt(...(PK_ISSUE[x.kind] || PK_ISSUE.bug))}</i><span>${esc(x.title)}</span></a></li>`).join('')}</ul></div>` : ''}
    ${(p.owns || []).length ? `<div class="pk-sec"><h4>${tt('只归它管的', 'What it alone looks after')}</h4><ul class="pk-owns">${p.owns.map(o => `<li>${esc(o)}</li>`).join('')}</ul></div>` : ''}
    ${(p.gives || []).length ? `<div class="pk-sec"><h4>${tt('接口', 'Interfaces')}<span>${p.gives.length}</span></h4><ul class="pk-gives">${p.gives.map(g => `<li><div class="n"><i class="f f-${esc(g.form)}">${tt(...(PK_FORM[g.form] || PK_FORM.call))}</i><code>${esc(g.name)}</code></div><p>${esc(g.does || '')}</p>${g.sig ? `<p class="sig">${esc(g.sig)}</p>` : ''}${g.eg ? pkCmd(g.eg, 'eg') : ''}</li>`).join('')}</ul></div>` : ''}
    ${why.length ? `<div class="pk-sec"><h4>${tt('为什么这样做', 'Why it is built so')}<span>${why.length}</span></h4><ul class="pk-why">${why.map(c => `<li><b>${esc(c.title)}</b><p>${esc(c.why || '')}</p></li>`).join('')}</ul></div>` : ''}
    ${kids.length ? `<div class="pk-sec"><h4>${tt('里面的几块', 'Its pieces')}<span>${kids.length}</span></h4><ul class="pk-pick">${kids.map(k => `<li><a href="${pkHref(route.id, 'arch', k.id)}"><b>${esc(k.title)}</b><span>${esc(k.does || '')}</span></a></li>`).join('')}</ul></div>` : ''}
    ${uses.length || deep(m.uses, true).length ? `<div class="pk-sec"><h4>${tt('它用到谁', 'What it uses')}<span>${uses.length + deep(m.uses, true).length}</span></h4><ul class="pk-ties">${uses.map(l => pkTie(l, m, l.to, PK_LINK)).join('')}${deep(m.uses, true).map(x => pkTie(x.l, m, x.l.to, PK_LINK)).join('')}</ul></div>` : ''}
    ${used.length || deep(m.used, false).length ? `<div class="pk-sec"><h4>${tt('谁用到它', 'What uses it')}<span>${used.length + deep(m.used, false).length}</span></h4><ul class="pk-ties">${used.map(l => pkTie(l, m, l.from, PK_LINKED)).join('')}${deep(m.used, false).map(x => pkTie(x.l, m, x.l.from, PK_LINKED)).join('')}</ul></div>` : ''}
    ${feats.length ? `<div class="pk-sec"><h4>${tt('它撑着的功能', 'Features it carries')}<span>${feats.length}</span></h4><ul class="pk-feats">${feats.map(f => `<li>${dkDot(PK_STATE[f.state] ? PK_STATE[f.state][2] : 'idle')}<a href="${pkHref(route.id, 'trace', f.id)}">${esc(f.title)}</a></li>`).join('')}</ul></div>` : ''}
    ${at ? `<p class="pk-at">${tt('这一块的记录最后改于', 'This part’s record last changed')} ${esc(pkDay(at))}</p>` : ''}`;
}
function pkSideFlow(f, m) {
  return `<div class="pk-sh"><span class="k">${tt('跟着一件事走', 'One thing followed through')}</span><h2>${esc(f.title)}</h2>
      <a class="dk-ib x" href="${pkHref(route.id, 'arch')}" title="${tt('关掉', 'Close')}" aria-label="${tt('关掉', 'Close')}">${DI.x || '×'}</a></div>
    <ol class="pk-steps">${f.steps.map((s, i) => { const p = m.by.get(s.at), t = m.by.get(m.top(s.at)); return `<li data-pk-step="${i + 1}" data-at="${esc(m.top(s.at))}"><i>${i + 1}</i><div><b>${esc(t ? t.title : s.at)}${p && t && p.id !== t.id ? `<span> › ${esc(p.title)}</span>` : ''}</b>${s.via && m.gives.get(s.via) ? `<code class="via">${esc(m.gives.get(s.via).name)}</code>` : ''}<p>${esc(s.does || '')}</p></div></li>`; }).join('')}</ol>
    <button type="button" class="dk-btn" data-pk-replay>${DI.again || ''}${tt('再走一遍', 'Play again')}</button>`;
}
// A flow as calls: a lane for each part it passes (in the order it first comes to them), a row for each step, an
// arrow from the lane it was in to the lane it comes to, named by the interface it comes in by.
function pkSeq(f, m) {
  const lanes = [];
  for (const s of f.steps) { const k = m.top(s.at); if (!lanes.includes(k)) lanes.push(k); }
  if (lanes.length < 2) return '';
  const rows = f.steps.map((s, i) => {
    const b = lanes.indexOf(m.top(s.at)), a = i ? lanes.indexOf(m.top(f.steps[i - 1].at)) : b, lo = Math.min(a, b), hi = Math.max(a, b), g = s.via && m.gives.get(s.via);
    const say = g ? `<code>${esc(g.name)}</code>` : `<span>${esc(s.does || '')}</span>`;
    return `<li class="${a === b ? 'self' : a < b ? 'fwd' : 'back'}" data-pk-step="${i + 1}" data-at="${esc(m.top(s.at))}" title="${esc(s.does || '')}" style="--lo:${lo + 1};--hi:${hi + 2};--span:${hi - lo + 1}"><div class="hop"><i>${i + 1}</i>${say}</div></li>`;
  }).join('');
  return `<section class="pk-seq" style="--n:${lanes.length}" aria-label="${tt('调用顺序', 'The order of the calls')}"><h3>${tt('调用顺序', 'The order of the calls')}<span>${tt('从上到下一步一步；箭头上是进来时用的接口', 'One step a row, from the top; an arrow names the interface it comes in by')}</span></h3>
    <div class="lanes">${lanes.map(k => `<a href="${pkHref(route.id, 'arch', k)}">${esc((m.by.get(k) || {}).title || k)}</a>`).join('')}</div><ol>${rows}</ol></section>`;
}

// ---------- the overview: one line on each thing, each leading to its page ----------
const pkCount = (xs, st) => (xs || []).filter(x => x.state === st).length;
function pkBar(xs) {
  const n = (xs || []).length || 1, done = pkCount(xs, 'done'), doing = pkCount(xs, 'doing');
  return `<span class="pk-bar" aria-hidden="true"><i class="d" style="width:${done / n * 100}%"></i><i class="g" style="width:${doing / n * 100}%"></i></span>`;
}
function pkLangs(langs) {
  const ls = [...(langs || [])].sort((a, b) => b.share - a.share);
  if (!ls.length) return '';
  return `<div class="pk-langs"><span class="strip" aria-hidden="true">${ls.map((l, i) => `<i class="s${Math.min(i, 4)}" style="flex:${Math.max(l.share, .012)}"></i>`).join('')}</span>
    <ul>${ls.map((l, i) => `<li><i class="sw s${Math.min(i, 4)}"></i><b>${esc(l.name)}</b><span class="n">${pkPct(l.share)}</span>${l.for ? `<span class="f">${esc(l.for)}</span>` : ''}</li>`).join('')}</ul></div>`;
}
// (a line of the package that may be a command or a path, to take along, or words, to read)
const pkSay = t => (/^[\x21-\x7e][\x20-\x7e]*$/.test(t || '') ? pkCmd(t) : `<span>${esc(t || '')}</span>`);
// (how a deployment is opened: its address as a link, and what else it takes)
const pkOpen = x => `${x.url ? (pkWeb(x.url) ? `<a class="u" href="${esc(x.url)}" target="_blank" rel="noopener">${esc(x.url)}</a>` : `<p class="u">${esc(x.url)}</p>`) : ''}${x.open ? `<p class="o">${pkSay(x.open)}</p>` : ''}`;
function pkDeployRow(x) {
  const [zh, en] = PK_DEPLOY[x.kind] || PK_DEPLOY.service;
  return `<li class="pk-dep"><div class="h"><span class="kind">${tt(zh, en)}</span><a class="t" href="${pkHref(route.id, 'run', x.id)}"><b>${esc(x.title)}</b></a>${x.at ? `<time>${esc(x.at)}</time>` : ''}</div>
    ${x.version ? `<p class="v">${esc(x.version)}</p>` : ''}<p class="w">${esc([x.host, x.where].filter(Boolean).join(tt('：', ': ')))}</p>${pkOpen(x)}</li>`;
}
// (why nothing git would say is shown: the project is held, or packages are off altogether; '' when it is followed)
const pkHush = v => (v.on === false ? tt('项目档案关着，不读 git', 'Packages are off: git is not read') : v.held ? tt('已暂停，不读 git', 'Held: git is not read') : '');
function pkOver(v, m) {
  const d = v.pack, a = d.about || {}, f = v.facts || {}, life = v.life || {}, feats = d.features || [], needs = d.needs || [];
  const mods = m.bands.filter(b => /^l\d|^loose/.test(b.k)), nmod = mods.reduce((s, b) => s + b.parts.length, 0), ngive = (d.parts || []).reduce((s, p) => s + (p.gives || []).length, 0);
  const groups = [];
  for (const x of feats) { const g = x.group || tt('功能', 'Features'); let e = groups.find(y => y.g === g); if (!e) groups.push(e = { g, xs: [] }); e.xs.push(x); }
  const open = needs.filter(n => n.state !== 'done'), iss = pkOpenIssues(d), b = v.behind, why = d.choices || [], guides = d.guides || [];
  const tag = (f.tags || [])[0], [szh, sen, sst] = PK_STAGE[life.stage] || PK_STAGE.building;
  // (held, or packages off: git is not asked, and that is what is said of what git would say)
  const hush = pkHush(v) ? `<span class="s">${esc(pkHush(v))}</span>` : '';
  // (six things said in a word each, in one strip under what the project is; each leads to its page)
  const facts = [
    [tt('现在', 'Now'), `${dkChip(sst, tt(szh, sen))}${life.stage === 'retired' && life.outcome ? `<span class="s">${life.outcome === 'worked' ? tt('做成了', 'It worked') : tt('没做成', 'It did not work')}</span>` : ''}`, pkHref(route.id, 'life')],
    [tt('版本', 'Version'), f.version ? `<b class="pk-mono">${esc(f.version.text)}</b>${tag ? `<span class="s">${tt(`最近的标签 ${esc(tag.name)}`, `last tag ${esc(tag.name)}`)}${f.since_tag ? tt(`；还没打标签的 ${f.since_tag} 次提交`, `; ${f.since_tag} commits not tagged yet`) : ''}</span>` : ''}` : hush || `<span class="s">${tt('代码里没写版本', 'The code names no version')}</span>`, pkHref(route.id, 'life')],
    [tt('规模', 'Size'), `<b>${tt(`${nmod} 个模块`, `${nmod} parts`)}</b><span class="s">${tt(`${m.layers.length} 层，${ngive} 个接口`, `${m.layers.length} layers, ${ngive} interfaces`)}</span>`, pkHref(route.id, 'arch')],
    [tt('最近一次提交', 'Last commit'), f.commits && f.commits.last ? `<b>${esc(pkDay(f.commits.last))}</b><span class="s">${tt(`近 30 天 ${f.commits.d30} 次，一共 ${f.commits.all} 次`, `${f.commits.d30} in 30 days, ${f.commits.all} in all`)}</span>` : hush || `<span class="s">${tt('读不到', 'Not known')}</span>`, pkHref(route.id, 'life')],
    [tt('已知的问题', 'Known issues'), (d.issues || []).length ? `<b>${tt(`${iss.length} 个开着`, `${iss.length} open`)}</b><span class="s">${Object.keys(PK_ISSUE).filter(k => iss.some(x => x.kind === k)).map(k => `${tt(...PK_ISSUE[k])} ${iss.filter(x => x.kind === k).length}`).join(' · ') || tt('记下来的都解决了', 'All on record are settled')}</span>` : `<span class="s">${tt('档案里还没有记', 'None on record yet')}</span>`, pkHref(route.id, 'life', '~issues')],
    [tt('档案跟上代码了吗', 'Is the package current'), hush ? hush : !b ? `<span class="s">${tt('不是代码仓库，没法比', 'No repository to hold it against')}</span>` : !b.known ? `<span class="s">${b.late ? tt('git 这次答得慢，过一会儿再看', 'Git was slow to answer; look again shortly') : tt('档案里写的提交在仓库里找不到，或者 git 没有答出来', 'The commit it names is not in the repository, or git did not say')}</span>` : b.commits ? `<b>${tt(`落后 ${b.commits} 次提交`, `${b.commits} commits behind`)}</b><span class="s">${tt(`动到 ${Object.keys(b.parts || {}).length} 个模块`, `${Object.keys(b.parts || {}).length} parts touched`)}${v.auto && v.auto.state === 'running' ? tt('，正在更新', ', being updated') : ''}</span>` : `<b>${tt('跟上了', 'Current')}</b><span class="s">${tt(`对到提交 ${esc(b.rev)}`, `checked against ${esc(b.rev)}`)}</span>`, pkHref(route.id, 'life', '~keep')],
  ];
  return `<div class="pk-over">
    <p class="pk-intro">${esc(a.intro || '')}</p>
    <dl class="pk-facts">${facts.map(([k, val, href]) => `<a href="${href}"><dt>${k}</dt><dd>${val}</dd></a>`).join('')}</dl>
    <div class="pk-cols"><div class="pk-main">
      <section class="pk-blk o1"><h3><a href="${pkHref(route.id, 'arch')}">${tt('它由什么组成', 'What it is made of')}</a><span>${tt('点一个模块，到架构图上看它', 'Pick a part to see it on the map')}</span></h3>
        <div class="pk-toc">${mods.map(b => `<div class="r"><span class="k">${esc(b.title)}</span><div class="c">${b.parts.map(p => `<a href="${pkHref(route.id, 'arch', p.id)}" title="${esc(p.does || '')}">${esc(p.title)}</a>`).join('')}</div></div>`).join('')}</div></section>
      ${(d.flows || []).length ? `<section class="pk-blk o3"><h3><a href="${pkHref(route.id, 'arch')}">${tt('跟着一件事走', 'Follow one thing through')}</a><span>${tt('在架构图上一步一步画出来', 'Drawn step by step on the map')}</span></h3>
        <div class="pk-chips">${d.flows.map(x => `<a class="pk-flow" href="${pkHref(route.id, 'arch', '~' + x.id)}">${esc(x.title)}</a>`).join('')}</div></section>` : ''}
      ${feats.length ? `<section class="pk-blk"><h3><a href="${pkHref(route.id, 'trace')}">${tt('能做什么', 'What it can do')}</a><span>${tt(`${feats.length} 项功能，${pkCount(feats, 'done')} 项做好了`, `${feats.length} features, ${pkCount(feats, 'done')} done`)}</span></h3>
        <ul class="pk-groups">${groups.map(g => `<li><span class="k">${esc(g.g)}</span>${pkBar(g.xs)}<span class="n">${pkCount(g.xs, 'done')} / ${g.xs.length}</span><span class="t">${g.xs.slice(0, 4).map(x => esc(x.title)).join(tt('、', ', '))}${g.xs.length > 4 ? tt(' 等', ', …') : ''}</span></li>`).join('')}</ul></section>` : ''}
      ${needs.length ? `<section class="pk-blk"><h3><a href="${pkHref(route.id, 'trace')}">${tt('被要求的', 'What was asked of it')}</a><span>${tt(`${needs.length} 条需求，${pkCount(needs, 'done')} 条做好了`, `${needs.length} needs, ${pkCount(needs, 'done')} met`)}</span></h3>
        ${open.length ? `<ul class="pk-open">${open.map(n => { const [zh, en, st] = PK_STATE[n.state] || PK_STATE.todo; return `<li>${dkChip(st, tt(zh, en))}<a href="${pkHref(route.id, 'trace', n.id)}">${esc(n.title)}</a><span class="f">${esc(n.from || '')}</span></li>`; }).join('')}</ul>` : `<p class="pk-quiet">${tt('记下来的需求都做好了。', 'Every need on record is met.')}</p>`}</section>` : ''}
      ${why.length ? `<section class="pk-blk"><h3>${tt('为什么这样做', 'Why it is built so')}<span>${tt(`${why.length} 个定下来的决定`, `${why.length} decisions that shaped it`)}</span></h3>
        <ul class="pk-whys">${why.map(c => `<li><b>${esc(c.title)}</b><p>${esc(c.why || '')}</p>${c.instead ? `<p class="no">${tt('没有做：', 'Not done: ')}${esc(c.instead)}</p>` : ''}${(c.at || []).some(a => m.by.has(a)) ? `<span class="at">${c.at.map(a => m.by.get(a)).filter(Boolean).map(p => `<a href="${pkHref(route.id, 'arch', p.id)}">${esc(p.title)}</a>`).join('')}</span>` : ''}</li>`).join('')}</ul></section>` : ''}
    </div><aside class="pk-aside">
      <section class="pk-blk o2"><h3><a href="${pkHref(route.id, 'run')}">${tt('部署在哪里，怎么打开', 'Where it is deployed and how to open it')}</a></h3>${(d.deploys || []).length ? `<ul class="pk-deps">${d.deploys.map(pkDeployRow).join('')}</ul>` : `<p class="pk-quiet">${tt('还没有部署到任何地方。', 'Not deployed anywhere yet.')}</p>`}</section>
      ${guides.length ? `<section class="pk-blk o4"><h3><a href="${pkHref(route.id, 'run', '~guides')}">${tt('怎么上手', 'Working on it')}</a></h3><ul class="pk-pick">${guides.map(g => `<li><a href="${pkHref(route.id, 'run', pkGuideAt(g.id))}"><b>${esc(g.title)}</b><span>${esc(g.when || '')}</span></a></li>`).join('')}</ul></section>` : ''}
      ${(a.langs || []).length ? `<section class="pk-blk"><h3>${tt('用什么写的', 'Written in')}</h3>${pkLangs(a.langs)}</section>` : ''}
      ${a.runs || (a.stack || []).length ? `<section class="pk-blk"><h3>${tt('运行起来是什么样', 'What runs')}</h3>${a.runs ? `<p class="pk-runs">${esc(a.runs)}</p>` : ''}${(a.stack || []).length ? `<ul class="pk-stack">${a.stack.map(x => `<li>${esc(x)}</li>`).join('')}</ul>` : ''}</section>` : ''}
    </aside></div></div>`;
}

// ---------- every interface, in one table ----------
// By its form (routes, commands, files, events, calls), each with the part that gives it, what it takes and gives
// back, who uses it (the lines that name it), and one use of it to take along. The table is drawn apart from the
// field above it, so that what the person types there stays under their hands.
function pkApi(v, m) {
  const all = (v.pack.parts || []).flatMap(p => (p.gives || []).map(g => ({ g, p }))), only = PK.form || '', n = f => all.filter(x => x.g.form === f).length;
  return `<div class="pk-api"><div class="pk-tfilter"><span class="dk-seg"><button type="button" data-pk-form="" class="${only ? '' : 'on'}">${tt('全部', 'All')}<i>${all.length}</i></button>${PK_FORMS.filter(n).map(f => `<button type="button" data-pk-form="${f}" class="${only === f ? 'on' : ''}">${tt(...PK_FORM[f])}<i>${n(f)}</i></button>`).join('')}</span>
      <input type="search" class="pk-find" id="pkQ" value="${esc(PK.q || '')}" placeholder="${tt('找一个接口：名字、模块、说明', 'Find an interface: a name, a part, what it does')}" aria-label="${tt('找一个接口', 'Find an interface')}" autocomplete="off" spellcheck="false">
      <span class="h">${tt(`${all.length} 个接口，来自 ${new Set(all.map(x => x.p.id)).size} 个模块`, `${all.length} interfaces of ${new Set(all.map(x => x.p.id)).size} parts`)}</span></div>
    <div id="pkApiT"></div></div>`;
}
function pkApiTable(v, m) {
  const d = v.pack, only = PK.form || '', q = (PK.q || '').trim().toLowerCase(), users = new Map();
  for (const l of d.links || []) if (l.via && m.by.has(l.from)) { if (!users.has(l.via)) users.set(l.via, []); if (!users.get(l.via).includes(l.from)) users.get(l.via).push(l.from); }
  const hit = ({ g, p }) => (!only || g.form === only) && (!q || [g.name, g.does, g.sig, g.eg, p.title, p.code].some(t => String(t || '').toLowerCase().includes(q)));
  const all = (d.parts || []).flatMap(p => (p.gives || []).map(g => ({ g, p }))).filter(hit);
  const name = g => { const h = g.form === 'http' && String(g.name).match(/^([A-Z]{2,7})\s+(\S.*)$/); return h ? `<i class="mth">${esc(h[1])}</i><code>${esc(h[2])}</code>` : `<code>${esc(g.name)}</code>`; };
  const row = ({ g, p }) => `<tr><th scope="row"><div class="nm">${name(g)}</div>${g.sig ? `<p class="sig">${esc(g.sig)}</p>` : ''}${g.eg ? pkCmd(g.eg, 'eg') : ''}</th>
    <td class="does">${esc(g.does || '')}</td><td class="gv"><a href="${pkHref(route.id, 'arch', p.id)}">${esc(p.title)}</a></td>
    <td class="us">${(users.get(g.id) || []).map(id => `<a href="${pkHref(route.id, 'arch', id)}">${esc(m.by.get(id).title)}</a>`).join('')}</td></tr>`;
  if (!all.length) return `<p class="pk-quiet">${q || only ? tt('没有对得上的接口。', 'No interface matches.') : tt('档案里还没有写接口。', 'No interface on record yet.')}</p>`;
  return `<table class="pk-apit"><thead><tr><th scope="col">${tt('接口', 'Interface')}</th><th scope="col">${tt('做什么', 'What it does')}</th><th scope="col">${tt('哪个模块给的', 'Given by')}</th><th scope="col">${tt('谁在用', 'Used by')}</th></tr></thead>
    ${PK_FORMS.filter(f => all.some(x => x.g.form === f)).map(f => `<tbody><tr class="g"><th colspan="4">${tt(...PK_FORM[f])}<span>${all.filter(x => x.g.form === f).length}</span></th></tr>${all.filter(x => x.g.form === f).map(row).join('')}</tbody>`).join('')}</table>`;
}
function pkApiAfter(v, m) {
  const el = $('#pkApiT');
  if (el) pkOnce('pk-api', [route.id, pkRev(v), PK.form, (PK.q || '').trim().toLowerCase(), LANG], () => { el.innerHTML = pkApiTable(v, m); });
}

// ---------- running it: where it is deployed and how it is opened, and how one works on it ----------
// One row for each deployment: what it is and what runs there, where, its address and how it is opened, and the way
// to open it. The rest of a row (how to see that it runs, its data and log, how a new version gets there) is under
// it and is opened by the row's own address, one at a time; the steps to work on the project likewise.
const pkSteps = steps => `<ol class="pk-cmds">${(steps || []).map(st => `<li><span>${esc(st.say || '')}</span>${st.cmd ? pkCmd(st.cmd) : ''}</li>`).join('')}</ol>`;
function pkRun(v, m) {
  const d = v.pack, a = d.about || {}, deps = d.deploys || [], guides = d.guides || [], hosts = new Set(deps.map(x => x.host || ''));
  const field = (k, val) => (val ? `<div class="f"><dt>${k}</dt><dd>${pkWeb(val) ? `<a href="${esc(val)}" target="_blank" rel="noopener">${esc(val)}</a>` : pkSay(val)}</dd></div>` : '');
  const fold = (id, on, shut, more) => `<a class="fold" href="${pkHref(route.id, 'run', on ? '' : id)}" data-pk-fold aria-expanded="${on}">${on ? shut : more}${PK_DOWN}</a>`;
  const dep = x => {
    const [zh, en] = PK_DEPLOY[x.kind] || PK_DEPLOY.service, on = route.sel === x.id, n = (x.steps || []).length;
    const rest = x.check || x.data || x.logs || x.how || n;
    return `<article class="pk-dp${on ? ' is-on' : ''}" id="pk-x-${esc(x.id)}"><div class="top">
        <div class="what"><h4><span class="kind">${tt(zh, en)}</span>${esc(x.title)}</h4>${x.version || x.at ? `<p class="now">${esc(x.version || '')}${x.at ? `<time>${tt('自', 'since')} ${esc(x.at)}</time>` : ''}</p>` : ''}</div>
        <div class="where">${x.host ? `<b>${esc(x.host)}</b>` : ''}${x.where ? `<span>${esc(x.where)}</span>` : ''}</div>
        <div class="open">${x.url ? (pkWeb(x.url) ? `<a class="u" href="${esc(x.url)}" target="_blank" rel="noopener">${esc(x.url)}</a>` : `<span class="u">${esc(x.url)}</span>`) : ''}${x.open ? pkSay(x.open) : ''}</div>
        <div class="go">${pkWeb(x.url) ? `<a class="dk-btn key" href="${esc(x.url)}" target="_blank" rel="noopener">${tt('打开', 'Open')}</a>` : ''}${rest ? fold(x.id, on, tt('收起', 'Less'), n ? tt(`怎么更新 · ${n} 步`, `Updating it · ${n} steps`) : tt('更多', 'More')) : ''}</div></div>
      ${on && rest ? `<div class="rest"><dl>${field(tt('看它在不在跑', 'To see that it runs'), x.check)}${field(tt('数据', 'Its data'), x.data)}${field(tt('日志', 'Its log'), x.logs)}</dl>
        ${x.how || n ? `<div class="up"><h5>${tt('新版本怎么上去', 'How a new version gets there')}</h5>${x.how ? `<p>${esc(x.how)}</p>` : ''}${n ? pkSteps(x.steps) : ''}</div>` : ''}</div>` : ''}</article>`;
  };
  const guide = g => { const on = route.sel === pkGuideAt(g.id), n = (g.steps || []).length; return `<article class="pk-guide${on ? ' is-on' : ''}" id="pk-x-${esc(pkGuideAt(g.id))}"><div class="top"><div class="what"><h4>${esc(g.title)}</h4>${g.when ? `<p class="when">${esc(g.when)}</p>` : ''}</div><div class="go">${fold(pkGuideAt(g.id), on, tt('收起', 'Less'), tt(`${n} 步`, `${n} steps`))}</div></div>
      ${on ? `<div class="rest">${pkSteps(g.steps)}${g.note ? `<p class="note">${esc(g.note)}</p>` : ''}</div>` : ''}</article>`; };
  return `<div class="pk-run">${a.runs ? `<p class="pk-runlead">${esc(a.runs)}</p>` : ''}
    <section class="pk-blk"><h3>${tt('部署在哪里，怎么打开', 'Where it is deployed and how to open it')}<span>${deps.length ? tt(`${deps.length} 处，在 ${hosts.size} 个地方`, `${deps.length} deployments in ${hosts.size} places`) : ''}</span></h3>
      ${deps.length ? `<div class="pk-dps"><div class="pk-dph" aria-hidden="true"><span>${tt('部署', 'Deployment')}</span><span>${tt('在哪里', 'Where')}</span><span>${tt('地址，怎么打开', 'Address, and how it is opened')}</span><span></span></div>${deps.map(dep).join('')}</div>` : `<p class="pk-quiet">${tt('还没有部署到任何地方。', 'Not deployed anywhere yet.')}</p>`}</section>
    <section class="pk-blk" id="pk-x-~guides"><h3>${tt('怎么上手', 'Working on it')}<span>${guides.length ? tt('照着做的步骤；命令可以复制', 'Steps to follow; a command can be copied') : ''}</span></h3>
      ${guides.length ? `<div class="pk-guides">${guides.map(guide).join('')}</div>` : `<p class="pk-quiet">${tt('档案里还没有写上手的步骤。', 'No steps on record yet.')}</p>`}</section></div>`;
}

// ---------- needs, features, parts: three columns and the lines between them ----------
function pkTrace(v, m) {
  const d = v.pack, needs = d.needs || [], feats = d.features || [], only = PK.only || '';
  const sts = ['done', 'doing', 'todo', 'shelved'].filter(st => needs.some(n => n.state === st) || feats.some(x => x.state === st));
  const groups = [];
  for (const x of feats) { const g = x.group || ''; let e = groups.find(y => y.g === g); if (!e) groups.push(e = { g, xs: [] }); e.xs.push(x); }
  // (the parts that carry a feature, in the map's order, under their layer)
  const carried = new Set(feats.flatMap(x => x.by || []));
  const cols = m.bands.map(b => ({ title: b.title, ps: b.parts.flatMap(p => [p, ...(m.kids.get(p.id) || [])]).filter(p => carried.has(p.id)) })).filter(b => b.ps.length);
  const shown = x => !only || x.state === only;
  // (the row that is picked says itself in full where it stands, under its own line: nothing is laid over the lists)
  const keys = new Set([...needs.filter(shown).map(x => 'n:' + x.id), ...feats.filter(shown).map(x => 'f:' + x.id), ...cols.flatMap(b => b.ps.map(x => 'p:' + x.id))]);
  const open = route.sel ? ['n:', 'f:', 'p:'].map(k => k + route.sel).find(k => keys.has(k)) || '' : '';
  const row = (key, cls, inner, title) => `<button type="button" class="pk-row${cls}${key === open ? ' is-open' : ''}" data-pk-t="${esc(key)}"${title ? ` title="${title}"` : ''} aria-expanded="${key === open}">${inner}</button>${key === open ? pkTraceSay(v, m, key) : ''}`;
  const item = (kind, x, more) => { const [zh, en, st] = PK_STATE[x.state] || PK_STATE.todo; return row(kind + ':' + x.id, '', `${dkDot(st)}<span class="t">${esc(x.title)}</span>${more || ''}`, tt(zh, en)); };
  return `<div class="pk-trace"><div class="pk-tfilter"><span class="k">${tt('只看', 'Show')}</span><span class="dk-seg"><button type="button" data-pk-only="" class="${only ? '' : 'on'}">${tt('全部', 'All')}</button>${sts.map(st => `<button type="button" data-pk-only="${st}" class="${only === st ? 'on' : ''}">${tt(...PK_STATE[st])}<i>${pkCount(needs, st)} · ${pkCount(feats, st)}</i></button>`).join('')}</span>
      <span class="h">${tt('点一条，看它连到哪些功能和模块', 'Pick one to see the features and parts it is tied to')}</span></div>
    <div class="pk-tgrid" id="pkT"><svg class="pk-wires" id="pkTW" aria-hidden="true"></svg>
      <section class="col"><h3>${tt('需求', 'Needs')}<span>${needs.filter(shown).length}</span></h3>${needs.filter(shown).map(n => item('n', n, n.from ? `<span class="f">${esc(n.from)}</span>` : '')).join('') || `<p class="pk-quiet">${tt('没有。', 'None.')}</p>`}</section>
      <section class="col"><h3>${tt('功能', 'Features')}<span>${feats.filter(shown).length}</span></h3>${groups.map(g => { const xs = g.xs.filter(shown); return xs.length ? `${g.g ? `<h4>${esc(g.g)}</h4>` : ''}${xs.map(x => item('f', x, x.since ? `<span class="f">${esc(x.since)}</span>` : '')).join('')}` : ''; }).join('') || `<p class="pk-quiet">${tt('没有。', 'None.')}</p>`}</section>
      <section class="col"><h3>${tt('撑着它们的模块', 'The parts that carry them')}<span>${cols.reduce((s, b) => s + b.ps.length, 0)}</span></h3>${cols.map(b => `<h4>${esc(b.title)}</h4>${b.ps.map(x => row('p:' + x.id, x.in ? ' sub' : '', `<span class="t">${esc(x.title)}</span>`)).join('')}`).join('')}</section>
    </div></div>`;
}
// (what one row is tied to, both ways: a need to the features that meet it and their parts, a part to the features it
// carries and the needs those meet, a feature to both)
function pkChain(d, key) {
  const [k, id] = [key.slice(0, 1), key.slice(2)], on = new Set([key]), lines = new Set();
  const feats = d.features || [], needs = d.needs || [];
  const viaFeat = f => { on.add('f:' + f.id); for (const p of f.by || []) { on.add('p:' + p); lines.add(`f:${f.id}>p:${p}`); } for (const n of needs) if ((n.met_by || []).includes(f.id)) { on.add('n:' + n.id); lines.add(`n:${n.id}>f:${f.id}`); } };
  if (k === 'f') { const f = feats.find(x => x.id === id); if (f) viaFeat(f); }
  else if (k === 'n') { const n = needs.find(x => x.id === id); for (const fid of (n && n.met_by) || []) { const f = feats.find(x => x.id === fid); if (!f) continue; on.add('f:' + f.id); lines.add(`n:${id}>f:${f.id}`); for (const p of f.by || []) { on.add('p:' + p); lines.add(`f:${f.id}>p:${p}`); } } }
  else for (const f of feats) if ((f.by || []).includes(id)) { on.add('f:' + f.id); lines.add(`f:${f.id}>p:${id}`); for (const n of needs) if ((n.met_by || []).includes(f.id)) { on.add('n:' + n.id); lines.add(`n:${n.id}>f:${f.id}`); } }
  return { on, lines };
}
function pkTraceAfter(v, m) {
  const grid = $('#pkT'), svg = $('#pkTW');
  if (!grid || !svg) return;
  const d = v.pack, o = grid.getBoundingClientRect(), g = new Map();
  for (const b of grid.querySelectorAll('[data-pk-t]')) { const r = b.getBoundingClientRect(); g.set(b.dataset.pkT, { l: r.left - o.left, r: r.right - o.left, y: r.top - o.top + r.height / 2 }); }
  const key = JSON.stringify([grid.scrollWidth, grid.scrollHeight, g.size, PK.only]);
  if (!PK.obsT) PK.obsT = new ResizeObserver(() => { if (route.name === 'pack' && route.tab === 'trace') { PK.tw = ''; const c = pkState(route.id); if (c.v && pkM(route.id)) pkTraceAfter(c.v, pkM(route.id)); } });
  if (PK.obsTOn !== grid) { PK.obsT.disconnect(); PK.obsT.observe(grid); PK.obsTOn = grid; PK.tw = ''; }
  if (PK.tw !== key) {
    PK.tw = key;
    const line = (a, b) => { const p = g.get(a), q = g.get(b); if (!p || !q) return ''; const mid = (p.r + q.l) / 2; return `<path data-l="${esc(a + '>' + b)}" d="M${p.r.toFixed(1)},${p.y.toFixed(1)} C${mid.toFixed(1)},${p.y.toFixed(1)} ${mid.toFixed(1)},${q.y.toFixed(1)} ${q.l.toFixed(1)},${q.y.toFixed(1)}"/>`; };
    svg.setAttribute('viewBox', `0 0 ${grid.scrollWidth} ${grid.scrollHeight}`);
    svg.innerHTML = (d.needs || []).flatMap(n => (n.met_by || []).map(f => line('n:' + n.id, 'f:' + f))).join('') + (d.features || []).flatMap(f => (f.by || []).map(p => line('f:' + f.id, 'p:' + p))).join('');
  }
  // (what is picked, else what is pointed at)
  const sel = route.sel || '', pick = ['n', 'f', 'p'].map(k => k + ':' + sel).find(k => g.has(k)) || (PK.thover && g.has(PK.thover) ? PK.thover : '');
  const c = pick ? pkChain(d, pick) : null;
  grid.classList.toggle('is-sel', !!c);
  grid.classList.toggle('is-pinned', !!c && !!sel && pick.slice(2) === sel);
  for (const b of grid.querySelectorAll('[data-pk-t]')) { b.classList.toggle('is-on', !!c && b.dataset.pkT === pick); b.classList.toggle('is-near', !!c && c.on.has(b.dataset.pkT)); b.setAttribute('aria-pressed', String(!!sel && b.dataset.pkT === pick)); }
  for (const p of svg.querySelectorAll('path')) p.classList.toggle('is-out', !!c && c.lines.has(p.dataset.l));
}
// (the picked row, said in full under its own line, with what it is tied to in words: those rows may be a screen
// away, and the person should not have to go looking for them)
function pkTraceSay(v, m, key) {
  const d = v.pack, k = key.slice(0, 1), id = key.slice(2), c = pkChain(d, key);
  const fs = (d.features || []).filter(x => (k !== 'f' || x.id !== id) && c.on.has('f:' + x.id)), ns = (d.needs || []).filter(x => (k !== 'n' || x.id !== id) && c.on.has('n:' + x.id)), ps = [...c.on].filter(x => x.startsWith('p:') && (k !== 'p' || x.slice(2) !== id)).map(x => m.by.get(x.slice(2))).filter(Boolean);
  const tie = (word, xs, tab) => (xs.length ? `<div class="tie"><span>${word}</span><div>${xs.map(x => `<a href="${pkHref(route.id, tab, x.id)}">${esc(x.title)}</a>`).join('')}</div></div>` : '');
  const forNeeds = tie(tt('为了', 'For'), ns, 'trace'), byParts = tie(tt('落在这些模块上', 'Carried by'), ps, 'arch');
  const shut = `<a class="shut" href="${pkHref(route.id, 'trace')}">${tt('收起', 'Close')}</a>`;
  const box = (cls, inner) => `<div class="pk-rsay k-${k}${cls}">${inner}</div>`;
  if (k === 'n') { const n = (d.needs || []).find(x => x.id === id); if (!n) return ''; const [zh, en, st] = PK_STATE[n.state] || PK_STATE.todo; return box('', `<div class="meta">${dkChip(st, tt(zh, en))}${n.from ? `<span>${esc(n.from)}</span>` : ''}${fs.length ? '' : `<span>${tt('还没有功能来满足它', 'No feature meets it yet')}</span>`}${shut}</div>${tie(tt('靠这些功能', 'Met by'), fs, 'trace')}${byParts}`); }
  if (k === 'f') { const f = (d.features || []).find(x => x.id === id); if (!f) return ''; const [zh, en, st] = PK_STATE[f.state] || PK_STATE.todo; return box('', `${f.does ? `<p>${esc(f.does)}</p>` : ''}<div class="meta">${dkChip(st, tt(zh, en))}${f.since ? `<span>${tt('自', 'since')} ${esc(f.since)}</span>` : ''}${shut}</div>${forNeeds}${byParts}`); }
  const x = m.by.get(id);
  return x ? box(x.in ? ' sub' : '', `${x.does ? `<p>${esc(x.does)}</p>` : ''}<div class="meta"><a class="dk-lnk" href="${pkHref(route.id, 'arch', x.id)}">${tt('到架构图上看它', 'See it on the map')}</a>${shut}</div>${tie(tt('它撑着', 'It carries'), fs, 'trace')}${forNeeds}`) : '';
}

// ---------- its life: how it stands, where it lives, its versions, what changed in the package, and its end ----------
// (how a remote's branch stands against the local one it is held to: named when it goes by another name here. A
// sentence of plain text, a branch's name in it as git has it: whoever writes it into the page makes it safe)
function pkAhead(b) {
  if (!b.local) return [tt('本地没有对应的分支', 'no local branch for it'), 'idle'];
  const other = b.local !== b.name, zh = other ? `本地的 ${b.local} ` : '本地', en = other ? `local ${b.local}` : 'local';
  if (b.ahead == null || b.behind == null) return [tt(`和${zh}没有共同的历史`, `no history shared with ${en}`), 'idle'];
  if (!b.ahead && !b.behind) return [tt(`和${zh}一致`, `same as ${en}`), 'done'];
  return [[b.ahead ? tt(`${zh}多 ${b.ahead} 次提交没推`, `${en} has ${b.ahead} commits not pushed`) : '', b.behind ? tt(`${zh}少 ${b.behind} 次提交`, `${en} is ${b.behind} behind`) : ''].filter(Boolean).join(tt('，', ', ')), b.ahead ? 'you' : 'go'];
}
function pkEventSay(e) {
  const L = { parts: ['模块', 'parts'], links: ['连线', 'lines'], features: ['功能', 'features'], needs: ['需求', 'needs'], flows: ['流程', 'flows'], deploys: ['部署', 'deployments'], guides: ['上手步骤', 'guides'], issues: ['问题', 'issues'], choices: ['决定', 'decisions'] };
  if (e.kind === 'stage') { const b = e.body || {}; return tt(`状态从「${(PK_STAGE[b.from] || [b.from])[0]}」改成「${(PK_STAGE[b.to] || [b.to])[0]}」`, `Changed from “${(PK_STAGE[b.from] || [0, b.from])[1]}” to “${(PK_STAGE[b.to] || [0, b.to])[1]}”`) + (b.outcome ? tt(`（${b.outcome === 'worked' ? '做成了' : '没做成'}）`, ` (${b.outcome === 'worked' ? 'it worked' : 'it did not work'})`) : '') + (b.note ? `：${b.note}` : ''); }
  if (e.kind === 'drop') return tt('档案被取走了', 'The package was taken away');
  if (e.kind === 'hold') return (e.body || {}).on ? tt('暂停了这个项目的分析和跟踪', 'The project was held: not analysed, not followed') : tt('恢复了这个项目的跟踪', 'The project is followed again');
  if (e.kind === 'auto') {
    const b = e.body || {}, read = ((b.chars || [])[0] || 0) + ((b.chars || [])[1] || 0), un = (b.unsure || []).length;
    if (b.failed) return tt(`自动更新没成（到提交 ${b.to}）：${pkWhy(b.failed)}`, `The updating failed (up to ${b.to}): ${b.failed}`);
    if (b.quiet) return tt(`核对到提交 ${b.to}：${b.commits} 次提交只动了文档、测试这类文件，档案不用改`, `Checked up to ${b.to}: ${b.commits} commits touched only documents, tests and the like, nothing to change`);
    return tt(`自动更新到提交 ${b.to}：看了 ${b.commits} 次提交、${b.files} 个文件的提要，一共 ${pkChars(read)}，改了 ${b.n || 0} 处`, `Updated by itself up to ${b.to}: an outline of ${b.commits} commits and ${b.files} files, ${pkChars(read)} in all, ${b.n || 0} changes`) + (un ? tt(`，${un} 块拿不准`, `, ${un} parts not sure`) : '') + ((b.left || []).length ? tt(`，回答里 ${b.left.length} 项不合格式没有收`, `, ${b.left.length} items of the answer not as the format says and left out`) : '') + ((b.held || []).length ? tt(`，${b.held.length} 处没有收（它没看过的，或它自己说拿不准的）`, `, ${b.held.length} changes held back (to what it was not shown, or to what it said it was not sure of)`) : '') + (b.note ? tt(`。${b.note}`, `. ${b.note}`) : '');
  }
  const b = e.body || {}, bits = [];
  if (b.about) bits.push(tt('简介', 'the summary'));
  for (const k in L) { const x = b[k]; if (!x) continue; const n = [[x.added, '加', 'added'], [x.changed, '改', 'changed'], [x.removed, '删', 'removed']].filter(y => (y[0] || []).length).map(y => tt(`${y[1]} ${y[0].length}`, `${y[0].length} ${y[2]}`)).concat(x.moved ? [tt('调了顺序', 'put in another order')] : []).join(tt('、', ', ')); if (n) bits.push(`${tt(...L[k])} ${n}`); }
  return tt('档案更新：', 'Package updated: ') + (bits.join(tt('；', '; ')) || tt('没有变化', 'nothing changed'));
}
function pkLife(v, m) {
  const d = v.pack, f = v.facts || {}, life = v.life || {}, works = f.works || [], main = works.find(w => w.main) || (f.root ? { path: f.root, branch: (f.head || {}).branch, head: (f.head || {}).hash, main: true, unasked: true } : null), side = works.filter(w => !w.main && !w.gone), gone = works.filter(w => w.gone).length;
  const stages = ['building', 'done', 'live', 'paused'], retired = life.stage === 'retired';
  // (git may have read a part of a folder only: what it found is said, and that the rest is not known)
  const dirty = w => (w.unasked ? '' : [w.dirty ? `<span class="warn">${tt(`${w.dirty} 处改动没提交`, `${w.dirty} uncommitted`)}</span>` : '', w.unsure ? `<span>${tt('有没有没提交的，没全读到', 'whether anything is uncommitted was not read in full')}</span>` : w.dirty ? '' : `<span class="ok">${tt('干净', 'clean')}</span>`].filter(Boolean).join(' · '));
  const folder = (w, main) => `<div class="pk-node${main ? ' main' : ''}"><b class="pk-mono">${esc(main ? pkPath(w.path) : pkPath(w.path).split('/').slice(-1)[0])}</b><span class="s">${tt('分支', 'branch')} <i class="pk-mono">${esc(w.branch || '—')}</i> · <i class="pk-mono">${esc(w.head || '')}</i>${dirty(w) ? ' · ' + dirty(w) : ''}</span></div>`;
  const remote = r => `<div class="pk-node"><b class="pk-mono">${esc(r.name)}${r.host ? `<span class="k">${esc(r.host)}</span>` : ''}</b><span class="u pk-mono">${esc(r.url || '')}</span>
      <ul class="br">${(r.branches || []).slice(0, 6).map(b => { const [say, st] = pkAhead(b); return `<li>${dkDot(st)}<i class="pk-mono">${esc(b.name)}</i><span>${esc(say)}</span></li>`; }).join('')}${(r.branches || []).length > 6 ? `<li class="more">${tt(`还有 ${(r.branches || []).length - 6} 个分支`, `${(r.branches || []).length - 6} more branches`)}</li>` : ''}</ul></div>`;
  // (where it is deployed is said in full on its own page: here, their names, each leading there)
  const out = (d.deploys || []).length ? `<p class="pk-out"><span>${tt('部署出去的', 'Deployed')}</span>${d.deploys.map(x => `<a href="${pkHref(route.id, 'run', x.id)}">${esc(x.title)}</a>`).join('')}</p>` : '';
  const tags = f.tags || [], c = f.commits || {};
  const late = f.late ? `<p class="pk-quiet pk-late">${tt('git 这次答得慢，没有等它说完：下面可能不全，过一会儿会再读一次。', 'git was slow to answer and was not waited for: what follows may be incomplete. It is read again shortly.')}</p>` : '';
  const where = !f.there && f.late ? '' : !f.there && pkHush(v) ? `<p class="pk-quiet">${tt(`${esc(pkHush(v))}：文件夹、分支和远端这里不显示。`, `${esc(pkHush(v))}: its folders, branches and remotes are not shown here.`)}</p>${out}` : !f.there ? `<p class="pk-quiet">${v.matter.kind === 'repo' ? tt(`这个文件夹现在读不到：${esc(pkPath(v.matter.key))}`, `This folder cannot be read now: ${esc(pkPath(v.matter.key))}`) : tt('这件事不是一个代码仓库，没有文件夹和远端可读。', 'This matter is no repository: there are no folders or remotes to read.')}</p>${out}`
    : `<div class="pk-lgrid">
        <section class="col"><h4>${tt('工作树', 'Worktrees')}<span>${side.length || ''}</span></h4>${side.length ? side.map(w => folder(w, false)).join('') : `<p class="pk-quiet">${tt('没有工作树：改动直接在主文件夹里做。', 'No worktrees: changes are made in the main folder.')}</p>`}${gone ? `<p class="pk-quiet">${tt(`另有 ${gone} 个工作树的目录不在了，只剩 git 里的记录。`, `${gone} more worktree${gone > 1 ? 's have' : ' has'} no folder any more, only git’s record of ${gone > 1 ? 'them' : 'it'}.`)}</p>` : ''}</section>
        <section class="col"><h4>${tt('主文件夹', 'Main folder')}</h4>${main ? folder(main, true) : ''}${f.head && f.head.subject ? `<p class="last">${tt('最近一次提交', 'Last commit')} · ${esc(pkDay(f.head.at))}<br><span>${esc(f.head.subject)}</span></p>` : ''}</section>
        <section class="col"><h4>${tt('远端', 'Remotes')}<span>${(f.remotes || []).length || ''}</span></h4>${(f.remotes || []).map(remote).join('') || `<p class="pk-quiet">${tt('没有远端：代码只在这台机器上。', 'No remote: the code is on this machine only.')}</p>`}</section></div>${out}`;
  return `<div class="pk-life">
    <section class="pk-blk"><h3>${tt('现在的状态', 'How it stands')}${life.set ? '' : `<span>${tt('还没有人定过：按有没有部署推出来的', 'Nobody has set it: taken from whether it is deployed')}</span>`}</h3>
      <div class="pk-stage">${retired ? `${dkChip('idle', tt('已废弃', 'Retired'))}<span class="s">${life.outcome === 'worked' ? tt('做成了', 'It worked') : life.outcome === 'failed' ? tt('没做成', 'It did not work') : ''}${life.at ? ` · ${esc(pkDay(life.at))}` : ''}${life.note ? ` · ${esc(life.note)}` : ''}</span><button type="button" class="dk-btn" data-pk-stage="paused">${tt('改回「搁置」', 'Back to “put aside”')}</button>`
        : `<span class="dk-seg">${stages.map(s => `<button type="button" data-pk-stage="${s}" class="${life.stage === s ? 'on' : ''}" aria-pressed="${life.stage === s}">${tt(...PK_STAGE[s])}</button>`).join('')}</span>`}</div></section>
    ${pkIssues(v, m)}
    <section class="pk-blk"><h3>${tt('它在哪里', 'Where it lives')}<span>${tt('工作树里改，合进主文件夹，再推到远端。远端的情况是这台机器上次同步时看到的。', 'Changed in worktrees, merged into the main folder, pushed to remotes. Remotes are as this machine last saw them.')}</span></h3>${late}${where}</section>
    ${f.there ? `<section class="pk-blk"><h3>${tt('版本', 'Versions')}<span>${f.version ? tt(`代码里写的是 ${esc(f.version.text)}（${esc(f.version.from)}）`, `The code says ${esc(f.version.text)} (${esc(f.version.from)})`) : ''}${c.first ? tt(`；第一次提交 ${pkDay(c.first)}，一共 ${c.all} 次`, `; first commit ${pkDay(c.first)}, ${c.all} in all`) : ''}</span></h3>
      ${tags.length ? `<ol class="pk-tags">${f.since_tag ? `<li class="untagged"><i></i><b>${tt('还没打标签的', 'Not tagged yet')}</b><span>${tt(`${f.since_tag} 次提交`, `${f.since_tag} commits`)}</span></li>` : ''}${tags.map(t => `<li title="${esc(t.name)}"><i></i><b class="pk-mono">${esc(t.name)}</b><span>${esc(pkDay(t.at))}</span></li>`).join('')}${f.tags_n > tags.length ? `<li class="more"><span>${tt(`更早还有 ${f.tags_n - tags.length} 个`, `${f.tags_n - tags.length} earlier`)}</span></li>` : ''}</ol>` : `<p class="pk-quiet">${tt('还没有打过版本标签。', 'No version has been tagged yet.')}</p>`}</section>` : ''}
    ${pkKeep(v, m)}
    <section class="pk-blk"><h3>${tt('档案的改动', 'Changes to the package')}</h3>${(v.events || []).length ? `<ul class="pk-events">${v.events.map(e => `<li><time>${esc(pkDay(e.at))}</time><span>${esc(pkEventSay(e))}</span>${e.by ? `<i>${esc(e.by)}</i>` : ''}</li>`).join('')}</ul>` : `<p class="pk-quiet">${tt('还没有记录。', 'Nothing on record yet.')}</p>`}</section>
    ${retired ? '' : `<section class="pk-blk pk-end"><h3>${tt('废弃这个项目', 'Retire this project')}</h3>${PK.retire === route.id ? pkRetire(v, m) : `<p class="pk-quiet">${tt('不再做、也不再用的时候：先列出它名下的所有东西让你过目，再记下它做成了没有。', 'When it is neither worked on nor used any more: everything that is its own is listed for you first, and whether it worked is put on record.')}</p><button type="button" class="dk-btn" data-pk-retire="open">${tt('列出它名下的东西', 'List what is its own')}</button>`}</section>`}
  </div>`;
}
// (what is known to be wrong or open: the ones not settled by kind, each with the parts it is in and where it is on
// record; the settled ones folded away. And a way back to the matter's own open work)
function pkIssues(v, m) {
  const all = v.pack.issues || [], open = all.filter(x => x.state !== 'closed'), closed = all.filter(x => x.state === 'closed'), mv = dkV(route.id), more = mv ? mv.open.length : 0;
  const kinds = Object.keys(PK_ISSUE).filter(k => open.some(x => x.kind === k));
  const row = x => { const [zh, en, st] = PK_ISTATE[x.state] || PK_ISTATE.open, at = (x.at || []).map(a => m.by.get(a)).filter(Boolean); return `<tr class="${route.sel === x.id ? 'is-on' : ''}" id="pk-x-${esc(x.id)}"><td class="k"><i class="ik k-${esc(x.kind)}">${tt(...(PK_ISSUE[x.kind] || PK_ISSUE.bug))}</i></td>
    <th scope="row"><b>${esc(x.title)}</b>${x.state !== 'open' ? dkChip(st, tt(zh, en)) : ''}${x.note ? `<p>${esc(x.note)}</p>` : ''}</th>
    <td class="at">${at.map(p => `<a href="${pkHref(route.id, 'arch', p.id)}">${esc(p.title)}</a>`).join('')}</td><td class="src">${esc([x.from, x.since].filter(Boolean).join(tt('，', ', ')))}</td></tr>`; };
  const table = xs => `<table class="pk-isst"><thead><tr><th scope="col">${tt('类别', 'Kind')}</th><th scope="col">${tt('问题', 'Issue')}</th><th scope="col">${tt('在哪些模块', 'In which parts')}</th><th scope="col">${tt('记在哪里', 'On record in')}</th></tr></thead><tbody>${xs.map(row).join('')}</tbody></table>`;
  return `<section class="pk-blk" id="pk-x-~issues"><h3>${tt('已知的问题', 'Known issues')}<span>${all.length ? tt(`${open.length} 个开着${kinds.length ? `（${kinds.map(k => `${PK_ISSUE[k][0]} ${open.filter(x => x.kind === k).length}`).join(' · ')}）` : ''}，${closed.length} 个已解决`, `${open.length} open${kinds.length ? ` (${kinds.map(k => `${PK_ISSUE[k][1]} ${open.filter(x => x.kind === k).length}`).join(' · ')})` : ''}, ${closed.length} closed`) : ''}</span>${more ? `<a class="more" href="${dkHref(route.id)}">${tt(`这个项目里还有 ${more} 项工作开着`, `${more} pieces of work still open in the project`)}</a>` : ''}</h3>
    ${open.length ? table(kinds.flatMap(k => open.filter(x => x.kind === k))) : `<p class="pk-quiet">${all.length ? tt('记下来的问题都解决了。', 'Every issue on record is settled.') : tt('档案里还没有记问题。', 'No issue on record yet.')}</p>`}
    ${closed.length ? `<details class="pk-closed"${closed.some(x => x.id === route.sel) ? ' open' : ''}><summary>${tt(`已解决的 ${closed.length} 个`, `${closed.length} closed`)}</summary>${table(closed)}</details>` : ''}</section>`;
}
// (the package against the code: how far behind it is and in which parts, how it is brought up to date and what the
// last time cost, and what the updating could not be sure of)
function pkKeep(v, m) {
  const b = v.behind, a = v.auto;
  // (held, or packages switched off altogether: its git is not read, so nothing is said of how far behind it is)
  if (v.on === false || v.held) {
    return `<section class="pk-blk" id="pk-x-~keep"><h3>${tt('档案跟上代码了吗', 'Is the package current')}</h3>
      <div class="pk-keep"><p class="st">${dkDot('idle')}<span>${v.on === false ? tt('项目档案整个关着：这里不读这个项目的 git，也不更新它的档案。档案本身留着，照常能看。', 'Packages are switched off altogether: this project’s git is not read here and its package not updated. The package itself is kept and read as before.') : tt('这个项目暂停了分析和跟踪：这里不读它的 git，也不更新它的档案。档案本身留着，照常能看。', 'This project is held: its git is not read here and its package not updated. The package itself is kept and read as before.')}${a && a.state === 'running' ? tt('在这之前已经交给模型的一次更新还在做：做完会留下，也算进今天的次数。', ' An update that had gone to the model before this is still under way: it is kept when it is done, and counts for today.') : ''}</span></p>
        <div class="how">${v.on === false ? `<a class="dk-btn" href="#/over">${tt('到总览页打开', 'Switch it on in the overview')}</a>` : `<button type="button" class="dk-btn" data-pk-hold="0">${tt('恢复跟踪', 'Follow it again')}</button>`}</div></div></section>`;
  }
  if (!b) return '';   // (no repository to hold it against)
  const parts = b.known ? Object.keys(b.parts || {}).map(id => m.by.get(id)).filter(Boolean) : [], un = Object.keys(v.unsure || {}).map(id => m.by.get(id)).filter(Boolean);
  const chips = ps => ps.map(p => `<a href="${pkHref(route.id, 'arch', p.id)}">${esc(p.title)}</a>`).join('');
  const [st, say] = !b.known && b.late ? ['idle', tt('git 这次答得慢，还说不出档案落后多少：过一会儿再看。', 'Git was slow to answer this time: how far behind the package is cannot be said yet.')]
    : !b.known ? ['idle', tt(`档案里写的提交 ${b.rev} 在这个仓库里找不到，或者 git 这次没有答出来：说不出它落后多少。`, `The commit the package names, ${b.rev}, is not in this repository, or git did not say this time: how far behind it is cannot be told.`)]
    // (a package written on a branch this folder is not on yet names a commit that is not the folder's: nothing here is newer than it, and it is said so)
    : !b.commits ? ['done', b.head && b.rev && !String(b.head).startsWith(b.rev) && !String(b.rev).startsWith(b.head)
      ? tt(`档案核对到提交 ${b.rev}；这个文件夹现在在提交 ${b.head}，里面没有档案没看过的提交。`, `The package is checked against ${b.rev}; this folder is at ${b.head}, which holds no commit the package has not seen.`)
      : tt(`档案核对到提交 ${b.rev}，就是现在的代码。`, `The package is checked against ${b.rev}, which is the code as it stands.`)]
      : ['you', tt(`档案核对到提交 ${b.rev}；之后又有 ${b.commits} 次提交，改了 ${b.files} 个文件，动到 ${parts.length} 个模块${b.loose_n ? `，另有 ${b.loose_n} 个文件不属于任何模块` : ''}。`, `The package is checked against ${b.rev}; ${b.commits} commits came after it, changing ${b.files} files in ${parts.length} parts${b.loose_n ? `, and ${b.loose_n} files that are no part's` : ''}.`)];
  const when = ts => `${pkDay(ts) === pkDay(Date.now() / 1000) ? '' : pkDay(ts) + ' '}${pkTime(ts)}`, l = a && a.last, read = l ? ((l.chars || [])[0] || 0) + ((l.chars || [])[1] || 0) : 0;
  const how = !a ? '' : a.state === 'running' ? tt('正在更新……', 'Being updated…')
    : a.mode === 'off' ? tt('不自动更新：要更新就点「现在更新」，或者让项目里的会话交一份新的。', 'Not updated by itself: press “Update now”, or have a session of the project hand a new one in.')
      : a.state === 'off' ? tt('这个项目搁置或已废弃，不自动更新。', 'This project is paused or retired: not updated by itself.')
      : a.state === 'failed' ? tt(`上一次自动更新没成：${pkWhy(a.why)}。代码再有提交时会再试，也可以现在再试一次。`, `The last updating failed: ${a.why || ''}. It is tried again when the code moves on, or now on your word.`)
        : a.state === 'unknown' ? tt('说不出落后多少的时候不自动更新：能说出来了再接着来。', 'Not updated by itself while how far behind it is cannot be told: it goes on once that can be said.')
        : a.state === 'spent' && a.why === 'all' ? tt('今天所有项目的自动更新加起来到了一天的总上限：明天接着来。', 'The updatings of all projects together have reached the day’s limit: it goes on tomorrow.')
        : a.state === 'spent' ? tt(`今天已经为它问了模型 ${a.today} 次（你点的“现在更新”也算），到了一天的上限：明天接着来。`, `A model was asked for it ${a.today} times today (your own “Update now” included), which is the day's limit: it goes on tomorrow.`)
          : a.state === 'due' ? tt('马上自动更新。', 'About to be updated.')
            : a.state === 'waiting' ? (a.mode === 'daily' ? tt(`${when(a.next)} 自动更新。`, `Updated by itself at ${when(a.next)}.`) : tt(`等代码停下来一会儿（${when(a.next)} 左右）自动更新。`, `Updated by itself once the code has stood a while (around ${when(a.next)}).`))
              : a.mode === 'daily' ? tt('每天清晨核对一次：有新的提交就更新。', 'Held against the code once a day, early: updated when there are new commits.') : tt('代码有了新的提交、停下来一刻钟之后，自动更新。', 'Updated by itself a quarter of an hour after new commits have come to rest.');
  return `<section class="pk-blk" id="pk-x-~keep"><h3>${tt('档案跟上代码了吗', 'Is the package current')}<span>${tt('只读提交说明和增删的声明，不读整份代码；一次只更新被动到的模块', 'From the commits’ messages and the declarations that came and went, never the whole code; only the parts touched')}</span></h3>
    <div class="pk-keep"><p class="st">${dkDot(st)}<span>${esc(say)}</span></p>
      ${parts.length ? `<div class="ps"><span>${tt('动到的模块', 'Parts touched')}</span>${chips(parts)}</div>` : ''}
      ${a ? `<div class="how"><span class="dk-seg" title="${tt('这个选择对所有项目都算数', 'This choice holds for every project')}">${Object.keys(PK_MODE).map(k => `<button type="button" data-pk-mode="${k}" class="${a.mode === k ? 'on' : ''}" aria-pressed="${a.mode === k}">${tt(...PK_MODE[k])}</button>`).join('')}</span><span class="all">${tt('所有项目', 'every project')}</span><span class="say">${esc(how)}</span>${b.known && b.commits && a.state !== 'running' ? `<button type="button" class="dk-btn" data-pk-update${PK.busy === 'update' ? ' disabled' : ''}>${tt('现在更新', 'Update now')}</button>` : ''}<button type="button" class="dk-lnk hold" data-pk-hold="1" title="${tt('不再读这个项目的 git，也不再更新它的档案；随时可以恢复', 'Its git is no longer read and its package no longer updated; it can be followed again at any time')}">${tt('暂停这个项目', 'Hold this project')}</button></div>` : ''}
      ${l ? `<p class="last">${l.failed ? tt(`上一次（${when(l.at)}）没成：${esc(pkWhy(l.failed))}`, `Last time (${when(l.at)}) it failed: ${esc(l.failed)}`) : l.quiet ? tt(`上一次（${when(l.at)}）：${l.commits} 次提交只动了文档、测试这类文件，没有问模型。`, `Last time (${when(l.at)}): ${l.commits} commits touched only documents, tests and the like; no model was asked.`) : tt(`上一次（${when(l.at)}）：看了 ${l.commits} 次提交、${l.files} 个文件的提要，连回答一共 ${pkChars(read)}，改了 ${l.n || 0} 处。`, `Last time (${when(l.at)}): an outline of ${l.commits} commits and ${l.files} files, ${pkChars(read)} with the answer, ${l.n || 0} changes.`) + ((l.left || []).length ? tt(`回答里有 ${l.left.length} 项不合格式，没有收（在下面的修改记录里）。`, ` ${l.left.length} items of the answer were not as the format says and were left out (see the record below).`) : '')}</p>` : ''}
      ${un.length ? `<div class="un"><p>${dkDot('you')}<span>${tt(`这 ${un.length} 块，自动更新时从提要里看不准，没有动：`, `Of these ${un.length} parts the updating could not be sure from the outline, and left them:`)}</span>${chips(un)}</p><button type="button" class="dk-btn" data-pk-reread>${tt('让项目里的会话重读这几块', 'Have a session of the project read them again')}</button></div>` : ''}</div></section>`;
}
// (the end of a project: all that is its own, shown before anything is recorded. This records; it removes nothing)
function pkRetire(v, m) {
  const d = v.pack, f = v.facts || {}, rows = [];
  for (const w of (f.works || []).filter(w => !w.gone)) rows.push([w.main ? tt('主文件夹', 'Main folder') : tt('工作树', 'Worktree'), pkPath(w.path), [w.dirty ? tt(`有 ${w.dirty} 处改动没提交`, `${w.dirty} uncommitted changes`) : '', w.unsure ? tt('有没有没提交的改动，没全读到', 'Whether anything is uncommitted was not read in full') : ''].filter(Boolean).join(tt('；', '; ')), 1]);
  for (const r of f.remotes || []) rows.push([tt('远端仓库', 'Remote repository'), r.url || r.name, tt(`${(r.branches || []).length} 个分支`, `${(r.branches || []).length} branches`), 1]);
  for (const x of d.deploys || []) rows.push([tt('部署', 'Deployment'), x.title, [x.where, x.url].filter(Boolean).join(' · ')]);
  for (const p of (d.parts || []).filter(p => p.kind === 'store')) rows.push([tt('它保存的数据', 'Data it keeps'), p.title, p.does || '']);
  // (the closing check: every loose end the deck can see, said as it is. What is open is for the person to close or to leave)
  const works = f.works || [], dirty = works.filter(w => w.dirty), unread = works.filter(w => w.unsure), gone = works.filter(w => w.gone), side = works.filter(w => !w.main && !w.gone), only = f.only_here, alone = ((only || {}).branches || []).map(b => b[0]);
  const needs = (d.needs || []).filter(n => n.state === 'doing' || n.state === 'todo').length, feats = (d.features || []).filter(x => x.state === 'doing' || x.state === 'todo').length, stores = (d.parts || []).filter(p => p.kind === 'store').length, deps = (d.deploys || []).length;
  // (git did not answer in full: none of what it would have said is taken for in order)
  // (held, or packages off: git was not asked, and the list says so; it is not taken for "nothing is open")
  const hush = v.matter && v.matter.kind === 'repo' ? pkHush(v) : '';
  const audit = f.late ? [['you', tt('git 这次没有答全：有没有没提交的改动、没推的提交、没收掉的工作树，现在说不准。过一会儿再打开这张清单。', 'git did not answer in full this time: whether changes are uncommitted, commits not pushed or worktrees still standing cannot be said now. Open this list again shortly.')]] : !f.there && hush ? [['you', tt(`${hush}：有没有没提交的改动、没推的提交、没收掉的工作树，这里没有查。${v.on === false ? '到总览页打开项目档案' : '恢复跟踪'}之后再打开这张清单。`, `${hush}. Whether changes are uncommitted, commits not pushed or worktrees still standing was not checked here. ${v.on === false ? 'Switch packages on in the overview' : 'Follow the project again'}, then open this list again.`)]] : !f.there ? [] : [
    dirty.length ? ['you', tt(`${dirty.length} 个文件夹里有没提交的改动（共 ${dirty.reduce((a, w) => a + w.dirty, 0)} 处）`, `${dirty.length} folders hold uncommitted changes (${dirty.reduce((a, w) => a + w.dirty, 0)} in all)`)] : works.length && !unread.length && !gone.length ? ['done', tt('没有未提交的改动', 'No uncommitted changes')] : null,
    unread.length ? ['you', tt(`${unread.length} 个文件夹里有没有没提交的改动，这次没有全读到`, `Whether ${unread.length} ${unread.length === 1 ? 'folder holds' : 'folders hold'} uncommitted changes could not be read in full this time`)] : works.length ? null : ['you', tt('有没有没提交的改动，这次没有读到', 'Whether anything is uncommitted could not be read this time')],
    !(f.remotes || []).length ? ['you', tt('没有远端：代码只在这台机器上', 'No remote: the code is on this machine only')] : !only ? ['you', tt('有没有提交只在这台机器上，这次没有读到', 'Whether any commit is on this machine alone could not be read this time')] : only.commits ? ['you', tt(`${only.commits} 次提交只在这台机器上，哪个远端都没有${alone.length ? `：分支 ${alone.slice(0, 4).join('、')}${alone.length > 4 ? ' 等' : ''}` : ''}${only.loose ? `；其中 ${only.loose} 次不在任何分支上（工作树停在没有分支的提交上）` : ''}`, `${only.commits} commits are on this machine alone, on no remote${alone.length ? `: branch ${alone.slice(0, 4).join(', ')}${alone.length > 4 ? ' and more' : ''}` : ''}${only.loose ? `; ${only.loose} of them on no branch (a worktree stands on a commit of no branch)` : ''}`)] : ['done', tt('本地分支上的提交，远端上都有', 'Every commit of a local branch is on a remote')],
    gone.length ? ['you', tt(`${gone.length} 个工作树的目录不在了，里面当时有没有没提交的改动，说不准。git 里还留着它们的记录`, `${gone.length} worktree${gone.length > 1 ? 's have' : ' has'} no folder any more: whether anything in ${gone.length > 1 ? 'them' : 'it'} was uncommitted is not known. Git still has ${gone.length > 1 ? 'them' : 'it'} on record`)] : null,
    side.length ? ['you', tt(`还有 ${side.length} 个工作树没收掉`, `${side.length} worktrees still stand`)] : ['done', tt('没有留下的工作树', 'No worktree left standing')],
  ].filter(Boolean);
  audit.push(deps ? ['you', tt(`档案里记着 ${deps} 处部署：停掉一处，就从档案里去掉一处`, `${deps} deployments on record: as each is stopped, take it out of the package`)] : ['done', tt('没有记着的部署', 'No deployment on record')]);
  if (stores) audit.push(['you', tt(`它保存着 ${stores} 处数据：留还是删，要你定`, `It keeps data in ${stores} places: to keep or to delete is yours to decide`)]);
  if (needs || feats) audit.push(['idle', tt(`${needs} 条需求、${feats} 项功能还没做完：废弃后就不做了`, `${needs} needs and ${feats} features are not finished: retired, they are dropped`)]);
  const open = audit.filter(a => a[0] === 'you').length;
  return `<div class="pk-audit"><h4>${tt('收尾检查', 'Closing check')}<span>${open ? tt(`${open} 项还开着`, `${open} still open`) : tt('都收好了', 'All closed')}</span></h4><ul>${audit.map(([st, say]) => `<li>${dkDot(st)}<span>${esc(say)}</span></li>`).join('')}</ul></div>
    <p class="pk-warn">${tt('这一步只做记录：下面这些文件夹、远端仓库、部署和数据，Sturnus 一样都不会删。要清理，请照着这张清单一项项处理。', 'This only puts it on record: Sturnus removes none of the folders, remotes, deployments and data below. To clean up, go through this list item by item.')}</p>
    <table class="pk-inv"><tbody>${rows.map(r => `<tr><th>${esc(r[0])}</th><td${r[3] ? ' class="pk-mono"' : ''}>${esc(r[1])}</td><td>${esc(r[2])}</td></tr>`).join('')}</tbody></table>
    <form class="pk-retire" data-pk-retire-form autocomplete="off"><fieldset><legend>${tt('它做成了吗？', 'Did it work?')}</legend>
      <label><input type="radio" name="outcome" value="worked" required> ${tt('做成了', 'It worked')}</label><label><input type="radio" name="outcome" value="failed" required> ${tt('没做成', 'It did not')}</label></fieldset>
      <label class="note"><span>${tt('留一句话（可以不写）', 'A sentence to keep (optional)')}</span><input name="note" maxlength="400"></label>
      <div class="acts"><button type="submit" class="dk-btn key">${tt('记为已废弃', 'Record it as retired')}</button><button type="button" class="dk-btn" data-pk-retire="close">${tt('先不废弃', 'Not now')}</button></div></form>`;
}

// ---------- what the person does on these pages ----------
document.addEventListener('click', e => {
  if (route.name !== 'pack') return;
  const q = s => e.target.closest && e.target.closest(s);
  const box = q('[data-pk-part]');
  if (box && route.tab === 'arch') { const id = box.dataset.pkPart; PK.from = 'map'; location.hash = pkHref(route.id, 'arch', route.sel === id ? '' : id); return; }
  if (q('[data-pk-fold]')) { if (!e.button && !e.metaKey && !e.ctrlKey && !e.shiftKey && !e.altKey) PK.from = 'page'; return; }   // (a row opened or shut where it stands: its address does the rest)
  if (q('[data-pk-replay]')) { const m = pkM(route.id); if (m) { PK.play++; pkHops(m, pkPicked(m).flow, true); } return; }
  const only = q('[data-pk-only]');
  if (only) { PK.only = only.dataset.pkOnly; PK.tw = ''; render(); return; }
  const t = q('[data-pk-t]');
  if (t && route.tab === 'trace') { const id = t.dataset.pkT.slice(2); location.hash = pkHref(route.id, 'trace', route.sel === id ? '' : id); return; }
  const stage = q('[data-pk-stage]');
  if (stage) { pkAct({ do: 'life', id: route.id, stage: stage.dataset.pkStage, outcome: '', note: '' }); return; }
  const ret = q('[data-pk-retire]');
  if (ret) { PK.retire = ret.dataset.pkRetire === 'open' ? route.id : ''; render(); return; }
  const form = q('[data-pk-form]');
  if (form) { PK.form = form.dataset.pkForm; render(); return; }
  const mode = q('[data-pk-mode]');
  if (mode) { pkAct({ do: 'auto', mode: mode.dataset.pkMode, id: route.id }); return; }
  const hold = q('[data-pk-hold]');
  if (hold) { pkAct({ do: 'hold', id: route.id, on: hold.dataset.pkHold === '1' }); return; }
  if (q('[data-pk-update]')) { PK.busy = 'update'; render(); pkAct({ do: 'update', id: route.id }).then(() => { PK.busy = ''; render(); }); return; }
  if (q('[data-pk-reread]')) { pkReread(); return; }
});
// (a line of the package taken along: on any of the pages a package shows on, the matter's own among them)
document.addEventListener('click', e => {
  const cp = e.target.closest && e.target.closest('[data-pk-copy]');
  if (!cp) return;
  e.preventDefault();
  toClipboard(cp.dataset.pkCopy).then(ok => toast(ok ? tt('已复制', 'Copied') : tt('浏览器没让网页复制：请手动选中它', 'The browser did not let the page copy it: select it by hand'), !!ok));
});
document.addEventListener('input', e => {
  if (route.name !== 'pack' || route.tab !== 'api' || e.target.id !== 'pkQ') return;
  PK.q = e.target.value;
  const c = pkState(route.id), m = pkM(route.id);
  if (c.v && m) pkApiAfter(c.v, m);
});
// (the parts the updating could not be sure of: the words asking a session of the project to read them again are
// put on the desk's line, which speaks to this matter while its package is shown; the person sends them)
function pkReread() {
  const c = pkState(route.id), m = pkM(route.id);
  if (!c.v || !m) return;
  const ps = Object.keys(c.v.unsure || {}).filter(id => m.by.get(id) && /^[a-z0-9][a-z0-9._-]{0,47}$/.test(id));
  if (!ps.length) return;
  dkPutFor(route.id, tt(`读一遍代码，把这个项目档案里这几个模块重写对（模块 id）：${ps.join('、')}。格式见 amail pack format；改完用 amail pack 交上来，rev 写你核对到的提交。`, `Read the code and put these parts of the project's package right (by id): ${ps.join(', ')}. The format is in amail pack format; hand it in with amail pack, with rev at the commit you checked against.`));
}
document.addEventListener('submit', e => {
  if (!e.target.matches || !e.target.matches('[data-pk-retire-form]')) return;
  e.preventDefault();
  const f = new FormData(e.target);
  pkAct({ do: 'life', id: route.id, stage: 'retired', outcome: f.get('outcome') || '', note: String(f.get('note') || '').trim() }).then(j => { if (j && j.ok) { PK.retire = ''; render(); } });
});
async function pkAct(body) {
  const c = body.id ? pkState(body.id) : null, turn = () => { if (c) c.gen = (c.gen || 0) + 1; };
  // (one of a kind at a time for a project: a second press while the first is on its way does nothing. A press that
  // got no answer at all stands in the way for twenty seconds, no longer)
  const going = PK.going || (PK.going = new Map()), key = `${body.do}|${body.id || ''}`, t = going.get(key);
  if (t && Date.now() - t < 20000) return { ok: false };
  // (`mine`: this press. One that ends late does not free the control for a press made after it)
  const mine = Date.now(), free = () => { if (going.get(key) === mine) going.delete(key); };
  going.set(key, mine);
  let j;
  turn();
  try { j = await pkSend(body); } catch (e) {
    free(); turn();
    toast(tt(`没连上 sturnus 服务：${e.message}`, `Could not reach the sturnus service: ${e.message}`), false);
    // (whether the deck took it is not known: the page asks how things stand)
    if (body.id) pkLoad(body.id, true);
    return { ok: false };
  }
  free(); turn();
  if (j && j.msg) toast(j.msg, j.ok);
  // (what the deck acknowledged is shown at once; everything else comes with the next answer. Of a project just
  // held nothing read before is shown: not its branches and worktrees, not how far its package is behind, and not
  // that a step is under way, which the next answer says if a request is out)
  if (j && j.ok && c && c.v) {
    if (body.do === 'hold') {
      c.v.held = !!j.held;
      if (c.v.held) { c.v.facts = null; c.v.behind = null; if (c.v.auto) c.v.auto.state = 'held'; }
    }
    if (body.do === 'auto' && j.mode && c.v.auto) c.v.auto.mode = j.mode;
  }
  if (j && j.ok && body.do === 'hold') pkListHush(body.id, false);
  if (PK.onAct) PK.onAct(body, j);
  PK.listAt = 0;
  if (dkOn()) render();
  await pkLoad(body.id, true);
  return j;
}
// (a part pointed at lights what it is tied to, while nothing is picked; a step pointed at shows where it happens.
// Reached with the keyboard, it does the same: the lines are drawn for no one otherwise)
function pkPointArch(e) {
  if (route.name !== 'pack' || route.tab !== 'arch' || !e.target.closest) return;
  const box = e.target.closest('.pk-box'), step = e.target.closest('[data-pk-step]'), map = $('#pkMap');
  if (!map) return;
  const id = box ? box.dataset.pkPart : '';
  if (id !== PK.hover) { PK.hover = id; const m = pkM(route.id); if (m) pkMark(m, pkPicked(m)); }
  const at = step ? step.dataset.at : '';
  for (const b of map.querySelectorAll('.pk-box')) b.classList.toggle('is-at', !!at && b.dataset.pkPart === at);
  for (const p of map.querySelectorAll('.pk-hops path')) p.classList.toggle('is-at', !!step && (p.dataset.hop === step.dataset.pkStep || Number(p.dataset.hop) + 1 === Number(step.dataset.pkStep)));
}
function pkPointTrace(e) {
  if (route.name !== 'pack' || route.tab !== 'trace' || !e.target.closest) return;
  const t = e.target.closest('[data-pk-t]'), k = t ? t.dataset.pkT : '';
  if (k === (PK.thover || '')) return;
  PK.thover = k;
  const c = pkState(route.id), m = pkM(route.id);
  if (c.v && m) pkTraceAfter(c.v, m);
}
for (const on of ['pointerover', 'focusin']) { document.addEventListener(on, pkPointArch); document.addEventListener(on, pkPointTrace); }

// ---------- on the desk: a project's package as a card, pulled out of the matter's card ----------
// One line on each thing, each leading into the page: how it stands and its version, what it is, its layers with their
// parts (a part opens the map with it picked), where it is deployed.
DKC.pack = function (id) {
  const c = dkMatter(id), st = pkState(id), v = st.v, d = v && v.pack, life = (v && v.life) || {};
  return { title: `${(d && d.about.title) || (c ? c.title : tt('一件事', 'A matter'))} · ${tt('档案', 'Package')}`, dot: v ? (PK_STAGE[life.stage] || PK_STAGE.building)[2] : '', href: pkHref(id), load: () => pkLoad(id),
    sig: () => pkSig(id).concat(LANG),
    html: () => {
      if (!v) return `<div class="dk-wait">${st.none ? tt('没有这件事了。', 'This matter is gone.') : tt('读取中……', 'Loading…')}</div>`;
      if (!d) return `<div class="pk-card"><p class="intro">${tt('这个项目还没有档案。', 'This project has no package yet.')}</p><div class="dk-acts"><a class="dk-btn" href="${pkHref(id)}" data-dk-full>${tt('怎么让 agent 写一份', 'How an agent writes one')}</a></div></div>`;
      const m = pkM(id), f = v.facts || {}, [szh, sen, sst] = PK_STAGE[life.stage] || PK_STAGE.building, mods = m.bands.filter(b => /^l\d|^loose/.test(b.k));
      const n = mods.reduce((a, b) => a + b.parts.length, 0), feats = d.features || [], iss = pkOpenIssues(d).length, lag = pkLag(v);
      return `<div class="pk-card"><div class="l1">${dkChip(sst, tt(szh, sen))}${f.version ? `<b class="pk-mono">${esc(f.version.text)}</b>` : ''}<span>${tt(`${n} 个模块，${feats.length} 项功能里 ${pkCount(feats, 'done')} 项做好了`, `${n} parts, ${pkCount(feats, 'done')} of ${feats.length} features done`)}${iss ? tt(`，${iss} 个问题开着`, `, ${iss} open issues`) : ''}</span>${lag ? `<a class="lag" href="${pkHref(id, 'life', '~keep')}" data-dk-full>${lag}</a>` : ''}</div>
        <p class="intro">${esc(d.about.intro || '')}</p>
        <div class="pk-toc">${mods.map(b => `<div class="r"><span class="k">${esc(b.title)}</span><div class="c">${b.parts.map(p => `<a href="${pkHref(id, 'arch', p.id)}" data-dk-full title="${esc(p.does || '')}">${esc(p.title)}</a>`).join('')}</div></div>`).join('')}</div>
        ${(d.deploys || []).length ? `<ul class="deps">${d.deploys.map(x => `<li>${pkWeb(x.url) ? `<a href="${esc(x.url)}" target="_blank" rel="noopener" title="${tt('打开', 'Open')} ${esc(x.url)}"><b>${esc(x.title)}</b></a>` : `<b>${esc(x.title)}</b>`}<span>${esc(x.version || x.where || '')}</span></li>`).join('')}</ul>` : ''}
        <div class="dk-acts"><a class="dk-btn key" href="${pkHref(id, 'arch')}" data-dk-full>${tt('架构图', 'The map')}</a><a class="dk-btn" href="${pkHref(id, 'api')}" data-dk-full>${tt('接口', 'Interfaces')}</a><a class="dk-btn" href="${pkHref(id, 'run')}" data-dk-full>${tt('运行与部署', 'Running it')}</a><a class="dk-btn" href="${pkHref(id, 'life')}" data-dk-full>${tt('生命周期', 'Life')}</a></div></div>`;
    } };
};

// ---------- on the matter's own page and on its card: its package in a few lines ----------
// A package is a piece of its matter: the matter's page says what the project is, where it is deployed (and opens
// it), what is known to be wrong and whether the package is current, each line leading into the package's page; the
// matter's card on the desk says the same in one line.
function pkSig(id) { pkLoad(id); const st = pkState(id), v = st.v; return [v ? [pkRev(v), v.life, v.facts && v.facts.version, !!v.pack] : 0, st.none]; }
function pkBrief(id, repo) {
  const v = pkState(id).v, to = (tab, sel) => pkHref(id, tab, sel);
  pkLoad(id);
  if (!v) return '';
  const d = v.pack;
  if (!d) return repo ? `<section class="pk-brief none"><h3><a href="${to()}">${tt('档案', 'Package')}</a></h3><p>${tt('这个项目还没有档案。', 'This project has no package yet.')} <a href="${to()}">${tt('怎么让 agent 写一份', 'How an agent writes one')}</a></p></section>` : '';
  const m = pkM(id), life = v.life || {}, f = v.facts || {}, [szh, sen, sst] = PK_STAGE[life.stage] || PK_STAGE.building, mods = m.bands.filter(b => /^l\d|^loose/.test(b.k));
  const n = mods.reduce((a, b) => a + b.parts.length, 0), gives = (d.parts || []).reduce((a, p) => a + (p.gives || []).length, 0), iss = pkOpenIssues(d), lag = pkLag(v), deps = d.deploys || [], web = deps.filter(x => pkWeb(x.url));
  const row = (href, k, val, cls = '') => `<a href="${href}"${cls ? ` class="${cls}"` : ''}><span>${k}</span><b>${val}</b></a>`;
  return `<section class="pk-brief"><h3><a href="${to()}">${tt('档案', 'Package')}</a>${dkChip(sst, tt(szh, sen))}${f.version ? `<i class="pk-mono">${esc(f.version.text)}</i>` : ''}</h3>
    <p class="intro">${esc(d.about.intro || '')}</p>
    <div class="rows">${row(to('arch'), tt('架构', 'Architecture'), tt(`${n} 个模块，分 ${m.layers.length} 层`, `${n} parts in ${m.layers.length} layers`))}${row(to('api'), tt('接口', 'Interfaces'), tt(`${gives} 个`, `${gives}`))}${row(to('run'), tt('部署在', 'Deployed'), deps.length ? esc([...new Set(deps.map(x => x.host || x.title))].join(tt('、', ', '))) : tt('还没有', 'nowhere yet'))}${row(to('life', '~issues'), tt('问题', 'Issues'), (d.issues || []).length ? tt(`${iss.length} 个开着`, `${iss.length} open`) : tt('还没有记', 'none on record'), iss.length ? 'warn' : '')}${row(to('life', '~keep'), tt('和代码比', 'Against the code'), lag || (v.behind && v.behind.known ? tt('跟上了', 'current') : tt('说不出', 'cannot be told')), lag ? 'warn' : '')}</div>
    ${web.length ? `<div class="opens">${web.slice(0, 3).map(x => `<a class="dk-btn" href="${esc(x.url)}" target="_blank" rel="noopener" title="${esc(x.url)}">${tt('打开', 'Open')}：${esc(x.title)}</a>`).join('')}</div>` : ''}</section>`;
}
const pkListRow = id => ((PK.list || {}).rows || []).find(x => x.id === id);
function pkLineSig(id) { pkLoadList(); const r = pkListRow(id); return r ? [r.has, r.life, r.version, (r.deploys || []).length, r.issues, r.behind] : 0; }
function pkLine(c) {
  pkLoadList();
  const r = pkListRow(c.id);
  if (!r || !r.has) return '';
  const [zh, en, st] = PK_STAGE[(r.life || {}).stage] || PK_STAGE.building, deps = (r.deploys || []).length;
  return `<a class="pk-line" href="${pkHref(c.id)}">${dkDot(st)}<span>${tt('档案', 'Package')} · ${tt(zh, en)}${r.version ? ` · ${esc(r.version)}` : ''}${deps ? ` · ${tt(`部署 ${deps} 处`, `${deps} deployments`)}` : ''}${r.issues && r.issues[0] ? ` · ${tt(`${r.issues[0]} 个问题开着`, `${r.issues[0]} open issues`)}` : ''}${r.behind ? ` · ${tt(`落后 ${r.behind} 次提交`, `${r.behind} commits behind`)}` : ''}</span></a>`;
}
Object.assign(DKX, { line: pkLine, lineSig: pkLineSig, brief: pkBrief, briefSig: pkSig });

// ---------- in the frame ----------
window.build = function () {
  PK2.build();
  if (route.name === 'pack') pkBuild();
};
window.render = function () {
  PK2.render();
  if (S && route.name === 'pack') pkDraw();
};
// (the bar's words for where this is: the project's own name, as its package or the matter has it)
function pkCrumb() {
  const v = pkState(route.id).v, c = dkMatter(route.id);
  return `${(v && ((v.pack && v.pack.about.title) || v.matter.title)) || (c && c.title) || tt('一件事', 'A matter')} · ${tt('档案', 'The package')}`;
}
// (opened at one of these pages: the scripts before this one read the address as they know it, so it is read again)
if (/^#\/m\/[^/]+\/pack(\/|$)/.test(location.hash)) { for (const k in sig) delete sig[k]; route = parseRoute(); build(); render(); }
