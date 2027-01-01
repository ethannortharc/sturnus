// What a conversation holds that is more than words, and the files it names (docs/design/briefs/75). One table, SHOW: a row
// for each kind of thing there is to show. A row says how its kind is recognised, and draws it:
//
//   shKind({
//     id: 'mermaid', name: ['图', 'Diagram'],
//     fence: ['mermaid'],         the word behind the marks of a block of code
//     mark: ['visualize'],        a name in Codex's private marks
//     dir: ['code-comment'],      a directive, `::name{…}`
//     tool: ['Artifact', /…$/],   a step, by the name of its tool
//     ext: ['mmd'],               a file, by the end of its name
//     draw(el, it) {…}            into the conversation; may take its time (a promise)
//     view(el, it) {…}            into the panel beside it, where that is not the same
//     both: true                  has its source to look at as well
//   });
//
// What is to be shown stands in a PLACE, `<x-show kind="fence" data-lang="mermaid">the source</x-show>`, made by md.js or by any
// other script. It begins by itself as it comes near what is in sight, and holds its source until its kind has drawn it;
// where there is no kind for it, or drawing fails, the source is what one sees. A plugin adds a kind from its own script.
'use strict';

const SHOW = { rows: [], by: { fence: new Map(), mark: new Map(), dir: new Map(), tool: new Map(), ext: new Map() }, tools: [], from: {}, libs: new Map(), one: null, back: [], turn: 0 };  // (TURN: how often the conversation that is shown has gone on)
function shKind(row) {
  SHOW.rows.push(row);
  for (const by of Object.keys(SHOW.by)) for (const name of row[by] || []) if (name instanceof RegExp) SHOW.tools.push([name, row]); else SHOW.by[by].set(name, row);
  if (SHOW.on) for (const el of document.querySelectorAll('x-show')) if (el.shRow === null) { el.shRow = undefined; shSee(el); }  // (one that a plugin brings later: what waited for it)
  return row;
}
const shRow = (by, name) => SHOW.by[by].get(name) || (by === 'tool' && (SHOW.tools.find(([re]) => re.test(name)) || [])[1]) || null;
const shKnows = (by, name) => !!shRow(by, name);
const shName = row => tt(...row.name);

// ---------- a thing to look at: words, a file a conversation or a project names, an entry of an archive ----------
const shExt = name => { const n = String(name || '').toLowerCase().replace(/^.*\//, ''); return /\.tar\.(gz|bz2|xz|zst)$/.test(n) ? 'tar.' + n.split('.').pop() : /^\.?[^.]+$/.test(n) ? n.replace(/^\./, '') : n.split('.').pop(); };  // (`Makefile` and `.gitignore` are named by the whole of it)
const shBytes = n => ovSize(n || 0);
const SH_WORDS = 2 << 20;  // (as much of a file of words as is read)
class ShThing {
  constructor(o) {
    Object.assign(this, { from: '', path: '', name: '', line: '', raw: null, data: null, ok: false }, o);
    if (!this.name && this.path) this.name = shPlain(this.path).replace(/\/+$/, '').split('/').pop();
    if (this.ext === undefined) this.ext = shExt(this.name);
  }
  // (whether it is there to be asked for: words are here already, and an entry of an archive has its own way to be READ)
  get there() { return this.data !== null || this.raw !== null || !!this.read || !!this.url(); }
  url(more) {
    if (this.at) return this.at;
    const [kind, ...of] = this.from.split(':'), src = SHOW.from[kind];
    return src && this.path ? src.file(of, this.path, { ...(this.ok ? { ok: 1 } : {}), ...(this.beside ? { beside: this.beside } : {}), ...more }) : '';
  }
  // the first MOST bytes of it: {bytes, size: of the whole, cut}
  async part(most) {
    if (this.data === null && this.raw !== null) this.data = new TextEncoder().encode(this.raw);
    if (this.data === null && this.read) this.data = await this.read();
    if (this.data !== null) return { bytes: this.data.subarray(0, most), size: this.data.length, cut: this.data.length > most };
    const url = this.url();
    if (!url) throw new Error(tt('这里不知道它在哪', 'It is not known here where this is'));
    for (let times = 0; times < 4; times++) {
      const p = await shParts(url, most);
      if (!p) continue;  // (written anew between two parts of it: from the beginning, for they belong together)
      this.size = p.size;
      if (p.size === p.bytes.length) this.data = p.bytes;  // (the whole of it: not asked for again)
      return { bytes: p.bytes.subarray(0, most), size: p.size, cut: p.size > Math.min(p.bytes.length, most) };
    }
    throw Object.assign(new Error(tt('这个文件正在改写，等它写完再看', 'This file is being written: look at it when that is done')), { status: 0 });
  }
  // an address to play it or to draw it from, by EL: its own; or where a file is only given whole, one of what was read
  async src(el, most) {
    const own = SHOW.from[this.from.split(':')[0]];
    return this.url() && !(own && own.whole) ? this.url() : (this.made = shBlob(el, await this.bytes(most), SH_PART[this.ext] || ''));  // (MADE: where it is while it is shown)
  }
  async bytes(most = 96 << 20) {
    const p = await this.part(most);
    if (p.cut) throw new Error(tt(`它有 ${shBytes(p.size)}，太大，不在这里显示`, `It is ${shBytes(p.size)}, too large to be shown here`));
    return p.bytes;
  }
  // its words: {text, size, cut}
  async words(most = SH_WORDS) {
    if (this.raw !== null) return { text: this.raw, size: this.raw.length, cut: false, most };
    const p = await this.part(most);
    return { text: shText(p.bytes), size: p.size, cut: p.cut, most };
  }
  async text() { return (await this.words()).text; }
  step() { const [kind, ...of] = this.from.split(':'), src = SHOW.from[kind]; return src && src.step ? src.step(of) : Promise.reject(new Error(tt('读不到这一步', 'This step cannot be read'))); }
}
// (asks the service for URL and reads all it says: {status, ok, head: a line of its head, bytes}. What never comes, or breaks
// off, is no connection, status 0: it may be there the next time. Half a minute without a word is long enough)
async function shAsk(url, headers) {
  const ctl = new AbortController(), out = [];
  let t = 0;
  const wind = () => { clearTimeout(t); t = setTimeout(() => ctl.abort(), 30000); };
  wind();
  try {
    const r = await fetch(url, { cache: 'no-store', signal: ctl.signal, ...(headers ? { headers } : {}) }), body = r.body && r.body.getReader && r.body.getReader();
    if (body) for (let x; !(x = await body.read()).done;) { wind(); out.push(x.value); } else out.push(new Uint8Array(await r.arrayBuffer()));
    return { status: r.status, ok: r.ok, head: k => r.headers.get(k) || '', bytes: shJoin(out) };
  } catch (e) { throw Object.assign(new Error(tt('没连上服务', 'The service could not be reached')), { status: 0 }); } finally { clearTimeout(t); }
}
const shJoin = all => { if (all.length === 1) return all[0]; const b = new Uint8Array(all.reduce((n, x) => n + x.length, 0)); let n = 0; for (const x of all) { b.set(x, n); n += x.length; } return b; };
const shJson = bytes => { try { return JSON.parse(new TextDecoder().decode(bytes)) || {}; } catch (e) { return {}; } };
// (the first MOST bytes at URL, in as many parts as the service gives them in: {bytes, size: of the whole}. Null when one
// part is not of the same file as those before it)
async function shParts(url, most) {
  const out = [];
  let have = 0, size = 0, tag = '';
  do {
    const r = await shAsk(url, { Range: `bytes=${have}-${most - 1}` });
    if (r.status === 416) { if (have) return null; break; }  // (an empty file has no first byte; one that was longer a moment ago is another)
    if (!r.ok) { const j = shJson(r.bytes); throw Object.assign(new Error(j.msg || tt('读不到这个文件', 'This file cannot be read')), { why: j.why || '', status: r.status }); }
    const at = r.status === 206 ? /^bytes (\d+)-\d+\/(\d+)$/.exec(r.head('Content-Range')) : null, whole = at ? +at[2] : r.bytes.length;
    if (have && (!at || +at[1] !== have || whole !== size || r.head('ETag') !== tag)) return null;
    size = whole; tag = r.head('ETag');
    out.push(r.bytes); have += r.bytes.length;
    if (!r.bytes.length || !at) break;
  } while (have < Math.min(size, most));
  return { bytes: shJoin(out), size };
}
const shPlain = path => { try { return decodeURIComponent(path); } catch (e) { return path; } };
// (words as they are written here: UTF-8, or by their first two bytes UTF-16, or else what Chinese Windows writes)
function shText(b) {
  if (b[0] === 0xff && b[1] === 0xfe) return new TextDecoder('utf-16le').decode(b);
  if (b[0] === 0xfe && b[1] === 0xff) return new TextDecoder('utf-16be').decode(b);
  try { return new TextDecoder('utf-8', { fatal: true }).decode(b, { stream: true }); } catch (e) { /* not that */ }
  try { return new TextDecoder('gb18030', { fatal: true }).decode(b, { stream: true }); } catch (e) { return new TextDecoder('utf-8').decode(b); }
}
const shIsWords = b => { for (let i = 0; i < Math.min(b.length, 8192); i++) if (b[i] === 0 || (b[i] < 9 && b[i] > 0)) return b[0] === 0xff || b[0] === 0xfe; return true; };
// (what is said in a session of the record, and the files its words name)
const shQuery = q => Object.entries(q).filter(([, v]) => v !== '' && v != null).map(([k, v]) => `${k}=${encodeURIComponent(v)}`).join('&');
SHOW.from.said = {
  file: ([kept, seg, n], path, more) => `/api/shown?${shQuery({ kept, seg, n, path, ...more })}`,
  async step([kept, seg, n]) {
    const r = await shAsk(`/api/step?${shQuery({ kept, seg, n })}`), j = shJson(r.bytes);
    if (!j.ok) throw Object.assign(new Error(j.msg || tt('读不到这一步', 'This step cannot be read')), { status: r.status });
    return j;
  },
};
const shFrom = el => { const at = el.closest && el.closest('[data-from]'); return at ? at.dataset.from : ''; };
// (what a page in it notes for itself is kept under: whose words these are, and when they were said. In a record that was read
// anew another may stand in the same place)
const shKey = (el, from) => { const at = from && el.closest('[data-when]'); return at ? `${from}@${at.dataset.when}` : from; };
// (EL holds what file IT says: the files that text names are looked for from there)
const shHome = (el, it) => { el.dataset.from = it.from; if (it.path) el.dataset.beside = it.path; if (it.near) el.shNear = it.near; };
// (a path within a file that is shown, a README's picture: from that file's folder, and by leave of that file; out of the
// archive the file came from, where it lies in one)
function shBeside(el, path) {
  const at = el.closest && el.closest('[data-beside]'), by = at && at.dataset.beside;
  if (!by) return { path };
  if (/^(?:\/|~\/)/.test(path)) return { path, beside: by };
  const parts = by.split('/').slice(0, -1);
  for (const x of path.split('/')) if (x === '..') parts.pop(); else if (x && x !== '.') parts.push(x);
  const to = parts.join('/') || '/', here = at.shNear && (at.shNear(to) || at.shNear(shPlain(to)));
  return here || (at.shNear ? { path: '', name: shPlain(to).split('/').pop() } : { path: to, beside: by });
}

// ---------- a library of web/vendor, when something first asks for it ----------
function shLib(file) {
  if (!SHOW.libs.has(file)) {
    SHOW.libs.set(file, new Promise((ok, bad) => {
      const css = file.endsWith('.css'), el = document.createElement(css ? 'link' : 'script');
      if (css) { el.rel = 'stylesheet'; el.href = file; } else el.src = file;
      el.onload = () => { SHOW.libs.set(file, true); ok(); };
      el.onerror = () => { SHOW.libs.delete(file); el.remove(); bad(Object.assign(new Error(tt('没连上服务', 'The service could not be reached')), { status: 0 })); };
      document.head.appendChild(el);
    }));
  }
  const p = SHOW.libs.get(file);
  return p === true ? null : p;  // (null: it is here, and nobody has to wait)
}

// ---------- places ----------
const shSoon = typeof IntersectionObserver === 'function' ? new IntersectionObserver(all => { for (const x of all) if (x.isIntersecting) { shSoon.unobserve(x.target); shBegin(x.target); } }, { rootMargin: '900px 0px', scrollMargin: '900px 0px' }) : null;
const shSee = el => { if (shSoon) shSoon.observe(el); else shBegin(el); };
function shStart() {  // (kinds.js, once its rows are in the table)
  SHOW.on = true;
  if (typeof customElements === 'undefined') return;
  customElements.define('x-show', class extends HTMLElement {
    connectedCallback() { if (this.shRow === undefined) shSee(this); }
    disconnectedCallback() { if (shSoon) shSoon.unobserve(this); }
  });
}
// (what a place is for: [its row, the thing])
function shOf(el) {
  const d = el.dataset, kind = el.getAttribute('kind'), from = shFrom(el), key = shKey(el, from), raw = el.textContent, it = o => new ShThing({ from, key, kind, ...o });
  if (kind === 'fence') return [shRow('fence', d.lang || '') || shRow('fence', ''), it({ raw, ext: d.lang || '' })];
  if (kind === 'math') return [shRow('fence', 'math'), it({ raw, ext: 'math', wide: !!d.wide })];
  if (kind === 'mark' || kind === 'dir') {
    let arg = d.arg || '';
    try { arg = JSON.parse(arg); } catch (e) { /* words, not a list of names */ }
    return [shRow(kind, d.name), it({ raw, ext: '', arg, label: d.label || '', named: d.name })];
  }
  if (kind === 'step') return [shRow('tool', d.name) || SHOW.step, it({ ext: '', named: d.name })];
  if (kind === 'media') {
    const src = d.src || '';
    if (/^data:/i.test(src)) return [shRow('ext', 'png'), it({ at: src, name: d.alt || '', ext: 'png', alt: d.alt, title: d.title })];
    if (/^https?:/i.test(src)) return [shRow('mark', 'far'), it({ far: src, name: d.alt || '', ext: shExt(src.replace(/[?#].*$/, '')), alt: d.alt, title: d.title })];
    const file = it({ ...shBeside(el, src), alt: d.alt, title: d.title });
    return [file.there ? shRow('ext', file.ext) || shRow('mark', 'file') : null, file];
  }
  return [null, it({ raw })];
}
function shBegin(el, now) {
  if (el.shRow !== undefined) return undefined;
  [el.shRow, el.shIt] = shOf(el);
  if (!el.shRow) return undefined;
  el.shIt.row = el.shRow;
  return shDraw(el, now);
}
// (its source stays in sight until what is drawn is there; what fails says so under it, and can be tried again. A kind that
// gives `false` has nothing new to show: all stays as it was. NOW: whoever asks looks after the place on the page when it is
// done)
function shDraw(el, now) {
  const row = el.shRow, it = el.shIt, was = [...el.childNodes], box = document.createElement(row.inline ? 'span' : 'div'), n = (el.shN = (el.shN || 0) + 1), turn = SHOW.turn, file = it.file;
  el.shBusy = true;
  // (this one is done. The conversation went on meanwhile: of what still waits it may know more by now)
  const over = () => { el.shBusy = false; if (!el.shWaits || !shMay(el)) return; if (turn !== SHOW.turn) shDraw(el); else shLater(el); };
  // (its height is asked for before the source goes: Safari can lay a page out while its styles are half done, with the
  // source gone and the box still waiting. It would be shorter for a moment, and one at its end would be moved up)
  const there = (now, done) => {
    if (el.shN !== n) { box.remove(); return; }
    el.shLost = false; el.shTries = 0;
    if (done === false) { box.remove(); over(); return; }
    box.classList.remove('sh-wait'); el.dataset.on = row.id; delete el.dataset.off;
    if (!now) void box.offsetHeight;
    for (const x of was) x.remove();
    if (el.shSrc) shSource(el).catch(() => {});  // (its source was being read: it still is)
    if (it.file && it.file.failed && file && SHOW.one === file) { SHOW.one = it.file; SHV.way = 'look'; shvDraw(); }  // (it is open, large: there too)
    over();
  };
  const bad = e => {
    box.remove();
    if (el.shN !== n) return;
    if ((el.shLost = !!e && e.status === 0 && (el.shTries = (el.shTries || 0) + 1) < 6)) { SHOW.lost = Date.now(); SHOW.watch = SHOW.watch || setInterval(shBack, 1000); }  // (a file that is written all the time: the person's to ask for then)
    if (el.shLost && el.dataset.on && el.shWaits) { over(); return; }  // (what is drawn stays as it is: it is only not known yet what came of its step)
    for (const x of el.querySelectorAll(':scope > .sh-bad')) x.remove();
    el.dataset.off = '1';
    const say = document.createElement('span'), why = (e && e.message) || String(e);
    say.className = 'sh-bad';
    say.innerHTML = e && e.why === 'guarded' ? `<button type="button" class="btn" data-sh="ok">${tt('读这个文件', 'Read this file')}</button> ${esc(why)}` : `${esc(tt(`${shName(row)}没有显示出来：${why}`, `${shName(row)} could not be shown: ${why}`))} <button type="button" class="w" data-sh="again">${tt('再试一次', 'Try again')}</button>`;
    el.appendChild(say);
    over();
  };
  box.className = `sh sh-${row.id} sh-wait`;
  el.classList.toggle('bl', !row.inline);
  el.appendChild(box);
  try {
    const wait = row.draw(box, it, el);
    if (wait && wait.then) return wait.then(done => there(false, done), bad);
    there(now, wait);
  } catch (e) { bad(e); }
  return undefined;
}
// (those of ROOT that had nothing yet, a step whose result was still to come, or, LOST, for which the service was not
// reached: asked for again, whenever the conversation has gone on or the service answers again. One that is just being drawn
// sees to that itself, and what was not reached waits for the service)
function shAgain(root, lost) {
  if (lost) SHOW.lost = 0; else SHOW.turn++;
  for (const el of root.querySelectorAll('x-show')) if (!el.shBusy && (lost ? el.shLost : el.shWaits && shMay(el))) { el.shNext = 0; shDraw(el); }
}
const shMay = el => !el.shLost && !(el.shTries > 5) && el.isConnected;
// (what came of a step may be the last there is, and is no words of the conversation, which then does not go on: it is looked
// for by itself too, after some seconds, then after twice as long each time)
function shLater(el) {
  clearTimeout(el.shT);
  el.shNext = Math.min((el.shNext || 2000) * 2, 300000);
  el.shT = setTimeout(() => { if (!el.shWaits || el.shBusy || !shMay(el)) return; if (document.hidden) { el.shNext /= 2; shLater(el); } else shDraw(el); }, el.shNext);
}
// (the step IT for the place AT, {name, given, text, …}; null where what is drawn there may stay: nothing has come of the
// step still, or, where only a failure would change it, KEEPS, something that is none)
async function shStepOf(it, at, keeps) {
  const n = at.shN, s = await it.step();
  if (at.shN !== n) return null;
  const drawn = at.dataset.on && at.shWaits && !at.dataset.off;
  at.shWaits = s.text == null;
  return drawn && (s.text == null || (keeps && !s.bad)) ? null : s;
}
// (has the service answered since? app.js asks it every other second)
function shBack() {
  if (SHOW.lost && lastOk <= SHOW.lost) return;
  clearInterval(SHOW.watch); SHOW.watch = 0;
  if (SHOW.lost) shAgain(document, true);
}
// (those of ROOT that are in sight now, before the page is painted: nobody sees the source for the moment it takes. Only
// what is at hand and takes no time)
function shNow(root, view) {
  shfGone();
  if (!root || !root.querySelectorAll) return;
  const see = view ? view.getBoundingClientRect() : { top: 0, bottom: window.innerHeight };
  for (const el of root.querySelectorAll('x-show:not([data-on])')) {
    if (el.shRow !== undefined) continue;
    const at = el.getBoundingClientRect();
    if (at.bottom < see.top - 60 || at.top > see.bottom + 60) continue;
    const [row] = shOf(el);
    if (row && row.quick && row.quick()) shBegin(el, true);
  }
}

// ---------- what stands around a thing in the conversation: its name, and what can be done with it ----------
const SHI = {
  big: '<svg viewBox="0 0 16 16"><path d="M9.5 2.8h3.7v3.7M6.5 13.2H2.8V9.5M13 3 9.3 6.7M3 13l3.7-3.7"/></svg>',
  src: '<svg viewBox="0 0 16 16"><path d="M5.8 4.5 2.3 8l3.5 3.5M10.2 4.5 13.7 8l-3.5 3.5"/></svg>',
  copy: '<svg viewBox="0 0 16 16"><rect x="5.4" y="5.4" width="8" height="8" rx="1.8"/><path d="M10.6 5.2V4a1.4 1.4 0 0 0-1.4-1.4H4A1.4 1.4 0 0 0 2.6 4v5.2A1.4 1.4 0 0 0 4 10.6h1.2"/></svg>',
  save: '<svg viewBox="0 0 16 16"><path d="M8 2.6v7.6M4.9 7.4 8 10.4l3.1-3M3 13.2h10"/></svg>',
  win: '<svg viewBox="0 0 16 16"><path d="M9.6 2.8h3.6v3.6M13 3 7.6 8.4M11.6 9.4v2.4a1.4 1.4 0 0 1-1.4 1.4H4.2a1.4 1.4 0 0 1-1.4-1.4V5.8a1.4 1.4 0 0 1 1.4-1.4h2.4"/></svg>',
  shut: '<svg viewBox="0 0 16 16"><path d="m4.2 4.2 7.6 7.6M11.8 4.2l-7.6 7.6"/></svg>',
  again: '<svg viewBox="0 0 16 16"><path d="M13 8a5 5 0 1 1-1.6-3.7M13 2.6v2.8h-2.8"/></svg>',
  put: '<svg viewBox="0 0 16 16"><path d="M13 3.4v3.4a2.4 2.4 0 0 1-2.4 2.4H3.4M6.2 6.2 3.2 9.2l3 3"/></svg>',
  file: '<svg viewBox="0 0 16 16"><path d="M4.4 1.9h4.9l2.8 2.8v8.8a.6.6 0 0 1-.6.6H4.4a.6.6 0 0 1-.6-.6v-11a.6.6 0 0 1 .6-.6Z"/><path d="M9.1 2v2.9H12"/></svg>',
  pic: '<svg viewBox="0 0 16 16"><rect x="2" y="3" width="12" height="10" rx="1.8"/><circle cx="5.6" cy="6.4" r="1.1"/><path d="m2.6 11.8 3.3-3 2.2 1.9 2.4-2.6 3 3"/></svg>',
  play: '<svg viewBox="0 0 16 16"><rect x="2" y="3" width="12" height="10" rx="1.8"/><path d="m6.8 5.9 3.4 2.1-3.4 2.1Z"/></svg>',
  page: '<svg viewBox="0 0 16 16"><rect x="2" y="2.8" width="12" height="10.4" rx="1.8"/><path d="M2 5.8h12M4 4.3h.01M5.6 4.3h.01"/></svg>',
  cells: '<svg viewBox="0 0 16 16"><rect x="2" y="3" width="12" height="10" rx="1.6"/><path d="M2 6.4h12M2 9.7h12M6.2 3v10"/></svg>',
  flow: '<svg viewBox="0 0 16 16"><rect x="5.6" y="1.9" width="4.8" height="3.6" rx="1"/><rect x="1.6" y="10.5" width="4.8" height="3.6" rx="1"/><rect x="9.6" y="10.5" width="4.8" height="3.6" rx="1"/><path d="M8 5.6v2.2M4 10.4V7.8h8v2.6"/></svg>',
  chart: '<svg viewBox="0 0 16 16"><path d="M2.6 13.2h10.8M4.4 10.8V8.2M7.4 10.8V4.4M10.4 10.8V6.6"/></svg>',
};
const SH_ACTS = {
  open: ['big', () => tt('在旁边看大的', 'Open it beside the conversation')], source: ['src', () => tt('看源码', 'Its source')], copy: ['copy', () => tt('复制', 'Copy')], save: ['save', () => tt('下载', 'Download')],
  win: ['win', () => tt('在新窗口打开', 'Open in a window of its own')], again: ['again', () => tt('重新开始', 'Start it anew')], put: ['put', () => tt('把里面的结果放进回复', 'Put what it holds into the reply')],
};
const shActs = acts => acts.map(a => (SH_ACTS[a] ? `<button type="button" data-sh="${a}" title="${esc(SH_ACTS[a][1]())}" aria-label="${esc(SH_ACTS[a][1]())}">${SHI[SH_ACTS[a][0]]}</button>` : a)).join('');
// (writes the box into EL and gives the part the thing itself goes into. BARE: what is in it says itself what it is: its
// name is not written above it, and what can be done with it lies over its corner)
function shBox(el, o) {
  el.innerHTML = `<div class="sh-box${o.cls ? ' ' + o.cls : ''}${o.bare ? ' bare' : ''}"><div class="sh-h">${o.sign || ''}<b title="${esc(o.title || o.name)}">${esc(o.name)}</b>${o.more ? `<span class="q">${esc(o.more)}</span>` : ''}<span class="sh-acts">${shActs(o.acts || [])}</span></div><div class="sh-b"></div></div>`;
  return el.querySelector('.sh-b');
}
// (a file as one line: its sign, its name, how large it is; pressed, it opens)
function shCard(el, it, o) {
  const row = shRow('ext', it.ext);
  el.innerHTML = `<button type="button" class="sh-card" data-sh="open" title="${esc(it.path || it.name)}">${(o && o.sign) || (row && row.sign) || SHI.file}<b>${esc((o && o.name) || it.name)}</b><span class="q">${esc((o && o.more) || [row ? shName(row) : it.ext.toUpperCase(), it.size ? shBytes(it.size) : ''].filter(Boolean).join(' · '))}</span></button>`;
}
// (what a thing is called once it is saved: as its file is, or by its title with the ending of what it is; and what it is said
// to be, so that it opens where it belongs)
const shEnds = { python: 'py', javascript: 'js', typescript: 'ts', rust: 'rs', markdown: 'md', bash: 'sh', zsh: 'sh', shell: 'sh', text: 'txt', plaintext: 'txt', math: 'tex', katex: 'tex', mermaid: 'mmd', '': 'txt' };
function shSaved(it, row) {
  const own = it.path ? shPlain(it.path).replace(/\/+$/, '').split('/').pop() : '', ext = shEnds[it.ext] || it.ext, name = own || (it.name || (row && row.id) || 'file').replace(/[\\/:*?"<>|\s]+/g, ' ').trim();
  return { name: own || shExt(name) === ext ? name : `${name}.${ext}`, type: SH_PART[ext] || SH_TYPE[ext] || '' };
}
const SH_TYPE = { html: 'text/html', htm: 'text/html', csv: 'text/csv', md: 'text/markdown', txt: 'text/plain', pdf: 'application/pdf' };
const shKeep = async (row, it, el, most) => { if (row && row.save && !it.path) return row.save(it, el); return { ...shSaved(it, row), bytes: await it.bytes(most) }; };
// (which file IT is, to be asked about: a path, an address, or the words themselves)
const shWhich = it => [it.from, it.in, it.path, ...(it.path ? [] : [it.name, it.raw])].join('\n');
function shSave(name, bytes, type, asked) {
  const url = URL.createObjectURL(new Blob([bytes], { type: type || 'application/octet-stream' })), a = document.createElement('a');
  a.href = url; a.download = name || 'file'; if (asked) a.dataset.asked = '1';
  document.body.appendChild(a); a.click(); a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 60000);
}
const shCopy = async text => { const ok = await toClipboard(text); toast(ok ? t('已复制到剪贴板') : t('浏览器没让网页直接写剪贴板'), !!ok); };
const SH_DO = {
  open: el => shOpen(el.shIt, el),
  source: el => { el.shSrc = !el.shSrc; shSource(el); },
  copy: async el => shCopy(await (el.shRow.copy ? el.shRow.copy(el.shIt, el) : el.shIt.text())),
  save: async el => { const it = el.shIt.file || el.shIt; if (!briefSaves(shWhich(it))) return; const s = await shKeep(el.shRow, it, el); if (s) shSave(s.name, s.bytes, s.type, true); },
  ok: el => { el.shIt.ok = true; for (const x of el.querySelectorAll(':scope > .sh-bad')) x.remove(); shDraw(el); },
  again: el => { el.shTries = 0; el.shWaits = false; shDraw(el); },  // (anew, whatever is there)
};
// (the source in place of what is drawn, and back. What stands under the thing, a button of its own, stays)
const shSrcOf = box => box.parentElement.querySelector(':scope > .sh-src');
async function shSource(el) {
  const box = el.querySelector('.sh-b'), btn = el.querySelector('[data-sh="source"]');
  if (!box) return;
  if (btn) btn.classList.toggle('on', !!el.shSrc);
  if (!el.shSrc) { const was = shSrcOf(box); if (was) was.remove(); box.hidden = false; return; }
  const pre = document.createElement('div'), text = await (el.shRow.source ? el.shRow.source(el.shIt, el) : el.shIt.text()), lang = el.shRow.lang || el.shIt.ext;
  if (!el.shSrc || !box.isConnected || shSrcOf(box)) return;
  pre.className = 'sh-src';
  box.after(pre); box.hidden = true;
  await shCode(pre, text, lang);
}
document.addEventListener('click', e => {
  const btn = e.target.closest && e.target.closest('[data-sh]');
  if (btn) {
    const el = btn.closest('x-show'), what = btn.dataset.sh;
    if (!el || !el.shIt) return;
    e.preventDefault(); e.stopPropagation();
    const act = (el.shRow && el.shRow.acts && el.shRow.acts[what]) || SH_DO[what];
    if (act) Promise.resolve().then(() => act(el, btn)).catch(err => toast((err && err.message) || String(err), false));
    return;
  }
  const a = e.target.closest && e.target.closest('a.mf');
  if (a) { e.preventDefault(); e.stopPropagation(); shFile(a); }
}, true);
document.addEventListener('keydown', e => {
  if (e.key !== 'Enter' && e.key !== ' ') return;
  const a = e.target.closest && e.target.closest('a.mf');
  if (a) { e.preventDefault(); e.stopPropagation(); shFile(a); }
}, true);
// (a link to a file: opened where the text it stands in says whose files those are; elsewhere, in a letter or a brief, its
// path is copied, which stands beside it there)
function shFile(a) {
  const it = new ShThing({ from: shFrom(a), ...shBeside(a, a.dataset.f), line: a.dataset.l || '' });
  if (it.there) shOpen(it, a.closest('#shv') ? 'in' : a); else shCopy(shPlain(a.dataset.f) + (a.dataset.l ? ':' + a.dataset.l : ''));
}

// ---------- the panel: one thing, large, beside the conversation ----------
// It lies at the right over the page, and the session's page makes room for it (kept.css, `html.shv-on`). It is no part of
// any page, so that a page drawn anew leaves it as it is.
const SHV = { w: 0, way: 'look' };
const shvEl = () => document.getElementById('shv');
// (draws a thing into BOX by its kind, large: here, and in a project's page of files. WAY: 'words', its source. Gives its row)
async function shLook(box, it, way) {
  const row = await shRowOf(it);
  box.classList.add(`sh-${row ? row.id : 'none'}`);
  if (!row) shNone(box, it);
  else if (row.both && way === 'words') { const w = await it.words(); await shCode(box, w.text, row.lang || it.ext, { line: +it.line || 0, of: w, nums: true }); }
  else await (row.view || row.draw).call(row, box, it, null);
  return row;
}
// (bytes as an address of their own, for a picture, a film, a PDF: given back once what shows them has been off the page for a
// minute. By then a window that was opened with it has read it)
const SHB = [];
function shBlob(el, bytes, type) {
  const url = URL.createObjectURL(new Blob([bytes], { type }));
  SHB.push([el, url, 0]);
  if (!SHB.t) SHB.t = setInterval(shBlobs, 30000);
  return url;
}
function shBlobs() {
  const now = Date.now();
  for (let i = SHB.length - 1; i >= 0; i--) { const b = SHB[i]; if (b[0].isConnected) b[2] = 0; else if (!b[2]) b[2] = now; else if (now - b[2] >= 60000) { URL.revokeObjectURL(b[1]); SHB.splice(i, 1); } }
  if (!SHB.length) { clearInterval(SHB.t); SHB.t = 0; }
}
function shOpen(it, by) {
  let el = shvEl();
  if (!el) {
    el = document.createElement('aside');
    el.id = 'shv'; el.className = 'shv'; el.setAttribute('aria-label', tt('查看', 'Viewer'));
    document.body.appendChild(el);
    SHV.by = document.activeElement; SHV.hash = location.hash.split('?')[0];
  }
  if (by !== 'back') { if (SHOW.one && by === 'in') SHOW.back.push([SHOW.one, SHV.way]); else SHOW.back.length = 0; SHV.way = 'look'; }
  SHOW.one = it; SHV.need = 0;
  document.documentElement.classList.add('shv-on');
  shvPlace();
  shvDraw();
}
function shShut() {
  const el = shvEl(), by = SHV.by;
  if (!el) return false;
  el.remove(); SHOW.one = null; SHOW.back.length = 0; SHV.by = null; SHV.all = false;
  shfGone();
  document.documentElement.classList.remove('shv-on');
  if (by && by.isConnected && by.focus) by.focus({ preventScroll: true });
  return true;
}
// How wide it opens beside a conversation, in a room W wide and H high: as Codex opens its own. The conversation keeps 500, or
// 352 where there is not so much; and on a large window it keeps the whole of its column, once a page has 1,440. NEED: how wide
// the page in it would have to be; where it would be drawn at less than eight tenths of its size, it gets more, as far as the
// conversation keeps its 352.
const SHV_TALK = 352;
const shvOpens = (w, h, need) => Math.max(Math.min(1.6 * h, w - 500, 1440), Math.min(640, w - SHV_TALK), Math.min(.8 * (need || 0), w - SHV_TALK));
// (as wide as the person made it, within what leaves the conversation room; on a narrow window the whole of the page)
function shvPlace(w) {
  const el = shvEl(), view = $('#view'), root = document.documentElement;
  if (!el || !view) return;
  const r = view.getBoundingClientRect(), whole = r.width < 860 || root.classList.contains('phone');
  if (w) { SHV.w = w; SHV.all = false; store.set('deck.shvW', Math.round(w)); }
  const want = SHV.w || store.get('deck.shvW', 0) || shvOpens(r.width, r.height, SHV.need), all = whole || SHV.all, wide = all ? r.width : Math.round(Math.min(Math.max(want, 380), r.width - SHV_TALK));
  el.classList.toggle('whole', whole);
  Object.assign(el.style, { left: `${Math.round(r.right - wide)}px`, top: `${Math.round(r.top)}px`, width: `${wide}px`, height: `${Math.round(r.height)}px` });
  root.style.setProperty('--shv-w', all ? '0px' : `${wide}px`);
}
// (a page in it needs so much. A width the person gave it stays, until they give it back)
function shvWider(need) {
  if (!(need > (SHV.need || 0))) return false;
  SHV.need = need;
  if (SHV.all || SHV.w || store.get('deck.shvW', 0)) return false;
  shvPlace();
  return true;
}
// (what a file is shown as: its kind's row; words nobody has a kind for are words)
async function shRowOf(it) {
  const row = it.row || shRow('ext', it.ext);
  if (row) return row;
  const p = await it.part(65536);
  return shIsWords(p.bytes) ? shRow('fence', '') : null;
}
// (its head: what it is called and what can be done with it. Drawn by itself when the language is changed: a page that is open
// under it is not begun anew for that)
function shvHead() {
  const el = shvEl(), it = SHOW.one, known = it.row || shRow('ext', it.ext), both = known && known.both, off = it.data !== null || it.raw !== null || it.read;
  el.setAttribute('aria-label', tt('查看', 'Viewer'));
  el.querySelector('.shv-edge').title = tt('拖动调整宽度，双击恢复原来的宽度', 'Drag to resize, double-click for its own width');
  el.querySelector('.shv-h').innerHTML = `${SHOW.back.length ? `<button type="button" data-shv="back" title="${tt('回到上一个', 'Back')}" aria-label="${tt('回到上一个', 'Back')}">${I.back}</button>` : ''}<span class="shv-n" title="${esc(it.path || it.name)}">${(known && known.sign) || SHI.file}<b>${esc(it.name || (known ? shName(known) : ''))}</b><span class="q" id="shvQ"></span></span>
      ${both ? `<span class="shv-way" role="group"><button type="button" data-shv="look" class="${SHV.way === 'look' ? 'on' : ''}">${tt('效果', 'Preview')}</button><button type="button" data-shv="words" class="${SHV.way === 'words' ? 'on' : ''}">${tt('源码', 'Source')}</button></span>` : ''}
      <span class="shv-acts">${it.path && !it.in ? `<button type="button" data-shv="path" title="${tt('复制路径', 'Copy its path')}" aria-label="${tt('复制路径', 'Copy its path')}">${SHI.copy}</button>` : ''}
      <button type="button" data-shv="save" title="${tt('下载', 'Download')}" aria-label="${tt('下载', 'Download')}">${SHI.save}</button>
      ${!off && it.url() && known && known.win ? `<button type="button" data-shv="win" title="${tt('在新窗口打开', 'Open in a window of its own')}" aria-label="${tt('在新窗口打开', 'Open in a window of its own')}">${SHI.win}</button>` : ''}
      <button type="button" data-shv="all" class="shv-all${SHV.all ? ' on' : ''}" aria-pressed="${!!SHV.all}" title="${tt('占满整页，再按一次回到旁边', 'The whole page; pressed again, back to the side')}" aria-label="${tt('占满整页', 'The whole page')}">${SHI.big}</button>
      <button type="button" data-shv="shut" title="${tt('关上（Esc）', 'Close (Esc)')}" aria-label="${tt('关上', 'Close')}">${SHI.shut}</button></span>`;
  shvSize();
}
function shvSize() {
  const it = SHOW.one, q = shvEl().querySelector('#shvQ'), page = [...SHF.all].find(p => p.o.high && p.k < .995 && shvEl().contains(p.el));
  if (q) q.textContent = [it.line && SHV.way === 'words' ? tt(`第 ${it.line} 行`, `line ${it.line}`) : '', it.size ? shBytes(it.size) : '', page ? tt(`缩到 ${Math.round(page.k * 100)}%`, `at ${Math.round(page.k * 100)}%`) : ''].filter(Boolean).join(' · ');
}
function shvDraw() {
  const el = shvEl(), it = SHOW.one, n = (SHV.n = (SHV.n || 0) + 1);
  el.innerHTML = `<div class="shv-edge"></div><header class="shv-h"></header>
    <div class="shv-b" id="shvB" tabindex="-1"><div class="hint"><i class="kspin sm"></i>${tt('打开……', 'Opening…')}</div></div>`;
  shvHead();
  const box = el.querySelector('#shvB'), still = () => SHV.n === n && box.isConnected;
  box.focus({ preventScroll: true });  // (the keys that move a page move it)
  (async () => {
    const body = document.createElement('div');
    body.className = 'shv-in sh-wait';
    box.appendChild(body);
    await shLook(body, it, SHV.way);
    if (!still()) return;
    for (const x of [...box.children]) if (x !== body) x.remove();
    body.classList.remove('sh-wait');
    shvSize();
    const at = body.querySelector('.sh-at');
    if (at) at.scrollIntoView({ block: 'center' });
  })().catch(e => {
    if (!still()) return;
    box.innerHTML = `<div class="shv-no"><p>${esc((e && e.message) || String(e))}</p><button type="button" class="btn${e && e.why === 'guarded' ? ' primary' : ''}" data-shv="${e && e.why === 'guarded' ? 'ok' : 'again'}">${e && e.why === 'guarded' ? tt('读这个文件', 'Read this file') : tt('再试一次', 'Try again')}</button></div>`;
  });
}
function shNone(el, it) {
  el.innerHTML = `<div class="shv-no">${SHI.file}<b>${esc(it.name)}</b><p>${esc(tt(`这种文件（${it.ext || '没有后缀'}${it.size ? '，' + shBytes(it.size) : ''}）没法在这里显示，可以下载下来看。`, `A file of this kind (${it.ext || 'no ending'}${it.size ? ', ' + shBytes(it.size) : ''}) cannot be shown here; it can be downloaded.`))}</p></div>`;
}
const SHV_DO = {
  shut: shShut,
  back: () => { const was = SHOW.back.pop(); if (was) { SHV.way = was[1]; shOpen(was[0], 'back'); } },
  look: () => { SHV.way = 'look'; shvDraw(); },
  words: () => { SHV.way = 'words'; shvDraw(); },
  path: () => shCopy(shPlain(SHOW.one.path)),
  save: async () => { const it = SHOW.one; if (!briefSaves(shWhich(it))) return; const s = await shKeep(it.row || shRow('ext', it.ext), it, null, 512 << 20); shSave(s.name, s.bytes, s.type, true); },
  win: () => { const it = SHOW.one; window.open(it.made || it.url(), '_blank', 'noopener'); },
  all: btn => { SHV.all = !SHV.all; btn.classList.toggle('on', SHV.all); btn.setAttribute('aria-pressed', String(SHV.all)); shvPlace(); },
  ok: () => { SHOW.one.ok = true; shvDraw(); },
  again: () => shvDraw(),
};
document.addEventListener('click', e => {
  const btn = e.target.closest && e.target.closest('[data-shv]');
  if (!btn || !SHOW.one) return;
  e.preventDefault(); e.stopPropagation();
  Promise.resolve().then(() => SHV_DO[btn.dataset.shv](btn)).catch(err => toast((err && err.message) || String(err), false));
}, true);
document.addEventListener('keydown', e => {
  const el = e.key === 'Escape' && shvEl(), at = document.activeElement;
  if (!el || (at && at !== document.body && !el.contains(at) && /^(INPUT|TEXTAREA|SELECT)$/.test(at.tagName))) return;  // (Esc in the reply field is the field's)
  e.preventDefault(); e.stopImmediatePropagation();
  if (SHOW.back.length) SHV_DO.back(); else shShut();
}, true);
document.addEventListener('pointerdown', e => {
  const edge = e.target.closest && e.target.closest('.shv-edge'), view = $('#view');
  if (!edge || !view) return;
  e.preventDefault();
  const right = view.getBoundingClientRect().right, el = shvEl(), go = x => shvPlace(right - x.clientX), end = () => { el.classList.remove('sizing'); removeEventListener('pointermove', go); removeEventListener('pointerup', end); removeEventListener('pointercancel', end); };
  el.classList.add('sizing');  // (a frame in it would take the pointer)
  addEventListener('pointermove', go); addEventListener('pointerup', end); addEventListener('pointercancel', end);
});
// (pressed twice: as wide as it opens by itself)
document.addEventListener('dblclick', e => { if (e.target.closest && e.target.closest('.shv-edge')) { SHV.w = 0; store.set('deck.shvW', 0); shvPlace(); } });
// (the window, or only what is beside the menu at the left, which can be put away)
if (typeof ResizeObserver === 'function') { const all = new ResizeObserver(() => shvPlace()); for (const el of [document.documentElement, $('#view')]) if (el) all.observe(el); }
// (another page is another matter: what was opened from the one before goes with it)
addEventListener('hashchange', () => { if (SHOW.one && location.hash.split('?')[0].split('/').slice(0, 3).join('/') !== String(SHV.hash).split('/').slice(0, 3).join('/')) shShut(); });
