// Sturnus: sessions that change the same files (the built-in plugin `overlap`, crates/overlap). On a project's page,
// under what is changed in it (project.js gives the place: dkPlugParts('project', …)), one quiet line for each
// two checkouts of the repository whose sessions change the same files ("A and B change the same 3 files; they would
// conflict now"), opened by a click for the names: each side's branch and sessions, the files (those not committed
// marked), the lock files apart, what git said of a conflict and what that rests on, and whether the two sides were
// told. Nothing to show, nothing drawn; the line goes when the deck no longer sees the overlap.
//
// Drawn from GET /api/overlap, asked for at most every 30 seconds while a project's page is open. Every name the deck
// sends is escaped before it is drawn, and only what has the shape the deck gives is drawn at all.
//
// Carried in the program and given to the page only while the plugin is on (plug.js loads it after the page's own
// scripts).

'use strict';

const LAP = { j: null, at: 0, busy: false, open: new Set() };
const LAP_EVERY = 30000, LAP_ID = /^[0-9a-f]{16}$/;
const lapStr = v => (typeof v === 'string' ? v : '');
const lapList = v => (Array.isArray(v) ? v.filter(x => typeof x === 'string') : []);
const lapCount = v => (Number.isInteger(v) && v > 0 ? v : 0);

async function lapLoad() {
  if (LAP.busy || Date.now() - LAP.at < LAP_EVERY) return;
  LAP.busy = true;
  let j = null;
  try { j = await dkGet('/api/overlap'); } catch {}
  LAP.busy = false; LAP.at = Date.now();
  if (j && j.ok === true && j.repos && typeof j.repos === 'object' && !Array.isArray(j.repos)) LAP.j = j;
  if (typeof render === 'function' && plKeys().length) render();
}
// (what OF, one of the deck's lists by repository, has for K)
const lapOf = (of, k) => (of && typeof of === 'object' && Object.prototype.hasOwnProperty.call(of, k) ? of[k] : null);
// (the pairs of the repository K, as far as they have the shape the deck gives)
function lapPairs(k) {
  const l = lapOf(LAP.j && LAP.j.repos, k);
  if (!Array.isArray(l)) return [];
  return l.filter(p => p && typeof p === 'object' && LAP_ID.test(lapStr(p.id)) && p.a && typeof p.a === 'object' && p.b && typeof p.b === 'object' && lapList(p.files).length);
}
// (a side by its branch, as the work items are named: the main checkout says so)
function lapName(s) {
  const b = lapStr(s.branch);
  if (s.main === true) return b ? tt(`主工作区（${b}）`, `the main checkout (${b})`) : tt('主工作区', 'the main checkout');
  return b || tt('（没有分支）', '(no branch)');
}
function lapWho(s) {
  const ws = (Array.isArray(s.sessions) ? s.sessions : []).filter(w => w && typeof w === 'object' && lapStr(w.id) && lapStr(w.name));
  return ws.map(w => {
    const live = (S && Array.isArray(S.sessions) ? S.sessions : []).find(x => x.id === w.id);
    return `<a data-go="${esc(w.id)}" title="${esc(w.name)}">${esc(live ? titleOf(live) : w.name)}</a>`;
  }).join(tt('、', ', '));
}
function lapMore(p) {
  const files = lapList(p.files), more = lapCount(p.more), locks = lapList(p.locks), loose = new Set(lapList(p.loose));
  const known = typeof p.conflict === 'boolean', bad = p.conflict === true;
  const side = s => `<div class="lap-side"><b>${esc(lapName(s))}</b>${lapWho(s) ? ` · ${lapWho(s)}` : ''}</div>`;
  const row = f => `<li><code>${esc(f)}</code>${loose.has(f) ? `<span class="lap-tag">${tt('没提交', 'not committed')}</span>` : ''}</li>`;
  const told = typeof p.told === 'number' && isFinite(p.told) && p.told > 0;
  return `<div class="lap-more">${side(p.a)}${side(p.b)}
    <ul class="lap-files">${files.map(row).join('')}</ul>
    ${more ? `<div class="lap-note">${tt(`还有 ${more} 个`, `and ${more} more`)}</div>` : ''}
    ${locks.length ? `<div class="lap-note">${tt('锁文件两边也都改了（会重新生成，不用合并）：', 'Lock files both change too (made again, not merged): ')}${locks.map(f => `<code>${esc(f)}</code>`).join(' ')}</div>` : ''}
    <div class="lap-note">${bad ? `<span class="lap-tag bad">${tt('现在合并会冲突', 'would conflict now')}</span> ` : ''}${known ? (bad ? tt(`git 说两边已经提交的内容现在合并会冲突（它只说会不会，不说是哪些文件${locks.length ? '，也可能只是锁文件' : ''}）；没提交的改动只按文件名比。`, `Git says what both have committed would conflict if merged now (it says whether, not in which files${locks.length ? ': it may be the lock files alone' : ''}); what is not committed is compared by name only.`) : tt('两边已经提交的内容现在合并不会冲突；没提交的改动只按文件名比。', 'What both have committed would not conflict if merged now; what is not committed is compared by name only.')) : tt('没有判断会不会冲突，只按文件名比了。只在这些都成立时才判断：两边有唯一的共同起点，哪一边都没有既加又删文件，git 不低于 2.50，没有配置合并驱动；一个仓库一次最多问 12 对，超时或出错的这次也不判断。', 'Whether they would conflict was not judged: compared by name only. It is judged only where the two have one merge base, neither side both added and removed files, git is 2.50 or later and no merge driver is configured; at most 12 pairs of a repository are asked at a reading, and none where the question timed out or failed.')}</div>
    ${told ? `<div class="lap-note">${tt(`已经给两边的会话各留了一句话（${agoT(p.told)}），请它们商量好谁先合并、谁 rebase。`, `Each side's sessions were left a note (${agoT(p.told)}) to agree who merges first and who rebases.`)}</div>` : ''}</div>`;
}
// (of the project open now: each of its repositories, by its name when there are several)
function lapHtml() {
  const keys = plKeys();
  return keys.map(k => lapRepo(k, keys.length > 1 ? lapStr(((S.projects || {})[k] || {}).name) : '')).join('');
}
function lapRepo(k, name) {
  const pairs = lapPairs(k);
  if (!pairs.length) return '';
  // (pairs the deck left out of its answer, a repository with very many: said in one line after the others)
  const cut = lapCount(lapOf(LAP.j && LAP.j.cut, k)), at = name ? tt(`${esc(name)}：`, `${esc(name)}: `) : '';
  return pairs.map(p => {
    const n = lapList(p.files).length + lapCount(p.more), c = p.conflict === true, open = LAP.open.has(p.id);
    const a = `<b>${esc(lapName(p.a))}</b>`, b = `<b>${esc(lapName(p.b))}</b>`;
    const line = tt(`${a} 和 ${b} 改到同样的 ${n} 个文件${c ? '，<em>现在合并会冲突</em>' : ''}`,
      `${a} and ${b} change the same ${n} file${n === 1 ? '' : 's'}${c ? '; <em>they would conflict now</em>' : ''}`);
    return `<div class="lap"><button type="button" class="lap-line" data-lap="${esc(p.id)}" aria-expanded="${open}">${chev(open)}<span>${at}${line}</span></button>${open ? lapMore(p) : ''}</div>`;
  }).join('') + (cut ? `<div class="lap-note lap-cut">${tt(`还有 ${cut} 对改到同样文件的工作区没有列出`, `${cut} more pairs of checkouts that change the same files are not listed`)}</div>` : '');
}
DKPLUG.parts.push({ view: 'project', key: 'overlap', load: lapLoad, sig: () => [LAP.at, plKeys(), [...LAP.open].join('|'), Math.floor(Date.now() / 30000)], html: lapHtml });
document.addEventListener('click', e => {
  const el = e.target && e.target.closest && e.target.closest('[data-lap]');
  if (!el || !LAP_ID.test(el.dataset.lap)) return;
  const id = el.dataset.lap;
  if (LAP.open.has(id)) LAP.open.delete(id); else LAP.open.add(id);
  if (typeof render === 'function') render();
});
