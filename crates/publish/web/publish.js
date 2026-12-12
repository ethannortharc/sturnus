// Sturnus: publish (the built-in plugin `publish`, crates/publish). A project's news for the platforms: pieces (what
// to say about a project), a version of each for each platform (written to its rules), the person's word that one is
// final, sending by hand or by a session that fills the compose page, and the public numbers read back. Three views
// in a row at the top: 内容 (#/publish, one project's group at #/publish/m/MID), 平台 (#/publish/platforms) and 跟踪
// (#/publish/track); and a line on a matter's own page (through DKX.brief). What the deck answers: GET /api/publish
// (everything the page draws, the newest pieces first within its bound, with how many it left out), ?matter=MID (one
// project's pieces), &before=PIECE (the next lot, older than that piece: 「还有 N 篇更早的」), ?track=1 (跟踪's own
// answer: the posts and their numbers without the versions' texts), ?files=MID (a matter's files a piece may use);
// what it does: POST /api/publish
// { do: piece_add | piece_set | piece_drop | piece_done | piece_open | versions_draft | version_add | version_set |
// version_ready | version_back | version_drop | version_fill | posted | unposted | proposal_confirm | proposal_drop |
// stat_hand | look_now | account_set | secret_set | secret_drop | fill_set }. An act on a version the page drew sends what
// it drew (version_ready, version_fill, posted: `at`, when it last changed; proposal_confirm, proposal_drop: the
// address): a redraw is held back while a field has the focus, so what is shown may be older than what the deck has,
// and the deck acts only on what was shown.
//
// Every text here came from a file, a session, a model or a platform's page: it is read as a text only where it is
// one (dkWfTxt), names and titles have what shows nothing made visible (dkSee), and all of it goes through esc. A
// number is drawn only where it is one. A secret's value is typed into a password field and sent; nothing here holds
// it after that, and the deck never sends one back.
//
// Carried in the program and given to the page only while the plugin is on (plug.js loads it after the page's own
// scripts); it adds itself as apps.js does.

'use strict';

// (`j`: the answer as last read; `open`: the pieces pulled open; `cell`: the version open; `form`: the new piece's
// form, or a piece's while it is changed; `edit`: what was typed into a version's fields, by its id; `pick`: the
// platforms chosen to be drafted, by piece; `sure`: a draft asked once that would rewrite the person's versions;
// `files`: each matter's files a piece may use; `lots`: the older lots asked for with 「还有 N 篇更早的」, of the
// project `lotsOf` ('' every one); `t`: 跟踪's own answer)
const PB = { j: null, t: null, lots: [], lotsOf: '', lotsAt: 0, at: 0, busy: false, again: false, open: {}, cell: '', form: null, edit: {}, pick: {}, sure: null, files: {}, url: {}, hand: {}, secret: {}, acct: {}, sig: '', redraw: false };
const PB2 = { parseRoute: window.parseRoute, build: window.build, render: window.render, crumb: window.dkCrumb, brief: DKX.brief, briefSig: DKX.briefSig };
const PB_HASH = /^#\/publish(\/|$)/;
DKP.push('publish');
DKPLUG.here.push(PB_HASH);
DKPLUG.tabs.push({ key: 'publish', href: '#/publish', zh: '发布', en: 'Publish', at: ['publish'] });

// ---------- what the deck said, as it is drawn ----------
const pbT = v => dkWfTxt(v);
const pbN = v => (typeof v === 'number' && Number.isFinite(v) ? v : null);
const pbA = v => (Array.isArray(v) ? v : []);
const pbO = v => (v && typeof v === 'object' && !Array.isArray(v) ? v : {});
const pbLine = v => esc(dkSee(v));
const pbCount = s => [...pbT(s).normalize('NFC')].length;
// (how X counts a text, as a platform file's field says with "count": "x": crates/publish/src/lib.rs count_x. After NFC,
// an address from http:// or https:// up to the first character that cannot be in one (white space, or any character
// outside ASCII: a Chinese one, or the ，。、；：！？）】」』 Chinese puts right after an address) is 23; any other character
// weighs 1 in the code points 0–4351, 8192–8205, 8208–8223, 8242–8247, and 2 otherwise. The white space is Rust's
// char::is_whitespace)
const PB_WS = /[\t\n\v\f\r \u0085\u00a0\u1680\u2000-\u200a\u2028\u2029\u202f\u205f\u3000]/;
const pbInAddr = c => c.codePointAt(0) < 128 && !PB_WS.test(c);
const pbXW = c => { const n = c.codePointAt(0); return n <= 4351 || (n >= 8192 && n <= 8205) || (n >= 8208 && n <= 8223) || (n >= 8242 && n <= 8247) ? 1 : 2; };
const pbCountX = s => {
  const t = [...pbT(s).normalize('NFC')];
  let n = 0, i = 0;
  while (i < t.length) {
    if (/^https?:\/\//i.test(t.slice(i, i + 8).join(''))) { while (i < t.length && pbInAddr(t[i])) i++; n += 23; continue; }
    n += pbXW(t[i]); i++;
  }
  return n;
};
const pbCountAs = (take, s) => (take && take.count === 'x' ? pbCountX(s) : pbCount(s));
// (a thread's posts, parted by a line that holds only ---: platforms.rs posts_of)
const pbPosts = s => pbT(s).split('\n').reduce((a, l) => { if (l.trim() === '---') a.push(''); else a[a.length - 1] = a[a.length - 1] ? a[a.length - 1] + '\n' + l : l; return a; }, ['']).map(p => p.trim()).filter(Boolean);
const pbNum = v => { const n = pbN(v); return n == null ? '' : esc((Math.round(n * 100) / 100).toLocaleString()); };
const pbWhen = t => (pbN(t) > 0 ? esc(agoT(t)) : '');
// (an address is drawn as a link only when it is a whole http or https one)
const pbHref = u => (typeof u === 'string' && /^https?:\/\/[^\s"'<>`]+$/.test(u) ? esc(u) : '');
const PB_ST = { draft: ['草稿', 'draft'], ready: ['定稿', 'final'], filling: ['会话在填', 'being filled'], posted: ['已发', 'posted'], dropped: ['放弃了', 'dropped'] };
const pbSt = s => tt(...(Object.prototype.hasOwnProperty.call(PB_ST, s) ? PB_ST[s] : PB_ST.draft));
const PB_PIECE = { open: ['进行中', 'open'], done: ['完成', 'done'], dropped: ['放弃了', 'dropped'] };
const pbPSt = s => tt(...(Object.prototype.hasOwnProperty.call(PB_PIECE, s) ? PB_PIECE[s] : PB_PIECE.open));
const PB_NUM = { points: ['分', 'points'], comments: ['评论', 'comments'], views: ['播放', 'views'], likes: ['赞', 'likes'], stars: ['星', 'stars'], shares: ['转发', 'shares'], saves: ['收藏', 'saves'] };
const pbNumWord = n => (Object.prototype.hasOwnProperty.call(PB_NUM, n) ? tt(...PB_NUM[n]) : dkSee(n));
const pbNumName = n => esc(pbNumWord(n));
const PB_FIELD = { title: ['标题', 'Title'], text: ['正文', 'Text'], summary: ['摘要', 'Summary'], link: ['链接', 'Link'], where: ['发到哪里', 'Where'], tags: ['标签', 'Tags'], images: ['图片', 'Pictures'], video: ['视频', 'Video'] };
const pbField = f => (Object.prototype.hasOwnProperty.call(PB_FIELD, f) ? tt(...PB_FIELD[f]) : pbLine(f));
// (who wrote a piece or a version: the person, the model, or a session, said to be one whatever name it gave itself, so
// that a session called 我 or 本人 is never read as the person)
const pbWrote = b => { const s = pbT(b); return s === '' ? tt('你写的', 'written by you') : s === '@model' ? tt('模型写的', 'written by the model') : tt(`会话 ${dkSee(s)} 写的`, `written by the session ${dkSee(s)}`); };
const pbPlatforms = () => pbA(PB.j && PB.j.platforms).filter(p => p && typeof p === 'object');
const pbPlat = id => pbPlatforms().find(p => p.id === id) || null;
const pbPName = (p, id) => (p ? dkSee(LANG === 'en' ? pbT(p.name) : (pbT(p.name_zh) || pbT(p.name))) : dkSee(id));
// (the pieces read: the first lot and the older lots asked for, each once)
const pbPieces = () => { const seen = new Set(), out = []; for (const a of [PB.j, ...PB.lots]) for (const p of pbA(a && a.pieces)) if (p && typeof p === 'object' && !seen.has(p.id)) { seen.add(p.id); out.push(p); } return out; };
// (how many older pieces are still to be read: as the last lot read says)
const pbLeft = () => { const a = PB.lots.length ? PB.lots[PB.lots.length - 1] : PB.j; return pbN(a && a.left_out) || 0; };
const pbPiece = id => pbPieces().find(p => p.id === id) || null;
const pbVer = id => { for (const pc of pbPieces()) { const v = pbA(pc.versions).find(v => v && v.id === id); if (v) return [pc, v]; } return [null, null]; };
const pbTake = (p, f) => { const t = pbO(pbO(p && p.takes)[f]); return p && pbO(p.takes)[f] && typeof pbO(p.takes)[f] === 'object' ? t : null; };

// ---------- addresses ----------
window.parseRoute = function () {
  const h = location.hash.replace(/^#/, '');
  if (h === '/publish') return { name: 'publish', view: 'content', m: '' };
  if (h === '/publish/platforms') return { name: 'publish', view: 'platforms', m: '' };
  if (h === '/publish/track') return { name: 'publish', view: 'track', m: '' };
  const m = h.match(/^\/publish\/m\/([^/]+)$/);
  if (m) { let id = ''; try { id = decodeURIComponent(m[1]); } catch {} return { name: 'publish', view: 'content', m: id }; }
  return PB2.parseRoute();
};
window.dkCrumb = function () { return route.name === 'publish' ? '' : PB2.crumb(); };

// ---------- reading ----------
const pbNear = () => route.name === 'publish' || route.name === 'matter';
// (what the content view is of: one project's pieces at #/publish/m/MID, every project's elsewhere; the answer is asked
// for so, and an answer of another is not drawn as this one's)
const pbOf = () => (route.name === 'publish' && (route.view || 'content') === 'content' ? pbT(route.m) : '');
const pbQ = (of, before) => { const q = [of ? 'matter=' + encodeURIComponent(of) : '', before ? 'before=' + encodeURIComponent(before) : ''].filter(Boolean); return '/api/publish' + (q.length ? '?' + q.join('&') : ''); };
const pbFresh = () => !!PB.j && pbT(PB.j.of_matter) === pbOf();
async function pbLoad(force) {
  if (PB.busy) { if (force) PB.again = true; return; }
  const busy = pbPieces().some(pc => pbA(pc.versions).some(v => v.drafting || (v.post && v.post.looking))) || pbA(PB.t && PB.t.posts).some(x => x && x.looking);
  if (!force && (document.hidden || Date.now() - PB.at < (pbNear() ? (!pbFresh() ? 500 : busy ? 1500 : 4000) : 30000))) return;
  PB.busy = true; PB.again = false;
  let j = null;
  try { j = await dkGet(pbQ(pbOf(), '')); } catch {}
  if (j && j.ok) {
    if (pbT(j.of_matter) !== PB.lotsOf) { PB.lots = []; PB.lotsOf = pbT(j.of_matter); }
    PB.j = j;
    // (the older lots the person asked for, read anew while they are shown: after an act, or when half a minute old)
    if (PB.lots.length && route.name === 'publish' && (route.view || 'content') === 'content' && (force || Date.now() - PB.lotsAt > 30000)) await pbLots(PB.lots.length);
  }
  // (跟踪 has an answer of its own: every post and its numbers, without the versions' texts)
  if (route.name === 'publish' && route.view === 'track') { let t = null; try { t = await dkGet('/api/publish?track=1'); } catch {} if (t && t.ok) PB.t = t; }
  PB.busy = false; PB.at = Date.now();
  if (!(j && j.ok) && PB.j && window.plugLoad) plugLoad();
  if (PB.again) return pbLoad(true);
  if (S && (route.name === 'publish' || route.name === 'matter')) render();
}
// (N lots after the first, each older than the last piece read before it; when one cannot be read, those read before
// are kept as they were)
async function pbLots(n) {
  const lots = [];
  for (let i = 0; i < n; i++) {
    const prev = i ? lots[i - 1] : PB.j, list = [...pbA(PB.j && PB.j.pieces), ...lots.flatMap(l => pbA(l.pieces))].filter(p => p && typeof p.id === 'string');
    if (!(pbN(prev && prev.left_out) > 0) || !list.length) break;
    let j = null;
    try { j = await dkGet(pbQ(pbT(PB.j.of_matter), list[list.length - 1].id)); } catch {}
    if (!j || !j.ok) return false;
    lots.push(j);
  }
  PB.lots = lots; PB.lotsAt = Date.now();
  return true;
}
// (「还有 N 篇更早的」: one lot more, once a reading under way has ended)
async function pbMore() {
  for (let i = 0; PB.busy && i < 100; i++) await new Promise(r => setTimeout(r, 100));
  if (PB.busy || !pbFresh()) { PB.sig = ''; render(); return; }
  PB.busy = true;
  const ok = await pbLots(PB.lots.length + 1);
  PB.busy = false;
  if (!ok) toast(tt('没能读到更早的稿', 'The older pieces could not be read'), false);
  PB.sig = ''; render();
}
async function pbLoadFiles(mid) {
  if (!mid || PB.files[mid]) return;
  PB.files[mid] = { list: null };
  let j = null;
  try { j = await dkGet('/api/publish?files=' + encodeURIComponent(mid)); } catch {}
  PB.files[mid] = { list: j && j.ok ? pbA(j.files) : [] };
  PB.sig = ''; render();
}
async function pbDo(body) {
  let j = null;
  try { j = await api('publish', body); } catch { toast(tt('没连上 sturnus 服务', 'The sturnus service did not answer'), false); return null; }
  if (j.msg) toast(j.msg, j.ok);
  else if (!j.ok) toast(tt('没有做成', 'It was not done'), false);
  // (what was sent from a field is done with: the page is drawn anew at once, not when the field is left; refused, as
  // when what was drawn has changed since, drawn anew too, from what the deck has now. What was typed is kept in
  // PB.edit, PB.url and PB.acct, and drawn again)
  if (!j.ok) PB.sig = '';
  if (pbTyping()) document.activeElement.blur();
  pbLoad(true);
  return j;
}

// ---------- the pieces of a version ----------
function pbTakesLine(p) {
  const t = pbO(p && p.takes), out = [], n = v => pbN(v) || 0;
  const most = (f, zh, en) => { const x = pbTake(p, f); if (x) out.push(`${tt(zh, en)}${n(x.most) ? ` ≤ ${n(x.most)}` : ''}${x.needed ? tt('（必填）', ' (needed)') : ''}`); };
  most('title', '标题', 'title');
  const text = pbTake(p, 'text');
  if (text) out.push(n(text.posts) > 1 ? tt(`一串最多 ${n(text.posts)} 条，每条 ≤ ${n(text.most)}`, `a thread of up to ${n(text.posts)} posts, each ≤ ${n(text.most)}`) : `${tt('正文', 'text')} ≤ ${n(text.most)}${text.needed ? tt('（必填）', ' (needed)') : ''}`);
  most('summary', '摘要', 'summary');
  if (pbTake(p, 'link')) out.push(tt('链接', 'a link') + (pbTake(p, 'link').needed ? tt('（必填）', ' (needed)') : ''));
  const w = pbTake(p, 'where');
  if (w) out.push(`${tt('发到', 'goes to')} ${esc(dkSee(LANG === 'en' ? pbT(w.what) : (pbT(w.what_zh) || pbT(w.what)))) || tt('某处', 'a place')}${w.needed ? tt('（必填）', ' (needed)') : ''}`);
  const tg = pbTake(p, 'tags');
  if (tg) out.push(tt(`标签最多 ${n(tg.most)} 个`, `up to ${n(tg.most)} tags`));
  const im = pbTake(p, 'images');
  if (im && n(im.most) > 0) out.push(n(im.least) > 0 ? tt(`图片 ${n(im.least)}–${n(im.most)} 张`, `${n(im.least)}–${n(im.most)} pictures`) : tt(`最多 ${n(im.most)} 张图`, `up to ${n(im.most)} pictures`));
  if (pbTake(p, 'video')) out.push(pbTake(p, 'video').needed ? tt('要一个视频', 'a video, needed') : tt('可以有一个视频', 'a video may go'));
  for (const g of pbA(t.either)) out.push(tt(`${pbA(g).map(pbField).join('、')} 至少一样`, `one of ${pbA(g).map(pbField).join(', ')}`));
  for (const g of pbA(t.apart)) out.push(tt(`${pbA(g).map(pbField).join('和')}不能一起`, `not ${pbA(g).map(pbField).join(' and ')} together`));
  return out.join(' · ');
}
// (a post's newest numbers, each with its change since an earlier day)
function pbNums(post) {
  const list = pbA(pbO(post).numbers).filter(x => x && typeof x === 'object');
  return list.map(x => { const c = pbN(x.change); return `<span class="pb-num"><b>${pbNum(x.value)}</b> ${pbNumName(pbT(x.name))}${c ? `<em class="${c > 0 ? 'up' : 'down'}">${c > 0 ? '+' : ''}${pbNum(c)}</em>` : ''}</span>`; }).join('');
}
// (a small line of one number over the days, where there are three days or more: an inline SVG, no library)
function pbCurve(curve) {
  const c = pbO(curve), name = Object.keys(c)[0];
  if (!name) return '';
  const pts = pbA(c[name]).filter(p => Array.isArray(p) && pbN(p[0]) != null && pbN(p[1]) != null);
  if (pts.length < 3) return '';
  const xs = pts.map(p => p[0]), ys = pts.map(p => p[1]), x0 = Math.min(...xs), x1 = Math.max(...xs), y0 = Math.min(...ys), y1 = Math.max(...ys);
  const at = p => `${(((p[0] - x0) / (x1 - x0 || 1)) * 116 + 2).toFixed(1)},${(26 - ((p[1] - y0) / (y1 - y0 || 1)) * 24).toFixed(1)}`;
  return `<svg class="pb-curve" viewBox="0 0 120 28" preserveAspectRatio="none" role="img" aria-label="${esc(tt(`${pts.length} 天的${pbNumWord(name)}`, `${pbNumWord(name)} over ${pts.length} days`))}"><polyline points="${pts.map(at).join(' ')}"/></svg>`;
}
function pbCellHtml(pc, v) {
  const p = pbPlat(v.platform), post = pbO(v.post), open = PB.cell === v.id;
  const mark = v.drafting ? `<i class="dk-ping" aria-hidden="true"></i>` : v.proposed ? `<i class="pb-flag" title="${esc(tt('会话说它已经发了，等你确认', 'A session says it was posted: yours to confirm'))}"></i>` : '';
  return `<button type="button" class="pb-cell st-${esc(pbT(v.state) || 'draft')}${open ? ' on' : ''}" data-pb-cell="${esc(v.id)}" aria-expanded="${open}">${mark}<b>${esc(pbPName(p, v.platform))}</b><span class="st">${v.drafting ? tt('在起草', 'drafting') : esc(pbSt(v.state))}</span>${v.state === 'posted' ? `<span class="ns">${pbNums(post)}</span>` : ''}</button>`;
}
// (a field's count against its limit, counted as its platform counts: [the words, whether it is over]; of a thread,
// its longest post)
function pbCnt(take, val) {
  const most = pbN(take && take.most) || 0, posts = pbN(take && take.posts) || 0;
  if (!most) return ['', false];
  const how = take.count === 'x' ? tt('（按 X 的算法）', ' (as X counts)') : '';
  if (posts > 1) {
    const n = Math.max(0, ...pbPosts(val).map(p => pbCountAs(take, p)));
    return [tt(`每条 ≤ ${most}${how}，用只有 --- 的一行分开 · 最长一条 ${n}`, `each post ≤ ${most}${how}, parted by a line of --- · the longest ${n}`), n > most];
  }
  const n = pbCountAs(take, val);
  return [`${n} / ${most}${how}`, n > most];
}
// (a field of a version as its platform takes it: what was typed or what is kept, its count against its limit)
function pbFieldHtml(v, p, f, edit) {
  const t = pbTake(p, f);
  if (!t) return '';
  const val = edit && Object.prototype.hasOwnProperty.call(edit, f) ? edit[f] : f === 'tags' ? pbA(v.tags).filter(x => typeof x === 'string').join(', ') : pbT(v[f]);
  const [cnt, over] = f === 'tags' ? ['', false] : pbCnt(t, val);
  const lock = (v.state !== 'draft' && v.state !== 'ready') || v.cut === true;
  const about = esc(LANG === 'en' ? pbT(t.about) : (pbT(t.about_zh) || pbT(t.about)));
  const count = cnt ? `<span class="pb-cnt${over ? ' over' : ''}" data-pb-cnt="${esc(f)}">${esc(cnt)}</span>` : '';
  const big = f === 'text' || f === 'summary';
  const wide = big || f === 'title' || f === 'link';  // (a title and a link are read whole: a row of their own)
  const input = big ? `<textarea class="pb-in" data-pb-f="${esc(f)}" rows="${f === 'text' ? 8 : 2}"${lock ? ' readonly' : ''} spellcheck="false">${esc(val)}</textarea>`
    : `<input class="pb-in" data-pb-f="${esc(f)}" value="${esc(val)}"${lock ? ' readonly' : ''} autocomplete="off" spellcheck="false">`;
  return `<label class="pb-f${wide ? ' wide' : ''}"><span>${pbField(f)}${t.needed ? '<i aria-hidden="true">*</i>' : ''}${count}</span>${input}${about ? `<small>${about}</small>` : ''}${v.state === 'ready' || v.state === 'filling' || v.state === 'posted' ? `<button type="button" class="dk-btn pb-copy" data-pb-copy="${esc(f)}" data-pb-v="${esc(v.id)}">${tt('复制', 'Copy')}</button>` : ''}</label>`;
}
// (what keeps it from being final: over a limit, missing, otherwise wrong)
function pbCheckHtml(v) {
  const c = pbO(v.check), over = pbA(c.over).filter(o => o && typeof o === 'object'), miss = pbA(c.missing).filter(m => typeof m === 'string'), wrong = pbA(c.wrong).filter(w => typeof w === 'string');
  if (!over.length && !miss.length && !wrong.length) return '';
  const words = [...over.map(o => o.field === 'post' ? tt(`第 ${pbN(o.post) || 0} 条 ${pbN(o.n) || 0}/${pbN(o.most) || 0}`, `post ${pbN(o.post) || 0}: ${pbN(o.n) || 0}/${pbN(o.most) || 0}`) : `${pbField(pbT(o.field).replace(/^(tag|tags_total)$/, 'tags').replace(/^posts$/, 'text'))} ${pbN(o.n) || 0}/${pbN(o.most) || 0}`),
    ...miss.map(m => tt(`缺${m.split('|').map(pbField).join('或')}`, `${m.split('|').map(pbField).join(' or ')} needed`)),
    ...wrong.map(w => w.startsWith('apart:') ? tt(`${w.slice(6).split('|').map(pbField).join('和')}不能一起`, `${w.slice(6).split('|').map(pbField).join(' and ')} not together`) : w.startsWith('where') ? tt('发到哪里的写法不对', 'where it goes is not of the right shape') : tt('有不能发的文件', 'a file of a kind it does not take'))];
  return `<p class="pb-check">${tt('定稿前要改：', 'To mend before it is final: ')}${words.join(tt('；', '; '))}</p>`;
}
// (the files of the version: the piece's, each picked or not; the picked ones downloadable once it is final)
function pbFilesHtml(pc, v) {
  const files = pbA(pc.files).filter(f => f && typeof f === 'object');
  if (!files.length) return '';
  const chosen = new Set(pbA((PB.edit[v.id] || {}).files || v.files).filter(x => typeof x === 'string'));
  const lock = v.state !== 'draft' && v.state !== 'ready';
  return `<div class="pb-files"><span class="h">${tt('图片和视频', 'Pictures and video')}</span>${files.map(f => {
    const on = chosen.has(f.id), name = f.there === false ? tt('（不在了）', '(gone)') : pbLine(f.name);
    const dl = on && f.there !== false && (v.state === 'ready' || v.state === 'filling') ? `<a class="dl" href="/api/file?id=${encodeURIComponent(pbT(pc.matter))}&item=${encodeURIComponent(pbT(f.id))}" download title="${esc(tt('下载', 'Download'))}">↓</a>` : '';
    return `<label class="pb-file${on ? ' on' : ''}"><input type="checkbox" data-pb-file="${esc(f.id)}"${on ? ' checked' : ''}${lock ? ' disabled' : ''}><span>${name}</span><small>${esc(pbT(f.kind))}</small>${dl}</label>`;
  }).join('')}</div>`;
}
function pbVersionHtml(pc, v) {
  const p = pbPlat(v.platform), edit = PB.edit[v.id], post = pbO(v.post), st = pbT(v.state);
  const fields = ['title', 'text', 'summary', 'where', 'tags'].map(f => pbFieldHtml(v, p, f, edit)).join('');
  const prop = pbO(v.proposed), voice = pbT(p && p.voice);
  // (each button carries what was drawn of the version, when it last changed: the deck acts only on that)
  const at = pbN(v.at) == null ? '' : esc(String(v.at));
  const b = (attr, cls, zh, en, title) => `<button type="button" class="dk-btn${cls}" ${attr} data-pb-v="${esc(v.id)}" data-pb-at="${at}"${title ? ` title="${esc(title)}"` : ''}>${tt(zh, en)}</button>`;
  let acts = '';
  if (st === 'draft' && v.cut !== true) acts = b('data-pb-save', '', '保存', 'Save') + b('data-pb-ready', v.can_ready ? ' key' : '', '定稿', 'Make it final', v.can_ready ? '' : tt('还有没改好的，见上面', 'Something is still to mend: see above')) + b('data-pb-drop', ' danger', '放弃这个版本', 'Drop this version');
  else if (st === 'ready') acts = (pbHref(p && p.compose) ? `<a class="dk-btn" href="${pbHref(p.compose)}" target="_blank" rel="noopener noreferrer">${tt('打开发布页', 'Open the compose page')}</a>` : '') + b('data-pb-fill', '', '让会话去填', 'Have a session fill it', tt('开一条会话，在你登录着的浏览器里把内容填好，停在最后一个按钮前', 'A session fills the compose page in your signed-in browser and stops before the last button')) + b('data-pb-back', '', '改回草稿', 'Back to draft');
  else if (st === 'filling') acts = (v.filler ? `<a class="dk-btn" href="${esc(dkK(pbT(v.filler)))}">${tt('看那条会话', 'Open the session')}</a>` : '') + b('data-pb-back', '', '拿回来', 'Take it back');
  else if (st === 'posted') acts = (p && pbT(p.track) !== 'none' ? b('data-pb-look', '', '现在看', 'Look now') : '') + b('data-pb-unpost', ' danger', '其实没发出去', 'It was not posted');
  const sent = st === 'ready' || st === 'filling' ? `<form class="pb-url" data-pb-urlform="${esc(v.id)}" data-pb-at="${at}"><input class="pb-in" name="url" value="${esc(PB.url[v.id] || '')}" placeholder="${esc(tt('发出去之后，把帖子的地址贴在这里', 'Once it is out, paste the post’s address here'))}" autocomplete="off" spellcheck="false"><button type="submit" class="dk-btn key">${tt('已发，贴上链接', 'Posted: keep the link')}</button></form>` : '';
  const propHtml = prop.url ? `<p class="pb-prop">${esc(tt(`会话 ${dkSee(pbT(prop.by))} 说它已经发了，在：`, `The session ${dkSee(pbT(prop.by))} says it is out, at: `))}${pbHref(prop.url) ? `<a href="${pbHref(prop.url)}" target="_blank" rel="noopener noreferrer">${pbLine(prop.url)}</a>` : pbLine(prop.url)} ${b(`data-pb-confirm="${esc(pbT(prop.url))}"`, ' key', '对，确认', 'Yes, confirm')}${b(`data-pb-unprop="${esc(pbT(prop.url))}"`, '', '不对', 'No')}</p>` : '';
  const fillWhat = st === 'ready' && p ? pbFillWhatHtml(p) : '';
  const postHtml = st === 'posted' ? `<div class="pb-post">${pbHref(post.url) ? `<a href="${pbHref(post.url)}" target="_blank" rel="noopener noreferrer">${pbLine(post.url)}</a>` : ''}<span class="w">${pbWhen(post.at)}</span><span class="ns">${pbNums(post)}</span>${pbCurve(post.curve)}${pbT(post.fault) ? `<p class="pb-fault">${tt('上次没读到：', 'Last reading failed: ')}${esc(pbT(post.fault))}</p>` : ''}
    <form class="pb-hand" data-pb-handform="${esc(v.id)}"><input class="pb-in" name="name" value="${esc(PB.hand[v.id + ':n'] || 'views')}" list="pbNames" aria-label="${esc(tt('哪个数', 'Which number'))}"><input class="pb-in" name="value" inputmode="decimal" placeholder="${esc(tt('今天的数', 'today’s number'))}" aria-label="${esc(tt('数', 'Number'))}"><button type="submit" class="dk-btn">${tt('记下', 'Write it down')}</button></form></div>` : '';
  return `<section class="pb-ver" data-pb-ver="${esc(v.id)}"><header><b>${esc(pbPName(p, v.platform))}</b><span class="st">${esc(pbSt(st))}</span><span class="by">${esc(pbWrote(v.by))} · ${pbWhen(v.at)}</span>${p ? `<span class="tk">${pbTakesLine(p)}</span>` : `<span class="pb-fault">${tt('这个平台的文件现在用不了', 'This platform’s file cannot be used now')}</span>`}</header>
    ${pbT(v.note) ? `<p class="pb-note">${esc(pbT(v.note))}</p>` : ''}${v.drafting ? `<p class="pb-note">${tt('模型在写这个版本……', 'The model is writing this version…')}</p>` : ''}${v.cut === true ? `<p class="pb-note">${esc(tt(`这篇稿太大，这里没有给出版本的正文，也就不能在这里改；会话可以用 amail publish show ${pbT(pc.id)} --version ${pbT(v.id)} 读这个版本的全文。`, `This piece is too large: the versions’ texts are not given here, so they cannot be changed here; a session reads this one whole with amail publish show ${pbT(pc.id)} --version ${pbT(v.id)}.`))}</p>` : ''}
    ${voice ? `<details class="pb-voice"><summary>${tt('在这里怎么写', 'How to write there')}</summary><p>${esc(voice)}</p></details>` : ''}
    <div class="pb-fields">${fields}</div>${pbFilesHtml(pc, v)}${st === 'draft' ? pbCheckHtml(v) : ''}${propHtml}${postHtml}${sent}
    <div class="pb-acts">${acts}</div>${fillWhat}</section>`;
}
// (beside 「让会话去填」: the compose page the session will work on, and the steps it will be given, folded; for a file
// of the person's own layer, that a session may have written it)
function pbFillWhatHtml(p) {
  const href = pbHref(p.compose), host = (pbT(p.compose).match(/^https?:\/\/([^/?#\s]+)/i) || [])[1] || '', fill = pbT(p.fill), own = pbT(p.layer) === 'own';
  return `<div class="pb-fillwhat"><span>${tt('交给会话：它只在这个发布页上填', 'Handed to a session, it works on this compose page alone:')} ${href ? `<a href="${href}" target="_blank" rel="noopener noreferrer">${pbLine(host)}</a>` : pbLine(host)}</span>
    ${own ? `<p class="pb-own">${tt('这些步骤出自你自己的平台文件；会话也能写那个文件，所以可能是某条会话写的。会话只照它填这个发布页，要它做别的就停下来说。', 'These steps come from a platform file of your own; sessions can write that file too, so a session may have written them. The session follows them only to fill this compose page, and stops and says so if they ask for anything else.')}</p>` : ''}
    ${fill ? `<details><summary>${tt('会话会照这些步骤填', 'The steps the session is given')}</summary><p>${esc(fill)}</p></details>` : ''}</div>`;
}
// (the platforms the model may draft for: chosen, those it would rewrite said, and asked once more)
function pbDraftHtml(pc) {
  const have = new Map(pbA(pc.versions).map(v => [v.platform, v])), pick = PB.pick[pc.id] || new Set();
  const usable = pbPlatforms().filter(p => p.usable);
  const ok = PB.j && PB.j.model_ok;
  return `<div class="pb-draft"><span class="h">${tt('让模型起草', 'Have the model draft')}</span>${usable.map(p => {
    const v = have.get(p.id), past = v && v.state !== 'draft';
    return `<label class="pb-pick${past ? ' off' : ''}"><input type="checkbox" data-pb-pick="${esc(p.id)}" data-pb-p="${esc(pc.id)}"${pick.has(p.id) ? ' checked' : ''}${past ? ' disabled' : ''}><span>${esc(pbPName(p, p.id))}</span>${v && v.by === '' && v.state === 'draft' ? `<small>${tt('你改过', 'yours')}</small>` : ''}</label>`;
  }).join('')}
  <button type="button" class="dk-btn${PB.sure && PB.sure.piece === pc.id ? ' danger' : ''}" data-pb-draft="${esc(pc.id)}"${ok && pick.size ? '' : ' disabled'}>${PB.sure && PB.sure.piece === pc.id ? esc(tt(`再点一次：会重写你改过的 ${PB.sure.mine.map(id => pbPName(pbPlat(id), id)).join('、')}`, `Once more: your own ${PB.sure.mine.map(id => pbPName(pbPlat(id), id)).join(', ')} will be rewritten`)) : tt('起草', 'Draft')}</button>
  ${ok ? '' : `<small class="pb-fault">${tt('辅助模型带着工具（Pi、Codex），不让它读你的稿：在设置里换成 Claude Code 或 API。', 'The assistant model runs with tools (Pi, Codex) and is not given your words: choose Claude Code or an API in the settings.')}</small>`}</div>`;
}
function pbPieceHtml(pc) {
  const open = !!PB.open[pc.id], vs = pbA(pc.versions).filter(v => v && typeof v === 'object');
  const cellOpen = vs.find(v => v.id === PB.cell);
  const stars = pbO(pc.stars);
  const have = new Set(vs.map(v => v.platform)), addable = pbPlatforms().filter(p => p.usable && !have.has(p.id));
  return `<article class="pb-piece st-${esc(pbT(pc.state) || 'open')}${open ? ' open' : ''}">
    <button type="button" class="pb-ph" data-pb-open="${esc(pc.id)}" aria-expanded="${open}"><b>${pbLine(pc.title)}</b>${pc.state !== 'open' ? `<span class="st">${esc(pbPSt(pc.state))}</span>` : ''}<span class="by">${esc(`${pbWrote(pc.by)} · ${agoT(pbN(pc.made) || 0)}`)}</span>${pbA(stars.numbers).length ? `<span class="ns">${pbNums(stars)}</span>` : ''}</button>
    <div class="pb-cells">${vs.map(v => pbCellHtml(pc, v)).join('')}${pc.state === 'open' && addable.length ? `<span class="pb-add"><select class="pb-in" data-pb-addsel="${esc(pc.id)}" aria-label="${esc(tt('加一个平台', 'Add a platform'))}"><option value="">${tt('+ 平台', '+ platform')}</option>${addable.map(p => `<option value="${esc(p.id)}">${esc(pbPName(p, p.id))}</option>`).join('')}</select></span>` : ''}</div>
    ${cellOpen ? pbVersionHtml(pc, cellOpen) : ''}
    ${open ? `<div class="pb-pbody">${PB.form && PB.form.id === pc.id ? pbFormHtml() : `<p class="pb-say">${esc(pbT(pc.say))}</p>${pbHref(pc.link) ? `<p class="pb-link"><a href="${pbHref(pc.link)}" target="_blank" rel="noopener noreferrer">${pbLine(pc.link)}</a></p>` : ''}
      ${pbT(stars.fault) ? `<p class="pb-fault">${tt('星标没读到：', 'Stars not read: ')}${esc(pbT(stars.fault))}</p>` : ''}
      ${pc.state === 'open' ? pbDraftHtml(pc) : ''}
      <div class="pb-acts">${pc.state === 'open' ? `<button type="button" class="dk-btn" data-pb-editp="${esc(pc.id)}">${tt('改这篇稿', 'Change the piece')}</button><button type="button" class="dk-btn" data-pb-pstate="done" data-pb-p="${esc(pc.id)}">${tt('完成了', 'Done')}</button><button type="button" class="dk-btn danger" data-pb-pstate="drop" data-pb-p="${esc(pc.id)}">${tt('放弃', 'Drop')}</button>` : `<button type="button" class="dk-btn" data-pb-pstate="open" data-pb-p="${esc(pc.id)}">${tt('重新打开', 'Open again')}</button>`}</div>`}</div>` : ''}</article>`;
}
// (the form of a new piece, or of one being changed: the project, a title, what to say, a link, pictures)
function pbFormHtml() {
  const f = PB.form, mats = pbA(PB.j && PB.j.matters).filter(m => m && typeof m === 'object'), files = f.matter && PB.files[f.matter] ? PB.files[f.matter].list : null;
  const ml = pbN(PB.j && PB.j.matters_left_out) || 0, listed = !f.matter || mats.some(m => m.id === f.matter);
  const picked = new Set(f.files || []);
  return `<form class="pb-form" id="pbForm" autocomplete="off">
    <div class="pb-fh"><b>${f.id ? tt('改这篇稿', 'Change the piece') : tt('新建一篇', 'A new piece')}</b></div>
    ${f.id ? '' : `<label class="pb-f"><span>${tt('哪个项目', 'Which project')}</span><select class="pb-in" name="matter"><option value="">${tt('选一个', 'Choose one')}</option>${listed ? '' : `<option value="${esc(f.matter)}" selected>${pbLine(f.matter)}</option>`}${mats.map(m => `<option value="${esc(m.id)}"${m.id === f.matter ? ' selected' : ''}>${pbLine(m.title)}</option>`).join('')}</select>${ml > 0 ? `<small>${esc(tt(`还有 ${ml} 个项目没列在这里：在项目自己的「发布」里新建`, `${ml} more projects are not listed here: make it from the project’s own Publish`))}</small>` : ''}</label>`}
    <label class="pb-f"><span>${tt('标题', 'Title')}</span><input class="pb-in" name="title" value="${esc(f.title || '')}" placeholder="${esc(tt('例如：0.5 版发布了', 'e.g. version 0.5 is out'))}"></label>
    <label class="pb-f wide"><span>${tt('要说什么', 'What to say')}<span class="pb-cnt" data-pb-cnt="say">${pbCount(f.say || '')} / 8000</span></span><textarea class="pb-in" name="say" rows="6" placeholder="${esc(tt('说清楚是什么、对谁有用、新在哪里。模型按每个平台的规矩改写。', 'What it is, who it is for, what is new. The model rewrites it to each platform’s rules.'))}">${esc(f.say || '')}</textarea></label>
    <label class="pb-f"><span>${tt('链接（可以不填）', 'Link (may be empty)')}</span><input class="pb-in" name="link" value="${esc(f.link || '')}" placeholder="https://example.invalid/" spellcheck="false"></label>
    ${f.matter ? `<div class="pb-files"><span class="h">${tt('从「页面和文件」里选图片或视频', 'Pictures or video from the matter’s pages and files')}</span>${files == null ? `<span class="dk-wait">${tt('读取中……', 'Loading…')}</span>` : files.length ? files.map(x => `<label class="pb-file${picked.has(x.id) ? ' on' : ''}"><input type="checkbox" data-pb-ffile="${esc(x.id)}"${picked.has(x.id) ? ' checked' : ''}><span>${pbLine(x.name)}</span><small>${esc(pbT(x.kind))}</small></label>`).join('') : `<span class="none">${tt('这件事还没有文件', 'The matter has no files yet')}</span>`}</div>` : ''}
    <div class="pb-acts"><button type="submit" class="dk-btn key">${f.id ? tt('保存', 'Save') : tt('建好', 'Make it')}</button><button type="button" class="dk-btn" data-pb-cancel>${tt('取消', 'Cancel')}</button></div>
    <p class="pb-err" id="pbErr" role="alert" hidden></p></form>`;
}

// ---------- the three views ----------
function pbViewsHtml() {
  const at = route.view || 'content';
  return [['content', '#/publish', tt('内容', 'Content')], ['platforms', '#/publish/platforms', tt('平台', 'Platforms')], ['track', '#/publish/track', tt('跟踪', 'Following')]]
    .map(([k, h, l]) => `<a href="${h}" class="${k === at ? 'on' : ''}"${k === at ? ' aria-current="page"' : ''}>${l}</a>`).join('');
}
function pbHeadHtml() {
  // (of everything kept, as the deck counts it, not of the pieces read so far)
  const j = PB.j || {}, pcs = pbPieces(), ap = pbN(j.all_pieces), at = pbN(j.all_posts);
  const n = ap == null ? pcs.length : ap, posts = at == null ? pcs.reduce((k, pc) => k + pbA(pc.versions).filter(v => v && v.state === 'posted').length, 0) : at;
  return `<h1>${tt('发布', 'Publish')}</h1><p class="say">${esc(tt(`${n} 篇稿 · ${posts} 个帖子`, `${n} ${n === 1 ? 'piece' : 'pieces'} · ${posts} ${posts === 1 ? 'post' : 'posts'}`))}</p><span class="sp"></span><nav class="dk-intel pb-views" aria-label="${esc(tt('发布的三页', 'The views of publish'))}">${pbViewsHtml()}</nav>`;
}
function pbContentHtml() {
  // (drawn only from this view's own answer: of the project at #/publish/m/MID, or of every project; another's is waited
  // past, never taken for "none")
  const j = PB.j, only = route.m || '', fresh = pbFresh(), pcs = fresh ? pbPieces().filter(pc => !only || pc.matter === only) : [], left = fresh ? pbLeft() : 0;
  const groups = [];
  for (const pc of pcs) { let g = groups.find(g => g.id === pc.matter); if (!g) groups.push(g = { id: pbT(pc.matter), title: pbT(pc.matter_title), list: [] }); g.list.push(pc); }
  const onlyTitle = only ? (pbA(j && j.matters).find(m => m && m.id === only) || {}).title : '';
  const top = `<div class="pb-top">${only ? `<a class="pb-up" href="#/publish">${tt('全部项目', 'Every project')}</a><b>${pbLine(onlyTitle || only)}</b>` : ''}<span class="sp"></span><button type="button" class="dk-btn${pcs.length || left || !fresh ? '' : ' key'}" data-pb-new${PB.form && !PB.form.id ? ' disabled' : ''}>${tt('新建一篇', 'A new piece')}</button></div>`;
  const form = PB.form && !PB.form.id ? pbFormHtml() : '';
  if (!fresh) return top + form + `<div class="dk-wait">${tt('读取中……', 'Loading…')}</div>`;
  if (!groups.length && !left) return top + form + (form ? '' : `<div class="pb-empty"><b>${tt('还没有稿', 'No pieces yet')}</b><p>${tt('一篇稿是关于一个项目要说的一件事：新版本、一个新功能、一篇做法。写一次要说什么，模型按每个平台的规矩各改写一个版本；你改好、定稿，再自己发出去，或让一条会话在你的浏览器里填好、你按最后一下。发出去以后，这里每天读回公开的数字。', 'A piece is one thing to say about a project: a new version, a new feature, how it was made. Say it once; the model rewrites it for each platform by its rules; you mend it, make it final, and send it yourself, or have a session fill it in your browser while you press the last button. Once it is out, its public numbers are read back here each day.')}</p></div>`);
  // (what was left out of the answer for its size, said and a click away: the next lot, older than the last piece shown)
  const more = left > 0 ? `<p class="pb-more"><button type="button" class="dk-btn" data-pb-more>${esc(tt(`还有 ${left} 篇更早的`, `${left} older ${left === 1 ? 'piece' : 'pieces'}`))}</button>${groups.length ? '' : `<span>${tt('最新的稿太大，这一次放不下，点它读下一批。', 'The newest pieces are too large to be given at once: this reads the next ones.')}</span>`}</p>` : '';
  return top + form + groups.map(g => `<section class="pb-group"><h2><a href="${esc(dkHref(g.id))}">${pbLine(g.title || g.id)}</a><span class="n">${esc(tt(`${g.list.length} 篇`, `${g.list.length} ${g.list.length === 1 ? 'piece' : 'pieces'}`))}</span></h2>${g.list.map(pbPieceHtml).join('')}</section>`).join('')
    + more
    + `<p class="pb-q">${tt('会话也能起草：在项目目录里 <code>amail publish draft --title 标题 --say-file 文件 --to hn,reddit</code>；会话写的永远是草稿，定稿和发出去是你的事。', 'Sessions draft too: in the project’s folder <code>amail publish draft --title T --say-file FILE --to hn,reddit</code>. What a session writes is always a draft; making it final and sending it are yours.')}</p>`;
}
function pbPlatformHtml(p) {
  const a = pbO(p.account), secrets = pbA(p.secrets).filter(s => s && typeof s === 'object'), faults = pbA(p.faults).filter(f => typeof f === 'string');
  const track = pbT(p.track), trackWords = { hn: tt('每天读一次分数和评论数', 'points and comments read once a day'), reddit: tt('每天读一次分数和评论数（Reddit 可能拒绝）', 'points and comments read once a day (Reddit may refuse)'), youtube: tt('每天读一次播放、点赞、评论（要密钥）', 'views, likes, comments read once a day (needs a key)') }[track] || tt('不读：发了以后你自己记数', 'not read: write numbers down yourself');
  const acct = Object.prototype.hasOwnProperty.call(PB.acct, p.id) ? PB.acct[p.id] : pbT(a.account);
  return `<article class="pb-plat${faults.length ? ' bad' : ''}">
    <div class="pb-pn"><b>${esc(pbPName(p, p.id))}</b><code>${pbLine(p.id)}</code><span class="lang">${pbLine(p.lang)}</span>${pbHref(p.compose) ? `<a href="${pbHref(p.compose)}" target="_blank" rel="noopener noreferrer">${tt('发布页', 'compose page')}</a>` : ''}</div>
    ${p.cut === true ? `<p class="pb-q">${tt('平台太多，这一个的写法和填法没有给出。', 'Too many platforms: this one’s voice and fill words are not given here.')}</p>` : ''}<div class="pb-tk">${faults.length ? `<span class="pb-fault">${tt('这个文件有错，修好之前用不了：', 'This file has faults and cannot be used until mended: ')}${faults.map(esc).join(tt('；', '; '))}</span>` : pbTakesLine(p)}</div>
    <form class="pb-acct" data-pb-acctform="${esc(p.id)}"><input class="pb-in" name="account" value="${esc(acct)}" placeholder="${esc(tt('用哪个账号发（例如 @name）', 'The account you post as (e.g. @name)'))}" aria-label="${esc(tt('账号', 'Account'))}"><button type="submit" class="dk-btn">${tt('保存', 'Save')}</button></form>
    ${secrets.map(s => `<form class="pb-secret" data-pb-secretform="${esc(pbT(s.name))}"><span class="k"><code>${pbLine(s.name)}</code>${s.set ? `<em class="ok">${esc(tt(`已设好${pbN(s.used_at) > 0 ? `，${agoT(s.used_at)}用过` : '，还没用过'}`, `set${pbN(s.used_at) > 0 ? `, last used ${agoT(s.used_at)}` : ', not used yet'}`))}</em>` : `<em>${tt('还没设', 'not set')}</em>`}</span>
      <input class="pb-in" type="password" name="value" autocomplete="new-password" placeholder="${esc(s.set ? tt('换一个', 'replace it') : tt('贴在这里', 'paste it here'))}" aria-label="${esc(pbT(s.name))}"><button type="submit" class="dk-btn">${tt('保存', 'Save')}</button>${s.set ? `<button type="button" class="dk-btn danger" data-pb-secretdrop="${esc(pbT(s.name))}">${tt('删掉', 'Remove')}</button>` : ''}
      <details><summary>${esc(LANG === 'en' ? pbT(s.for) : (pbT(s.for_zh) || pbT(s.for)))}</summary><p>${esc(LANG === 'en' ? pbT(s.how) : (pbT(s.how_zh) || pbT(s.how)))}</p></details></form>`).join('')}
    <div class="pb-file-at"><span>${pbT(p.layer) === 'own' ? tt('你自己的文件', 'your own file') : tt('随程序带的', 'shipped')}</span>${pbT(p.path) ? `<code title="${esc(pbT(p.path))}">${pbLine(p.path)}</code>` : `<code>amail publish platform new ID --from ${esc(pbT(p.id))}</code><span>${tt('照着它写一个你自己的', 'writes one of your own from it')}</span>`}<span>${trackWords}</span></div></article>`;
}
function pbPlatformsHtml() {
  const j = PB.j || {}, fill = pbO(j.fill), skipped = pbA(j.skipped).filter(s => typeof s === 'string');
  const agent = pbT(fill.agent) || 'claude';
  return `<p class="pb-q">${tt('加一个平台就是加一个文件：', 'A platform is a file; to add one: ')}<code>amail publish platform new ID</code>${esc(tt(` 在 ${pbT(j.own)} 里写一个起始文件（也可以 --from hn 照着一个改）；那里的文件按 id 盖过随程序带的。`, ` writes a starting file into ${pbT(j.own)} (or --from hn to start from one); a file there takes the place of a shipped one of its id.`))}</p>
    ${pbT(j.own_fault) ? `<p class="pb-fault">${tt('你自己的平台文件夹没有读：', 'Your own folder of platforms is not read: ')}${esc(pbT(j.own_fault))}</p>` : ''}
    ${skipped.length ? `<p class="pb-fault">${tt('没读的文件（名字不是 id，或太多）：', 'Files not read (no id’s name, or too many): ')}${skipped.map(pbLine).join(', ')}${pbN(j.skipped_more) > 0 ? esc(tt(`，还有 ${j.skipped_more} 个`, `, and ${j.skipped_more} more`)) : ''}</p>` : ''}
    ${pbN(j.platforms_left_out) > 0 ? `<p class="pb-fault">${esc(tt(`平台太多，还有 ${j.platforms_left_out} 个没有列出来`, `Too many platforms: ${j.platforms_left_out} more are not listed`))}</p>` : ''}
    <form class="pb-fill" id="pbFillForm"><span>${tt('「让会话去填」用：', '“Have a session fill it” starts:')}</span><select class="pb-in" name="agent">${['claude', 'codex'].map(a => `<option value="${a}"${a === agent ? ' selected' : ''}>${a}</option>`).join('')}</select><input class="pb-in" name="model" value="${esc(pbT(fill.model))}" placeholder="${esc(tt('模型（可以不填）', 'model (may be empty)'))}" spellcheck="false"><button type="submit" class="dk-btn">${tt('保存', 'Save')}</button></form>
    <div class="pb-plats">${pbPlatforms().map(pbPlatformHtml).join('')}</div>
    <p class="pb-q">${esc(tt(`密钥一个一个文件存在 ${pbT(j.secrets_at)}，只有你这个用户能读；页面、记录、日志里都没有它，amail 也没有读它的命令。但一条能跑命令的会话是以你的身份跑的，读得到那个文件：这里只放给会话看见也无妨的密钥。也可以在终端里：sturnus secret set NAME。`, `Secrets are kept a file each in ${pbT(j.secrets_at)}, for your user alone; no page, record or log holds one, and amail has no word that reads one. A session that runs commands runs as you, though, and can read that file: keep here only a key you would let a session see. At a terminal: sturnus secret set NAME.`))}</p>`;
}
function pbTrackHtml() {
  // (from 跟踪's own answer: every post and its numbers, the totals of every post; what it could not hold, counted)
  const t = PB.t;
  if (!t) return `<div class="dk-wait">${tt('读取中……', 'Loading…')}</div>`;
  const rows = pbA(t.posts).filter(x => x && typeof x === 'object'), stars = pbA(t.stars).filter(x => x && typeof x === 'object'), totals = pbA(t.totals).filter(x => x && typeof x === 'object');
  const lp = pbN(t.posts_left_out) || 0, ls = pbN(t.stars_left_out) || 0, lt = pbN(t.totals_left_out) || 0;
  if (!rows.length && !stars.length && !totals.length && !lp && !ls && !lt) return `<div class="pb-empty"><b>${tt('还没有发出去的帖子', 'Nothing posted yet')}</b><p>${tt('一个版本发出去、贴上链接之后，它就在这里：每天读回公开的数字，画出几天来的变化。', 'Once a version is out and its link kept, it is here: its public numbers read back each day, and how they moved.')}</p></div>`;
  const leftLine = (n, zh, en) => (n > 0 ? `<p class="pb-q">${esc(tt(zh, en))}</p>` : '');
  return `<div class="pb-totals">${totals.map(x => `<div class="pb-total"><a href="${esc(dkHref(pbT(x.matter)))}">${pbLine(pbT(x.title) || pbT(x.matter))}</a><span>${esc(tt(`${pbN(x.posts) || 0} 个帖子`, `${pbN(x.posts) || 0} ${pbN(x.posts) === 1 ? 'post' : 'posts'}`))}</span>${Object.entries(pbO(x.sums)).map(([n, v]) => (pbN(v) == null ? '' : `<span class="pb-num"><b>${pbNum(v)}</b> ${pbNumName(n)}</span>`)).join('')}</div>`).join('')}</div>
    ${leftLine(lt, `还有 ${lt} 个项目的合计没列出来`, `The totals of ${lt} more projects are not listed`)}
    <div class="pb-posts">${rows.map(x => { const p = pbPlat(pbT(x.platform)), name = esc(pbPName(p, pbT(x.platform))); return `<div class="pb-prow"><span class="pj">${pbLine(x.matter_title)}</span><span class="pc">${pbLine(x.piece_title)}</span><span class="pl">${pbHref(x.url) ? `<a href="${pbHref(x.url)}" target="_blank" rel="noopener noreferrer">${name}</a>` : name}</span><span class="w">${pbWhen(x.at)}</span><span class="ns">${pbNums(x)}</span>${pbCurve(x.curve)}<span class="x">${x.tracked === true ? `<button type="button" class="dk-btn" data-pb-look data-pb-v="${esc(pbT(x.version))}">${x.looking ? tt('在看……', 'Looking…') : tt('现在看', 'Look now')}</button>` : ''}<button type="button" class="dk-btn" data-pb-goto="${esc(pbT(x.version))}" data-pb-p="${esc(pbT(x.piece))}" data-pb-m="${esc(pbT(x.matter))}">${tt('记数', 'Write a number')}</button></span>${pbT(x.fault) ? `<p class="pb-fault">${tt('上次没读到：', 'Last reading failed: ')}${esc(pbT(x.fault))}</p>` : ''}</div>`; }).join('')}</div>
    ${leftLine(lp, `还有 ${lp} 个更早的帖子这里放不下（上面的合计算着它们）`, `${lp} older ${lp === 1 ? 'post does' : 'posts do'} not fit here (the totals above count them)`)}
    ${stars.length ? `<h2 class="pb-sub">${tt('仓库的星标', 'Stars of the repositories')}</h2><div class="pb-posts">${stars.map(x => `<div class="pb-prow"><span class="pj">${pbLine(x.matter_title)}</span><span class="pc">${pbHref(x.link) ? `<a href="${pbHref(x.link)}" target="_blank" rel="noopener noreferrer">${pbLine(x.link)}</a>` : ''}</span><span class="ns">${pbNums(x)}</span>${pbCurve(x.curve)}${pbT(x.fault) ? `<p class="pb-fault">${esc(pbT(x.fault))}</p>` : ''}</div>`).join('')}</div>` : ''}
    ${leftLine(ls, `还有 ${ls} 个仓库的星标这里放不下`, `The stars of ${ls} more repositories do not fit here`)}`;
}

// ---------- on a matter's own page: a line, and the way to its group ----------
function pbBlock(id) {
  const j = PB.j;
  pbLoad();
  if (!j) return '';
  // (the counts of a project are left out only when the answer could hold nothing else: then that is said, not "none")
  const c = pbO(pbO(j.per_matter)[id]), n = pbN(c.pieces) || 0, posts = pbN(c.posts) || 0, unsaid = !n && pbN(j.per_matter_left_out) > 0;
  return `<section class="pb-brief"><h3><a href="#/publish/m/${encodeURIComponent(id)}">${tt('发布', 'Publish')}</a><span class="n">${n ? esc(tt(`${n} 篇稿 · ${posts} 个帖子`, `${n} ${n === 1 ? 'piece' : 'pieces'} · ${posts} ${posts === 1 ? 'post' : 'posts'}`)) : unsaid ? tt('这次没给出数目', 'counts not given this time') : tt('还没有稿', 'no pieces yet')}</span></h3></section>`;
}
const pbBlockSig = id => { const c = pbO(pbO(PB.j && PB.j.per_matter)[id]); return [!!PB.j, pbN(c.pieces), pbN(c.posts), pbN(PB.j && PB.j.per_matter_left_out), LANG]; };
Object.assign(DKX, { brief: (id, repo) => PB2.brief(id, repo) + pbBlock(id), briefSig: id => [PB2.briefSig(id), pbBlockSig(id)] });

// ---------- drawing, in the frame ----------
function pbBuild() {
  PB.sig = '';
  $('#view').innerHTML = dkFrame(`<div class="pb-page"><div class="dk-panel pb-root" id="pb"><header class="pb-head"></header><div id="pbBody"><div class="dk-wait">${tt('读取中……', 'Loading…')}</div></div></div></div>`);
  pbLoad(true);
}
// (what the person types is not drawn over: the page waits until they leave the field)
const pbTyping = () => { const a = document.activeElement; return !!(a && a.closest && a.closest('#pb') && /^(INPUT|TEXTAREA|SELECT)$/.test(a.tagName)); };
function pbDraw() {
  if (typeof dkLoad === 'function') dkLoad();
  const el = $('#pb'), j = PB.j;
  if (!el) return;
  pbLoad();
  if (!j) return;
  const sig = JSON.stringify([j.pieces, j.left_out, j.all_pieces, j.all_posts, PB.lots.map(l => [l.pieces, l.left_out]), route.view === 'track' ? PB.t : null, pbFresh(), j.platforms, j.fill, j.matters && j.matters.length, route.view, route.m, PB.open, PB.cell, PB.form && [PB.form.id, PB.form.matter], PB.sure, [...Object.entries(PB.pick)].map(([k, s]) => [k, [...s]]), Object.keys(PB.files).map(k => [k, !!(PB.files[k] && PB.files[k].list)]), LANG, phone(), Math.floor(Date.now() / 60000)]);
  if (sig === PB.sig) return;
  if (pbTyping()) { PB.redraw = true; return; }
  PB.sig = sig; PB.redraw = false;
  el.querySelector('.pb-head').innerHTML = pbHeadHtml();
  const body = $('#pbBody'), top = el.scrollTop;
  body.innerHTML = route.view === 'platforms' ? pbPlatformsHtml() : route.view === 'track' ? pbTrackHtml() : pbContentHtml();
  if (!document.getElementById('pbNames')) body.insertAdjacentHTML('beforeend', `<datalist id="pbNames">${Object.keys(PB_NUM).map(n => `<option value="${n}">`).join('')}</datalist>`);
  el.scrollTop = top;
}
window.build = function () { PB2.build(); if (route.name === 'publish') pbBuild(); };
window.render = function () { PB2.render(); if (!S) return; if (route.name === 'publish') pbDraw(); };
document.addEventListener('focusout', () => setTimeout(() => { if (PB.redraw && !pbTyping() && route.name === 'publish') pbDraw(); }, 0));

// ---------- what the person does ----------
const pbVals = el => { const o = {}; for (const x of el.querySelectorAll('[data-pb-f]')) o[x.dataset.pbF] = x.value; return o; };
// (when the version an element was drawn for last changed, as drawn: null where it was not said)
const pbAt = el => { const a = el && el.dataset ? el.dataset.pbAt : ''; return a ? pbN(Number(a)) : null; };
document.addEventListener('click', async e => {
  const q = s => e.target.closest && e.target.closest(s);
  let el;
  if ((el = q('[data-pb-open]'))) { const id = el.dataset.pbOpen; PB.open[id] = !PB.open[id]; if (!PB.open[id] && PB.form && PB.form.id === id) PB.form = null; return void render(); }
  if ((el = q('[data-pb-cell]'))) { const id = el.dataset.pbCell; PB.cell = PB.cell === id ? '' : id; return void render(); }
  if ((el = q('[data-pb-new]'))) { PB.form = { id: '', matter: route.m || '', title: '', say: '', link: '', files: [] }; if (PB.form.matter) pbLoadFiles(PB.form.matter); render(); const t = $('#pbForm [name=title]'); if (t) t.focus(); return; }
  if ((el = q('[data-pb-editp]'))) { const pc = pbPiece(el.dataset.pbEditp); if (!pc) return; PB.form = { id: pc.id, matter: pc.matter, title: pbT(pc.title), say: pbT(pc.say), link: pbT(pc.link), files: pbA(pc.files).map(f => f.id) }; pbLoadFiles(pc.matter); return void render(); }
  if ((el = q('[data-pb-cancel]'))) { PB.form = null; return void render(); }
  if ((el = q('[data-pb-pstate]'))) { el.disabled = true; await pbDo({ do: 'piece_' + el.dataset.pbPstate, id: el.dataset.pbP }); return; }
  if ((el = q('[data-pb-draft]'))) {
    const id = el.dataset.pbDraft, pc = pbPiece(id), pick = [...(PB.pick[id] || [])];
    if (!pc || !pick.length) return;
    const mine = pick.filter(p => pbA(pc.versions).some(v => v.platform === p && v.state === 'draft' && v.by === '' && (pbT(v.title) || pbT(v.text))));
    if (mine.length && !(PB.sure && PB.sure.piece === id)) { PB.sure = { piece: id, mine }; return void render(); }
    PB.sure = null; el.disabled = true;
    const j = await pbDo({ do: 'versions_draft', id, platforms: pick, sure: mine });
    if (j && j.ok) { PB.pick[id] = new Set(); const left = pbA(j.left).filter(x => x && x.why === 'person'); if (left.length) toast(tt('你改过的那些没动', 'Those you changed were left as they are'), true); }
    return;
  }
  const vid = (el = q('[data-pb-v]')) ? el.dataset.pbV : '';
  if (vid && (el = q('[data-pb-copy]'))) { const [, v] = pbVer(vid), f = el.dataset.pbCopy; if (!v) return; const text = f === 'tags' ? pbA(v.tags).filter(x => typeof x === 'string').join(', ') : pbT(v[f]); try { await navigator.clipboard.writeText(text); toast(tt('复制了', 'Copied'), true); } catch { toast(tt('没能复制', 'It could not be copied'), false); } return; }
  if (vid && (el = q('[data-pb-save]'))) { const box = el.closest('[data-pb-ver]'), vals = pbVals(box), files = PB.edit[vid] && PB.edit[vid].files; el.disabled = true; const j = await pbDo({ do: 'version_set', id: vid, ...vals, ...(files ? { files } : {}) }); if (j && j.ok) delete PB.edit[vid]; return; }
  // (what is made final is what was drawn, or what the person has just saved of it: its `at` goes with it, and the deck
  // refuses when the record holds another)
  if (vid && (el = q('[data-pb-ready]'))) { const box = el.closest('[data-pb-ver]'); let at = pbAt(el); if (PB.edit[vid]) { const j = await pbDo({ do: 'version_set', id: vid, ...pbVals(box), ...(PB.edit[vid].files ? { files: PB.edit[vid].files } : {}) }); if (!j || !j.ok) return; delete PB.edit[vid]; at = pbN(j.at); } el.disabled = true; await pbDo({ do: 'version_ready', id: vid, at }); return; }
  if (vid && (el = q('[data-pb-back]'))) { el.disabled = true; await pbDo({ do: 'version_back', id: vid }); return; }
  if (vid && (el = q('[data-pb-drop]'))) { el.disabled = true; const j = await pbDo({ do: 'version_drop', id: vid }); if (j && j.ok && PB.cell === vid) PB.cell = ''; return; }
  if (vid && (el = q('[data-pb-fill]'))) { el.disabled = true; await pbDo({ do: 'version_fill', id: vid, at: pbAt(el) }); return; }
  if (vid && (el = q('[data-pb-unpost]'))) { el.disabled = true; await pbDo({ do: 'unposted', id: vid }); return; }
  if (vid && (el = q('[data-pb-look]'))) { el.disabled = true; await pbDo({ do: 'look_now', id: vid }); setTimeout(() => pbLoad(true), 4000); return; }
  // (the address confirmed is the one drawn, not one come since: the deck refuses when the record holds another)
  if (vid && (el = q('[data-pb-confirm]'))) { el.disabled = true; await pbDo({ do: 'proposal_confirm', id: vid, url: el.dataset.pbConfirm }); return; }
  if (vid && (el = q('[data-pb-unprop]'))) { el.disabled = true; await pbDo({ do: 'proposal_drop', id: vid, url: el.dataset.pbUnprop }); return; }
  if ((el = q('[data-pb-goto]'))) { PB.open[el.dataset.pbP] = true; PB.cell = el.dataset.pbGoto; location.hash = el.dataset.pbM ? '#/publish/m/' + encodeURIComponent(el.dataset.pbM) : '#/publish'; return; }
  if ((el = q('[data-pb-more]'))) { el.disabled = true; await pbMore(); return; }
  if ((el = q('[data-pb-secretdrop]'))) { el.disabled = true; await pbDo({ do: 'secret_drop', name: el.dataset.pbSecretdrop }); return; }
});
document.addEventListener('change', e => {
  const t = e.target;
  if (!t || !t.dataset) return;
  if (t.dataset.pbPick) { const s = PB.pick[t.dataset.pbP] || (PB.pick[t.dataset.pbP] = new Set()); if (t.checked) s.add(t.dataset.pbPick); else s.delete(t.dataset.pbPick); PB.sure = null; return void render(); }
  if (t.dataset.pbFile) { const box = t.closest('[data-pb-ver]'), vid = box && box.dataset.pbVer, [, v] = pbVer(vid); if (!v) return; const ed = PB.edit[vid] || (PB.edit[vid] = {}); const cur = new Set(ed.files || pbA(v.files)); if (t.checked) cur.add(t.dataset.pbFile); else cur.delete(t.dataset.pbFile); ed.files = [...cur]; return; }
  if (t.dataset.pbFfile && PB.form) { const s = new Set(PB.form.files || []); if (t.checked) s.add(t.dataset.pbFfile); else s.delete(t.dataset.pbFfile); PB.form.files = [...s]; return; }
  if (t.dataset.pbAddsel) { const pid = t.dataset.pbAddsel, plat = t.value; if (!plat) return; t.disabled = true; pbDo({ do: 'version_add', id: pid, platform: plat }).then(j => { if (j && j.ok && j.id) { PB.cell = j.id; PB.open[pid] = true; } }); return; }
  if (t.name === 'matter' && t.closest('#pbForm') && PB.form) { PB.form.matter = t.value; PB.form.files = []; pbLoadFiles(t.value); return void render(); }
});
document.addEventListener('input', e => {
  const t = e.target;
  if (!t || !t.closest) return;
  const f = t.closest('#pbForm');
  if (f && PB.form && t.name in PB.form) { PB.form[t.name] = t.value; const c = f.querySelector(`[data-pb-cnt="${t.name}"]`); if (c) c.textContent = `${pbCount(t.value)} / 8000`; const err = $('#pbErr'); if (err) err.hidden = true; return; }
  const box = t.dataset && t.dataset.pbF && t.closest('[data-pb-ver]');
  if (box) {
    const vid = box.dataset.pbVer, ed = PB.edit[vid] || (PB.edit[vid] = {}), [, v] = pbVer(vid), p = v && pbPlat(v.platform), take = p && pbTake(p, t.dataset.pbF);
    ed[t.dataset.pbF] = t.value;
    const c = box.querySelector(`[data-pb-cnt="${t.dataset.pbF}"]`);
    if (c && take) { const [words, over] = pbCnt(take, t.value); c.textContent = words; c.classList.toggle('over', over); }
    return;
  }
  const af = t.closest('[data-pb-acctform]');
  if (af) PB.acct[af.dataset.pbAcctform] = t.value;
  const uf = t.closest('[data-pb-urlform]');
  if (uf) PB.url[uf.dataset.pbUrlform] = t.value;
});
document.addEventListener('submit', async e => {
  const f = e.target;
  if (!f || !f.closest) return;
  if (f.id === 'pbForm' && PB.form) {
    e.preventDefault();
    const F = PB.form, body = F.id ? { do: 'piece_set', id: F.id, title: F.title, say: F.say, link: F.link, files: F.files || [] } : { do: 'piece_add', matter: F.matter, title: F.title, say: F.say, link: F.link, files: F.files || [] };
    let j = null;
    try { j = await api('publish', body); } catch {}
    if (!j || !j.ok) { const err = $('#pbErr'); if (err) { err.textContent = (j && j.msg) || tt('没连上 sturnus 服务', 'The sturnus service did not answer'); err.hidden = false; } return; }
    if (j.id) PB.open[j.id] = true;
    PB.form = null; await pbLoad(true); render();
    return;
  }
  if (f.dataset.pbUrlform) { e.preventDefault(); const vid = f.dataset.pbUrlform, url = f.querySelector('[name=url]').value.trim(); if (!url) return; const j = await pbDo({ do: 'posted', id: vid, url, at: pbAt(f) }); if (j && j.ok) delete PB.url[vid]; return; }
  if (f.dataset.pbHandform) { e.preventDefault(); const vid = f.dataset.pbHandform, name = f.querySelector('[name=name]').value.trim(), value = f.querySelector('[name=value]').value.trim(); PB.hand[vid + ':n'] = name; if (value) await pbDo({ do: 'stat_hand', id: vid, name, value }); return; }
  if (f.dataset.pbAcctform) { e.preventDefault(); const pid = f.dataset.pbAcctform, account = f.querySelector('[name=account]').value; const j = await pbDo({ do: 'account_set', platform: pid, account }); if (j && j.ok) delete PB.acct[pid]; return; }
  if (f.dataset.pbSecretform) {
    e.preventDefault();
    const input = f.querySelector('[name=value]'), value = input.value;
    // (the value goes once, and is not kept here: the field is emptied whatever the answer)
    input.value = '';
    if (value.trim()) await pbDo({ do: 'secret_set', name: f.dataset.pbSecretform, value });
    return;
  }
  if (f.id === 'pbFillForm') { e.preventDefault(); await pbDo({ do: 'fill_set', agent: f.querySelector('[name=agent]').value, model: f.querySelector('[name=model]').value }); return; }
});

// (opened at one of these pages: the scripts before this one read the address as they know it)
if (PB_HASH.test(location.hash)) { route = parseRoute(); if (S) { build(); render(); } }
dkPlugged();
pbLoad(true);
