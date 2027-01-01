// Sturnus: the overview. Everything under way in one panel, a row for each matter the desk shows (GET /api/overview):
// software projects with where their code stands, where they run, how far their needs are met, what is known to be
// wrong and whether their package keeps up; everything else with what it is at and, when it has a folder, its files.
// Above the lists: where the person's words went, week by week and matter by matter. And the two switches that say
// what the deck may spend: packages on or off altogether, and each project followed or held.
//
// Loaded after pack.js: it adds its page to the frame and wraps the three functions the scripts before it wrap.

'use strict';

const OV = { j: null, at: 0, plugged: 0, busy: false, gen: 0, again: false, fail: false, going: new Map(), sig: '', open: new Set(), files: {}, filter: '', rest: false, span: store.get('deck.over.span', 30) === 7 ? 7 : 30 };
const OV2 = { parseRoute: window.parseRoute, build: window.build, render: window.render };
DKP.push('over');

const OV_KIND = { text: ['文档', 'notes'], pdf: ['PDF', 'PDF'], sheet: ['表格', 'sheets'], doc: ['文稿', 'documents'], slides: ['幻灯片', 'slides'], image: ['图片', 'pictures'], book: ['书和笔记本', 'books'] };
const OV_ISSUE = { bug: ['缺陷', 'bugs'], limit: ['限制', 'limits'], debt: ['技术债', 'debt'], risk: ['风险', 'risks'], question: ['待定', 'undecided'] };
// (how a matter stands, in the desk's own words for its card: a session of it stopped at a prompt, one at work, one that has replied)
const OV_ST = { you: ['在等你', 'asks you', 'you'], go: ['在干活', 'working', 'go'], done: ['做完一轮', 'a turn done', 'done'] };
// (what the strip above the lists counts: each a thread that, pulled, leaves only its rows)
const OV_FACTS = [
  ['w7', '这一周说过话', 'Spoken to this week', r => r.w7 > 0],
  ['dirty', '改了没提交', 'Changed, not committed', r => !!(r.git && r.git.there && r.git.dirty > 0)],
  ['ahead', '没推到远端', 'Not pushed', r => !!(r.git && r.git.there && r.git.branch && (r.git.ahead > 0 || !r.git.upstream || r.git.gone))],
  ['tag', '发布后又有提交', 'Commits since the last release', r => !!(r.git && r.git.since_tag > 0)],
  ['issues', '有问题开着', 'With open issues', r => !!(r.pack && r.pack.issues && r.pack.issues[0] > 0)],
  ['behind', '档案落后于代码', 'Package behind the code', r => !!(r.pack && r.pack.behind > 0)],
  ['kept', '有页面或文件', 'With pages or files', r => !!(r.kept && (r.kept.pages > 0 || r.kept.files > 0))],
];

// ---------- addresses ----------
window.parseRoute = function () {
  const h = location.hash.replace(/^#/, '');
  // (the list of projects that stood under "what the deck knows" is this page now)
  if (h === '/over' || h === '/packs') return { name: 'over' };
  return OV2.parseRoute();
};

// ---------- reading ----------
// (an answer asked for before the person changed something says what was, not what is: it is not shown, and the page
// asks again. `gen` counts the changes; `again`: a reading was wanted while one was on its way)
async function ovLoad(force) {
  if (OV.busy) { if (force) OV.again = true; return; }
  if (!force && (document.hidden || Date.now() - OV.at < 20000)) return;
  OV.busy = true; OV.again = false;
  const gen = OV.gen;
  // (nothing to show yet: what the deck can say without asking git is drawn until the whole answer is there)
  if (!OV.j) OV.fail = false;  // (being read again: whether it comes this time is not known)
  if (!OV.j) pkRead('/api/overview?quick=1').then(r => { if (r.j && r.j.ok && gen === OV.gen && !OV.j) { OV.j = r.j; if (OV.fail) ovMissed(); if (route.name === 'over' || KV.go || KV.place) render(); } }, () => {});
  // (an answer that never comes is given up after a while, `pkRead`: the page asks again at its next turn)
  let got = false;
  try { const r = await pkRead('/api/overview'); if (r.status === 401) location.reload(); else if (r.j && r.j.ok) { got = true; if (gen === OV.gen) OV.j = r.j; } } catch {}
  OV.busy = false; OV.at = Date.now();
  // (none came: what is there is from before, and says so. One the person overtook is asked for again at once, below)
  if (gen === OV.gen) { OV.fail = !got; if (!got) ovMissed(); }
  if (route.name === 'over' || KV.go || KV.place) render();  // (a project's pages, brought out elsewhere, say how much each holds)
  if (OV.again || gen !== OV.gen) return ovLoad(true);
}
// (a quick answer still there when the whole one has come to nothing: what it had from before may no longer be so. It is
// said not to have been read, until the page asks again)
function ovMissed() {
  if (!OV.j || !OV.j.soon) return;
  for (const r of OV.j.rows || []) if (r.soon) {
    r.git = r.files = null; r.soon = false; r.late = true;
    if (r.pack) { r.pack.behind = null; r.pack.late = true; }
  }
  OV.j.soon = false;
}
async function ovLoadFiles(id) {
  const f = OV.files[id] || (OV.files[id] = {});
  if (f.busy || (f.at && Date.now() - f.at < 60000)) return;
  f.busy = true;
  let got = false;
  try { const r = await pkRead('/api/overview?files=' + encodeURIComponent(id)); if (r.status === 401) location.reload(); else if (r.j && r.j.ok) { f.v = r.j.files; f.none = !r.j.files; got = true; } } catch {}
  // (no answer, or one that had no time for every file: said so in the row, and asked again in a few seconds, not in
  // a minute)
  f.busy = false; f.at = got && !(f.v && f.v.late) ? Date.now() : Date.now() - 50000;
  if (!got && !f.v) f.none = true;
  // (the files of a project held meanwhile are no one's)
  if (OV.files[id] === f && route.name === 'over') render();
}
// (a row the person just held, and every row once packages are off: what was read of its folder and its git before
// is not shown any more, nor counted above the lists. The deck's next answer says the same)
function ovHush(r) {
  if (!r.folder) return;
  r.git = null; r.files = null; r.there = null; r.late = r.soon = false;
  if (r.pack) { r.pack.behind = null; r.pack.late = false; r.pack.auto = { state: 'quiet' }; }
}
async function ovAct(body) {
  // (one of a kind at a time for a project: a second press while the first is on its way does nothing; another
  // project's switch is its own. A press that got no answer at all stands in the way for twenty seconds, no longer)
  const key = `${body.do}|${body.id || ''}`, t = OV.going.get(key);
  if (t && Date.now() - t < 20000) return { ok: false };
  // (`mine`: this press. One that ends late does not free the control for a press made after it)
  const mine = Date.now();
  OV.going.set(key, mine); OV.gen++;
  let j = null, failed = '';
  try { j = await pkSend(body); } catch (e) { failed = e.message; }
  if (OV.going.get(key) === mine) OV.going.delete(key);
  OV.gen++;
  if (!j) {
    toast(tt(`没连上 sturnus 服务：${failed}`, `Could not reach the sturnus service: ${failed}`), false);
    // (whether the deck took it is not known: the page asks how things stand)
    ovLoad(true);
    return { ok: false };
  }
  if (j.msg) toast(j.msg, j.ok);
  // (what the deck acknowledged is shown at once; everything else comes with the next answer)
  if (j.ok && OV.j) {
    if (body.do === 'switch') { OV.j.on = !!j.on; if (!j.on) (OV.j.rows || []).forEach(ovHush); }
    if (body.do === 'auto' && j.mode) OV.j.mode = j.mode;
    if (body.do === 'hold') { const r = (OV.j.rows || []).find(x => x.id === j.id); if (r) { r.held = !!j.held; if (r.held) ovHush(r); } }
  }
  // (and on the packages' own pages: what they read before the person's word is let go, with any answer still on
  // its way, so that a project just held is not shown as followed there)
  if (j.ok && ['switch', 'auto', 'hold'].includes(body.do)) { PK.m = {}; if (body.do !== 'auto') OV.files = {}; }
  if (j.ok && body.do === 'switch' && !j.on) pkListHush('', true);
  else if (j.ok && body.do === 'hold' && j.held) pkListHush(j.id, false);
  else PK.listAt = 0;
  // (the page in sight is drawn again, whichever it is: the person may have gone on to a package's page while the
  // deck's answer was on its way, and that page shows nothing of before either)
  if (route.name === 'over' || dkOn()) render();
  await ovLoad(true);
  return j;
}

// ---------- small things ----------
const ovDayN = ts => Math.floor((ts - new Date(ts * 1000).getTimezoneOffset() * 60) / 86400);
function ovWhen(ts, now, never) {
  if (!ts) return never || tt('没有动静', 'nothing yet');
  const d = ovDayN(now) - ovDayN(ts);
  return d <= 0 ? tt('今天', 'today') : d === 1 ? tt('昨天', 'yesterday') : d < 60 ? tt(`${d} 天前`, `${d} d ago`) : pkDay(ts);
}
const ovName = r => (r.pack && r.pack.name) || r.title || tt('没有名字', 'unnamed');
const ovNum = n => (n >= 10000 ? tt(`${(n / 10000).toFixed(n >= 100000 ? 0 : 1)} 万`, `${Math.round(n / 1000)}k`) : String(Math.round(n)));
// (the eight weeks of a row's days, oldest first)
const ovWeeks = days => { const w = []; for (let i = 0; i < 8; i++) w.push((days || []).slice(i * 7, i * 7 + 7).reduce((a, b) => a + b, 0)); return w; };
function ovBars(r, top) {
  const w = ovWeeks(r.days);
  return `<span class="ov-bars" aria-hidden="true">${w.map((v, i) => `<i class="${i === 7 ? 'cur' : ''}${v ? '' : ' z'}" style="height:${v ? Math.max(16, Math.round(Math.log1p(v) / Math.log1p(top) * 100)) : 0}%"></i>`).join('')}</span>`;
}
const ovBarsSay = r => { const w = ovWeeks(r.days); return tt(`最近八周你对它说的话，一周一条：${w.join('、')}`, `Your words to it over eight weeks, a bar a week: ${w.join(', ')}`); };
function ovSorted(rows) {
  return rows.slice().sort((a, b) => (ovDayN(b.at || 0) - ovDayN(a.at || 0)) || String(ovName(a)).localeCompare(String(ovName(b))));
}
function ovSplit(j) {
  const f = OV_FACTS.find(x => x[0] === OV.filter), keep = r => !f || f[3](r);
  const under = (j.rows || []).filter(r => r.under), rest = (j.rows || []).filter(r => !r.under);
  return { under, rest: ovSorted(rest), soft: ovSorted(under.filter(r => r.sort === 'software' && keep(r))), other: ovSorted(under.filter(r => r.sort !== 'software' && keep(r))),
    nSoft: under.filter(r => r.sort === 'software').length, nOther: under.filter(r => r.sort !== 'software').length };
}

// ---------- what the deck may spend ----------
function ovKeep(j) {
  const s = j.spend || {}, chars = (s.asked || 0) + (s.answered || 0);
  const modes = Object.entries(PK_MODE).map(([k, [zh, en]]) => `<button type="button" class="${j.mode === k ? 'on' : ''}" aria-pressed="${j.mode === k}" data-ov-mode="${k}"${j.on ? '' : ' disabled'}>${tt(zh, en)}</button>`).join('');
  const spent = !j.on ? tt('关着的时候总览和档案不读 git，也不问模型；已有的档案留着。', 'While off this page and the packages read no git and no model is asked; the packages there are kept.') + (s.steps ? tt(`今天关掉之前问过模型 ${s.steps} 次，约 ${ovNum(chars)}字。`, ` Before that a model was asked ${s.steps} times today, about ${ovNum(chars)} characters.`) : '')
    : s.steps ? tt(`今天问了模型 ${s.steps} 次，约 ${ovNum(chars)}字；自动更新一天最多 ${s.all_per_day} 次，每个项目最多 ${s.per_day} 次。`, `A model was asked ${s.steps} times today, about ${ovNum(chars)} characters; by itself the deck asks ${s.all_per_day} times a day at most, ${s.per_day} a project.`)
      : tt(`今天还没问过模型；自动更新一天最多 ${s.all_per_day} 次，每个项目最多 ${s.per_day} 次。`, `No model asked today; by itself the deck asks ${s.all_per_day} times a day at most, ${s.per_day} a project.`);
  return `<div class="ov-keep"><span class="g"><b>${tt('项目档案', 'Packages')}</b>${ovSwitch(j.on, 'data-ov-switch', tt('项目档案整个开或关：关掉之后不分析、不跟踪任何项目', 'Packages on or off altogether: off, no project is analysed or followed'))}<i>${j.on ? tt('开着', 'on') : tt('关着', 'off')}</i></span>
    <span class="g"><b>${tt('跟上代码', 'Keeping up')}</b><span class="ov-seg" role="group" aria-label="${tt('档案怎样跟上代码', 'How packages keep up with the code')}">${modes}</span></span>
    <span class="say">${spent}</span></div>`;
}
const ovSwitch = (on, attr, say) => `<button type="button" class="ov-sw${on ? ' on' : ''}" role="switch" aria-checked="${!!on}" ${attr} title="${esc(say)}" aria-label="${esc(say)}"><i></i></button>`;

// ---------- the strip, and the three readings ----------
// (J: none yet, or a quick answer: a count that comes from the code is not known until the whole one is there)
const OV_CODE = ['dirty', 'ahead', 'tag', 'behind'];
function ovFacts(sp, j) {
  return `<div class="ov-facts" role="group" aria-label="${tt('按一条只看这些', 'Pull one to see only these')}">${OV_FACTS.map(([k, zh, en, has]) => {
    const n = sp.under.filter(has).length, more = k === 'issues' ? sp.under.reduce((a, r) => a + ((r.pack && r.pack.issues && r.pack.issues[0]) || 0), 0) : 0;
    const out = !j || (j.soon && OV_CODE.includes(k) && sp.under.some(r => r.soon));
    return `<button type="button" class="${OV.filter === k ? 'on' : ''}${n && !out ? '' : ' z'}" aria-pressed="${OV.filter === k}" data-ov-filter="${k}"${n && !out ? '' : ' disabled'}><b>${out ? '…' : n}</b><span>${tt(zh, en)}${more ? `<i>${tt(`共 ${more} 个`, `${more} in all`)}</i>` : ''}</span></button>`;
  }).join('')}</div>`;
}
// (what git did not say in time is not known, and the counts leave it out: said, so that a count is not read as all there is)
function ovLate(j) {
  const n = (j.rows || []).filter(r => r.late).length;
  if (OV.fail) return `<p class="ov-q ov-late">${tt(`这次没读成，过一会儿会再读。下面是 ${clock(j.now)} 读到的${n ? `，其中 ${n} 个项目的代码和文件没读到` : ''}。`, `It could not be read this time, and is read again shortly. This is of ${clock(j.now)}${n ? `, without the code and files of ${n} projects` : ''}.`)}</p>`;
  return n ? `<p class="ov-q ov-late">${tt(`有 ${n} 个项目这次没读全：上面从代码来的几个数字（没提交、没推、发布后的提交、档案落后）可能没把它们算全，过一会儿会再读。`, `${n} projects were not read in full this time: the counts above that come from the code (not committed, not pushed, since the release, package behind) may not have all of them, and they are read again shortly.`)}</p>` : '';
}
function ovAttention(j, sp) {
  const key = OV.span === 7 ? 'w7' : 'w30', all = (j.rows || []).reduce((a, r) => a + (r[key] || 0), 0);
  const top = (j.rows || []).filter(r => r[key] > 0).sort((a, b) => b[key] - a[key]), shown = top.slice(0, 8), most = shown.length ? shown[0][key] : 1;
  const rest = top.slice(8).reduce((a, r) => a + r[key], 0);
  const seg = [[7, tt('7 天', '7 days')], [30, tt('30 天', '30 days')]].map(([n, l]) => `<button type="button" class="${OV.span === n ? 'on' : ''}" aria-pressed="${OV.span === n}" data-ov-span="${n}">${l}</button>`).join('');
  return `<section class="ov-pan"><h3>${tt('你的话去了哪里', 'Where your words went')}<span class="ov-seg">${seg}</span></h3>
    ${shown.length ? `<ol class="ov-att">${shown.map(r => `<li><a href="${dkHref(r.id)}" title="${esc(ovName(r))}"><i class="k ${r.sort === 'software' ? 's' : 'o'}" aria-hidden="true"></i><span>${esc(ovName(r))}</span></a><span class="b" aria-hidden="true"><i style="width:${Math.max(2, r[key] / most * 100)}%"></i></span><b>${r[key]}</b><em>${pkPct(r[key] / all)}</em></li>`).join('')}</ol>
      ${rest ? `<p class="ov-q">${tt(`另外 ${top.length - 8} 件事共 ${rest} 句。`, `${rest} more over ${top.length - 8} other matters.`)}</p>` : ''}` : `<p class="ov-q">${tt('这段时间没有对哪件事说过话。', 'Nothing said to any matter in this time.')}</p>`}
    <p class="ov-key"><span><i class="k s"></i>${tt('软件项目', 'software')}</span><span><i class="k o"></i>${tt('其他事情', 'other')}</span></p></section>`;
}
function ovRhythm(j) {
  const soft = new Array(8).fill(0), other = new Array(8).fill(0);
  for (const r of j.rows || []) ovWeeks(r.days).forEach((v, i) => { (r.sort === 'software' ? soft : other)[i] += v; });
  const top = Math.max(1, ...soft.map((v, i) => v + other[i]));
  // (the day a week began: the deck says it, by its own calendar. An answer without it: by this machine's, a day
  // beginning at four in the morning)
  const d = i => { const w = (j.weeks || [])[i]; if (w) return `${w[0]}/${w[1]}`; const t = new Date((j.now - 4 * 3600) * 1000); t.setDate(t.getDate() - ((7 - i) * 7 + 6)); return `${t.getMonth() + 1}/${t.getDate()}`; };
  return `<section class="ov-pan"><h3>${tt('每周说了多少话', 'Words a week')}</h3>
    <div class="ov-weeks" role="img" aria-label="${tt(`最近八周每周说的话：${soft.map((v, i) => v + other[i]).join('、')}`, `Words a week over eight weeks: ${soft.map((v, i) => v + other[i]).join(', ')}`)}">${soft.map((v, i) => `<div class="w${i === 7 ? ' cur' : ''}" title="${tt(`${d(i)} 起的一周：软件 ${v} 句，其他 ${other[i]} 句`, `Week from ${d(i)}: software ${v}, other ${other[i]}`)}"><span class="col"><b>${v + other[i] || ''}</b>${other[i] ? `<i class="o" style="height:${other[i] / top * 84}%"></i>` : ''}${v ? `<i class="s" style="height:${v / top * 84}%"></i>` : ''}</span><em>${d(i)}</em></div>`).join('')}</div>
    <p class="ov-key"><span><i class="k s"></i>${tt('软件项目', 'software')}</span><span><i class="k o"></i>${tt('其他事情', 'other')}</span></p></section>`;
}
function ovNeeds(j, sp) {
  const rows = sp.under.filter(r => r.pack && r.pack.counts && r.pack.counts.needs[1]).sort((a, b) => b.pack.counts.needs[1] - a.pack.counts.needs[1]).slice(0, 8);
  const bar = n => { const all = n.done + n.doing + n.todo + n.shelved || 1; return `<span class="ov-stack" aria-hidden="true"><i class="d" style="width:${n.done / all * 100}%"></i><i class="g" style="width:${n.doing / all * 100}%"></i><i class="t" style="width:${(n.todo + n.shelved) / all * 100}%"></i></span>`; };
  return `<section class="ov-pan"><h3>${tt('需求做到哪了', 'How far the needs are met')}</h3>
    ${rows.length ? `<ol class="ov-need">${rows.map(r => `<li><a href="${pkHref(r.id, 'trace')}" title="${esc(ovName(r))}"><span>${esc(ovName(r))}</span></a>${bar(r.pack.needs)}<b>${r.pack.needs.done}<i> / ${r.pack.counts.needs[1]}</i></b></li>`).join('')}</ol>
      <p class="ov-key"><span><i class="k d"></i>${tt('做好了', 'done')}</span><span><i class="k g"></i>${tt('在做', 'under way')}</span><span><i class="k t"></i>${tt('还没做', 'not begun')}</span></p>` : `<p class="ov-q">${j.on ? tt('有档案的项目才有需求清单。下面的列表里，没有档案的项目可以让它的会话写一份。', 'Only a project with a package has a list of needs. A project without one can have a session of its own write it: see the list below.') : tt('项目档案关着。', 'Packages are off.')}</p>`}</section>`;
}

// ---------- a row ----------
// (a cell with nothing to say: a dash in a table, and left out where the cells of a row are set one after another)
const OV_NIL = '<span class="q nil">—</span>';
// (a project followed or held: the switch at the end of its row)
const ovHold = r => (r.folder ? ovSwitch(!r.held, `data-ov-hold="${esc(r.id)}"`, r.held ? tt('已暂停：总览和档案不读它的文件夹和 git，也不更新它的档案。点一下恢复', 'Held: this page and its package read neither its folder nor its git, and the package is not updated. Press to follow it again') : tt('在跟踪：总览读它的文件夹和 git，档案跟着代码更新。点一下暂停', 'Followed: this page reads its folder and its git, and its package is kept up. Press to hold it')) : '');
// (a cell whose reading is not there: not asked for a project that is held or with packages off; not said in time; or nothing to say)
const ovNone = (r, j) => `<span class="q">${r.held || !j.on ? tt('不读', 'not read') : r.soon ? tt('读取中……', 'reading…') : r.late ? tt('这次没读到', 'not read this time') : '—'}</span>`;
function ovPackCell(r, j) {
  if (!j.on) return `<span class="q">${tt('已关闭', 'off')}</span>`;
  const sw = ovHold(r);
  const p = r.pack, a = (p && p.auto) || {};
  const say = r.held ? `<span class="q">${tt('已暂停', 'held')}</span>`
    : !p ? `<span class="q">${tt('没有档案', 'no package')}</span>`
      : a.state === 'running' ? `<span class="st go">${tt('正在更新', 'updating')}</span>`
        : p.behind > 0 ? `<a class="st you" href="${pkHref(r.id, 'life', '~keep')}">${tt(`落后 ${p.behind} 次提交`, `${p.behind} behind`)}</a>`
          : p.behind === 0 ? `<span class="st done">${tt('跟上了', 'current')}</span>` : `<span class="q">${r.soon ? tt('读取中……', 'reading…') : p.late ? tt('这次没读到', 'not read this time') : tt('说不出落后多少', 'not known')}</span>`;
  return say + sw;
}
const ovGone = () => `<span class="q">${tt('这台机器上没有这个文件夹', 'folder not on this machine')}</span>`;
function ovCode(r, j) {
  const g = r.git;
  if (r.there === false) return ovGone();
  if (!g) return ovNone(r, j);
  if (!g.there) return `<span class="q">${tt('读不到它的 git', 'its git cannot be read')}</span>`;
  const bits = [];
  if (g.dirty > 0) bits.push(`<span class="st you" title="${tt('改了还没提交的地方（一个新文件夹算一处）', 'Changed and not committed (a new folder counts once)')}">${tt(`未提交 ${g.dirty}`, `${g.dirty} uncommitted`)}</span>`);
  if (g.branch && g.gone) bits.push(`<span class="st you" title="${tt('这个分支跟的远端分支已经没有了', 'The remote branch this one follows is gone')}">${tt('远端分支没了', 'upstream gone')}</span>`);
  else if (g.branch && !g.upstream) bits.push(`<span class="st you" title="${tt('这个分支没有对应的远端分支', 'This branch follows no remote branch')}">${tt('没有远端分支', 'no upstream')}</span>`);
  else if (g.ahead > 0) bits.push(`<span class="st you" title="${tt('还没推到远端的提交', 'Commits not pushed')}">${tt(`未推送 ${g.ahead}`, `${g.ahead} unpushed`)}</span>`);
  if (g.since_tag > 0) bits.push(`<span class="st idle" title="${esc(tt(`标签 ${g.tag} 之后的提交`, `Commits after the tag ${g.tag}`))}">${tt(`发布后 +${g.since_tag}`, `+${g.since_tag} since release`)}</span>`);
  const ver = g.version || g.tag || '';
  return `${ver ? `<code title="${tt('代码里写的版本，没有就是最新的标签', 'The version the code says, else its newest tag')}">${esc(ver)}</code>` : ''}${bits.join('')}${!ver && !bits.length ? r.soon ? ovNone(r, j) : `<span class="q">${g.tag === null ? tt('标签没读到', 'tags not read') : tt('都收好了', 'all in place')}</span>` : ''}`;
}
function ovDeploys(r) {
  const ds = (r.pack && r.pack.deploys) || [];
  if (!ds.length) return OV_NIL;
  return ds.slice(0, 3).map(x => { const say = esc([x.host, x.version, x.at].filter(Boolean).join(' · ')); return pkWeb(x.url) ? `<a href="${esc(x.url)}" target="_blank" rel="noopener" title="${say}">${esc(x.host || x.title)}</a>` : `<span title="${say}">${esc(x.host || x.title)}</span>`; }).join('') + (ds.length > 3 ? `<span class="q">+${ds.length - 3}</span>` : '');
}
function ovNeedCell(r) {
  const p = r.pack;
  if (!p || !p.counts || !p.counts.needs[1]) return OV_NIL;
  const n = p.needs, all = n.done + n.doing + n.todo + n.shelved || 1;
  return `<span class="ov-stack" aria-hidden="true"><i class="d" style="width:${n.done / all * 100}%"></i><i class="g" style="width:${n.doing / all * 100}%"></i><i class="t" style="width:${(n.todo + n.shelved) / all * 100}%"></i></span><b>${n.done}<i> / ${p.counts.needs[1]}</i></b>`;
}
function ovIssues(r) {
  const p = r.pack;
  if (!p || !p.issues) return OV_NIL;
  const say = (p.issue_kinds || []).map(([k, n]) => `${tt(...(OV_ISSUE[k] || [k, k]))} ${n}`).join(tt('，', ', '));
  return p.issues[0] ? `<a href="${pkHref(r.id, 'life', '~issues')}" title="${esc(say)}"><b>${p.issues[0]}</b><i> / ${p.issues[1]}</i></a>` : `<span class="q">0<i> / ${p.issues[1]}</i></span>`;
}
function ovFilesCell(r, j) {
  const f = r.files;
  if (!r.folder) return `<span class="q">${tt('没有文件夹', 'no folder')}</span>`;
  if (r.there === false) return ovGone();
  if (!f) return ovNone(r, j);
  if (!f.n) return `<span class="q">${tt('没有资料文件', 'no files of material')}</span>`;
  const kinds = (f.kinds || []).slice(0, 3).map(([k, n]) => `${tt(...(OV_KIND[k] || [k, k]))} ${n}`).join(tt(' · ', ' · '));
  // (a file's name is the folder's own text: it is made safe here, before it is set into the sentence)
  const last = (f.recent || [])[0], name = last ? esc(String(last.path).split('/').pop()) : '', day = last ? esc(pkDay(last.at)) : '';
  return `<span class="v"><button type="button" class="ov-lnk" data-ov-open="${esc(r.id)}"><b>${tt(`${f.n} 份`, `${f.n}`)}</b></button><span class="q">${kinds}</span>${last ? `<span class="new" title="${esc(last.path)}${f.cut ? tt('（只看了其中一部分文件的改动时间）', ' (the times of only some of the files were read)') : ''}">${tt(`最新：${name}（${day}）`, `Newest: ${name} (${day})`)}</span>` : f.cut && !f.found ? `<span class="q">${f.late && !f.seen ? tt('这次没来得及看文件', 'no file was looked at this time') : tt('看过的那部分不在文件夹里', 'those looked at are not in the folder')}</span>` : ''}</span>`;
}
const ovState = r => { const s = OV_ST[r.st]; return s ? `<span class="st ${s[2]}">${tt(s[0], s[1])}</span>` : ''; };
function ovSize(n) { return n >= 1048576 ? `${(n / 1048576).toFixed(1)} MB` : n >= 1024 ? `${Math.round(n / 1024)} KB` : `${n} B`; }
function ovDetail(r, j) {
  const bits = [];
  if (r.folder) bits.push(`<div><dt>${tt('文件夹', 'Folder')}</dt><dd><code>${esc(pkPath(r.key))}</code></dd></div>`);
  if (r.git && r.git.there) bits.push(`<div><dt>${tt('分支', 'Branch')}</dt><dd><code>${esc(r.git.branch || tt('不在分支上', 'detached'))}</code>${r.git.last ? tt(`，最后一次提交 ${pkDay(r.git.last)}`, `, last commit ${pkDay(r.git.last)}`) : ''}</dd></div>`);
  if (r.last) bits.push(`<div><dt>${tt('你最后说的', 'Your last words')}</dt><dd>${esc(r.last)}</dd></div>`);
  const by = { you: tt('你定的', 'your word'), package: tt('它有档案', 'it has a package'), folder: tt('按文件夹里的文件看的', 'read from the folder'), none: tt('它没有文件夹', 'it has no folder'), unread: tt('文件夹还没读到', 'the folder is not read yet') }[r.sort_by] || '';
  const flip = r.sort === 'software' ? ['other', tt('归到其他事情', 'Sort as other')] : ['software', tt('归到软件项目', 'Sort as software')];
  bits.push(`<div><dt>${tt('归类', 'Sorted as')}</dt><dd>${r.sort === 'software' ? tt('软件项目', 'software') : tt('其他事情', 'other')}<span class="q">（${by}）</span>${r.folder ? `<button type="button" class="ov-lnk" data-ov-sort="${esc(r.id)}" data-to="${flip[0]}">${flip[1]}</button>` : ''}${r.sort_by === 'you' ? `<button type="button" class="ov-lnk" data-ov-sort="${esc(r.id)}" data-to="">${tt('交回给 Sturnus 判断', 'Let Sturnus say')}</button>` : ''}</dd></div>`);
  let more = '';
  if (r.sort === 'software' && !r.has && r.there && j.on && !r.held) {
    more = `<p class="ov-how">${tt('这个项目还没有档案。档案由项目自己的会话读代码写出来，花的是那个会话的额度；写好交上来之后，Sturnus 只按提交的提要一点点更新它。', 'This project has no package yet. A session of the project writes it from the code, on that session’s allowance; once handed in, Sturnus keeps it up from outlines of the commits.')}<button type="button" class="dk-btn" data-ov-write="${esc(r.id)}">${tt('把这句话放进输入框', 'Put the words in the line')}</button></p>`;
  }
  if (r.sort !== 'software' && r.there && j.on && !r.held && OV.open.has(r.id)) {
    const f = OV.files[r.id] || {}, v = f.v;
    more = !v ? `<p class="ov-q">${f.none ? tt('这个文件夹现在读不出文件。', 'The folder’s files cannot be read just now.') : tt('读取中……', 'Loading…')}</p>`
      : !(v.list || []).length ? `<p class="ov-q">${v.cut && v.late && !v.seen ? tt(`git 列出了 ${v.n} 份资料，这次没来得及逐个看，过几秒会再读一次。`, `Git lists ${v.n} files of material. None was looked at this time; they are read again in a few seconds.`) : v.cut ? tt(`git 列出了 ${v.n} 份资料，这次看过的那一部分都不在文件夹里（可能只取出了一部分文件），其余的没有逐个看。`, `Git lists ${v.n} files of material. Those looked at this time are not in the folder (it may hold only a part of the files), and the rest were not looked at one by one.`) : tt('文件夹里没有资料文件（文档、表格、PDF 这一类）。', 'No files of material in the folder (notes, sheets, PDFs and their like).')}</p>`
        : `<table class="ov-files"><thead><tr><th scope="col">${tt('文件', 'File')}</th><th scope="col">${tt('种类', 'Kind')}</th><th scope="col">${tt('改动', 'Changed')}</th><th scope="col" class="num">${tt('大小', 'Size')}</th></tr></thead><tbody>${v.list.map(x => `<tr><th scope="row">${esc(x.path)}</th><td>${tt(...(OV_KIND[x.kind] || [x.kind, x.kind]))}</td><td>${esc(pkDay(x.at))}</td><td class="num">${ovSize(x.size || 0)}</td></tr>`).join('')}</tbody></table>${v.more ? `<p class="ov-q">${tt(`列出的是最新的 ${v.list.length} 份，另有 ${v.more} 份没有列出。`, `The ${v.list.length} newest are listed; ${v.more} more are not.`)}</p>` : ''}${v.cut ? `<p class="ov-q">${tt('这个文件夹的资料没有全看：只看了其中一部分的改动时间，“最新”是看过的那些里最新的。', 'Not every file of material in this folder was looked at: the times of some were read, and the newest are the newest of those.')}</p>` : ''}`;
  }
  return `<div class="det"><dl>${bits.join('')}</dl>${more}<p class="go"><a class="dk-lnk" href="${dkHref(r.id)}">${tt('打开这件事', 'Open the matter')}</a>${r.has ? `<a class="dk-lnk" href="${pkHref(r.id)}">${tt('打开档案', 'Open the package')}</a>` : ''}</p></div>`;
}
// (what a matter holds of pages and files, in its row's grey line: the way to its page of them)
const ovKeptSay = r => { const k = r.kept || {}; return [k.pages > 0 ? tt(`页面 ${k.pages}`, `${k.pages} ${k.pages === 1 ? 'page' : 'pages'}`) : '', k.files > 0 ? tt(`文件 ${k.files}`, `${k.files} ${k.files === 1 ? 'file' : 'files'}`) : ''].filter(Boolean).join(' · '); };
function ovKept(r) {
  const k = r.kept || {}, say = ovKeptSay(r);
  return say ? `<a class="kept" href="${dkHref(r.id)}/files" title="${esc(tt(`这件事的页面和文件${k.at ? `，最近一次 ${pkDay(k.at)}` : ''}`, `This matter’s pages and files${k.at ? `, the latest ${pkDay(k.at)}` : ''}`))}">${say}</a>` : '';
}
function ovRow(r, j, top) {
  const open = OV.open.has(r.id), soft = r.sort === 'software', name = ovName(r), kept = ovKept(r);
  const sub = soft ? ((r.pack && r.pack.intro) || pkPath(r.key)) : (r.folder ? pkPath(r.key) : '');
  const caret = `<button type="button" class="x" data-ov-open="${esc(r.id)}" aria-expanded="${open}" title="${tt('更多', 'More')}" aria-label="${esc(tt(`${name}：更多`, `${name}: more`))}">${PK_DOWN}</button>`;
  const head = `<div class="c name"><a href="${r.has ? pkHref(r.id) : dkHref(r.id)}"><b>${esc(name)}</b></a>${ovState(r)}${sub || kept ? `<span class="sub" title="${esc([kept && ovKeptSay(r), sub].filter(Boolean).join(' · '))}">${kept}${kept && sub ? '<i> · </i>' : ''}${esc(sub)}</span>` : ''}</div>
    <div class="c act" title="${esc(ovBarsSay(r))}">${ovBars(r, top)}<span class="when" title="${tt('你最后一次对它说话', 'When you last spoke to it')}">${esc(ovWhen(r.said_at, j.now, tt('没说过', 'never')))}</span></div>`;
  const cells = soft ? `<div class="more"><div class="c c-code" data-l="${tt('代码', 'Code')}">${ovCode(r, j)}</div><div class="c dep" data-l="${tt('部署', 'Runs at')}">${ovDeploys(r)}</div><div class="c need" data-l="${tt('需求', 'Needs')}">${ovNeedCell(r)}</div><div class="c iss" data-l="${tt('问题', 'Issues')}">${ovIssues(r)}</div></div>
      <div class="c pack" data-l="${tt('档案', 'Package')}">${ovPackCell(r, j)}</div>`
    : `<div class="more"><div class="c c-now" data-l="${tt('现在', 'Now')}">${r.text || r.last ? `<span>${esc(r.text || r.last)}</span>` : OV_NIL}</div><div class="c files" data-l="${tt('资料', 'Files')}">${ovFilesCell(r, j)}</div></div>
      <div class="c pack">${r.folder && j.on ? (r.held ? `<span class="q">${tt('已暂停', 'held')}</span>` : '') + ovHold(r) : ''}</div>`;
  return `<li class="ov-row ${soft ? 's' : 'o'}${r.held ? ' held' : ''}${open ? ' open' : ''}" data-id="${esc(r.id)}">${head}${cells}${caret}${open ? ovDetail(r, j) : ''}</li>`;
}
// (a row of the folded list says how it is sorted, and for a matter with a folder that is the control too: pressed,
// the other sort, on the person's word; pressed again, back to what Sturnus reads from the folder)
function ovOldSort(r) {
  const soft = r.sort === 'software', l = soft ? tt('软件', 'software') : tt('其他', 'other'), mine = r.sort_by === 'you';
  if (!r.folder) return `<span class="q">${l}</span>`;
  const say = mine ? tt(`你归的类：${l}。点一下交回给 Sturnus 判断`, `Sorted as ${l} by you. Press to let Sturnus say`)
    : soft ? tt('归在软件项目。点一下归到其他事情', 'Sorted as software. Press to sort it as other') : tt('归在其他事情。点一下归到软件项目', 'Sorted as other. Press to sort it as software');
  return `<button type="button" class="ov-lnk q" data-ov-sort="${esc(r.id)}" data-to="${mine ? '' : soft ? 'other' : 'software'}" title="${esc(say)}" aria-label="${esc(say)}">${l}${mine ? tt('（你定的）', ' (yours)') : ''}</button>`;
}
function ovList(kind, rows, all, j, top) {
  const soft = kind === 'software';
  const heads = soft ? [['name', tt('项目', 'Project')], ['act', tt('你说的话', 'Your words')], ['c-code', tt('代码', 'Code')], ['dep', tt('部署', 'Runs at')], ['need', tt('需求', 'Needs')], ['iss', tt('问题', 'Issues')], ['pack', tt('档案', 'Package')]]
    : [['name', tt('事情', 'Matter')], ['act', tt('你说的话', 'Your words')], ['c-now', tt('现在', 'Now')], ['files', tt('资料', 'Files')], ['pack', tt('跟踪', 'Followed')]];
  const f = OV_FACTS.find(x => x[0] === OV.filter);
  return `<section class="ov-sec ${soft ? 's' : 'o'}"><h2>${soft ? tt('软件项目', 'Software') : tt('其他事情', 'Everything else')}<span>${f ? tt(`${rows.length} / ${all}`, `${rows.length} / ${all}`) : all}</span>${soft ? `<em>${tt('有源码，有架构：档案里看', 'With source and an architecture: in the package')}</em>` : `<em>${tt('有文件夹的列出资料，没有的只说状态', 'Files where there is a folder, else where it stands')}</em>`}</h2>
    ${rows.length ? `<div class="ov-th" aria-hidden="true">${heads.map(([k, l]) => `<span class="c ${k}">${l}</span>`).join('')}<span class="x"></span></div><ol class="ov-rows">${rows.map(r => ovRow(r, j, top)).join('')}</ol>` : `<p class="ov-q">${f ? tt('这一类里没有。', 'None of this sort.') : soft ? tt('这一个月没有动过的软件项目。', 'No software project moved this month.') : tt('这一个月没有别的事情。', 'Nothing else this month.')}</p>`}</section>`;
}

// ---------- the page ----------
// (before the first answer: the frame, with what other answers bring where it will stand. Nothing waits for git)
const ovWaitSay = short => (OV.fail ? (short ? tt('没读到', 'not read') : tt('这次没读成，过一会儿会再读。', 'It could not be read this time, and is read again shortly.')) : short ? tt('读取中……', 'Loading…') : tt('项目读取中……', 'Reading the projects…'));
const ovWait = () => `<header class="pk-head ov-head"><div class="t"><h1>${tt('总览', 'Overview')}</h1></div><p class="say ov-wait">${ovWaitSay()}</p></header>
  <div class="pk-body ov-body"><div id="ovTop" class="ov-plug"></div><div class="ov-keep"><span class="g"><b>${tt('项目档案', 'Packages')}</b><i class="ov-wait" data-short="1">${ovWaitSay(1)}</i></span></div>${ovFacts({ under: [] }, null)}<div id="ovFigs" class="ov-plug"></div><div id="ovPlug" class="ov-plug"></div>
    <div class="dk-wait ov-wait">${ovWaitSay()}</div></div>`;
function ovBuild() {
  OV.sig = '';
  $('#view').innerHTML = dkFrame(`<div class="dk-page pk-page ov-page"><div class="dk-panel pk-root ov-root" id="ov">${ovWait()}</div></div>`);
  if (!OV.busy) ovLoad(true);  // (one on its way is of now)
}
// (FN draws in EL, and the list stays where the person had it: the first row in sight before, of the lists or of the
// folded one, is at the same height after, whatever was opened or came in above it. With no row in sight the page
// stands above the lists, and is left as it stands)
function ovStay(el, fn) {
  const was = el.querySelector('.ov-body'), y = was ? was.scrollTop : 0, box = was ? was.getBoundingClientRect() : null;
  const mark = was && y ? [...was.querySelectorAll('.ov-row, .ov-old li')].find(x => { const b = x.getBoundingClientRect(); return b.bottom > box.top && b.top < box.bottom; }) : null;
  const markId = mark ? mark.dataset.id : '', markIn = mark && mark.matches('.ov-old li') ? '.ov-old li' : '.ov-row', markY = mark ? mark.getBoundingClientRect().top : 0;
  fn();
  const now = el.querySelector('.ov-body');
  if (now && y) {
    if (now !== was) now.scrollTop = y;  // (a part written in it has kept the place already: app.js's stayPut)
    const same = markId ? [...now.querySelectorAll(markIn)].find(x => x.dataset.id === markId) : null;
    if (same) now.scrollTop += same.getBoundingClientRect().top - markY;
  }
}
function ovDraw() {
  ovPage();
  // (what built-in plugins add to this page, below its counts: desk.js's dkPlugParts. One that grew by itself does not
  // push the lists away under the person's eyes; what the person opened in it opens where it stands)
  const el = $('#ov'), box = $('#ovPlug'), first = $('#ovTop'), figs = $('#ovFigs');
  if (first) dkPlugParts('top', first);  // (the person's own come first of all, and nothing over them moves them)
  if (!box) return;
  const draw = () => { if (typeof fgOver === 'function') fgOver(figs); dkPlugParts('over', box); };  // (figures.js comes after this script)
  if (Date.now() - OV.plugged < 2000) draw(); else ovStay(el, draw);
}
for (const on of ['click', 'keydown']) document.addEventListener(on, e => { if (route.name === 'over' && e.target.closest && e.target.closest('#ovTop, #ovFigs, #ovPlug')) OV.plugged = Date.now(); }, true);
function ovPage() {
  dkLoad();
  const el = $('#ov'), j = OV.j;
  if (!el) return;
  ovLoad();
  if (!j) { for (const x of el.querySelectorAll('.ov-wait')) { const say = ovWaitSay(x.dataset.short); if (x.textContent !== say) x.textContent = say; } return; }
  for (const id of OV.open) { const r = (j.rows || []).find(x => x.id === id); if (r && r.sort !== 'software' && r.there && j.on && !r.held) ovLoadFiles(id); }
  const sig = JSON.stringify([j.rows, j.on, j.mode, j.spend, j.late, j.weeks, OV.fail && j.now, [...OV.open], OV.filter, OV.span, OV.rest, Object.entries(OV.files).map(([k, f]) => [k, f.at, f.none]), LANG, phone()]);
  if (sig === OV.sig || underPress()) return;
  OV.sig = sig;
  const sp = ovSplit(j), top = Math.max(1, ...(j.rows || []).map(r => Math.max(...ovWeeks(r.days))));
  const f = OV_FACTS.find(x => x[0] === OV.filter);
  // (what had the keys before the page is drawn again has them after: the same control, and of several that are
  // named alike (a row's name and its "open the package" lead to one place) the one in the same place among them)
  const act = document.activeElement, at = act && el.contains(act) ? ovKey(act) : '';
  const atN = at ? [...el.querySelectorAll('button, a')].filter(x => ovKey(x) === at).indexOf(act) : -1;
  // (the plugins' own part of the page is not drawn anew with it: the same box is put back in its place)
  const kept = ['#ovTop', '#ovFigs', '#ovPlug'].map(s => [s, el.querySelector(s)]).filter(x => x[1]), inPlug = !!act && kept.some(x => x[1].contains(act));
  ovStay(el, () => {
    el.innerHTML = `<header class="pk-head ov-head"><div class="t"><h1>${tt('总览', 'Overview')}</h1></div>
      <p class="say">${tt(`在做的 ${sp.under.length} 件事：软件项目 ${sp.nSoft} 个，其他 ${sp.nOther} 件${sp.rest.length ? `；另有 ${sp.rest.length} 件一个月没动` : ''}。`, `${sp.under.length} matters under way: ${sp.nSoft} software, ${sp.nOther} other${sp.rest.length ? `; ${sp.rest.length} more untouched for a month` : ''}.`)}</p></header>
    <div class="pk-body ov-body"><div id="ovTop" class="ov-plug"></div>${ovKeep(j)}${ovFacts(sp, j)}${ovLate(j)}<div id="ovFigs" class="ov-plug"></div><div id="ovPlug" class="ov-plug"></div>
      <div class="ov-pans">${ovAttention(j, sp)}${ovRhythm(j)}${ovNeeds(j, sp)}</div>
      ${f ? `<p class="ov-only">${tt('只看：', 'Only: ')}<b>${tt(f[1], f[2])}</b><button type="button" class="ov-lnk" data-ov-filter="${f[0]}">${tt('看全部', 'Show all')}</button></p>` : ''}
      ${ovList('software', sp.soft, sp.nSoft, j, top)}${ovList('other', sp.other, sp.nOther, j, top)}
      ${sp.rest.length ? `<section class="ov-sec rest"><h2><button type="button" class="ov-fold" data-ov-rest aria-expanded="${OV.rest}">${PK_DOWN}${tt('一个月没动的', 'Untouched for a month')}</button><span>${sp.rest.length}</span></h2>
        ${OV.rest ? `<ol class="ov-old">${sp.rest.map(r => `<li data-id="${esc(r.id)}"><a href="${r.has ? pkHref(r.id) : dkHref(r.id)}">${esc(ovName(r))}</a>${ovOldSort(r)}<span class="q">${esc(ovWhen(r.at, j.now))}</span><span class="sw">${r.folder && j.on ? ovHold(r) : ''}</span></li>`).join('')}</ol>` : ''}</section>` : ''}
    </div>`;
    for (const [s, was] of kept) el.querySelector(s).replaceWith(was);
  });
  if (inPlug) act.focus({ preventScroll: true });
  if (at) { const same = [...el.querySelectorAll('button, a')].filter(x => ovKey(x) === at), again = same[atN] || same[0]; if (again) again.focus({ preventScroll: true }); }
}
// (what names a control across two drawings: what it does and to which matter, and for the two that open a row which
// of them it is; a link by where it leads and the row it is in)
const ovKey = x => {
  const d = x.dataset || {}, k = Object.keys(d).find(n => n.startsWith('ov')), row = x.closest ? x.closest('[data-id]') : null;
  // (the folded list's one control for a row's sort is the same control whatever it would do next)
  const cl = n => !!(x.classList && x.classList.contains(n));
  if (k) return `${k}=${d[k]}|${cl('q') && cl('ov-lnk') ? 'old' : d.to || ''}|${cl('x') ? 'x' : ''}`;
  return x.tagName === 'A' ? `a|${x.getAttribute('href')}|${row ? row.dataset.id : ''}` : '';
};

document.addEventListener('click', e => {
  if (route.name !== 'over' || !e.target.closest) return;
  const q = s => e.target.closest(s);
  let b;
  if ((b = q('[data-ov-filter]'))) { OV.filter = OV.filter === b.dataset.ovFilter ? '' : b.dataset.ovFilter; render(); return; }
  if ((b = q('[data-ov-span]'))) { OV.span = +b.dataset.ovSpan === 7 ? 7 : 30; store.set('deck.over.span', OV.span); render(); return; }
  if ((b = q('[data-ov-open]'))) { const id = b.dataset.ovOpen; if (OV.open.has(id)) OV.open.delete(id); else OV.open.add(id); render(); return; }
  if (q('[data-ov-rest]')) { OV.rest = !OV.rest; render(); return; }
  if (q('[data-ov-switch]')) { ovAct({ do: 'switch', on: !(OV.j && OV.j.on) }); return; }
  if ((b = q('[data-ov-mode]'))) { ovAct({ do: 'auto', mode: b.dataset.ovMode }); return; }
  if ((b = q('[data-ov-hold]'))) { const r = ((OV.j || {}).rows || []).find(x => x.id === b.dataset.ovHold); if (r) ovAct({ do: 'hold', id: r.id, on: !r.held }); return; }
  if ((b = q('[data-ov-sort]'))) { ovAct({ do: 'sort', id: b.dataset.ovSort, sort: b.dataset.to || '' }); return; }
  if ((b = q('[data-ov-write]'))) {
    const r = ((OV.j || {}).rows || []).find(x => x.id === b.dataset.ovWrite);
    if (!r) return;
    // (the line is set to this matter, as picking it there does)
    dkPutFor(r.id, tt('读一遍这个项目的代码和文档，照 amail pack format 的格式写一份项目档案，用 amail pack check 验过之后用 amail pack 交上来，rev 写你核对到的提交。', 'Read this project’s code and documents, write its package in the format amail pack format prints, check it with amail pack check and hand it in with amail pack, with rev at the commit you checked against.'));
  }
});

// (a project held or followed from its package's page: the overview's own row says so at once, and an answer of
// the overview's asked for before that is not shown)
PK.onAct = (body, j) => {
  OV.gen++; OV.at = 0;
  if (!(j && j.ok)) return;
  if (body.do === 'hold') {
    const r = ((OV.j || {}).rows || []).find(x => x.id === j.id);
    if (r) { r.held = !!j.held; if (r.held) ovHush(r); }
    OV.files = {};
  }
  if (body.do === 'auto' && j.mode && OV.j) OV.j.mode = j.mode;
};

// ---------- in the frame ----------
window.build = function () {
  OV2.build();
  if (route.name === 'over') ovBuild();
};
window.render = function () {
  OV2.render();
  if (S && route.name === 'over') ovDraw();
};
// (opened at this page: the scripts before this one read the address as they know it, so it is read again)
if (/^#\/(over|packs)$/.test(location.hash)) { for (const k in sig) delete sig[k]; route = parseRoute(); build(); render(); }
