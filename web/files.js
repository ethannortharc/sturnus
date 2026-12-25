// Sturnus: a matter's pages and files (docs/design/briefs/42-matter-files.md). Every matter has one list, 「页面和文件」:
// the pages it shows (`amail show`, or the person's own) and the files that belong to it (`amail file`, or put here by
// the person). The matter's own page shows its first lines in a block; the list has a page of its own
// (#/m/ID/files, and #/m/ID/files/ITEM with one item open beside it); the overview says in a row's grey line what a
// matter holds (over.js). A file that is open can be saved to the person's Drive (docs/design/briefs/69-connectors.md):
// one press beside its name, and how that stands under it.
//
// Loaded after over.js: it adds its page to the frame, wraps the three functions the scripts before it wrap, and puts
// its block on the matter's page through `DKX.brief`.

'use strict';

// (`gone`: what the person took out of a list in this browser, newest last, each to be taken back for ten minutes;
// `edit`, `move`: the one row being renamed or moved, with what is typed or picked; `adding`: the form open under the
// head ('url', 'file' or none); `y`: where each matter's list was scrolled to; `txt`: texts read, by item and version;
// `as`: what the person picked an item to be saved to Drive as; `over`: the question about an item that they left by
// picking; `soon`: how a copy stands is asked after shortly)
const FS = { m: {}, gone: [], edit: null, move: null, adding: '', add: { url: '', name: '', path: '', pname: '' }, up: 0, going: new Map(), y: {}, txt: {}, bad: new Set(), focus: '', as: {}, over: {}, soon: 0 };
const FS2 = { parseRoute: window.parseRoute, build: window.build, render: window.render, crumb: window.dkCrumb, brief: DKX.brief, briefSig: DKX.briefSig };
DKP.push('files');

const FL_TYPE = { page: ['页面', 'page'], text: ['文本', 'text'], image: ['图片', 'picture'], pdf: ['PDF', 'PDF'], html: ['网页文件', 'HTML file'], sheet: ['表格', 'sheet'], doc: ['文稿', 'document'], slides: ['幻灯片', 'slides'], other: ['文件', 'file'] };
const FL_SIGN = {
  page: DI.win,
  doc: '<svg viewBox="0 0 20 20"><path d="M6 3.5h5.5L15 7v9.5H6zM11.5 3.5V7H15M8.5 10.5h4M8.5 13h4"/></svg>',
  image: '<svg viewBox="0 0 20 20"><rect x="3.5" y="4.5" width="13" height="11" rx="2"/><circle cx="8" cy="8.5" r="1.3"/><path d="m4 14 4-3.5 3 2.5 2-1.5 3 2.5"/></svg>',
  sheet: '<svg viewBox="0 0 20 20"><rect x="3.5" y="4.5" width="13" height="11" rx="1.5"/><path d="M3.5 8.5h13M3.5 12h13M8.5 4.5v11"/></svg>',
  slides: '<svg viewBox="0 0 20 20"><rect x="3.5" y="4" width="13" height="9" rx="1.5"/><path d="M10 13v3M7 16.5h6"/></svg>',
};
const FL_BACK = '<svg viewBox="0 0 20 20" aria-hidden="true"><path d="M11.5 5 6.5 10l5 5"/></svg>';
const FL_CLOUD = '<svg viewBox="0 0 20 20" aria-hidden="true"><path d="M7 15.5H6a3.3 3.3 0 0 1-.5-6.6 4.6 4.6 0 0 1 8.9-.4 3.6 3.6 0 0 1 .1 7H13M10 16.5v-6M7.8 12.4l2.2-2.2 2.2 2.2"/></svg>';
const FL_TEXT_MOST = 512 * 1024, FL_FILE_MOST = 32 * 1024 * 1024, FL_UNDO = 600000, FL_ROWS_MOST = 1000;

// ---------- addresses ----------
window.parseRoute = function () {
  const h = location.hash.replace(/^#/, '');
  const m = h.match(/^\/m\/([^/]+)\/files(?:\/(.+))?$/);
  if (m) return { name: 'files', id: pkDec(m[1]), item: m[2] ? pkDec(m[2]) : '' };
  return FS2.parseRoute();
};
const flHref = (id, item) => `${dkHref(id)}/files${item ? '/' + encodeURIComponent(item) : ''}`;
// (where a file's bytes are read: the deck answers with a type of its fixed table, never as something to run)
// (V: a version to tell this address from the one before, where the window would else draw what it has)
function flFileUrl(id, item, v) { return `/api/file?id=${encodeURIComponent(id)}&item=${encodeURIComponent(item)}${v ? '&v=' + encodeURIComponent(v) : ''}`; }

// ---------- small things ----------
const flName = x => String(x.name || (x.kind === 'page' ? dkPageName({ url: x.url || '' }) : x.file) || tt('没有名字', 'unnamed'));
const flKind = x => tt(...(FL_TYPE[x.kind === 'page' ? 'page' : x.type] || FL_TYPE.other));
const flBy = x => (!x.by || x.by === 'you' ? tt('你', 'you') : String(x.by));
const flSign = x => FL_SIGN[x.kind === 'page' ? 'page' : { image: 'image', sheet: 'sheet', slides: 'slides' }[x.type] || 'doc'];
// (when, as a person says it: the time of day today, else how many days ago)
const flWhen = ts => { if (!ts) return ''; const now = Date.now() / 1000; return ovDayN(now) === ovDayN(ts) ? tt(`今天 ${dkClock(ts)}`, `today ${dkClock(ts)}`) : ovWhen(ts, now); };
// (in a narrow place only the day: the hour is in the line's title)
const flDay = ts => { if (!ts) return ''; const now = Date.now() / 1000; return ovDayN(now) === ovDayN(ts) ? tt('今天', 'today') : ovWhen(ts, now); };
// (one version of a file: what was read of it is kept under this. `version`: the deck's own word for it, '' where it
// does not know)
const flVer = (id, x) => `${id}|${x.id}|${x.at}|${x.size}|${x.changed || 0}|${x.version || ''}`;
const flCut = (s, n) => { const a = [...String(s || '')]; return a.length > n ? a.slice(0, n - 1).join('') + '…' : a.join(''); };
// (a row's grey words: what it is, how big, who gave it and when; a page out on the web that waits for the person's word says so)
function flMeta(x, size) {
  return [flKind(x), size && x.kind !== 'page' && x.size !== undefined ? ovSize(x.size || 0) : '', flBy(x), flWhen(x.at), x.kind === 'page' && x.ask ? tt('等你同意再打开', 'opens on your word') : ''].filter(Boolean).join(' · ');
}
const flWhere = x => (x.where !== 'folder' || !x.path ? '' : x.there === false ? tt(`已经不在文件夹里了：${x.path}`, `No longer in the folder: ${x.path}`) : tt(`在文件夹里：${x.path}`, `In the folder: ${x.path}`));
const flSay = x => [flName(x), x.note, flMeta(x, true), flWhere(x), x.kind === 'page' ? x.url : x.file].filter(Boolean).join('\n');
const flIsMd = x => /\.(md|markdown)$/i.test(String(x.file || ''));
const flIsCsv = x => /\.(csv|tsv)$/i.test(String(x.file || ''));
// (what is drawn on the page itself: text and Markdown, a table of plain text, a picture; everything else is a card)
const flDrawn = x => x.kind === 'file' && (x.type === 'text' || x.type === 'image' || (x.type === 'sheet' && flIsCsv(x)));
// (the one most likely come for: what is pinned, else what was given or changed last, as the matter's own page lists them)
const flFirst = v => flSort(v.items || [])[0];
function flSort(items) { return items.slice().sort((a, b) => (!!b.pin - !!a.pin) || ((b.at || 0) - (a.at || 0))); }

// ---------- reading ----------
function flState(id) { return FS.m[id] || (FS.m[id] = { v: null, at: 0, busy: false, none: false, err: false, gen: 0, again: false }); }
// (an answer asked for before the person changed something says what was, not what is: it is not shown, and the page
// asks again. One that never comes is given up after a while (`pkRead`), and is asked for again in a few seconds)
async function flLoad(id, force) {
  if (!id) return;
  const c = flState(id);
  if (c.busy) { if (force) c.again = true; return; }
  if (document.hidden || (!force && Date.now() - c.at < (c.err ? 5000 : 20000))) return;
  c.busy = true; c.again = false;
  const gen = c.gen;
  let got = false;
  try {
    const r = await pkRead(`/api/files?id=${encodeURIComponent(id)}`);
    if (r.status === 401) location.reload();
    else if (gen !== c.gen) got = true;
    else if (r.status === 404) { c.none = true; c.v = null; got = true; }
    else if (r.j && r.j.ok) { c.v = r.j; c.none = false; got = true; }
  } catch {}
  c.busy = false; c.at = Date.now(); c.err = !got;
  if (FS.m[id] !== c) return;
  if (c.again || gen !== c.gen) return flLoad(id, true);
  if (dkOn()) render();
}
// (a text is read once for each version of its file; a few are kept while the page is open. One that got no answer
// is asked for again after ten seconds, while it is open)
async function flText(id, x) {
  const k = flVer(id, x), had = FS.txt[k];
  if (had && !(had.late && Date.now() - had.at > 10000)) return had;
  const keys = Object.keys(FS.txt);
  if (keys.length > 8) delete FS.txt[keys[0]];
  const c = FS.txt[k] = { busy: true };
  const ctl = new AbortController(), t = setTimeout(() => ctl.abort(), 30000);
  try {
    const r = await fetch(flFileUrl(id, x.id), { cache: 'no-store', signal: ctl.signal });
    if (r.status === 401) return location.reload();
    if (r.ok) c.text = await r.text();
    else {
      // (the deck's own words on why not; with none, it is asked again in a while)
      const j = await r.json().catch(() => null);
      c.gone = r.status === 404 || r.status === 410; c.why = String((j && (j.msg || j.error)) || '');
      // (a failure of the deck's own may pass, and is asked again; what it refused in words is not)
      if (!c.gone && (!c.why || r.status >= 500)) c.late = true;
    }
  } catch { c.late = true; }
  finally { clearTimeout(t); }
  c.busy = false; c.at = Date.now();
  if (route.name === 'files') render();
  return c;
}

// ---------- acting ----------
// (an action on a matter, and what the deck says to it: sent as `pkSend` sends a package's, and given up the same
// way when no answer comes, so that the control it was pressed on is free again)
function flSend(body, ms) {
  let t;
  const late = new Promise((_, no) => { t = setTimeout(() => no(new Error(tt('sturnus 服务没有回应', 'the sturnus service did not answer'))), ms || 30000); });
  return Promise.race([api('matter', body), late]).finally(() => clearTimeout(t));
}
// (one of a kind at a time for an item: a second press while the first is on its way does nothing. One that got no
// answer stands in the way for twenty seconds, no longer, and the page asks how things stand)
async function flAct(body, quiet) {
  // (what there was to say of a copy put away, and the next one saved, are two things)
  const key = `${body.do}|${body.id}|${body.item || ''}${body.off === undefined ? '' : '|off'}`, t = FS.going.get(key);
  if (t && Date.now() - t < 20000) return { ok: false };
  const mine = Date.now(), c = flState(body.id);
  FS.going.set(key, mine); c.gen++;
  let j = null, failed = '';
  try { j = await flSend(body); } catch (e) { failed = e.message; }
  if (FS.going.get(key) === mine) FS.going.delete(key);
  c.gen++;
  // (the overview's line for this matter, and for the one an item went to, is read again with its next answer)
  if (typeof OV !== 'undefined') OV.at = 0;
  if (!j) {
    toast(tt(`没连上 sturnus 服务：${failed}`, `Could not reach the sturnus service: ${failed}`), false);
    flLoad(body.id, true);
    return { ok: false };
  }
  if (j.msg && (!quiet || !j.ok)) toast(j.msg, j.ok);
  else if (!j.ok) toast(tt('没有做成。', 'Not done.'), false);
  if (body.to) { const o = flState(body.to); o.gen++; o.at = 0; }
  flLoad(body.id, true);
  return j;
}
// (what the deck acknowledged is shown at once; the rest comes with the next reading)
function flTake(id, fn) { const v = flState(id).v; if (v && v.items) { fn(v); v.items = flSort(v.items); } }
async function flPin(id, item) {
  const x = ((flState(id).v || {}).items || []).find(y => y.id === item);
  if (!x) return;
  const j = await flAct({ do: 'file_pin', id, item, on: !x.pin }, true);
  if (j.ok) flTake(id, v => { const y = v.items.find(z => z.id === item); if (y) Object.assign(y, j.item || { pin: !x.pin }); });
  render();
}
async function flRename(id, item, name, note) {
  name = name.replace(/\s+/g, ' ').trim(); note = note.replace(/\s+/g, ' ').trim();
  if (!name) return toast(tt('名字不能是空的。', 'A name cannot be empty.'), false);
  if ([...name].length > 40 || [...note].length > 120) return toast(tt('名字最多 40 个字，说明最多 120 个字。', 'A name is 40 characters at most, its line 120.'), false);
  const j = await flAct({ do: 'file_name', id, item, name, note });
  if (!j.ok) return;
  const now = (j.item && j.item.id) || item;
  flTake(id, v => { const y = v.items.find(z => z.id === item); if (y) Object.assign(y, j.item || { name, note }); });
  FS.edit = null; FS.focus = `[data-fl-edit="${CSS.escape(now)}"]`;
  // (a page is known by its name: renamed while open, the address follows it)
  if (route.name === 'files' && route.id === id && route.item === item && now !== item) location.replace(flHref(id, now));
  render();
}
// (what was taken out leaves the list at once and can be taken back from the line at the foot; the item that was
// open closes, and the keys go to the row after it)
function flOut(id, item, entry) {
  const v = flState(id).v, list = flRows(v), at = list.findIndex(y => y.id === item), next = list[at + 1] || list[at - 1];
  flTake(id, w => { w.items = w.items.filter(z => z.id !== item); });
  FS.gone = FS.gone.filter(g => Date.now() - g.at < FL_UNDO).concat([{ ...entry, at: Date.now() }]).slice(-20);
  FS.focus = next ? `.fl-row[data-item="${CSS.escape(next.id)}"] .go` : '[data-fl-back]';
  if (FS.edit && FS.edit.item === item) FS.edit = null;
  if (FS.move && FS.move.item === item) FS.move = null;
  if (route.name === 'files' && route.id === id && route.item === item) location.replace(flHref(id));
}
async function flDrop(id, item) {
  const x = ((flState(id).v || {}).items || []).find(y => y.id === item);
  if (!x) return;
  const j = await flAct({ do: 'file_drop', id, item }, true);
  if (j.ok) flOut(id, item, { how: 'drop', id, item, name: flName(x), undo: j.undo || '' });
  render();
}
async function flMove(id, item, to) {
  const x = ((flState(id).v || {}).items || []).find(y => y.id === item), m = dkMatter(to);
  if (!x || !to || to === id) return;
  const j = await flAct({ do: 'file_move', id, item, to }, true);
  if (j.ok) flOut(id, item, { how: 'move', id, item: (j.item && j.item.id) || item, name: flName(x), to, toTitle: m ? m.title : '' });
  else FS.move = null;
  render();
}
async function flBack(g) {
  const j = g.how === 'move' ? await flAct({ do: 'file_move', id: g.to, item: g.item, to: g.id }, true) : await flAct({ do: 'file_back', id: g.id, item: g.item, undo: g.undo }, true);
  if (j.ok) {
    FS.gone = FS.gone.filter(x => x !== g);
    toast(j.msg || tt(`「${flCut(g.name, 40)}」放回来了。`, `“${flCut(g.name, 40)}” is back.`));
    if (j.item) { flTake(g.id, v => { if (!v.items.some(z => z.id === j.item.id)) v.items.push(j.item); }); FS.focus = `.fl-row[data-item="${CSS.escape(j.item.id)}"] .go`; }
  }
  render();
}
// (a page added by the person: `file_page`, as a new one and only as that)
async function flAddPage(id) {
  const v = flState(id).v, url = FS.add.url.trim(), name = FS.add.name.replace(/\s+/g, ' ').trim();
  if (!v) return;
  if (!pkWeb(url)) return toast(tt('要一个完整的网址，以 http:// 或 https:// 开头。', 'A whole address is wanted, beginning with http:// or https://.'), false);
  if ([...name].length > 40) return toast(tt('名字最多 40 个字。', 'A name is 40 characters at most.'), false);
  // (held against what the record counts: with the pages that stand behind another of their name, which are not listed)
  const room = v.room || {}, all = Math.max(room.pages || 0, room.pages_all || 0), behind = all - (room.pages || 0);
  if (all >= (room.pages_most || 12)) return toast(behind > 0
    ? tt(`这件事连同并进来的事一共有 ${all} 个页面了（其中 ${behind} 个被同名的页面挡在后面，列表里看不到）：先移除一个。`, `This matter, with those merged into it, has ${all} pages already (${behind} of them behind another of the same name, and not in the list): remove one first.`)
    : tt(`这件事已经有 ${all} 个页面了：先移除一个。`, `This matter has ${all} pages already: remove one first.`), false);
  // (added as a new one: whether a page of that name or address is there is the deck's to say, as it tells names apart)
  const j = await flAct({ do: 'file_page', id, url, name });
  if (!j.ok) return;
  FS.adding = ''; FS.add.url = ''; FS.add.name = '';
  if (route.name === 'files' && route.id === id) location.hash = flHref(id, (j.item && j.item.id) || 'p:' + name);
  render();
}
// (a file of the matter's own folder, listed where it is and never copied)
async function flAddRef(id) {
  const path = FS.add.path.trim().replace(/^\.?\/+/, ''), name = FS.add.pname.replace(/\s+/g, ' ').trim();
  if (!path) return toast(tt('写文件夹里的路径，比如 docs/report.md。', 'Give the path within the folder, as docs/report.md.'), false);
  if ([...name].length > 40) return toast(tt('名字最多 40 个字。', 'A name is 40 characters at most.'), false);
  const j = await flAct({ do: 'file_ref', id, path, name });
  if (!j.ok) return;
  FS.adding = ''; FS.add.path = ''; FS.add.pname = '';
  if (j.item && j.item.id && route.name === 'files' && route.id === id) location.hash = flHref(id, j.item.id);
  render();
}
// (files the person puts here, one after another: each as its bytes, under its own name)
async function flUpload(id, files) {
  const v = flState(id).v;
  if (!files.length) return;
  // (files that come before the list was read, or for a matter that is gone: said, not let fall without a word)
  if (!v) return toast(tt('这件事的列表还没读到，文件没有加：过一会儿再试。', 'This matter’s list is not read yet, so the files were not added: try again shortly.'), false);
  // (whether there is room is the deck's to say; what the person puts here is one more, always, `NAME 2` where the
  // name is taken)
  FS.adding = '';
  for (const f of files) {
    if (f.size > FL_FILE_MOST) { toast(tt(`「${flCut(f.name, 40)}」超过 32 MB，没有加。`, `“${flCut(f.name, 40)}” is over 32 MB and was not added.`), false); continue; }
    FS.up++; render();
    let j = null, failed = '';
    const ctl = new AbortController(), t = setTimeout(() => ctl.abort(), 120000);
    try {
      const r = await fetch(`/api/file?id=${encodeURIComponent(id)}&name=${encodeURIComponent(f.name)}`, { method: 'POST', headers: { 'Content-Type': 'application/octet-stream', 'X-Deck': '1', 'X-Lang': LANG }, body: f, signal: ctl.signal });
      if (r.status === 401) return location.reload();
      j = await r.json().catch(() => null);
      if (!j) failed = tt(`sturnus 服务答了 ${r.status}`, `the sturnus service answered ${r.status}`);
    } catch (e) { failed = e.name === 'AbortError' ? tt('sturnus 服务没有回应', 'the sturnus service did not answer') : e.message; }
    finally { clearTimeout(t); }
    FS.up--; flState(id).gen++;
    if (!j) toast(tt(`「${flCut(f.name, 40)}」没有加上：${failed}`, `“${flCut(f.name, 40)}” was not added: ${failed}`), false);
    else { toast(j.msg || (j.ok ? tt(`加上了「${flCut(f.name, 40)}」。`, `Added “${flCut(f.name, 40)}”.`) : tt('没有加上。', 'Not added.')), j.ok); }
  }
  if (typeof OV !== 'undefined') OV.at = 0;
  flLoad(id, true); render();
}

// ---------- a copy in the person's Drive ----------
// (crates/deck/src/files/drive.rs: `forms`, what an item can be saved as, the best first; `of`, the version of it that
// is shown, which a press gives back; `job`, a copy on its way, or one there is something to say of; `copy`, the last
// one that was made)
const FL_GOING = { waits: ['等着开始存', 'Waiting to start'], prints: ['正在打成 PDF', 'Printing it as a PDF'], looks: ['正在看 Drive 里的文件夹', 'Looking at the folder in Drive'], makes: ['正在 Drive 里建文件夹', 'Making the folder in Drive'], sends: ['正在传到 Drive', 'Sending it to Drive'] };
const flDrive = x => x.drive || {};
const flSaving = x => { const j = flDrive(x).job; return !!(j && FL_GOING[j.stand]); };
const flEnds = (x, re) => re.test(String(x.file || ''));
const flForms = x => (flDrive(x).forms || []).filter(f => f === 'pdf' || f === 'google' || f === 'raw');
function flFormName(x, form) {
  if (form === 'pdf') return 'PDF';
  if (form === 'raw') return tt('原文件', 'The file itself');
  return flEnds(x, /\.(csv|tsv|xlsx?)$/i) ? tt('Google 表格', 'Google Sheets') : flEnds(x, /\.pptx?$/i) ? tt('Google 幻灯片', 'Google Slides') : tt('Google 文档', 'Google Docs');
}
// (how a copy stands that is on its way, or what there is to say of the last one. A question is about the form it was
// asked for, and over on this page once the person picks another)
const flJob = x => { const j = flDrive(x).job; return j && !(j.stand === 'asks' && FS.over[x.id] === j.id) ? j : null; };
const flAsks = x => (flJob(x) || {}).stand === 'asks';
// (what is shown is what a press saves: the form the person is asked about, else the one they picked, else the one that
// is spoken of, else as the last time, else the best)
function flAs(x) {
  const forms = flForms(x), job = flJob(x), { copy } = flDrive(x);
  return [flAsks(x) && job.form, FS.as[x.id], job && job.form, copy && copy.form].find(f => forms.includes(f)) || forms[0] || '';
}
// (what is lost in a form that is not the best one: said before it is saved)
function flFormSay(x, form) {
  const page = flEnds(x, /\.html?$/i), bare = flDrive(x).unprinted ? tt('这台机器上没有能打印的浏览器（Chrome），存不成 PDF。', 'There is no browser here that prints (Chrome), so it cannot be saved as a PDF. ') : '';
  if (page && form === 'raw') return bare + tt('Drive 不显示网页的样子，对方要下载下来再打开。', 'Drive does not show a page of HTML as it looks: the other person downloads it and opens it.');
  if (page && form === 'google') return bare + tt('Google 文档只留得住文字和表格，样式和图会丢。', 'Google Docs keeps its text and tables; its look and its pictures are lost.');
  if (flIsMd(x) && form === 'raw') return tt('在 Drive 里看到的是带符号的 Markdown 原文。', 'Drive shows the Markdown as it is written, signs and all.');
  return '';
}
// (a group is said to be one: nobody tells how many are in it. NAMES of the people and the groups, where they are told)
const flWho = w => {
  const n = w.names || [], some = n.length ? tt(`（${n.join('、')}${w.people + w.groups > n.length ? '等' : ''}）`, ` (${n.join(', ')}${w.people + w.groups > n.length ? ', …' : ''})`) : '';
  return [w.all ? tt('有链接的任何人', 'anyone with the link') : '', w.domain ? tt('你所在组织的人', 'everybody in your organization') : '', w.groups ? tt(`${w.groups} 个群组里的人`, `everybody in ${w.groups} ${w.groups === 1 ? 'group' : 'groups'}`) : '', w.people ? tt(`另外 ${w.people} 个人`, `${w.people} other ${w.people === 1 ? 'person' : 'people'}`) : ''].filter(Boolean).join(tt('、', ' and ')) + some;
};
const flSp = s => (LANG === 'zh' && /^\d/.test(s) ? ' ' : '') + s;  // (a number does not stand close to the word before it)
// (in a row of the list, a few grey words: how the copy stands, or that there is one)
function flDriveWord(x) {
  const job = flJob(x), { copy } = flDrive(x), also = job && job.stand === 'also';
  if (job && !also) return flSaving(x) ? tt('正在存到 Drive', 'being saved to Drive') : flAsks(x) ? tt('存到 Drive 前要问你一句', 'asks before it is saved to Drive') : job.stand === 'unsure' ? tt('说不准存到 Drive 没有', 'may be in Drive or not') : tt('没有存到 Drive', 'not saved to Drive');
  return !copy ? (also ? tt('Drive 里有一份', 'a copy is in Drive') : '') : copy.old ? tt('Drive 里的是改之前的', 'the copy in Drive is an older one') : tt('Drive 里有一份', 'a copy is in Drive');
}
// (what a press sends is what stands beside the button: as what, and which version of the file, `OF` or the one shown.
// What was read since, and is not drawn yet, is nothing the person has seen)
const flPress = (x, as, of) => `data-fl-drive="${esc(x.id)}" data-as="${esc(as)}" data-of="${esc(of || flDrive(x).of || '')}"`;
// (beside the name of the item that is open: as what, and the button)
function flSaveHtml(x) {
  const forms = flForms(x), as = flAs(x), copy = flDrive(x).copy;
  if (!forms.length) return '';
  return `<span class="sv">${forms.length > 1 ? `<label class="dk-hide" for="flAs">${tt('存成什么', 'Saved as')}</label><select id="flAs" data-fl-as="${esc(x.id)}">${forms.map(f => `<option value="${f}"${f === as ? ' selected' : ''}>${esc(flFormName(x, f))}</option>`).join('')}</select>` : ''}
    <button type="button" class="dk-btn" ${flPress(x, as)}${flSaving(x) ? ' aria-disabled="true"' : ''} title="${tt('存一份到你的 Google Drive：放在 Sturnus 文件夹里，这件事自己的那个文件夹', 'Save a copy to your Google Drive: in the folder Sturnus, in this matter’s own folder there')}">${FL_CLOUD}<span>${copy ? tt('再存一份', 'Save another') : tt('存到 Drive', 'Save to Drive')}</span></button></span>`;
}
// (under its head: how the copy on its way stands, or what there is to say of it; then the last one that was made, and
// who can see it)
const flAway = (link, say, tip) => `<a class="dk-lnk" href="${esc(link)}" target="_blank" rel="noopener noreferrer"${tip ? ` title="${tip}"` : ''}>${say}</a>`;
const flCopyLink = link => `<button type="button" class="dk-lnk" data-fl-copy="${esc(link)}">${tt('复制链接', 'Copy the link')}</button>`;
function flDriveHtml(id, x) {
  const job = flJob(x), { copy } = flDrive(x), as = flAs(x), out = [];
  const line = (cls, say, does) => out.push(`<div class="fl-dv${cls}"><i class="sg" aria-hidden="true">${FL_CLOUD}</i><div class="w">${say}</div>${does ? `<div class="b">${does}</div>` : ''}</div>`);
  const again = say => (as ? `<button type="button" class="dk-lnk" ${flPress(x, as)}>${say || tt('再试一次', 'Try again')}</button>` : ''), off = say => `<button type="button" class="dk-lnk" data-fl-driveoff="${esc(x.id)}" data-job="${esc(job.id || '')}">${say}</button>`;
  if (job && flSaving(x)) line(' go', `<span class="dk-dots">${tt(...FL_GOING[job.stand])}</span>`);
  else if (flAsks(x)) {
    const who = esc(flSp(flWho(job.who || {}))), what = esc(flFormName(x, job.form));
    line(' ask', `<span>${tt(`放这件事的 Drive 文件夹已经共享给${who}：存进去的这一份（${what}），这些人也能看到。`, `This matter’s folder in Drive is shared with ${who}: they will see this copy (${what}) too.`)}</span>`,
      `<button type="button" class="dk-btn" ${flPress(x, job.form, job.of)} data-agreed="${esc((job.who || {}).key || '')}">${tt('照样存', 'Save it')}</button>${off(tt('不存了', 'Do not save'))}`);
  } else if (job && job.stand === 'unlinked') {
    const why = { sign: tt('Claude 要重新登录 Google Drive', 'Claude is signed out of Google Drive'), bad: tt('Claude 这次没连上 Google Drive', 'Claude did not reach Google Drive this time') }[job.link] || tt('Claude 还没连 Google Drive', 'Claude is not connected to Google Drive'), r = DKX.reach('google drive', 1);
    line(' no', `<span>${why}${tt('，没有存。', ': nothing was saved.')}</span>`,
      `<a class="dk-lnk" href="${r ? esc(r.href) : 'https://claude.ai/customize/connectors'}"${r ? '' : ' target="_blank" rel="noopener noreferrer"'}>${tt('怎么连', 'How to connect')}</a>${again()}${off(tt('知道了', 'Dismiss'))}`);
  } else if (job && (job.stand === 'unsure' || job.stand === 'also')) {
    // (it was sent, and is not known to be there; or it is there, and something is to be said of it)
    const sure = job.stand === 'also', to = job.open || '';
    line(sure ? ' ask' : ' no', `<span>${esc(job.msg || '')}</span>`,
      `${!to ? '' : /\/folders\//.test(to) ? flAway(to, tt('打开文件夹', 'Open the folder')) : flAway(to, tt('打开', 'Open')) + flCopyLink(to)}${sure ? '' : again(tt('再存一次', 'Save it again'))}${off(tt('知道了', 'Dismiss'))}`);
  } else if (job) line(' no', `<span>${esc(job.msg || tt('没有存成。', 'Not saved.'))}</span>${job.form === 'pdf' && flForms(x).length > 1 ? `<small>${tt('也可以在上面换一种格式再存。', 'You can also pick another form above.')}</small>` : ''}`, `${again()}${off(tt('知道了', 'Dismiss'))}`);
  if (copy) {
    // (who could see it then is said as it was written down; nothing, where that cannot be read)
    const who = flWho(copy.who || {}), on = tt('要发给别人：打开它，点「共享」。', 'To pass it on: open it and press “Share”.');
    line('', `<span title="${esc(copy.name)}">${tt('已存到 Drive', 'Saved to Drive')} · ${esc([flWhen(copy.at), flFormName(x, copy.form)].join(' · '))}</span>${copy.old ? `<small class="old">${tt('这个文件后来改过，Drive 里的是改之前的。', 'The file has changed since: the copy in Drive is from before.')}</small>` : ''}
      <small>${who ? tt(`存好时${esc(flSp(who))}也能看到。`, `When it was saved, ${esc(who)} could see it too.`) : copy.who ? tt('存好时只有你能看到。', 'When it was saved, only you could see it. ') + on : on}</small>`,
      `${flAway(copy.link, tt('打开', 'Open'))}${flCopyLink(copy.link)}${copy.folder ? flAway(copy.folder, tt('所在文件夹', 'Its folder'), tt('这一份就在这个文件夹里', 'This copy lies in this folder')) : ''}`);
  }
  // (what this form loses: once it is picked or asked about, and where the best one cannot be had here)
  const lost = !flSaving(x) && (FS.as[x.id] === as || flAsks(x) || flDrive(x).unprinted) ? flFormSay(x, as) : '';
  if (lost) out.unshift(`<p class="fl-dvs">${lost}</p>`);
  return out.join('');
}
// (AS, OF: `flPress`. AGREED: whom the person was told can see the folder, and said to save it all the same)
async function flSave(id, item, as, of, agreed) {
  const at = () => ((flState(id).v || {}).items || []).find(y => y.id === item), x = at();
  if (!x || flSaving(x)) return;
  const j = await flAct({ do: 'file_drive', id, item, as, of, ...(agreed && { agreed }) }, true), y = at();
  if (j.ok && y) y.drive = { ...flDrive(y), job: { stand: 'waits', form: as } };
  render();
}
// (what there was to say of one copy, JOB, has been read)
async function flSaveOff(id, item, job) {
  const j = await flAct({ do: 'file_drive', id, item, off: job }, true), y = ((flState(id).v || {}).items || []).find(z => z.id === item);
  if (j.ok && y && (flDrive(y).job || {}).id === job) { y.drive = { ...y.drive }; delete y.drive.job; }
  FS.focus = `[data-fl-drive="${CSS.escape(item)}"]`;
  render();
}
// (another form picked. It is drawn at once, also while the button of the mouse is still down: what is picked is what
// the next press saves)
function flPick(id, item, form) {
  const x = ((flState(id).v || {}).items || []).find(y => y.id === item);
  if (x && flAsks(x)) FS.over[item] = flJob(x).id;
  FS.as[item] = form;
  delete sig['fl-vh'];
  render();
}
// (while a copy is on its way, how it stands is asked after about every second)
function flSoon(id) {
  if (FS.soon) return;
  FS.soon = setTimeout(() => { FS.soon = 0; if (route.name === 'files' && route.id === id) flLoad(id, true); }, 1200);
}

// ---------- on the matter's own page: the first lines, and the way to all of them ----------
function flBlockSig(id) { flLoad(id); const c = flState(id), v = c.v; return v ? [(v.items || []).slice(0, 5).map(x => [x.id, x.name, x.kind, x.type, x.by, x.at, x.pin, x.ask, x.url, x.there]), v.room, ovDayN(Date.now() / 1000)] : [c.none]; }
function flBlock(id) {
  const v = flState(id).v;
  flLoad(id);
  if (!v) return '';
  const items = v.items || [], r = v.room || {}, n = flCount(r);
  return `<section class="fl-brief"><h3><a href="${flHref(id)}">${tt('页面和文件', 'Pages and files')}</a>${n ? `<span class="n">${n}</span>` : ''}${items.length ? `<a class="all" href="${flHref(id)}">${tt('全部', 'All')}</a>` : ''}</h3>
    ${items.length ? `<ul>${items.slice(0, 5).map(x => `<li><a href="${flHref(id, x.id)}" title="${esc(flSay(x))}"><i class="sg" aria-hidden="true">${flSign(x)}</i><span class="nm">${esc(flName(x))}</span><small>${esc(x.there === false ? tt('不在了', 'gone') : flDay(x.at))}</small></a></li>`).join('')}</ul>`
      : `<p>${tt('还没有。会话用 amail show 放上来的网页、用 amail file 交上来的文件，都会列在这里；你也可以自己加。', 'Nothing yet. Pages a session shows with amail show and files it hands in with amail file are listed here; you can add your own too.')}</p><div class="dk-acts"><a class="dk-btn" href="${flHref(id)}">${tt('加一个', 'Add one')}</a></div>`}</section>`;
}
const flCount = r => [r.pages ? tt(`页面 ${r.pages}`, `${r.pages} ${r.pages === 1 ? 'page' : 'pages'}`) : '', r.files ? tt(`文件 ${r.files}`, `${r.files} ${r.files === 1 ? 'file' : 'files'}`) : ''].filter(Boolean).join(' · ');
// (before the package's summary: a page or a file is what is opened from here most, and must not lie under the fold)
Object.assign(DKX, { brief: (id, repo) => flBlock(id) + FS2.brief(id, repo), briefSig: id => [flBlockSig(id), FS2.briefSig(id)] });

// ---------- the page of its own ----------
function flBuild() {
  const el = $('#fl');
  if (el && el.dataset.for === route.id) return;  // (another item of the same matter: the page stays, and only what is open changes)
  FS.edit = null; FS.move = null; FS.adding = ''; FS.focus = '';
  $('#view').innerHTML = dkFrame(`<div class="dk-page pk-page fl-page"><div class="dk-panel pk-root fl-root" id="fl" data-for="${esc(route.id)}">
    <header class="pk-head fl-head" id="flHead"></header><div class="fl-adds" id="flAdd" hidden></div>
    <div class="fl-body"><section class="fl-list" id="flList" aria-label="${tt('页面和文件', 'Pages and files')}"><div class="dk-wait">${tt('读取中……', 'Loading…')}</div></section><section class="fl-view" id="flView" aria-label="${tt('打开的一项', 'The item open')}"></section></div>
    <div class="fl-foot" id="flFoot" role="status" hidden></div><input type="file" id="flPick" multiple hidden tabindex="-1" aria-hidden="true">
    <div class="fl-drop" id="flDrop" hidden><p>${tt('松开，把文件加到这件事里', 'Let go to add the files to this matter')}</p></div></div></div>`);
  const list = $('#flList'), id = route.id;
  list.addEventListener('scroll', () => { if (list.offsetParent) FS.y[id] = list.scrollTop; }, { passive: true });
  flLoad(id, true);
}
// (what names a control across two drawings: what it does and to which item (a form's own button by `data-fl-go`); a
// field by its form and name; a link by where it leads)
const flKey = x => {
  const d = x.dataset || {}, k = Object.keys(d).find(n => /^(fl|mt)[A-Z]/.test(n));
  if (k) return `${k}=${d[k]}`;
  if (x.id) return '#' + x.id;
  if (x.name && x.form) return `${x.form.dataset.flForm || ''}|${x.name}`;
  return x.tagName === 'A' ? `a|${x.getAttribute('href')}` : '';
};
// (a part of the page drawn again: what had the keys has them after, the same field with the same words marked; and
// a list stays where the person had it: the first row in sight before is at the same height after)
function flKeep(box, fn, rows) {
  const act = document.activeElement, at = act && box.contains(act) ? flKey(act) : '', sel = 'button, a, input, select';
  const atN = at ? [...box.querySelectorAll(sel)].filter(x => flKey(x) === at).indexOf(act) : -1;
  const mark = at && act.tagName === 'INPUT' && typeof act.selectionStart === 'number' ? [act.selectionStart, act.selectionEnd] : null;
  const y = box.scrollTop, bb = box.getBoundingClientRect();
  const row = rows && y ? [...box.querySelectorAll(rows)].find(x => { const b = x.getBoundingClientRect(); return b.bottom > bb.top && b.top < bb.bottom; }) : null;
  const rowId = row ? row.dataset.item : null, rowY = row ? row.getBoundingClientRect().top : 0;
  fn();
  box.scrollTop = y;
  if (rowId !== null) { const same = [...box.querySelectorAll(rows)].find(x => x.dataset.item === rowId); if (same) box.scrollTop += same.getBoundingClientRect().top - rowY; }
  if (at) {
    const same = [...box.querySelectorAll(sel)].filter(x => flKey(x) === at), again = same[atN] || same[0];
    if (again) { again.focus({ preventScroll: true }); if (mark && again.setSelectionRange) try { again.setSelectionRange(mark[0], mark[1]); } catch {} }
  }
}
// (STALE: the last reading failed, and what is shown is the one before)
function flHead(v, stale) {
  const r = v.room || {}, n = flCount(r), uping = FS.up > 0;
  return `<div class="t"><a class="up" href="${dkHref(v.id || route.id)}" title="${esc(v.title || '')}">${esc(v.title || tt('一件事', 'A matter'))}</a><h1>${tt('页面和文件', 'Pages and files')}</h1></div>
    <span class="fl-n" title="${esc(tt(`一件事最多 ${r.pages_most || 12} 个页面、${r.files_most || 60} 个文件，一个文件最多 32 MB`, `A matter holds ${r.pages_most || 12} pages and ${r.files_most || 60} files at most, a file 32 MB at most`))}">${n ? `${n}${r.bytes ? ` · ${ovSize(r.bytes)}` : ''}` : tt('还没有', 'none yet')}${uping ? `<i class="up-ing">${tt('正在加文件……', 'Adding files…')}</i>` : ''}${stale ? `<i class="stale">${tt('这次没读到，显示的是上一次读到的', 'Not read this time: this is what was read last')}</i>` : ''}</span>
    <div class="r"><button type="button" class="dk-btn${FS.adding === 'url' ? ' on' : ''}" data-fl-add="url" aria-expanded="${FS.adding === 'url'}">${tt('加网址', 'Add an address')}</button><button type="button" class="dk-btn${FS.adding === 'file' ? ' on' : ''}" data-fl-add="file"${v.folder ? ` aria-expanded="${FS.adding === 'file'}"` : ''}>${tt('加文件', 'Add a file')}</button></div>`;
}
function flAddHtml(v) {
  if (FS.adding === 'url') return `<form class="fl-addf" data-fl-form="url" autocomplete="off"><label class="dk-hide" for="flUrl">${tt('网址', 'Address')}</label><input id="flUrl" name="url" type="url" inputmode="url" spellcheck="false" maxlength="1992" value="${esc(FS.add.url)}" placeholder="${tt('网址，比如 http://localhost:3000', 'An address, as http://localhost:3000')}">
    <label class="dk-hide" for="flUName">${tt('名字', 'Name')}</label><input id="flUName" name="name" class="n" type="text" maxlength="40" spellcheck="false" value="${esc(FS.add.name)}" placeholder="${tt('名字，可以不填', 'A name, if you like')}">
    <button type="submit" class="dk-btn key" data-fl-go="url">${tt('加上', 'Add')}</button><button type="button" class="dk-btn" data-fl-add="">${tt('取消', 'Cancel')}</button></form>`;
  if (FS.adding === 'file') return `<div class="fl-addf file"><button type="button" class="dk-btn key" data-fl-pick>${tt('从电脑上选，复制一份进来', 'Pick from this computer: a copy is kept')}</button>
    <form class="fl-ref" data-fl-form="ref" autocomplete="off"><span class="l">${tt('或者列出这件事文件夹里的一个，不复制：', 'Or list one of this matter’s folder, not copied:')}</span><label class="dk-hide" for="flPath">${tt('文件夹里的路径', 'Path within the folder')}</label><input id="flPath" name="path" type="text" spellcheck="false" maxlength="1000" value="${esc(FS.add.path)}" placeholder="${tt('文件夹里的路径，比如 docs/report.md', 'Path within the folder, as docs/report.md')}">
    <label class="dk-hide" for="flPName">${tt('名字', 'Name')}</label><input id="flPName" name="pname" class="n" type="text" maxlength="40" spellcheck="false" value="${esc(FS.add.pname)}" placeholder="${tt('名字，可以不填', 'A name, if you like')}"><button type="submit" class="dk-btn" data-fl-go="ref">${tt('列出', 'List it')}</button></form>
    <button type="button" class="dk-btn" data-fl-add="">${tt('取消', 'Cancel')}</button></div>`;
  return '';
}
// (the list as it is shown: pages first, then files, each in the deck's order)
const flRows = v => { const xs = (v && v.items) || []; return [...xs.filter(x => x.kind === 'page'), ...xs.filter(x => x.kind !== 'page')]; };
function flRowHtml(id, x) {
  const on = route.item === x.id, nm = flName(x);
  if (FS.edit && FS.edit.id === id && FS.edit.item === x.id) {
    return `<li class="fl-row edit" data-item="${esc(x.id)}"><form class="fl-edit" data-fl-form="edit" autocomplete="off"><label><span>${tt('名字', 'Name')}</span><input name="name" type="text" maxlength="40" spellcheck="false" value="${esc(FS.edit.name)}"></label>
      <label><span>${tt('一句说明', 'One line on it')}</span><input name="note" type="text" maxlength="120" value="${esc(FS.edit.note)}" placeholder="${tt('它是什么，可以不写', 'What it is, if you like')}"></label>
      <span class="b"><button type="submit" class="dk-btn key" data-fl-go="edit">${tt('保存', 'Save')}</button><button type="button" class="dk-btn" data-fl-editx="${esc(x.id)}">${tt('取消', 'Cancel')}</button></span></form></li>`;
  }
  const mv = FS.move && FS.move.id === id && FS.move.item === x.id, where = flWhere(x), meta = [flMeta(x, true), flDriveWord(x)].filter(Boolean).join(' · ');
  const acts = [[`data-fl-pin="${esc(x.id)}"`, x.pin ? tt('取消置顶', 'Unpin') : tt('置顶', 'Pin'), x.pin ? tt('不再放在最前面', 'No longer first') : tt('放在列表最前面', 'Keep it first in the list')],
    [`data-fl-edit="${esc(x.id)}"`, tt('改名', 'Rename'), tt('改名字和说明', 'Change its name and its line')], [`data-fl-move="${esc(x.id)}" aria-expanded="${mv}"`, tt('移到别的事', 'Move'), tt('让它属于另一件事', 'Let it belong to another matter')],
    [`data-fl-drop="${esc(x.id)}"`, tt('移除', 'Remove'), tt('从列表里拿掉，十分钟内可以撤销', 'Take it out of the list; it can be taken back for ten minutes')]];
  return `<li class="fl-row${on ? ' on' : ''}${x.pin ? ' pin' : ''}" data-item="${esc(x.id)}"><i class="sg" aria-hidden="true">${flSign(x)}</i>
    <a class="go" href="${flHref(id, x.id)}"${on ? ' aria-current="true"' : ''} title="${esc(flSay(x))}"><b class="nm">${x.pin ? `<i class="pn" title="${tt('置顶', 'Pinned')}">${KI.pin}</i>` : ''}<span>${esc(nm)}</span></b>${x.note ? `<span class="note">${esc(x.note)}</span>` : ''}</a>
    <div class="ml"><span class="meta" title="${esc(meta)}">${esc(meta)}</span>${where ? `<span class="path" title="${esc(where)}">${esc(where)}</span>` : ''}<span class="acts">${acts.map(([a, l, say]) => `<button type="button" ${a} title="${esc(say)}" aria-label="${esc(`${l}${tt('：', ': ')}${nm}`)}">${l}</button>`).join('')}</span></div>
    ${mv ? flMoveHtml(id, x) : ''}</li>`;
}
function flMoveHtml(id, x) {
  const cards = ((DK.d || {}).cards || []).filter(c => c.id !== id), by = (a, b) => (b.at || 0) - (a.at || 0);
  const opt = c => `<option value="${esc(c.id)}"${FS.move.to === c.id ? ' selected' : ''}>${esc(flCut(c.title, 60))}</option>`;
  const live = cards.filter(c => c.active).sort(by), rest = cards.filter(c => !c.active).sort(by);
  return `<form class="fl-move" data-fl-form="move" autocomplete="off"><label><span>${tt(`把「${esc(flCut(flName(x), 24))}」移到`, `Move “${esc(flCut(flName(x), 24))}” to`)}</span>
    <select name="to"${cards.length ? '' : ' disabled'}>${cards.length ? `<option value="">${tt('选一件事', 'Pick a matter')}</option>${live.length ? `<optgroup label="${tt('在做的', 'Under way')}">${live.map(opt).join('')}</optgroup>` : ''}${rest.length ? `<optgroup label="${tt('其他', 'Others')}">${rest.map(opt).join('')}</optgroup>` : ''}` : `<option>${tt('读取中……', 'Loading…')}</option>`}</select></label>
    <span class="b"><button type="submit" class="dk-btn key" data-fl-go="move">${tt('移过去', 'Move it')}</button><button type="button" class="dk-btn" data-fl-movex="${esc(x.id)}">${tt('取消', 'Cancel')}</button></span></form>`;
}
function flListHtml(id, v) {
  const xs = flRows(v), pages = xs.filter(x => x.kind === 'page'), files = xs.filter(x => x.kind !== 'page');
  const sec = (head, rows, none) => `<h2 class="fl-sh">${head}${rows.length ? `<span>${rows.length}</span>` : ''}</h2>${rows.length ? `<ol class="fl-rows">${rows.map(x => flRowHtml(id, x)).join('')}</ol>` : `<p class="fl-q">${none}</p>`}`;
  return sec(tt('页面', 'Pages'), pages, tt('还没有页面。会话用 amail show 放上来，或者点上面的「加网址」。', 'No pages yet. A session shows one with amail show, or press “Add an address” above.'))
    + sec(tt('文件', 'Files'), files, tt('还没有文件。会话用 amail file 交上来，或者点上面的「加文件」，也可以把文件拖到这一页上。', 'No files yet. A session hands one in with amail file, or press “Add a file” above, or drop files on this page.'));
}
// (the item open: a page as the desk's cards show one; text as text, Markdown by the page's own reading of it, a table
// of plain text as a table, a picture as a picture; anything else as a quiet card that opens or saves it)
function flViewHead(id, x) {
  const where = flWhere(x), dl = x.kind === 'file' && flDrawn(x) && x.there !== false ? `<a class="dk-lnk" href="${esc(flFileUrl(id, x.id))}" download="${esc(x.file || flName(x))}">${tt('下载', 'Download')}</a>` : '';
  return `<div class="fl-vh"><a class="fl-back" href="${flHref(id)}">${FL_BACK}<span>${tt('页面和文件', 'Pages and files')}</span></a>
    <div class="t"><b class="nm" title="${esc(flName(x))}">${esc(flName(x))}</b>${dl}${flSaveHtml(x)}</div>${x.note ? `<p class="note" title="${esc(x.note)}">${esc(x.note)}</p>` : ''}
    <p class="meta"><span title="${esc(flMeta(x, true))}">${esc(flMeta(x, true))}</span>${where ? `<span class="path" title="${esc(x.path)}">${esc(where)}</span>` : ''}</p>${flDriveHtml(id, x)}</div>`;
}
// (what the deck sends for a browser to show as it is; everything else it sends as a download)
const FL_SHOWN = new Set(['text', 'image', 'pdf']);
function flCard(id, x, why, bare) {
  const url = esc(flFileUrl(id, x.id));
  return `<div class="fl-card"><i class="sg" aria-hidden="true">${flSign(x)}</i><b class="nm" title="${esc(x.file || flName(x))}">${esc(x.file || flName(x))}</b>
    <span class="q">${esc([flKind(x), ovSize(x.size || 0)].join(' · '))}</span>${why ? `<p>${why}</p>` : ''}
    ${bare ? '' : `<div class="dk-acts">${FL_SHOWN.has(x.type) ? `<a class="dk-btn" href="${url}" target="_blank" rel="noopener noreferrer">${tt('在新窗口打开', 'Open in a new window')}</a>` : ''}<a class="dk-btn" href="${url}" download="${esc(x.file || flName(x))}">${tt('下载', 'Download')}</a></div>`}</div>`;
}
function flCsv(text, sep) {
  const rows = [];
  let row = [], cell = '', q = false;
  for (let i = 0; i < text.length && rows.length <= FL_ROWS_MOST; i++) {
    const ch = text[i];
    if (q) { if (ch === '"') { if (text[i + 1] === '"') { cell += '"'; i++; } else q = false; } else cell += ch; }
    else if (ch === '"' && cell === '') q = true;
    else if (ch === sep) { row.push(cell); cell = ''; }
    else if (ch === '\n' || ch === '\r') { if (ch === '\r' && text[i + 1] === '\n') i++; row.push(cell); rows.push(row); row = []; cell = ''; }
    else cell += ch;
  }
  if (cell !== '' || row.length) { row.push(cell); rows.push(row); }
  return rows;
}
function flTextHtml(x, text) {
  if (flIsMd(x)) return `<div class="fl-md">${md(text)}</div>`;
  if (flIsCsv(x)) {
    const rows = flCsv(text, /\.tsv$/i.test(x.file || '') ? '\t' : ','), head = rows[0] || [], body = rows.slice(1, FL_ROWS_MOST + 1), w = Math.max(1, ...rows.map(r => r.length));
    const cells = (r, tag) => Array.from({ length: w }, (_, i) => `<${tag}>${esc(r[i] || '')}</${tag}>`).join('');
    return `<div class="fl-tblw"><table class="fl-tbl"><thead><tr>${cells(head, 'th')}</tr></thead><tbody>${body.map(r => `<tr>${cells(r, 'td')}</tr>`).join('')}</tbody></table></div>${rows.length > FL_ROWS_MOST ? `<p class="fl-q">${tt(`只显示了前 ${FL_ROWS_MOST} 行。`, `Only the first ${FL_ROWS_MOST} rows are shown.`)}</p>` : ''}`;
  }
  return `<pre class="fl-pre">${esc(text)}</pre>`;
}
function flBodyHtml(id, x) {
  if (x.kind === 'page') return '';
  // (what the list says comes first: a file that is gone, or grown past what is read, is not drawn from what was read of it before)
  if (x.where === 'folder' && x.there === false) return flCard(id, x, tt('这个文件已经不在文件夹里了。', 'This file is no longer in the folder.'), true);
  if ((x.size || 0) > FL_FILE_MOST) return flCard(id, x, tt('它现在超过 32 MB，这里读不了。', 'It is over 32 MB now and cannot be read here.'), true);
  const k = flVer(id, x), gone = tt('这个文件现在读不到了：它可能已经不在文件夹里了。', 'This file cannot be read now: it may be gone from the folder.');
  // (a picture's address carries its version: one given again, or changed in the folder, is asked for anew, and not
  // drawn from the one the window has)
  if (x.type === 'image') return FS.bad.has(k) ? flCard(id, x, x.where === 'folder' ? gone : tt('这张图片打不开。', 'This picture cannot be shown.')) : `<div class="fl-pic"><img class="fl-img" data-k="${esc(k)}" src="${esc(flFileUrl(id, x.id, x.version || x.changed || x.at || 0))}" alt="${esc(flName(x))}"></div>`;
  if (!flDrawn(x)) return flCard(id, x, x.type === 'html' ? tt('网页文件不在这里打开。', 'A page of HTML is not opened here.') : '');
  if ((x.size || 0) > FL_TEXT_MOST) return flCard(id, x, tt(`它有 ${ovSize(x.size)}，太长，不在这里显示。`, `It is ${ovSize(x.size)}, too long to be shown here.`));
  const t = FS.txt[k];
  if (!t || t.busy) { if (!t) flText(id, x); return `<div class="dk-wait">${tt('读取中……', 'Loading…')}</div>`; }
  // (the deck's own words first; what the deck says is not there offers nothing that leads to it)
  if (t.text === undefined) { return flCard(id, x, t.why ? esc(t.why) : t.gone ? (x.where === 'folder' ? gone : tt('这个文件读不到了。', 'This file cannot be read.')) : tt('这个文件这次没读到，过一会儿会再读。', 'This file could not be read this time; it is read again shortly.'), !!t.gone); }
  return flTextHtml(x, t.text);
}
// (the head of an item that is not in the list any more)
const flGoneHead = id => `<div class="fl-vh"><a class="fl-back" href="${flHref(id)}">${FL_BACK}<span>${tt('页面和文件', 'Pages and files')}</span></a><div class="t"><b class="nm">${tt('不在了', 'Gone')}</b></div></div>`;
function flFoot() {
  const now = Date.now(), g = FS.gone.filter(x => (x.id === route.id) && now - x.at < FL_UNDO).pop();
  if (!g) return '';
  const nm = `<b>「${esc(g.name)}」</b>`, whole = g.how === 'move' ? tt(`「${g.name}」移到了「${g.toTitle || '另一件事'}」。`, `“${g.name}” was moved to “${g.toTitle || 'another matter'}”.`) : tt(`移除了「${g.name}」。`, `Removed “${g.name}”.`);
  return `<span class="say" title="${esc(whole)}">${g.how === 'move' ? tt(`${nm}移到了「${esc(g.toTitle || '另一件事')}」。`, `${nm} was moved to “${esc(g.toTitle || 'another matter')}”.`) : tt(`移除了${nm}。`, `Removed ${nm}.`)}</span>
    <button type="button" class="dk-btn" data-fl-back>${tt('撤销', 'Undo')}</button><button type="button" class="fl-x" data-fl-footx title="${tt('不用了', 'Never mind')}" aria-label="${tt('不用了', 'Never mind')}">${KI.x}</button>`;
}
function flDraw() {
  dkLoad();
  const el = $('#fl');
  if (!el) return;
  const id = route.id, c = flState(id), v = c.v;
  flLoad(id);
  if (!v) {
    draw('fl-wait', [id, c.none, c.err, LANG], () => {
      $('#flHead').innerHTML = `<div class="t"><a class="up" href="${dkHref(id)}">${tt('这件事', 'The matter')}</a><h1>${tt('页面和文件', 'Pages and files')}</h1></div>`;
      $('#flList').innerHTML = `<div class="dk-wait">${c.none ? tt('没有这件事了。', 'This matter is gone.') : c.err ? tt('这次没读到，过几秒再读一次。', 'Not read this time; read again in a few seconds.') : tt('读取中……', 'Loading…')}</div>`;
    });
    return;
  }
  // (merged into another: its address)
  if (v.id && v.id !== id) return location.replace(location.hash.replace(encodeURIComponent(id), encodeURIComponent(v.id)));
  // (two panes and nothing asked for: the first of the list is open, so that the wide pane is never empty; in one pane
  // the list is what is shown)
  if (!route.item && (v.items || []).length && !FS.adding && matchMedia('(min-width: 901px)').matches) return location.replace(flHref(id, flFirst(v).id));
  if ((v.items || []).some(flSaving)) flSoon(id);
  const x = route.item ? (v.items || []).find(y => y.id === route.item) : null, had = el.classList.contains('has-item');
  el.classList.toggle('has-item', !!route.item);
  draw('fl-head', [v.title, v.id, v.room, v.folder, FS.adding, FS.up > 0, !!c.err, LANG], () => flKeep($('#flHead'), () => { $('#flHead').innerHTML = flHead(v, !!c.err); }));
  draw('fl-add', [FS.adding, v.folder, LANG], () => flKeep($('#flAdd'), () => { const a = $('#flAdd'); a.innerHTML = flAddHtml(v); a.hidden = !a.innerHTML; }));
  const list = $('#flList');
  draw('fl-list', [id, v.items, FS.over, route.item, FS.edit && [FS.edit.id, FS.edit.item], FS.move && [FS.move.id, FS.move.item, FS.move.to, ((DK.d || {}).cards || []).length], ovDayN(Date.now() / 1000), LANG], () => flKeep(list, () => { list.innerHTML = flListHtml(id, v); }, '.fl-row'));
  // (one pane: back from an item to the list, which is where the person had it)
  if (had && !route.item && FS.y[id] && !list.scrollTop) list.scrollTop = FS.y[id];
  // (what the person did leaves the keys where they go on, unless they write somewhere by the time it is answered)
  if (FS.focus) {
    const f = document.querySelector(FS.focus), on = document.activeElement;
    FS.focus = '';
    if (f && !(on && /^(INPUT|TEXTAREA|SELECT|IFRAME)$/.test(on.tagName))) f.focus({ preventScroll: true });
  }
  // (the item open: its place is made anew only when another is opened, so that a page in it is never loaded again by
  // a drawing; its head and, for a file, what it holds are drawn again when they change)
  const view = $('#flView'), today = ovDayN(Date.now() / 1000), vkey = route.item ? `${id}|${route.item}|${x ? x.kind : '-'}` : `none|${!!(v.items || []).length}|${LANG}`;
  if (view.dataset.k !== vkey) {
    view.dataset.k = vkey;
    view.innerHTML = !route.item ? `<div class="fl-none"><p>${(v.items || []).length ? tt('选左边的一项，在这里打开。', 'Pick one on the left to open it here.') : tt('这里会显示打开的那一项。', 'The item opened is shown here.')}</p></div>`
      : `<div id="flVH"></div><div class="fl-vb${x && x.kind === 'page' ? ' pg' : ''}" id="flVB"></div>`;
    delete sig['fl-vh']; delete sig['fl-vb'];
  }
  const vh = $('#flVH'), vb = $('#flVB');
  if (vh) draw('fl-vh', [x && [x.name, x.note, x.kind, x.type, x.size, x.by, x.at, x.where, x.path, x.ask, x.file, x.there, x.drive, FS.as[x.id], FS.over[x.id], ((flDrive(x).job || {}).stand === 'unlinked' && DKX.reach('google drive', 1)) || 0], today, LANG], () => flKeep(vh, () => { vh.innerHTML = x ? flViewHead(id, x) : flGoneHead(id); }));
  // (a page: mounted as the desk's cards mount one, which asks its own way whether it can be shown, and is drawn
  // again only when that changes)
  if (vb && x && x.kind === 'page') {
    if (x.url) {
      const ask = x.ask ? dkAskHtml(x.url, x.by === 'you' ? '' : x.by, `data-fl-ok="${esc(x.name || '')}"`) : '';
      dkWebMount(vb, x.url, x.ask ? '' : `<a class="dk-btn fl-point" href="${dkHref(id)}/product" data-fl-point="${esc(x.name || '')}" title="${tt('在产品页上指着页面说，评论交给会话', 'On the product page: point at the page and remark; remarks go to its session')}">${tt('指着说', 'Point and say')}</a>`, '', ask);
    }
  } else if (vb) {
    const k = x ? flVer(id, x) : '', t = FS.txt[k];
    if (t && t.late && !t.busy) flText(id, x);
    draw('fl-vb', [k, x && [x.type, x.file, x.where, x.there], t && [t.busy, t.text !== undefined, t.gone, t.why, t.late, t.at], FS.bad.has(k), LANG], () => {
      const top = vb.scrollTop;
      flKeep(vb, () => { vb.innerHTML = x ? flBodyHtml(id, x) : `<div class="fl-none"><p>${tt('这一项已经不在这件事里了：可能被移除了，或者移到了别的事。', 'This item is no longer in this matter: it may have been removed, or moved to another.')}</p></div>`; });
      vb.scrollTop = top;
    });
  }
  draw('fl-foot', [id, FS.gone.filter(g => g.id === id && Date.now() - g.at < FL_UNDO).map(g => [g.item, g.how]), LANG], () => flKeep($('#flFoot'), () => { const f = $('#flFoot'); f.innerHTML = flFoot(); f.hidden = !f.innerHTML; }));
}

// ---------- what the person does ----------
const flOn = () => route.name === 'files' && !!$('#fl');
document.addEventListener('click', e => {
  if (!e.target.closest || !dkOn()) return;
  const q = s => e.target.closest(s);
  let b;
  // (the way to the product page with this page picked, where remarks are made on it)
  if ((b = q('[data-fl-point]'))) { dkProdPick(dkProdState(route.id), b.dataset.flPoint); return; }
  if ((b = q('[data-fl-ok]'))) {
    const id = route.id;
    b.disabled = true;
    flAct({ do: 'product_ok', id, name: b.dataset.flOk }, true).then(j => { b.disabled = false; if (j.ok) flTake(id, v => { const y = v.items.find(z => z.id === 'p:' + b.dataset.flOk); if (y) y.ask = false; }); dkLoadProd(id, true); render(); });
    return;
  }
  if (!flOn()) return;
  const id = route.id;
  if ((b = q('[data-fl-add]'))) {
    const to = b.dataset.flAdd;
    // (a matter with no folder takes files only from this computer: the picker opens at once)
    if (to === 'file' && !(flState(id).v || {}).folder) { FS.adding = ''; render(); const p = $('#flPick'); if (p) p.click(); return; }
    FS.adding = FS.adding === to ? '' : to; render();
    const f = $(FS.adding === 'url' ? '#flUrl' : FS.adding === 'file' ? '[data-fl-pick]' : `[data-fl-add="${to || 'url'}"]`);
    if (f) f.focus();
    return;
  }
  if (q('[data-fl-pick]')) { const p = $('#flPick'); if (p) p.click(); return; }
  if ((b = q('[data-fl-pin]'))) { flPin(id, b.dataset.flPin); return; }
  if ((b = q('[data-fl-edit]'))) {
    const x = ((flState(id).v || {}).items || []).find(y => y.id === b.dataset.flEdit);
    if (!x) return;
    FS.edit = { id, item: x.id, name: x.name || '', note: x.note || '' }; FS.move = null; render();
    const f = $('.fl-edit input[name="name"]');
    if (f) { f.focus(); f.select(); }
    return;
  }
  if ((b = q('[data-fl-editx]'))) { FS.edit = null; FS.focus = `[data-fl-edit="${CSS.escape(b.dataset.flEditx)}"]`; render(); return; }
  if ((b = q('[data-fl-move]'))) {
    const item = b.dataset.flMove;
    FS.move = FS.move && FS.move.item === item ? null : { id, item, to: '' }; FS.edit = null; render();
    const f = FS.move && $('.fl-move select');
    if (f) f.focus();
    return;
  }
  if ((b = q('[data-fl-movex]'))) { FS.move = null; FS.focus = `[data-fl-move="${CSS.escape(b.dataset.flMovex)}"]`; render(); return; }
  if ((b = q('[data-fl-drop]'))) { flDrop(id, b.dataset.flDrop); return; }
  if ((b = q('[data-fl-drive]'))) { if (b.getAttribute('aria-disabled') !== 'true') flSave(id, b.dataset.flDrive, b.dataset.as || '', b.dataset.of || '', b.dataset.agreed || ''); return; }
  if ((b = q('[data-fl-driveoff]'))) { flSaveOff(id, b.dataset.flDriveoff, b.dataset.job || ''); return; }
  if ((b = q('[data-fl-copy]'))) { const link = b.dataset.flCopy; toClipboard(link).then(ok => (ok ? toast(tt('链接复制好了', 'The link is copied')) : copyAsk(link))); return; }
  if (q('[data-fl-back]')) { const g = FS.gone.filter(x => x.id === id && Date.now() - x.at < FL_UNDO).pop(); if (g) flBack(g); return; }
  if (q('[data-fl-footx]')) { FS.gone = FS.gone.filter(x => x.id !== id); render(); return; }
});
document.addEventListener('submit', e => {
  const f = e.target, k = f.dataset && f.dataset.flForm;
  if (!k || !flOn()) return;
  e.preventDefault();
  const id = route.id;
  if (k === 'url') flAddPage(id);
  else if (k === 'ref') flAddRef(id);
  else if (k === 'edit' && FS.edit) flRename(id, FS.edit.item, FS.edit.name, FS.edit.note);
  else if (k === 'move' && FS.move) { if (FS.move.to) flMove(id, FS.move.item, FS.move.to); else toast(tt('先选一件事。', 'Pick a matter first.'), false); }
});
// (what is typed or picked is kept as it is typed: a drawing of the page meanwhile puts it back as it was)
document.addEventListener('input', e => {
  const f = e.target.form, k = f && f.dataset && f.dataset.flForm;
  if (!k) return;
  const n = e.target.name;
  if (k === 'url' && (n === 'url' || n === 'name')) FS.add[n] = e.target.value;
  else if (k === 'ref' && (n === 'path' || n === 'pname')) FS.add[n] = e.target.value;
  else if (k === 'edit' && FS.edit && (n === 'name' || n === 'note')) FS.edit[n] = e.target.value;
});
document.addEventListener('change', e => {
  if (e.target.id === 'flPick' && flOn()) { const files = [...e.target.files]; e.target.value = ''; flUpload(route.id, files); return; }
  if (e.target.id === 'flAs' && flOn()) { flPick(route.id, e.target.dataset.flAs, e.target.value); return; }
  const f = e.target.form;
  if (f && f.dataset.flForm === 'move' && FS.move) { FS.move.to = e.target.value; render(); }
});
document.addEventListener('keydown', e => {
  if (e.key !== 'Escape' || !flOn() || e.isComposing) return;
  const f = e.target.closest && e.target.closest('[data-fl-form]');
  if (!f) return;
  e.preventDefault(); e.stopPropagation();
  const k = f.dataset.flForm;
  if (k === 'edit' && FS.edit) { FS.focus = `[data-fl-edit="${CSS.escape(FS.edit.item)}"]`; FS.edit = null; }
  else if (k === 'move' && FS.move) { FS.focus = `[data-fl-move="${CSS.escape(FS.move.item)}"]`; FS.move = null; }
  else if (k === 'url' || k === 'ref') { FS.focus = `[data-fl-add="${k === 'url' ? 'url' : 'file'}"]`; FS.adding = ''; }
  render();
}, true);
// (a picture that cannot be shown: said in its place, once for that version of it)
document.addEventListener('error', e => { const t = e.target; if (t && t.classList && t.classList.contains('fl-img')) { FS.bad.add(t.dataset.k); if (flOn()) render(); } }, true);
// (files dropped anywhere on the page are put here)
const flDragged = e => !!(e.dataTransfer && [...(e.dataTransfer.types || [])].includes('Files'));
const flDragShow = on => { const d = $('#flDrop'); if (d) d.hidden = !on; };
document.addEventListener('dragover', e => { if (!flOn() || !flDragged(e)) return; e.preventDefault(); e.dataTransfer.dropEffect = 'copy'; flDragShow(true); });
document.addEventListener('dragleave', e => { if (flOn() && !e.relatedTarget) flDragShow(false); });
document.addEventListener('drop', e => { if (!flOn() || !flDragged(e)) return; e.preventDefault(); flDragShow(false); flUpload(route.id, [...e.dataTransfer.files]); });

// ---------- in the frame ----------
window.build = function () {
  FS2.build();
  if (route.name === 'files') flBuild();
};
window.render = function () {
  FS2.render();
  if (S && route.name === 'files') flDraw();
};
// (the bar's words for where this is: the matter's name)
window.dkCrumb = function () {
  if (route.name !== 'files') return FS2.crumb();
  const v = flState(route.id).v, c = dkMatter(route.id);
  return `${(v && v.title) || (c && c.title) || tt('一件事', 'A matter')} · ${tt('页面和文件', 'Pages and files')}`;
};
// (opened at this page: the scripts before this one read the address as they know it, so it is read again)
if (/^#\/m\/[^/]+\/files(\/|$)/.test(location.hash)) { for (const k in sig) delete sig[k]; route = parseRoute(); build(); render(); }
