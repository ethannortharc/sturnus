// Sturnus: news (the built-in plugin `news`, crates/news). Newsletters the deck makes, read and rated on a page of
// their own: a tab 资讯 on the top bar (#/news), and a section under the plugin's row in 设置 → 程序和插件.
//
// Addresses: #/news (the first newsletter's latest issue), #/news/l/ID (a newsletter's), #/news/l/ID/i/ISSUE (an issue
// of it), #/news/l/ID/adjust (its settings, 调整), #/news/new (a newsletter more). What the deck answers: GET /api/news
// [?letter=ID&issue=ID] (everything drawn here); what it does: POST /api/news {do: letter_set | letter_drop | weight |
// make | stop | rate | block | learn | learned_back | learned_clear | feed_look | key_set | key_drop | trust | search_model | codex_model |
// service_model | writer_set | writer_key_set | writer_key_drop | send_set | send | send_test | send_key_set | send_key_drop |
// send_account_set | send_account_drop | send_from | send_trust}.
//
// - The issue reads as a small magazine. Its front: the newsletter's name, the date and the issue's number, the issue's
//   title and its lead in the serif face, and beside them (under them where the page is narrow) the first item drawn
//   large. Then the other items by topic, a topic's items side by side and each row filled to the window's width
//   whatever it is: a card with room has its picture beside its words, a narrow one above them. An item is a card: the picture
//   (only the deck's own copy, /api/news/img; a drawn one from the site's name where there is none), the title, the
//   summary, 为什么值得看, the site and when, 看原文 (a new tab, noopener noreferrer). Each card: 赞, 踩, a score of 1 to
//   5, behind one more press a line of why, and 不看这个来源; a press shows at once and is undone by pressing again.
//   By its foot, what was looked through: how many fixed sources and what the search gave, how many were chosen from
//   and taken, why there are fewer than wanted; pulled open, each source with its numbers and what was not taken.
// - Along the top: which newsletter, the issues by date to step through, 现在生成, 调整; while an issue is made, its steps
//   with their counts as they happen; one that failed is said, with why and 再试一次, only where that is of use (nwFailed).
// - 调整: every field of the newsletter, a topic a line pulled open for its fields, beside each how it is rated; among
//   them its fixed sources (a site or a feed typed is looked at by the deck before it is added; signed in only);
//   它学到的; the sites rated and those blocked; 发送 (signed in only: a service and the recipients for email and for SMS,
//   when, the link back, a test of each), saved by its own button; 模型 (signed in only, the same for every newsletter:
//   who writes, and the models the agents' own searches run on; a line each, the fields behind 改). Codex's own search
//   is offered where Codex is on this machine, or where the newsletter already has it, with a line on how it is run.
//   With nothing yet, a short form for the first newsletter.
// - Sending, in a browser signed in: 发送这一期 by the issue's foot, which names to whom and through what and asks once
//   more before anything is sent; under it what became of the issue's sendings (handed to the service, or why not:
//   nothing here can know whether a message arrived). The send services under the plugin's row in the settings.
//
// Every text here came from the web, a model or a file: it is read as a text only where it is one (dkWfTxt), names have
// what shows nothing made visible (dkSee), and all of it goes through esc; a link is drawn as one only when it is a whole
// http(s) address, and a picture only from the deck's own route. Carried in the program and given to the page only while
// the plugin is on (plug.js loads it after the page's own scripts).

'use strict';

// (`j`: the answer as last read; `of`: the address it was asked for; `form`: the newsletter being changed (调整) or made,
// as typed; `open`: the topics pulled open in it; `why`: the items whose line of why is open; `first`: the short form)
// `sform`: 调整's sending as typed; `confirm`: the issue whose sending waits for a yes;
// `mopen`, `mform`, `mkey`: 调整's 模型 pulled open, as typed, and the key typed in it, kept only until it is saved or
// left, so that a redraw does not empty its field; `looked`: the issue whose list of what was looked through is open)
const NW = { j: null, of: '', at: 0, busy: false, again: false, form: null, formOf: '', open: {}, why: {}, sig: '', ssig: '', redraw: false, first: null, sform: null, sformOf: '', confirm: '', mopen: false, mform: null, mkey: '', looked: '' };
const NW2 = { parseRoute: window.parseRoute, build: window.build, render: window.render, crumb: window.dkCrumb };
const NW_HASH = /^#\/news(\/|$)/;
DKP.push('news');
DKPLUG.here.push(NW_HASH);
DKPLUG.tabs.push({ key: 'news', href: '#/news', zh: '资讯', en: 'News', at: ['news'] });

// ---------- what the deck said, as it is drawn ----------
const nwT = v => dkWfTxt(v);
const nwN = v => (typeof v === 'number' && Number.isFinite(v) ? v : null);
const nwA = v => (Array.isArray(v) ? v : []);
const nwO = v => (v && typeof v === 'object' && !Array.isArray(v) ? v : {});
const nwLine = v => esc(dkSee(v));
const nwHref = u => (typeof u === 'string' && /^https?:\/\/[^\s"'<>`\\]+$/.test(u) ? esc(u) : '');
const nwImg = u => (typeof u === 'string' && /^\/api\/news\/img\?f=[0-9a-f]{32}\.(jpg|png|gif|webp)$/.test(u) ? esc(u) : '');
const nwId = (v, head) => (typeof v === 'string' && new RegExp(`^${head}[0-9a-f]{8,12}$`).test(v) ? v : '');
const nwLetters = () => nwA(NW.j && NW.j.letters).filter(l => l && typeof l === 'object' && nwId(l.id, 'l-'));
const nwLetter = () => { const id = nwT(NW.j && NW.j.letter); return nwLetters().find(l => l.id === id) || null; };
const nwDay = d => { const m = nwT(d).match(/^(\d{4})-(\d{2})-(\d{2})$/); if (!m) return ''; const [y, mo, da] = [m[1], +m[2], +m[3]]; return LANG === 'en' ? `${da} ${['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'][mo - 1] || ''} ${y}` : `${y} 年 ${mo} 月 ${da} 日`; };
const nwShortDay = d => { const m = nwT(d).match(/^\d{4}-(\d{2})-(\d{2})$/); return m ? (LANG === 'en' ? `${+m[2]} ${['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'][+m[1] - 1] || ''}` : `${+m[1]}月${+m[2]}日`) : ''; };
const nwWhen = t => (nwN(t) > 0 ? esc(agoT(t)) : '');
// (a date as a page or a search said it: the day of an ISO date, else its words as text, short)
const nwSaid = v => { const s = nwT(v); const m = s.match(/^(\d{4}-\d{2}-\d{2})/); return m ? nwShortDay(m[1]) : esc(dkSee(s.length > 24 ? s.slice(0, 24) + '…' : s)); };
const NW_DAYS = [[1, '一', 'Mon'], [2, '二', 'Tue'], [3, '三', 'Wed'], [4, '四', 'Thu'], [5, '五', 'Fri'], [6, '六', 'Sat'], [7, '日', 'Sun']];
const nwWhenWords = w => {
  const o = nwO(w), at = /^\d{2}:\d{2}$/.test(nwT(o.at)) ? nwT(o.at) : '';
  if (o.kind === 'day') return tt(`每天 ${at}`, `Every day at ${at}`);
  if (o.kind === 'week') { const ds = NW_DAYS.filter(d => nwA(o.days).includes(d[0])); return tt(`每周${ds.map(d => d[1]).join('、')} ${at}`, `Every ${ds.map(d => d[2]).join(', ')} at ${at}`); }
  return tt('只手动生成', 'By hand only');
};
// (a tint and a letter for an item with no picture: from its site's name, the same name always the same tint)
const nwHue = s => { let h = 0; for (const c of nwT(s)) h = (h * 31 + c.codePointAt(0)) % 360; return h; };
const nwInitial = s => { const c = [...dkSee(nwT(s)).replace(/^www\./, '')].find(ch => /[\p{L}\p{N}]/u.test(ch)); return c ? c.toUpperCase() : '·'; };

const NW_STEPS = [
  ['learn', '重新总结打分', 'Summing up the ratings'], ['feeds', '读固定来源', 'Reading the fixed sources'], ['words', '写搜索词', 'Writing search words'], ['search', '搜索', 'Searching'],
  ['tidy', '整理去重', 'Tidying'], ['links', '检查链接', 'Checking links'], ['write', '写这一期', 'Writing the issue'], ['pictures', '取图片', 'Fetching pictures'],
];
const nwStepCount = (step, counts) => {
  const c = nwO(counts), pair = k => { const a = nwA(c[k]); return nwN(a[0]) != null && nwN(a[1]) != null ? [a[0], a[1]] : null; };
  if (step === 'feeds' && pair('feeds')) { const [a, b] = pair('feeds'); return tt(`${a}/${b} 个来源`, `${a} of ${b} sources`); }
  if (step === 'words' && pair('words')) { const [a, b] = pair('words'); return tt(`${a}/${b} 个主题`, `${a} of ${b} topics`); }
  if (step === 'search' && pair('topics')) { const [a, b] = pair('topics'); return tt(`主题 ${a}/${b}`, `topics ${a} of ${b}`); }
  if (step === 'tidy' && nwN(c.candidates) != null) return tt(`留下 ${c.candidates} 条`, `${c.candidates} kept`);
  if (step === 'links' && pair('links')) { const [a, b] = pair('links'); return tt(`链接 ${a}/${b}`, `links ${a} of ${b}`); }
  if (step === 'write' && nwN(c.candidates) != null) return tt(`从 ${c.candidates} 条里挑`, `choosing from ${c.candidates}`);
  if (step === 'pictures' && pair('pictures')) { const [a, b] = pair('pictures'); return tt(`图片 ${a}/${b}`, `pictures ${a} of ${b}`); }
  return '';
};

// ---------- addresses ----------
window.parseRoute = function () {
  const h = location.hash.replace(/^#/, '');
  if (h === '/news') return { name: 'news', view: 'issue', l: '', i: '' };
  if (h === '/news/new') return { name: 'news', view: 'new', l: '', i: '' };
  const m = h.match(/^\/news\/l\/(l-[0-9a-f]{8})(?:\/(adjust)|\/i\/(i-[0-9a-f]{10}))?$/);
  if (m) return { name: 'news', view: m[2] ? 'adjust' : 'issue', l: m[1], i: m[3] || '' };
  return NW2.parseRoute();
};
window.dkCrumb = function () { return route.name === 'news' ? '' : NW2.crumb(); };
const nwTo = (l, rest) => `#/news/l/${encodeURIComponent(l)}${rest || ''}`;

// ---------- reading ----------
const nwQ = () => { const q = [route.l ? 'letter=' + encodeURIComponent(route.l) : '', route.i ? 'issue=' + encodeURIComponent(route.i) : ''].filter(Boolean); return '/api/news' + (q.length ? '?' + q.join('&') : ''); };
const nwBusy = () => !!(NW.j && (NW.j.run || nwA(NW.j.queue).length || NW.j.sending === true || nwLetters().some(l => l.learning === true)));
async function nwLoad(force) {
  if (NW.busy) { if (force) NW.again = true; return; }
  const near = route.name === 'news';
  if (!force && (document.hidden || Date.now() - NW.at < (near ? (NW.of !== nwQ() ? 300 : nwBusy() ? 1500 : 6000) : 30000))) return;
  NW.busy = true; NW.again = false;
  const of = nwQ();
  let j = null;
  try { j = await dkGet(of); } catch {}
  NW.busy = false; NW.at = Date.now();
  if (j && j.ok) { NW.j = j; NW.of = of; }
  if (NW.again) return nwLoad(true);
  if (S && route.name === 'news') render();
  // (the settings' section drawn anew only when what it shows changed, and not while a field of it is typed in: the pane
  // keeps where it was scrolled)
  const ssig = JSON.stringify(nwO(NW.j && NW.j.services));
  if (ssig !== NW.ssig && $('#settings') && !$('#settings').hidden && pane === 'addons' && !nwTyping()) { NW.ssig = ssig; drawSettings(); }
}

// ---------- the top ----------
function nwHeadHtml() {
  const ls = nwLetters(), l = nwLetter(), view = route.view || 'issue';
  const chips = ls.length > 1 ? `<nav class="nw-letters" aria-label="${esc(tt('哪一份资讯', 'Which newsletter'))}">${ls.map(x => `<a href="${nwTo(x.id)}" class="${l && x.id === l.id && view !== 'new' ? 'on' : ''}">${nwLine(x.name)}${x.paused === true ? `<small>${tt('暂停', 'paused')}</small>` : ''}</a>`).join('')}</nav>` : '';
  const acts = l && view !== 'new' ? `<span class="nw-acts"><button type="button" class="dk-btn key" data-nw-make="${esc(l.id)}"${NW.j && NW.j.dry ? ' disabled' : ''}>${tt('现在生成', 'Make one now')}</button>
    <a class="dk-btn${view === 'adjust' ? ' on' : ''}" href="${view === 'adjust' ? nwTo(l.id) : nwTo(l.id, '/adjust')}">${view === 'adjust' ? tt('回到这一期', 'Back to the issue') : tt('调整', 'Adjust')}</a>
    ${ls.length < (nwN(nwO(NW.j && NW.j.limits).letters) || 12) ? `<a class="dk-btn" href="#/news/new" title="${esc(tt('再加一份资讯', 'Another newsletter'))}">+</a>` : ''}</span>` : '';
  return `<div class="nw-title"><h1>${tt('资讯', 'News')}</h1>${l && view !== 'new' && ls.length === 1 ? `<span class="nw-of">${nwLine(l.name)}</span>` : ''}</div>${chips}<span class="sp"></span>${acts}`;
}

// (the issues by date to step through: the one before and after, and the row of them)
function nwIssuesHtml(l) {
  const is = nwA(NW.j && NW.j.issues).filter(i => i && nwId(i.id, 'i-')), cur = nwT(nwO(NW.j && NW.j.issue).id);
  if (!is.length) return '';
  const done = is.filter(i => i.state === 'done'), at = done.findIndex(i => i.id === cur);
  const older = at >= 0 ? done[at + 1] : null, newer = at > 0 ? done[at - 1] : null;
  const step = (i, label, cls) => (i ? `<a class="nw-step ${cls}" href="${nwTo(l.id, '/i/' + i.id)}" title="${esc(label)}">${cls === 'prev' ? '‹' : '›'}</a>` : `<span class="nw-step ${cls} off">${cls === 'prev' ? '‹' : '›'}</span>`);
  const mark = { making: tt('在生成', 'being made') };
  return `<nav class="nw-issues" aria-label="${esc(tt('往期', 'Issues'))}">${step(older, tt('前一期', 'The issue before'), 'prev')}<div class="nw-dates">${is.map(i => {
    const st = nwT(i.state), label = `${nwShortDay(i.until) || nwWhen(i.begun)}`;
    const inner = `<b>${esc(label)}</b><small>${st === 'done' ? esc(tt(`第 ${nwN(i.n) || 0} 期`, `No. ${nwN(i.n) || 0}`)) : esc(Object.prototype.hasOwnProperty.call(mark, st) ? mark[st] : '')}</small>`;
    return st === 'done' ? `<a href="${nwTo(l.id, '/i/' + i.id)}" class="${i.id === cur ? 'on' : ''}"${i.id === cur ? ' aria-current="page"' : ''}>${inner}</a>` : `<span class="nw-date-${esc(st)}">${inner}</span>`;
  }).join('')}</div>${step(newer, tt('后一期', 'The issue after'), 'next')}</nav>`;
}

// (a run that failed is no issue, and nothing is said of it where the person can do nothing with it: the clock's own
// miss of a morning, tried again half an hour later. Said: one they asked for by hand, for an hour; and the clock's when
// there is no issue at all, or when it failed four times in a row, which is two days without an issue)
const NW_MISSES = 4;
function nwFailed(latest, shown) {
  if (latest.state !== 'failed' || (nwN(latest.begun) || 0) <= (nwN(shown.begun) || 0)) return false;
  return latest.by === 'hand' ? Date.now() / 1000 - (nwN(latest.ended) || nwN(latest.begun) || 0) < 3600 : !nwId(shown.id, 'i-') || (nwN(latest.misses) || 0) >= NW_MISSES;
}
// (while an issue of this newsletter is made: its steps as they happen; in line; a run that failed, where that is said)
const nwHasFeeds = l => nwA(l.topics).some(t => t && t.on !== false && nwA(t.feeds).length > 0);
function nwRunHtml(l) {
  const j = NW.j || {}, run = nwO(j.run), latest = nwO(j.latest);
  if (run.letter === l.id) {
    const at = NW_STEPS.findIndex(s => s[0] === run.step);
    const shown = NW_STEPS.filter(s => (s[0] !== 'learn' || run.step === 'learn') && (s[0] !== 'feeds' || run.step === 'feeds' || nwHasFeeds(l)) && (s[0] !== 'words' || (l.source !== 'claude' && l.source !== 'codex')));
    return `<section class="nw-run" aria-live="polite"><div class="nw-run-h"><b>${tt('正在生成这一期', 'Making this issue')}</b><span>${nwWhen(run.since)}</span><span class="sp"></span><button type="button" class="dk-btn" data-nw-stop="${esc(l.id)}">${tt('停下', 'Stop')}</button></div>
      <ol class="nw-steps">${shown.map(s => { const k = NW_STEPS.findIndex(x => x[0] === s[0]); const state = k < at ? 'done' : k === at ? 'now' : 'todo'; const c = state === 'todo' ? '' : nwStepCount(s[0], run.counts); return `<li class="${state}"><i></i><span>${tt(s[1], s[2])}</span>${c ? `<small>${esc(c)}</small>` : ''}</li>`; }).join('')}</ol></section>`;
  }
  if (nwA(j.queue).includes(l.id)) return `<section class="nw-run quiet"><b>${tt('在排队：前面那一份做完就轮到它', 'In line: it is made once the one before is done')}</b><button type="button" class="dk-btn" data-nw-stop="${esc(l.id)}">${tt('不做了', 'Cancel')}</button></section>`;
  const note = nwT(j.note);
  if (note) return `<p class="nw-note">${esc(note)}</p>`;
  if (nwFailed(latest, nwO(j.issue))) {
    return `<section class="nw-run bad"><b>${tt('上一次没做成', 'The last one failed')}</b><span class="why">${esc(nwT(latest.why))}</span><button type="button" class="dk-btn" data-nw-make="${esc(l.id)}">${tt('再试一次', 'Try again')}</button></section>`;
  }
  return '';
}

// ---------- the issue ----------
function nwPicHtml(x, big) {
  const src = nwImg(x.image);
  if (src) return `<div class="nw-pic${big ? ' big' : ''}"><img src="${src}" alt="" loading="lazy" decoding="async"></div>`;
  const name = nwT(x.site) || nwT(x.host);
  return `<div class="nw-pic drawn${big ? ' big' : ''}" style="--h:${nwHue(name)}" aria-hidden="true"><span>${esc(nwInitial(name))}</span></div>`;
}
function nwRateHtml(x) {
  const r = nwO(x.rating), id = esc(nwT(x.id)), thumb = nwT(r.thumb), score = nwN(r.score) || 0, open = !!NW.why[x.id];
  const blocked = nwA(nwO(nwLetter()).blocked).includes(nwT(x.host));
  return `<div class="nw-rate" data-nw-item="${id}">
    <button type="button" class="nw-th${thumb === 'up' ? ' on' : ''}" data-nw-thumb="up" aria-pressed="${thumb === 'up'}" title="${esc(tt('赞', 'Up'))}">${tt('赞', 'Up')}</button>
    <button type="button" class="nw-th${thumb === 'down' ? ' on' : ''}" data-nw-thumb="down" aria-pressed="${thumb === 'down'}" title="${esc(tt('踩', 'Down'))}">${tt('踩', 'Down')}</button>
    <span class="nw-score" role="group" aria-label="${esc(tt('打分', 'Score'))}">${[1, 2, 3, 4, 5].map(n => `<button type="button" data-nw-score="${n}" class="${n <= score ? 'on' : ''}" aria-pressed="${n === score}" title="${n}">${n}</button>`).join('')}</span>
    <button type="button" class="nw-more" data-nw-whyopen aria-expanded="${open}">${nwT(r.why) ? tt('理由 ✓', 'Why ✓') : tt('理由', 'Why')}</button>
    ${open ? `<form class="nw-why" data-nw-whyform><input name="why" maxlength="300" value="${esc(nwT(r.why))}" placeholder="${esc(tt('一句话：为什么好或不好（可以不写）', 'A line on why (may be left empty)'))}" aria-label="${esc(tt('理由', 'Why'))}"><button type="submit" class="dk-btn">${tt('记下', 'Keep')}</button>
      <button type="button" class="nw-block${blocked ? ' on' : ''}" data-nw-block="${esc(nwT(x.host))}" data-nw-on="${blocked ? '0' : '1'}">${blocked ? esc(tt(`又可以看 ${dkSee(nwT(x.host))}`, `Let ${dkSee(nwT(x.host))} in again`)) : tt('不看这个来源', 'Not this site')}</button></form>` : ''}</div>`;
}
function nwCardHtml(x, big, k) {
  const href = nwHref(x.url), site = nwT(x.site) || nwT(x.host), when = nwSaid(x.when);
  return `<article class="nw-card${big ? ' big' : ''}" style="--i:${Math.min(k, 12)}">${nwPicHtml(x, big)}<div class="nw-body">
    <div class="nw-meta">${big && nwT(x.topic_name) ? `<span class="topic">${nwLine(x.topic_name)}</span>` : ''}<span class="site">${nwLine(site)}</span>${when ? `<span>${when}</span>` : ''}${x.checked === false ? `<span class="nw-unchecked" title="${esc(tt('链接没打开过（对方拒绝或太慢），内容没核对', 'The page could not be opened (refused or too slow): not checked'))}">${tt('没核对', 'not checked')}</span>` : ''}</div>
    <h3>${href ? `<a href="${href}" target="_blank" rel="noopener noreferrer">${nwLine(x.title)}</a>` : nwLine(x.title)}</h3>
    ${nwT(x.summary) ? `<p class="sum">${esc(nwT(x.summary))}</p>` : ''}
    ${nwT(x.why) ? `<p class="why"><b>${tt('为什么值得看', 'Why it matters')}</b>${esc(nwT(x.why))}</p>` : ''}
    <div class="nw-foot">${href ? `<a class="nw-orig" href="${href}" target="_blank" rel="noopener noreferrer">${tt('看原文', 'Read it')} ↗</a>` : ''}${nwRateHtml(x)}</div></div></article>`;
}
// (what the issue looked through. An issue made before this was kept has none of it, and says nothing)
function nwLookedHtml(i) {
  const k = nwO(nwO(i.took).looked), given = nwN(k.given), taken = nwN(k.taken), found = nwN(k.search) || 0;
  if (given == null || taken == null) return '';
  const feeds = nwA(k.feeds).filter(f => f && typeof f === 'object'), num = v => nwN(v) || 0, sum = w => feeds.reduce((n, f) => n + num(f[w]), 0);
  // (a source two topics have was read once: it counts as one, with what it gave once)
  const sites = new Map();
  for (const f of feeds) sites.set(num(f.site), Math.max(sites.get(num(f.site)) || 0, num(f.fresh)));
  const fresh = [...sites.values()].reduce((n, x) => n + x, 0) + found, size = num(k.size), open = NW.looked === i.id, left = nwT(k.left), again = nwA(k.again).filter(x => typeof x === 'string');
  // (no search was made where there were no words for one)
  const searched = !(nwN(nwO(i.took).searches) === 0), few1 = sites.size === 1 ? 'source' : 'sources';
  const others = nwA(k.others).filter(x => x && typeof x === 'object' && nwT(x.title));
  const where = !feeds.length ? tt('搜索了网页', 'Searched the web')
    : searched ? tt(`看了 ${sites.size} 个固定来源和网页搜索`, `Looked through ${sites.size} fixed ${few1} and the web search`) : tt(`看了 ${sites.size} 个固定来源`, `Looked through ${sites.size} fixed ${few1}`);
  const line = tt(`${where}：新内容 ${fresh} 条，去掉重复、登过和打不开的，${given} 条进入挑选，选了 ${taken} 条。`, `${where}: ${fresh} new, ${given} to choose from without doubles, those carried before and dead links, ${taken} taken.`);
  // (fewer than wanted: why, in the writer's words where it left some out)
  const few = taken < size ? (given > taken ? left || tt('其余候选没有选，写的模型没说原因。', 'The others were not taken; the writer did not say why.') : tt('没有更多没登过的新内容。', 'There was nothing more that is new and was not carried before.')) : '';
  const fault = f => nwT(nwA(f.fault)[LANG === 'en' ? 1 : 0]), many = new Set(feeds.map(f => nwT(f.topic))).size > 1;
  const row = f => `<tr><th scope="row"><span>${nwLine(f.name)}</span>${many ? `<small>${nwLine(f.topic)}</small>` : ''}</th>${fault(f) ? `<td colspan="3" class="bad">${esc(tt('没读到：', 'Not read: ') + fault(f))}</td>` : `<td>${num(f.fresh)}${f.wide === true ? `<small>${tt('近一周', 'last week')}</small>` : ''}</td><td>${num(f.used)}</td><td>${num(f.taken)}</td>`}</tr>`;
  const more = !open ? '' : `<div class="nw-looked-more"><div class="nw-looked-l"><table class="nw-looked-t"><thead><tr><th scope="col">${tt('来源', 'Source')}</th><th scope="col">${tt('新内容', 'New')}</th><th scope="col">${tt('进入挑选', 'To choose from')}</th><th scope="col">${tt('选了', 'Taken')}</th></tr></thead>
      <tbody>${feeds.map(row).join('')}<tr><th scope="row"><span>${tt('网页搜索', 'Web search')}</span></th><td>${found}</td><td>${Math.max(0, given - sum('used'))}</td><td>${Math.max(0, taken - sum('taken'))}</td></tr></tbody></table>
      ${again.length ? `<p class="nw-hint">${esc(tt(`找到的太少，又放宽到一周多找了一遍：${again.map(dkSee).join('、')}`, `Too little was found, so these were looked for once more over a week: ${again.map(dkSee).join(', ')}`))}</p>` : ''}
      ${left && !few ? `<p class="nw-hint">${esc(tt('没选其余的原因：', 'Why the others were left out: ') + left)}</p>` : ''}</div>
      ${others.length ? `<div class="nw-looked-o"><h4>${tt('没选的', 'Not taken')}<small>${others.length}</small></h4><ul>${others.map(x => { const href = nwHref(x.url); return `<li>${href ? `<a href="${href}" target="_blank" rel="noopener noreferrer">${nwLine(x.title)}</a>` : `<span>${nwLine(x.title)}</span>`}<small>${nwLine(nwT(x.via) || nwT(x.host))}</small></li>`; }).join('')}</ul></div>` : ''}</div>`;
  return `<section class="nw-looked"><p>${esc(line)} <button type="button" class="nw-lnk" data-nw-looked="${esc(i.id)}" aria-expanded="${open}">${open ? tt('收起', 'Close') : tt('看看都找了什么', 'See what was found')}</button></p>
    ${few ? `<p class="few">${esc(tt(`这一期 ${taken} 条，没到设定的 ${size} 条：${few}`, `${taken} of at most ${size}: ${few}`))}</p>` : ''}${more}</section>`;
}
function nwIssueHtml() {
  const i = nwO(NW.j && NW.j.issue), l = nwLetter();
  if (!l || !nwId(i.id, 'i-')) return '';
  const items = nwA(i.items).filter(x => x && typeof x === 'object' && typeof x.id === 'string');
  // (the first item of the issue drawn large, on the front; the others by topic, the topics in the order the writer
  // put their first items)
  const first = items[0] || null, all = [];
  for (const x of items) { let g = all.find(g => g.id === nwT(x.topic)); if (!g) all.push(g = { id: nwT(x.topic), name: nwT(x.topic_name), list: [] }); if (x !== first) g.list.push(x); }
  const groups = all.filter(g => g.list.length);
  let k = 1;
  const topic = g => `<section class="nw-topic"><h3 class="nw-topic-h">${nwLine(g.name || tt('其他', 'Other'))}</h3><div class="nw-cards">${g.list.map(x => `<div class="nw-slot">${nwCardHtml(x, false, k++)}</div>`).join('')}</div></section>`;
  const took = nwO(i.took), n = (v, zh, en) => (nwN(v) != null ? esc(tt(`${v} ${zh}`, `${v} ${en}`)) : '');
  // (a topic nothing came for is named: an issue of two topics with the cards of one leaves the person guessing)
  const none = nwA(took.none_for).filter(x => typeof x === 'string');
  const wordless = nwT(nwA(took.words_fault)[LANG === 'en' ? 1 : 0]);
  const failed = [nwN(took.searches_failed) > 0 ? tt(`${took.searches_failed} 次搜索没成功`, `${took.searches_failed} ${took.searches_failed === 1 ? 'search' : 'searches'} failed`) : '', nwT(nwA(took.search_fault)[LANG === 'en' ? 1 : 0])].filter(Boolean);
  const foot = [none.length ? `<span class="warn">${esc(tt(`没找到新内容：${none.join('、')}`, `Nothing new found: ${none.join(', ')}`))}</span>` : '', n(took.searches, '次搜索', took.searches === 1 ? 'search' : 'searches'), n(took.calls, '次问模型', took.calls === 1 ? 'model call' : 'model calls'), failed.length ? `<span class="warn">${esc(failed.join(tt('：', ': ')))}</span>` : '', wordless ? `<span class="warn">${esc(wordless)}</span>` : '', n(took.pages, '个网页', took.pages === 1 ? 'page fetched' : 'pages fetched'), n(took.pictures, '张图片', took.pictures === 1 ? 'picture' : 'pictures'), nwN(took.secs) != null ? esc(tt(`${Math.round(took.secs)} 秒`, `${Math.round(took.secs)} s`)) : '', nwN(took.ratings) != null ? esc(tt(`参考了 ${took.ratings} 个打分`, `made with ${took.ratings} ratings`)) : '', nwN(took.learned_at) > 0 ? esc(tt(`「它学到的」写于 ${agoT(took.learned_at)}`, `“what it learned” of ${agoT(took.learned_at)}`)) : ''].filter(Boolean);
  return `<article class="nw-issue"><div class="nw-front${first ? '' : ' alone'}"><header class="nw-mast"><div class="nw-mast-l"><span class="nw-name">${nwLine(l.name)}</span><span class="nw-date">${esc(nwDay(i.until))}</span><span class="nw-no">${esc(tt(`第 ${nwN(i.n) || 0} 期`, `Issue ${nwN(i.n) || 0}`))}</span></div>
      <h2>${nwLine(i.title)}</h2>${nwT(i.lead) ? `<p class="nw-lead">${esc(nwT(i.lead))}</p>` : ''}</header>${first ? `<div class="nw-hero">${nwCardHtml(first, true, 0)}</div>` : ''}</div>
    ${groups.length ? `<div class="nw-topics">${groups.map(topic).join('')}</div>` : ''}
    ${nwLookedHtml(i)}${foot.length ? `<footer class="nw-took">${foot.join(' · ')}</footer>` : ''}${nwIssueSendHtml(l, i)}</article>`;
}

// ---------- sending: the issue's foot, 调整's section ----------
const NW_KINDS = [['email', '邮件', 'Email'], ['sms', '短信', 'SMS']];
const nwKindWord = k => (k === 'sms' ? tt('短信', 'SMS') : tt('邮件', 'email'));
const nwSigned = () => nwO(NW.j && NW.j.services).signed === true;
const nwSendSvcs = () => nwA(nwO(nwO(NW.j && NW.j.services).send).list).filter(s => s && typeof s === 'object' && typeof s.id === 'string');
const nwSendSvc = id => nwSendSvcs().find(s => s.id === id) || null;
const nwSendReady = s => !!s && s.usable === true && s.trusted === true && (s.key !== true || s.key_set === true) && (s.account !== true || s.account_set === true) && (s.from !== true || s.from_set === true);
const nwOwn = (o, k) => Object.prototype.hasOwnProperty.call(o, k);
// (what became of one sending: handed to the service or why not, never that it arrived: nothing here can know that.
// One that may have been taken, a connection made and no clear answer, is said as that and never as 「没交给」: that
// is what a person sends again on, and it would be a second copy)
function nwSentHtml(x) {
  const name = dkSee(nwT(x.name) || nwT(x.service)), n = nwN(x.count) || 0, st = nwT(x.state);
  const by = { clock: tt('定时', 'by the clock'), hand: tt('手动', 'by hand'), test: tt('测试', 'a test') };
  const what = { sent: tt(`已交给 ${name}`, `Handed to ${name}`), partly: tt(`一部分交给了 ${name}`, `Partly handed to ${name}`), sending: tt(`正在交给 ${name}`, `Being handed to ${name}`), skipped: tt('没有发', 'Not sent'), maybe: tt(`可能已交给 ${name}`, `May have been handed to ${name}`) };
  const cls = nwOwn(what, st) ? st : 'failed';
  const said = [nwKindWord(nwT(x.kind)), tt(`${n} 个收件人`, `${n} recipient${n === 1 ? '' : 's'}`), nwOwn(by, nwT(x.by)) ? by[nwT(x.by)] : ''].filter(Boolean).join(' · ');
  const fails = nwA(x.results).filter(r => r && typeof r === 'object' && r.ok !== true && nwT(r.why));
  return `<li class="nw-sent-${cls}"><span class="w">${esc(nwOwn(what, st) ? what[st] : tt(`没交给 ${name}`, `Not handed to ${name}`))}</span><small>${esc(said)}</small><small>${nwWhen(x.begun)}</small>${nwT(x.why) ? `<span class="why">${esc(nwT(x.why))}</span>` : ''}${fails.length > 1 || (fails.length === 1 && nwT(fails[0].why) !== nwT(x.why)) ? `<ul>${fails.map(r => `<li><b>${nwLine(r.to)}</b> ${esc(nwT(r.why))}</li>`).join('')}</ul>` : ''}</li>`;
}
// (by the issue's foot, signed in only: 发送这一期, which first names to whom and through what and asks once more; under
// it what became of the issue's sendings)
// (the bar that asks names the recipients as they were when it opened: once the sending is set again, in another
// tab say, it closes and that issue's foot says so; a yes would otherwise go to recipients drawn into it meanwhile.
// It is one newsletter's: on another one it is closed, and nothing is said)
const nwSendAt = () => nwN(nwO(nwO(nwLetter()).send).at);
function nwConfirmCheck() {
  const l = nwLetter();
  if (!l || l.id !== NW.confirmLetter) { NW.confirm = ''; NW.confirmGone = ''; return; }
  if (NW.confirm && NW.confirmAt !== nwSendAt()) { NW.confirmGone = NW.confirm; NW.confirm = ''; }
}
function nwIssueSendHtml(l, i) {
  if (!nwSigned()) return '';
  const s = nwO(l.send), list = nwA(i.sendings).filter(x => x && typeof x === 'object'), j = NW.j || {};
  let bar = '';
  if (s.on === true) {
    if (NW.confirm === i.id) {
      const parts = NW_KINDS.map(([k]) => {
        const w = nwO(s[k]), to = nwA(w.to).map(nwT).filter(Boolean), svc = nwSendSvc(nwT(w.service));
        return nwT(w.service) && to.length ? `${to.map(dkSee).join(tt('、', ', '))}${tt('（', ' (')}${dkSee(nwT(svc && svc.name) || nwT(w.service))}${tt('）', ')')}` : '';
      }).filter(Boolean);
      const before = list.some(x => ['sent', 'partly', 'maybe', 'sending'].includes(nwT(x.state)));
      bar = `<div class="nw-sendbar ask" role="group" aria-label="${esc(tt('发送这一期', 'Send this issue'))}"><span class="to">${esc(tt(`把这一期发给 ${parts.join('；')}？`, `Send this issue to ${parts.join('; ')}?`))}</span>${before ? `<span class="again">${tt('这一期已经交出去过，或者可能已经交出去：再发，收件人会再收到一份。', 'This issue was handed over before, or may have been: sent again, the recipients get one more copy.')}</span>` : ''}<span class="nw-acts"><button type="button" class="dk-btn key" data-nw-sendgo="${esc(i.id)}">${tt('发送', 'Send')}</button><button type="button" class="dk-btn" data-nw-sendno>${tt('不发了', 'Not now')}</button></span></div>`;
    } else {
      const off = j.sending === true || j.dry === true;
      bar = `<div class="nw-sendbar"><button type="button" class="dk-btn" data-nw-send="${esc(i.id)}"${off ? ' disabled' : ''}>${tt('发送这一期', 'Send this issue')}</button>${j.sending === true ? `<span class="nw-hint">${tt('正在发送……', 'Being sent…')}</span>` : j.dry === true ? `<span class="nw-hint">${tt('这是试用的 Sturnus：什么都不发。', 'This is a Sturnus to try things on: nothing is sent.')}</span>` : NW.confirmGone === i.id ? `<span class="nw-hint">${tt('发送设置刚改过，没有发：再点一次，看现在发给谁。', 'The sending was just changed, and nothing was sent: press again to see whom it goes to now.')}</span>` : ''}</div>`;
    }
  }
  return bar + (list.length ? `<ul class="nw-sent">${list.map(nwSentHtml).join('')}</ul>` : '');
}
// (调整's sending as typed: made from the newsletter's when 调整 opens, kept until it is saved or left)
function nwSendFormOf(l) {
  if (NW.sform && NW.sformOf === l.id) return NW.sform;
  const s = nwO(l.send), way = k => { const w = nwO(s[k]); return { service: nwT(w.service), to: nwA(w.to).map(nwT).filter(Boolean).join('\n') }; };
  NW.sform = { email: way('email'), sms: way('sms'), when: ['off', 'clock', 'hand'].includes(s.when) ? s.when : 'off', link: s.link === true };
  NW.sformOf = l.id;
  return NW.sform;
}
function nwSendHtml(l) {
  const j = NW.j || {}, s = nwO(l.send);
  if (!nwSigned()) {
    const n = (nwN(s.email) || 0) + (nwN(s.sms) || 0);
    return `<section class="nw-sec nw-send"><h3>${tt('发送', 'Sending')}</h3><p class="nw-hint">${esc(tt('发送在这台机器上登录了的浏览器里设置。', 'Sending is set in a browser signed in on this machine.') + (s.on === true ? tt(`现在会发给 ${n} 个收件人。`, ` It goes to ${n} recipient${n === 1 ? '' : 's'} now.`) : ''))}</p></section>`;
  }
  const f = nwSendFormOf(l), svcs = nwSendSvcs(), most = nwN(nwO(j.limits).recipients) || 5, hour = nwN(nwO(j.limits).sends_an_hour) || 4;
  const kind = ([k, zh, en]) => {
    const saved = nwO(s[k]), canTest = !!nwT(saved.service) && nwA(saved.to).length > 0, chosen = nwSendSvc(f[k].service);
    return `<div class="nw-sendk"><div class="nw-grid">
      <label class="nw-f"><span>${esc(tt(`${zh}用哪个服务`, `${en} through`))}</span><select data-nw-sf="${k}.service"><option value="">${tt('不发', 'None')}</option>${svcs.filter(x => x.kind === k).map(x => `<option value="${esc(nwT(x.id))}"${f[k].service === x.id ? ' selected' : ''}>${nwLine(nwT(x.name) || x.id)}${nwSendReady(x) ? '' : esc(tt('（还不能用）', ' (not usable yet)'))}</option>`).join('')}</select></label>
      <label class="nw-f wide"><span>${esc(tt(`收件人（一行一个，最多 ${most} 个）`, `Recipients (one a line, ${most} at most)`))}</span><textarea data-nw-sf="${k}.to" rows="2" placeholder="${esc(k === 'sms' ? '+12025550123' : 'you@your-domain.example')}">${esc(f[k].to)}</textarea></label></div>
      ${chosen && !nwSendReady(chosen) ? `<p class="nw-fault">${tt('这个服务还不能用：在 设置 → 程序和插件 → 资讯 里把它设好。', 'This service is not usable yet: set it up under Settings → Program & plugins → News.')}</p>` : ''}
      ${canTest ? `<button type="button" class="nw-lnk" data-nw-stest="${k}"${j.dry === true || j.sending === true ? ' disabled' : ''}>${esc(tt(`发一条测试${zh}`, `Send a test ${k === 'sms' ? 'SMS' : 'email'}`))}</button>` : ''}</div>`;
  };
  const tests = nwA(j.send_tests).filter(x => x && typeof x === 'object');
  const whens = [['off', '不发', 'Not at all'], ['clock', '定时生成后就发', 'As soon as one is made by the clock'], ['hand', '只在我点「发送这一期」时', 'Only when I press “Send this issue”']];
  return `<section class="nw-sec nw-send"><h3>${tt('发送', 'Sending')}</h3>
    <form class="nw-sendf" data-nw-sendform>${NW_KINDS.map(kind).join('')}
    <div class="nw-when"><span class="nw-lab">${tt('什么时候发', 'When')}</span><span class="seg">${whens.map(([v, zh, en]) => `<button type="button" data-nw-swhen="${v}" class="${f.when === v ? 'on' : ''}">${tt(zh, en)}</button>`).join('')}</span></div>
    <label class="nw-sw"><input type="checkbox" data-nw-sf="link"${f.link ? ' checked' : ''}><span>${tt('带上回到这一期的链接（可以去打分）', 'Put in a link back to the issue (to rate it)')}</span></label>
    <p class="nw-hint">${tt('链接里有这台机器在私有网络上的名字，发送服务也会看到它。', 'The link holds this machine’s name on the private network, and the send service sees it.')}</p>
    <p class="nw-hint">${esc(tt(`一小时最多发 ${hour} 次（邮件、短信各算一次）。交给服务以后有没有送到，这里看不到。`, `${hour} sendings an hour at most (email and SMS count one each). Whether a message arrived once handed to the service, nothing here can tell.`))}</p>
    <div class="nw-row"><button type="submit" class="dk-btn key">${tt('保存发送设置', 'Save sending')}</button></div></form>
    ${tests.length ? `<h4>${tt('最近的测试', 'Recent tests')}</h4><ul class="nw-sent">${tests.map(nwSentHtml).join('')}</ul>` : ''}</section>`;
}

// ---------- nothing yet: the first newsletter ----------
function nwFirst() {
  if (!NW.first) NW.first = { name: '', topics: [{ name: '', want: '' }, { name: '', want: '' }], at: '07:30' };
  return NW.first;
}
function nwFirstHtml(more) {
  const f = nwFirst();
  return `<section class="nw-first">${more ? `<h2>${tt('再加一份资讯', 'Another newsletter')}</h2>` : `<h2>${tt('还没有资讯', 'No newsletter yet')}</h2><p>${tt('定几个你关心的主题，Sturnus 每天按时去找新消息、查过链接、写成一份，配上图片。你给每一条打分，下一期就照着改。', 'Name a few topics you care about: each day Sturnus finds what is new, checks the links and writes it up with pictures. Rate each item, and the next issue follows your ratings.')}</p>`}
    <form class="nw-first-f" data-nw-firstform>
      <label class="nw-f"><span>${tt('名字', 'Name')}</span><input name="name" maxlength="60" value="${esc(f.name)}" placeholder="${esc(tt('比如：每日 AI 动态', 'e.g. Daily AI digest'))}" required></label>
      ${f.topics.map((t, k) => `<div class="nw-f2"><label class="nw-f"><span>${esc(tt(`主题 ${k + 1}`, `Topic ${k + 1}`))}</span><input name="t${k}" maxlength="60" value="${esc(t.name)}" placeholder="${esc(k === 0 ? tt('比如：Rust 新版本', 'e.g. Rust releases') : tt('可以不填', 'optional'))}"${k === 0 ? ' required' : ''}></label><label class="nw-f wide"><span>${tt('想看什么', 'What you want of it')}</span><input name="w${k}" maxlength="300" value="${esc(t.want)}" placeholder="${esc(tt('一句话，可以不写', 'a line, optional'))}"></label></div>`).join('')}
      ${f.topics.length < 3 ? `<button type="button" class="nw-lnk" data-nw-firstmore>${tt('再加一个主题', 'One more topic')}</button>` : ''}
      <label class="nw-f short"><span>${tt('每天几点', 'Each day at')}</span><input name="at" type="time" value="${esc(f.at)}" required></label>
      <div class="nw-row"><button type="submit" class="dk-btn key">${tt('建好', 'Make it')}</button><span class="nw-hint">${tt('用 Claude Code 自带的搜索，一期 8 条；都可以在「调整」里改。', 'It searches with Claude Code’s own search, 8 items an issue; all of it can be changed under Adjust.')}</span></div>
    </form></section>`;
}

// ---------- 调整: the newsletter's settings ----------
// (the form as typed: made from the newsletter when 调整 opens, kept until it is saved or left)
const nwFeedsOf = t => nwA(t.feeds).filter(f => f && typeof f === 'object').map(f => ({ url: nwT(f.url), name: nwT(f.name) }));
function nwFormOf(l) {
  if (NW.form && NW.formOf === l.id) return NW.form;
  const w = nwO(l.when);
  NW.form = {
    id: l.id, name: nwT(l.name), lang: nwT(l.lang) === 'en' ? 'en' : 'zh', kind: ['day', 'week', 'hand'].includes(w.kind) ? w.kind : 'hand',
    at: /^\d{2}:\d{2}$/.test(nwT(w.at)) ? nwT(w.at) : '07:30', days: nwA(w.days).filter(d => Number.isInteger(d)), paused: l.paused === true,
    size: nwN(l.size) || 8, source: nwT(l.source) || 'claude', wish: nwT(l.wish),
    topics: nwA(l.topics).filter(t => t && typeof t === 'object').map(t => ({ id: nwT(t.id), name: nwT(t.name), want: nwT(t.want), words: nwA(t.words).map(nwT).join('\n'), deck: nwA(t.deck_words).map(nwT), feeds: nwFeedsOf(t), feedsWas: JSON.stringify(nwFeedsOf(t)), feedUrl: '', feedBusy: false, on: t.on !== false, weight: nwN(t.weight) || 0, rated: nwN(t.rated) || 0, avg: nwN(t.avg) || 0 })),
  };
  NW.formOf = l.id;
  return NW.form;
}
// (feeds many a person wants, a press away: their names and addresses)
const NW_FEEDS = [['Show HN', 'https://news.ycombinator.com/showrss'], ['Product Hunt', 'https://www.producthunt.com/feed'], ['V2EX 分享创造', 'https://www.v2ex.com/feed/create.xml'], ['少数派', 'https://sspai.com/feed']];
// (a topic's fixed sources. A reader not signed in is told their names, and changes none)
function nwFeedsHtml(t, k) {
  const signed = nwSigned(), most = nwN(nwO(NW.j && NW.j.limits).feeds) || 8;
  if (!signed && !t.feeds.length) return '';
  const rest = NW_FEEDS.map((f, n) => [...f, n]).filter(f => !t.feeds.some(x => x.url === f[1]));
  return `<div class="nw-feeds"><span class="nw-lab">${tt('固定来源（每次都直接读，和搜索结果一起挑）', 'Fixed sources (read every time, chosen from beside what the search finds)')}</span>
    ${t.feeds.length ? `<ul class="nw-sitelist">${t.feeds.map((f, n) => `<li><span class="h">${nwLine(f.name || f.url)}</span>${signed ? `<span class="u">${nwLine(f.url)}</span><button type="button" class="nw-lnk" data-nw-feeddrop="${n}" data-nw-t="${k}">${tt('去掉', 'Remove')}</button>` : ''}</li>`).join('')}</ul>` : ''}
    ${!signed ? '' : t.feeds.length >= most ? `<p class="nw-hint">${esc(tt(`一个主题最多 ${most} 个。`, `${most} a topic at most.`))}</p>` : `<div class="nw-feedadd"><input data-nw-tf="feedUrl" data-nw-t="${k}" maxlength="2000" value="${esc(t.feedUrl)}" placeholder="${esc(tt('网站或 RSS 的地址', 'The address of a site or its feed'))}" aria-label="${esc(tt('网站或 RSS 的地址', 'The address of a site or its feed'))}" autocomplete="off" spellcheck="false"><button type="button" class="dk-btn" data-nw-feedadd="${k}"${t.feedBusy ? ' disabled' : ''}>${t.feedBusy ? tt('在读……', 'Reading…') : tt('加上', 'Add')}</button></div>
    ${rest.length ? `<p class="nw-hint nw-common"><span>${tt('常用的：', 'Common ones:')}</span>${rest.map(f => `<button type="button" class="nw-lnk" data-nw-feedcommon="${f[2]}" data-nw-t="${k}"${t.feedBusy ? ' disabled' : ''}>${esc(f[0])}</button>`).join('')}</p>` : ''}`}</div>`;
}
// (an address read by the deck first; what it holds is a feed of the topic T then, by NAME where one is given. It is kept
// with the form. Whether it is there now; SAVING: the form is being saved, and nothing is said of that)
function nwFeedAdd(t, url, name, saving) {
  if (!t || (NW.form && NW.form.posting)) return Promise.resolve(false);
  if (t.feedBusy) return t.feedJob;
  if (!url.trim()) { toast(tt('先写一个网站或 RSS 的地址', 'Type the address of a site or its feed first'), false); return Promise.resolve(false); }
  return (t.feedJob = nwFeedRead(t, url.trim(), name, saving));
}
// (the field of a topic's new source as it stands on the page)
function nwFeedField(t) {
  const box = $('#nwBody'), k = NW.form ? NW.form.topics.indexOf(t) : -1;
  return (box && [...box.querySelectorAll('[data-nw-tf]')].find(el => el.dataset.nwTf === 'feedUrl' && Number(el.dataset.nwT) === k)) || null;
}
async function nwFeedRead(t, url, name, saving) {
  const form = NW.form;
  t.feedBusy = true; NW.sig = ''; render();
  const j = await nwAct({ do: 'feed_look', url }, true), f = nwO(j && j.feed), at = nwT(f.url), ok = !!(j && j.ok && at);
  t.feedBusy = false;
  // (left, saved, or the topic taken away meanwhile: there is nothing to add it to)
  if (NW.form !== form || !form.topics.includes(t)) return false;
  // (what was typed while it was read stays, in this field too)
  nwFormRead();
  if (ok) {
    const had = t.feeds.some(x => x.url === at), as = name || nwT(f.name) || at;
    if (!had) t.feeds.push({ url: at, name: as });
    // (emptied where it stands too: a field that is written in holds the redrawing back, and what stands there is read
    // again with every change of the form)
    if (!name && t.feedUrl.trim() === url) { t.feedUrl = ''; const el = nwFeedField(t); if (el) el.value = ''; }
    // (said where the form is looked at: another page may be open by now)
    if (!saving && !form.saving && route.view === 'adjust') toast(had ? tt('这个来源已经有了', 'This source is there already') : tt(`读到了「${dkSee(as)}」，近一周 ${nwN(f.week) || 0} 条。点「保存」后生效`, `“${dkSee(as)}” was read: ${nwN(f.week) || 0} of the last week. Save to keep it`), true);
  } else form.unread = (form.unread || 0) + 1;
  NW.sig = ''; render();
  return ok;
}
// (before the form is kept: as long as a source is being read it is waited for, and an address typed and not added yet is
// added. Whether the form can be kept: not where one of them could not be read, which has been said, nor where the form
// was left meanwhile)
async function nwFeedsReady(form) {
  const unread = form.unread || 0;
  for (;;) {
    if (NW.form !== form || (form.unread || 0) !== unread) return false;
    const busy = form.topics.find(t => t.feedBusy), typed = nwSigned() && form.topics.find(t => t.feedUrl.trim());
    if (busy) await busy.feedJob;
    else if (typed) await nwFeedAdd(typed, typed.feedUrl, '', true);
    else return true;
  }
}
// (the form kept: once at a time, however often the button is pressed. While it is on its way nothing of it can be
// changed: the form closes when it is kept, and what was changed meanwhile would be lost)
async function nwFormSave() {
  const form = NW.form;
  if (!form || form.saving) return;
  form.saving = true; NW.sig = ''; render();
  const hold = on => { form.posting = on; const el = $('#nwBody [data-nw-adjust]'); if (el) el.inert = on; };
  let j = null;
  if (await nwFeedsReady(form)) { hold(true); j = await nwAct(nwFormBody(form)); hold(false); }
  form.saving = false;
  if (NW.form !== form) return;
  if (j && j.ok) { NW.form = null; NW.formOf = ''; NW.open = {}; if (route.name === 'news' && route.view === 'adjust') location.hash = nwTo(j.id || route.l); nwLoad(true); } else { nwFormRead(); NW.sig = ''; render(); }
}
function nwTopicHtml(t, k) {
  const open = !!NW.open[k], weight = t.weight > 0 ? `+${t.weight}` : `${t.weight}`;
  const lim = nwO(NW.j && NW.j.limits), wm = nwN(lim.weight) || 2;
  return `<div class="nw-tp${open ? ' open' : ''}${t.on ? '' : ' off'}">
    <div class="nw-tp-l"><button type="button" class="nw-tp-name" data-nw-topen="${k}" aria-expanded="${open}">${nwLine(t.name || tt('（没有名字）', '(no name)'))}</button>
      <span class="nw-tp-rated">${t.rated ? esc(tt(`${t.rated} 条打过分，平均 ${t.avg}`, `${t.rated} rated, average ${t.avg}`)) : esc(tt('还没打分', 'not rated yet'))}${t.feeds.length ? esc(tt(` · ${t.feeds.length} 个固定来源`, ` · ${t.feeds.length} fixed ${t.feeds.length === 1 ? 'source' : 'sources'}`)) : ''}</span><span class="sp"></span>
      <span class="nw-weight" role="group" aria-label="${esc(tt('多一点还是少一点', 'More or less of it'))}"><button type="button" data-nw-weight="${k}" data-nw-by="-1"${t.weight <= -wm ? ' disabled' : ''} title="${esc(tt('少一点', 'Less'))}">−</button><b>${esc(weight)}</b><button type="button" data-nw-weight="${k}" data-nw-by="1"${t.weight >= wm ? ' disabled' : ''} title="${esc(tt('多一点', 'More'))}">+</button></span>
      <label class="nw-sw"><input type="checkbox" data-nw-tf="on" data-nw-t="${k}"${t.on ? ' checked' : ''}><span>${tt('打开', 'On')}</span></label></div>
    ${open ? `<div class="nw-tp-f"><label class="nw-f"><span>${tt('名字', 'Name')}</span><input data-nw-tf="name" data-nw-t="${k}" maxlength="60" value="${esc(t.name)}"></label>
      <label class="nw-f wide"><span>${tt('想看什么（一句话）', 'What you want of it (a line)')}</span><input data-nw-tf="want" data-nw-t="${k}" maxlength="300" value="${esc(t.want)}"></label>
      <label class="nw-f wide"><span>${tt('搜索词（一行一组，最多 3 行；不写就用下面 Sturnus 写的）', 'Search words (a line each, 3 at most; left empty, those Sturnus wrote below)')}</span><textarea data-nw-tf="words" data-nw-t="${k}" rows="3">${esc(t.words)}</textarea></label>
      ${t.deck.length ? `<p class="nw-hint">${tt('Sturnus 写的搜索词：', 'Search words Sturnus wrote: ')}${t.deck.map(w => `<code>${nwLine(w)}</code>`).join(' ')}</p>` : ''}
      ${nwFeedsHtml(t, k)}
      <button type="button" class="nw-lnk danger" data-nw-tdrop="${k}">${tt('去掉这个主题', 'Remove this topic')}</button></div>` : ''}</div>`;
}
function nwLearnedHtml(l) {
  const le = nwO(l.learned), before = nwO(l.learned_before), busy = l.learning === true;
  return `<section class="nw-learned"><h3>${tt('它学到的', 'What it has learned')}</h3>
    ${nwT(le.text) ? `<p class="nw-ltext">${esc(nwT(le.text))}</p><p class="nw-hint">${esc(tt(`从 ${nwN(le.from) || 0} 个打分总结，${nwN(le.at) > 0 ? agoT(le.at) : ''}`, `From ${nwN(le.from) || 0} ratings, ${nwN(le.at) > 0 ? agoT(le.at) : ''}`))}</p>` : `<p class="nw-hint">${tt('还没有。打过 5 个分以后，下一期生成前会自己总结一次。', 'Nothing yet. Once five items are rated, it is written before the next issue.')}</p>`}
    <p class="nw-hint">${tt('这是模型按你的打分写的；你自己的话写在「写法和取舍」里，模型不会改它。', 'A model writes this from your ratings; your own words go in “How to write and choose”, which no model changes.')}</p>
    <div class="nw-row"><button type="button" class="dk-btn" data-nw-learn${busy || (NW.j && NW.j.dry) ? ' disabled' : ''}>${busy ? tt('在总结……', 'Writing…') : tt('重新总结', 'Write it anew')}</button>${nwT(before.text) ? `<button type="button" class="dk-btn" data-nw-learnback title="${esc(nwT(before.text))}">${tt('换回之前的', 'Put back the one before')}</button>` : ''}${nwT(le.text) ? `<button type="button" class="dk-btn" data-nw-learnclear>${tt('清掉', 'Clear')}</button>` : ''}</div></section>`;
}
// ---------- 调整's 模型: who writes, and the models the agents' own searches run on (the same for every newsletter) ----------
// (what Codex is, said where it is chosen: as the writer, or as a newsletter's search)
const nwCodexNote = () => esc(tt('Codex 的命令行自带工具：Sturnus 把它关在一个读不到你的文件、连不了网络的沙箱里运行；每次调用要多用 1–6 万 token。', 'Codex’s command line comes with tools: Sturnus runs it in a sandbox where it reads none of your files and reaches no network; each call uses 10,000 to 60,000 tokens more.'));
const NW_WRITERS = [['deck', '简报模型', 'The briefing model'], ['claude', 'Claude Code', 'Claude Code'], ['codex', 'Codex', 'Codex'], ['api', 'API 地址', 'An API address']];
const nwHostOf = u => nwT(u).replace(/^https?:\/\//, '').split('/')[0];
// (the form as typed, made from what the deck answered when it is pulled open)
function nwModelsFormOf(sv) {
  if (NW.mform) return NW.mform;
  const wr = nwO(sv.writer), src = nwT(wr.source);
  NW.mform = {
    source: wr.unread !== true && ['claude', 'codex', 'api'].includes(src) ? src : 'deck',
    claude: src === 'claude' && nwT(wr.model) ? nwT(wr.model) : 'sonnet', codex: src === 'codex' ? nwT(wr.model) : '',
    url: src === 'api' ? nwT(wr.url) : '', model: src === 'api' ? nwT(wr.model) : '',
    search: nwT(sv.search_model) || 'sonnet', xsearch: nwT(sv.codex_model),
  };
  return NW.mform;
}
// (Claude Code's models as the deck offers them: the newest of a family says so and which that is now, and each version
// by its own name. One set earlier that the list has no more stays as it is. Where the newest wants a newer Claude Code
// than the one here, or that is not known, from which on it is that is said: an older one takes the name for an older one)
function nwClaudes(sv, v) {
  const ids = nwA(sv.models).filter(m => typeof m === 'string');
  return v && !ids.includes(v) ? [v, ...ids] : ids;
}
function nwClaudeName(sv, id) {
  const all = nwO(sv.names), m = Object.prototype.hasOwnProperty.call(all, id) ? nwO(all[id]) : {}, name = nwT(m.name), now = nwT(m.now_name).replace(name, '').trim();
  if (!name) return id;
  const needs = nwT(m.needs), here = nwT(nwO(nwA(S.agents).find(a => nwO(a).kind === 'claude')).version), sure = !needs || (here && !verNewer(needs, here));
  return m.alias !== true ? name : now && !sure ? tt(`${name} 最新版（Claude Code ${needs} 起是 ${now}）`, `newest ${name} (${now} from Claude Code ${needs} on)`) : now ? tt(`${name} 最新版（${now}）`, `newest ${name} (${now})`) : tt(`${name} 最新版`, `newest ${name}`);
}
// (who writes, in a few words)
function nwWriterWords(sv) {
  const wr = nwO(sv.writer), src = nwT(wr.source), m = nwT(wr.model);
  if (wr.unread === true) return tt('设成了这个版本读不懂的：重新选一个', 'set to one this version does not read: choose again');
  if (src === 'claude') return `Claude Code · ${nwClaudeName(sv, m)}`;
  if (src === 'codex') return `Codex · ${m || tt('它自己默认的模型', 'its own default model')}`;
  if (src === 'api') return `${m} · ${nwHostOf(wr.url)}`;
  return tt(`简报模型（${nwT(sv.briefing)}）`, `The briefing model (${nwT(sv.briefing)})`);
}
function nwModelsHtml() {
  const sv = nwO(NW.j && NW.j.services);
  if (!nwSigned()) return `<section class="nw-sec nw-models"><h3>${tt('模型', 'Models')}</h3><p class="nw-hint">${tt('谁来写、自带的搜索用哪个模型，在这台机器上登录了的浏览器里设置。', 'Who writes, and the models the agents’ own searches run on, are set in a browser signed in on this machine.')}</p></section>`;
  const wr = nwO(sv.writer), codexHere = sv.codex === true, xs = nwT(sv.codex_model);
  const showCodex = codexHere || !!xs || nwT(wr.source) === 'codex';
  const head = `<h3>${tt('模型', 'Models')}<small>${tt('所有资讯共用', 'for every newsletter')}</small></h3>`;
  if (!NW.mopen) {
    const row = (k, v) => `<div><dt>${esc(k)}</dt><dd>${esc(dkSee(v))}</dd></div>`;
    return `<section class="nw-sec nw-models">${head}<dl class="nw-mlist">${row(tt('谁来写', 'Who writes'), nwWriterWords(sv))}${row(tt('Claude Code 自带的搜索', 'Claude Code’s own search'), nwClaudeName(sv, nwT(sv.search_model)))}${showCodex ? row(tt('Codex 自带的搜索', 'Codex’s own search'), xs || tt('它自己默认的模型', 'its own default model')) : ''}</dl>
      ${wr.unread === true ? `<p class="nw-fault">${tt('写的模型设成了这个版本读不懂的，或者是 pi：生成前会停下。', 'The writer is set to one this version does not read, or to pi: issues stop before they begin.')}</p>` : ''}
      ${nwT(wr.source) === 'codex' ? `<p class="nw-hint">${nwCodexNote()}</p>` : ''}
      <div class="nw-row"><button type="button" class="dk-btn" data-nw-mopen>${tt('改', 'Change')}</button></div></section>`;
  }
  const f = nwModelsFormOf(sv), opt = v => nwClaudes(sv, v).map(m => `<option value="${esc(m)}"${m === v ? ' selected' : ''}>${esc(nwClaudeName(sv, m))}</option>`).join('');
  const own = { placeholder: tt('空着就用它自己默认的', 'empty: its own default'), attrs: 'maxlength="80" autocomplete="off" spellcheck="false"' };
  const saved = nwT(wr.source) === 'api', keySet = sv.writer_key_set === true;
  const fields = {
    deck: `<p class="nw-hint">${esc(tt(`用 设置 → 助手与模型 里给简报选的模型：${nwT(sv.briefing)}。它得是碰不到这台机器的模型（Claude Code、Codex 或一个 API 地址的模型，不能是 pi）。`, `The briefing model chosen under Settings → Assistant & models: ${nwT(sv.briefing)}. It must be one that can do nothing on this machine (Claude Code, Codex or a model at an address; not pi).`))}</p>`,
    claude: `<label class="nw-f short"><span>${tt('Claude Code 的模型', 'Claude Code’s model')}</span><select data-nw-mf="claude">${opt(f.claude)}</select></label><p class="nw-hint">${tt('不带任何工具、不带你的设置运行；用你的 Claude 额度。', 'Run with no tools and none of your settings; it uses your Claude allowance.')}</p>`,
    codex: `<label class="nw-f"><span>${tt('Codex 的模型', 'Codex’s model')}</span><input data-nw-mf="codex" ${own.attrs} value="${esc(f.codex)}" placeholder="${esc(own.placeholder)}"></label><p class="nw-hint">${nwCodexNote()}</p>${codexHere ? '' : `<p class="nw-fault">${tt('这台机器上没找到 codex：选它，生成时会失败。', 'codex is not found on this machine: with it chosen, an issue fails.')}</p>`}`,
    api: `<div class="nw-grid"><label class="nw-f wide"><span>${tt('地址', 'Address')}</span><input data-nw-mf="url" maxlength="300" autocomplete="off" spellcheck="false" value="${esc(f.url)}" placeholder="https://…"></label>
        <label class="nw-f"><span>${tt('模型', 'Model')}</span><input data-nw-mf="model" ${own.attrs} value="${esc(f.model)}" placeholder="vendor/model"></label></div>
      <div class="nw-row"><button type="button" class="nw-lnk" data-nw-openrouter>OpenRouter</button><span class="nw-hint">${tt('填上 OpenRouter 的地址；模型照 OpenRouter 的写法填，比如 openai/gpt-5.2。', 'Fills in OpenRouter’s address; the model as OpenRouter writes it, such as openai/gpt-5.2.')}</span></div>
      <div class="nw-mkey"><span class="k">${tt('密钥', 'Key')}${tt('：', ': ')}${saved && keySet ? `<em class="ok">${tt('已设好', 'set')}</em>` : `<em>${tt('还没设', 'not set')}</em>`}</span><input type="password" name="key" data-nw-mf="key" autocomplete="new-password" value="${esc(NW.mkey)}" placeholder="${esc(saved && keySet ? tt('换一个', 'replace it') : tt('贴在这里', 'paste it here'))}" aria-label="${esc(tt('密钥', 'Key'))}">${saved && keySet ? `<button type="button" class="dk-btn" data-nw-mkeydrop>${tt('删掉密钥', 'Remove the key')}</button>` : ''}</div>
      <p class="nw-hint">${tt('密钥只发到这个地址，不显示出来；地址换到别的网站或端口，或者改由别的来写，它就删掉。', 'The key is sent to this address only and never shown; it is dropped when the address moves to another site or port, or another writer is chosen.')}</p>`,
  };
  return `<section class="nw-sec nw-models">${head}<form class="nw-mform" data-nw-mform>
    <div class="nw-when"><span class="nw-lab">${tt('谁来写', 'Who writes')}</span><span class="seg">${NW_WRITERS.filter(([v]) => v !== 'codex' || codexHere || f.source === 'codex' || nwT(wr.source) === 'codex').map(([v, zh, en]) => `<button type="button" data-nw-msrc="${v}" class="${f.source === v ? 'on' : ''}">${tt(zh, en)}</button>`).join('')}</span></div>
    ${fields[Object.prototype.hasOwnProperty.call(fields, f.source) ? f.source : 'deck']}
    <div class="nw-grid"><label class="nw-f"><span>${tt('Claude Code 自带的搜索用', 'Claude Code’s own search runs on')}</span><select data-nw-mf="search">${opt(f.search)}</select></label>
      ${showCodex ? `<label class="nw-f"><span>${tt('Codex 自带的搜索用', 'Codex’s own search runs on')}</span><input data-nw-mf="xsearch" ${own.attrs} value="${esc(f.xsearch)}" placeholder="${esc(own.placeholder)}"></label>` : ''}</div>
    <div class="nw-row"><button type="submit" class="dk-btn key">${tt('保存模型', 'Save the models')}</button><button type="button" class="dk-btn" data-nw-mclose>${tt('不改了', 'Leave it')}</button></div></form></section>`;
}
function nwAdjustHtml() {
  const l = nwLetter();
  if (!l) return '';
  const f = nwFormOf(l), lim = nwO(NW.j && NW.j.limits), svc = nwA(nwO(NW.j && NW.j.services).list).filter(s => s && typeof s === 'object' && typeof s.id === 'string');
  const lo = Math.max(1, Math.min(nwN(nwA(lim.size)[0]) || 3, 50)), hi = Math.max(lo, Math.min(nwN(nwA(lim.size)[1]) || 20, 50));
  const sizes = []; for (let n = lo; n <= hi; n++) sizes.push(n);
  const sites = nwA(l.sites).filter(s => s && typeof s === 'object'), blocked = nwA(l.blocked).filter(b => typeof b === 'string');
  // (Codex's own search where Codex is on this machine, or where this newsletter already has it)
  const codexHere = nwO(NW.j && NW.j.services).codex === true;
  const sources = [['claude', tt('Claude Code 自带的搜索（用你的 Claude 额度，不用密钥）', 'Claude Code’s own search (your Claude allowance, no key)')],
    ...(codexHere || f.source === 'codex' ? [['codex', tt('Codex 自带的搜索（用你的 Codex 额度，不用密钥）', 'Codex’s own search (your Codex allowance, no key)') + (codexHere ? '' : tt('（这台机器上没找到 codex）', ' (codex is not found on this machine)'))]] : []),
    ...svc.map(s => [s.id, `${dkSee(nwT(s.name))}${s.usable === true && s.trusted === true && (s.key !== true || s.key_set === true) ? '' : tt('（还不能用）', ' (not usable yet)')}`])];
  return `<div class="nw-adj"><form class="nw-adjust" data-nw-adjust${f.posting ? ' inert' : ''}>
    <section class="nw-sec"><h3>${tt('这份资讯', 'This newsletter')}</h3><div class="nw-grid">
      <label class="nw-f"><span>${tt('名字', 'Name')}</span><input data-nw-ff="name" maxlength="60" value="${esc(f.name)}"></label>
      <label class="nw-f"><span>${tt('用什么语言写', 'Written in')}</span><select data-nw-ff="lang">${[['zh', '中文'], ['en', 'English']].map(([v, n]) => `<option value="${v}"${f.lang === v ? ' selected' : ''}>${n}</option>`).join('')}</select></label>
      <label class="nw-f"><span>${tt('一期几条', 'Items an issue')}</span><select data-nw-ff="size">${sizes.map(n => `<option value="${n}"${f.size === n ? ' selected' : ''}>${n}</option>`).join('')}</select></label>
      <label class="nw-f wide"><span>${tt('从哪里找', 'Where items come from')}</span><select data-nw-ff="source">${sources.map(([v, n]) => `<option value="${esc(v)}"${f.source === v ? ' selected' : ''}>${esc(n)}</option>`).join('')}</select></label></div>
      ${f.source === 'codex' ? `<p class="nw-hint">${nwCodexNote()}</p>` : ''}
      <div class="nw-when"><span class="nw-lab">${tt('什么时候', 'When')}</span><span class="seg">${[['day', tt('每天', 'Every day')], ['week', tt('每周', 'Every week')], ['hand', tt('只手动', 'By hand')]].map(([v, n]) => `<button type="button" data-nw-kind="${v}" class="${f.kind === v ? 'on' : ''}">${n}</button>`).join('')}</span>
        ${f.kind === 'week' ? `<span class="seg days">${NW_DAYS.map(([d, zh, en]) => `<button type="button" data-nw-day="${d}" class="${f.days.includes(d) ? 'on' : ''}">${tt(zh, en)}</button>`).join('')}</span>` : ''}
        ${f.kind !== 'hand' ? `<input type="time" data-nw-ff="at" value="${esc(f.at)}" aria-label="${esc(tt('几点', 'At'))}"><span class="nw-hint">${tt('按这台机器的时间', 'by this machine’s clock')}</span>` : ''}
        <label class="nw-sw"><input type="checkbox" data-nw-ff="paused"${f.paused ? ' checked' : ''}><span>${tt('暂停', 'Paused')}</span></label></div></section>
    <section class="nw-sec"><h3>${tt('主题', 'Topics')}<small>${esc(tt(`${f.topics.length}/${nwN(lim.topics) || 12}`, `${f.topics.length} of ${nwN(lim.topics) || 12}`))}</small></h3>
      <p class="nw-hint">${tt('「+」「−」决定一个主题大概分到几条；点名字展开改它。', '“+” and “−” set about how many items a topic gets; open one by its name to change it.')}</p>
      <div class="nw-tps">${f.topics.map(nwTopicHtml).join('')}</div>
      ${f.topics.length < (nwN(lim.topics) || 12) ? `<button type="button" class="nw-lnk" data-nw-tadd>${tt('加一个主题', 'Add a topic')}</button>` : ''}</section>
    <section class="nw-sec"><h3>${tt('写法和取舍', 'How to write and choose')}</h3><p class="nw-hint">${tt('你自己对写的人说的话，每一期都会照着做，比如「不要融资新闻」「讲清楚原理，别炒作」「论文一天最多一篇」。', 'Your own standing words to the writer, followed each issue: “no funding news”, “explain the mechanism, skip the hype”, “one paper a day at most”.')}</p>
      <textarea data-nw-ff="wish" rows="4" maxlength="2000">${esc(f.wish)}</textarea></section>
    <div class="nw-row nw-save"><button type="submit" class="dk-btn key"${f.saving ? ' disabled' : ''}>${tt('保存', 'Save')}</button><a class="dk-btn" href="${nwTo(l.id)}" data-nw-cancel>${tt('不改了', 'Leave it')}</a><span class="sp"></span><button type="button" class="nw-lnk danger" data-nw-drop="${esc(l.id)}">${tt('删掉这份资讯', 'Remove this newsletter')}</button></div>
  </form>
  <aside class="nw-adj-side">${nwLearnedHtml(l)}${nwModelsHtml()}${nwSendHtml(l)}
  <section class="nw-sec nw-sites"><h3>${tt('来源', 'Sites')}</h3>
    ${sites.length ? `<ul class="nw-sitelist">${sites.map(s => `<li><span class="h">${nwLine(s.host)}</span><span>${esc(tt(`${nwN(s.n) || 0} 个打分，平均 ${nwN(s.avg) || 0}`, `${nwN(s.n) || 0} ratings, average ${nwN(s.avg) || 0}`))}</span>${s.how === 'less' ? `<em class="less">${tt('少用', 'used less')}</em>` : s.how === 'liked' ? `<em class="liked">${tt('喜欢', 'liked')}</em>` : ''}</li>`).join('')}</ul>` : `<p class="nw-hint">${tt('一个网站打过 3 个分以后列在这里：平均 2 分以下的少用，4 分以上的多用。', 'A site is listed here once 3 of its items are rated: an average of 2 or less is used less, of 4 or more liked.')}</p>`}
    ${blocked.length ? `<h4>${tt('不看的来源', 'Sites left out')}</h4><ul class="nw-sitelist">${blocked.map(b => `<li><span class="h">${nwLine(b)}</span><button type="button" class="nw-lnk" data-nw-block="${esc(b)}" data-nw-on="0">${tt('又可以看', 'Let it in again')}</button></li>`).join('')}</ul>` : ''}</section></aside></div>`;
}

// ---------- the page ----------
function nwBodyHtml() {
  const j = NW.j, view = route.view || 'issue';
  if (!j) return `<div class="dk-wait">${tt('读取中……', 'Loading…')}</div>`;
  const ls = nwLetters(), l = nwLetter();
  const dry = j.dry === true ? `<p class="nw-note">${tt('这是试用的 Sturnus：不搜索、不取网页、不问模型，「现在生成」不会做任何事。', 'This is a Sturnus to try things on: nothing is searched, fetched or asked, and “Make one now” does nothing.')}</p>` : '';
  if (view === 'new' || !ls.length || !l) return dry + nwFirstHtml(ls.length > 0);
  if (view === 'adjust') return dry + nwAdjustHtml();
  const issue = nwIssueHtml();
  const none = issue ? '' : `<div class="nw-none"><b>${tt('还没有做好的一期', 'No issue made yet')}</b><p>${esc(tt(`${nwWhenWords(l.when)}。也可以现在就生成一期。`, `${nwWhenWords(l.when)}. You can also make one now.`))}</p></div>`;
  return dry + nwIssuesHtml(l) + nwRunHtml(l) + (issue || none);
}
function nwBuild() {
  NW.sig = '';
  $('#view').innerHTML = dkFrame(`<div class="nw-page"><div class="dk-panel nw-root" id="nw"><header class="nw-head"></header><div id="nwBody"><div class="dk-wait">${tt('读取中……', 'Loading…')}</div></div></div></div>`);
  nwLoad(true);
}
// (what the person types is not drawn over: the page waits until they leave the field)
const nwTyping = () => { const a = typeof document !== 'undefined' ? document.activeElement : null; return !!(a && a.closest && a.closest('#nw, .nw-svc') && /^(INPUT|TEXTAREA|SELECT)$/.test(a.tagName)); };
function nwDraw() {
  if (typeof dkLoad === 'function') dkLoad();
  const el = $('#nw'), j = NW.j;
  nwLoad();
  if (!el || !j) return;
  if (NW.of !== nwQ() && route.view !== 'new') return;
  nwConfirmCheck();
  const sig = JSON.stringify([j.letters, j.letter, j.issues, j.issue, j.latest, j.run, j.queue, j.note, j.dry, j.sending, j.send_tests, nwO(j.services).send, ['writer', 'writer_key_set', 'briefing', 'codex', 'codex_model', 'search_model', 'models'].map(k => nwO(j.services)[k]), NW.mopen, nwSigned(), route.view, route.l, route.i, NW.form, NW.sform, NW.confirm, NW.looked, NW.confirmGone, NW.open, NW.why, NW.first && route.view, LANG, phone(), Math.floor(Date.now() / 60000)]);
  if (sig === NW.sig) return;
  if (nwTyping() || underPress()) { NW.redraw = true; return; }
  NW.sig = sig; NW.redraw = false;
  el.querySelector('.nw-head').innerHTML = nwHeadHtml();
  const top = el.scrollTop;
  $('#nwBody').innerHTML = nwBodyHtml();
  el.scrollTop = top;
}
window.build = function () { NW2.build(); if (route.name === 'news') nwBuild(); };
window.render = function () { NW2.render(); if (!S) return; if (route.name === 'news') nwDraw(); };
document.addEventListener('focusout', () => setTimeout(() => { if (NW.redraw && !nwTyping() && route.name === 'news') nwDraw(); }, 0));

// ---------- under its row in 设置 → 程序和插件: the searching model and the search services ----------
function nwServicesHtml() {
  const j = NW.j;
  if (!j) { nwLoad(true); return `<div class="nw-svc"><span class="hint">${tt('读取中……', 'Loading…')}</span></div>`; }
  const sv = nwO(j.services), signed = sv.signed === true, dis = signed ? '' : ' disabled';
  const list = nwA(sv.list).filter(s => s && typeof s === 'object' && typeof s.id === 'string');
  const keyIn = { header: ['请求头里', 'a header'], query: ['地址的查询串里', 'the address’s query'], body: ['请求体里', 'the body'] };
  const what = { q: tt('搜索词', 'the search words'), n: tt('要几条', 'how many'), fresh: tt('多新', 'how recent'), since: tt('从哪天起', 'the first day'), lang: tt('语言', 'the language'), key: tt('密钥', 'the key'), model: tt('模型的名字', 'the model’s name') };
  const row = s => {
    const sends = nwO(s.sends), faults = nwA(s.faults).filter(f => typeof f === 'string'), id = esc(nwT(s.id));
    const ready = s.usable === true && s.trusted === true && (s.key !== true || s.key_set === true);
    const place = `${nwT(sends.method)} ${nwT(sends.scheme)}://${nwT(sends.host)}${nwT(sends.path)}`;
    return `<div class="nw-sv${ready ? ' ready' : ''}"><div class="nw-sv-h"><b>${nwLine(s.name || s.id)}</b><code>${nwLine(s.id)}</code><small>${s.own === true ? tt('你自己的文件', 'your own file') : tt('随程序带的', 'shipped')}</small><em class="${ready ? 'ok' : ''}">${ready ? tt('能用', 'usable') : faults.length ? tt('文件有错', 'file has faults') : s.trusted !== true ? tt('还没打开', 'not switched on') : tt('还没设密钥', 'no key yet')}</em>${nwHref(s.docs) ? `<a href="${nwHref(s.docs)}" target="_blank" rel="noopener noreferrer">${tt('文档', 'docs')}</a>` : ''}</div>
      ${nwT(s.about) ? `<p class="hint">${esc(LANG !== 'en' && nwT(s.about_zh) ? nwT(s.about_zh) : nwT(s.about))}</p>` : ''}
      ${faults.length ? `<p class="nw-fault">${faults.map(f => esc(f)).join(tt('；', '; '))}</p>` : ''}
      ${s.own === true ? `<p class="hint nw-sends">${esc(tt(`发到 ${place}，带上：${nwA(sends.what).map(w => Object.prototype.hasOwnProperty.call(what, w) ? what[w] : '').filter(Boolean).join('、')}`, `Sends to ${place}, with ${nwA(sends.what).map(w => Object.prototype.hasOwnProperty.call(what, w) ? what[w] : '').filter(Boolean).join(', ')}`))}${Object.prototype.hasOwnProperty.call(keyIn, nwT(sends.key_in)) ? esc(tt(`；密钥放在${keyIn[nwT(sends.key_in)][0]}`, `; the key goes in ${keyIn[nwT(sends.key_in)][1]}`)) : ''}${nwT(s.path) ? ` <code>${nwLine(s.path)}</code>` : ''}</p>
        ${s.shadows === true ? `<p class="nw-fault">${tt('这个文件和随程序带的一个服务同名：打开以后它顶替那个服务，为那个服务设的密钥会发到上面这个地址。', 'This file has the id of a shipped service: switched on, it stands in that service’s place, and the key set for that service is sent to the address above.')}</p>` : ''}
        <label class="nw-sw"><input type="checkbox" data-nw-trust="${id}" data-nw-sha="${esc(nwT(s.sha))}"${s.trusted === true ? ' checked' : ''}${faults.length ? ' disabled' : dis}><span>${s.trusted === true ? tt('打开着：生成时可以用它', 'On: issues may use it') : tt('看过上面它发到哪里，再打开（文件一改就会关掉）', 'Switch it on once you have seen where it sends (any change to the file switches it off)')}</span></label>` : ''}
      ${s.key === true ? `<form class="nw-key" data-nw-keyform="${id}"><span class="k">${nwLine(nwT(s.key_label) || tt('密钥', 'Key'))}${tt('：', ': ')}${s.key_set === true ? `<em class="ok">${tt('已设好', 'set')}</em>` : `<em>${tt('还没设', 'not set')}</em>`}</span><input type="password" name="key" autocomplete="new-password" placeholder="${esc(s.key_set === true ? tt('换一个', 'replace it') : tt('贴在这里', 'paste it here'))}" aria-label="${esc(nwT(s.key_label) || 'key')}"${dis}><button type="submit" class="btn"${dis}>${tt('保存', 'Save')}</button>${s.key_set === true ? `<button type="button" class="btn" data-nw-keydrop="${id}"${dis}>${tt('删掉', 'Remove')}</button>` : ''}</form>` : ''}
      ${s.model && typeof s.model === 'object' && !Array.isArray(s.model) ? (md => `<form class="nw-key" data-nw-smodelform="${id}"><span class="k">${nwLine(tt(nwT(md.label_zh) || nwT(md.label), nwT(md.label)) || tt('模型', 'Model'))}${tt('：', ': ')}</span><input type="text" name="model" maxlength="80" autocomplete="off" spellcheck="false" value="${esc(nwT(md.chosen))}" placeholder="${esc(nwT(md.default))}" aria-label="${esc(nwT(md.label) || 'model')}"${dis}><button type="submit" class="btn"${dis}>${tt('保存', 'Save')}</button></form>`)(nwO(s.model)) : ''}</div>`;
  };
  return `<div class="nw-svc">
    ${signed ? '' : `<p class="nw-fault">${tt('密钥、自己的搜索文件和模型只能在登录了的浏览器里改。', 'Keys, your own search files and the models are changed only in a signed-in browser.')}</p>`}
    <p class="hint">${tt('谁来写、自带的搜索用哪个模型：在一份资讯的「调整 → 模型」里设，所有资讯共用。', 'Who writes, and the models the agents’ own searches run on: under a newsletter’s Adjust → Models, the same for every newsletter.')}</p>
    <div class="nw-svs">${list.map(row).join('')}</div>
    <p class="hint">${esc(tt(`加一个搜索服务就是在 ${nwT(sv.own_at)} 里放一个文件（格式见 docs/news.md）。`, `A search service more is a file in ${nwT(sv.own_at)} (the format is in docs/news.md).`))}</p>
    ${nwT(sv.own_fault) ? `<p class="nw-fault">${esc(nwT(sv.own_fault))}</p>` : ''}${nwA(sv.skipped).length ? `<p class="nw-fault">${tt('没读的文件：', 'Files not read: ')}${nwA(sv.skipped).filter(s => typeof s === 'string').map(nwLine).join(', ')}</p>` : ''}
    ${nwSendSvcsHtml(sv, signed)}</div>`;
}
// (the send services, under the search services: each as a search service is shown, with its key, its account where
// its file has one, and what it sends from; an own file's switch beside where it sends)
function nwSendSvcsHtml(sv, signed) {
  const sd = nwO(sv.send), dis = signed ? '' : ' disabled';
  const list = nwA(sd.list).filter(s => s && typeof s === 'object' && typeof s.id === 'string');
  const what = { to: tt('收件人', 'the recipient'), from: tt('发件人', 'the sender'), subject: tt('标题', 'the subject'), html: tt('正文（HTML）', 'the body (HTML)'), text: tt('正文', 'the text'), once: tt('每条消息一次性的编号', 'an id made once for each message'), key: tt('密钥', 'the key'), account: tt('账号', 'the account') };
  const keyIn = { header: ['请求头里', 'a header'], auth: ['HTTP Basic 里', 'HTTP Basic'] };
  const row = s => {
    const sends = nwO(s.sends), faults = nwA(s.faults).filter(f => typeof f === 'string'), id = esc(nwT(s.id));
    const ready = nwSendReady(s);
    const state = ready ? tt('能用', 'usable') : faults.length ? tt('文件有错', 'file has faults') : s.trusted !== true ? tt('还没打开', 'not switched on') : s.key === true && s.key_set !== true ? tt('还没设密钥', 'no key yet') : s.account === true && s.account_set !== true ? tt('还没设账号', 'no account yet') : tt('还没填发件人', 'no sender yet');
    const place = `${nwT(sends.method)} ${nwT(sends.scheme)}://${nwT(sends.host)}${nwT(sends.path)}`;
    const secret = (field, label, set, form, drop, kind) => `<form class="nw-key" data-${form}="${id}"><span class="k">${nwLine(label)}${tt('：', ': ')}${set ? `<em class="ok">${tt('已设好', 'set')}</em>` : `<em>${tt('还没设', 'not set')}</em>`}</span><input type="${kind}" name="${field}" autocomplete="${kind === 'password' ? 'new-password' : 'off'}" spellcheck="false" placeholder="${esc(set ? tt('换一个', 'replace it') : tt('贴在这里', 'paste it here'))}" aria-label="${esc(label)}"${dis}><button type="submit" class="btn"${dis}>${tt('保存', 'Save')}</button>${set ? `<button type="button" class="btn" data-${drop}="${id}"${dis}>${tt('删掉', 'Remove')}</button>` : ''}</form>`;
    return `<div class="nw-sv${ready ? ' ready' : ''}"><div class="nw-sv-h"><b>${nwLine(s.name || s.id)}</b><code>${nwLine(s.id)}</code><small>${esc(nwKindWord(nwT(s.kind)))} · ${s.own === true ? tt('你自己的文件', 'your own file') : tt('随程序带的', 'shipped')}</small><em class="${ready ? 'ok' : ''}">${state}</em>${nwHref(s.docs) ? `<a href="${nwHref(s.docs)}" target="_blank" rel="noopener noreferrer">${tt('文档', 'docs')}</a>` : ''}</div>
      ${nwT(s.about) ? `<p class="hint">${esc(LANG !== 'en' && nwT(s.about_zh) ? nwT(s.about_zh) : nwT(s.about))}</p>` : ''}
      ${faults.length ? `<p class="nw-fault">${faults.map(f => esc(f)).join(tt('；', '; '))}</p>` : ''}
      ${s.own === true ? `<p class="hint nw-sends">${esc(tt(`发到 ${place}，带上：${nwA(sends.what).map(w => (nwOwn(what, w) ? what[w] : '')).filter(Boolean).join('、')}`, `Sends to ${place}, with ${nwA(sends.what).map(w => (nwOwn(what, w) ? what[w] : '')).filter(Boolean).join(', ')}`))}${nwOwn(keyIn, nwT(sends.key_in)) ? esc(tt(`；密钥放在${keyIn[nwT(sends.key_in)][0]}`, `; the key goes in ${keyIn[nwT(sends.key_in)][1]}`)) : ''}${nwT(s.path) ? ` <code>${nwLine(s.path)}</code>` : ''}</p>
        ${nwA(sends.written).length ? `<p class="hint">${esc(tt(`每个请求的全部内容，共 ${nwA(sends.written).length} 项（{{…}} 是发的时候填进去的）。先看文件自己写的值，比如另一个收件人、一个回调地址：`, `All a request is made of, ${nwA(sends.written).length} lines ({{…}} is filled in when it is sent). Look first at the values the file writes out itself: another recipient, say, or an address to call back:`))}</p><ul class="nw-written">${nwA(sends.written).filter(f => typeof f === 'string').map(f => `<li><code>${nwLine(f)}</code></li>`).join('')}</ul>` : ''}
        ${s.shadows === true ? `<p class="nw-fault">${tt('这个文件和随程序带的一个服务同名：打开以后它顶替那个服务，为那个服务设的密钥和账号会发到上面这个地址。', 'This file has the id of a shipped service: switched on, it stands in that service’s place, and the key and account set for that service are sent to the address above.')}</p>` : ''}
        <label class="nw-sw"><input type="checkbox" data-nw-strust="${id}" data-nw-sha="${esc(nwT(s.sha))}"${s.trusted === true ? ' checked' : ''}${faults.length ? ' disabled' : dis}><span>${s.trusted === true ? tt('打开着：可以用它发送', 'On: issues may be sent by it') : tt('看过上面它发到哪里、带上什么，再打开（文件一改就会关掉）', 'Switch it on once you have seen where it sends and what with (any change to the file switches it off)')}</span></label>` : ''}
      ${s.key === true ? secret('key', nwT(s.key_label) || tt('密钥', 'Key'), s.key_set === true, 'nw-skeyform', 'nw-skeydrop', 'password') : ''}
      ${s.account === true ? secret('account', nwT(s.account_label) || tt('账号', 'Account'), s.account_set === true, 'nw-sacctform', 'nw-sacctdrop', 'text') : ''}
      ${s.from === true ? `<form class="nw-key" data-nw-sfromform="${id}"><span class="k">${nwLine(nwT(s.from_label) && nwT(s.from_label) !== 'From' ? nwT(s.from_label) : nwT(s.kind) === 'sms' ? tt('发信号码', 'From (a number)') : tt('发件人', 'From'))}${tt('：', ': ')}</span><input type="text" name="from" maxlength="200" autocomplete="off" spellcheck="false" value="${esc(nwT(s.from_value))}" placeholder="${esc(nwT(s.from_hint))}" aria-label="${esc(nwT(s.from_label) || 'from')}"${dis}><button type="submit" class="btn"${dis}>${tt('保存', 'Save')}</button></form>` : ''}</div>`;
  };
  return `<h4 class="nw-svc-h">${tt('发送服务', 'Send services')}</h4>
    <p class="hint">${tt('把一期资讯发成邮件或短信用的服务。发出去的是这一期的内容和收件人；邮件里的图片按原来的地址显示，打开邮件时会去问那些网站。', 'The services an issue is sent through by email or SMS. What goes to one is the issue’s content and the recipients; the pictures in an email are shown by their original addresses, so opening it asks those sites.')}</p>
    <div class="nw-svs">${list.map(row).join('')}</div>
    <p class="hint">${esc(tt(`加一个发送服务就是在 ${nwT(sd.own_at)} 里放一个文件（格式见 docs/news.md）。没有 SMTP：用一个 HTTP 的邮件服务。`, `A send service more is a file in ${nwT(sd.own_at)} (the format is in docs/news.md). There is no SMTP: use a mail service over HTTP.`))}</p>
    ${nwT(sd.own_fault) ? `<p class="nw-fault">${esc(nwT(sd.own_fault))}</p>` : ''}${nwA(sd.skipped).length ? `<p class="nw-fault">${tt('没读的文件：', 'Files not read: ')}${nwA(sd.skipped).filter(s => typeof s === 'string').map(nwLine).join(', ')}</p>` : ''}`;
}
DKPLUG.rows.news = nwServicesHtml;

// ---------- what the person does ----------
async function nwAct(body, quiet) {
  let j = null;
  try { j = await api('news', body); } catch {}
  if (!j) { toast(tt('没连上 sturnus 服务', 'Could not reach Sturnus'), false); return null; }
  if (!quiet || !j.ok) toast(j.msg || '', !!j.ok);
  return j;
}
// (an item of the issue as drawn, by its id)
const nwItem = id => nwA(nwO(NW.j && NW.j.issue).items).find(x => x && x.id === id) || null;
// (a rating as it now stands sent, shown at once; put back as it was when the deck refused it)
async function nwRate(id, change) {
  const x = nwItem(id);
  if (!x) return;
  const was = x.rating ? { ...x.rating } : null, r = { thumb: '', score: 0, why: '', ...nwO(x.rating) };
  Object.assign(r, change);
  x.rating = r.thumb || r.score || r.why ? r : null;
  NW.sig = ''; render();
  const j = await nwAct({ do: 'rate', item: id, thumb: r.thumb, score: r.score, why: r.why }, true);
  if (!j || !j.ok) { x.rating = was; NW.sig = ''; render(); return; }
  nwLoad(true);
}
const nwFormRead = () => {
  const f = NW.form, box = $('#nwBody');
  if (!f || !box) return;
  for (const el of box.querySelectorAll('[data-nw-ff]')) { const k = el.dataset.nwFf; f[k] = el.type === 'checkbox' ? el.checked : k === 'size' ? Number(el.value) : el.value; }
  for (const el of box.querySelectorAll('[data-nw-tf]')) { const t = f.topics[Number(el.dataset.nwT)]; if (t) t[el.dataset.nwTf] = el.type === 'checkbox' ? el.checked : el.value; }
};
// (a topic's sources are sent where they were changed here: else a form open since before another window added one would
// take it away again)
const nwFormBody = f => ({ do: 'letter_set', id: f.id, name: f.name, lang: f.lang, size: f.size, source: f.source, wish: f.wish, paused: f.paused,
  when: f.kind === 'hand' ? { kind: 'hand' } : { kind: f.kind, at: f.at, days: f.days },
  topics: f.topics.map(t => ({ id: t.id || undefined, name: t.name, want: t.want, words: t.words, feeds: nwSigned() && JSON.stringify(t.feeds) !== t.feedsWas ? t.feeds : undefined, on: t.on, weight: t.weight })) });
document.addEventListener('click', async e => {
  const q = s => e.target.closest && e.target.closest(s);
  let el;
  if ((el = q('[data-nw-make]'))) { el.disabled = true; const j = await nwAct({ do: 'make', letter: el.dataset.nwMake }); if (j && j.ok) nwLoad(true); el.disabled = false; return; }
  if ((el = q('[data-nw-stop]'))) { await nwAct({ do: 'stop', letter: el.dataset.nwStop }); return void nwLoad(true); }
  if ((el = q('[data-nw-thumb]'))) { const id = el.closest('[data-nw-item]').dataset.nwItem, x = nwItem(id), th = el.dataset.nwThumb; return void nwRate(id, { thumb: nwT(nwO(x && x.rating).thumb) === th ? '' : th }); }
  if ((el = q('[data-nw-score]'))) { const id = el.closest('[data-nw-item]').dataset.nwItem, x = nwItem(id), n = Number(el.dataset.nwScore); return void nwRate(id, { score: nwN(nwO(x && x.rating).score) === n ? 0 : n }); }
  if ((el = q('[data-nw-whyopen]'))) { const id = el.closest('[data-nw-item]').dataset.nwItem; NW.why[id] = !NW.why[id]; NW.sig = ''; render(); const i = $('#nwBody [data-nw-whyform] input'); if (i && NW.why[id]) i.focus(); return; }
  if ((el = q('[data-nw-block]'))) {
    const l = nwLetter(); if (!l) return;
    const j = await nwAct({ do: 'block', letter: l.id, host: el.dataset.nwBlock, on: el.dataset.nwOn === '1' });
    if (j && j.ok) nwLoad(true); return;
  }
  // (调整)
  if ((el = q('[data-nw-topen]'))) { nwFormRead(); const k = el.dataset.nwTopen; NW.open[k] = !NW.open[k]; NW.sig = ''; return void render(); }
  if ((el = q('[data-nw-weight]'))) {
    nwFormRead();
    const t = NW.form && NW.form.topics[Number(el.dataset.nwWeight)], by = Number(el.dataset.nwBy), wm = nwN(nwO(NW.j && NW.j.limits).weight) || 2;
    if (!t) return;
    t.weight = Math.max(-wm, Math.min(wm, t.weight + by)); NW.sig = ''; render();
    // (a topic already kept is moved at once; a new one with the form)
    if (t.id) { const j = await nwAct({ do: 'weight', letter: NW.form.id, topic: t.id, by }, true); if (j && j.ok) nwLoad(true); }
    return;
  }
  if ((el = q('[data-nw-tadd]'))) { nwFormRead(); NW.form.topics.push({ id: '', name: '', want: '', words: '', deck: [], feeds: [], feedsWas: '[]', feedUrl: '', feedBusy: false, on: true, weight: 0, rated: 0, avg: 0 }); NW.open[NW.form.topics.length - 1] = true; NW.sig = ''; return void render(); }
  if ((el = q('[data-nw-looked]'))) { NW.looked = NW.looked === el.dataset.nwLooked ? '' : el.dataset.nwLooked; NW.sig = ''; return void render(); }
  if ((el = q('[data-nw-feedadd]'))) { nwFormRead(); const t = NW.form && NW.form.topics[Number(el.dataset.nwFeedadd)]; return void nwFeedAdd(t, t ? t.feedUrl : ''); }
  if ((el = q('[data-nw-feedcommon]'))) { nwFormRead(); const f = NW_FEEDS[Number(el.dataset.nwFeedcommon)]; if (f) nwFeedAdd(NW.form && NW.form.topics[Number(el.dataset.nwT)], f[1], f[0]); return; }
  if ((el = q('[data-nw-feeddrop]'))) { nwFormRead(); const t = NW.form && NW.form.topics[Number(el.dataset.nwT)]; if (t) t.feeds.splice(Number(el.dataset.nwFeeddrop), 1); NW.sig = ''; return void render(); }
  if ((el = q('[data-nw-tdrop]'))) { nwFormRead(); NW.form.topics.splice(Number(el.dataset.nwTdrop), 1); NW.open = {}; NW.sig = ''; return void render(); }
  if ((el = q('[data-nw-kind]'))) { nwFormRead(); NW.form.kind = el.dataset.nwKind; if (NW.form.kind === 'week' && !NW.form.days.length) NW.form.days = [1]; NW.sig = ''; return void render(); }
  if ((el = q('[data-nw-day]'))) { nwFormRead(); const d = Number(el.dataset.nwDay), ds = NW.form.days; NW.form.days = ds.includes(d) ? ds.filter(x => x !== d) : [...ds, d].sort(); NW.sig = ''; return void render(); }
  if ((el = q('[data-nw-cancel]'))) { NW.form = null; NW.formOf = ''; NW.open = {}; NW.sform = null; NW.sformOf = ''; NW.mopen = false; NW.mform = null; NW.mkey = ''; return; }
  // (模型: pulled open and closed; who writes; OpenRouter's address; the key taken away)
  if ((el = q('[data-nw-mopen]'))) { NW.mopen = true; NW.mform = null; NW.sig = ''; return void render(); }
  if ((el = q('[data-nw-mclose]'))) { NW.mopen = false; NW.mform = null; NW.mkey = ''; NW.sig = ''; return void render(); }
  if ((el = q('[data-nw-msrc]'))) { nwModelsRead(); nwModelsFormOf(nwO(NW.j && NW.j.services)).source = el.dataset.nwMsrc; NW.sig = ''; return void render(); }
  if ((el = q('[data-nw-openrouter]'))) {
    nwModelsRead();
    const u = nwT(nwO(NW.j && NW.j.services).openrouter);
    if (/^https:\/\/[^\s"'<>`\\]+$/.test(u)) nwModelsFormOf(nwO(NW.j && NW.j.services)).url = u;
    NW.sig = ''; return void render();
  }
  if ((el = q('[data-nw-mkeydrop]'))) { const j = await nwAct({ do: 'writer_key_drop' }); if (j && j.ok) await nwLoad(true); return; }
  if ((el = q('[data-nw-drop]'))) {
    if (!confirm(tt('删掉这份资讯？它的每一期和打分都会删掉。', 'Remove this newsletter? Its issues and ratings go with it.'))) return;
    const j = await nwAct({ do: 'letter_drop', id: el.dataset.nwDrop });
    if (j && j.ok) { NW.form = null; NW.formOf = ''; location.hash = '#/news'; nwLoad(true); }
    return;
  }
  if ((el = q('[data-nw-learn]'))) { const l = nwLetter(); if (l) { el.disabled = true; const j = await nwAct({ do: 'learn', letter: l.id }); if (j && j.ok) nwLoad(true); } return; }
  if ((el = q('[data-nw-learnback]')) || (el = q('[data-nw-learnclear]'))) { const l = nwLetter(); if (l) { const j = await nwAct({ do: el.dataset.nwLearnclear !== undefined ? 'learned_clear' : 'learned_back', letter: l.id }); if (j && j.ok) nwLoad(true); } return; }
  // (the short form: one more topic)
  if ((el = q('[data-nw-firstmore]'))) { const f = nwFirst(); nwFirstRead(); if (f.topics.length < 3) f.topics.push({ name: '', want: '' }); NW.sig = ''; return void render(); }
  // (sending: the issue's foot asks once more and names to whom before anything is sent; 调整's section)
  if ((el = q('[data-nw-send]'))) { NW.confirm = el.dataset.nwSend; NW.confirmLetter = nwT(nwO(nwLetter()).id); NW.confirmAt = nwSendAt(); NW.confirmGone = ''; NW.sig = ''; return void render(); }
  if ((el = q('[data-nw-sendno]'))) { NW.confirm = ''; NW.confirmGone = ''; NW.sig = ''; return void render(); }
  if ((el = q('[data-nw-sendgo]'))) {
    const l = nwLetter(), id = el.dataset.nwSendgo, at = NW.confirmAt; NW.confirm = ''; NW.confirmGone = '';
    if (!l || id !== nwT(nwO(NW.j && NW.j.issue).id)) { NW.sig = ''; return void render(); }
    el.disabled = true;
    // (with when the sending was last set as the bar that asked showed it: changed since, nothing is sent)
    await nwAct({ do: 'send', letter: l.id, issue: id, at });
    NW.sig = ''; return void nwLoad(true);
  }
  if ((el = q('[data-nw-swhen]'))) { nwSendRead(); if (NW.sform) NW.sform.when = el.dataset.nwSwhen; NW.sig = ''; return void render(); }
  if ((el = q('[data-nw-stest]'))) { const l = nwLetter(); if (l) { el.disabled = true; const j = await nwAct({ do: 'send_test', letter: l.id, kind: el.dataset.nwStest }); if (j && j.ok) nwLoad(true); } return; }
  // (the settings' section)
  if ((el = q('[data-nw-keydrop]'))) { const j = await nwAct({ do: 'key_drop', service: el.dataset.nwKeydrop }); if (j && j.ok) await nwLoad(true); return; }
  if ((el = q('[data-nw-skeydrop]')) || (el = q('[data-nw-sacctdrop]'))) {
    const acct = el.dataset.nwSacctdrop !== undefined;
    const j = await nwAct({ do: acct ? 'send_account_drop' : 'send_key_drop', service: acct ? el.dataset.nwSacctdrop : el.dataset.nwSkeydrop });
    if (j && j.ok) await nwLoad(true); return;
  }
});
// (调整's 模型 as typed; the key apart from the rest, in no signature of what is drawn, and gone once saved or left)
const nwModelsRead = () => {
  const f = NW.mform, box = $('#nwBody');
  if (!f || !box) return;
  for (const el of box.querySelectorAll('[data-nw-mf]')) { const k = el.dataset.nwMf; if (k === 'key') NW.mkey = el.value; else if (Object.prototype.hasOwnProperty.call(f, k)) f[k] = el.value; }
};
// (what saving 模型 sends: who writes; the key where one is typed for a writer at an address, after the address is
// kept, since a key is kept only for one; the searches' models where they changed)
function nwModelsBodies(f, sv, key) {
  const w = f.source === 'claude' ? { source: 'claude', model: f.claude } : f.source === 'codex' ? { source: 'codex', model: f.codex.trim() } : f.source === 'api' ? { source: 'api', url: f.url.trim(), model: f.model.trim() } : { source: 'deck' };
  const out = [{ do: 'writer_set', ...w }];
  if (f.source === 'api' && key.trim()) out.push({ do: 'writer_key_set', key, url: w.url });
  if (f.search !== nwT(sv.search_model)) out.push({ do: 'search_model', model: f.search });
  if (f.xsearch.trim() !== nwT(sv.codex_model)) out.push({ do: 'codex_model', model: f.xsearch.trim() });
  return out;
}
// (调整's sending as typed)
const nwSendRead = () => {
  const f = NW.sform, box = $('#nwBody');
  if (!f || !box) return;
  for (const el of box.querySelectorAll('[data-nw-sf]')) {
    const [k, part] = String(el.dataset.nwSf).split('.');
    if (k === 'link') f.link = el.checked; else if ((k === 'email' || k === 'sms') && (part === 'service' || part === 'to')) f[k][part] = el.value;
  }
};
const nwSendBody = (l, f) => ({ do: 'send_set', letter: l, when: f.when, link: f.link === true,
  email: { service: f.email.service, to: f.email.to }, sms: { service: f.sms.service, to: f.sms.to } });
const nwFirstRead = () => {
  const f = nwFirst(), form = $('#nwBody [data-nw-firstform]');
  if (!form) return;
  const v = n => (form.querySelector(`[name=${n}]`) || {}).value || '';
  f.name = v('name'); f.at = v('at') || f.at;
  f.topics.forEach((t, k) => { t.name = v(`t${k}`); t.want = v(`w${k}`); });
};
document.addEventListener('change', async e => {
  const el = e.target;
  if (!el || !el.dataset) return;
  if (el.dataset.nwTrust !== undefined) {
    const on = el.checked;
    el.disabled = true;
    const j = await nwAct({ do: 'trust', service: el.dataset.nwTrust, sha: el.dataset.nwSha, on });
    if (!j || !j.ok) el.checked = !on;
    await nwLoad(true);
    el.disabled = false;
    return;
  }
  if (el.dataset.nwStrust !== undefined) {
    const on = el.checked;
    el.disabled = true;
    const j = await nwAct({ do: 'send_trust', service: el.dataset.nwStrust, sha: el.dataset.nwSha, on });
    if (!j || !j.ok) el.checked = !on;
    await nwLoad(true);
    el.disabled = false;
    return;
  }
  // (a checkbox, and the source, change what is drawn: Codex's line stands under it)
  if (el.dataset.nwFf !== undefined || el.dataset.nwTf !== undefined) { nwFormRead(); if (el.type === 'checkbox' || el.dataset.nwFf === 'source') { NW.sig = ''; render(); } }
  if (el.dataset.nwMf !== undefined) nwModelsRead();
  if (el.dataset.nwSf !== undefined) { nwSendRead(); if (el.tagName === 'SELECT' || el.type === 'checkbox') { NW.sig = ''; render(); } }
});
document.addEventListener('input', e => { const el = e.target; if (el && el.dataset && (el.dataset.nwFf !== undefined || el.dataset.nwTf !== undefined)) nwFormRead(); if (el && el.dataset && el.dataset.nwSf !== undefined) nwSendRead(); if (el && el.dataset && el.dataset.nwMf !== undefined) nwModelsRead(); });
// (Enter in the field of a fixed source adds it: it does not save the whole form)
document.addEventListener('keydown', e => {
  const el = e.target;
  if (e.key !== 'Enter' || e.isComposing || !el || !el.dataset || el.dataset.nwTf !== 'feedUrl') return;
  e.preventDefault(); nwFormRead();
  const t = NW.form && NW.form.topics[Number(el.dataset.nwT)];
  if (typeof el.blur === 'function') el.blur();
  nwFeedAdd(t, t ? t.feedUrl : '');
});
document.addEventListener('submit', async e => {
  const form = e.target && e.target.closest && e.target.closest('form');
  if (!form) return;
  if (form.dataset.nwWhyform !== undefined) {
    e.preventDefault();
    const id = form.closest('[data-nw-item]').dataset.nwItem, i = form.querySelector('[name=why]');
    NW.why[id] = false;
    return void nwRate(id, { why: i ? i.value : '' });
  }
  if (form.dataset.nwAdjust !== undefined) {
    e.preventDefault(); nwFormRead();
    return void nwFormSave();
  }
  if (form.dataset.nwFirstform !== undefined) {
    e.preventDefault(); nwFirstRead();
    const f = nwFirst();
    const j = await nwAct({ do: 'letter_set', name: f.name, when: { kind: 'day', at: f.at }, topics: f.topics.filter(t => t.name.trim()).map(t => ({ name: t.name, want: t.want })) });
    if (j && j.ok) { NW.first = null; location.hash = nwTo(j.id); nwLoad(true); }
    return;
  }
  if (form.dataset.nwMform !== undefined) {
    e.preventDefault(); nwModelsRead();
    const f = NW.mform, sv = nwO(NW.j && NW.j.services), k = form.querySelector('[name=key]');
    if (!f) return;
    const bodies = nwModelsBodies(f, sv, k ? k.value : NW.mkey);
    if (k) k.value = '';
    NW.mkey = '';
    for (const b of bodies) { const j = await nwAct(b, true); if (!j || !j.ok) return void nwLoad(true); }
    toast(tt('模型保存了', 'The models are saved'), true);
    NW.mopen = false; NW.mform = null; NW.sig = '';
    return void nwLoad(true);
  }
  if (form.dataset.nwSmodelform !== undefined) {
    e.preventDefault();
    const i = form.querySelector('[name=model]');
    const j = await nwAct({ do: 'service_model', service: form.dataset.nwSmodelform, model: i ? i.value : '' });
    if (j && j.ok) await nwLoad(true);
    return;
  }
  if (form.dataset.nwKeyform !== undefined) {
    e.preventDefault();
    const i = form.querySelector('[name=key]'), key = i ? i.value : '';
    if (!key.trim()) return;
    const j = await nwAct({ do: 'key_set', service: form.dataset.nwKeyform, key });
    if (i) i.value = '';
    if (j && j.ok) await nwLoad(true);
    return;
  }
  if (form.dataset.nwSendform !== undefined) {
    e.preventDefault(); nwSendRead();
    const l = nwLetter();
    if (!l || !NW.sform) return;
    const j = await nwAct(nwSendBody(l.id, NW.sform));
    if (j && j.ok) { NW.sform = null; NW.sformOf = ''; NW.sig = ''; nwLoad(true); }
    return;
  }
  // (a send service's key, account or sender)
  for (const [k, word, field] of [['nwSkeyform', 'send_key_set', 'key'], ['nwSacctform', 'send_account_set', 'account'], ['nwSfromform', 'send_from', 'from']]) {
    if (form.dataset[k] === undefined) continue;
    e.preventDefault();
    const i = form.querySelector(`[name=${field}]`), v = i ? i.value : '';
    if (field !== 'from' && !v.trim()) return;
    const j = await nwAct({ do: word, service: form.dataset[k], [field]: v });
    if (i && field !== 'from') i.value = '';
    if (j && j.ok) await nwLoad(true);
    return;
  }
});
document.addEventListener('visibilitychange', () => { if (!document.hidden && route.name === 'news') nwLoad(true); });
// (asked again while an issue is made, so its steps are drawn as they happen)
setInterval(() => { if (route.name === 'news' && nwBusy()) nwLoad(); }, 1500);

// (opened at one of these pages, by a reload or a bookmark: the scripts before this one read the address as they know
// it, which is as the first page, so it is read again)
if (NW_HASH.test(location.hash)) { route = parseRoute(); if (S) { build(); render(); } }
