// Sturnus: a project's pages (docs/design/briefs/74-space-project-session.md). They stand beside the list of sessions,
// under the same head as a session's and a workspace's (place.js), with the line to say something to the project at the
// bottom. What the pages hold is drawn by the scripts whose matter it is: what was said and settled (desk.js), pages and
// files (files.js), material (material.js), the package (pack.js), the person's tasks (the plugin `todo`). Here are the
// frame, the first page, which gathers what goes on now and what happened lately, and the lists of sessions and tasks.
//
// A phone has all of it in one column, under a head like its session's. Loaded after files.js.
'use strict';

const PJ2 = { parseRoute: window.parseRoute };
// (`all`: the projects all of whose earlier happenings are brought out; `works`: the repositories whose other worktrees
// are; `at`: when the page that is up was opened)
const PJ = { all: new Set(), works: new Set(), at: 0 };
const PJ_SOON = 200;  // (so long, in milliseconds, a page waits for what the record has of its project, to be drawn whole; then without it)

// ---------- addresses ----------
// #/m/ID is the project; #/m/ID/sessions, tasks, said, talk its lists; files, pack, product, team, material are the
// others' (files.js, pack.js, desk.js, material.js). #/p/KEY, by which a repository or a folder was known, leads to its
// project; one that no session has worked on is none yet, and has a page of its own with what there is of it (pjBuildRepo)
window.parseRoute = function () {
  const h = location.hash.replace(/^#/, '');
  let m;
  if ((m = h.match(/^\/m\/([^/]+)\/(sessions|tasks|said|talk)$/))) return { name: 'matter', id: decodeURIComponent(m[1]), tab: m[2], sel: null };
  if ((m = h.match(/^\/m\/([^/]+)\/talk\/([^/]+)$/))) return { name: 'matter', id: decodeURIComponent(m[1]), tab: 'talk', sel: null, room: decodeURIComponent(m[2]) };
  if (S && (m = h.match(/^\/p\/([^/]+)(?:\/(overview|tasks|board|sessions))?$/))) {
    const p = (S.projects || {})[decodeURIComponent(m[1])], at = { tasks: 'tasks', board: 'talk', sessions: 'sessions' }[m[2]] || '';
    if (p && p.matter) {
      readdress(at === 'talk' ? pjRoomOf(p) : pjWay(p.matter, at));
      return window.parseRoute();
    }
    if (p) return { name: 'project', key: p.key, tab: at === 'talk' ? 'board' : 'overview' };
  }
  return PJ2.parseRoute();
};
const pjRoom = (id, key) => `${pjWay(id, 'talk')}/${encodeURIComponent(key)}`;  // (the discussion of one of its repositories, by the key of it: a project made of several has as many)
const pjRoomOf = p => (p.merged ? pjRoom(p.matter, p.key) : pjWay(p.matter, 'talk'));  // (that of the repository P, where it is now. The address without a key is the project's own repository's, and never another's)
const pjTab = () => (route.name !== 'matter' ? route.name : route.tab === 'board' ? 'tasks' : route.sel ? 'said' : route.tab === 'tree' ? '' : route.tab);

// ---------- the head ----------
// (the project, as whichever answer that is in has it)
function pjWho(id) {
  const c = dkMatter(id), v = dkV(id), pr = plProj(id);
  return { id, key: pr.key, p: pr.p, ps: pr.ps, rows: pr.rows, title: (v && v.title) || (c && c.title) || pr.title || '', folder: v ? !!v.folder : !!pr.p || pr.rows.some(k => k.matter.kind === 'repo') };
}
// (the workspace it is looked at from: the one the person was in last, when the project is there too; else the one its
// latest session is in, else the one whose folders hold it, the nearest first)
function pjSpace(w) {
  const deep = sp => kDepth(sp, w.p && w.p.path);
  const at = [...new Set(w.rows.slice().sort((a, b) => kAt(b) - kAt(a)).map(k => k.space).filter(Boolean)), ...(S.spaces || []).filter(sp => !sp.archived && deep(sp)).sort((a, b) => deep(b) - deep(a)).map(sp => sp.id)], id = at.includes(PL.space) ? PL.space : at[0];
  return kSpace(id) || null;
}
// (what a new session of the project goes on from: the latest in the workspace it is looked at from, else the latest)
const pjFrom = (w, sp) => { const k = w.rows.find(x => sp && x.space === sp.id) || w.rows[0]; return k ? ` data-kfrom="${esc(kNewest(k).id)}"` : ''; };
const pjUnread = w => (w.ps || []).reduce((n, p) => n + (((S.boards || {})[p.key] || {}).unread || 0), 0);
// (an address of no project: one that was made one with another and forgotten, or a mistyped one. The head says so, with the way back)
const pjNone = () => {
  const h = `<h1>${tt('没有这个项目', 'No such project')}</h1>`, why = `${tt('它可能已经并到别的项目里，或者地址不对。', 'It may have been made one with another, or the address is not right.')} <a href="#/">${tt('回到首页', 'Back home')}</a>`;
  return phone() ? plHeadPhone([['#/', tt('总览', 'Overview')]], '', '', h, why, [], '') : `<div class="kh-l">${h}<div class="sub"><span>${why}</span></div></div>`;
};
const pjBusySay = (need, work) => `${need ? `<b class="need">${tt(`${need} 条等你回答`, `${need} waiting for you`)}</b>` : ''}${work ? `<span class="work">${tt(`${work} 条在做`, `${work} at work`)}</span>` : ''}`;
// (made one with another since: that one's page, whichever of them it was, for what is done here is done to the one the
// head names. The address there, or '' when this is the place. The state says it, for a project that has a folder: it is
// newer than any answer that was read before the two were made one, or taken apart again. Of one that has none, its own
// answer does, asked for since the page was opened)
const pjAway = to => { readdress(to); buildAnew(); };  // (what is up is called TO by now: the page is that one's, with all that is open over it, and the keyboard where it was)
const pjTo = () => { const id = route.id, c = DK.m[id]; return plIs(id) || (c && c.v && c.asked >= PJ.at && c.v.id) || id; };
function pjGone() {
  const id = route.id, to = pjTo();
  if (to === id) return '';
  const one = route.name === 'matter' && route.tab === 'talk' && !route.room && plRepos().find(p => p.merged === id);
  return one ? pjRoomOf(one) : location.hash.replace(encodeURIComponent(id), encodeURIComponent(to));
}
function pjDrawHead() {
  const id = route.id, w = pjWho(id), at = pjTab(), sp = pjSpace(w), v = dkV(id);
  dkLoadM(id);  // (what only the matter itself says: what it is called, the ones made one with it, whether it is put away)
  if (pjGone()) {
    PL.found.set(id, pjTo()); dkSettle(); PL.found.delete(id);  // (what was begun here goes there too)
    return pjAway(pjGone());
  }
  const c = DK.m[id], none = !v && !!c && c.missing;
  draw('pjgone', [none], () => { $('#pjPage').classList.toggle('gone', none); });
  if (none) return draw('pjhead', ['none', LANG], () => { $('#pjHead').innerHTML = pjNone(); });
  if (plBusy()) return;
  const ph = phone(), own = `<h1 title="${esc(w.title)}">${esc(w.title || tt('一个项目', 'A project'))}</h1>`, way = ph ? [own, sp && [sp.id, sp.name]] : plLine({ at: 'project', space: sp, proj: { id, key: w.key, title: w.title } }, own);
  if (ph) $('#crumbs').innerHTML = `${I.chev}<b>${tt('项目', 'Project')}</b>`;
  const f = (w.p && w.p.facts) || {}, need = w.rows.filter(k => KNEED.includes(kStand(k)[0])).length, work = w.rows.filter(k => kStand(k)[0] === 'working').length, un = pjUnread(w), from = pjFrom(w, sp);
  const path = (v && v.folder) || (w.p && w.p.path) || '', more = PJ_MORE.filter(([x]) => (w.folder || !PJ_REPO.includes(x)) && (x !== 'talk' || w.ps.length || at === 'talk'));
  const merged = v ? v.merged.filter(x => ['', id].includes(plIs(x.id))) : [];  // (those that are in it still: one that was taken out since, or went to another, is not its to take out)
  draw('pjhead', [way, at, need, work, w.rows.length, un, from, w.ps.length, path, f.main, f.tag, KV.menu, v && [v.hidden, merged.map(x => x.id)], LANG], () => {
    // (the strip of a phone slides, so all of them are in it but the material, which the first page has; a wide window has the others behind the three dots, and the one that is open beside the rest)
    const aside = more.find(([x]) => x === at), tabs = [...PJ_TABS, ...(ph ? more.filter(([x]) => x !== 'material') : aside ? [aside] : [])].map(([x, zh, en]) => [x, pjWay(id, x), tt(zh, en), x === 'sessions' ? w.rows.length : x === 'talk' ? un : 0]);
    const st = pjBusySay(need, work);
    const again = `<button role="menuitem" data-dk-rename>${tt('改名', 'Rename')}</button>${v ? `<button role="menuitem" data-dk-hide="${v.hidden ? 0 : 1}">${v.hidden ? tt('放回桌面', 'Back on the desk') : tt('从桌面收起', 'Off the desk')}</button>` : ''}${merged.length ? `<hr><div class="ks-mh">${tt('并进来的，点一下拆出去', 'Merged in: a click takes one out again')}</div>${merged.map(x => `<button role="menuitem" data-dk-unmerge="${esc(x.id)}">${esc(x.title)}</button>`).join('')}` : ''}`;
    if (ph) return plStrip($('#pjHead'), () => { $('#pjHead').innerHTML = plHeadPhone([sp ? [`#/w/${encodeURIComponent(sp.id)}`, sp.name] : ['#/', tt('总览', 'Overview')]],
      `${w.folder ? `<a class="ph-more new" href="${kNewHref(id)}" aria-label="${tt('新会话', 'New session')}">${I.plus}</a>` : ''}<div class="kmenu"><button type="button" class="ph-more" data-kmenu aria-expanded="${KV.menu}" aria-label="${tt('更多', 'More')}">${KI.dots}</button>${KV.menu ? `<div class="kmenu-list" role="menu">${again}</div>` : ''}</div>`,
      '', own, `${path ? `<span class="mono">${esc(path.split('/').pop())}${f.main ? ' / ' + esc(f.main) : ''}</span>` : `<span>${tt('没有仓库', 'No repository')}</span>`}${st}`, tabs, at); });
    plHeadWide($('#pjHead'), way, `${path ? `<span class="mono" title="${esc(path)}">${esc(home(path))}</span>` : `<span>${tt('没有仓库：一条会话里谈的事', 'No repository: what a session was about')}</span>`}${f.main ? `<i>·</i><span class="mono">${esc(f.main)}</span>` : ''}${f.tag ? `<i>·</i><span class="mono">${esc(f.tag)}</span>` : ''}${st}`, tabs, at, `${w.folder ? plNew(`href="${kNewHref(id)}"${from}`) : ''}
        <div class="kmenu"><button class="ks-ib" data-kmenu aria-expanded="${KV.menu}" title="${tt('更多', 'More')}" aria-label="${tt('更多', 'More')}">${KI.dots}${un && at !== 'talk' ? '<i class="ks-dot"></i>' : ''}</button>${KV.menu ? `<div class="kmenu-list" role="menu">${more.map(([x, zh, en]) => `<a role="menuitem" href="${pjWay(id, x)}"${x === at ? ' class="on" aria-current="page"' : ''}>${tt(zh, en)}${x === 'talk' && un ? `<b>${big(un)}</b>` : ''}</a>`).join('')}<hr>${again}</div>` : ''}</div>`);
  });
}
window.pjFrame = function (body) {
  PJ.at = Date.now();
  return `<div class="dk pj${phone() ? ' ph' : ''}${pjTab() === 'talk' ? ' own' : ''}" id="pjPage"><header class="${phone() ? 'ph-head' : 'kp-head'}" id="pjHead"></header><div class="dk-body" id="dkBody">${body}</div><form class="dk-line" id="dkLine" autocomplete="off"></form></div>`;
};
// (what the desk draws in its bar, on a page that has the project's head instead)
window.pjDrawBar = function () { pjDrawHead(); dkDrawLine(); dkPendDraw(); dkAnsDraw(); };

// ---------- the first page: what goes on now, what happened lately, what belongs to it ----------
const pjBox = (id, cls = '') => `<section class="pj-s ${cls}" id="${id}" hidden></section>`;
function pjBuildOver() {
  $('#view').innerHTML = dkFrame(`<div class="pj-over"><div class="pj-ov"><div class="pj-now"><a class="pj-next" id="pjNext" hidden></a>${pjBox('pjSess')}${pjBox('pjTodo')}${pjBox('pjCode')}<div id="pjPlug"></div></div><div class="pj-ago">${pjBox('pjLate')}</div><div class="pj-things" id="dkBrief"></div></div></div>`);
}
const pjPut = (id, key, html) => draw(id, key, () => { const el = $('#' + id); stayPut(el, () => { el.innerHTML = html(); el.hidden = !el.innerHTML; }); });
const pjFiles = id => (flState(id).v || {}).items || [];
const pjWait = id => `<div class="pj-none">${dkWaitSay(DK.m[id])}</div>`;  // (in the place of what the record has of it, until that is read)
// (what happened, from every place that keeps it: decided, finished, released, handed in, said, discussed. The latest first)
function pjLate(v, w) {
  const h = pjWay(v.id, ''), out = [], one = s => String(s || '').replace(/\s+/g, ' ').trim();
  for (const d of v.settled) out.push({ at: d.at, k: d.by === 'you' ? tt('你定了', 'You decided') : tt('替你定了', 'Decided for you'), t: d.what, href: `${h}/d/${encodeURIComponent(d.id)}` });
  for (const p of v.parts) {
    if (p.kind === 'tag') out.push({ at: p.at, k: tt('发布了', 'Released'), t: p.title, href: `${h}/p/${encodeURIComponent(p.id)}` });
    else if (p.closed) out.push({ at: p.closed, k: tt('做完了', 'Finished'), t: p.title, href: `${h}/p/${encodeURIComponent(p.id)}` });
  }
  for (const x of v.said) out.push({ at: x.at, k: tt('你说', 'You said'), t: x.text, href: `${h}/w/${encodeURIComponent(`${x.kept}.${x.seg}.${x.n}`)}` });
  for (const x of pjFiles(v.id)) out.push({ at: x.at, k: x.kind === 'file' ? tt('交了文件', 'File handed in') : tt('放上来一页', 'Page shown'), t: flName(x), href: flHref(v.id, x.id) });
  for (const p of w.ps) {
    const { last } = (S.boards || {})[p.key] || {};
    if (last) out.push({ at: last.at, k: p.merged ? tt(`${last.from} 在 ${p.name} 的讨论里说`, `${last.from} posted in ${p.name}`) : tt(`${last.from} 在讨论里说`, `${last.from} posted`), t: last.text, href: pjRoomOf(p) });
  }
  return out.filter(x => x.at).map(x => ({ ...x, t: one(x.t) })).sort((a, c) => c.at - a.at);
}
function pjLateHtml(v, w) {
  const all = pjLate(v, w), wide = PJ.all.has(v.id), rows = wide ? all.slice(0, 80) : all.slice(0, 10), today = dkDay(Date.now() / 1000);
  let day = '';
  return `<h2>${tt('最近', 'Lately')}<a href="${pjWay(v.id, 'said')}">${tt('全部记录', 'The whole record')}</a></h2>${rows.map(x => { const d = dkDay(x.at), head = d === day ? '' : `<h3 class="pj-day">${d === today ? tt('今天', 'Today') : dkDate(x.at)}</h3>`; day = d; return `${head}<a class="pj-e" href="${x.href}"><time>${dkClock(x.at)}</time><span><i>${esc(x.k)}${tt('：', ': ')}</i>${esc(x.t.slice(0, 260))}</span></a>`; }).join('') || `<div class="pj-none">${tt('还没有发生过什么。', 'Nothing has happened yet.')}</div>`}
    ${all.length > rows.length || wide ? `<button type="button" class="ks-more" data-pj-all="${esc(v.id)}" aria-expanded="${wide}">${chev(wide)}${wide ? tt('收起', 'Fold') : tt(`更早的 ${Math.min(all.length, 80) - rows.length} 条`, `${Math.min(all.length, 80) - rows.length} earlier`)}</button>` : ''}`;
}
// (its repository, or each of them when others were made one with it: a line for each branch with something that is in no
// other place yet, or with somebody at work in it; the other worktrees behind one line; who has a branch locked for a push;
// and where it is on the web. One that is not read yet, or cannot be, says so: that is not the same as nothing to say)
const pjAt = k => (kLive(k) || {}).work || k.folder || '';  // (where a session works: by the files it changed, else where it was opened)
const pjIn = (works, path) => works.filter(x => `${path}/`.startsWith(`${x.path}/`)).sort((a, b) => b.path.length - a.path.length)[0];  // (the worktree that is in: the innermost)
const pjLock = p => (S.locks || []).find(l => `p-${l.key}` === p.key) || null;
const pjGit = w => w.ps.filter(p => p.git);
const pjCodeSig = w => [pjGit(w).map(p => [p.key, p.name, p.facts, PJ.works.has(p.key), pjLock(p)]), pjGit(w).some(pjLock) && Math.floor(Date.now() / 60000), w.rows.map(k => [k.id, pjAt(k), kStand(k)[0]]), LANG];
function pjCodeHtml(w) {
  const ps = pjGit(w), one = ps.length === 1;
  return ps.length ? `<h2>${tt('改动', 'Changes')}${one ? pjCodeSay(ps[0]) : ''}</h2>${ps.map(p => (one ? '' : `<h3 class="pj-rp"><b title="${esc(home(p.path))}">${esc(p.name)}</b>${pjCodeSay(p)}</h3>`) + pjCodeOf(p, w.rows)).join('')}` : '';
}
function pjCodeSay({ facts }) {
  const { works = [], url = '' } = facts || {};
  return `<span class="n">${works.length > 1 ? tt(`${works.length} 个 worktree`, `${works.length} worktrees`) : ''}</span>${/^https?:\/\//.test(url) ? `<a href="${esc(url)}" target="_blank" rel="noopener noreferrer" title="${tt('在网页上打开这个仓库', 'Open the repository on the web')}">${esc(url.replace(/^https?:\/\//, ''))}</a>` : ''}`;
}
function pjCodeOf(p, sess) {
  const f = p.facts, lock = pjLock(p);
  if (!f || f.none) return `<div class="pj-none">${f ? tt('读不到这个仓库：有没有没提交、没合的东西，这里不知道。', 'This repository could not be read: whether anything in it is uncommitted or unmerged is not known here.') : tt('还在读这个仓库……', 'Reading this repository…')}</div>`;
  const all = f.works || [], main = f.main && f.main !== 'HEAD' ? f.main : tt('主分支', 'the main branch'), on = x => sess.filter(k => pjIn(all, pjAt(k)) === x);
  // (what git could not say is not taken for nothing: only when all of it was read is there nothing to be lost. Of the
  // worktrees whose folder is not there, as many as there are, one line)
  const near = x => x.dirty || plUnread(x) || (x.main ? f.ahead || f.behind || !x.branch : x.ahead || (!x.gone && on(x).length)), rows = all.filter(near), rest = all.filter(x => !x.main && !x.gone && !near(x)), out = PJ.works.has(p.key);
  const gone = all.filter(x => x.gone && !near(x)), lost = gone.some(x => x.ahead !== 0) ? tt('里面有没有没提交、没合的东西，说不准', 'whether anything in them was uncommitted or unmerged is not known') : tt(`提交都在 ${main} 里，有没有没提交的，说不准`, `their commits are in ${main}; whether anything was uncommitted is not known`);
  const bits = x => [x.gone ? tt('目录不在了', 'its folder is gone') : '', x.dirty ? tt(`${x.dirty} 个文件没提交`, `${x.dirty} uncommitted`) : '', x.unsure ? (x.dirty ? tt('还有的没读到', 'and some not read') : tt('有没有没提交的，没读到', 'uncommitted: not read')) : '', x.main ? '' : x.ahead ? tt(`${x.ahead} 个提交没合`, `${x.ahead} unmerged`) : x.ahead === 0 ? '' : tt('有没有没合的提交，没读到', 'unmerged: not read'), x.main && f.ahead ? tt(`${f.ahead} 个提交没推`, `${f.ahead} unpushed`) : '', x.main && f.behind ? tt(`比远端少 ${f.behind} 个提交`, `${f.behind} behind the remote`) : '', !x.main && x.ahead === 0 ? tt(`提交都在 ${main} 里`, `all in ${main}`) : ''].filter(Boolean);
  const row = x => `<div class="pj-w" title="${esc(home(x.path))}">${I.branch}<b>${esc(x.branch || tt('（没有分支）', '(no branch)'))}</b><span>${esc(x.subject || '')}</span><span class="bits">${bits(x).map(b => `<em>${esc(b)}</em>`).join('')}</span><span class="who">${on(x).slice(0, 4).map(k => `<a href="${kHref(k)}" title="${esc(kTitle(k))}">${mark(k.kind, kStand(k)[0], 'xs')}</a>`).join('')}</span></div>`;
  return `${lock ? `<div class="pj-lock">${I.lock}<span>${esc(tt(`${lock.branch} 被 ${lock.holder} 锁着，准备推送，${agoT(lock.since)}锁上`, `${lock.branch} is locked for a push by ${lock.holder}, since ${agoT(lock.since)}`) + (lock.note ? tt('：', ': ') + lock.note : ''))}</span></div>` : ''}
    ${rows.map(row).join('') || `<div class="pj-none">${esc(tt(`${gone.length ? '目录还在的' : ''}都在 ${main} 里了，没有没提交、没合的东西。`, `All of it${gone.length ? ' that is still there' : ''} is in ${main}: nothing uncommitted, nothing unmerged.`))}</div>`}
    ${gone.length ? `<div class="pj-none pj-gone">${esc(tt(`另有 ${gone.length} 个 worktree 的目录不在了：${lost}。`, `${gone.length} more worktree${gone.length > 1 ? 's have' : ' has'} no folder any more: ${lost}.`))}</div>` : ''}
    ${rest.length ? `<button type="button" class="ks-more" data-pj-works="${esc(p.key)}" aria-expanded="${out}">${chev(out)}${tt(`其余 ${rest.length} 个 worktree`, `${rest.length} other worktree${rest.length > 1 ? 's' : ''}`)}</button>${out ? rest.map(row).join('') : ''}` : ''}`;
}
// (V: what the record has of it, null while that is not read. What the state says of it, its sessions and its code, and the
// person's own tasks, are there without)
function pjDrawOver(v, w) {
  const { id } = w, nx = v && dkNextOf(v), near = w.rows.filter(k => !kOld(k)), rows = (near.length ? near : w.rows).slice(0, 6), rest = w.rows.length - rows.length, base = pjWay(id, '');
  draw('pjnext', [nx], () => { const el = $('#pjNext'); stayPut(el, () => { el.hidden = !nx || nx[2] !== 'you'; if (nx) { el.href = nx[3]; el.innerHTML = `<b>${esc(nx[0])}</b><span>${esc(nx[1])}</span>`; } }); });
  pjPut('pjSess', [rows.map(k => [k.id, kTitle(k), kStand(k), k.unseen, kAt(k), (kLive(k) || {}).summary, k.note, needOf(kLive(k) || {})]), rest, Math.floor(Date.now() / 60000), LANG], () =>
    `<h2>${tt('会话', 'Sessions')}<span class="n">${w.rows.length || ''}</span><a href="${base}/sessions">${rest > 0 ? tt(`全部，还有 ${rest} 条`, `All, ${rest} more`) : tt('全部', 'All')}</a></h2>${rows.map(plKept).join('') || `<div class="pj-none">${tt('现在没有会话在做它。', 'No session works on it now.')}</div>`}`);
  pjPut('pjTodo', [id, !!TASKX.place(id), LANG], () => TASKX.place(id));  // (put there once: what is written in it is its own to keep)
  pjPut('pjCode', pjCodeSig(w), () => pjCodeHtml(w));
  dkPlugParts('project', $('#pjPlug'));
  pjPut('pjLate', v ? [v.settled, v.parts.map(p => [p.id, p.closed, p.at]), v.said.map(x => [x.kept, x.seg, x.n]), pjFiles(id).map(x => [x.id, x.at, flName(x)]), w.ps.map(p => ((S.boards || {})[p.key] || {}).last), PJ.all.has(id), dkDay(Date.now() / 1000), LANG] : [pjWait(id)], () => (v ? pjLateHtml(v, w) : `<h2>${tt('最近', 'Lately')}</h2>${pjWait(id)}`));
  if (!DKX.hold()) draw('dk-brief', [DKX.briefSig(id), w.folder, LANG], () => { const el = $('#dkBrief'); stayPut(el, () => flKeep(el, () => { el.innerHTML = DKX.brief(id, w.folder); })); });
}
document.addEventListener('click', e => {
  const flip = (set, x) => { if (!set.delete(x)) set.add(x); render(); }, all = e.target.closest && e.target.closest('[data-pj-all]'), works = !all && e.target.closest && e.target.closest('[data-pj-works]');
  if (all) flip(PJ.all, all.dataset.pjAll); else if (works) flip(PJ.works, works.dataset.pjWorks);
});

// ---------- its sessions, its tasks, its discussion ----------
// (those of the list beside the page, as they stand there; after them the ones that list has left out, at rest for long, by
// what the record has of them; and the archived. One the list has is where the list has it, whatever the record said last)
function pjSessHtml(v, w) {
  const by = new Set((S.kept || []).map(k => k.id)), out = (v ? v.sessions : []).filter(s => !by.has(s.kept) && !s.unsaid).sort((a, b) => b.at - a.at), far = out.filter(s => !s.archived), old = out.filter(s => s.archived);
  const row = s => (phone() ? plRowPhone(kHref({ id: s.kept }), mark(s.agent, '', 'sm'), s.title, esc(s.line || ''), s.at) : `<div class="wk-row in">${mark(s.agent, '', 'sm')}<a class="t" href="${kHref({ id: s.kept })}"><b>${esc(s.title)}</b><small>${esc(s.line || '')}</small></a><span class="w">${s.at ? ago(s.at) : ''}</span></div>`);
  const list = html => (html ? `<div class="${phone() ? 'ph-list' : 'wk-rows'}">${html}</div>` : `<div class="calm">${phone() ? '' : I.plus}${tt('现在没有会话在做它。', 'No session works on it now.')}</div>`), head = tt('已归档的', 'Archived');
  const now = w.rows.map(k => (phone() ? plKept(k) : kLine(k, true))).join('') + far.map(row).join('');
  return `${now || v ? list(now) : ''}${v ? '' : pjWait(w.id)}
    ${old.length ? `${phone() ? `<div class="ph-h"><h2>${head}</h2><span>${old.length}</span></div>` : `<div class="h-title"><h2>${head}</h2><span class="sub">${old.length}</span></div>`}${list(old.map(row).join(''))}` : ''}`;
}
window.pjBuildMatter = function () {
  const tab = pjTab();
  if (!tab) pjBuildOver();
  else if (tab === 'sessions') $('#view').innerHTML = dkFrame('<div class="pj-over"><div class="pj-one" id="pjList"></div></div>');
  else if (tab === 'tasks') $('#view').innerHTML = dkFrame(`<div class="pj-t"><div class="pj-tm" id="pjTodo"></div><div class="pj-tb"><h2>${tt('agent 记的', 'Noted by agents')}<small>${tt('它们做到哪了，按阶段', 'how far they are, by stage')}</small></h2><div class="dk-bd-c" id="dkBdC"></div></div></div>`);
  else if (tab === 'talk') $('#view').innerHTML = dkFrame('<div class="pj-over"><div class="pj-one pj-talk s-body wide"><nav class="seg pj-rooms" id="pjRooms" hidden></nav><div id="boardBox"></div></div></div>');
  else return false;
  dkLoadM(route.id, true);
  if (!dkV(route.id)) setTimeout(() => { if (pjOn()) render(); }, PJ_SOON + 20);
  return true;
};
window.pjDrawMatter = function (v) {
  const tab = pjTab(), id = route.id, w = pjWho(id), c = DK.m[id];
  if (!['', 'sessions', 'tasks', 'talk'].includes(tab)) return false;
  if (pjGone()) return true;
  if (tab === 'talk') pjDrawTalk(v, w);
  else if (!v && !c.bad && Date.now() - PJ.at < PJ_SOON) return true;
  else if (!tab) pjDrawOver(v, w);
  else if (tab === 'sessions') draw('pjlist', [v ? v.sessions : pjWait(id), w.rows.map(k => [k.id, kTitle(k), kStand(k), k.unseen, kAt(k), plSays(k), k.folder, k.branch]), (S.kept || []).length, Math.floor(Date.now() / 60000), LANG], () => { const el = $('#pjList'); stayPut(el, () => { el.innerHTML = pjSessHtml(v, w); }); });
  else {
    draw('pjtodo', [id, !!TASKX.place(id), LANG], () => { $('#pjTodo').innerHTML = TASKX.place(id); });
    draw('dk-bdc', v ? [v.parts, v.ships, LANG] : [pjWait(id)], () => { const el = $('#dkBdC'), left = el.scrollLeft, tops = [...el.querySelectorAll('.dk-colm')].map(x => [x.dataset.stage, x.querySelector('.cs').scrollTop]); el.innerHTML = v ? dkBoardHtml(v) : pjWait(id); el.scrollLeft = left; for (const [k, top] of tops) { const x = el.querySelector(`.dk-colm[data-stage="${k}"] .cs`); if (x) x.scrollTop = top; } });
  }
  return true;
};

// (a discussion is a repository's, or a folder's: a project of several has as many, each by its name; one that has none, as
// one the person made without a folder, has none, and says why. The one the address names goes where its repository is: to
// the project it has been given to since, never to another's in its place. The one of an address that names none is the
// project's own repository's; a project the person made without one goes to the first of those made one with it, by its name)
function pjDrawTalk(v, w) {
  const { id } = w, at = w.ps.find(p => (route.room ? p.key === route.room : !p.merged)), many = w.ps.length > 1, box = $('#boardBox'), to = route.room && !at && projOf(route.room);
  if (to) return pjAway(to.matter ? pjRoomOf(to) : `#/p/${encodeURIComponent(to.key)}/board`);
  if (!route.room && !at && v && !v.folder && w.ps.length) return pjAway(pjRoomOf(w.ps[0]));
  draw('pjrooms', [at && at.key, w.ps.map(p => [p.key, p.name, ((S.boards || {})[p.key] || {}).unread]), LANG], () => {
    const el = $('#pjRooms');
    el.hidden = !many;
    stayPut(el, () => { el.innerHTML = many ? w.ps.map(p => { const n = ((S.boards || {})[p.key] || {}).unread; return `<a href="${pjRoomOf(p)}" title="${esc(home(p.path))}" class="${p === at ? 'on' : ''}"${p === at ? ' aria-current="page"' : ''}>${esc(p.name)}${n ? `<em>${big(n)}</em>` : ''}</a>`; }).join('') : ''; });
  });
  if (at) { delete sig.pjnotalk; return drawBoard(at.key, box); }
  const why = route.room ? tt('这个讨论区现在打不开：它的目录不在这台机器上，或者地址不对。', 'This discussion cannot be opened now: its folder is not on this machine, or the address is not right.')
    : !v ? dkWaitSay(DK.m[id]) : v.folder ? tt('它的目录现在不在这台机器上，讨论区打不开。', 'Its folder is not on this machine now, so its discussion cannot be opened.')
      : tt('讨论区是按仓库和文件夹分的，这个项目没有自己的目录，所以没有讨论区。要说什么，在它的会话里说。', 'A discussion belongs to a repository or a folder, and this project has none of its own. What you have to say goes to its sessions.');
  draw('pjnotalk', [why], () => { box.innerHTML = `<div class="calm">${I.chat}${why}</div>`; });
}

// ---------- a repository or a folder no session has worked on ----------
// (what is changed in it, what was said in its discussion, what agents noted for it, and the way to start on it; and the
// sessions that stand in a folder the record counts as no project)
function pjBuildRepo() {
  const body = '<div id="pjRepo"></div>';
  $('#view').innerHTML = phone() ? `<div class="ph-sess pl"><div class="ph-head" id="pjHead"></div><div class="ph-scroll"><div class="pl-in">${body}</div></div></div>`
    : `<div class="kp pl"><section class="kp-main"><header class="kp-head" id="pjHead"></header><div class="kp-scroll"><div class="pl-in">${body}</div></div></section></div>`;
}
function pjDrawRepo() {
  const p = projOf(route.key), ph = phone(), all = tt('总览', 'Overview');
  if (ph) $('#crumbs').innerHTML = `${I.chev}<b>${tt('项目', 'Project')}</b>`;
  if (!p) return draw('pjhead', ['none', LANG], () => { $('#pjHead').innerHTML = pjNone(); $('#pjRepo').innerHTML = ''; $('#pjRepo').dataset.at = ''; });
  if (p.matter) return buildAnew();  // (a session works on it since: its project's page, where one is)
  if (plBusy()) return;
  const f = p.facts || {}, w = plProj(p.key), sp = pjSpace(w), need = w.rows.filter(k => KNEED.includes(kStand(k)[0])).length, work = w.rows.filter(k => kStand(k)[0] === 'working').length, b = (S.boards || {})[p.key], at = route.tab === 'board' ? 'board' : 'overview', base = `#/p/${encodeURIComponent(p.key)}`;
  const own = `<h1 title="${esc(p.name)}">${esc(p.name)}</h1>`, way = ph ? [own, sp && [sp.id, sp.name]] : plLine({ at: 'project', space: sp, proj: { id: '', key: p.key, title: p.name } }, own);
  const tabs = [['overview', base, tt('概览', 'Overview'), 0], ['board', `${base}/board`, tt('讨论', 'Discussion'), (b && b.unread) || 0]];
  draw('pjhead', [way, at, tabs, p.path, f.main, f.tag, need, work, LANG], () => {
    const sub = `<span class="mono" title="${esc(p.path)}">${esc(ph ? p.path.split('/').pop() : home(p.path))}${ph && f.main ? ' / ' + esc(f.main) : ''}</span>${!ph && f.main ? `<i>·</i><span class="mono">${esc(f.main)}</span>` : ''}${!ph && f.tag ? `<i>·</i><span class="mono">${esc(f.tag)}</span>` : ''}${pjBusySay(need, work)}`;
    if (ph) return plStrip($('#pjHead'), () => { $('#pjHead').innerHTML = plHeadPhone([sp ? [`#/w/${encodeURIComponent(sp.id)}`, sp.name] : ['#/', all]], `<button type="button" class="ph-more new" data-newp="${esc(p.key)}" aria-label="${tt('新会话', 'New session')}">${I.plus}</button>`, '', own, sub, tabs, at); });
    plHeadWide($('#pjHead'), way, sub, tabs, at, plNew(`href="${kNewHref(p.key)}"`));
  });
  const box = $('#pjRepo');
  if (at === 'board') { if (box.dataset.at !== at) { box.dataset.at = at; box.className = 'pj-room s-body wide'; box.innerHTML = '<div id="boardBox"></div>'; } return drawBoard(p.key, $('#boardBox')); }
  if (box.dataset.at !== at) { box.dataset.at = at; box.className = 'pj-repo'; box.innerHTML = `${pjBox('pjNone')}${pjBox('pjSess')}${pjBox('pjCode')}<div id="pjPlug"></div>${pjBox('pjNoted')}`; for (const x of ['pjNone', 'pjSess', 'pjCode', 'pjNoted']) delete sig[x]; }
  const noted = (S.tasks || []).filter(x => taskIn(x, p.key) && taskOpen(x)).sort(taskOrder);
  pjPut('pjNone', [w.rows.length > 0, LANG], () => (w.rows.length ? '' : `<h2>${tt('还没有会话做过它', 'No session has worked on it yet')}</h2><p class="pj-none">${tt('开一条会话，它的记录、任务、页面和文件就从那里开始，这一页也会变成完整的项目页。', 'Start one: its record, tasks, pages and files begin there, and this becomes a full project page.')}</p>`));
  pjPut('pjSess', [w.rows.map(k => [k.id, kTitle(k), kStand(k), k.unseen, kAt(k), (kLive(k) || {}).summary, k.note, needOf(kLive(k) || {})]), Math.floor(Date.now() / 60000), LANG], () => (w.rows.length ? `<h2>${tt('会话', 'Sessions')}<span class="n">${w.rows.length}</span></h2>${w.rows.map(plKept).join('')}` : ''));
  pjPut('pjCode', pjCodeSig(w), () => pjCodeHtml(w));
  dkPlugParts('project', $('#pjPlug'));
  pjPut('pjNoted', [taskSig(noted), LANG], () => (noted.length ? `<h2>${tt('agent 记的', 'Noted by agents')}<span class="n">${noted.length}</span></h2><div class="task-list">${noted.slice(0, 40).map(x => taskRow(x)).join('')}</div>` : ''));
}

PL.pages = true;
// (opened at one of these pages: the scripts before this one read the address as they know it, so it is read again)
if (/^#\/(m|p|sync)\/./.test(location.hash)) { $('#view').innerHTML = ''; for (const k in sig) delete sig[k]; route = parseRoute(); build(); render(); }
