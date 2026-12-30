// Sturnus: publish (the built-in plugin `publish`, crates/publish). A project's news for the platforms: pieces (what
// to say about a project), a version of each for each platform (written to its rules), the person's word that one is
// final, sending by hand or by a session that fills the compose page, and the public numbers read back. Three views
// in a row at the top: 内容 (#/publish, one project's group at #/publish/m/MID), 平台和账号 (#/publish/platforms) and 跟踪
// (#/publish/track); and a line on a matter's own page (through DKX.brief). What the deck answers: GET /api/publish
// (everything the page draws, the newest pieces first within its bound, with how many it left out), ?matter=MID (one
// project's pieces), &before=PIECE (the next lot, older than that piece: 「还有 N 篇更早的」), ?track=1 (跟踪's own
// answer: the posts and their numbers without the versions' texts), ?files=MID (a matter's files a piece may use);
// what it does: POST /api/publish
// { do: piece_add | piece_set | piece_drop | piece_done | piece_open | versions_draft | version_add | version_set |
// version_ready | version_back | version_drop | version_fill | posted | unposted | proposal_confirm | proposal_drop |
// stat_hand | look_now | account_set | secret_set | secret_drop | fill_set }. An act on what the page drew says what it
// drew: a version by `at`, when it last changed (version_set, version_ready, version_back, version_drop, version_fill,
// posted, unposted; with its piece's `link` where it is made final, and with all that is said beside the button where it
// is handed over, `seen`), a proposal by its address, a piece by `at` (piece_set), and the person's own versions the model
// may write over by the `at` of each (`sure`). A redraw is held back while a field has the focus, so what is shown may be
// older than what the deck has, and the deck acts only on what was shown.
//
// Every text here came from a file, a session, a model or a platform's page: it is read as a text only where it is
// one (dkWfTxt), names and titles have what shows nothing made visible (dkSee), and all of it goes through esc. A
// number is drawn only where it is one. A secret's value is typed into a password field and sent; nothing here holds
// it after that, and the deck never sends one back.
//
// Carried in the program and given to the page only while the plugin is on (plug.js loads it after the page's own
// scripts); it adds itself as apps.js does.

'use strict';

// (`j`: the answer as last read; `open`: the pieces pulled open; `cell`: the version open; `forms`: the form of a new
// piece ('') and of each piece that is being changed, by its id, until it is saved or cancelled; `pick`: the
// platforms chosen to be drafted, by piece; `sure`: a draft asked once that would rewrite the person's versions;
// `files`: each matter's files a piece may use, as last read; `lots`: the older lots asked for with 「还有 N 篇更早的」, of the
// project `lotsOf` ('' every one); `t`: 跟踪's own answer; `plat`: the platforms pulled open on 平台和账号; `how`: the
// steps of 「怎么用」 shown above the pieces; `url`, `hand`, `acct`, `fill`: what was typed into a post's address, a
// number by hand, an account and the settings of 「让会话去填」, until the deck has it; `turn`: what is on its way to
// it, one sending at a time for each thing; `n`, `laid`: what it kept of these for this page, laid over a reading begun
// before (pbLay); `keys`: keys pasted and not sent, while the frame is built anew; `stood`: the
// control the keyboard was on when an act of its own had the page drawn anew.
// Of a version, by its id: `drawn`: what the page shows it to say, when it had last changed, and what goes with it (its
// piece's link; `seen`: what a session would be given beside it); `edit`: the fields typed
// into since; `base`: `drawn` as the person began to type; `kept`: what the deck kept of it for this page, until a
// reading has it too; `going`: being made final or handed over; `way`: which the person picked of the two it is shown in,
// as it will look (`look`) or its fields (`edit`))
const PB = { j: null, t: null, lots: [], lotsOf: '', lotsAt: 0, at: 0, busy: false, again: false, run: null, open: {}, cell: '', forms: {}, drawn: {}, edit: {}, base: {}, kept: {}, going: {}, pick: {}, way: {}, sure: null, files: {}, url: {}, hand: {}, acct: {}, fill: null, turn: {}, n: 0, read: 0, laid: [], keys: null, stood: '', plat: {}, how: false, sig: '', redraw: false };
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
// (a version's tags one by one, and as they are put in: with the mark that stands before each where they are words of the
// post; else parted by commas, as a field of them takes them. platforms.rs tags_words)
const pbTagsOf = s => pbT(s).split(/[,，]/).map(t => t.replace(/^[\s#＃]+/, '').replace(/\s+/g, ' ').trim()).filter(Boolean);
const pbTagMark = p => pbT(pbO(pbTake(p, 'tags')).mark);
const pbTagged = (p, s) => pbTagsOf(s).map(t => pbTagMark(p) + t).join(pbTagMark(p) ? ' ' : ', ');
// (a thread's posts as they go out: its tags stand at the end of the first where they are words of it. thread_of there)
const pbThread = (p, text, tags) => { const [first, ...more] = pbPosts(text), words = pbTagMark(p) && pbTagged(p, tags); return first === undefined ? [] : [words ? `${first}\n\n${words}` : first, ...more]; };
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
const PB_FIELD = { title: ['标题', 'Title'], text: ['正文', 'Text'], summary: ['摘要', 'Summary'], link: ['链接', 'Link'], where: ['发到哪里', 'Where'], tags: ['标签', 'Tags'], images: ['图片', 'Pictures'], video: ['视频', 'Video'], files: ['图片和视频', 'Pictures and video'] };
const pbField = f => (Object.prototype.hasOwnProperty.call(PB_FIELD, f) ? tt(...PB_FIELD[f]) : pbLine(f));
// (who wrote a piece or a version: the person, the model, or a session, said to be one whatever name it gave itself, so
// that a session called 我 or 本人 is never read as the person)
const pbWrote = b => { const s = pbT(b); return s === '' ? tt('你写的', 'written by you') : s === '@model' ? tt('模型写的', 'written by the model') : tt(`会话 ${dkSee(s)} 写的`, `written by the session ${dkSee(s)}`); };
const pbPlatforms = () => pbA(PB.j && PB.j.platforms).filter(p => p && typeof p === 'object');
const pbPlat = id => pbPlatforms().find(p => p.id === id) || null;
// (a platform by its name; with its id where another has the same one, as a file made from a shipped one with --from
// has, and by its id alone where its file gives no name)
const pbPOwn = p => dkSee(LANG === 'en' ? pbT(p.name) : (pbT(p.name_zh) || pbT(p.name)));
const pbPName = (p, id) => { const n = p ? pbPOwn(p) : ''; return !n ? dkSee(id) : pbPlatforms().some(o => o.id !== p.id && pbPOwn(o) === n) ? `${n} (${dkSee(id)})` : n; };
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
// (one at a time. Asked for while one is under way, the next is read right after it, and is what is waited for)
function pbLoad(force) {
  if (PB.busy) { if (force) PB.again = true; return PB.run; }
  const busy = pbPieces().some(pc => pbA(pc.versions).some(v => v.drafting || (v.post && v.post.looking))) || pbA(PB.t && PB.t.posts).some(x => x && x.looking);
  if (!force && (document.hidden || Date.now() - PB.at < (pbNear() ? (!pbFresh() ? 500 : busy ? 1500 : 4000) : 30000))) return;
  return PB.run = pbRead(force);
}
async function pbRead(force) {
  PB.busy = true; PB.again = false;
  const n = ++PB.n;
  let j = null;
  try { j = await dkGet(pbQ(pbOf(), ''), 30); } catch {}
  if (j && j.ok) {
    if (pbT(j.of_matter) !== PB.lotsOf) { PB.lots = []; PB.lotsOf = pbT(j.of_matter); }
    PB.j = j;
    PB.laid = PB.laid.filter(([since, lay]) => since > n && (lay(j), true));
    // (the older lots the person asked for, read anew while they are shown: after an act, or when half a minute old)
    if (PB.lots.length && route.name === 'publish' && (route.view || 'content') === 'content' && (force || Date.now() - PB.lotsAt > 30000)) await pbLots(PB.lots.length);
    PB.read = n;
  }
  // (跟踪 has an answer of its own: every post and its numbers, without the versions' texts)
  if (route.name === 'publish' && route.view === 'track') { let t = null; try { t = await dkGet('/api/publish?track=1', 30); } catch {} if (t && t.ok) PB.t = t; }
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
    try { j = await dkGet(pbQ(pbT(PB.j.of_matter), list[list.length - 1].id), 30); } catch {}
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
  PB.busy = true; PB.again = false;
  const ok = await (PB.run = pbLots(PB.lots.length + 1).then(async ok => { PB.busy = false; if (PB.again) await pbLoad(true); return ok; }));
  if (!ok) toast(tt('没能读到更早的稿', 'The older pieces could not be read'), false);
  PB.sig = ''; render();
}
// (a matter's files a piece may use, read anew each time a form asks for them: the list read before is shown meanwhile. One
// that could not be read is said, with a way to ask again, and never shown as "none")
async function pbLoadFiles(mid) {
  if (!mid || pbO(PB.files[mid]).busy) return;
  const f = PB.files[mid] = { list: null, ...PB.files[mid], busy: true, fault: false };
  let j = null;
  try { j = await dkGet('/api/publish?files=' + encodeURIComponent(mid), 30); } catch {}
  f.busy = false;
  if (j && j.ok) f.list = pbA(j.files); else f.fault = true;
  // (asked for by choosing the project, the keyboard is still on that choice: they are drawn all the same)
  const a = document.activeElement;
  if (a && a.name === 'matter' && a.closest && a.closest('#pbForm')) pbLeave(a);
  PB.sig = ''; render();
}
async function pbDo(body) {
  let j = null;
  // (starting a session takes longer than writing a word down. An answer that never comes lets go of what waits for it)
  try { j = await api('publish', body, body.do === 'version_fill' ? 90 : 20); } catch {}
  if (!j) toast(tt('没连上 sturnus 服务', 'The sturnus service did not answer'), false);
  else if (j.msg) toast(j.msg, j.ok);
  else if (!j.ok) toast(tt('没有做成', 'It was not done'), false);
  // (not done, as when what was drawn has changed since: drawn anew, from what the deck has now. What was typed is kept
  // in PB.edit, PB.url, PB.acct and PB.fill, and drawn again)
  if (!j || !j.ok) PB.sig = '';
  pbLoad(true);
  return j;
}
// (what the deck kept of an account or of the settings, for this page: LAY puts it into what was read. The page goes on
// from it at once, and a reading begun before it was kept does not put the old one back)
const pbLay = lay => { PB.laid.push([++PB.n, lay]); if (PB.j) lay(PB.j); PB.sig = ''; };
// (sent from a field of the form F: done with it once the deck has answered, so that the page is drawn anew then, not
// when the field is left. A field gone to, or typed on in, meanwhile is left alone)
function pbSentFrom(f) {
  const a = document.activeElement, had = a && a.value;
  return () => { if (a && a.closest && a.closest('form') === f && document.activeElement === a && a.value === had && pbTyping()) pbLeave(a); };
}
// (the keyboard taken off a control, and put back on it once the page is drawn: pbStand)
const pbLeave = a => { PB.stood = pbMark(a); a.blur(); };
// (what is typed of one thing, KEY, goes one sending at a time, in the order it was asked, so that the last one typed is
// the last one written. SEND runs at its turn, once what went before has its answer: it sends what is typed by then
// (HELD says what that is), and answers whether the deck has it. Asked again while the same is on its way, as when a field
// is left by pressing its button, it goes once)
function pbTurn(key, held, send) {
  const last = PB.turn[key], what = JSON.stringify(held());
  if (last && last.what === what) return last.done;
  const mine = PB.turn[key] = { what }, go = () => { mine.what = JSON.stringify(held()); return send(); };
  const end = ok => { if (PB.turn[key] === mine) delete PB.turn[key]; return ok; };
  return mine.done = (last ? last.done.then(go) : go()).then(end, () => end(null));
}
const pbIs = (a, b) => JSON.stringify(a) === JSON.stringify(b);
// (what was typed is let go of once the deck has it, and only that: what was typed since it was sent stays)
const pbGone = (held, sent) => { for (const k of Object.keys(sent)) if (pbIs(held[k], sent[k])) delete held[k]; return !Object.keys(held).length; };

// ---------- a version the person changes ----------
// What a version says, as the person reads and types it (`files`: the ids of those picked, in their order), and whether it
// takes their words. What they type goes to the deck as the fields they typed in alone, with when the version they had
// in front of them had last changed: the deck refuses where it has changed since. Then what it says now is drawn, and
// only where both changed one field is there something to choose (pbSettle, pbClash).
const pbSays = v => ({ title: pbT(v.title), text: pbT(v.text), summary: pbT(v.summary), where: pbT(v.where), tags: pbA(v.tags).filter(x => typeof x === 'string').join(', '), files: pbA(v.files).filter(x => typeof x === 'string') });
// (what the deck makes of a field's words when it keeps them, as crates/publish/src/lib.rs `kept` and `one_line` and
// routes.rs `tags_kept` do: `r/rust ` typed is `rust` kept. Two that are kept as the same, or of which one is what is kept
// of the other, are no change of one another, and nobody has to choose between them)
const PB_NONE = /[\u00ad\u034f\u061c\u115f\u1160\u17b4\u17b5\u180b-\u180f\u200b-\u200f\u2028-\u202e\u2060-\u206f\u3164\ufe00-\ufe0f\ufeff\uffa0\ufff0-\ufffb\u{e0000}-\u{e007f}\u{e0100}-\u{e01ef}]|\p{Cc}/gu;
const PB_ENDS = new RegExp(`^${PB_WS.source}+|${PB_WS.source}+$`, 'g'), pbTrim = s => s.replace(PB_ENDS, '');
const pbOneLine = s => pbTrim(s.replace(/[\t-\r\x1c-\x1f \u0085\u00a0\u1680\u2000-\u200a\u2028\u2029\u202f\u205f\u3000]+/g, ' ').replace(PB_NONE, ''));
const pbLong = s => pbTrim(s.normalize('NFC').replace(/[^\P{Cc}\n\t]/gu, ''));
const PB_KEPT = { files: x => x, text: pbLong, summary: pbLong, say: pbLong, link: pbTrim, title: pbOneLine, where: s => pbOneLine(s).replace(/^r\//, ''),
  tags: s => s.split(/[,，]/).map(t => pbOneLine(pbTrim(t).replace(/^[#＃]+/, ''))).filter(Boolean).join(', ') };
const pbSame = (f, a, b) => { const x = PB_KEPT[f](a), y = PB_KEPT[f](b); return pbIs(a, b) || pbIs(x, y) || pbIs(x, b) || pbIs(a, y); };
// (the files a version can go out with: its piece's; and those it goes out with though the piece has them no more (`out`), which
// are the version's until they are taken off it)
function pbFilesOf(pc, v) {
  const all = pbA(pc.files).filter(f => f && typeof f === 'object'), was = pbA(pbO(pbO(PB.base[v.id]).pc).files), more = f => { if (f && typeof f === 'object' && !all.some(o => o.id === f.id)) all.push({ ...f, out: true }); };
  pbA(v.files_out).forEach(more);
  for (const id of pbA(pbO(PB.edit[v.id]).files)) more(was.find(f => f.id === id) || { id, there: false });
  return all;
}
// (a box ticked, or not: the file ID goes last, or is taken out. One that is gone from 「页面和文件」 goes out with it: the
// deck keeps none that is not there)
const pbTicked = (picked, files, id, on) => [...picked.filter(x => x !== id && !files.some(f => f.id === x && f.there === false)), ...(on ? [id] : [])];
const pbAsOf = (pc, v) => ({ at: pbN(v.at), pc: { id: pc.id, files: pbFilesOf(pc, v) }, platform: v.platform, ...pbSays(v) });
// (what a session is given beside the version, as it is said beside 「让会话去填」 and sent as that is pressed: the piece's
// link, the platform's page and steps (`rev`), the account, the agent and how it is started, and which picture each file is
// (`files`: a file given again keeps its id). What was typed of these and is not kept yet is kept first)
function pbGoesWith(pc, v, p) {
  const f = { ...pbO(PB.j && PB.j.fill), ...PB.fill }, w = k => pbT(f[k]).trim();
  return { files: Object.fromEntries(pbFilesOf(pc, v).map(f => [f.id, f.there === false ? '' : pbT(f.v)])), link: pbTake(p, 'link') ? pbT(pc.link) : '', platform: pbT(p.rev), account: Object.prototype.hasOwnProperty.call(PB.acct, p.id) ? PB.acct[p.id] : pbT(pbO(p.account).account), agent: w('agent') || 'claude', model: w('model'), effort: w('effort'), mode: w('mode') };
}
const pbTakesWords = v => pbT(v.state) === 'draft' && v.cut !== true;
const pbForget = vid => { delete PB.edit[vid]; delete PB.base[vid]; };
const pbEdit = vid => { if (!PB.edit[vid]) { PB.edit[vid] = {}; PB.base[vid] = pbO(PB.drawn[vid]); PB.way[vid] = 'edit'; } return PB.edit[vid]; };
// (the fields typed into that another changed too since the person began, and not to the same)
const pbClash = v => { const ed = PB.edit[v.id], b = PB.base[v.id], now = pbSays(v); return ed && b && b.at !== pbN(v.at) ? Object.keys(ed).filter(f => !pbSame(f, now[f], b[f]) && !pbSame(f, now[f], ed[f])) : []; };
// (before the versions are drawn: what was typed and is kept by now is no change any more; and where another changed only
// what the person did not, their words go on from the version as it is now, which is what they are about to see. One being
// made final or handed over is left as it was when that was asked; and while a save is on its way, a word put back to
// what the version said is a change to what it is about to say)
function pbSettle() {
  for (const vid of Object.keys(PB.edit)) {
    const [pc, v] = pbVer(vid);
    if (!v || !pbTakesWords(v) || PB.going[vid] || PB.turn['version ' + vid]) continue;
    const ed = PB.edit[vid], now = pbSays(v);
    for (const f of Object.keys(ed)) if (pbSame(f, ed[f], now[f])) delete ed[f];
    if (!Object.keys(ed).length) pbForget(vid);
    else if (!pbClash(v).length) PB.base[vid] = pbAsOf(pc, v);
  }
}
// (what the deck kept of a version for this page, as its answer says: the page goes on from that at once, whether or not
// its next reading comes, and one begun before, whenever it comes, does not put the old words back)
const pbNewer = () => { for (const [vid, { n, k }] of Object.entries(PB.kept)) { const [, v] = pbVer(vid); if (v && pbN(v.at) < k.at) Object.assign(v, k); if (PB.read > n) delete PB.kept[vid]; } };
function pbKept(j) {
  const k = pbO(j && j.version), had = PB.drawn[k.id];
  if (!had) return null;
  PB.kept[k.id] = { n: ++PB.n, k }; pbNewer();
  const now = { ...had, at: k.at, ...pbSays(k) };
  if (!(had.at > k.at)) PB.drawn[k.id] = now;
  return now;
}
// (answers what was sent and when it was kept; null where it was not, or where nothing was left to send)
function pbSave(vid) {
  return pbTurn('version ' + vid, () => PB.edit[vid], async () => {
    if (!PB.edit[vid]) return null;
    const sent = { ...PB.edit[vid] }, from = pbO(PB.base[vid] || PB.drawn[vid]);
    const j = await pbDo({ do: 'version_set', id: vid, ...sent, at: from.at });
    if (!j || !j.ok) return null;
    const now = pbKept(j);
    if (PB.edit[vid]) { if (pbGone(PB.edit[vid], sent)) pbForget(vid); else PB.base[vid] = now; }
    return { sent, at: pbN(j.at) };
  });
}
// (WHAT is done with a version, made final, handed over, taken back, …: one thing at a time, with what was drawn and what was
// typed into it as it was asked, whatever is drawn anew meanwhile. Its fields and buttons wait, and are drawn so at once: the
// keyboard is taken off the field a press left it in, as a phone's browser may)
async function pbGo(vid, what, act) {
  if (PB.going[vid]) return;
  if (pbTyping()) pbLeave(document.activeElement);
  const shown = { ...pbO(PB.drawn[vid]) }, typed = { ...PB.edit[vid] };
  PB.going[vid] = what; render();
  try { await act(shown, typed); } finally { delete PB.going[vid]; PB.sig = ''; render(); }
}

// ---------- the pieces of a version ----------
function pbTakesLine(p) {
  const t = pbO(p && p.takes), out = [], n = v => pbN(v) || 0;
  const most = (f, zh, en) => { const x = pbTake(p, f); if (x) out.push(`${tt(zh, en)}${n(x.most) ? ` ≤ ${n(x.most)}` : ''}${x.needed ? tt('（必填）', ' (needed)') : ''}`); };
  most('title', '标题', 'title');
  const text = pbTake(p, 'text');
  // (a file that gives no most sets none: no "≤ 0")
  if (text && n(text.posts) > 1) out.push(tt(`一串最多 ${n(text.posts)} 条`, `a thread of up to ${n(text.posts)} posts`) + (n(text.most) ? tt(`，每条 ≤ ${n(text.most)}`, `, each ≤ ${n(text.most)}`) : ''));
  else most('text', '正文', 'text');
  most('summary', '摘要', 'summary');
  if (pbTake(p, 'link')) out.push(tt('链接', 'a link') + (pbTake(p, 'link').needed ? tt('（必填）', ' (needed)') : ''));
  const w = pbTake(p, 'where');
  if (w) out.push(`${tt('发到', 'goes to')} ${esc(dkSee(LANG === 'en' ? pbT(w.what) : (pbT(w.what_zh) || pbT(w.what)))) || tt('某处', 'a place')}${w.needed ? tt('（必填）', ' (needed)') : ''}`);
  const tg = pbTake(p, 'tags');
  if (tg) out.push((n(tg.most) ? tt(`标签最多 ${n(tg.most)} 个`, `up to ${n(tg.most)} tags`) : tt('标签', 'tags')) + (n(tg.total) ? tt(`，合计 ≤ ${n(tg.total)} 字`, `, ≤ ${n(tg.total)} characters in all`) : ''));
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
  const mark = v.drafting ? `<i class="dk-ping" aria-hidden="true"></i>` : v.proposed ? `<i class="pb-flag" title="${esc(tt('会话说它已经发了，等你确认', 'A session says it was posted: yours to confirm'))}"></i>` : PB.edit[v.id] ? `<i class="pb-flag" title="${esc(tt('有没保存的改动', 'Changes not saved'))}"></i>` : '';
  return `<button type="button" class="pb-cell st-${esc(pbT(v.state) || 'draft')}${open ? ' on' : ''}" data-pb-cell="${esc(v.id)}" aria-expanded="${open}">${mark}<b>${esc(pbPName(p, v.platform))}</b><span class="st">${v.drafting ? tt('在起草', 'drafting') : esc(pbSt(v.state))}</span>${v.state === 'posted' ? `<span class="ns">${pbNums(post)}</span>` : ''}</button>`;
}
// (a field's count against its limit, counted as its platform counts: [the words, whether it is over]; of a thread,
// its longest post)
function pbCnt(p, f, val, tags) {
  const take = pbTake(p, f);
  const most = pbN(take && take.most) || 0, posts = pbN(take && take.posts) || 0;
  if (!most) return ['', false];
  const how = take.count === 'x' ? tt('（按 X 的算法）', ' (as X counts)') : '';
  if (posts > 1) {
    const n = Math.max(0, ...pbThread(p, val, tags).map(x => pbCountAs(take, x)));
    return [tt(`每条 ≤ ${most}${how}，用只有 --- 的一行分开 · 最长一条 ${n}`, `each post ≤ ${most}${how}, parted by a line of --- · the longest ${n}`), n > most];
  }
  const n = pbCountAs(take, val);
  return [`${n} / ${most}${how}`, n > most];
}
// (a field of a version as its platform takes it: what was typed or what is kept, its count against its limit)
function pbFieldHtml(v, p, f, edit) {
  const t = pbTake(p, f);
  if (!t) return '';
  const says = { ...pbSays(v), ...edit }, val = says[f];
  const [cnt, over] = f === 'tags' ? ['', false] : pbCnt(p, f, val, says.tags);
  const lock = !!PB.going[v.id];
  const about = esc(LANG === 'en' ? pbT(t.about) : (pbT(t.about_zh) || pbT(t.about)));
  const count = cnt ? `<span class="pb-cnt${over ? ' over' : ''}" data-pb-cnt="${esc(f)}">${esc(cnt)}</span>` : '';
  const big = f === 'text' || f === 'summary';
  const wide = big || f === 'title' || f === 'link';  // (a title and a link are read whole: a row of their own)
  const input = big ? `<textarea class="pb-in" data-pb-f="${esc(f)}" rows="${f === 'text' ? 8 : 2}"${lock ? ' readonly' : ''} spellcheck="false">${esc(val)}</textarea>`
    : `<input class="pb-in" data-pb-f="${esc(f)}" value="${esc(val)}"${lock ? ' readonly' : ''} autocomplete="off" spellcheck="false">`;
  return `<label class="pb-f${wide ? ' wide' : ''}"><span>${pbField(f)}${t.needed ? '<i aria-hidden="true">*</i>' : ''}${count}</span>${input}${about ? `<small>${about}</small>` : ''}</label>`;
}
// (the link it goes out with is its piece's: shown here, and changed there)
function pbLinkHtml(pc, p) {
  const t = pbTake(p, 'link');
  if (!t) return '';
  const about = LANG === 'en' ? pbT(t.about) : (pbT(t.about_zh) || pbT(t.about));
  return `<label class="pb-f wide"><span>${pbField('link')}${t.needed ? '<i aria-hidden="true">*</i>' : ''}</span><input class="pb-in" data-pb-f="link" value="${esc(pbT(pc.link))}" readonly placeholder="${esc(tt('这篇稿没有填链接', 'The piece has no link'))}" autocomplete="off" spellcheck="false"><small>${about ? `${esc(about)} ` : ''}${tt('这篇稿的几个版本共用它，在「改这篇稿」里改。', 'Every version of the piece shares it: change it with “Change the piece”.')}</small></label>`;
}
// (what keeps it from being final: over a limit, missing, otherwise wrong)
// (it is said of what is kept: with something typed and not saved, UNSAVED, the line says so)
function pbCheckHtml(v, unsaved) {
  const c = pbO(v.check), over = pbA(c.over).filter(o => o && typeof o === 'object'), miss = pbA(c.missing).filter(m => typeof m === 'string'), wrong = pbA(c.wrong).filter(w => typeof w === 'string');
  if (!over.length && !miss.length && !wrong.length) return '';
  const words = [...over.map(o => o.field === 'post' ? tt(`第 ${pbN(o.post) || 0} 条 ${pbN(o.n) || 0}/${pbN(o.most) || 0}`, `post ${pbN(o.post) || 0}: ${pbN(o.n) || 0}/${pbN(o.most) || 0}`) : `${pbField(pbT(o.field).replace(/^(tag|tags_total)$/, 'tags').replace(/^posts$/, 'text'))} ${pbN(o.n) || 0}/${pbN(o.most) || 0}`),
    ...miss.map(m => tt(`缺${m.split('|').map(pbField).join('或')}`, `${m.split('|').map(pbField).join(' or ')} needed`)),
    ...wrong.map(w => w.startsWith('apart:') ? tt(`${w.slice(6).split('|').map(pbField).join('和')}不能一起`, `${w.slice(6).split('|').map(pbField).join(' and ')} not together`) : w.startsWith('where') ? tt('发到哪里的写法不对', 'where it goes is not of the right shape') : tt('有不能发的文件', 'a file of a kind it does not take'))];
  return `<p class="pb-check">${unsaved ? tt('照已经保存的内容，定稿前要改：', 'As it was last saved, to mend before it is final: ') : tt('定稿前要改：', 'To mend before it is final: ')}${words.join(tt('；', '; '))}</p>`;
}
// (FILES of the matter MID, each with a box (ATTR), a picture shown small, those in PICKED ticked and, where there are two or
// more, numbered as they go out: in the order they were picked in. KEY: whose boxes these are)
function pbTicks(mid, key, files, picked, attr, lock) {
  const many = picked.length > 1;
  return files.map(f => {
    const i = picked.indexOf(f.id), gone = f.there === false;
    return `<label class="pb-file${i < 0 ? '' : ' on'}"><input type="checkbox" ${attr}="${esc(f.id)}"${i < 0 ? '' : ' checked'}${lock || (gone && i < 0) ? ' disabled' : ''}>${many && i >= 0 ? `<b class="i">${i + 1}</b>` : ''}${!gone && pbT(f.kind) === 'image' ? pbImg(mid, f, `t ${key}`) : ''}<span>${gone ? tt('（不在了）', '(gone)') : pbLine(f.name)}</span><small>${f.out ? tt('这篇稿里已经拿掉了', 'taken off the piece') : esc(pbKind(f))}</small></label>`;
  }).join('') + (many ? `<small class="ord">${tt('数字是发出去的先后：后勾的排在后面', 'The numbers are the order they go out in: the one ticked last goes last')}</small>` : '');
}
// (the files of the version, each picked or not; and where the piece has none, how it comes to have some)
function pbFilesHtml(pc, v, p) {
  const files = pbFilesOf(pc, v), shows = pbTake(p, 'images') && pbN(pbTake(p, 'images').most) > 0 || pbTake(p, 'video');
  if (!files.length && !shows) return '';
  return `<div class="pb-files"><span class="h">${tt('图片和视频', 'Pictures and video')}</span>${files.length ? pbTicks(pc.matter, v.id, files, pbO(PB.edit[v.id]).files || pbSays(v).files, 'data-pb-file', !!PB.going[v.id]) : `<span class="none">${tt('这篇稿还没有图片和视频：点下面的「改这篇稿」，从项目的「页面和文件」里选', 'The piece has no pictures or video yet: press “Change the piece” below, and choose from the project’s pages and files')}</span>`}</div>`;
}
// (what a field holds, in words: the files picked by their names, in their order)
const pbWords = (pc, f, x) => { const s = f === 'files' ? pbA(x).map(id => { const o = pbA(pc.files).find(o => o && o.id === id); return o ? dkSee(o.name) : tt('（不在了）', '(gone)'); }).join(tt('、', ', ')) : pbT(x); return s ? esc(s) : f === 'files' ? tt('（没有选）', '(none picked)') : tt('（空的）', '(empty)'); };
// (one field changed by another too while the person was changing it: neither is lost. What they typed stays in the
// field, what is kept now stands under it, and they say which it is to be; until then the deck refuses to save over it)
function pbClashHtml(pc, v) {
  const on = pbClash(v), now = pbSays(v), at = { files: pbFilesOf(pc, v) };
  if (!on.length) return '';
  const b = (attr, cls, zh, en) => `<button type="button" class="dk-btn${cls}" ${attr} data-pb-v="${esc(v.id)}"${PB.going[v.id] ? ' disabled' : ''}>${tt(zh, en)}</button>`;
  return `<div class="pb-clash" role="status"><p>${esc(tt(`你改的时候，这一版也被改过（${pbWrote(v.by)}）。上面是你改的，现在存着的是：`, `While you were changing this version it was changed too (${pbWrote(v.by)}). Above is yours; kept now is:`))}</p>
    ${on.map(f => `<p class="was"><b>${pbField(f)}</b>${pbWords(at, f, now[f])}${f === 'files' ? tt('；你选的：', '; yours: ') + pbWords(at, f, PB.edit[v.id][f]) : ''}</p>`).join('')}
    <div class="pb-acts">${b('data-pb-mine', ' key', '用我改的', 'Go on with mine')}${b(`data-pb-theirs="${on.join(' ')}"`, '', '用存着的', 'Take the kept one')}</div></div>`;
}
// (typed into a version that takes no words now, made final, handed over or dropped from another window meanwhile: they
// are shown, to be copied, until the person lets go of them)
function pbUnsavedHtml(vid, why) {
  const ed = PB.edit[vid], pc = pbO(pbO(PB.base[vid]).pc);
  return `<div class="pb-clash" role="status"><p>${esc(why)}</p>
    ${Object.keys(ed).map(f => `<p class="was"><b>${pbField(f)}</b>${pbWords(pc, f, ed[f])}${f === 'files' ? '' : `<button type="button" class="dk-btn pb-copy" data-pb-copy="${esc(f)}" data-pb-typed data-pb-v="${esc(vid)}">${tt('复制', 'Copy')}</button>`}</p>`).join('')}
    <div class="pb-acts"><button type="button" class="dk-btn" data-pb-forget data-pb-v="${esc(vid)}"${PB.going[vid] ? ' disabled' : ''}>${tt('不要了', 'Let go of them')}</button></div></div>`;
}
// (of the versions of the piece PC that are there no more)
const pbLostHtml = pc => Object.keys(PB.edit).filter(vid => pbO(pbO(PB.base[vid]).pc).id === pc.id && !pbVer(vid)[1]).map(vid => {
  const id = PB.base[vid].platform, name = pbPName(pbPlat(id), id);
  return pbUnsavedHtml(vid, tt(`「${name}」那一版不在了，你还有没保存的改动：`, `The version for ${name} is gone; changes of yours were not saved:`));
}).join('');
// ---------- a version as it will look ----------
// A version is shown as its post will be, with its pictures, its video and its text laid out; its fields are a press away
// (「修改」), for as long as it takes words. How a platform's posts look is read from its file, not known by its name: a text
// that is a thread is a card for each post; one that is Markdown is an article, with each picture at the line that names it;
// any other is its pictures, then its words. What is typed and not saved yet is shown too: it is what the person looks at.
// What a platform does not take does not go out there, and is said under the post, not shown in it.
const pbWay = v => (!pbTakesWords(v) ? 'look' : PB.way[v.id] || (PB.edit[v.id] || !(pbT(v.title) || pbT(v.text)) ? 'edit' : 'look'));
const pbKind = f => { const k = pbT(f.kind); return k === 'image' ? tt('图片', 'picture') : k === 'video' ? tt('视频', 'video') : k ? tt('别的文件', 'another file') : ''; };
// (a file by its name, with the ending of what it is: by that the page knows how to show it, whatever it was called; and a
// path of that ending, for what a name can hold is not always a path)
const pbNamed = f => { const n = dkSee(f.name), film = pbT(f.kind) === 'video'; return (film ? /\.(mp4|mov|m4v|webm)$/i : /\.(png|jpe?g|gif|webp)$/i).test(n) ? n : `${n}${film ? '.mp4' : '.png'}`; };
const pbPath = f => './file.' + pbNamed(f).split('.').pop().toLowerCase();
// (where show.js reads it: files.js, SHOW.from.file)
const pbFrom = (mid, f) => ['file', mid, f.id, f.v].map(x => encodeURIComponent(pbT(x))).join(':');
const pbSrc = (mid, f) => flFileUrl(pbT(mid), pbT(f.id), pbT(f.v));
// (to be downloaded: the very version that is shown, or none)
const pbGet = (mid, f) => pbSrc(mid, f) + (pbT(f.v) ? `&is=${encodeURIComponent(f.v)}` : '');
// (KEY and the file say which picture of the page this is, and which version of the file: one that is still there as the page
// is drawn anew stays the one it was, pbHold)
const pbMedia = (key, f) => esc(`${key} ${pbT(f.id)} ${pbT(f.v)}`);
const pbImg = (mid, f, key) => `<img data-pb-media="${pbMedia(key, f)}" src="${esc(pbSrc(mid, f))}" alt="${esc(pbNamed(f))}" loading="lazy" decoding="async">`;
// (a picture, pressed to be seen large, cut to SHAPE where it is shown at one; a film with its controls, read as it comes
// near what is in sight. One that is there no more keeps its place, and says so)
function pbShot(mid, f, key, shape) {
  const name = pbNamed(f), cut = shape ? ` style="aspect-ratio:${shape}"` : '';
  if (f.there === false) return `<p class="pb-lack pb-gone"${cut}>${tt('不在了', 'gone')}</p>`;
  if (pbT(f.kind) === 'video') return `<x-show class="pb-film" kind="media" data-pb-media="${pbMedia(key, f)}" data-from="${esc(pbFrom(mid, f))}" data-src="${pbPath(f)}">${esc(name)}</x-show>`;
  return `<button type="button" class="pb-shot"${cut} data-pb-shot="${esc(pbFrom(mid, f))}" data-pb-path="${pbPath(f)}" data-pb-name="${esc(name)}" title="${esc(name)}">${pbImg(mid, f, key)}</button>`;
}
// (what stays on the page as it is drawn anew is not read again, and a film goes on where it was; what it is called is as it
// is now)
const pbHeld = body => new Map([...body.querySelectorAll('[data-pb-media]')].map(x => [x.dataset.pbMedia, [x, [...x.querySelectorAll('video')].filter(f => !f.paused)]]));
function pbHold(body, held) {
  if (!held.size) return;
  for (const x of [...body.querySelectorAll('[data-pb-media]')]) {
    const was = held.get(x.dataset.pbMedia), alt = x.getAttribute('alt');
    if (!was) continue;
    held.delete(x.dataset.pbMedia);
    if (alt !== null) was[0].setAttribute('alt', alt);
    x.replaceWith(was[0]);
    for (const f of was[1]) f.play().catch(() => {});
  }
}
// (pictures side by side, COLS at most, each with its number under it: NTH of it, or as they stand where there are several)
const pbShots = (mid, list, key, cols, nth) => (list.length ? `<div class="pb-shots" style="--n:${Math.min(cols, list.length)}">${list.map((f, i) => `<figure>${pbShot(mid, f, key)}${nth || list.length > 1 ? `<figcaption>${nth ? nth(f) : i + 1}</figcaption>` : ''}</figure>`).join('')}</div>` : '');
// (words as they are written, each whole address in them a link: what ends the sentence is no part of it, md.js)
const pbSaid = s => pbT(s).split(/(https?:\/\/[!#-&(-;=?-_a-~]+)/i).map((x, i, all) => {
  const own = i % 2 ? mdAddress(x, all[i - 1].slice(-200), all[i + 1].slice(0, 9)) : '', u = pbHref(own);
  return u ? `<a href="${u}" target="_blank" rel="noopener noreferrer">${u}</a>${esc(x.slice(own.length))}` : esc(x);
}).join('');
// (Markdown as the page writes it, md.js, with nothing in it that draws or fetches by itself: what gets a place of its own
// there, code, a formula, a picture somewhere else, stands here as it was written)
const pbMd = s => md(s).replace(/<\/?x-show\b[^>]*>/g, '');
// (a line of an article that says where a picture goes, `（图 2：…）` or `(Picture 2: …)`: the second of the version's)
const PB_MARK = /^\s*[(（]\s*(?:图|picture)\s*(\d{1,2})\s*(?:[:：](.*))?[)）]\s*$/i;
// (an article's text with what PUT gives for each such line, in its place; a line within a block of code is code, by md.js's
// own reading of where one begins and ends)
function pbArticle(text, put) {
  const marks = [], all = pbT(text).replace(/[\ue210\ue211]/g, '').split(/[\n\u2028\u2029]/), coded = mdCoded(all);
  const lines = all.flatMap((l, i) => {
    const m = !coded(i) && l.length < 300 && PB_MARK.exec(l);
    return m ? ['', `\ue210${marks.push([+m[1], l.trim()]) - 1}\ue211`, ''] : [l];
  });
  return pbMd(lines.join('\n')).replace(/<p>\ue210(\d+)\ue211<\/p>|\ue210(\d+)\ue211/g, (all, a, b) => put(...marks[a ?? b]));
}
// (an article as it is copied into an editor that takes its headings, lists and bold words; how large a heading is goes with
// it, for an editor of such things keeps no style but what stands on the thing itself. Where a picture goes stays as the line
// that says so: the picture itself is put there by hand)
const pbRich = text => pbArticle(text, (n, line) => `<p>${esc(line)}</p>`)
  .replace(/<h6 class="h([1-6])">([\s\S]*?)<\/h6>/g, (all, n, words) => `<h${n} style="margin:1.4em 0 .6em;font-size:${n < 2 ? 22 : n < 3 ? 19 : 17}px;font-weight:bold">${words}</h${n}>`)
  .replace(/<blockquote(?=[ >])/g, '<blockquote style="margin:1em 0;padding-left:12px;border-left:3px solid #ccc;color:#666"')
  .replace(/<p>/g, '<p style="margin:0 0 1em">');
function pbLookHtml(pc, v, p) {
  const mid = pc.matter, says = { ...pbSays(v), ...(pbTakesWords(v) ? PB.edit[v.id] : null) }, final = ['ready', 'filling', 'posted'].includes(pbT(v.state)), key = `v ${v.id}`;
  const text = pbTake(p, 'text'), thread = !!text && pbN(text.posts) > 1, article = !!text && !thread && pbT(text.format) === 'markdown', takes = f => !p || p.usable !== true || !!pbTake(p, f);
  const unsaid = ['title', 'text', 'summary', 'where', 'tags'].filter(f => says[f] && !takes(f)), left = unsaid.map(f => `${pbField(f)}${tt('「', ' “')}${pbLine([...says[f]].slice(0, 60).join(''))}${[...says[f]].length > 60 ? '…' : ''}${tt('」', '”')}`).join(tt('、', ', '));
  for (const f of unsaid) says[f] = '';
  const all = pbFilesOf(pc, v), picked = says.files.map(id => all.find(f => f.id === id) || { id, there: false }), here = picked.filter(f => f.there !== false);
  // (one that is gone keeps its place among the pictures: the others keep their numbers, by which a text may name them)
  // (where there has to be a video and none is here, the first that is gone was it: no picture's place)
  const films = here.filter(f => pbT(f.kind) === 'video'), lost = !films.length && pbO(pbTake(p, 'video')).needed ? picked.find(f => f.there === false) : null, pics = picked.filter(f => f !== lost && (f.there === false || pbT(f.kind) === 'image')), tags = pbTagsOf(says.tags), mark = pbTagMark(p);
  const copy = (f, words, n) => (final ? `<button type="button" class="dk-btn pb-copy" data-pb-copy="${f}"${n == null ? '' : ` data-pb-n="${n}"`} data-pb-v="${esc(v.id)}">${words}</button>` : '');
  const lack = (zh, en) => `<p class="pb-lack">${esc(tt(zh, en))}</p>`, needs = f => !final && !!pbTake(p, f);
  const title = says.title ? `<h3>${pbLine(says.title)}</h3>` : needs('title') ? lack('还没有标题', 'No title yet') : '';
  const none = needs('text') ? lack('还没有正文', 'No text yet') : '';
  // (said only where there has to be one: elsewhere a post without is whole)
  const eitherOf = k => pbA(pbO(p && p.takes).either).some(g => pbA(g).includes(k) && !pbA(g).includes('text')), must = (k, n) => needs(k) && (n || eitherOf(k));
  const shows = films.length || pics.length ? '' : must('images', pbN(pbO(pbTake(p, 'images')).least) > 0) ? lack('还没有选图片：在「修改」里选', 'No pictures chosen yet: choose them under “Edit”') : must('video', pbO(pbTake(p, 'video')).needed) ? lack('还没有选视频：在「修改」里选', 'No video chosen yet: choose it under “Edit”') : '';
  const film = films.map((f, i) => pbShot(mid, f, `${key} f${i}`)).join(''), tagged = !tags.length ? '' : `<p class="pb-tags">${mark ? tags.map(t => `<span>${esc(mark)}${pbLine(t)}</span>`).join(' ') : `<span>${tt('标签：', 'Tags: ')}${pbLine(tags.join(', '))}</span>`}</p>`;
  const bar = [says.title && takes('title') ? copy('title', tt('复制标题', 'Copy the title')) : '', says.text && !thread ? copy('text', tt('复制正文', 'Copy the text')) : '', says.summary && takes('summary') ? copy('summary', tt('复制摘要', 'Copy the summary')) : '', tags.length && !(thread && mark) ? copy('tags', tt('复制标签', 'Copy the tags')) : ''].join('');
  let post = '';
  if (thread) {
    const posts = pbThread(p, says.text, says.tags), most = pbN(text.most) || 0;
    post = `<ol class="pb-thread">${posts.map((t, i) => { const n = pbCountAs(text, t); return `<li class="pb-paper"><div class="tx">${pbSaid(t)}</div>${i ? '' : film + pbShots(mid, pics, key, 2) + shows}<footer>${posts.length > 1 ? `<span>${i + 1} / ${posts.length}</span>` : ''}${most ? `<span class="${n > most ? 'over' : ''}">${n} / ${most}</span>` : ''}${copy('text', tt('复制这一条', 'Copy this post'), i)}</footer></li>`; }).join('') || `<li class="pb-paper">${none}${film}${pbShots(mid, pics, key, 2)}${shows}</li>`}</ol>${title}${posts.length && mark ? '' : tagged}`;
  } else {
    // (a cover stands apart from the others, at the shape it is shown in where the post is listed)
    const shape = pbN(pbO(pbTake(p, 'images')).cover) || 0, cover = shape ? pics[0] : null, rest = cover ? pics.slice(1) : pics, placed = new Map();
    if (article) {
      // (each picture where a line names it, by its number among all the version's)
      const body = says.text ? pbArticle(says.text, (n, line) => { const f = pics[n - 1]; if (!f) return lack(`${line} 这里还没有第 ${n} 张图`, `${line} There is no picture ${n} yet`); placed.set(n, (placed.get(n) || 0) + 1); return `<figure>${pbShot(mid, f, `${key} p${n} ${placed.get(n)}`)}</figure>`; }) : none;
      const loose = rest.filter((f, i) => !placed.has(i + (cover ? 2 : 1)));
      const left = loose.length ? `<div class="pb-loose">${cover || says.text ? lack('正文里没写放在哪里的图，会话去填时不会放进去。在它该在的地方单独写一行（图 3：说明），它就在那里：', 'Pictures the text gives no place: a session that fills the page leaves them out. Write a line of its own where one goes, (Picture 3: what it shows), and it stands there:') : ''}${pbShots(mid, loose, `${key} l`, 3, f => pics.indexOf(f) + 1)}</div>` : '';
      post = `<article class="pb-paper pb-art">${title}${film}${body}${left}${shape ? '' : shows}${tagged}</article>`;
    } else post = `<div class="pb-paper pb-note1${film || rest.length || shows ? ' two' : ''}">${film || rest.length || shows ? `<div class="pics">${film}${pbShots(mid, rest, key, 3)}${shows}</div>` : ''}<div class="wd">${title}${says.text ? `<div class="tx">${pbSaid(says.text)}</div>` : pbO(text).needed ? none : ''}${tagged}</div></div>`;
    if (cover || (takes('summary') && (p || says.summary))) post = `<div class="pb-withcard">${post}<aside><small>${tt('在列表里、转发时是这样', 'In a list, and when it is shared')}</small><div class="pb-paper pb-card">${cover ? pbShot(mid, cover, `${key} c`, shape) : shows}<div class="wd"><b>${pbLine(says.title)}</b>${takes('summary') ? (says.summary ? `<span class="sm">${says.summary.split('\n').map(pbLine).join('\n')}</span>` : needs('summary') ? lack('还没有摘要', 'No summary yet') : '') : ''}</div></div></aside></div>`;
  }
  const about = [says.where && takes('where') ? [pbField('where'), pbLine(says.where), copy('where', tt('复制', 'Copy'))] : null, pbTake(p, 'link') && pbT(pc.link) ? [tt('这篇稿的链接', 'The piece’s link'), pbHref(pc.link) ? `<a href="${pbHref(pc.link)}" target="_blank" rel="noopener noreferrer">${pbLine(pc.link)}</a>` : pbLine(pc.link), copy('link', tt('复制链接', 'Copy the link'))] : null,
    final && here.length ? [tt('下载', 'Download'), here.map(f => `<a class="dl" href="${esc(pbGet(mid, f))}" data-pb-dl="${esc(pbT(f.id))} ${esc(pbT(f.v))}" download>${picked.length > 1 ? `${picked.indexOf(f) + 1}. ` : ''}${pbLine(f.name)}</a>`).join(' '), ''] : null].filter(Boolean);
  const gone = picked.length - here.length, other = picked.length - films.length - pics.length - (lost ? 1 : 0);
  return `<div class="pb-look">${post}${bar ? `<div class="pb-acts">${bar}</div>` : ''}${about.length ? `<dl class="pb-about">${about.map(([k, x, b]) => `<dt>${k}</dt><dd>${x}${b}</dd>`).join('')}</dl>` : ''}
    ${left ? `<p class="pb-lack">${tt(`这个平台不收，不会发出去：${left}`, `Not taken by this platform, and not going out: ${left}`)}</p>` : ''}${gone ? lack(`选好的文件里有 ${gone} 个已经不在「页面和文件」里了`, `${gone} of the files chosen ${gone === 1 ? 'is' : 'are'} no longer among the project’s pages and files`) : ''}${other ? lack(`选好的文件里有 ${other} 个不是图片也不是视频`, `${other} of the files chosen ${other === 1 ? 'is' : 'are'} neither a picture nor a video`) : ''}</div>`;
}
function pbVersionHtml(pc, v) {
  const p = pbPlat(v.platform), post = pbO(v.post), st = pbT(v.state), edit = pbTakesWords(v) ? PB.edit[v.id] : null, going = PB.going[v.id], seen = p ? pbGoesWith(pc, v, p) : null, way = pbWay(v);
  PB.drawn[v.id] = { ...pbAsOf(pc, v), link: seen ? seen.link : '', seen, posts: pbThread(p, pbSays(v).text, pbSays(v).tags), tagged: pbTagged(p, pbSays(v).tags), rich: pbT(pbO(pbTake(p, 'text')).format) === 'markdown' };
  const prop = pbO(v.proposed), voice = pbT(p && p.voice);
  const shown = way === 'look' ? (v.cut === true ? '' : pbLookHtml(pc, v, p)) : `${voice ? `<details class="pb-voice"><summary>${tt('在这里怎么写', 'How to write there')}</summary><p>${esc(voice)}</p></details>` : ''}
    <div class="pb-fields">${['title', 'text', 'summary', 'link', 'where', 'tags'].map(f => (f === 'link' ? pbLinkHtml(pc, p) : pbFieldHtml(v, p, f, edit))).join('')}</div>${pbFilesHtml(pc, v, p)}`;
  const ways = pbTakesWords(v) ? `<span class="pb-way" role="group" aria-label="${esc(tt('怎么看这一版', 'How this version is shown'))}">${[['look', tt('预览', 'Preview')], ['edit', tt('修改', 'Edit')]].map(([k, l]) => `<button type="button" class="${k === way ? 'on' : ''}" aria-pressed="${k === way}" data-pb-way="${k}" data-pb-v="${esc(v.id)}">${l}</button>`).join('')}</span>` : '';
  const b = (attr, cls, zh, en, title) => `<button type="button" class="dk-btn${cls}" ${attr} data-pb-v="${esc(v.id)}"${going ? ' disabled' : ''}${title ? ` title="${esc(title)}"` : ''}>${tt(zh, en)}</button>`;
  const sound = p && p.usable === true && pbHref(p.compose);  // (a file with a fault sends nobody anywhere)
  let acts = '';
  if (pbTakesWords(v)) acts = (way === 'edit' || edit ? b('data-pb-save', '', '保存', 'Save') : '') + b('data-pb-ready', v.can_ready ? ' key' : '', '定稿', 'Make it final', v.can_ready ? '' : tt('还有没改好的，见上面', 'Something is still to mend: see above')) + b('data-pb-drop', ' danger', '放弃这个版本', 'Drop this version');
  else if (st === 'ready') acts = (!sound ? '' : `<a class="dk-btn" href="${pbHref(p.compose)}" target="_blank" rel="noopener noreferrer">${tt('打开发布页', 'Open the compose page')}</a>` + (going === 'fill' ? b('data-pb-fill', '', '正在开会话……', 'Starting a session…') : b('data-pb-fill', '', '让会话去填', 'Have a session fill it', tt('开一条会话，在你登录着的浏览器里把内容填好，停在最后一个按钮前', 'A session fills the compose page in your signed-in browser and stops before the last button')))) + b('data-pb-back', '', '改回草稿', 'Back to draft');
  else if (st === 'filling') acts = (v.filler ? `<a class="dk-btn" href="${esc(dkK(pbT(v.filler)))}">${tt('看那条会话', 'Open the session')}</a>` : '') + b('data-pb-back', '', '拿回来', 'Take it back');
  else if (st === 'posted') acts = (p && pbT(p.track) !== 'none' ? b('data-pb-look', '', '现在看', 'Look now') : '') + b('data-pb-unpost', ' danger', '其实没发出去', 'It was not posted');
  const sent = st === 'ready' || st === 'filling' ? `<form class="pb-url" data-pb-urlform="${esc(v.id)}"><input class="pb-in" name="url" value="${esc(PB.url[v.id] || '')}" placeholder="${esc(tt('发出去之后，把帖子的地址贴在这里', 'Once it is out, paste the post’s address here'))}" autocomplete="off" spellcheck="false"><button type="submit" class="dk-btn key"${going ? ' disabled' : ''}>${tt('已发，贴上链接', 'Posted: keep the link')}</button></form>` : '';
  const propHtml = prop.url ? `<p class="pb-prop">${esc(tt(`会话 ${dkSee(pbT(prop.by))} 说它已经发了，在：`, `The session ${dkSee(pbT(prop.by))} says it is out, at: `))}${pbHref(prop.url) ? `<a href="${pbHref(prop.url)}" target="_blank" rel="noopener noreferrer">${pbLine(prop.url)}</a>` : pbLine(prop.url)} ${b(`data-pb-confirm="${esc(pbT(prop.url))}"`, ' key', '对，确认', 'Yes, confirm')}${b(`data-pb-unprop="${esc(pbT(prop.url))}"`, '', '不对', 'No')}</p>` : '';
  const fillWhat = st === 'ready' && sound ? pbFillWhatHtml(p, seen) : '';
  const postHtml = st === 'posted' ? `<div class="pb-post">${pbHref(post.url) ? `<a href="${pbHref(post.url)}" target="_blank" rel="noopener noreferrer">${pbLine(post.url)}</a>` : ''}<span class="w">${pbWhen(post.at)}</span><span class="ns">${pbNums(post)}</span>${pbCurve(post.curve)}${pbT(post.fault) ? `<p class="pb-fault">${tt('上次没读到：', 'Last reading failed: ')}${esc(pbT(post.fault))}</p>` : ''}
    <form class="pb-hand" data-pb-handform="${esc(v.id)}"><input class="pb-in" name="name" value="${esc(PB.hand[v.id + ':n'] || 'views')}" list="pbNames" aria-label="${esc(tt('哪个数', 'Which number'))}"><input class="pb-in" name="value" value="${esc(PB.hand[v.id + ':v'] || '')}" inputmode="decimal" placeholder="${esc(tt('今天的数', 'today’s number'))}" aria-label="${esc(tt('数', 'Number'))}"><button type="submit" class="dk-btn">${tt('记下', 'Write it down')}</button></form></div>` : '';
  return `<section class="pb-ver" data-pb-ver="${esc(v.id)}"><header><b>${esc(pbPName(p, v.platform))}</b><span class="st">${esc(pbSt(st))}</span><span class="by">${esc(pbWrote(v.by))} · ${pbWhen(v.at)}</span>${ways}${p && way === 'edit' ? `<span class="tk">${pbTakesLine(p)}</span>` : ''}${p && p.usable === true ? '' : `<span class="pb-fault">${tt('这个平台的文件现在用不了', 'This platform’s file cannot be used now')}</span>`}</header>
    ${pbT(v.note) ? `<p class="pb-note">${esc(pbT(v.note))}</p>` : ''}${v.drafting ? `<p class="pb-note">${tt('模型在写这个版本……', 'The model is writing this version…')}</p>` : ''}${v.cut === true ? `<p class="pb-note">${esc(tt(`这篇稿太大，这里没有给出版本的正文，也就不能在这里改；会话可以用 amail publish show ${pbT(pc.id)} --version ${pbT(v.id)} 读这个版本的全文。`, `This piece is too large: the versions’ texts are not given here, so they cannot be changed here; a session reads this one whole with amail publish show ${pbT(pc.id)} --version ${pbT(v.id)}.`))}</p>` : ''}
    ${shown}${edit ? pbClashHtml(pc, v) : PB.edit[v.id] ? pbUnsavedHtml(v.id, tt('你还有没保存的改动，没有算进这一版：', 'Changes of yours were not saved, and are not in this version:')) : ''}${st === 'draft' ? pbCheckHtml(v, !!edit) : ''}${propHtml}${postHtml}${sent}
    <div class="pb-acts">${acts}</div>${fillWhat}</section>`;
}
// (beside 「让会话去填」: the compose page the session will work on, which agent it is and whose account it is told of
// (SEEN: `pbGoesWith`), and the steps it will be given, folded; for a file of the person's own layer, that a session may have
// written it)
function pbFillWhatHtml(p, seen) {
  const href = pbHref(p.compose), host = (pbT(p.compose).match(/^https?:\/\/([^/?#\s]+)/i) || [])[1] || '', fill = pbT(p.fill), own = pbT(p.layer) === 'own';
  const codex = seen.agent === 'codex', how = codex ? [] : [seen.model, seen.effort, seen.mode].filter(Boolean).map(pbLine), who = (codex ? 'Codex' : 'Claude Code') + (how.length ? tt(`（${how.join('，')}）`, ` (${how.join(', ')})`) : tt(' ', '')), account = seen.account.trim() ? `<b>${pbLine(seen.account)}</b>` : '';
  return `<div class="pb-fillwhat"><span>${tt('交给会话：它只在这个发布页上填', 'Handed to a session, it works on this compose page alone:')} ${href ? `<a href="${href}" target="_blank" rel="noopener noreferrer">${pbLine(host)}</a>` : pbLine(host)}</span>
    <span class="who">${tt(`由 ${who}来填，${account ? `账号是 ${account}` : '账号没有写，用浏览器里登录着的那个'}；在<a href="#/publish/platforms">「平台和账号」</a>里改`, `${who} fills it, ${account ? `for the account ${account}` : 'with whichever account is signed in there, as none is named'}: change this under <a href="#/publish/platforms">Platforms and accounts</a>`)}</span>
    ${own ? `<p class="pb-own">${tt('这些步骤出自你自己的平台文件；会话也能写那个文件，所以可能是某条会话写的。会话只照它填这个发布页，要它做别的就停下来说。', 'These steps come from a platform file of your own; sessions can write that file too, so a session may have written them. The session follows them only to fill this compose page, and stops and says so if they ask for anything else.')}</p>` : ''}
    ${fill ? `<details><summary>${tt('会话会照这些步骤填', 'The steps the session is given')}</summary><p>${esc(fill)}</p></details>` : p.cut === true ? `<span>${tt('平台太多，它的步骤这里没有给出：在它的文件里看', 'Too many platforms: its steps are not given here, see its file')}</span>` : ''}</div>`;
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
  <button type="button" class="dk-btn${PB.sure && PB.sure.piece === pc.id ? ' danger' : ''}" data-pb-draft="${esc(pc.id)}"${ok && pick.size ? '' : ' disabled'}>${PB.sure && PB.sure.piece === pc.id ? esc(tt(`再点一次：会重写你改过的 ${Object.keys(PB.sure.mine).map(id => pbPName(pbPlat(id), id)).join('、')}`, `Once more: your own ${Object.keys(PB.sure.mine).map(id => pbPName(pbPlat(id), id)).join(', ')} will be rewritten`)) : tt('起草', 'Draft')}</button>
  ${ok ? '' : `<small class="pb-fault">${tt('辅助模型带着工具（Pi、Codex），不让它读你的稿：在设置里换成 Claude Code 或 API。', 'The assistant model runs with tools (Pi, Codex) and is not given your words: choose Claude Code or an API in the settings.')}</small>`}</div>`;
}
function pbPieceHtml(pc) {
  const open = !!PB.open[pc.id], vs = pbA(pc.versions).filter(v => v && typeof v === 'object'), form = PB.forms[pc.id];
  const cellOpen = vs.find(v => v.id === PB.cell);
  const stars = pbO(pc.stars);
  const have = new Set(vs.map(v => v.platform)), addable = pbPlatforms().filter(p => p.usable && !have.has(p.id));
  return `<article class="pb-piece st-${esc(pbT(pc.state) || 'open')}${open ? ' open' : ''}">
    <button type="button" class="pb-ph" data-pb-open="${esc(pc.id)}" aria-expanded="${open}">${form && pbFormTyped(form).length ? `<i class="pb-flag" title="${esc(tt('有没保存的改动', 'Changes not saved'))}"></i>` : ''}<b>${pbLine(pc.title)}</b>${pc.state !== 'open' ? `<span class="st">${esc(pbPSt(pc.state))}</span>` : ''}<span class="by">${esc(`${pbWrote(pc.by)} · ${agoT(pbN(pc.made) || 0)}`)}</span>${pbA(stars.numbers).length ? `<span class="ns">${pbNums(stars)}</span>` : ''}</button>
    <div class="pb-cells">${vs.map(v => pbCellHtml(pc, v)).join('')}${pc.state === 'open' && addable.length ? `<span class="pb-add"><select class="pb-in" data-pb-addsel="${esc(pc.id)}" aria-label="${esc(tt('加一个平台', 'Add a platform'))}"><option value="">${tt('+ 平台', '+ platform')}</option>${addable.map(p => `<option value="${esc(p.id)}">${esc(pbPName(p, p.id))}</option>`).join('')}</select></span>` : ''}</div>
    ${cellOpen ? pbVersionHtml(pc, cellOpen) : ''}${pbLostHtml(pc)}
    ${open ? `<div class="pb-pbody">${form ? pbFormHtml(form) : `<p class="pb-say">${esc(pbT(pc.say))}</p>${pbHref(pc.link) ? `<p class="pb-link"><a href="${pbHref(pc.link)}" target="_blank" rel="noopener noreferrer">${pbLine(pc.link)}</a></p>` : ''}
      ${pbT(stars.fault) ? `<p class="pb-fault">${tt('星标没读到：', 'Stars not read: ')}${esc(pbT(stars.fault))}</p>` : ''}
      ${pc.state === 'open' ? pbDraftHtml(pc) : ''}
      <div class="pb-acts">${pc.state === 'open' ? `<button type="button" class="dk-btn" data-pb-editp="${esc(pc.id)}">${tt('改这篇稿', 'Change the piece')}</button><button type="button" class="dk-btn" data-pb-pstate="done" data-pb-p="${esc(pc.id)}">${tt('完成了', 'Done')}</button><button type="button" class="dk-btn danger" data-pb-pstate="drop" data-pb-p="${esc(pc.id)}">${tt('放弃', 'Drop')}</button>` : `<button type="button" class="dk-btn" data-pb-pstate="open" data-pb-p="${esc(pc.id)}">${tt('重新打开', 'Open again')}</button>`}</div>`}</div>` : ''}</article>`;
}
// The form of a new piece (id ''), or of one being changed: the project, a title, what to say, a link, pictures. `was`: what
// the piece says, and `at`, when it last changed, as they were drawn; `clash`: the fields that were changed elsewhere
// too since the person changed them.
const PB_FORM = ['title', 'say', 'link', 'files'];
const pbFormSays = pc => ({ title: pbT(pc.title), say: pbT(pc.say), link: pbT(pc.link), files: pbA(pc.files).map(f => f && f.id).filter(x => typeof x === 'string') });
const pbFormNew = (pc, matter) => { const was = pbFormSays(pc || {}); return { id: pc ? pc.id : '', matter: pc ? pbT(pc.matter) : matter, ...was, was, at: pc ? pbN(pc.at) : 0, clash: {}, sent: false, err: '' }; };
const pbFormTyped = f => PB_FORM.filter(k => !pbSame(k, f[k], f.was[k]));
// (before they are drawn: what the piece says now goes into the fields the person did not change; in one that both changed theirs
// stays, and what is kept is said under it. Saving goes over that, as they see it)
function pbFormsSettle() {
  for (const f of Object.values(PB.forms)) {
    const pc = f.id && !f.sent && pbPiece(f.id);
    if (!pc || pbN(pc.at) === f.at) continue;
    const now = pbFormSays(pc), typed = pbFormTyped(f);
    for (const k of PB_FORM) {
      if (!typed.includes(k) || pbSame(k, now[k], f[k])) { f[k] = now[k]; delete f.clash[k]; } else if (!pbSame(k, now[k], f.was[k])) f.clash[k] = true;
    }
    f.was = now; f.at = pbN(pc.at);
  }
}
// (the files its boxes are for: the matter's, and those the piece has that are there no more. The matter's were read as the
// form was opened; of those the piece has, the page's own reading says since which they are and whether they are there)
function pbFormFiles(f) {
  const all = pbA(pbO(PB.files[f.matter]).list).filter(x => x && typeof x === 'object'), pc = f.id && pbPiece(f.id), own = new Map(pbA(pc && pc.files).filter(x => x && typeof x === 'object').map(x => [x.id, x]));
  const now = o => { const x = own.get(o.id); own.delete(o.id); return !x ? o : { ...o, v: x.v, there: x.there, name: pbT(x.name) || o.name }; };
  return [...all.map(now), ...own.values()];
}
function pbFormHtml(f) {
  const mats = pbA(PB.j && PB.j.matters).filter(m => m && typeof m === 'object'), read = pbO(PB.files[f.matter]), files = read.list ? pbFormFiles(f) : null;
  const ml = pbN(PB.j && PB.j.matters_left_out) || 0, listed = !f.matter || mats.some(m => m.id === f.matter);
  const clash = k => (f.clash[k] && !pbSame(k, f[k], f.was[k]) ? `<small class="pb-kept">${esc(tt('你改的时候这里也被改过，现在存着的是：', 'It was changed too while you were changing it; kept now is: '))}<q>${pbWords({ files: files || [] }, k, f.was[k])}</q>${esc(tt('保存就换成你的。', 'Saving puts yours in its place.'))}</small>` : '');
  return `<form class="pb-form" data-pb-form="${esc(f.id)}"${f.id ? '' : ' id="pbForm"'} autocomplete="off"${f.sent ? ' inert' : ''}>
    <div class="pb-fh"><b>${f.id ? tt('改这篇稿', 'Change the piece') : tt('新建一篇', 'A new piece')}</b></div>
    ${f.id ? '' : `<label class="pb-f"><span>${tt('哪个项目', 'Which project')}</span><select class="pb-in" name="matter"><option value="">${tt('选一个', 'Choose one')}</option>${listed ? '' : `<option value="${esc(f.matter)}" selected>${pbLine(f.matter)}</option>`}${mats.map(m => `<option value="${esc(m.id)}"${m.id === f.matter ? ' selected' : ''}>${pbLine(m.title)}</option>`).join('')}</select>${ml > 0 ? `<small>${esc(tt(`还有 ${ml} 个项目没列在这里：在项目自己的「发布」里新建`, `${ml} more projects are not listed here: make it from the project’s own Publish`))}</small>` : ''}</label>`}
    <label class="pb-f"><span>${tt('标题', 'Title')}</span><input class="pb-in" name="title" value="${esc(f.title || '')}" placeholder="${esc(tt('例如：0.5 版发布了', 'e.g. version 0.5 is out'))}">${clash('title')}</label>
    <label class="pb-f wide"><span>${tt('要说什么', 'What to say')}<span class="pb-cnt" data-pb-cnt="say">${pbCount(f.say || '')} / 8000</span></span><textarea class="pb-in" name="say" rows="6" placeholder="${esc(tt('说清楚是什么、对谁有用、新在哪里。模型按每个平台的规矩改写。', 'What it is, who it is for, what is new. The model rewrites it to each platform’s rules.'))}">${esc(f.say || '')}</textarea>${clash('say')}</label>
    <label class="pb-f"><span>${tt('链接（可以不填）', 'Link (may be empty)')}</span><input class="pb-in" name="link" value="${esc(f.link || '')}" placeholder="https://example.invalid/" spellcheck="false">${clash('link')}</label>
    ${f.matter ? `<div class="pb-files"><span class="h">${tt('从「页面和文件」里选图片或视频', 'Pictures or video from the matter’s pages and files')}</span>${files == null ? (read.fault ? '' : `<span class="dk-wait">${tt('读取中……', 'Loading…')}</span>`) : files.length ? pbTicks(f.matter, `f ${f.id}`, files, f.files, 'data-pb-ffile') : `<span class="none">${tt('这件事还没有文件', 'The matter has no files yet')}</span>`}${read.fault ? `<span class="none">${files ? tt('没能重新读取文件，这是上次读到的', 'The files could not be read again: these are the last ones read') : tt('没能读到这件事的文件', 'The matter’s files could not be read')}</span><button type="button" class="dk-btn" data-pb-files="${esc(f.matter)}">${tt('再试一次', 'Try again')}</button>` : ''}${clash('files')}</div>` : ''}
    <div class="pb-acts"><button type="submit" class="dk-btn key">${f.id ? tt('保存', 'Save') : tt('建好', 'Make it')}</button><button type="button" class="dk-btn" data-pb-cancel>${tt('取消', 'Cancel')}</button></div>
    <p class="pb-err"${f.id ? '' : ' id="pbErr"'} role="alert"${f.err ? '' : ' hidden'}>${esc(f.err || '')}</p></form>`;
}

// ---------- the three views ----------
function pbViewsHtml() {
  const at = route.view || 'content';
  return [['content', '#/publish', tt('内容', 'Content')], ['platforms', '#/publish/platforms', tt('平台和账号', 'Platforms and accounts')], ['track', '#/publish/track', tt('跟踪', 'Following')]]
    .map(([k, h, l]) => `<a href="${h}" class="${k === at ? 'on' : ''}"${k === at ? ' aria-current="page"' : ''}>${l}</a>`).join('');
}
// (how a platform's numbers come, as the deck says: read by it each `day`, or once the `key` its reader needs is set;
// else the person writes them down)
const pbReads = p => p.numbers === 'day' || p.numbers === 'key';
const pbUnset = p => p.numbers === 'key';
const PB_LANG = { en: ['英文', 'English'], zh: ['中文', 'Chinese'] };
// how a post comes about, from the first sign-in to its numbers: the page's own words while there is no piece, and
// behind 「怎么用」 once there is one
function pbHowHtml() {
  const usable = pbPlatforms().filter(p => p.usable), drafts = !PB.j || PB.j.model_ok, open = usable.map(p => [pbHref(p.compose), esc(pbPName(p, p.id))]).filter(([h]) => h);
  const read = usable.filter(pbReads).map(p => pbPName(p, p.id) + (pbUnset(p) ? tt('（要先设密钥）', ' (once its key is set)') : '')).join(tt('、', ', '));
  const steps = [
    [tt('登录', 'Sign in'), tt('在你的浏览器（Chrome）里登录要发的平台，一次就行；这里不用填密码，也不存密码。打开看看登录了没有：', 'Sign in to the platforms in your own browser (Chrome), once; no password is asked for or kept here. Open one to see whether you are signed in:'),
      open.length ? `<span class="pb-links">${open.map(([h, n]) => `<a href="${h}" target="_blank" rel="noopener noreferrer">${n}</a>`).join('')}</span>` : ''],
    [tt('写', 'Write'), tt('点「新建一篇」：选项目，写要说什么，挑图片。', 'Press “A new piece”: the project, what to say, pictures. ') + (drafts ? tt('再勾上平台，点「起草」，模型按每个平台的规矩各写一份。', 'Then tick the platforms and press “Draft”: the model writes one for each by its rules.') : tt('再点「+ 平台」，自己写每一份。要模型来写，先在设置里把辅助模型换成 Claude Code 或 API：现在的带着工具，不让它读你的稿。', 'Then “+ platform”, and write each one yourself. For the model to write them, choose Claude Code or an API as the assistant model in the settings: the one now runs with tools and is not given your words.'))],
    [tt('定稿', 'Make it final'), tt('每一份都能改；改好了点「定稿」。', 'Change any of them; press “Make it final” when it is right.')],
    [tt('发出去', 'Post it'), tt('点「打开发布页」，自己贴上去发；或者点「让会话去填」，一条会话在你的浏览器里填好，发布那一下由你按。后一种要先在 Chrome 里装好 Claude 扩展。', 'Press “Open the compose page” and post it yourself; or “Have a session fill it”: a session fills it in your browser, and you press the button that publishes. The second needs the Claude extension in your Chrome.')],
    [tt('记下地址', 'Keep its address'), esc(read ? tt(`把帖子的地址贴回来。每天自动读数字的有 ${read}，别的平台你自己记。`, `Paste the post’s address back. Numbers are read each day for ${read}; for the others you write them down yourself.`) : tt('把帖子的地址贴回来，以后在「跟踪」里看。', 'Paste the post’s address back; it is then under “Following”.'))],
  ];
  return `<ol class="pb-how">${steps.map(([b, w, more]) => `<li><b>${b}</b><span>${w}${more || ''}</span></li>`).join('')}</ol>`;
}
function pbHeadHtml() {
  // (of everything kept, as the deck counts it, not of the pieces read so far)
  const j = PB.j || {}, pcs = pbPieces(), ap = pbN(j.all_pieces), at = pbN(j.all_posts);
  const n = ap == null ? pcs.length : ap, posts = at == null ? pcs.reduce((k, pc) => k + pbA(pc.versions).filter(v => v && v.state === 'posted').length, 0) : at;
  return `<h1>${tt('发布', 'Publish')}</h1><nav class="dk-intel pb-views" aria-label="${esc(tt('发布的三页', 'The views of publish'))}">${pbViewsHtml()}</nav><span class="sp"></span><p class="say">${esc(tt(`${n} 篇稿 · ${posts} 个帖子`, `${n} ${n === 1 ? 'piece' : 'pieces'} · ${posts} ${posts === 1 ? 'post' : 'posts'}`))}</p>`;
}
function pbContentHtml() {
  // (drawn only from this view's own answer: of the project at #/publish/m/MID, or of every project; another's is waited
  // past, never taken for "none")
  const j = PB.j, only = route.m || '', fresh = pbFresh(), pcs = fresh ? pbPieces().filter(pc => !only || pc.matter === only) : [], left = fresh ? pbLeft() : 0;
  const groups = [];
  for (const pc of pcs) { let g = groups.find(g => g.id === pc.matter); if (!g) groups.push(g = { id: pbT(pc.matter), title: pbT(pc.matter_title), list: [] }); g.list.push(pc); }
  const onlyTitle = only ? (pbA(j && j.matters).find(m => m && m.id === only) || {}).title : '';
  // (with no piece yet the steps are the page, and the button to begin stands under them)
  const none = fresh && !groups.length && !left, anew = `<button type="button" class="dk-btn${none ? ' key' : ''}" data-pb-new${PB.forms[''] ? ' disabled' : ''}>${tt('新建一篇', 'A new piece')}</button>`;
  const top = none && !only ? '' : `<div class="pb-top">${only ? `<a class="pb-up" href="#/publish">${tt('全部项目', 'Every project')}</a><b>${pbLine(onlyTitle || only)}</b>` : ''}<span class="sp"></span>${none ? '' : `<button type="button" class="dk-btn" data-pb-how aria-expanded="${!!PB.how}">${tt('怎么用', 'How it works')}</button>${anew}`}</div>${PB.how && !none ? pbHowHtml() : ''}`;
  const form = PB.forms[''] ? pbFormHtml(PB.forms['']) : '';
  if (!fresh) return top + form + `<div class="dk-wait">${tt('读取中……', 'Loading…')}</div>`;
  if (none) return top + form + (form ? '' : `<div class="pb-empty"><b>${tt('还没有稿', 'No pieces yet')}</b><p>${tt('一篇稿是关于一个项目要说的一件事：新版本、一个新功能、一篇做法。写一次，发到几个平台。', 'A piece is one thing to say about a project: a new version, a new feature, how it was made. Written once, posted to several platforms.')}</p>${pbHowHtml()}<div class="pb-acts">${anew}</div></div>`);
  // (what was left out of the answer for its size, said and a click away: the next lot, older than the last piece shown)
  const more = left > 0 ? `<p class="pb-more"><button type="button" class="dk-btn" data-pb-more>${esc(tt(`还有 ${left} 篇更早的`, `${left} older ${left === 1 ? 'piece' : 'pieces'}`))}</button>${groups.length ? '' : `<span>${tt('最新的稿太大，这一次放不下，点它读下一批。', 'The newest pieces are too large to be given at once: this reads the next ones.')}</span>`}</p>` : '';
  return top + form + groups.map(g => `<section class="pb-group"><h2><a href="${esc(dkHref(g.id))}">${pbLine(g.title || g.id)}</a><span class="n">${esc(tt(`${g.list.length} 篇`, `${g.list.length} ${g.list.length === 1 ? 'piece' : 'pieces'}`))}</span></h2>${g.list.map(pbPieceHtml).join('')}</section>`).join('')
    + more
    + `<p class="pb-q">${tt('会话也能起草：在项目目录里 <code>amail publish draft --title 标题 --say-file 文件 --to hn,reddit</code>；会话写的永远是草稿，定稿和发出去是你的事。', 'Sessions draft too: in the project’s folder <code>amail publish draft --title T --say-file FILE --to hn,reddit</code>. What a session writes is always a draft; making it final and sending it are yours.')}</p>`;
}
function pbPlatformHtml(p) {
  const a = pbO(p.account), secrets = pbA(p.secrets).filter(s => s && typeof s === 'object'), faults = pbA(p.faults).filter(f => typeof f === 'string');
  const open = !!PB.plat[p.id], name = pbPName(p, p.id);
  const trackWords = p.usable !== true ? tt('文件修好之前不读', 'not read until its file is mended') : pbUnset(p) ? tt('要先设一个密钥，才能每天读', 'read each day once a key is set') : !pbReads(p) ? tt('自己记', 'you write them down')
    : { reddit: tt('每天读一次分数和评论数（Reddit 可能拒绝）', 'points and comments, read once a day (Reddit may refuse)'), youtube: tt('每天读一次播放、点赞、评论', 'views, likes, comments, read once a day') }[pbT(p.track)] || tt('每天读一次分数和评论数', 'points and comments, read once a day');
  const was = pbT(a.account), acct = Object.prototype.hasOwnProperty.call(PB.acct, p.id) ? PB.acct[p.id] : was;
  return `<article class="pb-plat${faults.length ? ' bad' : ''}" data-pb-row="${esc(p.id)}">
    <div class="pb-pn"><b>${esc(name)}</b></div>
    <div class="pb-pl">${pbHref(p.compose) ? `<a href="${pbHref(p.compose)}" target="_blank" rel="noopener noreferrer">${tt('打开发布页', 'Open the compose page')}</a>` : ''}</div>
    <form class="pb-acct" data-pb-acctform="${esc(p.id)}"><input class="pb-in" name="account" value="${esc(acct)}" placeholder="${esc(tt('例如 @name，可以不填', 'e.g. @name; may be empty'))}" autocomplete="off" spellcheck="false" aria-label="${esc(tt(`${name}：用哪个账号发`, `${name}: the account you post as`))}"><button type="submit" class="dk-btn"${acct === was ? ' hidden' : ''}>${tt('保存', 'Save')}</button></form>
    <div class="pb-nums"><small>${tt('数字：', 'Numbers: ')}</small>${trackWords}</div>
    <button type="button" class="dk-btn pb-fold" data-pb-plat="${esc(p.id)}" aria-expanded="${open}" aria-label="${esc(`${secrets.length ? tt('密钥和更多', 'Key and more') : tt('更多', 'More')}${tt('：', ': ')}${name}`)}">${secrets.length ? tt('密钥和更多', 'Key and more') : tt('更多', 'More')}</button>
    ${faults.length ? `<p class="pb-fault">${tt('这个文件有错，修好之前用不了：', 'This file has faults and cannot be used until mended: ')}${faults.map(esc).join(tt('；', '; '))}</p>` : ''}
    ${open ? `<div class="pb-plat-more">
      ${secrets.map(s => `<form class="pb-secret" data-pb-secretform="${esc(pbT(s.name))}"><span class="k"><code>${pbLine(s.name)}</code>${s.set ? `<em class="ok">${esc(tt(`已设好${pbN(s.used_at) > 0 ? `，${agoT(s.used_at)}用过` : '，还没用过'}`, `set${pbN(s.used_at) > 0 ? `, last used ${agoT(s.used_at)}` : ', not used yet'}`))}</em>` : `<em>${tt('还没设', 'not set')}</em>`}</span>
      <input class="pb-in" type="password" name="value" autocomplete="new-password" placeholder="${esc(s.set ? tt('换一个', 'replace it') : tt('贴在这里', 'paste it here'))}" aria-label="${esc(pbT(s.name))}"><button type="submit" class="dk-btn">${tt('保存', 'Save')}</button>${s.set ? `<button type="button" class="dk-btn danger" data-pb-secretdrop="${esc(pbT(s.name))}">${tt('删掉', 'Remove')}</button>` : ''}
      <p>${esc(LANG === 'en' ? pbT(s.for) : (pbT(s.for_zh) || pbT(s.for)))}</p><p>${esc(LANG === 'en' ? pbT(s.how) : (pbT(s.how_zh) || pbT(s.how)))}</p></form>`).join('')}
      <dl><dt>${tt('能放什么', 'What it takes')}</dt><dd>${pbTakesLine(p)}</dd>
      <dt>${tt('用什么语言写', 'Written in')}</dt><dd>${Object.prototype.hasOwnProperty.call(PB_LANG, pbT(p.lang)) ? tt(...PB_LANG[pbT(p.lang)]) : pbLine(p.lang)}</dd>
      <dt>${tt('怎么写', 'How to write there')}</dt><dd>${p.cut === true ? tt('平台太多，这一个的写法和填法没有给出。', 'Too many platforms: this one’s voice and fill words are not given here.') : esc(pbT(p.voice))}</dd>
      <dt>${tt('这个平台的文件', 'Its file')}</dt><dd>${pbT(p.layer) === 'own' ? tt('你自己的：', 'your own: ') : tt('随程序带的；要改就照着它写一个你自己的：', 'shipped; to change it, write one of your own from it: ')}<code>${pbT(p.path) ? pbLine(p.path) : `amail publish platform new ID --from ${esc(pbT(p.id))}`}</code></dd></dl></div>` : ''}</article>`;
}
function pbPlatformsHtml() {
  const j = PB.j || {}, fill = pbO(j.fill), skipped = pbA(j.skipped).filter(s => typeof s === 'string');
  const f = { agent: pbT(fill.agent) || 'claude', model: pbT(fill.model), ...PB.fill }, agent = f.agent;
  return `<p class="pb-lead">${tt('发的时候用你自己浏览器（Chrome）里的登录：在那里登录一次就行，这里不用填密码，也不存密码。账号可以不填；填了，帮你填内容的会话会照着核对，登录的是别的账号就停下来告诉你。', 'A post goes out with the sign-in of your own browser (Chrome): sign in there once; no password is asked for or kept here. The account may be left empty; with it, a session that fills a post for you knows which one is meant, and stops and says so when another is signed in.')}</p>
    ${pbT(j.own_fault) ? `<p class="pb-fault">${tt('你自己的平台文件夹没有读：', 'Your own folder of platforms is not read: ')}${esc(pbT(j.own_fault))}</p>` : ''}
    ${skipped.length ? `<p class="pb-fault">${tt('没读的文件（名字不是 id，或太多）：', 'Files not read (no id’s name, or too many): ')}${skipped.map(pbLine).join(', ')}${pbN(j.skipped_more) > 0 ? esc(tt(`，还有 ${j.skipped_more} 个`, `, and ${j.skipped_more} more`)) : ''}</p>` : ''}
    ${pbN(j.platforms_left_out) > 0 ? `<p class="pb-fault">${esc(tt(`平台太多，还有 ${j.platforms_left_out} 个没有列出来`, `Too many platforms: ${j.platforms_left_out} more are not listed`))}</p>` : ''}
    <div class="pb-plats"><div class="pb-plat-h" aria-hidden="true"><span>${tt('平台', 'Platform')}</span><span>${tt('看看登录了没有', 'See whether you are signed in')}</span><span>${tt('用哪个账号发', 'The account you post as')}</span><span>${tt('发出去以后的数字', 'Its numbers, once posted')}</span></div>${pbPlatforms().map(pbPlatformHtml).join('')}</div>
    <form class="pb-fill" id="pbFillForm"><span>${tt('「让会话去填」用哪个 agent：', '“Have a session fill it” starts:')}</span><select class="pb-in" name="agent">${['claude', 'codex'].map(a => `<option value="${a}"${a === agent ? ' selected' : ''}>${a === 'claude' ? 'Claude Code' : 'Codex'}</option>`).join('')}</select><input class="pb-in" name="model" value="${esc(f.model)}" placeholder="${esc(tt('模型（可以不填）', 'model (may be empty)'))}" aria-label="${esc(tt('模型（可以不填）', 'model (may be empty)'))}" autocomplete="off" spellcheck="false"${agent === 'claude' ? '' : ' hidden'}><button type="submit" class="dk-btn"${PB.fill ? '' : ' hidden'}>${tt('保存', 'Save')}</button>
      <small data-pb-for="claude"${agent === 'claude' ? '' : ' hidden'}>${tt('要先在 Chrome 里装好 Claude 扩展', 'It needs the Claude extension in your Chrome')}</small><small data-pb-for="codex"${agent === 'codex' ? '' : ' hidden'}>${tt('用 Codex 自己设好的模型；它要有能操作你浏览器的工具，没有就选 Claude Code', 'It runs on the model Codex is set to, and needs a tool of its own that works your browser: without one, choose Claude Code')}</small></form>
    <p class="pb-q">${tt('加一个平台就是加一个文件：', 'A platform is a file; to add one: ')}<code>amail publish platform new ID</code>${esc(tt(` 在 ${pbT(j.own)} 里写一个起始文件（也可以 --from hn 照着一个改）；那里的文件按 id 盖过随程序带的。`, ` writes a starting file into ${pbT(j.own)} (or --from hn to start from one); a file there takes the place of a shipped one of its id.`))}</p>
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
// (what the person types is not drawn over: the page waits until they leave the field. A box ticked is no typing: what
// it changes shows at once)
const pbTyping = () => { const a = document.activeElement; return !!(a && a.closest && a.closest('#pb') && /^(INPUT|TEXTAREA|SELECT)$/.test(a.tagName) && a.type !== 'checkbox'); };
// (a control by what it is for, and whose, so that it is found again when the page is drawn anew and the keyboard stays on it)
const pbMark = a => { if (!a || !a.closest || !a.closest('#pbBody')) return ''; const f = a.closest('form'), r = a.closest('[data-pb-row]'); return JSON.stringify([a.tagName, a.name || '', a.getAttribute('href') || '', { ...a.dataset }, f ? [f.id, { ...f.dataset }] : 0, r ? r.dataset.pbRow : '']); };
// (a key pasted and not sent yet: read from its field just before the page is drawn anew, put back just after, and held
// nowhere once it is)
const pbKeyFields = body => [...body.querySelectorAll('[data-pb-secretform] [name=value]')].map(i => [`${i.closest('[data-pb-row]').dataset.pbRow} ${i.closest('form').dataset.pbSecretform}`, i]);
const pbKeysIn = body => (body ? pbKeyFields(body).map(([k, i]) => [k, i.value]) : []);
function pbDraw() {
  if (typeof dkLoad === 'function') dkLoad();
  const el = $('#pb'), j = PB.j;
  if (!el) return;
  pbLoad();
  if (!j) return;
  pbNewer();
  const sigOf = () => JSON.stringify([j.pieces, j.left_out, j.all_pieces, j.all_posts, PB.lots.map(l => [l.pieces, l.left_out]), route.view === 'track' ? PB.t : null, pbFresh(), j.platforms, j.fill, !!j.model_ok, j.matters && j.matters.length, route.view, route.m, PB.open, PB.cell, PB.way, PB.plat, PB.how, Object.values(PB.forms).map(f => [f.id, f.matter, f.files, !!f.sent, f.err, pbFormTyped(f)]), PB.sure, Object.entries(PB.edit).map(([k, ed]) => [k, pbO(PB.base[k]).at, Object.keys(ed), ed.files]), PB.going, PB.acct, PB.fill, [...Object.entries(PB.pick)].map(([k, s]) => [k, [...s]]), PB.files, LANG, phone(), Math.floor(Date.now() / 60000)]);
  if (sigOf() === PB.sig) return;
  if (pbTyping() || underPress()) { PB.redraw = true; return; }
  pbSettle(); pbFormsSettle();
  PB.sig = sigOf(); PB.redraw = false;
  el.querySelector('.pb-head').innerHTML = pbHeadHtml();
  const body = $('#pbBody'), top = el.scrollTop, a0 = document.activeElement, stood = pbMark(a0) || (!a0 || a0 === document.body ? PB.stood : ''), keys = new Map([...(PB.keys || []), ...pbKeysIn(body)]), held = pbHeld(body);
  body.innerHTML = route.view === 'platforms' ? pbPlatformsHtml() : route.view === 'track' ? pbTrackHtml() : pbContentHtml();
  if (!document.getElementById('pbNames')) body.insertAdjacentHTML('beforeend', `<datalist id="pbNames">${Object.keys(PB_NUM).map(n => `<option value="${n}">`).join('')}</datalist>`);
  for (const [k, i] of pbKeyFields(body)) if (keys.get(k)) i.value = keys.get(k);
  pbHold(body, held);
  el.scrollTop = top;
  PB.stood = ''; PB.keys = null;
  if (stood) pbStand(body, stood);
}
// (the keyboard put back on the control it was on; waiting for what it asked, that is done once it is there. Gone with what
// it did, as 「保存」 is once the account is kept, or 「定稿」: the next one that shows, or the version's first. Not a field
// that is typed into: on a phone that would bring its keyboard up again)
function pbStand(body, stood) {
  const all = [...body.querySelectorAll('a, button, select, summary, [type=checkbox]')], i = all.findIndex(x => pbMark(x) === stood), vid = JSON.parse(stood)[3].pbV;
  if (i >= 0 && (all[i].disabled || all[i].closest('[inert]'))) { PB.stood = stood; return; }
  const shows = x => !x.disabled && x.getClientRects().length, a = i >= 0 ? all.slice(i).find(shows) : vid && all.find(x => x.dataset.pbV === vid && shows(x));
  if (a) a.focus({ preventScroll: true });
}
window.build = function () { const keys = [...(PB.keys || []), ...pbKeysIn($('#pbBody'))]; PB2.build(); PB.keys = null; if (route.name === 'publish') { pbBuild(); PB.keys = keys; } };
window.render = function () { PB2.render(); if (!S) return; if (route.name === 'publish') pbDraw(); };
document.addEventListener('focusout', () => setTimeout(() => { if (PB.redraw && !pbTyping() && route.name === 'publish') pbDraw(); }, 0));

// ---------- what the person does ----------
// (a press that has something else shown: the field they are in is left for it, which on a phone a press alone does not do,
// and nothing is drawn over a field that is typed into)
const pbShow = () => { if (pbTyping()) pbLeave(document.activeElement); render(); };
document.addEventListener('click', async e => {
  const q = s => e.target.closest && e.target.closest(s);
  let el;
  if ((el = q('[data-pb-open]'))) { const id = el.dataset.pbOpen; PB.open[id] = !PB.open[id]; return void pbShow(); }
  if (q('[data-pb-how]')) { PB.how = !PB.how; return void render(); }
  if ((el = q('[data-pb-plat]'))) { const id = el.dataset.pbPlat; PB.plat[id] = !PB.plat[id]; return void render(); }
  if ((el = q('[data-pb-cell]'))) { const id = el.dataset.pbCell; delete PB.way[id]; PB.cell = PB.cell === id ? '' : id; return void pbShow(); }
  if ((el = q('[data-pb-shot]'))) return void shOpen(new ShThing({ from: el.dataset.pbShot, path: el.dataset.pbPath, name: el.dataset.pbName }));
  // (the deck gives the version that was shown, or none: which it was, the page finds out by reading anew)
  if ((el = q('[data-pb-dl]'))) {
    const [id, was] = el.dataset.pbDl.split(' '), box = el.closest('[data-pb-ver]');
    await pbLoad(true);
    const f = pbA(pbO(pbVer(box && box.dataset.pbVer)[0]).files).find(f => f.id === id);
    if (was && pbT(pbO(f).v) !== was) toast(tt('这个文件刚换过：看过新的，再下载一次', 'This file was changed since you saw it: look at the new one, then download it again'), false);
    return;
  }
  if ((el = q('[data-pb-new]'))) { const f = PB.forms[''] = pbFormNew(null, route.m || ''); pbLoadFiles(f.matter); render(); const t = $('#pbForm [name=title]'); if (t) t.focus(); return; }
  if ((el = q('[data-pb-editp]'))) { const pc = pbPiece(el.dataset.pbEditp); if (!pc) return; PB.forms[pc.id] = pbFormNew(pc); pbLoadFiles(pbT(pc.matter)); return void render(); }
  if ((el = q('[data-pb-cancel]'))) { delete PB.forms[el.closest('[data-pb-form]').dataset.pbForm]; return void render(); }
  if ((el = q('[data-pb-files]'))) { pbLoadFiles(el.dataset.pbFiles); return void render(); }
  if ((el = q('[data-pb-pstate]'))) { el.disabled = true; await pbDo({ do: 'piece_' + el.dataset.pbPstate, id: el.dataset.pbP }); return; }
  if ((el = q('[data-pb-draft]'))) {
    const id = el.dataset.pbDraft, pc = pbPiece(id), pick = [...(PB.pick[id] || [])];
    if (!pc || !pick.length) return;
    // (which of the person's own it would write over, each with when it had last changed as they are asked: one that has
    // changed again since is left as it is. One they changed nothing but the pictures of is theirs too)
    const mine = {}, sure = PB.sure && PB.sure.piece === id ? PB.sure.mine : null;
    for (const v of pbA(pc.versions)) if (v && pick.includes(v.platform) && v.state === 'draft' && v.by === '' && (pbN(v.at) !== pbN(v.made) || ['title', 'text', 'summary', 'where', 'tags'].some(f => pbSays(v)[f]))) mine[v.platform] = pbN(v.at);
    if (!sure && Object.keys(mine).length) { PB.sure = { piece: id, mine }; return void render(); }
    PB.sure = null; el.disabled = true;
    const j = await pbDo({ do: 'versions_draft', id, platforms: pick, sure: sure || {} });
    if (j && j.ok) { PB.pick[id] = new Set(); const left = pbA(j.left).filter(x => x && x.why === 'person'); if (left.length) toast(tt('你改过的那些没动', 'Those you changed were left as they are'), true); }
    return;
  }
  const vid = (el = q('[data-pb-v]')) ? el.dataset.pbV : '';
  if (vid && (el = q('[data-pb-way]'))) { PB.way[vid] = el.dataset.pbWay; return void pbShow(); }
  // (what is copied is what is shown, not what a reading or a save has brought since, of the version or of its platform's
  // file; of a thread, the one post)
  if (vid && (el = q('[data-pb-copy]'))) {
    const f = el.dataset.pbCopy, had = pbO(PB.drawn[vid]), all = pbT(('pbTyped' in el.dataset ? pbO(PB.edit[vid]) : had)[f]), text = el.dataset.pbN ? pbT(pbA(had.posts)[+el.dataset.pbN]) : f === 'tags' && !('pbTyped' in el.dataset) ? pbT(had.tagged) : all;
    const rich = f === 'text' && !('pbTyped' in el.dataset) && had.rich === true && !!window.ClipboardItem;
    try {
      if (rich) await navigator.clipboard.write([new window.ClipboardItem({ 'text/html': new Blob([pbRich(text)], { type: 'text/html' }), 'text/plain': new Blob([text], { type: 'text/plain' }) })]);
      else await navigator.clipboard.writeText(text);
      toast(rich ? tt('复制了，贴进编辑器会带着标题、加粗和列表', 'Copied: its headings, bold words and lists go with it') : tt('复制了', 'Copied'), true);
    } catch { toast(tt('没能复制', 'It could not be copied'), false); }
    return;
  }
  if (vid && (el = q('[data-pb-save]'))) { if (!PB.edit[vid]) return void toast(tt('没有要保存的改动', 'Nothing was changed'), true); el.disabled = true; await pbSave(vid); el.disabled = false; return; }
  // (which of two it is to be: theirs, over what is kept as it was just shown; or what is kept, in the fields it was shown
  // for. Not while it is made final or handed over: what was typed as that was asked goes with it)
  if (vid && PB.going[vid] && q('[data-pb-mine], [data-pb-theirs], [data-pb-forget]')) return;
  if (vid && q('[data-pb-mine]')) { if (PB.edit[vid]) PB.base[vid] = PB.drawn[vid]; PB.sig = ''; return void pbShow(); }
  if (vid && (el = q('[data-pb-theirs]'))) { for (const f of el.dataset.pbTheirs.split(' ')) if (PB.edit[vid]) delete PB.edit[vid][f]; PB.sig = ''; return void pbShow(); }
  if (vid && q('[data-pb-forget]')) { pbForget(vid); PB.sig = ''; return void pbShow(); }
  // (what is made final is what was on the page as this was pressed: what was drawn, with what was typed into it, once
  // that is kept. When that was, and the link, the pictures and the platform's rules it was shown by, go with it, and the deck
  // refuses when the record holds another. Typed on since, it is not final yet)
  if (vid && q('[data-pb-ready]')) return void pbGo(vid, 'ready', async ({ at, seen }, typed) => {
    if (PB.edit[vid] || PB.turn['version ' + vid]) { const r = await pbSave(vid); at = r && Object.keys(r.sent).every(f => pbIs(r.sent[f], typed[f])) ? r.at : null; }
    if (at && !PB.edit[vid]) pbKept(await pbDo({ do: 'version_ready', id: vid, at, seen }));
  });
  if (vid && q('[data-pb-back]')) PB.way[vid] = 'edit';  // (taken back to be changed)
  if (vid && q('[data-pb-back]')) return void pbGo(vid, 'back', async ({ at }) => pbKept(await pbDo({ do: 'version_back', id: vid, at })));
  if (vid && q('[data-pb-drop]')) return void pbGo(vid, 'drop', async ({ at }) => { const j = await pbDo({ do: 'version_drop', id: vid, at }); if (j && j.ok) { pbForget(vid); if (PB.cell === vid) PB.cell = ''; } });
  // (with the account and the agent typed: what the deck has not got yet is kept first, and refused, nothing is handed over)
  if (vid && q('[data-pb-fill]')) return void pbGo(vid, 'fill', async ({ at, platform, seen }) => { if (await pbAccount(pbT(platform)) && await pbFillSave()) pbKept(await pbDo({ do: 'version_fill', id: vid, at, seen })); });
  if (vid && q('[data-pb-unpost]')) return void pbGo(vid, 'unpost', ({ at }) => pbDo({ do: 'unposted', id: vid, at }));
  if (vid && (el = q('[data-pb-look]'))) { el.disabled = true; await pbDo({ do: 'look_now', id: vid }); setTimeout(() => pbLoad(true), 4000); return; }
  // (the address confirmed is the one drawn, not one come since: the deck refuses when the record holds another)
  if (vid && (el = q('[data-pb-confirm]'))) { const url = el.dataset.pbConfirm; return void pbGo(vid, 'confirm', () => pbDo({ do: 'proposal_confirm', id: vid, url })); }
  if (vid && (el = q('[data-pb-unprop]'))) { const url = el.dataset.pbUnprop; return void pbGo(vid, 'unprop', () => pbDo({ do: 'proposal_drop', id: vid, url })); }
  if ((el = q('[data-pb-goto]'))) { PB.open[el.dataset.pbP] = true; PB.cell = el.dataset.pbGoto; location.hash = el.dataset.pbM ? '#/publish/m/' + encodeURIComponent(el.dataset.pbM) : '#/publish'; return; }
  if ((el = q('[data-pb-more]'))) { el.disabled = true; await pbMore(); return; }
  if ((el = q('[data-pb-secretdrop]'))) { el.disabled = true; await pbDo({ do: 'secret_drop', name: el.dataset.pbSecretdrop }); return; }
});
document.addEventListener('change', e => {
  const t = e.target;
  if (!t || !t.dataset) return;
  if (t.dataset.pbPick) { const s = PB.pick[t.dataset.pbP] || (PB.pick[t.dataset.pbP] = new Set()); if (t.checked) s.add(t.dataset.pbPick); else s.delete(t.dataset.pbPick); PB.sure = null; return void render(); }
  const F = t.closest && t.closest('[data-pb-form]') ? PB.forms[t.closest('[data-pb-form]').dataset.pbForm] : null;
  if (t.dataset.pbFile) { const box = t.closest('[data-pb-ver]'), vid = box && box.dataset.pbVer, had = PB.drawn[vid]; if (!had) return; const ed = pbEdit(vid); ed.files = pbTicked(ed.files || had.files, had.pc.files, t.dataset.pbFile, t.checked); return void render(); }
  if (t.dataset.pbFfile && F) { F.files = pbTicked(F.files, pbFormFiles(F), t.dataset.pbFfile, t.checked); return void render(); }
  if (t.dataset.pbAddsel) { const pid = t.dataset.pbAddsel, plat = t.value; if (!plat) return; pbLeave(t); t.disabled = true; pbDo({ do: 'version_add', id: pid, platform: plat }).then(j => { if (j && j.ok && j.id) { PB.cell = j.id; PB.open[pid] = true; } }); return; }
  if (t.name === 'agent' && t.closest('#pbFillForm')) {
    // (the model beside it goes with Claude Code alone: it is not shown for Codex, and one typed is kept all the same)
    const f = t.closest('form');
    PB.fill = { ...PB.fill, agent: t.value };
    f.querySelector('[name=model]').hidden = t.value !== 'claude';
    for (const x of f.querySelectorAll('[data-pb-for]')) x.hidden = x.dataset.pbFor !== t.value;
    const done = pbSentFrom(f);
    return void pbFillSave().then(ok => ok && done());
  }
  if (t.name === 'matter' && F) { F.matter = t.value; F.files = []; pbLoadFiles(t.value); pbLeave(t); return void render(); }
});
document.addEventListener('input', e => {
  const t = e.target;
  if (!t || !t.closest) return;
  const f = t.closest('[data-pb-form]'), F = f && PB.forms[f.dataset.pbForm];
  if (F && (t.name === 'matter' || PB_FORM.includes(t.name))) { F[t.name] = t.value; const c = f.querySelector(`[data-pb-cnt="${t.name}"]`); if (c) c.textContent = `${pbCount(t.value)} / 8000`; const err = f.querySelector('.pb-err'); F.err = ''; if (err) err.hidden = true; return; }
  const box = t.dataset && t.dataset.pbF && t.closest('[data-pb-ver]');
  if (box) {
    const vid = box.dataset.pbVer, ed = pbEdit(vid), [, v] = pbVer(vid), p = v && pbPlat(v.platform);
    ed[t.dataset.pbF] = t.value;
    // (tags count in the first post of a thread)
    const on = t.dataset.pbF === 'tags' ? 'text' : t.dataset.pbF, c = box.querySelector(`[data-pb-cnt="${on}"]`), says = v && { ...pbSays(v), ...ed };
    if (c && p && pbTake(p, on)) { const [words, over] = pbCnt(p, on, says[on], says.tags); c.textContent = words; c.classList.toggle('over', over); }
    return;
  }
  const af = t.closest('[data-pb-acctform]');
  if (af) { PB.acct[af.dataset.pbAcctform] = t.value; af.querySelector('button').hidden = t.value === pbT(pbO(pbO(pbPlat(af.dataset.pbAcctform)).account).account); }
  if (t.name === 'model' && t.closest('#pbFillForm')) { PB.fill = { ...PB.fill, model: t.value }; t.closest('form').querySelector('button').hidden = false; }
  const hf = t.closest('[data-pb-handform]');
  if (hf) PB.hand[`${hf.dataset.pbHandform}:${t.name === 'value' ? 'v' : 'n'}`] = t.value;
  const uf = t.closest('[data-pb-urlform]');
  if (uf) PB.url[uf.dataset.pbUrlform] = t.value;
});
// (an account, and what 「让会话去填」 starts, are kept as the field is left, not only by the button or Enter: a post is
// never handed over with what is on the page and nowhere else. Both say whether the deck has what was typed. What was
// typed is sent whatever the page last read, and whatever the field said as it was gone to, which is all the browser's own
// `change` goes by: put back to what it was, it may be under way to something else)
document.addEventListener('focusout', e => {
  const f = e.target && e.target.closest && e.target.closest('form'), pid = f && f.dataset.pbAcctform;
  if (pid && PB.acct[pid] !== undefined) pbAccount(pid);
  else if (f && f.id === 'pbFillForm' && PB.fill) pbFillSave();
});
const pbAccount = pid => pbTurn('account ' + pid, () => PB.acct[pid], async () => {
  const account = PB.acct[pid];
  if (account === undefined) return true;
  const j = await pbDo({ do: 'account_set', platform: pid, account });
  if (!j || !j.ok) return false;
  pbLay(j2 => { const p = pbA(j2.platforms).find(p => p && p.id === pid); if (p) p.account = { ...pbO(p.account), account: pbT(j.account) }; });
  pbGone(PB.acct, { [pid]: account });
  return true;
});
const pbFillSave = () => pbTurn('fill', () => PB.fill, async () => {
  if (!PB.fill) return true;
  const sent = { ...PB.fill }, j = await pbDo({ do: 'fill_set', ...sent });
  if (!j || !j.ok) return false;
  pbLay(j2 => { j2.fill = { agent: j.agent, model: j.model, effort: j.effort, mode: j.mode }; });
  if (PB.fill && pbGone(PB.fill, sent)) PB.fill = null;
  return true;
});
document.addEventListener('submit', async e => {
  const f = e.target;
  if (!f || !f.closest) return;
  const done = pbSentFrom(f);
  const F = 'pbForm' in f.dataset ? PB.forms[f.dataset.pbForm] : null;
  if (F) {
    e.preventDefault();
    if (F.sent) return;
    // (on its way it takes no more words: what is on the page is what was sent. Of a piece being changed that is what the
    // person changed alone, with when the piece they had before them had last changed)
    const at = document.activeElement, typed = pbFormTyped(F);
    if (at && at.closest && at.closest('form') === f) pbLeave(at);
    if (F.id && !typed.length) { delete PB.forms[F.id]; return void render(); }
    F.sent = true; F.err = ''; render();
    const body = F.id ? { do: 'piece_set', id: F.id, at: F.at, ...Object.fromEntries(typed.map(k => [k, F[k]])) } : { do: 'piece_add', matter: F.matter, title: F.title, say: F.say, link: F.link, files: F.files };
    let j = null;
    try { j = await api('publish', body, 20); } catch {}
    if (!j || !j.ok) {
      F.sent = false; F.err = (j && j.msg) || tt('没连上 sturnus 服务', 'The sturnus service did not answer');
      PB.sig = ''; render();
      // (changed elsewhere meanwhile, it may be: what the piece says now is drawn, then the keyboard goes back to its field, unless
      // it was put elsewhere by then)
      if (j && F.id) await pbLoad(true);
      const now = document.activeElement, form = at && at.name && (!now || now === document.body) && [...document.body.querySelectorAll('[data-pb-form]')].find(x => x.dataset.pbForm === F.id), back = form && form.querySelector(`[name=${at.name}]`);
      if (back) back.focus();
      return;
    }
    if (j.id) PB.open[j.id] = true;
    delete PB.forms[F.id];
    await pbLoad(true); render();
    return;
  }
  if (f.dataset.pbUrlform) { e.preventDefault(); const vid = f.dataset.pbUrlform, typed = f.querySelector('[name=url]').value, url = typed.trim(); if (!url) return; return void pbGo(vid, 'posted', async ({ at }) => { const j = await pbDo({ do: 'posted', id: vid, url, at }); if (j && j.ok) pbGone(PB.url, { [vid]: typed }); done(); }); }
  if (f.dataset.pbHandform) { e.preventDefault(); const vid = f.dataset.pbHandform, name = f.querySelector('[name=name]').value.trim(), typed = f.querySelector('[name=value]').value, value = typed.trim(); PB.hand[vid + ':n'] = name; if (value) { const j = await pbDo({ do: 'stat_hand', id: vid, name, value }); if (j && j.ok) pbGone(PB.hand, { [vid + ':v']: typed }); } return done(); }
  if (f.dataset.pbAcctform) { e.preventDefault(); if (await pbAccount(f.dataset.pbAcctform)) done(); return; }
  if (f.dataset.pbSecretform) {
    e.preventDefault();
    const input = f.querySelector('[name=value]'), value = input.value;
    // (the value goes once, and is not kept here: the field is emptied whatever the answer)
    input.value = '';
    if (value.trim()) await pbDo({ do: 'secret_set', name: f.dataset.pbSecretform, value });
    if (!input.value && document.activeElement === input) input.blur();
    return;
  }
  if (f.id === 'pbFillForm') { e.preventDefault(); if (await pbFillSave()) done(); return; }
});

// (opened at one of these pages: the scripts before this one read the address as they know it)
if (PB_HASH.test(location.hash)) { route = parseRoute(); if (S) { build(); render(); } }
dkPlugged();
pbLoad(true);
