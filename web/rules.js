// Sturnus: the rules the person's agents work by (docs/design/briefs/71-rules.md): whether a change is reviewed, by whom
// and how often, what sub-agents are for and what they run on, what new sessions use, and rules in words. Set for
// everything, for a workspace or for a project, the nearest that says something holds. And what is written already in
// the files the agents read by themselves, wherever that is, with a mark on what says otherwise than the rules here;
// it can be changed in place, and the last change taken back.
//
// The second half of the page 「Agent」 (agents.js draws the first and has the lists of models): #/rules, #/rules/w/ID,
// #/rules/p/ID. Loaded after agents.js and before kept.js, which draws its first page as it is read. What it asks the
// deck is GET /api/rules?of=PLACE (and &piece=ID for one piece whole); what the person sets goes as the action
// `agents`, a file changed as the action `rules`. Every word the deck sends is escaped before it is written into the
// page, but for a piece's own text, which goes through `md`.

'use strict';

// (`by`: each place as last read; `n` counts the readings that brought something new; `open`: the rows and pieces pulled
// open; `edit`: the drafts, what is typed over a piece, each by a number of its own; `words`: the rules in words of each
// place as typed and not yet kept; `turn`: what the person set or changed, one after the other, each on what the one
// before it left; `going`: how many changes of files are among it; `doing`: whether one is on its way to the deck;
// `files`: each file as last read, and `did`: what was changed in them from here, for `rlFollow`)
const RL = { of: '', by: {}, text: {}, n: 0, at: 0, busy: false, gen: 0, none: false, bad: false, open: new Set(), side: new Set(), q: '', about: '', wide: new Set(), whole: {}, edit: {}, drafts: 0, files: {}, did: [], words: {}, told: 'claude', going: 0, doing: 0, turn: Promise.resolve() };
const RL_ROWS = 6;  // (pieces of a group shown before 「还有 N 条」)
const RL_WHEN = { each: ['每次改动，合并前', 'Every change, before it is merged'], big: ['只有大的或有风险的', 'Only a large or risky one'], never: ['不用，除非我说', 'None, unless I ask'] };
const RL_SUBS = { free: ['由它自己判断', 'As it sees fit'], spare: ['只在做得更好或更省时', 'Only where one does it better or for less'], never: ['不用，除非我说', 'None, unless I ask'] };
const RL_ABOUT = [['review', '复查', 'Reviews'], ['subs', '子 agent', 'Sub-agents'], ['model', '模型和强度', 'Models, effort'], ['ship', '合并和发布', 'Merging, releases'], ['test', '测试', 'Tests'], ['look', '界面', 'Looks'], ['say', '用语', 'Wording'], ['safe', '安全', 'Safety'], ['other', '其他', 'Other']];
const rlHref = of => (of ? `#/rules/${of[0]}/${agE(of.slice(2))}` : '#/rules');
const rlJ = () => RL.by[RL.of] || null;

// ---------- reading ----------
// (an answer asked for before the person changed something says what was, one asked for while that is on its way may say
// either: neither is shown, and the page asks again)
const rlGen = () => (RL.doing ? -1 : RL.gen);
async function rlAsk(force) {
  if (RL.busy) { if (force) { await RL.run; return rlAsk(true); } return RL.run; }
  if (!force && (RL.doing || document.hidden || Date.now() - RL.at < 15000)) return;
  let done;
  RL.run = new Promise(r => { done = r; });
  RL.busy = true;
  const of = RL.of, gen = rlGen(), got = await rlRead(of), now = gen === RL.gen && of === RL.of;  // (still the place that is shown, and as it was asked)
  if (now) {
    if (got !== null) RL.none = !got;
    RL.bad = got === null;
    // (a project made one with another is that one: the address says so from now on)
    if (got && route.name === 'rules' && RL.by[of].of !== of) { RL.of = route.of = RL.by[of].of; for (const x of rlDrafts()) if (x.of === of) x.of = RL.of; RL.by[RL.of] = RL.by[of]; RL.text[RL.of] = RL.text[of]; delete RL.by[of]; delete RL.text[of]; RL.n++; history.replaceState(null, '', rlHref(RL.of)); routedAt = location.hash; }
  }
  RL.busy = false; RL.at = now ? Date.now() : 0;
  done();
  if (S) render();
}
// (true: read; false: there is no such place; null: no answer, or one asked for before something was changed)
async function rlRead(of) {
  const gen = rlGen(), stop = new AbortController(), late = setTimeout(() => stop.abort(), 30000);
  try {
    const r = await fetch(`/api/rules?of=${agE(of)}`, { cache: 'no-store', headers: { 'X-Lang': LANG }, signal: stop.signal });
    if (r.status === 401) location.reload();
    if (r.status === 404) { delete RL.by[of]; return false; }
    const text = r.ok ? await r.text() : '';
    if (!text || gen !== RL.gen) return null;
    if (text !== RL.text[of]) { RL.by[of] = JSON.parse(text); RL.text[of] = text; RL.n++; rlFollow(RL.by[of]); }
    return true;
  } catch { return null; } finally { clearTimeout(late); }
}
// (what a place says now, for what is set there next: read again where something was changed since)
const rlNow = async of => (RL.text[of] || await rlRead(of) ? RL.by[of] : null);
async function rlDo(what, body) {
  RL.gen++; AG.gen++; RL.doing++;
  const j = await api(what, body).catch(e => ({ ok: false, msg: tt(`没连上 sturnus 服务：${e.message}`, `The sturnus service did not answer: ${e.message}`) }));
  if (j.msg) toast(j.msg, !!j.ok);
  RL.gen++; AG.gen++; RL.doing--; RL.text = {};
  if (what === 'rules' && j.ok) {
    rlDid(body, j);
    const x = body.do === 'write' && rlDraft(body.piece);
    if (x) delete RL.edit[x.n];
  }
  await Promise.all([rlAsk(true), agAsk(true)]);
  return j;
}
// (a piece whole, read as it is opened, and again once its file was written)
function rlWhole(p) {
  const had = RL.whole[p.id];
  if (had && had.for === p.mark && !had.bad) return had.got;
  const w = RL.whole[p.id] = { for: p.mark };
  w.got = fetch(`/api/rules?piece=${agE(p.id)}`, { cache: 'no-store', headers: { 'X-Lang': LANG } }).then(r => r.json()).catch(() => null)
    .then(async j => {
      // (its file is another by now than the one that is listed, or lies elsewhere: the list is read again, and then this)
      if (j && j.ok && j.mark !== p.mark) { RL.text = {}; j = null; await rlAsk(true); }
      Object.assign(w, j && j.ok ? j : { bad: true, msg: (j || {}).msg || '' }); RL.n++; render(); return w;
    });
  return w.got;
}
const rlAll = w => (w.head || '') + (w.text || '');  // (all of a piece, with its heading or its front matter)

// ---------- drafts ----------
// A draft: `id`, the piece it is over; `base`, its file as it was read when that was last sure (one of `RL.files`), and
// `was`, the piece's id then; `sum`, what the piece says; `twin`: there was another in that file since that says it too,
// or may have been, as one was written from here; `lost`: nobody can tell any more which piece it is over, so it cannot
// be kept; `lone`: nor is there one it could stand with. (An id says which of its title a section is in its file: where
// one before it went, or came, the id is another's.)
const rlDrafts = () => Object.values(RL.edit), rlDraft = id => rlDrafts().find(x => x.id === id && !x.lone) || null;
const rlLeads = mark => String(mark || '').split('-')[1] || '';  // (where a file really lies: what stands after the `-` of a mark)
const rlOnly = (all, sum) => { const on = all.filter(p => p.sum === sum); return on.length === 1 ? on[0] : null; };  // (the one that says it, where there is one alone)
// (which piece of a file as it was, HAD, is which of it as it is NOW, somebody else having changed it, where that is sure:
// one that alone says what it says; and of several that say the same, one that has the same partner in every way to lay
// the two lists side by side with the most of them matched. `before[i][j]`: the most among the first I and J;
// `after[i][j]`: among the rest)
function rlSame(had, now) {
  const n = had.length, m = now.length, like = (i, j) => had[i].sum === now[j].sum;
  if (n === m && had.every((_, i) => like(i, i))) return had.map((p, i) => [p.id, now[i].id]);
  const grid = () => Array.from({ length: n + 1 }, () => Array(m + 1).fill(0)), before = grid(), after = grid();
  for (let i = 0; i < n; i++) for (let j = 0; j < m; j++) before[i + 1][j + 1] = like(i, j) ? before[i][j] + 1 : Math.max(before[i][j + 1], before[i + 1][j]);
  for (let i = n - 1; i >= 0; i--) for (let j = m - 1; j >= 0; j--) after[i][j] = like(i, j) ? after[i + 1][j + 1] + 1 : Math.max(after[i + 1][j], after[i][j + 1]);
  const most = after[0][0];
  return had.flatMap((p, i) => {
    const one = rlOnly(had, p.sum) && rlOnly(now, p.sum);
    if (one) return [[p.id, one.id]];
    if (before[i].some((x, j) => x + after[i + 1][j] === most)) return [];  // (as many are matched without it)
    const on = now.filter((_, j) => like(i, j) && before[i][j] + 1 + after[i + 1][j + 1] === most);
    return on.length === 1 ? [[p.id, on[0].id]] : [];
  });
}
// (the same after a change from here, BY: what stood before the piece that was changed, the `k`th, is where it was, and
// the `rest` that stood after it are as far from the end)
const rlBeside = (had, now, by) => had.flatMap((p, i) => { const q = i < by.k ? now[i] : i >= had.length - by.rest ? now[i - had.length + now.length] : null; return q && q.sum === p.sum ? [[p.id, q.id]] : []; });
// (a file changed from here, by BODY, and what the deck said of it, J: how its next reading comes to be, where that goes by
// `mark`. What is taken back is known by when it had been done)
function rlDid(body, j) {
  const back = body.do === 'undo' && RL.did.find(d => d.at === j.at), plain = s => String(s || '').replace(/\r/g, '').trim();
  for (const f of Object.values(RL.files)) {
    const k = f.mark === body.mark ? f.all.findIndex(p => p.id === body.piece) : -1, undone = back && back.show === f.show;
    if (k < 0 && !undone) continue;
    const by = undone ? back : { at: j.at, show: f.show, was: f.mark, now: j.mark, k, rest: f.all.length - k - 1, sum: f.all[k].sum };
    if (!undone) RL.did = [...RL.did.slice(-29), by];
    const known = !undone || f.mark === by.now, cut = known ? f.all.slice(by.k, f.all.length - by.rest) : [];
    f.next = known ? { mark: undone ? by.was : by.now, k: by.k, rest: by.rest, cut } : null;
    // (what a draft is over may be what was changed so; and where the like of it was put in, it is not known by what it says)
    for (const x of rlDrafts()) if (x.show === f.show && (cut.some(p => p.id === x.id) || (undone ? x.sum === by.sum : plain(body.text).includes(plain(x.from))))) x.twin = true;
  }
}
// (a draft begun on P, which is whole W, in its row of ROW (`rlPiece`): on the file as it is listed, and as it was last
// read; nor while something is on its way that may change it)
function rlBegin(p, w, row) {
  const base = RL.files[p.show], n = String(++RL.drafts), text = rlAll(w);
  if (w.mark !== p.mark || base.mark !== p.mark || RL.going) return null;
  return RL.edit[n] = { n, id: p.id, was: p.id, sum: p.sum, base, twin: false, lost: false, lone: false, of: RL.of, at: row, up: row || p.of === RL.of ? '' : `up|${p.of}`, show: p.show, title: rlTitle(p), repo: w.repo, text, from: text };
}
const rlShow = x => { RL.open.add(`${x.at}|${x.id}`); if (x.up) RL.open.add(x.up); };  // (a draft seen where it was begun)
// (a place read anew, J: what stands open and what is typed go with their own pieces)
function rlFollow(j) {
  const files = {}, ways = {}, to = new Map(), taken = new Set();
  for (const p of j.pieces || []) (files[p.show] = files[p.show] || []).push(p);
  for (const [show, all] of Object.entries(files)) {
    all.sort((x, y) => x.line - y.line);
    const had = RL.files[show] || { all: [] }, did = had.next, by = did && did.mark === all[0].mark ? did : null;
    // (somebody else changed it right after: what was changed from here is not there any more all the same)
    const way = by ? rlBeside(had.all, all, by) : rlSame(did ? had.all.filter(p => !did.cut.includes(p)) : had.all, all);
    ways[show] = { had, by, way: new Map(way) };
    RL.files[show] = { show, mark: all[0].mark, all };
    // (and what was changed from here stands where the piece did, under whatever title)
    if (by && by.k < Math.min(had.all.length, all.length) - by.rest) way.push([had.all[by.k].id, all[by.k].id]);
    for (const [x, y] of way) { to.set(x, y); taken.add(y); }
  }
  const stood = [...RL.open].map(k => [k.slice(0, k.lastIndexOf('|') + 1), k.slice(k.lastIndexOf('|') + 1)]);
  RL.open = new Set(stood.flatMap(([at, id]) => (to.has(id) ? [at + to.get(id)] : taken.has(id) ? [] : [at + id])));
  const held = new Set(), unsure = [];
  // (one that is found again does not take the place of one that was begun there since)
  for (const x of rlDrafts().sort((x, y) => x.lost - y.lost)) {
    if (!files[x.show]) { if (x.of === j.of) x.lost = x.lone = true; continue; }  // (its file is gone from there)
    // (from the reading in which it was last sure, one to the next. What could not be told at one of them cannot be told
    // later by what is left; but there may be one again that alone says what it does, or the file as it was)
    const { had, by, way } = ways[x.show], now = RL.files[x.show], next = x.base === had, alone = rlOnly(x.base.all, x.sum) && rlOnly(now.all, x.sum);
    const id = x.base.mark === now.mark ? x.was : next && by ? way.get(x.was) : x.twin ? '' : next ? way.get(x.was) : alone && alone.id;
    // (a link that leads to another file now: that one was not being changed)
    if (!id || held.has(id) || rlLeads(now.mark) !== rlLeads(x.base.mark)) { unsure.push(x); continue; }
    held.add(id);
    const rows = stood.filter(o => o[1] === x.id), lone = x.lone;
    Object.assign(x, { id, was: id, base: now, twin: false, lost: false, lone: false });
    // (it is seen where it was: in a row that stands open)
    if (!lone) for (const [at] of rows) RL.open.add(at + id);
    else if (x.of === RL.of) rlShow(x);
  }
  // (the others go on standing where they stood, one at a piece; those that cannot, by themselves, until they are sure)
  for (const x of unsure) {
    const id = to.get(x.id) || x.id, lone = x.lone || held.has(id) || !to.has(x.id) && taken.has(id) || !files[x.show].some(p => p.id === id);
    if (!lone) held.add(id);
    // (where several said the same, one that is left alone later may be any of them)
    Object.assign(x, lone ? { lost: true, lone } : { id, lost: true }, { twin: x.twin || files[x.show].filter(p => p.sum === x.sum).length > 1 });
  }
}

// ---------- what is known ----------
const rlScope = of => ((rlJ() || {}).scopes || []).find(x => x.id === of) || null;
// (a place in words: whose rule it is)
function rlName(of, here = '') {
  if (of === RL.of && here) return here;
  const x = rlScope(of);
  return !of ? tt('全局', 'everywhere') : of[0] === 'w' ? tt(`工作区 ${x ? x.name : ''}`, `workspace ${x ? x.name : ''}`) : x ? x.name : '';
}
// (Chinese words after a name: a space where the name does not end in Chinese itself)
const rlAnd = (name, more) => name + (/[\x21-\x7e]$/.test(name) ? ' ' : '') + more;
const rlOn = (kind, p) => [p.model && agFull(kind, p.model), p.effort].filter(Boolean).join(' · ');
const rlWho = w => [FULL[w.kind] || w.kind, rlOn(w.kind, w), w.fast === true ? tt('开 Fast', 'with Fast') : w.fast === false ? tt('不开 Fast', 'without Fast') : ''].filter(Boolean).join(' · ');
const rlRounds = n => (n === 1 ? tt('最多 1 轮', 'one round') : tt(`最多 ${n} 轮`, `at most ${n} rounds`));
const rlOther = w => (w.kind === 'ask' ? tt('停下来告诉我', 'stop and tell me') : rlWho(w));
// what holds of a rule, a part at a time: [its name, what it says]
function rlParts(key, h) {
  const r = h.review || {}, s = h.subs || {}, out = [];
  if (key === 'review') {
    if (r.when) out.push(['', tt(...RL_WHEN[r.when])]);
    if (r.when === 'never') return r.by ? [...out, [tt('要做时由', 'then by'), rlWho(r.by)]] : out;
    if (r.by) out.push([tt('谁来', 'by'), rlWho(r.by)]);
    if (r.rounds) out.push(['', rlRounds(r.rounds)]);
    if (r.other) out.push([tt('跑不成时', 'if it cannot run'), rlOther(r.other)]);
  } else if (key === 'subs') {
    if (s.when) out.push(['', tt(...RL_SUBS[s.when])]);
    for (const k of AGK) if (s[k] && rlOn(k, s[k])) out.push([tt(`${FULL[k]} 的用`, `${FULL[k]}’s on`), rlOn(k, s[k])]);
  } else if (key === 'model') {
    for (const k of AGK) if (rlOn(k, h[k] || {})) out.push([FULL[k], rlOn(k, h[k])]);
  }
  return out;
}
// (where the parts of a rule are said, each place once)
function rlFrom(key) {
  const f = (rlJ() || {}).from || {}, all = key === 'model' ? [f.claude, f.codex] : [f[key]];
  return [...new Set(all.flatMap(x => Object.values(x || {})))].sort((a, b) => (b === RL.of) - (a === RL.of));
}
const rlAbout = key => ((rlJ() || {}).pieces || []).filter(p => p.about.includes(key));
const rlOff = key => ((rlJ() || {}).pieces || []).filter(p => p.off.includes(key));
const rlWords = () => String(((rlJ() || {}).own || {}).words || '');
const rlLines = text => String(text || '').split('\n').map(x => x.trim()).filter(Boolean);

// ---------- one choice each, beside what it is of ----------
// (what a choice left alone means here: what the place round this one says, or that nothing does)
function rlUnset(rule, part, say) {
  const r = (rlJ() || {}).round || {}, of = ((r.from || {})[rule] || {})[part];
  return of == null ? tt('没设', 'Not set') : say ? tt(`跟${rlName(of)}：${say}`, `As ${rlName(of)}: ${say}`) : tt(`跟${rlName(of)}`, `As ${rlName(of)}`);
}
const rlPick = (at, list, v, first, label, cls = '') => `<select class="ag-sel ${cls}" data-rl-set="${at}" aria-label="${esc(label)}">${agOpts(list, v || '', first)}</select>`;
const rlField = (label, body, note = '') => `<div class="rl-f"><span class="l">${label}</span><div class="c">${body}</div>${note ? `<p>${note}</p>` : ''}</div>`;
// (the choice of when: few of them, each in words, so all are in sight)
function rlWhen(rule, words) {
  const j = rlJ(), v = (j.own[rule] || {}).when || '', up = ((j.round.holds || {})[rule] || {}).when, one = (x, say) => `<button type="button" aria-pressed="${x === v}" class="${x ? '' : 'un'}${x === v ? ' on' : ''}" data-rl-when="${rule}:${x}">${esc(say)}</button>`;
  return `<div class="rl-ch" role="group" aria-label="${tt('什么时候', 'When')}">${one('', rlUnset(rule, 'when', up && tt(...words[up])))}${Object.keys(words).map(x => one(x, tt(...words[x]))).join('')}</div>`;
}
// (a model and an effort of KIND at AT, `review.by` or `subs.claude`; OWN: said here, UP: what holds without it, each
// said at the place `none.at` names; NONE: what stands where neither says one)
function rlOnPick(kind, at, own, up, none) {
  const m = agModels(kind).find(x => x.id === (own.model || up.model)), eff = (m && m.efforts && m.efforts.length ? m.efforts : AG_EFFORTS).map(x => [x, x]), say = x => (up[x] ? (x === 'model' ? agFull(kind, up.model) : up.effort) : ''), first = x => (say(x) ? tt(`跟${none.at(x)}：${say(x)}`, `As ${none.at(x)}: ${say(x)}`) : none[x]);
  return `<select class="ag-sel" data-rl-set="${at}.model" aria-label="${esc(tt('模型', 'model'))}">${agModelOpts(kind, own.model || '', first('model'))}</select>${rlPick(`${at}.effort`, eff, own.effort, first('effort'), tt('思考强度', 'effort'), 'eff')}`;
}
// (who does it: an agent, what it runs on, and for Codex whether with Fast. All of it is said at one place: one set here
// takes the place of the other place's whole)
function rlWhoPick(part, asks) {
  const j = rlJ(), own = (j.own.review || {})[part], up = ((j.round.holds || {}).review || {})[part], w = own || up || {}, kinds = AGK.filter(k => (agOf(k) || {}).here !== false).map(k => [k, FULL[k]]);
  const none = { at: () => '', model: tt('它默认的模型', 'Its usual model'), effort: tt('它默认的强度', 'Its usual effort') };
  const kind = rlPick(`review.${part}.kind`, asks ? [['ask', rlOther({ kind: 'ask' })], ...kinds] : kinds, own ? own.kind : '', rlUnset('review', part, up && (part === 'other' ? rlOther(up) : rlWho(up))), tt('哪个 agent', 'which agent'), 'who');
  if (!AGK.includes(w.kind) || !own) return kind;
  const fast = own.fast === true ? 'on' : own.fast === false ? 'off' : '';
  return `${kind}${rlOnPick(own.kind, `review.${part}`, own, {}, none)}${own.kind === 'codex' ? rlPick(`review.${part}.fast`, [['off', tt('不开 Fast', 'Without Fast')], ['on', tt('开 Fast', 'With Fast')]], fast, tt('Fast 照它的设置', 'Fast as it is set'), 'Fast', 'eff') : ''}`;
}

// ---------- the rules, a row each, pulled open for their choices ----------
const rlFoundIn = key => { const all = rlAbout(key).sort((a, b) => b.off.length - a.off.length); return all.length ? `<div class="rl-ev"><h4>${esc(tt(`写到它的地方：${all.length} 处`, `Written about it: ${all.length}`))}${rlOff(key).length && !phone() ? `<button type="button" class="btn sm" data-rl-align="${key}">${tt('让会话去改', 'Have a session change them')}</button>` : ''}</h4>${all.slice(0, RL.wide.has('ev|' + key) ? 200 : RL_ROWS).map(p => rlPiece(p, key)).join('')}${all.length > RL_ROWS && !RL.wide.has('ev|' + key) ? rlMore('ev|' + key, all.length - RL_ROWS) : ''}</div>` : ''; };
const rlMore = (key, n) => `<button type="button" class="ks-more rl-more" data-rl-wide="${esc(key)}">${chev(false)}${tt(`还有 ${n} 条`, `${n} more`)}</button>`;
function rlGuess() {
  const g = (rlJ() || {}).guess;
  if (!g || !g.by) return '';
  return `<div class="rl-guess"><span>${esc(tt(`这里没设过。${g.show} 的「${g.title}」写着：`, `Not set here. “${g.title}” in ${g.show} says: `))}<b>${esc([rlWho(g.by), g.rounds ? rlRounds(g.rounds) : ''].filter(Boolean).join(tt('，', ', ')))}</b></span><button type="button" class="btn" data-rl-take>${esc(g.of === RL.of ? tt('设成规则', 'Make it the rule') : tt(`设成${rlName(g.of)}的规则`, `Make it the rule for ${rlName(g.of)}`))}</button></div>`;
}
const RL_RULES = {
  review: { name: ['复查', 'Reviews'], body: () => `${rlGuess()}
      ${rlField(tt('什么时候', 'When'), rlWhen('review', RL_WHEN))}
      ${rlField(tt('谁来复查', 'By whom'), rlWhoPick('by', false), ((rlJ().holds || {}).review || {}).when === 'never' ? tt('你说要复查时，由它来做。', 'Who does it when you ask for one.') : tt('由没写这段代码的 agent 来做。', 'An agent that did not write the change.'))}
      ${((rlJ().holds || {}).review || {}).when === 'never' ? '' : `${rlField(tt('一次改动最多', 'For one change'), rlPick('review.rounds', Array.from({ length: rlJ().rounds_most || 9 }, (_, i) => i + 1).map(n => [String(n), n === 1 ? tt('1 轮', '1 round') : tt(`${n} 轮`, `${n} rounds`)]), String((rlJ().own.review || {}).rounds || ''), rlUnset('review', 'rounds', (r => r && tt(`${r} 轮`, `${r}`))(((rlJ().round.holds || {}).review || {}).rounds)), tt('最多几轮', 'rounds at most')), tt('有一轮没发现严重问题就合入，不必跑满。', 'It is merged as soon as a round finds nothing serious.'))}
      ${rlField(tt('它跑不成时', 'If it cannot run'), rlWhoPick('other', true))}`}` },
  subs: { name: ['子 agent', 'Sub-agents'], body: () => `${rlField(tt('什么时候用', 'When'), rlWhen('subs', RL_SUBS))}
      ${AGK.filter(k => (agOf(k) || {}).here).map(k => { const j = rlJ(), up = ((j.round.holds || {}).subs || {})[k] || {}, of = (j.round.from || {}).subs || {}; return rlField(tt(`${FULL[k]} 的用`, `${FULL[k]}’s run on`), rlOnPick(k, `subs.${k}`, (j.own.subs || {})[k] || {}, up, { at: x => rlName(of[`${k}.${x}`] || ''), model: tt('没设：跟主会话', 'Not set: as its session'), effort: tt('没设：跟主会话', 'Not set: as its session') })); }).join('')}
      <p class="rl-n">${tt('自己的定义里写了模型的子 agent（像 worker-opus），照它的定义；要改就在下面打开它改。从 Sturnus 开的会话由程序直接带上这个设置，你在终端里手动开的只会读到这条规则。', 'A sub-agent whose definition names a model keeps that one; open it below to change it. Sessions started from Sturnus are given this by their program; one you open by hand in a terminal only reads the rule.')}</p>` },
  model: { name: ['新会话用什么', 'New sessions use'], body: () => rlModels() },
  words: { name: ['其他规则', 'Other rules'], body: () => rlWordsHtml() },
  starts: { name: ['会话自己开会话', 'Starting sessions'], only: '', body: () => agStartsHtml() },
  trust: { name: ['信任目录', 'Trusting folders'], only: '', body: () => agTrustHtml() },
  told: { name: ['agent 读到的原话', 'As agents read it'], body: () => rlTold() },
};
function rlModels() {
  const j = rlJ(), rows = AGK.filter(k => (agOf(k) || {}).here).map(k => {
    const up = (j.round.holds || {})[k] || {}, own = (agOf(k) || {}).own || {}, f = (j.round.from || {})[k] || {};
    const first = x => { const v = up[x] || own[x], say = v && (x === 'model' ? agFull(k, v) : v); return up[x] ? tt(`跟${rlName(f[x])}：${say}`, `As ${rlName(f[x])}: ${say}`) : say ? tt(`它自己的：${say}`, `Its own: ${say}`) : tt('它自己的', 'Its own'); };
    return rlField(`<span class="who">${mark(k, '', 'xs')}${esc(FULL[k])}</span>`, agSelects(k, j.own[k] || {}, { model: first('model'), effort: first('effort'), of: up.model || own.model }, 'data-rl-new'));
  }).join('');
  return `${rows}<p class="rl-n">${RL.of ? tt('在这里开的新会话用它；没单独设的往上跟。', 'New sessions here are given this; what is not set is as in the places round it.') : tt('从这里开的新会话用它。也写进 agent 自己的设置，你在终端里手动开的也一样；只有 Claude Code 的强度写不进去，手动开时它用自己的。', 'New sessions started from here are given this. It is written into the agent’s own settings too, for those you open by hand in a terminal; only Claude Code’s effort cannot be, and there it uses its own.')} <a class="lnk" href="#/agents">${tt('给已有的会话换模型', 'Change the model of the sessions there are')}</a></p>`;
}
function rlWordsHtml() {
  const j = rlJ(), had = rlWords(), text = RL.words[RL.of] ?? had, most = j.words_most || 2000, n = [...text].length, dirty = text.trim() !== had.trim();
  const up = (j.words || []).filter(w => w.of !== RL.of && w.text), folder = !RL.of || RL.of[0] === 'w' || (rlScope(RL.of) || {}).show;
  return `${up.map(w => `<div class="rl-up"><span>${esc(tt(rlAnd(rlName(w.of), '的也会读到'), `Those for ${rlName(w.of)} are read too`))} <a class="lnk" href="${rlHref(w.of)}">${tt('去改', 'Change them')}</a></span><ul>${rlLines(w.text).map(x => `<li>${esc(x)}</li>`).join('')}</ul></div>`).join('')}
    ${folder ? `<textarea class="area" id="rlWords" rows="${Math.max(4, Math.min(14, text.split('\n').length + 1))}" maxlength="${most * 2}" data-rl-words aria-label="${tt('其他规则，一行一条', 'Other rules, one a line')}" placeholder="${tt('一行一条。例如：先跑测试再说做完\n提交说明用英文\n界面文案不用比喻', 'One a line, e.g. Run the tests before you call it done.\nCommit messages in English.')}">${esc(text)}</textarea>
    <div class="ag-wf"><span class="hint">${tt('哪种 agent 都会读到；当场说的话比它优先。', 'Read by every agent, whichever it is; what you say in the session goes before it.')}</span><span class="n${n > most ? ' bad' : ''}" id="rlWordsN">${n > most * .8 ? `${n} / ${most}` : ''}</span><button type="button" class="btn primary" data-rl-wsave ${dirty && n <= most ? '' : 'disabled'}>${tt('保存', 'Save')}</button></div>`
      : `<p class="rl-n">${tt('这个项目没有自己的文件夹，写给它的话没法送到它的会话里：写在全局或工作区里。', 'This project has no folder of its own, so words for it would not reach its sessions: write them for its workspace or for everywhere.')}</p>`}`;
}
function rlTold() {
  const t = (rlJ() || {}).told || {}, same = t.claude === t.codex, kind = same || !t[RL.told] ? 'claude' : RL.told, text = t[kind] || t.codex || '';
  if (!text) return `<p class="rl-n">${tt('现在什么都没设，会话只读自己的文件。', 'Nothing is set: sessions read their own files only.')}</p>`;
  return `${same ? '' : `<div class="rl-ch" role="group" aria-label="${tt('哪个 agent 读到的', 'Which agent is told')}">${AGK.map(k => `<button type="button" aria-pressed="${k === kind}" class="${k === kind ? 'on' : ''}" data-rl-told="${k}">${esc(FULL[k])}</button>`).join('')}</div>`}<pre class="rl-pre">${esc(text)}</pre>
    <p class="rl-n">${tt('每条会话开始时读到。这里改了之后，开着的会话在下一轮、或过一会儿就会读到新的；命令行里用 amail rules 也能看。', 'Every session reads it as it begins. When something changes here, one that is open is told with its next turn or a little later; amail rules shows it at the command line.')}</p>`;
}
// (a rule in its row: what holds, where from, what says otherwise)
function rlSay(key) {
  const j = rlJ(), n = rlAbout(key).length, none = say => `<span class="no">${esc(say)}</span>`;
  if (key === 'words') {
    const all = (j.words || []).flatMap(w => rlLines(w.text).map(x => [w.of, x])), own = all.filter(x => x[0] === RL.of), first = (own[0] || all[0] || [])[1];
    return first ? `<span class="pt">${esc(tt(`${all.length} 条`, `${all.length}`))}</span><span class="pt cut">${esc(first)}</span>` : none(tt('没写', 'None written'));
  }
  if (key === 'starts') { const x = (AG.j || {}).starts || { day: [] }; return `<span class="pt">${x.on ? tt('可以', 'Allowed') : tt('不可以', 'Not allowed')}</span>${x.day.length ? `<span class="pt">${esc(tt(`最近 24 小时开了 ${x.day.length} 条`, `${x.day.length} in the last 24 hours`))}</span>` : ''}`; }
  if (key === 'trust') return `<span class="pt">${(AG.j || {}).trust ? tt('缺省信任', 'By default') : tt('不自动信任', 'Not by default')}</span>`;
  if (key === 'told') { const t = String(((j.told || {}).claude) || (j.told || {}).codex || ''); return t ? `<span class="pt cut">${esc(tt(`${rlLines(t).length} 段，按上面设的写成`, `${rlLines(t).length} paragraphs, made of what is set above`))}</span>` : none(tt('没有：上面都没设', 'Nothing: none is set above')); }
  const parts = rlParts(key, j.holds || {});
  if (parts.length) return parts.map(([l, v]) => `<span class="pt">${l ? `<i>${esc(l)}</i>` : ''}${esc(v)}</span>`).join('');
  if (key === 'model') { const own = AGK.filter(k => (agOf(k) || {}).here).map(k => [k, rlOn(k, (agOf(k) || {}).own || {})]).filter(x => x[1]); return none(tt('没设，各用自己的', 'Not set: each its own')) + own.map(([k, v]) => `<span class="pt no"><i>${esc(FULL[k])}</i>${esc(v)}</span>`).join(''); }
  const g = key === 'review' ? j.guess : null;
  return none(g ? tt('没设；文件里写着', 'Not set; a file says') : n ? tt(`没设；有 ${n} 处写到它`, `Not set; written about in ${n} places`) : tt('没设，由 agent 自己判断', 'Not set: the agent decides')) + (g ? `<span class="pt no">${esc([rlWho(g.by), g.rounds ? rlRounds(g.rounds) : ''].filter(Boolean).join(tt('，', ', ')))}</span>` : '');
}
function rlRowsHtml() {
  return Object.keys(RL_RULES).filter(k => RL_RULES[k].only == null || RL_RULES[k].only === RL.of).map(key => {
    const open = RL.open.has(key), from = ['review', 'subs', 'model'].includes(key) ? rlFrom(key).map(of => rlName(of, RL.of ? tt('这里设的', 'set here') : '')) : [], off = ['review', 'subs', 'model'].includes(key) ? rlOff(key).length : 0;
    return `<section class="rl-r${open ? ' open' : ''}" data-rl-row="${key}"><button type="button" class="rl-h" data-rl-open="${key}" aria-expanded="${open}"><b>${esc(tt(...RL_RULES[key].name))}</b><span class="say">${rlSay(key)}</span>
      <span class="tail">${off ? `<em class="off">${esc(tt(`${off} 处写的不一样`, `${off} ${off === 1 ? 'says' : 'say'} otherwise`))}</em>` : ''}${from.length && RL.of ? `<small>${esc(from.join(tt('、', ', ')))}</small>` : ''}</span>${chev(false)}</button>
      ${open ? `<div class="rl-b">${RL_RULES[key].body()}${['review', 'subs'].includes(key) ? rlFoundIn(key) : ''}</div>` : ''}</section>`;
  }).join('');
}

// ---------- what is written already, wherever it is ----------
// (who reads a piece, and when)
function rlReads(p) {
  const who = p.claude && p.codex ? tt('Claude Code 和 Codex', 'Claude Code and Codex') : p.claude ? 'Claude Code' : p.codex ? 'Codex' : '';
  if (p.what === 'note') return p.listed ? tt('Claude Code 的记忆：开始时读到索引里的那一行，用到时才读全文', 'Claude Code’s memory: its line in the index is read at a start, the note itself when it is wanted') : tt('Claude Code 的记忆，但索引里没有它：会话不会知道有这条', 'Claude Code’s memory, but its index does not list it: no session knows of it');
  if (p.what === 'agent') return tt(`${who} 启动这个子 agent 时用`, `Used when ${who} starts this sub-agent`);
  if (p.what === 'skill') return tt('用到这个技能时才读', 'Read when the skill is used');
  if (p.what === 'setting') return tt(`${who} 自己的设置`, `${who}’s own setting`);
  return !who ? tt('现在没有 agent 会读它', 'No agent reads it now') : p.wanted ? tt(`${who} 用到相关文件时才读`, `${who} reads it when it comes to the files it is for`) : tt(`${who} 每条会话开始时读`, `${who} reads it as each session begins`);
}
// (the settings of the agents that are listed, in words: their own names stand beside them)
const RL_SETS = {
  model: ['的模型', '’s model'], effortLevel: ['的思考强度', '’s effort'], language: ['回答用的语言', '’s language'], outputStyle: ['回答的样式', '’s output style'],
  'env.ANTHROPIC_MODEL': ['的模型（环境变量）', '’s model (environment)'], 'env.CLAUDE_CODE_EFFORT_LEVEL': ['的思考强度（环境变量）', '’s effort (environment)'],
  'env.CLAUDE_CODE_SUBAGENT_MODEL': ['子 agent 的模型', '’s sub-agents: model'], 'env.CLAUDE_CODE_SUBAGENT_EFFORT': ['子 agent 的思考强度', '’s sub-agents: effort'], 'env.CLAUDE_CODE_SUBAGENT_MODEL_FORCE': ['子 agent 一律用同一个模型', '’s sub-agents: one model for all'],
  'permissions.deny': ['不许用子 agent', ': no sub-agents'],
  model_reasoning_effort: ['的思考强度', '’s effort'], service_tier: ['开不开 Fast', ': Fast or not'], review_model: ['自带的 /review 用的模型', '’s own /review: model'],
  'agents.enabled': ['能不能用子 agent', ': sub-agents or none'], 'agents.default_subagent_model': ['子 agent 的模型', '’s sub-agents: model'], 'agents.default_subagent_reasoning_effort': ['子 agent 的思考强度', '’s sub-agents: effort'], 'agents.max_concurrent_threads_per_session': ['同时最多几个子 agent', ': sub-agents at once'],
};
const RL_VALUES = { service_tier: { fast: ['开', 'on'], default: ['不开', 'off'] }, 'agents.enabled': { true: ['能', 'yes'], false: ['不能', 'no'] } };
const rlTitle = p => { const s = p.what === 'setting' && RL_SETS[p.title], who = FULL[p.codex ? 'codex' : 'claude']; return s ? tt(`${who} ${s[0]}`, who + s[1]) : p.title || p.show; };
const rlValue = p => { const v = (RL_VALUES[p.title] || {})[p.model]; return v ? tt(...v) : p.title === 'model' ? agFull(p.codex ? 'codex' : 'claude', p.model) : p.model; };
// (where a piece stands, in few words, for a list of pieces from several places)
const rlSrc = p => [rlName(p.of), p.what === 'text' ? p.show.replace(/^.*\//, '') : p.what === 'note' ? tt('记忆', 'memory') : p.what === 'agent' ? tt('子 agent 的定义', 'definition') : p.what === 'skill' ? tt('技能', 'skill') : tt('设置', 'settings')].filter(Boolean).join(tt(' · ', ' · '));
const rlNames = p => (p.what === 'setting' ? p.title : p.what === 'agent' ? rlOn(p.codex ? 'codex' : 'claude', p) || tt('没写模型', 'names no model') : [...new Set([...p.review, ...p.subs])].join(tt('、', ', ')));
// (IN: the rule in whose row it stands, '' in the list of all: opened in the one, it stays shut in the other)
function rlPiece(p, at = '') {
  const key = `${at}|${p.id}`, open = RL.open.has(key), names = rlNames(p), first = p.what === 'setting' ? rlValue(p) : p.first, off = at ? p.off.includes(at) : p.off.length > 0;
  return `<div class="rl-p${open ? ' open' : ''}"><button type="button" class="rl-ph" data-rl-piece="${esc(key)}" aria-expanded="${open}"><b>${esc(rlTitle(p))}</b><span class="t">${at ? `<i>${esc(rlSrc(p))}</i>` : ''}${esc(first)}</span>
      <span class="rl-m">${off ? `<em class="off">${at ? tt('写的不一样', 'says otherwise') : esc(tt(`${p.off.map(x => tt(...RL_RULES[x].name)).join('、').replace(/\w$/, '$& ')}写的不一样`, `says otherwise on ${p.off.map(x => tt(...RL_RULES[x].name).toLowerCase()).join(', ')}`))}</em>` : ''}${names ? `<code>${esc(names)}</code>` : ''}</span>${chev(false)}</button>
    ${open ? `<div class="rl-pb">${rlPieceBody(p)}</div>` : ''}</div>`;
}
function rlPieceBody(p) {
  const w = RL.whole[p.id] && RL.whole[p.id].for === p.mark ? RL.whole[p.id] : null, e = rlDraft(p.id), kind = p.codex ? 'codex' : 'claude';
  const where = `<p class="rl-pm"><code>${esc(p.show)}${p.what === 'text' && p.line > 1 ? ':' + p.line : ''}</code>${p.leads ? `<span>${esc(tt(`实际在 ${p.leads}`, `really ${p.leads}`))}</span>` : ''}<span>${esc(rlReads(p))}</span>${p.via ? `<span>${esc(tt(`由 ${p.via} 带入`, `brought in by ${p.via}`))}</span>` : ''}${p.at ? `<span>${esc(tt(`${agoT(p.at)}改过`, `changed ${agoT(p.at)}`))}</span>` : ''}</p>`;
  if (!w && !e) rlWhole(p);
  if (!e && !(w && (w.ok || w.bad))) return `<p class="rl-n">${tt('正在读…', 'Reading…')}</p>${where}`;
  if (!e && w.bad) return `<p class="rl-n">${esc(w.msg || tt('没读出来，关上再打开试一次', 'It could not be read: shut it and open it again'))}</p>${where}`;
  if (e) return rlTyped(e) + where;
  const pick = p.what === 'agent' && w.open ? rlField(tt('用', 'Runs on'), `<select class="ag-sel" data-rl-def="${esc(p.id)}:model" aria-label="${esc(tt('模型', 'model'))}">${agModelOpts(kind, p.model, tt('不写：跟规则', 'None: as the rule says'))}</select><select class="ag-sel eff" data-rl-def="${esc(p.id)}:effort" aria-label="${esc(tt('思考强度', 'effort'))}">${agOpts(AG_EFFORTS.map(x => [x, x]), p.effort, tt('不写', 'None'))}</select>`) : '';
  const acts = w.open ? `<button type="button" class="btn sm" data-rl-edit="${esc(p.id)}"${RL.going ? ' disabled' : ''}>${tt('改', 'Change')}</button><button type="button" class="btn sm" data-rl-drop="${esc(p.id)}"${RL.going ? ' disabled' : ''}>${p.what === 'text' ? tt('删掉这一段', 'Take this section out') : p.what === 'note' ? tt('删掉这一条', 'Take this note out') : tt('删掉', 'Delete it')}</button>` : `<span class="hint">${p.what === 'setting' ? tt('在它自己的设置文件里改', 'Change it in its settings file') : tt('从这里改不了，到文件里改', 'It cannot be changed from here: change the file')}</span>`;
  // (its heading, `head`, stands in its line already)
  return `${pick}${p.what === 'setting' ? '' : `<div class="rl-md">${md(w.text)}</div>`}${where}<div class="rl-pa">${acts}</div>`;
}
// (a draft: the box, and what can be done with it)
function rlTyped(x) {
  const say = x.lone ? tt('没有保存，先留在这里。', 'It is not saved, and is kept here.') : x.lost ? tt('存不了：你打开以后，这一段或它所在的文件在别处换过。先把你写的复制出来，再取消，看现在的内容。', 'It cannot be saved: since you opened it, this section or its file was replaced elsewhere. Copy what you wrote, then cancel and see how it is now.') : x.repo ? tt(`它在仓库 ${x.repo} 里，改完要提交`, `It is in the repository ${x.repo}: commit the change`) : '';
  return `<textarea class="area mono" data-rl-text="${x.n}" rows="${Math.max(6, Math.min(26, x.text.split('\n').length + 1))}" spellcheck="false"${x.held ? ' readonly' : ''} aria-label="${esc(x.title)}">${esc(x.text)}</textarea>
      <div class="rl-pa">${x.lone ? '' : `<button type="button" class="btn primary" data-rl-save="${x.n}"${RL.going || x.lost ? ' disabled' : ''}>${tt('保存', 'Save')}</button>`}<button type="button" class="btn" data-rl-cancel="${x.n}"${x.held ? ' disabled' : ''}>${x.lone ? tt('丢掉', 'Discard it') : tt('取消', 'Cancel')}</button>${say ? `<span class="hint${x.lost ? ' warn' : ''}">${esc(say)}</span>` : ''}</div>`;
}
// (one whose piece is there no more stands before the others)
const rlLone = x => `<div class="rl-p open lone"><div class="rl-pb"><p class="rl-n">${esc(tt(`你在改的「${x.title}」不在文件里了：在别处删掉了，或换了标题。`, `“${x.title}”, which you were changing, is not in the file any more: it was taken out elsewhere, or has another title.`))}</p>${rlTyped(x)}<p class="rl-pm"><code>${esc(x.show)}</code></p></div></div>`;
// (the groups of the list: each file of instructions, then the definitions, the settings, the skills and the notes)
function rlGroups(all) {
  const by = new Map();
  for (const p of all) {
    const key = p.what === 'text' ? p.show : p.what === 'note' ? p.show.replace(/\/[^/]*$/, '') : p.what;
    if (!by.has(key)) by.set(key, { key, what: p.what, rows: [], one: p });
    by.get(key).rows.push(p);
  }
  const order = ['text', 'agent', 'setting', 'skill', 'note'];
  return [...by.values()].sort((a, b) => order.indexOf(a.what) - order.indexOf(b.what));
}
const rlGroupName = g => ({ text: g.key, agent: tt('子 agent 的定义', 'Definitions of sub-agents'), setting: tt('agent 自己的设置', 'The agents’ own settings'), skill: tt('技能里的说明', 'In skills'), note: tt('Claude Code 的记忆', 'Claude Code’s memory') }[g.what]);
const rlGroupSay = g => { const n = g.rows.length, p = g.one; return g.what === 'text' ? `${tt(`${n} 段`, `${n} section${n > 1 ? 's' : ''}`)} · ${p.claude && p.codex ? 'Claude Code、Codex' : p.claude ? 'Claude Code' : p.codex ? 'Codex' : tt('没有 agent 读', 'read by none')}` : tt(`${n} 条`, String(n)); };
function rlList(all, at) {
  return rlGroups(all).map(g => {
    const key = `${at}|${g.key}`, sift = RL.q || RL.about, rows = g.rows.slice().sort((a, b) => b.off.length - a.off.length || (g.what === 'note' ? b.at - a.at : 0)), few = sift || RL.wide.has(key) || rows.length <= RL_ROWS + 1 ? rows.slice(0, 300) : rows.slice(0, RL_ROWS);
    return `<section class="rl-g"><header><b class="${g.what === 'text' ? 'mono' : ''}">${esc(rlGroupName(g))}</b><small>${esc(rlGroupSay(g))}</small></header>${g.what === 'note' ? rlFull(g) : ''}${few.map(p => rlPiece(p)).join('')}${few.length < rows.length ? rlMore(key, rows.length - few.length) : ''}</section>`;
  }).join('');
}
// (the index of a memory: what stands beyond what a session reads of it is not known to any)
function rlFull(g) {
  const i = (rlJ() || {}).index;
  if (!i || !i.show.startsWith(g.key)) return '';
  const part = Math.max(i.bytes / i.bytes_most, i.lines / i.lines_most);
  if (part < .8) return '';
  const kb = n => (n / 1024).toFixed(1);
  return `<p class="rl-n${part >= 1 ? ' warn' : ''}">${esc(part >= 1 ? tt(`索引 ${kb(i.bytes)} KB、${i.lines} 行，超过了会话开始时会读的 ${kb(i.bytes_most)} KB、${i.lines_most} 行：后面的读不到`, `The index has ${kb(i.bytes)} KB and ${i.lines} lines, more than the ${kb(i.bytes_most)} KB and ${i.lines_most} lines a session reads: the rest is not seen`)
    : tt(`索引 ${kb(i.bytes)} KB，会话开始时最多读 ${kb(i.bytes_most)} KB：快满了`, `The index has ${kb(i.bytes)} KB of the ${kb(i.bytes_most)} KB a session reads: nearly full`))}</p>`;
}
const rlSift = p => (!RL.about || (RL.about === 'off' ? p.off.length : p.about.includes(RL.about))) && (!RL.q || `${rlTitle(p)} ${p.first} ${p.show} ${p.model} ${rlNames(p)}`.toLowerCase().includes(RL.q));
function rlFoundHtml() {
  const j = rlJ(), all = j.pieces.filter(rlSift), own = all.filter(p => p.of === RL.of), wider = [...new Set(j.pieces.map(p => p.of))].filter(of => of !== RL.of);
  const more = wider.map(of => {
    const rows = all.filter(p => p.of === of), key = `up|${of}`, open = RL.open.has(key) || !!(RL.q || RL.about);
    return rows.length ? `<div class="rl-wider${open ? ' open' : ''}"><button type="button" class="ks-more" data-rl-open="${esc(key)}" aria-expanded="${open}">${chev(open)}${esc(tt(rlAnd(rlName(of), `写着、在这里也生效的 ${rows.length} 条`), `${rows.length} written for ${rlName(of)}, which hold here too`))}</button>${open ? rlList(rows, of) : ''}</div>` : '';
  }).join('');
  const u = j.undo, line = u && Date.now() / 1000 - u.at < 86400 ? `<p class="rl-undo" role="status"><span>${esc(tt(`${agoT(u.at)}改了「${u.what}」`, `Changed “${u.what}” ${agoT(u.at)}`))}</span><button type="button" class="lnk" data-rl-undo${RL.going ? ' disabled' : ''}>${tt('撤销', 'Undo')}</button></p>` : '';
  return `${line}${rlDrafts().filter(x => x.lone && x.of === RL.of).map(rlLone).join('')}${own.length ? rlList(own, RL.of) : `<p class="rl-n none">${RL.q || RL.about ? tt('没有这样的。', 'None like that.') : tt('这里还没有写着的：CLAUDE.md、AGENTS.md、Claude Code 的记忆、子 agent 的定义，有了就会列在这里。', 'Nothing is written here yet: CLAUDE.md, AGENTS.md, Claude Code’s memory and definitions of sub-agents are listed here once there are any.')}</p>`}${more}`;
}
function rlSiftHtml() {
  const j = rlJ(), n = {}, off = j.pieces.filter(p => p.off.length).length;
  for (const p of j.pieces) for (const x of p.about) n[x] = (n[x] || 0) + 1;
  const one = (x, say, k, cls = '') => `<button type="button" class="${cls}${RL.about === x ? ' on' : ''}" aria-pressed="${RL.about === x}" data-rl-about="${x}">${esc(say)}<i>${k}</i></button>`;
  return `${one('', tt('全部', 'All'), j.pieces.length)}${off || RL.about === 'off' ? one('off', tt('写的不一样', 'Say otherwise'), off, 'off') : ''}${RL_ABOUT.filter(([x]) => n[x] || RL.about === x).map(([x, zh, en]) => one(x, tt(zh, en), n[x] || 0)).join('')}`;
}

// ---------- for what: everywhere, the workspaces, their projects ----------
function rlSideHtml() {
  const all = rlJ().scopes, spaces = all.filter(x => x.id[0] === 'w'), has = x => x.n || x.set || x.id === RL.of, now = rlScope(RL.of) || {};
  const row = (x, name, cls = '', lead = '') => `<div class="rl-s ${cls}${x.id === RL.of ? ' on' : ''}">${lead}<a href="${rlHref(x.id)}" data-rl-to="${esc(x.id)}"${x.id === RL.of ? ' aria-current="page"' : ''} title="${esc([name, x.show].filter(Boolean).join('\n'))}"><span>${esc(name)}</span>${x.off ? `<em class="off" title="${esc(tt(`${x.off} 处写的和规则不一样`, `${x.off} say otherwise than the rules`))}">${x.off}</em>` : ''}${x.set ? `<i title="${esc(tt('这里设了规则', 'Rules are set here'))}">${tt('设了', 'set')}</i>` : ''}<small title="${esc(tt(`写着 ${x.n} 条`, `${x.n} written`))}">${x.n || ''}</small></a></div>`;
  const kids = of => all.filter(x => x.id[0] === 'p' && x.in === of && has(x)).sort((a, b) => (b.set - a.set) || (b.n - a.n));
  const part = w => { const mine = kids(w.id), open = RL.side.has(w.id) || now.id === w.id || now.in === w.id, id = `rlk-${w.id.slice(2)}`; return row(w, w.name, '', mine.length ? `<button type="button" class="cv" data-rl-side="${esc(w.id)}" aria-expanded="${open}" aria-controls="${esc(id)}" aria-label="${esc(tt(`${w.name} 的项目`, `The projects of ${w.name}`))}">${chev(open)}</button>` : '<span class="cv"></span>') + (open && mine.length ? `<div id="${esc(id)}">${mine.map(x => row(x, x.name, 'sub')).join('')}</div>` : ''); };
  const loose = kids(''), rest = all.filter(x => x.id[0] === 'p' && !has(x)).sort((a, b) => a.name.localeCompare(b.name));
  return `<nav class="rl-nav" aria-label="${tt('对哪里生效', 'What it is for')}">${row(all[0], tt('全局', 'Everywhere'), 'top')}${spaces.length ? `<h4>${tt('工作区和项目', 'Workspaces and projects')}<small>${tt('写着几条', 'written')}</small></h4>${spaces.map(part).join('')}` : ''}${loose.length ? `<h4>${tt('其他项目', 'Other projects')}</h4>${loose.map(x => row(x, x.name, 'sub')).join('')}` : ''}</nav>
    ${rest.length ? `<select class="ag-sel add" data-rl-goto aria-label="${tt('给别的项目设', 'Set rules for another project')}"><option value="">${tt('给别的项目设…', 'For another project…')}</option>${rest.map(x => `<option value="${esc(x.id)}">${esc(x.name)}</option>`).join('')}</select>` : ''}
    <select class="ag-sel one" data-rl-goto aria-label="${tt('对哪里生效', 'What it is for')}"><option value="~"${RL.of ? '' : ' selected'}>${tt('全局', 'Everywhere')}</option>${spaces.map(w => `<optgroup label="${esc(w.name)}">${[[w, tt(`${w.name}（整个工作区）`, `${w.name} (the workspace)`)], ...all.filter(x => x.id[0] === 'p' && x.in === w.id).map(x => [x, x.name])].map(([x, name]) => `<option value="${esc(x.id)}"${x.id === RL.of ? ' selected' : ''}>${esc(name)}</option>`).join('')}</optgroup>`).join('')}${all.some(x => x.id[0] === 'p' && !x.in) ? `<optgroup label="${tt('其他项目', 'Other projects')}">${all.filter(x => x.id[0] === 'p' && !x.in).map(x => `<option value="${esc(x.id)}"${x.id === RL.of ? ' selected' : ''}>${esc(x.name)}</option>`).join('')}</optgroup>` : ''}</select>`;
}
function rlHeadHtml() {
  const x = rlScope(RL.of) || {}, up = x.in ? rlName(x.in) : '';
  return `<div><h3>${esc(RL.of ? x.name || '' : tt('全局', 'Everywhere'))}</h3>${x.show ? `<code>${esc(x.show)}</code>` : ''}${RL.of ? `<a class="lnk" href="${RL.of[0] === 'w' ? '#/w/' : '#/m/'}${agE(RL.of.slice(2))}">${RL.of[0] === 'w' ? tt('去这个工作区', 'Its workspace') : tt('去这个项目', 'Its project')}</a>` : ''}</div>
    <p>${esc(!RL.of ? tt('每条会话都照它做；某个工作区或项目另外设了的，以那里的为准。', 'Every session goes by it; where a workspace or a project says something else, that holds there.') : RL.of[0] === 'w' ? tt('这个工作区里的会话照它做；没设的跟全局。', 'The sessions of this workspace go by it; what is not set is as everywhere.') : up ? tt(`这个项目的会话照它做；没设的先跟${up}，再跟全局。`, `The sessions of this project go by it; what is not set is as in ${up}, then as everywhere.`) : tt('这个项目的会话照它做；没设的跟全局。', 'The sessions of this project go by it; what is not set is as everywhere.'))}</p>`;
}

// ---------- the page ----------
// (the two halves of the page 「Agent」)
const agTabs = at => `<nav class="ag-tabs" aria-label="Agent">${[['', '#/agents', tt('概况', 'Overview')], ['rules', '#/rules', tt('规则', 'Rules')]].map(([x, h, say]) => `<a href="${h}"${x === at ? ' class="on" aria-current="page"' : ''}>${say}</a>`).join('')}</nav>`;
function kBuildRules() {
  RL.at = 0; RL.sideAt = $('#rlSide') ? $('#rlSide').scrollTop : RL.sideAt || 0;
  $('#view').innerHTML = `<div class="page agp rlp"><div class="h-title"><h2>Agent</h2>${agTabs('rules')}<span class="sub">${tt('agent 按什么规则工作：在这里设，也看各处已经写着什么', 'What agents work by: set here, beside what is written already, wherever it is')}</span></div>
    <div class="rl"><aside class="rl-side" id="rlSide"></aside><div class="rl-main"><header class="rl-top" id="rlTop"></header><div class="rl-2">
      <section class="rl-set" id="rlRows" aria-label="${tt('在这里设的规则', 'The rules set here')}"></section>
      <section class="rl-found" id="rlBox"><header><h3>${tt('各处已经写着的', 'Written already')}</h3><input type="search" class="field" id="rlQ" value="${esc(RL.q)}" placeholder="${tt('在里面找', 'Look in them')}" aria-label="${tt('在写着的里面找', 'Look in what is written')}" autocomplete="off" spellcheck="false"></header><p class="ag-lead">${tt('agent 自己会读的文件里写的规则：CLAUDE.md、AGENTS.md、Claude Code 的记忆、子 agent 的定义。和设的规则不一样的会标出来，会话以设的规则为准。', 'Rules in the files agents read by themselves: CLAUDE.md, AGENTS.md, Claude Code’s memory, definitions of sub-agents. One that says otherwise than the rules set is marked; sessions go by what is set.')}</p><div class="rl-sift" id="rlSift" role="group" aria-label="${tt('关于什么', 'About what')}"></div><div id="rlList"></div></section></div></div></div></div>`;
}
// (drawn anew, what has the keyboard keeps it: found again by its own mark)
function rlDraw(sel, html) {
  const box = $(sel), a = document.activeElement, at = a && a !== box && box.contains(a) && [...a.attributes].find(x => x.name.startsWith('data-rl-') || ['data-ag-starts', 'data-ag-trust', 'data-ag-day', 'href'].includes(x.name)), one = x => { const r = x.closest('[data-ag-one]'); return r ? r.dataset.agOne : ''; }, in_ = at && one(a);
  stayPut(box, () => { box.innerHTML = html; });
  // (a link by where it leads, and in the same row of the list of a day)
  const el = at && [...box.querySelectorAll(`[${at.name}]`)].find(x => x.getAttribute(at.name) === at.value && one(x) === in_);
  if (el) el.focus({ preventScroll: true });
}
function kDrawRules() {
  const of = route.of || '';
  if (RL.of !== of) {
    Object.assign(RL, { of, at: 0, none: false, bad: false, about: '', q: '' });
    if ($('#rlQ')) $('#rlQ').value = '';
    for (const x of [...RL.open]) if (x.includes('|')) RL.open.delete(x);
    for (const x of rlDrafts()) if (x.of === of && !x.lone) rlShow(x);
    const page = document.querySelector('.rlp');
    if (page) page.scrollTop = 0;
  }
  if (route.to) { RL.open.add(route.to); route.to = ''; }
  agAsk(); rlAsk();
  const j = rlJ(), say = RL.none ? `<p class="rl-n none">${tt('没有这个工作区或项目了：可能已经删掉，或并到别的项目里。', 'There is no such workspace or project any more: it was removed, or made one with another.')} <a class="lnk" href="#/rules">${tt('看全局的', 'See everywhere’s')}</a></p>` : RL.bad && !RL.busy ? `<p class="rl-n none">${tt('没读出来，过一会儿再试。', 'It could not be read; it is tried again in a moment.')}</p>` : `<p class="rl-n none">${tt('正在读…', 'Reading…')}</p>`;
  $('#rlBox').hidden = !j || !AG.j;
  if (!j || !AG.j) { draw('rlrows', ['none', RL.none, RL.bad, LANG], () => { $('#rlRows').innerHTML = say; $('#rlTop').innerHTML = ''; for (const x of ['rlside', 'rltop']) delete sig[x]; }); return; }
  // (a list opened, or words being written, are not taken from under the hand: drawn again once it is left)
  const a = document.activeElement, inside = x => a && $(x).contains(a) && /^(SELECT|INPUT|TEXTAREA)$/.test(a.tagName) && a.type !== 'checkbox';
  const seen = [RL.n, RL.of, LANG, Math.floor(Date.now() / 60000), rlDrafts().map(x => [x.n, x.id, x.lost, x.lone])], models = AG.j.agents.map(x => [x.kind, x.here, x.own, x.models, x.version]);
  if (!inside('#rlSide')) draw('rlside', [j.scopes, RL.of, [...RL.side], LANG], () => { rlDraw('#rlSide', rlSideHtml()); if (RL.sideAt) { $('#rlSide').scrollTop = RL.sideAt; RL.sideAt = 0; } });
  draw('rltop', [rlScope(RL.of), RL.of, LANG], () => { $('#rlTop').innerHTML = rlHeadHtml(); });
  if (!inside('#rlRows')) draw('rlrows', [seen, models, [...RL.open], [...RL.wide], RL.told, RL.going, Object.keys(RL.words), AG.j.starts, AG.j.trust, AG.day, phone()], () => rlDraw('#rlRows', rlRowsHtml()));
  draw('rlsift', [RL.n, RL.of, RL.about, LANG], () => rlDraw('#rlSift', rlSiftHtml()));
  if (!inside('#rlList')) draw('rllist', [seen, models, [...RL.open], [...RL.wide], RL.about, RL.q, RL.going], () => rlDraw('#rlList', rlFoundHtml()));
}

// ---------- what the person sets ----------
const rlWhere = of => (!of ? {} : of[0] === 'w' ? { space: of.slice(2) } : { project: of.slice(2) });
const RL_AGAIN = ['没读出来，再试一次', 'It could not be read: try again'];
// (F when all that was begun before it is done, whether that went well or not)
function rlTurn(f) { const t = RL.turn.then(f); RL.turn = t.catch(() => {}); return t; }
// (CHANGE is given what the place says itself of the rule, and what holds of it round the place)
function rlPut(rule, change, of = RL.of) {
  rlTurn(async () => {
    const at = await rlNow(of);
    if (!at) { toast(tt(...RL_AGAIN), false); return; }
    const own = JSON.parse(JSON.stringify((at.own || {})[rule] || {})), now = change(own, ((at.round || {}).holds || {})[rule] || {}) || own;
    const j = await rlDo('agents', AGK.includes(rule) ? { do: 'set', kind: rule, model: now.model || '', effort: now.effort || '', ...rlWhere(of) } : { do: rule === 'review' ? 'review' : 'subs', rule: now, ...rlWhere(of) });
    if (j.ok && !j.msg) toast(tt('已保存', 'Saved'), true);
    delete sig.rlrows; render();
  });
}
// (`review.by.model`, `subs.claude.effort`, `review.rounds`: V in its place, and nothing for ''. A reviewer is one: what
// it runs on is said with who it is)
function rlSet(at, v) {
  const [rule, part, word] = at.split('.');
  rlPut(rule, (own, round) => {
    if (!word) { if (v) own[part] = part === 'rounds' ? +v : v; else delete own[part]; return own; }
    if (word === 'kind') { const up = round[part] || {}; if (v) own[part] = { ...(up.kind === v ? up : {}), kind: v }; else delete own[part]; return own; }
    const o = own[part] = { ...own[part] };
    if (word === 'fast') { if (v) o.fast = v === 'on'; else delete o.fast; } else if (v) o[word] = v; else delete o[word];
    const m = word === 'model' && agModels(rule === 'review' ? o.kind : part).find(x => x.id === v);
    if (m && o.effort && (m.efforts || []).length && !m.efforts.includes(o.effort)) delete o.effort;
    return own;
  });
}
// (a file changed: MAKE says how when it is its turn, by what the files are then; null: nothing after all)
async function rlFile(make) {
  let j = { ok: false };
  RL.going++; render();
  try { await rlTurn(async () => { const body = await make(); if (body) j = await rlDo('rules', body); }); } finally { RL.going--; delete sig.rllist; delete sig.rlrows; render(); }
  return j;
}
// (what a definition runs on: its model and its effort may be chosen right after each other)
function rlDefine(id, what, v, of = RL.of) {
  const leads = rlLeads((rlP(id) || {}).mark), now = async () => {
    const p = ((await rlNow(of) || {}).pieces || []).find(x => x.id === id), w = p && await rlWhole(p);
    // (nor is it set in another file than the one that was shown, where a link leads there by now)
    if (w && w.ok && rlLeads(w.mark) === leads) return { model: p.model, effort: p.effort, mark: w.mark };
    toast(tt(...RL_AGAIN), false);
    return null;
  };
  rlFile(async () => { const x = await now(); return x && { do: 'field', piece: id, ...x, [what]: v }; });
}
async function rlSave(n) {
  const x = RL.edit[n], boxes = () => [...document.querySelectorAll('[data-rl-text]')].filter(t => t.dataset.rlText === n);
  if (!x || x.lost || RL.going) { render(); return; }  // (why it cannot be kept is said there)
  // (nothing is typed into it on its way: it is gone once it is kept, and that would be lost)
  const hold = on => { x.held = on; for (const t of boxes()) t.readOnly = on; };
  hold(true);
  const j = await rlFile(() => (x.lost ? null : { do: 'write', piece: x.id, mark: x.base.mark, text: x.text })).finally(() => hold(false));
  if (j.ok) {
    for (const t of boxes()) t.blur();
    toast(tt('改好了；不对就点上面的「撤销」', 'Changed; “Undo” above takes it back'), true);
  }
  delete sig.rllist; delete sig.rlrows; render();
}
const rlP = id => ((rlJ() || {}).pieces || []).find(p => p.id === id) || null;
// (what a session is asked, to bring what says otherwise in line: the person reads it in the form, and sends it)
function rlAlign(key) {
  const say = rlParts(key, rlJ().holds || {}).map(([l, v]) => (l ? `${l}：${v}` : v)).join(tt('；', '; ')), rows = rlOff(key).map(p => `- ${p.leads || p.show}${p.what === 'text' ? ':' + p.line : ''}${p.title ? tt(`「${rlTitle(p)}」`, ` “${rlTitle(p)}”`) : ''}${rlNames(p) ? tt(`，现在写的是 ${rlNames(p)}`, `, which names ${rlNames(p)}`) : ''}`);
  KV.seed = tt(`把下面这些地方改成和我现在的规则一致。\n${tt(...RL_RULES[key].name)}的规则：${say}（原文用 amail rules 看）\n${rows.join('\n')}\n只改和这条规则有关的句子，别的不动；在仓库里的改完提交。最后告诉我每处改了什么。`,
    `Bring these places in line with my rule as it is now.\nThe rule on ${tt(...RL_RULES[key].name).toLowerCase()}: ${say} (amail rules shows it whole)\n${rows.join('\n')}\nChange only the sentences about this rule; commit what is in a repository. Then tell me what you changed in each.`);
  location.hash = RL.of ? kNewHref(RL.of.slice(2)) : '#/';
}
document.addEventListener('change', e => {
  const el = e.target, d = el.dataset || {};
  if (d.rlSet) { el.blur(); rlSet(d.rlSet, el.value); }
  else if (d.rlNew) { const [kind, what] = d.rlNew.split(':'), v = el.value.trim(); el.blur(); rlPut(kind, own => ({ ...own, [what]: v })); }
  else if (d.rlDef) { const [id, what] = d.rlDef.split(':'), v = el.value; el.blur(); rlDefine(id, what, v); }
  else if ('rlGoto' in d && el.value) { const to = el.value; el.blur(); location.hash = rlHref(to === '~' ? '' : to); }
});
document.addEventListener('input', e => {
  const el = e.target, d = el.dataset || {};
  if (el.id === 'rlQ') { RL.q = el.value.trim().toLowerCase(); render(); }
  else if (RL.edit[d.rlText]) RL.edit[d.rlText].text = el.value;
  else if (d.rlWords != null) {
    const most = (rlJ() || {}).words_most || 2000, n = [...el.value].length, b = document.querySelector('[data-rl-wsave]');
    RL.words[RL.of] = el.value;
    $('#rlWordsN').textContent = n > most * .8 ? `${n} / ${most}` : '';
    $('#rlWordsN').classList.toggle('bad', n > most);
    if (b) b.disabled = n > most || el.value.trim() === rlWords().trim();
  }
});
document.addEventListener('click', async e => {
  const q = x => e.target.closest && e.target.closest(x);
  let el;
  if (q('#setRules')) { closeOverlays(); location.hash = '#/rules'; return; }  // (from the settings, where it is looked for)
  if (!q('.rlp')) return;
  const flip = (set, x) => { if (!set.delete(x)) set.add(x); render(); };
  if ((el = q('[data-rl-open]'))) flip(RL.open, el.dataset.rlOpen);
  else if ((el = q('[data-rl-piece]'))) { const key = el.dataset.rlPiece, id = key.slice(key.indexOf('|') + 1); if ((RL.whole[id] || {}).bad) delete RL.whole[id]; flip(RL.open, key); }
  else if ((el = q('[data-rl-side]'))) flip(RL.side, el.dataset.rlSide);
  else if ((el = q('[data-rl-wide]'))) flip(RL.wide, el.dataset.rlWide);
  else if ((el = q('[data-rl-about]'))) { RL.about = RL.about === el.dataset.rlAbout ? '' : el.dataset.rlAbout; render(); }
  else if ((el = q('[data-rl-told]'))) { RL.told = el.dataset.rlTold; render(); }
  else if ((el = q('[data-rl-when]'))) { const [rule, v] = el.dataset.rlWhen.split(':'); if (el.getAttribute('aria-pressed') !== 'true') rlSet(`${rule}.when`, v); }
  else if (q('[data-rl-take]')) { const g = rlJ().guess; rlPut('review', own => ({ ...own, by: g.by, ...(g.rounds ? { rounds: g.rounds } : {}) }), g.of); }
  else if ((el = q('[data-rl-align]'))) rlAlign(el.dataset.rlAlign);
  else if (q('[data-rl-wsave]')) {
    const text = $('#rlWords').value, of = RL.of, j = await rlTurn(() => rlDo('agents', { do: 'words', text, ...rlWhere(of) }));
    if (j.ok) { if (RL.words[of] === text) delete RL.words[of]; delete sig.rlrows; render(); toast(tt('已保存，开着的会话也会读到', 'Saved: open sessions are told too'), true); }
  } else if ((el = q('[data-rl-edit]'))) {
    const id = el.dataset.rlEdit, w = RL.whole[id], p = rlP(id), key = el.closest('.rl-p').querySelector('[data-rl-piece]').dataset.rlPiece;
    if (!w || !p || !rlBegin(p, w, key.slice(0, key.lastIndexOf('|')))) return;
    render();
    // (the box where it was pressed: the piece may stand open in a rule's row and in the list of all)
    const at = [...document.querySelectorAll('[data-rl-piece]')].find(x => x.dataset.rlPiece === key), t = at && at.closest('.rl-p').querySelector('[data-rl-text]');
    if (t) t.focus({ preventScroll: true });
  } else if ((el = q('[data-rl-cancel]'))) { delete RL.edit[el.dataset.rlCancel]; render(); }
  else if ((el = q('[data-rl-save]'))) rlSave(el.dataset.rlSave);
  else if ((el = q('[data-rl-drop]'))) {
    if (RL.going) return;
    const id = el.dataset.rlDrop, p = rlP(id), mark = (RL.whole[id] || {}).mark, j = await rlFile(() => ({ do: 'drop', piece: id, mark }));
    if (j.ok && p) toast(tt(`删掉了「${p.title}」；不对就点上面的「撤销」`, `“${p.title}” is taken out; “Undo” above puts it back`), true);
  } else if (q('[data-rl-undo]')) { if (!RL.going && (await rlFile(() => ({ do: 'undo' }))).ok) toast(tt('撤销了', 'Taken back'), true); }
});
// (Escape leaves the box, and shuts it where nothing was typed; what was is given up by 「取消」 alone. In the middle of a
// word by an input method it is that word's)
document.addEventListener('keydown', e => {
  const x = e.key === 'Escape' && RL.edit[(e.target.dataset || {}).rlText];
  if (!x || e.isComposing || e.keyCode === 229) return;
  e.preventDefault(); e.stopPropagation(); e.target.blur();
  if (x.text === x.from && !x.held) delete RL.edit[x.n];
  render();
}, true);
