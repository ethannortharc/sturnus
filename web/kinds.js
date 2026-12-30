// The kinds of things a conversation and its files can hold: the rows of show.js's table (docs/design/briefs/75).
'use strict';

// ---------- code: its colours, its language, a button to copy it ----------
const SH_CODE_MOST = 400000;  // (longer, it is shown without colours: they would take too long)
// (said above a file of which only the beginning was read: how much of how much)
const shCutSay = w => (w && w.cut ? `<p class="hint sh-cut">${esc(tt(`只读了前 ${shBytes(w.most || SH_WORDS)}，整个文件有 ${shBytes(w.size)}：下面不是全部，完整的可以下载。`, `The first ${shBytes(w.most || SH_WORDS)} of ${shBytes(w.size)}: this is not all of it. The whole can be downloaded.`))}</p>` : '');
const SH_LANG = { h: 'cpp', hpp: 'cpp', cc: 'cpp', hh: 'cpp', m: 'objectivec', mm: 'objectivec', zsh: 'bash', fish: 'bash', shell: 'bash', console: 'shell', 'shell-session': 'shell', vue: 'xml', svelte: 'xml', plist: 'xml', htm: 'xml', jsonc: 'json', json5: 'json', jsonl: 'json', ndjson: 'json', webmanifest: 'json', ipynb: 'json', mdx: 'markdown', gitignore: 'plaintext', dockerignore: 'plaintext', env: 'ini', conf: 'ini', cfg: 'ini', lock: 'ini', editorconfig: 'ini', gitconfig: 'ini', mk: 'makefile', gnumakefile: 'makefile', containerfile: 'dockerfile', tf: 'ini', hcl: 'ini', txt: 'plaintext', text: 'plaintext', log: 'plaintext', tex: 'latex', bib: 'latex' };
// (words that go on over the edge are broken there: a letter, a licence, not the lines of a program)
const shProse = it => !+it.line && (/^(?:txt|text)$/.test(it.ext) || !SH_CODE.ext.includes(it.ext));
const shCodeIn = lang => { const l = String(lang || '').toLowerCase(); return SH_LANG[l] || l; };
const shInk = (text, lang) => { const l = shCodeIn(lang); return text.length <= SH_CODE_MOST && typeof hljs !== 'undefined' && l && l !== 'plaintext' && hljs.getLanguage(l) ? hljs.highlight(text, { language: l, ignoreIllegals: true }).value : esc(text); };
const shInkLib = lang => (lang && !['plaintext', 'txt', 'text', 'log'].includes(shCodeIn(lang)) ? shLib('vendor/highlight.min.js') : null);
// (writes TEXT into EL. O: nums, with the lines' numbers; wrap, broken at the edge; line, the one to go to; of, what `words()` gave
// it with, for one that is not all of it)
async function shCode(el, text, lang, o = {}) {
  const lib = shInkLib(lang);
  if (lib) await lib.catch(() => {});
  if (['diff', 'patch'].includes(String(lang).toLowerCase())) { shDiff(el, text); el.insertAdjacentHTML('afterbegin', shCutSay(o.of)); return; }
  const lines = o.nums ? text.replace(/\n$/, '').split('\n').length : 0;
  el.innerHTML = `${shCutSay(o.of)}<div class="sh-lines${o.nums ? ' n' : ''}${o.wrap ? ' wrap' : ''}">${o.nums ? `<div class="sh-nums" aria-hidden="true">${Array.from({ length: lines }, (_, i) => i + 1).join('\n')}</div>` : ''}<pre><code class="hl">${shInk(text, lang)}</code></pre>${o.line && o.line <= lines ? `<i class="sh-at" style="top:calc(${o.line - 1} * 1lh)"></i>` : ''}</div>`;
}
// (what changed, line by line: taken away, put in, where it stands)
function shDiff(el, text) {
  const kind = l => (/^(?:diff |index |--- |\+\+\+ |new file|deleted file|rename |similarity |Binary )/.test(l) ? 'f' : l.startsWith('@@') ? 'h' : l[0] === '+' ? 'a' : l[0] === '-' ? 'd' : '');
  el.innerHTML = `<div class="sh-diff"><pre>${text.replace(/\n$/, '').split('\n').map(l => { const k = kind(l); return `<span${k ? ` class="${k}"` : ''}>${esc(l) || ' '}</span>`; }).join('')}</pre></div>`;
}
const SH_SHOWN_CODE = { html: 1, htm: 1, svg: 1, xml: 0 };
const SH_CODE = shKind({
  id: 'code', name: ['代码', 'Code'], fence: [''],
  ext: ['txt', 'text', 'log', 'js', 'mjs', 'cjs', 'jsx', 'ts', 'tsx', 'rs', 'py', 'go', 'rb', 'php', 'java', 'kt', 'kts', 'swift', 'c', 'h', 'cc', 'cpp', 'hpp', 'hh', 'm', 'mm', 'cs', 'sh', 'bash', 'zsh', 'fish', 'ps1', 'sql', 'css', 'scss', 'less', 'json', 'jsonc', 'jsonl', 'yaml', 'yml', 'toml', 'ini', 'conf', 'cfg', 'xml', 'plist', 'lua', 'pl', 'r', 'dart', 'scala', 'ex', 'exs', 'hs', 'proto', 'graphql', 'vue', 'svelte', 'makefile', 'mk', 'cmake', 'dockerfile', 'nginx', 'tex', 'bib', 'lock', 'gitignore', 'env', 'tf'],
  quick: () => SHOW.libs.get('vendor/highlight.min.js') === true,
  draw(el, it) {
    const put = () => {
      const look = SH_SHOWN_CODE[it.ext];
      el.innerHTML = `<div class="sh-c"><span class="sh-lang">${esc(it.ext)}</span><span class="sh-acts">${look ? `<button type="button" class="w" data-sh="look">${tt('看效果', 'Preview')}</button>` : ''}${shActs(['copy'])}</span><pre><code class="hl">${shInk(it.raw, it.ext)}</code></pre></div>`;
    };
    const lib = shInkLib(it.ext);
    if (!lib) { put(); return undefined; }
    return lib.catch(() => {}).then(put);
  },
  async view(el, it) { const w = await it.words(), wrap = shProse(it); await shCode(el, w.text, it.ext, { nums: !wrap, wrap, line: +it.line || 0, of: w }); },
  acts: { look: el => shOpen(new ShThing({ raw: el.shIt.raw, ext: el.shIt.ext, name: el.shIt.ext === 'svg' ? tt('图形', 'Drawing') : tt('页面', 'Page') }), el) },
});
shKind({ id: 'diff', name: ['改动', 'Change'], fence: ['diff', 'patch'], ext: ['diff', 'patch'], quick: () => true, async draw(el, it) { const w = await it.words(); shDiff(el, w.text); if (it.raw !== null) el.firstChild.insertAdjacentHTML('afterbegin', `<span class="sh-acts">${shActs(['copy'])}</span>`); else el.insertAdjacentHTML('afterbegin', shCutSay(w)); } });

// ---------- tables ----------
const SH_ROWS = 300, SH_COLS = 300, SH_CELL = 5000, SH_TABLE_MOST = 12 << 20;
// (words set apart by commas, or by SEP, as rows: MOST of them. CUT: this is not all of it, and its last row is not whole.
// A quote that nothing ends is a mark like any other, else it would hold the rest of the file; `open` says in which row)
function shCsv(text, sep, { most = Infinity, cut = false } = {}) {
  const rows = [];
  let row = [], cell = '', q = -1;
  for (let i = 0; rows.length < most; i++) {
    if (i >= text.length) { if (q < 0 || cut) break; i = q; q = -1; cell = '"'; rows.open = rows.length + 1; continue; }
    const ch = text[i];
    if (q >= 0) { if (ch !== '"') cell += ch; else if (text[i + 1] === '"') { cell += '"'; i++; } else q = -1; }
    else if (ch === '"' && cell === '') q = i;
    else if (ch === sep) { row.push(cell); cell = ''; }
    else if (ch === '\n' || ch === '\r') { if (ch === '\r' && text[i + 1] === '\n') i++; row.push(cell); rows.push(row); row = []; cell = ''; }
    else cell += ch;
  }
  if (!cut && (cell !== '' || row.length) && rows.length < most) { row.push(cell); rows.push(row); }
  return rows;
}
// (what sets them apart, by the first rows, each read whole: what every one of them has the most of)
function shSep(text, ext) {
  if (/^(tsv|tab)$/.test(ext)) return '\t';
  const some = text.slice(0, 40000), cut = some.length < text.length;
  let best = ',', n = 1;
  for (const s of [',', '\t', ';', '|']) {
    const wide = shCsv(some, s, { most: 12, cut }).filter(r => r.length > 1 || r[0].trim()).map(r => r.length), least = wide.length ? Math.min(...wide) : 0;
    if (least > n) { n = least; best = s; }
  }
  return best;
}
const shHasHead = rows => rows.length > 1 && rows[0].every((c, i) => (i === 0 || String(c).trim() !== '') && !Number.isFinite(shcNumber(c)) && !Number.isFinite(shcNumber(c, true))) && new Set(rows[0]).size === rows[0].length;
// (a table to look through: the names of its columns stay in sight, figures stand at the right, a press on a name puts the
// rows in its order, and back. The first few hundred rows; the rest on a press. What is not shown of it is said)
function shTable(el, rows, o = {}) {
  const head = o.head || shHasHead(rows) ? rows[0] : null, body = head ? rows.slice(1) : rows, wide = body.reduce((n, r) => Math.max(n, r.length), head ? head.length : 1), w = Math.min(SH_COLS, wide), cols = Array.from({ length: w }, (_, i) => i);
  // (a column of figures, by what most of it is; and how they are written there, by all of it)
  const comma = cols.map(i => shcComma(body.map(r => r[i]), o.sep === ';')), fig = (i, v) => shcNumber(v, comma[i]);
  const num = cols.map(i => { const v = body.slice(0, 400).map(r => r[i]).filter(x => x !== undefined && x !== ''); return comma[i] !== null && v.length > 0 && v.filter(x => Number.isFinite(fig(i, x))).length >= v.length * .9; });
  const letter = i => (i < 26 ? '' : String.fromCharCode(64 + Math.floor(i / 26))) + String.fromCharCode(65 + i % 26), first = body.map((_, i) => i);
  let order = first, by = -1, down = false, shown = 0;
  el.innerHTML = `<div class="sh-t" tabindex="0"><table><thead><tr><th class="i"></th>${cols.map(i => `<th${num[i] ? ' class="n"' : ''}><button type="button" data-i="${i}" title="${tt('按这一列排', 'Sort by this column')}">${esc(head ? head[i] ?? '' : letter(i)) || '&nbsp;'}</button></th>`).join('')}</tr></thead><tbody></tbody></table></div><p class="sh-tn">${tt(`${body.length.toLocaleString()} 行，${wide} 列`, `${body.length.toLocaleString()} rows, ${wide} columns`)}${[wide > w ? tt(`这里只有前 ${w} 列，其余的看源码`, `the first ${w} are here, the others are in its source`) : '', o.cut ? tt('文件很大，只读了前面一段', 'a large file: only its beginning was read') : '', rows.open ? tt(`第 ${rows.open} 行有一个引号没有收尾，按普通的字读了`, `a quote in row ${rows.open} is never closed, and was read as it stands`) : ''].filter(Boolean).map(s => tt(`；${s}`, `; ${s}`)).join('')}</p>`;
  const box = el.querySelector('.sh-t'), tb = box.querySelector('tbody');
  const more = n => {
    let h = '';
    for (const end = Math.min(order.length, shown + n); shown < end; shown++) {
      const r = body[order[shown]];
      h += `<tr><td class="i">${order[shown] + 1}</td>${cols.map(i => { const v = String(r[i] ?? ''), long = v.length > 60 || v.includes('\n'); return `<td${num[i] || long ? ` class="${num[i] ? 'n' : 'l'}"` : ''}>${long ? `<div>${esc(v.slice(0, SH_CELL))}${v.length > SH_CELL ? `<button type="button" class="w sho-rest" data-at="${order[shown]} ${i}">${esc(tt(`还有 ${(v.length - SH_CELL).toLocaleString()} 个字`, `${(v.length - SH_CELL).toLocaleString()} more characters`))}</button>` : ''}</div>` : esc(v)}</td>`; }).join('')}</tr>`;
    }
    tb.insertAdjacentHTML('beforeend', h);
    const last = box.querySelector('.sho-more');
    if (last) last.remove();
    if (shown < order.length) box.insertAdjacentHTML('beforeend', `<button type="button" class="sho-more">${tt(`再显示 ${Math.min(2000, order.length - shown).toLocaleString()} 行`, `${Math.min(2000, order.length - shown).toLocaleString()} more rows`)}</button>`);
  };
  more(SH_ROWS);
  box.addEventListener('click', e => {
    const b = e.target.closest('button');
    if (!b) return;
    e.stopPropagation();
    if (b.classList.contains('sho-more')) { more(2000); return; }
    if (b.classList.contains('sho-rest')) { const [r, c] = b.dataset.at.split(' '); b.parentElement.textContent = String(body[r][c]); return; }
    const i = +b.dataset.i, begins = num[i];  // (figures from the largest, words from the first)
    if (by !== i) { by = i; down = begins; } else if (down === begins) down = !begins; else by = -1;
    if (by < 0) order = first;
    else {
      const say = new Intl.Collator(undefined, { numeric: true }), v = body.map(r => (num[i] ? fig(i, r[i]) : String(r[i] ?? ''))), none = x => x === '' || Number.isNaN(x);
      order = first.slice().sort((a, c) => (none(v[a]) || none(v[c]) ? none(v[a]) - none(v[c]) : (num[i] ? v[a] - v[c] : say.compare(v[a], v[c])) * (down ? -1 : 1)) || a - c);
    }
    for (const th of box.querySelectorAll('thead th')) { const k = th.firstElementChild ? +th.firstElementChild.dataset.i : -1; if (k === by && by >= 0) th.setAttribute('aria-sort', down ? 'descending' : 'ascending'); else th.removeAttribute('aria-sort'); }
    tb.innerHTML = ''; shown = 0; more(SH_ROWS);
  });
}
shKind({
  id: 'table', name: ['表格', 'Table'], sign: SHI.cells, fence: ['csv', 'tsv'], ext: ['csv', 'tsv', 'tab'], both: true, lang: 'plaintext', quick: () => true,
  draw(el, it) { if (it.raw === null) { shCard(el, it); return; } const sep = shSep(it.raw, it.ext); shTable(shBox(el, { bare: true, sign: SHI.cells, name: shName(this), acts: ['copy', 'source', 'open'] }), shCsv(it.raw, sep), { sep }); },
  async view(el, it) { const w = await it.words(SH_TABLE_MOST), sep = shSep(w.text, it.ext); shTable(el, shCsv(w.text, sep, { cut: w.cut }), { cut: w.cut, sep }); },
});

// ---------- PDF, by the browser's own reader; the files of Office, notebooks and archives, by office.js ----------
const shHand = () => matchMedia('(hover: none)').matches || !!document.documentElement.classList.contains('phone');  // (a phone's browser shows a PDF within a page as a picture of its first sheet)
shKind({
  id: 'pdf', name: ['PDF', 'PDF'], ext: ['pdf'], win: true,
  async view(el, it) {
    const b = await it.bytes(192 << 20);
    if (!shText(b.subarray(0, 1024)).includes('%PDF-')) throw new Error(tt('它不是一个完整的 PDF', 'It is not a whole PDF'));
    const url = (it.made = shBlob(el, b, 'application/pdf'));
    if (navigator.pdfViewerEnabled === false || shHand()) { el.innerHTML = `<div class="shv-no">${SHI.file}<b>${esc(it.name)}</b><a class="btn primary" href="${url}" target="_blank" rel="noopener">${tt('在新窗口打开', 'Open in a window')}</a></div>`; return; }
    const f = document.createElement('iframe');
    f.className = 'sh-f'; f.style.height = '100%'; f.title = it.name; f.src = url + '#navpanes=0&view=FitH';
    el.classList.add('fill'); el.appendChild(f);
  },
  draw(el, it) { shCard(el, it); },
});
const shOffice = name => async (el, it) => { const lib = shLib('office.js'); if (lib) await lib; await SHO[name](el, it); }, shAsCard = (el, it) => shCard(el, it);
shKind({ id: 'book', name: ['表格', 'Workbook'], sign: SHI.cells, ext: ['xlsx', 'xlsm', 'xltx', 'xls', 'xlsb'], view: shOffice('book'), draw: shAsCard });
shKind({ id: 'word', name: ['文档', 'Document'], ext: ['docx', 'docm', 'dotx', 'doc'], view: shOffice('word'), draw: shAsCard });
shKind({ id: 'slides', name: ['幻灯片', 'Slides'], sign: SHI.play, ext: ['pptx', 'pptm', 'ppsx', 'potx', 'ppt'], view: shOffice('slides'), draw: shAsCard });
shKind({ id: 'notebook', name: ['笔记本', 'Notebook'], ext: ['ipynb'], both: true, lang: 'json', view: shOffice('notebook'), draw: shAsCard });
shKind({ id: 'pack', name: ['压缩包', 'Archive'], ext: ['zip', 'jar', 'whl', 'xpi', 'vsix', 'apk', 'ipa', 'epub', 'tar', 'tgz', 'tar.gz', 'gz'], view: shOffice('pack'), draw: shAsCard });

// ---------- formulas ----------
shKind({
  id: 'math', name: ['公式', 'Formula'], fence: ['math', 'katex'], inline: true, quick: () => SHOW.libs.get('vendor/temml.min.js') === true,
  draw(el, it) {
    const put = () => { temml.render(it.raw, el, { displayMode: !!it.wide, throwOnError: false, trust: false, strict: false, maxSize: [20, 200], maxExpand: 500 }); el.classList.toggle('wide', !!it.wide); };
    if (it.kind === 'fence') it.wide = true;
    const lib = shLib('vendor/temml.min.js'), css = shLib('vendor/temml.css');
    if (!lib && !css) { put(); return undefined; }
    return Promise.all([lib, css]).then(put);
  },
});

// ---------- pictures, film, sound ----------
const shWait = (el, ok, it) => new Promise((done, bad) => { el.addEventListener(ok, done, { once: true }); el.addEventListener('error', () => { (it.at ? Promise.resolve() : it.part(1)).then(() => bad(new Error(tt('浏览器认不出它的内容', 'The browser cannot read what is in it'))), bad); }, { once: true }); });
// (a picture among words: a press on it opens it large, as every picture of a conversation does)
const shPic = (it, url) => { const a = document.createElement('a'); a.className = 'pic free big'; a.href = url; a.target = '_blank'; a.rel = 'noopener'; a.dataset.pic = ''; a.title = it.title || it.path || it.alt || ''; a.dataset.gone = tt('这张图片已经不在了', 'This picture is no longer there'); return a; };
shKind({
  id: 'image', name: ['图片', 'Picture'], sign: SHI.pic, ext: ['png', 'jpg', 'jpeg', 'gif', 'webp', 'avif', 'bmp', 'ico', 'heic', 'tif', 'tiff', 'apng'], win: true,
  async draw(el, it) {
    const url = it.url() || await it.src(el), img = document.createElement('img'), a = shPic(it, url);
    img.alt = it.alt || it.name || tt('图片', 'Picture'); img.decoding = 'async';
    const up = shWait(img, 'load', it);
    img.src = url; a.appendChild(img); el.appendChild(a);
    await up;
  },
  async view(el, it) {
    const img = document.createElement('img'), url = await it.src(el), up = shWait(img, 'load', url === it.url() ? it : { at: url });
    img.alt = it.name; img.src = url; img.className = 'shv-pic'; el.appendChild(img);
    await up;
    shOwn(img, { of: `${img.naturalWidth} × ${img.naturalHeight}` });
  },
});
// (a picture that is looked at large: a press on it, or Enter, shows it at its own size, to be moved about; one more fits it
// in again. WORDS: a drawing whose words could not be read when it is fitted in begins at its own size)
function shOwn(img, { of, words }) {
  const el = img.parentElement, wide = parseFloat(img.style.width) || img.naturalWidth || 0, is = () => el.classList.contains('own'), more = () => is() || wide > img.getBoundingClientRect().width * 1.05;
  const say = () => {
    const can = more();
    img.classList.toggle('can', can);
    img.title = [of, can && (is() ? tt('按一下，整张放进来', 'Press to fit it in') : tt('按一下，看原来的大小', 'Press for its own size'))].filter(Boolean).join(' · ');
    if (can) { img.tabIndex = 0; img.setAttribute('role', 'button'); }
  };
  const turn = e => {
    if (!more()) return;
    const was = img.getBoundingClientRect(), on = !is();
    el.classList.toggle('own', on); say();
    if (!on || !e || !e.clientX) return;
    const box = el.parentElement, now = img.getBoundingClientRect();  // (what was under the pointer stays under it)
    box.scrollLeft += now.left + (e.clientX - was.left) / was.width * now.width - e.clientX;
    box.scrollTop += now.top + (e.clientY - was.top) / was.height * now.height - e.clientY;
  };
  img.addEventListener('click', turn);
  img.addEventListener('pointerenter', say);
  img.addEventListener('keydown', e => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); turn(); } });
  if (words && img.getBoundingClientRect().width < wide * .62) turn(); else say();
}
const shPlay = tag => async function (el, it) {
  const f = document.createElement(tag), url = await it.src(el, 256 << 20), up = shWait(f, 'loadedmetadata', url === it.url() ? it : { at: url });
  f.controls = true; f.preload = 'metadata'; f.playsInline = true; f.src = tag === 'video' ? url + '#t=0.001' : url; f.title = it.title || it.name;  // (Safari shows a film's first picture only when it is sent to one)
  el.appendChild(f);
  await up;
};
shKind({ id: 'film', name: ['视频', 'Film'], sign: SHI.play, ext: ['mp4', 'webm', 'mov', 'm4v', 'ogv'], win: true, draw: shPlay('video') });
shKind({ id: 'sound', name: ['声音', 'Sound'], sign: SHI.play, ext: ['mp3', 'wav', 'm4a', 'ogg', 'oga', 'flac', 'aac', 'opus'], win: true, draw: shPlay('audio') });
// (a picture that lies on the net: asking for it tells that place something, and an agent that is kept off the net could
// write what it read into the address. So it waits for a press; from then on those of that place come by themselves)
const shFarOk = host => (store.get('deck.farOk', []) || []).includes(host);
shKind({
  id: 'far', name: ['图片', 'Picture'], mark: ['far'], sign: SHI.pic,
  async draw(el, it) {
    const host = new URL(it.far).host, film = /^(?:mp4|webm|mov|m4v)$/.test(it.ext);
    if (!shFarOk(host) && !it.ok) { el.innerHTML = `<span class="sh-net">${SHI.pic}<span>${esc(it.alt || tt('网上的图片', 'A picture on the net'))} · ${esc(host)}</span><button type="button" class="btn" data-sh="far">${tt('显示', 'Show')}</button></span>`; return; }
    const near = new ShThing({ at: it.far, name: it.alt || '', ext: it.ext, alt: it.alt, title: it.title || it.far });
    await shRow('ext', film ? 'mp4' : 'png').draw(el, near);
  },
  acts: { far: el => { const host = new URL(el.shIt.far).host, all = store.get('deck.farOk', []) || []; if (!all.includes(host)) store.set('deck.farOk', [...all, host].slice(-200)); for (const x of document.querySelectorAll('x-show[data-on="far"]')) if (x.shIt && new URL(x.shIt.far).host === host) shDraw(x); } },
});
shKind({ id: 'file', name: ['文件', 'File'], mark: ['file'], draw(el, it) { shCard(el, it); } });

// ---------- pages an agent made ----------
const shTitleOf = (html, path) => { const m = /<(title|h1|h2)(?:\s[^>]*)?>([\s\S]*?)<\/\1>/i.exec(html.slice(0, 60000)), t = m ? m[2].replace(/<[^>]*>/g, '').replace(/\s+/g, ' ').trim() : ''; const d = document.createElement('textarea'); d.innerHTML = t.slice(0, 120); return d.value || shPlain(String(path || '').split('/').pop() || '').replace(/\.\w+$/, '').replace(/[-_]+/g, ' '); };
// (what a page notes for its agent the two apps hand on by themselves; here a button for it comes once the person has done
// something in the page)
const shPutable = box => { box.insertAdjacentHTML('afterend', `<div class="sh-put"><button type="button" class="btn" data-sh="put">${SHI.put}${tt('把结果放进回复', 'Put the result into the reply')}</button></div>`); return box; };
const shPutState = el => { const p = el.querySelector('.sh-b'), v = p && p.shPage && p.shPage.state && p.shPage.state.modelContent; if (v != null) shfPut(typeof v === 'string' ? v : JSON.stringify(v, null, 1)); };
// (what a page of HTML asks for from its own folder, its pictures, styles and scripts: put into it, for within its frame it
// can ask for nothing. As many as eighty, sixteen megabytes in all; what is not had is left as it stands, and said)
const SH_PART = { css: 'text/css', js: 'text/javascript', mjs: 'text/javascript', json: 'application/json', svg: 'image/svg+xml', png: 'image/png', jpg: 'image/jpeg', jpeg: 'image/jpeg', gif: 'image/gif', webp: 'image/webp', avif: 'image/avif', ico: 'image/x-icon', bmp: 'image/bmp', woff2: 'font/woff2', woff: 'font/woff', ttf: 'font/ttf', otf: 'font/otf', mp4: 'video/mp4', webm: 'video/webm', mp3: 'audio/mpeg', wav: 'audio/wav', m4a: 'audio/mp4', ogg: 'audio/ogg' };
const shB64 = b => { let s = ''; for (let i = 0; i < b.length; i += 32768) s += String.fromCharCode.apply(null, b.subarray(i, i + 32768)); return btoa(s); };
const shSwap = async (text, re, to) => { const all = [...text.matchAll(re)], by = await Promise.all(all.map(to)); let out = '', at = 0; all.forEach((m, i) => { out += text.slice(at, m.index) + by[i]; at = m.index + m[0].length; }); return out + text.slice(at); };
// (what a script takes from its folder: `from './x.js'`, `import './x.js'`, `import('./x.js')`)
const SH_TAKES = /(\b(?:im|ex)port\b[^'"`;()]{0,4000}?\bfrom\s*|\bimport\s*(?:\(\s*)?)(['"])(\.{0,2}\/[^'"\n]{1,400})\2/g;
// (whether HEAD, which stands in TEXT from AT on, is one, by what stands before it: a statement begins there, or further on in
// it, where a remark says the word first. Elsewhere it is words, an example; so is one written as a call right behind a quote)
const shTakes = (text, at, head) => (/\(\s*$/.test(head) ? !/['"`]/.test(text[at - 1] || '') : [...head.matchAll(/\b(?:im|ex)port\b/g)].some(m => /(?:^|[\n;})]|\*\/)[ \t]*$/.test(text.slice(Math.max(0, at + m.index - 200), at + m.index))));
async function shNear(html, it) {
  if (!it.path) return html;
  const most = 16 << 20, home = it.path.split('/').slice(0, -1), dir = p => p.split('/').slice(0, -1), say = text => new TextEncoder().encode(text), had = new Map(), made = new Map(), taken = new Set(), lost = (it.lost = new Set());
  let all = 0;
  const place = (from, to) => {
    const p = to.trim().replace(/[?#].*$/, '');
    if (!p || /^(?:[a-z][\w+.-]*:|\/\/)/i.test(p)) return '';
    const parts = p[0] === '/' ? home.slice() : from.slice();  // (`/assets/a.js`: from the root of the site it was made for, which is its folder)
    for (const x of shPlain(p).split('/')) if (x === '..') parts.pop(); else if (x && x !== '.') parts.push(x);
    return parts.join('/');
  };
  // (each file read once, however many ask for it)
  const read = path => {
    if (!had.has(path)) had.set(path, (had.size > 79 ? Promise.resolve(null) : (async () => { const f = it.near ? await it.near(path) : new ShThing({ from: it.from, path, beside: it.path, ok: it.ok }); return f ? f.bytes(8 << 20) : null; })()).catch(() => null).then(b => { if (!b) lost.add(path); return b; }));
    return had.get(path);
  };
  // (a file as an address that holds it. A style sheet holds those it asks for: a new one each time, but for a sheet it is
  // itself in, as where two ask for each other; WITHIN are those)
  const one = async (path, within) => {
    const type = SH_PART[shExt(path)];
    if (!path || !type || within.includes(path) || within.length > 4) return '';
    const make = async () => { const b = await read(path); return !b ? null : type === 'text/css' ? say(await styles(shText(b), dir(path), [...within, path])) : type === 'text/javascript' ? say(script(shText(b), dir(path))) : b; };
    if (all > most) { lost.add(path); return ''; }
    if (type !== 'text/css' && !made.has(path)) made.set(path, make().then(b => b && { size: b.length, url: `data:${type};base64,${shB64(b)}` }));
    const b = type === 'text/css' ? await make() : await made.get(path);
    if (!b) return '';
    if ((all += b.size || b.length) > most) { lost.add(path); return ''; }
    return b.url || `data:${type};base64,${shB64(b)}`;
  };
  const data = (from, to, within) => one(place(from, to), within);
  const styles = (text, from, within) => shSwap(text, /url\(\s*(['"]?)([^'"()\s]+)\1\s*\)|@import\s+(['"])([^'"]+)\3/gi, async m => { const d = await data(from, m[2] || m[4], within); return !d ? m[0] : m[2] ? `url(${d})` : `@import url(${d})`; });
  // (a script put into the page has no folder any more to take others from: it asks for them by a name of the page's own, and
  // the page's list of names, its import map, says what each is. So each is there once, also two that take from each other.
  // All that can be got at is read first; what is not there keeps the name it has)
  const name = path => 'sh:/' + path.replace(/^\//, '').split('/').map(x => encodeURIComponent(x).replace(/'/g, '%27')).join('/');
  const reach = (text, from) => Promise.all([...text.matchAll(SH_TAKES)].filter(m => shTakes(text, m.index, m[1])).map(m => take(place(from, m[3]))));
  const take = async (path, first) => {
    const js = SH_PART[shExt(path)] === 'text/javascript', was = taken.has(path);
    if (was || !(js || (!first && SH_PART[shExt(path)] === 'application/json'))) return;
    if (!first) taken.add(path);
    const b = await read(path);
    if (!b) taken.delete(path); else if (js) await reach(shText(b), dir(path));
  };
  const script = (text, from) => text.replace(SH_TAKES, (was, head, q, to, at) => { const p = place(from, to); return taken.has(p) && shTakes(text, at, head) ? head + q + name(p) + q : was; });
  const own = /<script\b[^>]*\btype\s*=\s*["']?importmap\b[^>]*>([\s\S]*?)<\/script>/i.exec(html), isData = tag => /\stype\s*=\s*["']?(?:importmap|application\/(?:ld\+)?json|text\/(?:plain|html|template))\b/i.test(tag);
  let map = null;
  if (own) try { map = JSON.parse(own[1]); } catch (e) { /* none that a browser would read either */ }
  const named = Object.entries((map && map.imports) || {}).filter(([, v]) => /^\.{0,2}\//.test(v));
  await Promise.all([...html.matchAll(/(<script\b[^>]*>)([\s\S]*?)<\/script>/gi)].filter(m => !isData(m[1])).map(m => { const s = /\ssrc\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'>]+))/i.exec(m[1]); return s ? take(place(home, s[1] ?? s[2] ?? s[3]), true) : reach(m[2], home); }).concat(named.map(([, v]) => take(place(home, v)))));
  html = await shSwap(html, /<(?:link|script|img|source|video|audio|image|input|track)\b[^>]*>/gi, tag => (/^<link\b/i.test(tag[0]) && !/\srel\s*=\s*["']?[^"'>]*\bstylesheet\b/i.test(tag[0])) ? tag[0] : shSwap(tag[0], /(\s(?:src|href|poster|srcset)\s*=\s*)(?:"([^"]*)"|'([^']*)'|([^\s"'>]+))/gi, async m => {
    const v = m[2] ?? m[3] ?? m[4];
    if (/srcset/i.test(m[1])) return `${m[1]}"${(await Promise.all(v.split(',').map(async x => { const [u, ...size] = x.trim().split(/\s+/), d = await data(home, u, []); return [d || u, ...size].join(' '); }))).join(', ')}"`;
    const d = await data(home, v, []);
    return d ? `${m[1]}"${d}"` : m[0];
  }));
  html = html.replace(/(<script\b(?![^>]*\ssrc\s*=)[^>]*>)([\s\S]*?)(<\/script>)/gi, (was, tag, text, end) => (isData(tag) ? was : tag + script(text, home) + end));
  html = await shSwap(html, /(<style\b[^>]*>)([\s\S]*?)(<\/style>)|\sstyle\s*=\s*"[^"]*url\([^"]*"/gi, async m => (m[1] ? m[1] + await styles(m[2], home, []) + m[3] : styles(m[0], home, [])));
  if (!taken.size) return html;
  const imports = { ...(map && map.imports) };
  for (const path of taken) { const to = await one(path, []); if (to) imports[name(path)] = to; }
  for (const [k, v] of named) imports[k] = imports[name(place(home, v))] || v;
  if (map) html = html.replace(own[0], '');
  const at = shfWhole(html) && (/<head(?:\s[^>]*)?>/i.exec(html) || /<html(?:\s[^>]*)?>/i.exec(html) || /<!doctype[^>]*>/i.exec(html)), n = at ? at.index + at[0].length : 0;
  return `${html.slice(0, n)}<script type="importmap">${shfJson({ ...map, imports })}</script>${html.slice(n)}`;
}
// (what of it could not be read)
const shLostSay = it => { const all = [...(it.lost || [])], home = String(it.path || '').replace(/[^/]*$/, ''), names = all.slice(0, 4).map(p => (home && p.startsWith(home) ? p.slice(home.length) : p)).join(tt('、', ', ')); return all.length ? `<p class="hint sh-cut">${esc(tt(`它要用的 ${all.length} 个文件没有读到：${names}${all.length > 4 ? ' 等' : ''}`, `${all.length === 1 ? 'A file' : `${all.length} files`} it uses could not be read: ${names}${all.length > 4 ? ' …' : ''}`))}</p>` : ''; };
const SH_PAGE_MOST = 4 << 20;
async function shPageOf(it) { const w = await it.words(SH_PAGE_MOST); if (w.cut) throw new Error(tt(`它有 ${shBytes(w.size)}，太大，不在这里显示`, `It is ${shBytes(w.size)}, too large to be shown here`)); return w.text; }
shKind({
  id: 'visualize', name: ['页面', 'Page'], mark: ['visualize'], dir: ['codex-inline-vis'], sign: SHI.page, both: true, lang: 'html', out: true,
  async draw(el, it) {
    const a = it.arg || {}, path = a.path || a.file || a.src;
    if (typeof path !== 'string' || !path) throw new Error(tt('它没有说是哪个文件', 'It does not say which file'));
    const file = (it.file = new ShThing({ from: it.from, path, ok: it.ok, row: this, way: 'codex', key: `${it.key}:${path}` })), html = await shNear(await shPageOf(file), file);
    file.name = (typeof a.title === 'string' && a.title) || shTitleOf(html, path);
    const box = shPutable(shBox(el, { bare: true, sign: SHI.page, name: file.name, title: path, cls: a.mode === 'wide' ? 'wide' : '', acts: ['again', 'source', 'open'] }));
    box.insertAdjacentHTML('afterend', shLostSay(file));
    await shPage(box, html, { way: 'codex', title: file.name, key: file.key });
  },
  async view(el, it) { el.classList.add('fill'); const html = it.html || await shNear(await shPageOf(it), it); el.insertAdjacentHTML('afterbegin', shLostSay(it)); await shPage(el, html, { way: it.way || 'codex', title: it.name, key: it.key, high: true }); },
  source: it => it.file.text(),
  acts: { put: shPutState, open: el => shOpen(el.shIt.file, el) },
});
shKind({
  id: 'widget', name: ['图示', 'Visual'], tool: [/(?:^|__)show_widget$/], sign: SHI.page, both: true, lang: 'html', out: true,
  async draw(el, it, at) {
    const s = await shStepOf(it, at, true);
    if (!s) return false;
    const g = s.given || {}, html = String(g.widget_code || '');
    if (s.bad) { it.file = shFailed(el, it, s, shName(this)); return true; }  // (it was not shown to anybody: why, and what it was given)
    if (!html.trim()) throw new Error(tt('它是空的', 'It is empty'));
    const name = String(g.title || '').replace(/[_-]+/g, ' ').trim() || shName(this), file = (it.file = new ShThing({ from: it.from, raw: html, html, name, ext: 'html', row: this, way: 'claude', key: it.key }));
    await shPage(shPutable(shBox(el, { bare: true, sign: SHI.page, name, acts: ['again', 'source', 'open'] })), html, { way: 'claude', title: name, key: file.key });
    return true;
  },
  async view(el, it) { el.classList.add('fill'); await shPage(el, it.html, { way: 'claude', title: it.name, key: it.key, high: true }); },
  source: it => it.file.raw,
  acts: { put: shPutState, open: el => shOpen(el.shIt.file, el) },
});
// (a file of HTML: a whole page, or a piece of one)
shKind({ id: 'page', name: ['网页', 'Web page'], ext: ['html', 'htm', 'xhtml'], sign: SHI.page, both: true, lang: 'html', async view(el, it) { el.classList.add('fill'); const html = await shNear(await shPageOf(it), it); el.insertAdjacentHTML('afterbegin', shLostSay(it)); await shPage(el, html, { way: shfWhole(html) ? 'html' : 'codex', title: it.name, high: true }); }, draw(el, it) { shCard(el, it); } });
shKind({
  id: 'svg', name: ['图形', 'Drawing'], fence: ['svg'], ext: ['svg'], sign: SHI.pic, both: true, lang: 'xml',
  async draw(el, it, at) {
    const text = it.raw !== null ? it.raw : await it.text();
    if (it.kind === 'media') { const a = shPic(it, ''); await shSvg(a, text); a.firstChild.alt = it.alt || it.name; a.href = a.firstChild.src; el.appendChild(a); return; }  // (named as a picture: it is one)
    if (at) shOpens(await shSvg(shBox(el, { bare: true, sign: SHI.pic, name: it.name || shName(this), title: it.path, acts: ['source', 'open'] }), text)); else await shSvg(el, text, true);
  },
});
// (a drawing in the conversation is as wide as there is room: pressed, it is looked at large. To Safari a finger on what is no
// control is no press, unless that listens itself)
const shOpens = img => { img.dataset.sh = 'open'; img.title = tt('点开看大图', 'Look at it large'); img.addEventListener('click', () => {}); };
// (a drawing as a picture: nothing in it runs, and it asks for nothing)
async function shSvg(el, text, big) {
  if (!/<svg[\s>]/i.test(text)) throw new Error(tt('里面没有图形', 'There is no drawing in it'));
  const img = document.createElement('img'), whole = /<svg[^>]*\sxmlns=/i.test(text) ? text : text.replace(/<svg/i, '<svg xmlns="http://www.w3.org/2000/svg"'), up = shWait(img, 'load', { at: 1 });
  img.className = 'sh-svg'; img.alt = tt('图形', 'Drawing');
  // (one that says no width of its own is as wide as what it measures, a small one larger; never wider than its place)
  const tag = (/<svg[^>]*>/i.exec(whole) || [''])[0], box = /\sviewBox\s*=\s*["']\s*[-+\d.e]+[\s,]+[-+\d.e]+[\s,]+([\d.e+]+)/i.exec(tag);
  if (!/\swidth\s*=\s*["']?\s*[\d.]+\s*(?:px)?\s*["'\s>]/i.test(tag)) img.style.width = `${Math.max(big ? 480 : 200, box ? Math.ceil(+box[1]) || 0 : 640)}px`;
  img.src = 'data:image/svg+xml;charset=utf-8,' + encodeURIComponent(whole);
  el.appendChild(img);
  await up;
  if (big) shOwn(img, { words: true });
  return img;
}

// ---------- Markdown ----------
const SH_DOC_MOST = 4 << 20;
shKind({
  id: 'doc', name: ['文档', 'Document'], ext: ['md', 'markdown', 'mdx', 'mdown'], both: true, lang: 'markdown',
  async view(el, it) {
    const w = await it.words(SH_DOC_MOST), [names, front, text] = mdFront(w.text.replace(/\r\n?/g, '\n'));
    el.classList.add('fl-md'); shHome(el, it);
    el.innerHTML = `${shCutSay(w)}${names.length ? `<details class="md-more md-front"><summary>${esc(tt('文件头：', 'In front: ') + names.slice(0, 6).join(', ') + (names.length > 6 ? ' …' : ''))}</summary>${shFence(front, 'yaml')}</details>` : ''}${md(text, true)}`;
  },
  draw(el, it) { shCard(el, it); },
});

// ---------- what only its own app can use ----------
shKind({ id: 'cite', name: ['出处', 'Source'], mark: ['cite', 'filecite', 'navlist'], inline: true, quick: () => true, draw() {} });

// (everything there is a kind for is known by now: places begin)
shStart();
