// Sturnus: where one is. A workspace holds projects, a project holds sessions (docs/design/briefs/74-space-project-session.md),
// and the pages of all three have one head: a line that says where one is (`plWay`), whose last part is the page's own
// name. Each part before it leads to its page; the mark after a part lists what stands beside it. So one gets up, down
// and sideways in one step, from any of them.
//
// Also here: the projects of a workspace (`plProjs`), and a workspace's page, which is made of them. A project's own
// pages are in project.js, a session's in kept.js.
//
// Loaded before kept.js, which draws a session's head with it: what it needs of the scripts after it is looked up when
// it is used.
'use strict';

// (`way`: the part whose list is open: 'space', 'project', 'session', or none; `q`: what is typed in it to find one by;
// `open`: the projects whose sessions are brought out on a workspace's page; `still`: the workspaces whose resting
// projects are; `noted`: those where what the agents noted is)
const PL = { way: '', q: '', open: new Set(store.get('deck.plOpen', [])), still: new Set(), noted: new Set(), found: new Map() };
const PL_ALL = 9;  // (more than so many in a list, and there is a field to find one by its name)
const PLI = {
  sib: '<svg viewBox="0 0 20 20"><path d="m6.8 8.200 3.200-3.200 3.200 3.200M6.800 11.800l3.200 3.200 3.200-3.200"/></svg>',
  sep: '<svg class="kw-s" viewBox="0 0 10 20" aria-hidden="true"><path d="M7.500 3.500l-5 13"/></svg>',
};

// ---------- projects ----------
// A project is known by its matter (`m-…`), which the record made when a session first worked on it: a repository, or a
// folder of a workspace that is none. One no session has worked on has none yet: it is known by its key (`p-…`, `d-…`),
// and its page says what there is of it. What counts as a project, and which one a session works on, is the record's to say.
const plHref = x => (x.id ? `#/m/${encodeURIComponent(x.id)}` : `#/p/${encodeURIComponent(x.key)}`);
// (one made one with another is the other's: it stands after it, so that the project is seen by its own)
const plRepos = () => Object.values((S || {}).projects || {}).sort((a, b) => !!a.merged - !!b.merged);
// (which project the one of this ID is now, by what comes with every state: itself, or the one it was made one with; ''
// when none of the folders there are says, as of one that has none)
const plIs = id => { const all = plRepos(); return all.some(p => p.matter === id) ? id : (all.find(p => p.merged === id) || {}).matter || ''; };
// (what goes by ID now, a project's or a repository's: the project it was made one with, or the one a session has made of
// it since. PL.found: one that has no folder, and the one it was found to be by its own answer, which alone can say so)
const plId = id => (S && (plIs(id) || (projNoted(id) || {}).matter || PL.found.get(id))) || id;
// (the key of words begun, by the names things have now: app.js's WORDS)
function plKeyNow(key) {
  const of = key.slice(2);
  if (key[0] === 's') { const s = S.sessions.find(x => x.id === of); return s && s.kept ? `s:${s.kept}` : key; }
  if (key[0] === 'l') { const [own, to] = of.split('>'), a = plId(own), b = to && (to === '-' ? to : plId(to)); return `l:${a}${b && b !== a ? `>${b}` : ''}`; }
  if (key[0] === 'k' || key[0] === 'x') { const n = of.indexOf('|'), id = n < 0 ? of : of.slice(0, n); return `${key[0]}:${plId(id)}${of.slice(id.length)}`; }
  return key;
}
// Its pages, by the names they have wherever they are listed: the ones its head shows, and those behind its ···
const PJ_TABS = [['', '概览', 'Overview'], ['sessions', '会话', 'Sessions'], ['tasks', '任务', 'Tasks'], ['files', '文件', 'Files'], ['said', '记录', 'Record'], ['pack', '档案', 'Package']];
const PJ_MORE = [['talk', '讨论', 'Discussion'], ['material', '资料', 'Material'], ['product', '产品', 'Product'], ['team', '派一队', 'A team'], ['sync', '对齐', 'Align'], ['rules', 'agent 的规则', 'Rules for agents']];
const PJ_REPO = ['material', 'team'];  // (those that only a repository has)
const pjWay = (id, x) => (x === 'sync' ? `#/sync/${encodeURIComponent(id)}` : x === 'rules' ? `#/rules/p/${encodeURIComponent(id)}` : `#/m/${encodeURIComponent(id)}${x ? '/' + x : ''}`);
// (the project a session works on, as the line of where one is has it)
const plOfKept = k => (k.matter ? { id: k.matter.id, key: '', title: k.matter.title } : null);
// (how several sessions stand, taken together: one waits for the person, one works, one has replied and is not read)
function plSt(rows) {
  const st = rows.map(k => kStand(k)[0]);
  return st.some(x => KNEED.includes(x)) ? 'waiting' : st.includes('working') ? 'working' : rows.some(k => k.unseen) ? 'new' : rows.some(k => k.live) ? 'idle' : 'stopped';
}
const PL_ST = { waiting: ['等你回答', 'Waiting for you'], working: ['在做', 'At work'], new: ['有新回复', 'Replied'], idle: ['空闲', 'Idle'], stopped: ['停着', 'At rest'] };
const plDot = st => `<i class="pl-dot ${st}" aria-hidden="true"></i>`;
// (the projects of the workspace SP: those its sessions work on, then those in its folders: a repository none has worked on
// too, but not every folder there is. ROWS: its sessions in this workspace, in the order the list beside the page has them)
function plProjs(sp) {
  const out = new Map(), at = (id, key) => { const k = id || key; if (!out.has(k)) out.set(k, { id, key, title: '', p: null, rows: [] }); return out.get(k); };
  for (const k of S.kept || []) if (k.matter && !k.archived && k.space === sp.id) { const x = at(k.matter.id, ''); x.title = k.matter.title; x.rows.push(k); }
  for (const p of plRepos()) {
    const m = p.matter || '';
    if (!out.has(m) && !((m || p.git) && (p.workspace === sp.id || kInside(sp, p.path)))) continue;
    const x = at(m, p.key);
    if (!x.p) Object.assign(x, { p, key: p.key, title: x.title || p.title || p.name });
  }
  const by = kSorter(), all = [...out.values()];
  for (const x of all) x.rows.sort(by);
  return all.sort((a, b) => (b.rows.length > 0) - (a.rows.length > 0) || (a.rows.length ? by(a.rows[0], b.rows[0]) : 0) || a.title.localeCompare(b.title));
}
// (every project there is, those with sessions first: for a name to be found among them)
function plAll() {
  const out = new Map(), n = new Map();
  for (const p of plRepos()) if (!out.has(p.matter)) out.set(p.matter || p.key, { id: p.matter || '', key: p.key, title: p.title || p.name, path: p.path });
  for (const k of S.kept || []) {
    if (!k.matter || k.archived) continue;
    const { id, title } = k.matter;
    n.set(id, (n.get(id) || 0) + 1);
    out.set(id, { key: '', path: '', ...out.get(id), id, title });
  }
  return [...out.values()].map(x => ({ ...x, n: n.get(x.id || x.key) || 0 })).sort((a, b) => (b.n > 0) - (a.n > 0) || a.title.localeCompare(b.title));
}
// (one project, by the id in its page's address. A folder the record counts as none, as one called `tmp` is, has a page
// as well: ROWS are then the sessions that stand in it. PS: its repositories, its own first: others made one with it follow)
function plProj(id) {
  const ps = plRepos().filter(x => x.matter === id || x.key === id), p = ps[0] || null, mid = (p && p.matter) || (/^m-/.test(id) ? id : '');
  const rows = (S.kept || []).filter(k => !k.archived && (mid ? k.matter && k.matter.id === mid : p && !p.git && !k.matter && `${k.folder}/`.startsWith(p.path + '/'))).sort(kSorter());
  return { id: mid, key: p ? p.key : '', p, ps, rows, title: mid && rows.length ? rows[0].matter.title : p ? p.title || p.name : '' };
}
// (the keys of the repositories whose page is up, by whichever address: what a plugin adds to a project's page goes by them)
const plKeys = () => (route.name === 'project' ? [route.key] : pjOn() ? plProj(route.id).ps.map(p => p.key) : []);
// (what goes on in a project now, in one line: what a session of it asks the person, what one is at, or what the last
// one said it did)
function plNow(rows) {
  const s = k => kLive(k), ask = rows.find(k => KNEED.includes(kStand(k)[0]));
  if (ask) return ['waiting', needOf(s(ask)) || (s(ask) || {}).summary || kStand(ask)[1], ask];
  const last = l => l.slice().sort((a, b) => kAt(b) - kAt(a))[0], on = last(rows.filter(k => kStand(k)[0] === 'working')), k = on || last(rows);
  return k ? [on ? 'working' : '', (s(k) || {}).summary || k.note || kTitle(k), k] : ['', '', null];
}

// ---------- the line of where one is ----------
// W: { at: 'space' | 'project' | 'session', space, proj: { id, key, title }, kept }, of which `at` is the page's own.
// OWN: how the page's own name is drawn. MENU: the open list, as `plMenu` wrote it
function plWay(w, own, menu) {
  const part = (key, name, href, lead, say, none) => {
    const mine = key === w.at, open = PL.way === key;
    return `<span class="kw-p ${key}${mine ? ' on' : ''}">${mine ? own : none ? `<span class="kw-a none">${esc(name)}</span>` : `<a class="kw-a" href="${href}" title="${esc(name)}">${lead}<span>${esc(name)}</span></a>`}<button type="button" class="kw-v" data-plway="${key}" aria-haspopup="menu" aria-expanded="${open}" title="${esc(say)}" aria-label="${esc(say)}">${PLI.sib}</button>${open ? menu : ''}</span>`;
  };
  const sp = w.space, p = w.proj;
  return `<nav class="kw" aria-label="${tt('现在在哪里', 'Where this is')}">${part('space', sp ? sp.name : tt('未归入工作区', 'In no workspace'), sp ? `#/w/${encodeURIComponent(sp.id)}` : '#/all', sp ? `<i class="ks-tile" aria-hidden="true">${esc([...sp.name][0] || '?').toUpperCase()}</i>` : '', tt('换到别的工作区', 'Another workspace'))}${w.at === 'space' ? '' : PLI.sep
    + part('project', p ? p.title : tt('未归到项目', 'No project'), p ? plHref(p) : '', '', w.at === 'session' ? tt('这个项目的各页、同一工作区的其他项目，和这条会话算哪个项目的', 'This project’s pages, the others of this workspace, and which one this session belongs to') : tt('换到这个工作区的别的项目', 'Another project of this workspace'), !p)}${w.at !== 'session' ? '' : PLI.sep
    + part('session', '', '', '', p ? tt('这个项目的其他会话', 'The other sessions of this project') : tt('这个工作区里其他没归项目的会话', 'The other sessions of this workspace that are on no project'))}</nav>`;
}
// (a list of the line: its rows, found by what is typed once there are many)
const plRow = (href, on, lead, name, more, cls = '') => `<a role="menuitem" class="kw-r${on ? ' on' : ''} ${cls}" href="${href}"${on ? ' aria-current="page"' : ''} title="${esc(name)}">${lead}<span class="nm">${esc(name)}</span>${more}</a>`;
const plHit = name => !PL.q || String(name).toLowerCase().includes(PL.q.toLowerCase());
function plRowsSpace(w) {
  const kept = (S.kept || []).filter(k => !k.archived), by = kSorter();
  return (S.spaces || []).filter(x => !x.archived || (w.space && x.id === w.space.id)).map(x => ({ x, rows: kept.filter(k => k.space === x.id).sort(by) }))
    .sort((a, b) => (b.rows.length > 0) - (a.rows.length > 0) || (a.rows.length ? Math.min(1, kBand(a.rows[0])) - Math.min(1, kBand(b.rows[0])) : 0) || a.x.name.localeCompare(b.x.name)).filter(o => plHit(o.x.name))
    .map(({ x, rows }) => { const st = plSt(rows), need = rows.filter(k => KNEED.includes(kStand(k)[0])).length; return plRow(`#/w/${encodeURIComponent(x.id)}${w.at === 'space' && route.tab !== 'projects' ? '/' + route.tab : ''}`, !!w.space && x.id === w.space.id, `<i class="ks-tile" aria-hidden="true">${esc([...x.name][0] || '?').toUpperCase()}</i>`, x.name, `<small class="${st}">${need ? tt(`${need} 条等你`, `${need} for you`) : st === 'working' ? tt('在做', 'at work') : rows.length || ''}</small>`); });
}
function plRowsProject(w) {
  if (!w.space) return [];
  const at = w.at === 'project' && pjOn() ? pjTab() : '', same = PJ_TABS.some(([x]) => x === at) ? at : '';
  return plProjs(w.space).filter(x => plHit(x.title)).map(x => { const st = plSt(x.rows); return plRow(x.id ? pjWay(x.id, same) : plHref(x), !!w.proj && (x.id || x.key) === (w.proj.id || w.proj.key), plDot(x.rows.length ? st : 'none'), x.title, `<small class="${st}">${['waiting', 'working', 'new'].includes(st) ? tt(...PL_ST[st]) : x.rows.length ? tt(`${x.rows.length} 条会话`, `${x.rows.length} session${x.rows.length > 1 ? 's' : ''}`) : ''}</small>`, x.rows.length ? '' : 'dim'); });
}
function plRowsSession(w) {
  const k0 = w.kept, on = k => (k.matter || {}).id, rows = (S.kept || []).filter(k => (!k.archived || k.id === k0.id) && on(k) === on(k0) && (on(k) || k.space === k0.space)).sort(kSorter());
  return rows.filter(k => plHit(kTitle(k))).map(k => { const [st] = kStand(k), s = kLive(k); return plRow(kHref(k), k.id === k0.id, mark(k.kind, st, 'xs'), kTitle(k), `<small class="${st}">${KNEED.includes(st) ? tt('等你', 'You') : st === 'working' ? tt('工作中', 'Working') : ago(s ? s.at || s.since : k.at)}</small>`, k.unseen && k.id !== k0.id ? 'new' : ''); });
}
const PL_ROWS = { space: plRowsSpace, project: plRowsProject, session: plRowsSession };
// (the project's pages, brought out over the list of the others: from a session each is one step away)
const plWays = p => (p.id ? `<div class="kw-ways">${PJ_TABS.slice(1).map(([x, zh, en]) => `<a role="menuitem" href="${pjWay(p.id, x)}">${tt(zh, en)}</a>`).join('')}</div>` : '');
function plMenu(w) {
  const key = PL.way;
  if (!key) return '';
  if (key === 'project' && w.at === 'session' && KV.place) return kPlaceMenu(w.kept);
  const q = PL.q;
  PL.q = '';
  const all = PL_ROWS[key](w).length;
  PL.q = q;
  const rows = PL_ROWS[key](w), p = w.proj, sp = w.space;
  const head = { space: tt('工作区', 'Workspaces'), project: sp ? tt(`${sp.name} 里的项目`, `Projects of ${sp.name}`) : tt('项目', 'Projects'), session: p ? tt(`${p.title} 的会话`, `Sessions of ${p.title}`) : tt('没归到项目的会话', 'Sessions on no project') }[key];
  const none = { space: tt('还没有工作区。', 'No workspaces yet.'), project: w.at === 'project' ? tt('这个项目不在哪个工作区里，没有同一处的项目可列。', 'This project is in no workspace, so there are none beside it to list.') : tt('这条会话不在哪个工作区里，没有同一处的项目可列。', 'This session is in no workspace, so there are none beside it to list.'), session: '' }[key];
  const foot = key === 'space' ? `<a role="menuitem" class="kw-f" href="#/w/%2B">${I.plus}${tt('新建工作区', 'New workspace')}</a>`
    : key === 'session' ? (p ? `<a role="menuitem" class="kw-f" href="${kNewHref(p.id)}" data-kfrom="${esc(w.kept.id)}">${I.plus}${tt('在这个项目上开新会话', 'A new session on this project')}</a><a role="menuitem" class="kw-f" href="${plHref(p)}/sessions">${KI.shut}${tt('全部会话，归档的也在', 'All of them, the archived too')}</a>` : '')
      : (w.at === 'session' && !w.kept.archived ? `<button type="button" role="menuitem" class="kw-f" data-kplace>${KI.pen}${p ? tt('这条会话算别的项目的……', 'This session belongs to another project…') : tt('给这条会话选一个项目……', 'Pick a project for this session…')}</button>` : '');
  return `<div class="ks-menu kw-menu" role="menu" aria-label="${esc(head)}">${key === 'project' && p && p.id && w.at !== 'project' ? `<div class="ks-mh">${esc(tt(`打开 ${p.title} 的`, `Open in ${p.title}`))}</div>${plWays(p)}` : ''}
    <div class="ks-mh">${esc(head)}</div>${all > PL_ALL ? `<input type="search" class="kw-q" id="kwQ" value="${esc(q)}" placeholder="${tt('按名字找', 'Find by name')}" aria-label="${tt('按名字找', 'Find by name')}" autocomplete="off" spellcheck="false">` : ''}
    <div class="kw-l" id="kwL">${rows.join('') || `<p class="hint">${all ? tt('没有这个名字的。', 'None by that name.') : none}</p>`}</div>${foot ? `<hr>${foot}` : ''}</div>`;
}
// (what the line is of, on the page that is up: a page says it, and what is typed in the list is answered at once)
PL.w = null;
function plLine(w, own) { PL.w = w; return plWay(w, own, plMenu(w)); }
// (the pages of one project, in its own frame; once project.js, which draws it, is there)
const PJ_PAGES = ['matter', 'files', 'pack', 'product', 'team', 'sync'];
const pjOn = () => !!PL.pages && !!route.id && PJ_PAGES.includes(route.name);
// (a phone has the same three heads, as its session's page always had one: the way up, the name with a grey line, and the
// pages in a strip that slides. WAYS: [address, name] of what this is in, the nearest last)
const plUp = ways => ways.map(([href, name], i) => `${i ? PLI.sep : ''}<a class="ph-back" href="${href}">${i ? '' : I.back}<span>${esc(name)}</span></a>`).join('');
const plHeadPhone = (ways, acts, lead, own, sub, tabs, at) => `<div class="ph-hrow">${plUp(ways)}<span class="sp"></span>${acts}</div><div class="ph-id">${lead}<div class="ph-t">${own}<span>${sub}</span></div></div>
  <nav class="ph-tabs">${tabs.map(([x, href, l, n]) => `<a href="${href}" class="${x === at ? 'on' : ''}"${x === at ? ' aria-current="page"' : ''}>${l}${n ? `<em>${big(n)}</em>` : ''}</a>`).join('')}</nav>`;
// (a session's ways up: its workspace, and its project)
function plUpOf(k) {
  const sp = kSpace(k.space), p = plOfKept(k);
  if (sp) PL.space = sp.id;  // (its project, opened from here, is looked at from this workspace)
  return [sp ? [`#/w/${encodeURIComponent(sp.id)}`, sp.name] : ['#/', tt('总览', 'Overview')], ...(p ? [[plHref(p), p.title]] : [])];
}
// (a head is written anew as things change. A strip of pages slides, on a phone and in a narrow window: it stays where it was
// slid to; the page that was just opened is brought into sight. A list that is open stays where it was, and so does what
// the keys are on: in the same part of the head, for a page's tab and a word of the grey line may lead to the same place)
function plStrip(el, write) {
  const page = x => (x ? x.getAttribute('href') || x.dataset.tabGo || '' : '');
  const row = x => x.getAttribute('href') || x.getAttributeNames().filter(n => n.startsWith('data-')).map(n => `${n}=${x.getAttribute(n)}`).join() || x.textContent, part = x => ['[role="menu"]', '.ktabs, .ph-tabs', '.sub, .ph-id'].findIndex(s => x.closest(s));
  const was = el.querySelector('.ph-tabs, .ktabs'), left = was ? was.scrollLeft : null, old = page(was && was.querySelector('.on'));
  const list = el.querySelector('.kw-l, .kplace-menu'), top = list ? list.scrollTop : 0, a = document.activeElement, key = a && el.contains(a) && /^(A|BUTTON)$/.test(a.tagName) ? row(a) : null, at = key === null ? -1 : part(a);
  write();
  const now = list && el.querySelector('.kw-l, .kplace-menu'), to = key !== null && [...el.querySelectorAll('a, button')].find(x => part(x) === at && row(x) === key);
  if (to) to.focus({ preventScroll: true });
  if (now) now.scrollTop = top;
  const s = el.querySelector('.ph-tabs, .ktabs'), on = s && s.querySelector('.on');
  if (!s) return;
  if (left !== null) s.scrollLeft = left;
  const from = on ? on.offsetLeft - (on.offsetParent === s ? 0 : s.offsetLeft) : 0;
  if (on && page(on) !== old && (from < s.scrollLeft || from + on.offsetWidth > s.scrollLeft + s.clientWidth)) s.scrollLeft = from - (s.clientWidth - on.offsetWidth) / 2;
}
const plBusy = () => !!document.activeElement && document.activeElement.id === 'kwQ';  // (a name is being typed there: the head is not written anew under it)
function plShut(focus) {
  const was = PL.way;
  PL.way = ''; PL.q = ''; KV.place = false;
  if (plBusy()) document.activeElement.blur();
  render();
  const el = focus && was && document.querySelector(`[data-plway="${was}"]`);
  if (el) el.focus();
}
document.addEventListener('click', e => {
  const el = e.target.closest && e.target.closest('[data-plway]');
  if (el) {
    const open = PL.way !== el.dataset.plway;
    PL.way = open ? el.dataset.plway : ''; PL.q = ''; KV.place = false; KV.model = KV.acct = KV.menu = false;
    render();
    // (opened by the keyboard, or with a field to type in: the keys go there. By the pointer, nothing is focused in a short list)
    const q = $('#kwQ'), first = document.querySelector('.kw-menu .on[role="menuitem"]') || document.querySelector('.kw-menu .kw-l [role="menuitem"]');
    if (open && q) q.focus(); else if (!e.detail) { const to = open ? first : document.querySelector(`[data-plway="${el.dataset.plway}"]`); if (to) to.focus(); }
    const on = open && document.querySelector('.kw-l .on');
    if (on) { const l = on.parentElement; l.scrollTop = Math.max(0, on.offsetTop - l.offsetTop - (l.clientHeight - on.offsetHeight) / 2); }
    return;
  }
  // (a press beside the list shuts it; so does one on the page that is open already: no other comes then to be drawn without it)
  const box = PL.way && e.target.closest && e.target.closest('.kw-menu, .kplace-menu'), to = box && e.target.closest('a[href]');
  if (PL.way && (!box || (to && to.getAttribute('href') === location.hash))) plShut();
}, true);
document.addEventListener('input', e => {
  if (e.target.id !== 'kwQ') return;
  PL.q = e.target.value.trim();
  const l = $('#kwL');
  if (l && PL.w) l.innerHTML = PL_ROWS[PL.way](PL.w).join('') || `<p class="hint">${tt('没有这个名字的。', 'None by that name.')}</p>`;
});
document.addEventListener('keydown', e => {
  if (!PL.way) return;
  if (e.key === 'Escape') { e.preventDefault(); e.stopImmediatePropagation(); return plShut(true); }
  const box = document.querySelector('.kw-menu, .kplace-menu'), on = document.activeElement;
  if (!box || !box.contains(on)) return;
  const rows = [...box.querySelectorAll('[role^="menuitem"]')], list = [...box.querySelectorAll('.kw-l [role="menuitem"]')], i = rows.indexOf(on);
  if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
    e.preventDefault(); e.stopImmediatePropagation();
    const down = e.key === 'ArrowDown', to = i < 0 ? (down ? list[0] : rows[rows.length - 1]) : rows[i + (down ? 1 : -1)];
    if (to) to.focus(); else if ($('#kwQ')) $('#kwQ').focus();
  } else if (e.key === 'Enter' && on.id === 'kwQ' && !e.isComposing && e.keyCode !== 229) { e.preventDefault(); e.stopImmediatePropagation(); if (list[0]) list[0].click(); }
}, true);

// ---------- a workspace ----------
// (the head the three kinds of page have: the line of where one is, a grey one under it, and what is done at its right)
const plTabs = (list, at) => `<nav class="seg ktabs">${list.map(([x, href, l, n]) => `<a href="${href}" class="${x === at ? 'on' : ''}"${x === at ? ' aria-current="page"' : ''}>${l}${n ? `<em>${big(n)}</em>` : ''}</a>`).join('')}</nav>`;
// (WAY, as plLine wrote it; SUB: the grey line; ACTS: what is done, after the tabs)
const plHeadWide = (el, way, sub, tabs, at, acts) => plStrip(el, () => { el.innerHTML = `<div class="kh-l">${way}<div class="sub">${sub}</div></div><div class="r">${plTabs(tabs, at)}${acts}</div>`; });
const plNew = to => `<a class="btn primary kh-new" ${to} title="${tt('新会话', 'New session')}" aria-label="${tt('新会话', 'New session')}">${I.plus}<span>${tt('新会话', 'New session')}</span></a>`;
function plBuildSpace() {
  if (phone()) { $('#view').innerHTML = `<div class="ph-sess pl"><div class="ph-head" id="spHead"></div><div class="ph-scroll"><div class="pl-in tab-${esc(route.tab)}" id="spBody"></div></div></div>`; return; }
  $('#view').innerHTML = `<div class="kp pl"><section class="kp-main"><header class="kp-head" id="spHead"></header><div class="kp-scroll"><div class="pl-in tab-${esc(route.tab)}" id="spBody"></div></div></section></div>`;
}
const PL_TABS = [['projects', '项目', 'Projects'], ['tasks', '任务', 'Tasks'], ['boards', '讨论', 'Discussions'], ['folders', '目录', 'Folders']];
function plSpaceHead(sp, unread) {
  if (plBusy() || (document.activeElement && document.activeElement.id === 'spRename')) return;
  const base = `#/w/${encodeURIComponent(sp.id)}`, ps = plProjs(sp).filter(x => x.rows.length).length, mine = (S.kept || []).filter(k => k.space === sp.id && !k.archived), need = mine.filter(k => KNEED.includes(kStand(k)[0])).length, work = mine.filter(k => kStand(k)[0] === 'working').length;
  const ph = phone(), tile = `<i class="ks-tile" aria-hidden="true">${esc([...sp.name][0] || '?').toUpperCase()}</i>`;
  const own = KV.rename === sp.id ? `<input class="field" id="spRename" data-words="n:${esc(sp.id)}" aria-label="${tt('工作区的名字', 'Workspace name')}">` : `${ph ? '' : tile}<h1 data-sprename title="${tt('点一下改名', 'Click to rename')}">${esc(sp.name)}</h1>`;
  const way = ph ? own : plLine({ at: 'space', space: sp }, own), tabs = PL_TABS.map(([x, zh, en]) => [x, x === 'projects' ? base : `${base}/${x}`, tt(zh, en), x === 'boards' ? unread : 0]);
  if (ph) $('#crumbs').innerHTML = `${I.chev}<b>${tt('工作区', 'Workspace')}</b>`;
  draw('sphead', [way, route.tab, sp.places.map(p => p.show), ps, mine.length, need, work, unread, KV.menu, LANG], () => {
    const main = sp.places.find(p => p.main) || sp.places[0], many = `${ps ? tt(`${ps} 个项目，`, `${ps} project${ps > 1 ? 's' : ''}, `) : ''}${tt(`${mine.length} 条会话`, `${mine.length} session${mine.length === 1 ? '' : 's'}`)}`, st = `${need ? `<b class="need">${tt(`${need} 条等你回答`, `${need} waiting for you`)}</b>` : ''}${work ? `<span class="work">${tt(`${work} 条在做`, `${work} at work`)}</span>` : ''}`;
    if (ph) plStrip($('#spHead'), () => { $('#spHead').innerHTML = plHeadPhone([['#/', tt('总览', 'Overview')]], main ? `<button type="button" class="ph-more new" data-newp-ws="${esc(sp.id)}" aria-label="${tt('新会话', 'New session')}">${I.plus}</button>` : '', tile, own, `<span>${many}</span>${st}`, tabs, route.tab); });
    else plHeadWide($('#spHead'), way, `${main ? `<span class="mono" title="${esc(sp.places.map(p => p.show).join('\n'))}">${esc(main.show)}</span>${sp.places.length > 1 ? `<a href="${base}/folders">${tt(`共 ${sp.places.length} 个目录`, `${sp.places.length} folders`)}</a>` : ''}<i>·</i>` : ''}<span>${many}</span>${st}`, tabs, route.tab, `${plNew(`href="${kNewHref(sp.id)}"`)}
        <div class="kmenu"><button class="ks-ib" data-kmenu aria-expanded="${KV.menu}" title="${tt('更多', 'More')}" aria-label="${tt('更多', 'More')}">${KI.dots}</button>${KV.menu ? `<div class="kmenu-list" role="menu"><button role="menuitem" data-sprename>${tt('改名', 'Rename')}</button><a role="menuitem" href="#/rules/w/${encodeURIComponent(sp.id)}">${tt('agent 的规则', 'Rules for agents')}</a><a role="menuitem" href="${base}/folders">${tt('目录，和删除这个工作区', 'Folders, and deleting this workspace')}</a></div>` : ''}</div>`);
    wordsFill($('#spHead'));
    if (KV.renameNew && $('#spRename')) { KV.renameNew = false; $('#spRename').focus(); $('#spRename').select(); }
  });
}
// (git could not say all of the worktree X: whether anything in it is uncommitted, or what of it is not in the main branch.
// One whose folder is not there is no more than a name git has kept)
const plUnread = x => !x.gone && (!!x.unsure || (!x.main && (x.ahead === null || x.ahead === undefined)));
// (what a repository has that is in no other place yet: branches not merged, files not committed, commits not pushed.
// Each in a few words, the ones that would be lost first)
function plCode(p) {
  const f = p && p.git && p.facts;
  if (!f || f.none) return null;  // (not read yet, or it cannot be: nothing is said of it)
  const w = f.works || [];
  const dirty = w.reduce((n, x) => n + (x.dirty || 0), 0), un = w.filter(x => !x.main && x.ahead).length;
  return { main: f.main || '', bits: [dirty ? tt(`${dirty} 个文件没提交`, `${dirty} uncommitted`) : '', un ? tt(`${un} 个分支没合`, `${un} unmerged`) : '', f.ahead ? tt(`${f.ahead} 个提交没推`, `${f.ahead} unpushed`) : '', w.some(plUnread) ? tt('有的没读到', 'some not read') : ''].filter(Boolean) };
}
// (the sessions of a project as their marks, each the way into its own: the first five, and how many more there are)
const plFaces = rows => rows.slice(0, 5).map(k => { const [st, label] = kStand(k), say = `${kTitle(k)} · ${label}`; return `<a class="pl-f${k.unseen ? ' new' : ''}" href="${kHref(k)}" title="${esc(say)}" aria-label="${esc(say)}">${mark(k.kind, st, 'xs')}</a>`; }).join('') + (rows.length > 5 ? `<span class="pl-fn">+${rows.length - 5}</span>` : '');
// (what a session says of itself, in one line: what it asks the person, else what it is at, or was)
function plSays(k) {
  const s = kLive(k);
  return (KNEED.includes(kStand(k)[0]) && needOf(s || {})) || (s && s.summary) || k.note || '';
}
// (a row on a phone, of a project or a session: two lines, and the whole of it is the way in)
const plRowPhone = (href, lead, name, say, at, cls = '') => `<a class="ph-row pl-k ${cls}" href="${href}">${lead}<span class="ph-t"><b>${esc(name)}</b><span>${say}</span></span><time>${at ? ago(at) : ''}</time></a>`;
// (a session under its project: how it stands, what it is at, when it last moved)
function plKept(k) {
  const [st, label] = kStand(k), s = kLive(k), say = plSays(k);
  if (phone()) return plRowPhone(kHref(k), mark(k.kind, st, 'sm'), kTitle(k), `<i class="${st}">${esc(label)}</i>${say ? ' · ' + esc(say) : ''}`, s ? s.at || s.since : k.at, k.unseen ? 'new' : '');
  return `<a class="pl-s${k.unseen ? ' new' : ''}" href="${kHref(k)}">${mark(k.kind, st, 'xs')}<b>${esc(kTitle(k))}</b><span class="say">${esc(say || '')}</span><span class="st ${st}">${esc(label)}</span><time>${ago(s ? s.at || s.since : k.at)}</time></a>`;
}
function plRowHtml(sp, x) {
  const id = x.id || x.key, open = PL.open.has(id), st = plSt(x.rows), [nst, now] = plNow(x.rows), c = plCode(x.p), n = x.id ? TASKX.count(x.id) : 0, href = plHref(x), more = esc(tt(`在 ${x.title} 上开新会话`, `A new session on ${x.title}`)), title = esc(x.title);
  const last = Math.max(0, ...x.rows.map(kAt)) || (x.p || {}).at || 0;
  if (phone()) return plRowPhone(href, plDot(x.rows.length ? st : 'none'), x.title, now ? `${nst === 'waiting' ? `<i class="waiting">${tt('等你', 'You')}</i> · ` : ''}${esc(now)}` : esc(home((x.p || {}).path || '')), last, x.rows.length ? '' : 'dim');
  return `<section class="pl-r${open ? ' open' : ''}${x.rows.length ? '' : ' dim'}"><div class="pl-h"${x.rows.length ? ` data-plopen="${esc(id)}"` : ''}>
      ${x.rows.length ? `<button type="button" class="ks-cv" aria-expanded="${open}" aria-label="${esc(open ? tt(`收起 ${x.title} 的会话`, `Fold the sessions of ${x.title}`) : tt(`展开 ${x.title} 的会话`, `Bring out the sessions of ${x.title}`))}">${chev(open)}</button>` : '<i></i>'}
      <div class="pl-n">${plDot(x.rows.length ? st : 'none')}<div><a href="${href}"><b>${title}</b></a>${now ? `<small class="${nst}">${nst === 'waiting' ? `<b>${tt('等你：', 'For you: ')}</b>` : ''}${esc(now)}</small>` : `<small>${esc(home((x.p || {}).path || ''))}</small>`}</div></div>
      <div class="pl-fs">${plFaces(x.rows)}</div>
      <div class="pl-t">${n ? `<a href="${href}/tasks" title="${tt('你给这个项目记的事', 'What you noted for this project')}">${I.check}${n}</a>` : ''}</div>
      <div class="pl-c">${c ? `${I.branch}<span>${esc(c.main)}</span>${c.bits.map(b => `<em>${b}</em>`).join('')}` : ''}</div>
      <time>${last ? ago(last) : ''}</time>
      <div class="pl-a"><a class="ks-ib" ${x.id ? `href="${kNewHref(x.id)}"${x.rows[0] ? ` data-kfrom="${esc(kNewest(x.rows[0]).id)}"` : ''}` : `href="${kNewHref(x.key)}"`} title="${more}" aria-label="${more}">${I.plus}</a></div></div>
    ${open && x.rows.length ? `<div class="pl-b">${x.rows.map(plKept).join('')}</div>` : ''}</section>`;
}
function plSpaceProjects(sp, body) {
  const all = plProjs(sp), loose = (S.kept || []).filter(k => k.space === sp.id && !k.archived && !k.matter).sort(kSorter());
  // (those with something under way, or that moved these days, are in sight; the others behind one line, unless they are all there is)
  const near = all.filter(x => x.rows.length && !x.rows.every(kOld)), far = all.filter(x => !near.includes(x)), first = near.length ? near : far.slice(0, 8), rest = near.length ? far : far.slice(8), out = PL.still.has(sp.id);
  const row = x => plRowHtml(sp, x), lo = PL.open.has('~' + sp.id);
  if (phone()) {  // (rows to be tapped: a project's page has its sessions)
    const some = lo ? loose : loose.slice(0, 5), more = (attr, on, l) => `<button type="button" class="ph-row more" ${attr} aria-expanded="${on}"><span class="ph-t"><span>${l}</span></span>${chev(on)}</button>`;
    const html = `${first.length ? `<div class="ph-list">${first.map(row).join('')}${rest.length ? more(`data-plstill="${esc(sp.id)}"`, out, tt(`最近没动过的 ${rest.length} 个项目`, `${rest.length} project${rest.length > 1 ? 's' : ''} at rest`)) : ''}${out ? rest.map(row).join('') : ''}</div>` : ''}
      ${loose.length ? `<div class="ph-h"><h2>${tt('没归到项目的会话', 'Sessions on no project')}</h2><span>${loose.length}</span></div><div class="ph-list">${some.map(plKept).join('')}${loose.length > 5 ? more(`data-plopen="~${esc(sp.id)}"`, lo, lo ? tt('收起', 'Fold') : tt(`还有 ${loose.length - 5} 条`, `${loose.length - 5} more`)) : ''}</div>` : ''}
      ${all.length || loose.length ? '' : `<div class="calm">${I.plus}${tt('这个工作区还没有项目，也没有会话。点右上角的加号开一条。', 'No projects and no sessions in this workspace yet. The plus at the top starts one.')}</div>`}`;
    return draw('spbody', ['projects', sp.id, html], () => stayPut($('#spBody'), () => { $('#spBody').innerHTML = html; }));
  }
  const html = `<div class="pl-w"><div class="pl-tb">${all.length || loose.length ? `<div class="pl-hd" aria-hidden="true"><i></i><span>${tt('项目', 'Project')}</span><span>${tt('会话', 'Sessions')}</span><span>${tt('我的任务', 'My tasks')}</span><span>${tt('代码', 'Code')}</span><span>${tt('最近', 'Last')}</span><i></i></div>${first.map(row).join('')}` : `<div class="calm">${I.plus}${tt('这个工作区还没有项目，也没有会话。点右上角「新会话」开一个，或者在它的目录里直接运行 claude / codex。', 'No projects and no sessions in this workspace yet. Start one with New session, or just run claude / codex in one of its folders.')}</div>`}
      ${loose.length ? `<section class="pl-r loose${lo ? ' open' : ''}"><div class="pl-h" data-plopen="~${esc(sp.id)}"><button type="button" class="ks-cv" aria-expanded="${lo}" aria-label="${tt('没归到项目的会话', 'Sessions on no project')}">${chev(lo)}</button><div class="pl-n">${plDot(plSt(loose))}<div><b>${tt('没归到项目的会话', 'Sessions on no project')}</b><small>${esc(plNow(loose)[1])}</small></div></div><div class="pl-fs">${plFaces(loose)}</div><div class="pl-t"></div><div class="pl-c"></div><time>${ago(Math.max(0, ...loose.map(kAt)))}</time><div class="pl-a"></div></div>${lo ? `<div class="pl-b">${loose.map(plKept).join('')}</div>` : ''}</section>` : ''}
      ${rest.length ? `<button type="button" class="ks-more pl-more" data-plstill="${esc(sp.id)}" aria-expanded="${out}">${chev(out)}${tt(`最近没动过的 ${rest.length} 个项目`, `${rest.length} project${rest.length > 1 ? 's' : ''} at rest`)}</button>${out ? rest.map(row).join('') : ''}` : ''}</div></div>`;
  draw('spbody', ['projects', sp.id, html], () => stayPut($('#spBody'), () => { $('#spBody').innerHTML = html; }));
}
// (its tasks: the person's own, under the project each is for; and what the agents noted in its folders, behind one line.
// SCOPE: where one is noted, for when the person's list is switched off)
function plSpaceTasks(sp, tasks, scope) {
  const mine = TASKX.space(sp.id), open = tasks.filter(taskOpen).sort(taskOrder), several = new Set(open.map(taskScopeName)).size > 1, out = !mine || PL.noted.has(sp.id);
  // (the person's list, or the form, is put there once: what is written in it is its own to keep. The other is drawn anew beside it)
  draw('spbody', ['tasks', sp.id, !!mine, scope, LANG], () => { $('#spBody').innerHTML = `<div>${mine || (scope ? taskNewForm(scope) : '')}</div><div id="plNoted"></div>`; delete sig.plnoted; });
  if ($('#plNoted')) draw('plnoted', [sp.id, !!mine, out, open.length, out && [taskSig(open), TASKX.sig()], LANG], () => stayPut($('#plNoted'), () => {
    $('#plNoted').innerHTML = `${mine && open.length ? `<button type="button" class="ks-more pl-more" data-plnoted="${esc(sp.id)}" aria-expanded="${out}">${chev(out)}${tt(`agent 记的，没做完的 ${open.length} 件`, `${open.length} open, noted by agents`)}</button>` : ''}
      ${out && open.length ? `<div class="task-list">${open.map(x => taskRow(x, several)).join('')}</div>` : mine ? '' : `<div class="calm">${I.check}${tt('这个工作区现在没有没做完的任务。', 'No open tasks in this workspace now.')}</div>`}
      ${out ? `<p class="hint"><a class="lnk" href="#/tasks${mine ? '/agents' : ''}">${tt('所有工作区的，和已经结束的', 'Those of every workspace, and the ended ones')}</a></p>` : ''}`;
  }));
}
document.addEventListener('click', e => {
  const q = s => e.target.closest && e.target.closest(s);
  let el;
  if ((el = q('[data-plnoted]'))) { const x = el.dataset.plnoted; if (!PL.noted.delete(x)) PL.noted.add(x); return render(); }
  if ((el = q('[data-plstill]'))) { const x = el.dataset.plstill; if (!PL.still.delete(x)) PL.still.add(x); return render(); }
  // (a line opened by its mark, or anywhere on it that is no way to somewhere)
  if ((el = q('[data-plopen]')) && !q('a, button:not(.ks-cv):not(.ph-row), input')) {
    const x = el.dataset.plopen;
    if (!PL.open.delete(x)) PL.open.add(x);
    store.set('deck.plOpen', [...PL.open].slice(-200));
    render();
    if (!e.detail) { const b = [...document.querySelectorAll('[data-plopen]')].find(y => y.dataset.plopen === x); if (b) (b.querySelector('.ks-cv') || b).focus(); }
  }
});
