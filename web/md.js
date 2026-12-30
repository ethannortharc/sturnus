// Markdown, as agents write it: escaped first, then formatted. No HTML of theirs runs (a few plain marks, `<kbd>` and its
// like, are let through with nothing in them); links lead to http(s), or to a file, which show.js opens.
//
// What is more than words gets a PLACE here, `<x-show kind="math"><code>x^2</code></x-show>`: a formula, a diagram, code, a
// picture, a page made for the conversation. It holds what was written, and that is what one sees until show.js has drawn
// it, and where it cannot.
'use strict';
const mdPlace = (kind, raw, more) => `<x-show kind="${kind}"${Object.entries(more || {}).map(([k, v]) => (v ? ` data-${k}="${esc(v)}"` : '')).join('')}>${raw}</x-show>`;
let MD = { notes: new Map(), refs: new Map(), used: [], met: new Set(), far: 0 };  // (of the text that is being read: its notes, the addresses it names once, the notes met so far, and which of all these were)
// (code, links and addresses are put by as they are done, `\u0001N\u0002` in their place: what is bold may go around them,
// and no mark inside one of them means anything. RAW: a text again as it was written, for what is no part of the sentence)
function mdInline(t) {
  const done = [], was = [], put = (h, raw) => `\u0001${(was.push(raw || ''), done.push(h)) - 1}\u0002`, back = h => h.replace(/\u0001(\d+)\u0002/g, (_, n) => back(done[n]));
  put.raw = s => s.replace(/\u0001(\d+)\u0002/g, (_, n) => was[n]);
  const a = (u, words) => `<a href="${u}" target="_blank" rel="noopener noreferrer">${words}</a>`;
  let h = String(t).replace(/[\u0001\u0002]/g, '').split('\n').map(l => mdCode(l, c => put(`<code>${esc(c)}</code>`, '`' + c + '`'))).join('\n');
  h = esc(mdFiles(mdTexIn(mdDirs(mdMarks(h, put), put), put), put, a));
  h = mdLinks(h, (words, u) => put(a(u, mdStress(words))));
  h = h.replace(/\[([^[\]\n]+)\]\[([^[\]\n]*)\]/g, (all, words, ref) => { const u = mdRef(ref || words); return u ? put(a(esc(u), mdStress(words))) : all; });
  if (MD.refs.size) h = h.replace(/\[([^[\]\n]+)\](?![[(])/g, (all, words) => { const u = mdRef(words); return u ? put(a(esc(u), /^\d+$/.test(words) ? all : mdStress(words))) : all; });  // (named by its words alone, `[docs]`; a number keeps its brackets: a source, not a quantity)
  h = h.replace(/\[\^([^[\]\s]{1,60})\]/g, (all, key) => { const n = mdNote(key); return n ? put(`<sup class="md-n" title="${esc(MD.notes.get(key).slice(0, 300))}">${n}</sup>`) : all; });
  h = h.replace(MD_ADDRESS, (all, before, u, at) => {
    const own = mdAddress(u, h.slice(Math.max(0, at - 200), at) + before, h.slice(at + all.length, at + all.length + 9));
    return MD_HOST.test(own) ? before + put(a(own, own)) + u.slice(own.length) : all;
  });
  return back(mdStress(mdTags(h)));
}
// (Codex sets apart what its own app draws by three characters that show as nothing: `\ue200visualize\ue202{…}\ue201`, a name
// and what it was given)
const mdMarks = (h, put) => (h.includes('\ue200') ? h.replace(/\ue200([\w.:-]+)((?:\ue202[^\ue200-\ue202]*)*)\ue201/g, (all, name, given) => { given = put.raw(given); return put(mdPlace('mark', `<code>${esc(name + given.replace(/\ue202/g, ' '))}</code>`, { name, arg: given.slice(1) })); }) : h);
// (a formula within a line: `\(x\)`, `$$x$$`, and `$x$` where that reads like one. Two prices in a sentence are none: one
// begins right after its mark and ends right before the other, no letter or figure stands next to them, and what is between
// has something of a formula)
const mdTex = (x, wide) => mdPlace('math', `<code>${esc(x)}</code>`, { wide: wide ? '1' : '' });
function mdTexIn(h, put) {
  if (h.includes('\\(')) h = h.replace(/\\\(((?:[^\\\n]|\\[^\n()])+)\\\)/g, (all, x) => put(mdTex(x.trim())));
  if (h.includes('\\[')) h = h.replace(/\\\[((?:[^\\\n]|\\[^\n[\]])+)\\\]/g, (all, x) => put(mdTex(x.trim(), true)));
  if (!h.includes('$')) return h;
  return h.replace(/\$\$([^$\n]+)\$\$/g, (all, x) => (x.trim() ? put(mdTex(x.trim(), true)) : all))
    .replace(/(^|[^\\$\w])\$([^\s$]|[^\s$][^$\n]*[^\s$\\])\$(?![\w$])/g, (all, before, x) => (mdIsTex(x) ? before + put(mdTex(x)) : all));
}
const mdIsTex = x => !/[\u3000-\u30ff\uff00-\uffef]/.test(x) && (/\\[a-zA-Z]|[\^_]/.test(x) || (!/[\u4e00-\u9fff]|[A-Za-z]{4}/.test(x)
  && (/^(?:[A-Za-z]'*|-?\d+(?:\.\d+)?%?|[A-Za-z]{1,3}\s*\([^()]*\)|[([{]?-?\w{1,3}(?:\s*,\s*-?(?:\w{1,3}|\.{3}|…))+[)\]}]?)$/.test(x) || /[\w)\]}'|]\s*(?:[=<>≤≥≠≈×·+*/|-]|\\)\s*[\w([{|-]/.test(x))));
// (what Codex writes for its app to act on or to draw: `::name{a="b"}` on a line of its own, `:name[words]{a=b}` within one.
// Only the names show.js has are read so: any other word after a colon is a word)
function mdDirs(h, put) {
  if (typeof shKnows !== 'function' || !/:[a-z][\w-]*[[{]/.test(h)) return h;
  const begins = /(^|[^\w:/]):{1,3}([a-z][\w-]*)(?=[[{])/g;
  let out = '', at = 0;
  for (let m; (m = begins.exec(h)); ) {
    if (!shKnows('dir', m[2])) continue;
    const from = m.index + m[1].length;
    let i = begins.lastIndex, label = '', given = {};
    if (h[i] === '[') { const e = h.indexOf(']', i); if (e < 0 || h.slice(i, e).includes('\n')) continue; label = h.slice(i + 1, e); i = e + 1; }
    if (h[i] === '{') { const g = mdGiven(h, i); if (!g) continue; [given, i] = g; }
    for (const k of Object.keys(given)) given[k] = put.raw(given[k]);
    out += h.slice(at, from) + put(mdPlace('dir', `<code>${esc(put.raw(h.slice(from, i)))}</code>`, { name: m[2], label: put.raw(label), arg: JSON.stringify(given) }));
    at = begins.lastIndex = i;
  }
  return out + h.slice(at);
}
// (what stands between the brackets that begin at I, `{a="b" c=d}`: [{a: 'b', c: 'd'}, where it ends]; null when it is not so)
function mdGiven(s, i) {
  const out = {};
  for (i++; i < s.length; ) {
    while (s[i] === ' ' || s[i] === ',' || s[i] === '\t') i++;
    if (s[i] === '}') return [out, i + 1];
    const m = /^([A-Za-z_][\w-]{0,40})\s*=\s*/.exec(s.slice(i, i + 60));
    if (!m) return null;
    i += m[0].length;
    let v = '';
    const q = s[i];
    if (q === '"' || q === "'") {
      for (i++; i < s.length && s[i] !== q; i++) { if (s[i] === '\\' && /["'\\n]/.test(s[i + 1] || '')) v += s[++i] === 'n' ? '\n' : s[i]; else v += s[i]; }  // (any other mark after a backslash belongs to what is quoted: `\d+`)
      if (s[i++] !== q) return null;
    } else while (i < s.length && !/[\s},]/.test(s[i])) v += s[i++];
    out[m[1]] = v;
  }
  return null;
}
// (pictures, film and sound, `![words](place)`, and links to files, `[words](/path/app.py:12)`. An address of http(s) is left
// to `mdLinks`, unless it stands in <> or has a title behind it)
function mdFiles(h, put, a) {
  if (!h.includes('](')) return h;
  h = h.replace(/\[!\[([^[\]\n]*)\]\([^()\n]*\)\](?=\()/g, (all, words) => `[${words || '🖼'}]`);  // (a picture that is a link: a badge. Its words are the link)
  const begins = /(!?)\[([^[\]\n]*)\]\(/g;
  let out = '', at = 0;
  for (let m; (m = begins.exec(h)); ) {
    const d = mdDest(h, begins.lastIndex);
    if (!d) continue;
    const web = /^https?:\/\//i.test(d.to), f = web ? null : mdFile(d.to);
    // (where a file is, in sight only where nobody can open it: show.css)
    const said = put.raw(m[2]), at_ = f && !said.includes(f.path) ? `<span class="mf-p"> (${esc(d.to)})</span>` : '';
    let html = '';
    if (m[1]) { if (web || f || /^data:image\/(?:png|jpeg|gif|webp|avif);base64,[\w+/=]+$/i.test(d.to)) html = mdPlace('media', `<code>${esc(said || d.to.slice(0, 200))}</code>${said ? at_ : ''}`, { src: web || !f ? d.to : f.path, alt: said, title: d.title }); }
    else if (f && m[2]) html = `<a class="mf" role="link" tabindex="0" data-f="${esc(f.path)}"${f.line ? ` data-l="${f.line}"` : ''} title="${esc(d.to)}">${mdStress(esc(m[2]))}${f.line && !said.includes(f.line) ? `<i>:${f.line}</i>` : ''}</a>${at_}`;
    else if (web && m[2] && d.odd) html = a(esc(d.to), mdStress(esc(m[2])));
    if (!html) continue;
    out += h.slice(at, m.index) + put(html);
    at = begins.lastIndex = d.end;
  }
  return out + h.slice(at);
}
// (where a link or a picture leads, from I, behind its bracket: up to the bracket that closes it, or within <>; a title may
// follow. A path with spaces and no <> goes on to the end of its name)
function mdDest(s, i) {
  let to = '', odd = false;
  const line = s.slice(i, i + 4000).split('\n')[0];
  if (line[0] === '<') { const e = line.indexOf('>'); if (e < 0) return null; to = line.slice(1, e); odd = true; i += e + 1; }
  else {
    let n = 0;
    for (let deep = 0; n < line.length && line[n] > ' '; n++) { if (line[n] === '(') deep++; else if (line[n] === ')' && !deep--) break; }
    const spaced = line[n] === ' ' && /^(?:\/|~\/|file:\/\/)[^()]*\.\w{1,10}(?::\d+)?(?=\))/.exec(line);
    to = spaced ? spaced[0] : line.slice(0, n);
    i += to.length;
  }
  const t = /^[ \t]*(?:"([^"\n]*)"|'([^'\n]*)')?[ \t]*\)/.exec(s.slice(i, i + 600));
  return t && to ? { to, title: t[1] || t[2] || '', odd: odd || t[0].length > 1, end: i + t[0].length } : null;
}
// (a file's place as agents write it: whole, from the person's folder (~), or within the session's; the line behind it as
// `:12`, `:12:5`, `:12-20` or `#L12`. Null for an address of another kind)
function mdFile(d) {
  d = d.replace(/^file:\/\/(?:localhost)?(?=\/)/i, '');
  if (!d || /^[a-z][a-z0-9+.-]*:(?!\d)/i.test(d) || /^(?:[#?]|\/\/)/.test(d)) return null;
  const m = /^(.*?)(?::(\d+)(?::\d+)?(?:-\d+(?::\d+)?)?|#L(\d+)(?:C\d+)?(?:-L?\d+(?:C\d+)?)?|#[^#/]*)?$/.exec(d), path = m[1];
  if (!path || !(/^(?:\/|~\/|\.{1,2}\/)/.test(path) || /\/|\.\w{1,10}$/.test(path))) return null;
  return { path, line: m[2] || m[3] || '' };
}
// (the plain marks of HTML, each with what closes it, and signs written by their names. One that is never closed stays text:
// it would go on over the rest of the page)
const MD_TAG = /&lt;(\/?)(kbd|sub|sup|mark|ins|del|em|strong|small|samp|var|ruby|rt|rp|[bius])&gt;/gi;
function mdTags(h) {
  if (h.includes('&amp;')) h = h.replace(/&amp;(#\d{1,6}|#x[\da-f]{1,5}|[a-z]{2,8}\d{0,2});/gi, '&$1;');
  if (!h.includes('&lt;')) return h;
  h = h.replace(/&lt;br\s*\/?&gt;/gi, '<br>');
  const open = [], good = new Set();
  for (const m of h.matchAll(MD_TAG)) {
    const tag = m[2].toLowerCase();
    if (!m[1]) open.push([tag, m.index]);
    else { let k = open.length - 1; while (k >= 0 && k > open.length - 9 && open[k][0] !== tag) k--; if (k >= 0 && open[k] && open[k][0] === tag) { good.add(open[k][1]).add(m.index); open.length = k; } }
  }
  return good.size ? h.replace(MD_TAG, (all, shut, tag, at) => (good.has(at) ? `<${shut}${tag.toLowerCase()}>` : all)) : h;
}
// (code within a line: between a row of marks and the next row of as many. PAST, for a text with HTML: where the remark that
// begins at a place ends, and it is left out. The one of the two that begins first holds the marks of the other)
function mdCode(l, put, past) {
  const rows = [...l.matchAll(past ? /`+|<!--/g : /`+/g)], next = {}, shut = [];
  for (let i = rows.length; i--; ) { const n = rows[i][0]; shut[i] = rows[next[n]]; next[n] = i; }
  let out = '', at = 0;
  for (let i = 0; i < rows.length; i++) {
    const from = rows[i].index, end = shut[i], n = rows[i][0].length;
    if (from < at) continue;
    if (rows[i][0][0] === '<') { const to = past(from); if (to > from) { out += l.slice(at, from); at = to; } continue; }
    if (!end) continue;
    const c = l.slice(from + n, end.index);
    out += l.slice(at, from) + put(n > 1 && c[0] === ' ' && c.endsWith(' ') && c.trim() ? c.slice(1, -1) : c, l.slice(from, end.index + n));
    at = end.index + n;
  }
  return out + l.slice(at);
}
// (`[words](address)`: the address goes on to the bracket that closes it, whatever pairs of brackets are in it)
function mdLinks(h, link) {
  const begins = /\[([^[\]\n]+)\]\((?=https?:\/\/)/g;
  let out = '', at = 0;
  for (let m; (m = begins.exec(h)); ) {
    const from = begins.lastIndex, most = Math.min(h.length, from + 4000);
    let i = from, deep = 1;
    for (; i < most && h[i] > ' ' && h[i] !== '\u00a0' && h[i] !== '\u3000'; i++) if (h[i] === '(') deep++; else if (h[i] === ')' && !--deep) break;
    if (deep) continue;
    out += h.slice(at, m.index) + link(m[1], h.slice(from, i));
    at = begins.lastIndex = i + 1;
  }
  return out + h.slice(at);
}
// (an address as it stands in a sentence. What is not ASCII belongs to it where a part of it begins with it, `/资料/说明.pdf`
// and `?q=蓝牙`, but for a word that only joins sentences; where the part goes on after it, `/2026年报.pdf`, or begins
// with a date, `/7月更新`; in the name of a page that has its kind in brackets, `/苹果_(公司)`; and in the name of the
// machine, `www.例子.公司`. Else it is the sentence that goes on; and what stands right before another address is always
// the sentence's)
const [MD_ADDRESS, MD_HOST] = (() => {
  const w = '[^\\x00-\\x7f\\p{P}\\p{S}\\p{Z}\\p{C}]', no = '(?![的了吗吧呢也但而与及或和是就这那然即里])', kind = `_\\((?:${w}|[\\w-])+\\)`, label = `(?:${w}|(?!https?://)[\\w-])`;
  const rest = `(?:${w}|·(?=${w})|${kind}|(?!https?://)[\\w~%+-])*(?:\\.[A-Za-z0-9]+)*`, part = `${no}${w}${rest}`;
  const host = `(?:(?:[A-Za-z0-9-]+\\.)*${no}${w}${label}*(?:\\.${label}+)+|[A-Za-z0-9-]+\\.${no}${w}+)`;
  return [new RegExp(`(^|[^A-Za-z0-9])(https?://(?:${host}(?=[/:?#\\p{P}\\p{Z}]|${w}https?://|$))?(?:&#39;(?=[A-Za-z0-9])|${kind}|[/=#_-]${part}|/\\d{1,4}[年月]${rest}|${no}${w}+(?=\\.[A-Za-z0-9]|/[A-Za-z0-9]|/${w})|[,;](?!https?://)|(?:&amp;|(?!https?://)[\\w\\-.~:/?#[\\]@!$()*+=%{}])(?:https?://)?)*(?!https?://))`, 'gu'),
    new RegExp(`^https?://(?:[A-Za-z0-9[]|${host})`, 'u')];
})();
const mdStress = h => h.replace(/\*\*([^*\n]+)\*\*/g, '<b>$1</b>').replace(/(^|[^*\w])\*([^*\n]+)\*(?!\w)/g, '$1<i>$2</i>').replace(/~~([^~\n]+)~~/g, '<s>$1</s>')
  .replace(/(^|[\s(（「，。、：；！？])(__?)([^\s_](?:[^_\n]*[^\s_])?)\2(?=$|[\s)）」，。、：；！？!?]|[.,:;](?!\w))/g, (all, b, m, x) => (m === '_' ? `${b}<i>${x}</i>` : `${b}<b>${x}</b>`));  // (not `__init__.py`, not `/_build_/`)
// (what of U is the address, between BEFORE and AFTER: without the marks that end the sentence, without a bracket that is
// not opened and closed in it, and what stands behind one that is only opened. Marks of stress at its end are its own,
// unless there are such before it, or a word right after them. Of a word of two letters between it and the next address
// the first is not its own either)
function mdAddress(u, before, after) {
  if (/^[^\x00-\x7f]https?:\/\//.test(after) && /^(?:以及|还有|然后|或者|而是|改成|改为|换成|搬到|转到|指向|参见)$/.test(u.slice(-1) + after[0])) u = u.slice(0, -1);
  const open = [];
  for (let i = 0; i < u.length; i++) if (u[i] === '(') open.push(i); else if (u[i] === ')') open.pop();
  if (open.length) u = u.slice(0, open[0]);
  const word = /^[^\s\p{P}\p{S}]/u.test(after), had = (re, mark) => re.test(before) || before.endsWith(mark);
  const line = had(/(?:^|[^\w])_[^_\s]*(?:\s[^_]*)?$/, '_'), star = word || had(/\*[^*\s][^*]*$/, '*'), struck = word || had(/~~[^~\s][^~]*$/, '~~');
  const n = c => u.split(c).length - 1, over = { ')': n(')') - n('('), ']': n(']') - n('['), '}': n('}') - n('{') };
  for (let end = u.length; ; ) {
    const c = u[end - 1];
    if (u.endsWith('&amp;', end)) end -= 5; else if (over[c] > 0) { over[c] -= 1; end -= 1; } else if ('.,:;!?'.includes(c) || (c === '_' && line) || (c === '*' && star)) end -= 1; else if (struck && u.endsWith('~~', end)) end -= 2; else return u.slice(0, end);
  }
}
// (blocks: fenced code, headings by level, lists that nest by how far in they begin and go on over an empty line,
// quotes, tables, rules, paragraphs)
const MD_ITEM = /^(\s*)([-*+]|\d{1,9}[.)])(?:\s+|$)(.*)$/;
const mdCol = l => l.match(/^[ \t]*/)[0].replace(/\t/g, '    ').length;  // (how far in a line begins)
const mdRule = l => /^\s*([-*_])(\s*\1){2,}\s*$/.test(l);
const mdItem = l => (mdRule(l) ? null : MD_ITEM.exec(l));
// (a line that begins a block of code: its marks, three or more, and what it says after them; the line that closes it has
// as many or more, and nothing else. And a line without its first N columns of space, as far as it has them)
const mdFence = l => /^\s*(`{3,}(?=[^`]*$)|~{3,}(?=[^~]*$))(.*)$/.exec(l);
const mdBox = l => /^\[([ xX])\]\s+/.exec(l);  // (the box of a task, where an item begins)
const mdOpens = (l, item) => {  // (also one that is the first of an item)
  for (let m, n = 0; n < 30 && (m = mdItem(l)); n++) { l = m[3]; item = true; }
  const box = item && mdBox(l);
  return mdFence(box ? l.slice(box[0].length) : l);
};
const mdShut = (l, f) => { const m = /^\s*(`{3,}|~{3,})\s*$/.exec(l); return !!m && m[1][0] === f[1][0] && m[1].length >= f[1].length; };
// (the first line from the K-th on that begins or closes code; '': none does)
const mdMarksIn = lines => {
  let marks = null;
  return k => {
    if (!marks) for (let n = (marks = new Int32Array(lines.length + 1).fill(lines.length)).length - 1; n--; ) marks[n] = mdFence(lines[n]) ? n : marks[n + 1];
    return lines[marks[k]] || '';
  };
};
// (code that begins in an item of a list and meets, at line I, one that is no part of the item, which begins at BASE: a file
// written from a command is closed further on, in the item or right after such lines. Else the code ends where the item does)
const mdGoes = (lines, i, base, marksFrom) => { const next = marksFrom(i); return /[`~]\s*$/.test(next) && (mdCol(next) >= base + 2 || !!lines[i - 1].trim()); };
// (is a line in a block of code, or the first or the last of one? Asked of the I-th, or of L, what is left of it, one after
// another, by those that go through a text before its blocks are made, and answered as these will have it)
function mdCoded(lines) {
  const lists = [], marksFrom = mdMarksIn(lines);  // (the lists one is in: where their items begin, whether they are numbered)
  let code = null;
  return (i, l = lines[i]) => {
    if (!l.trim()) return !!code;
    if (code && mdShut(l, code)) { code = null; return true; }
    const col = mdCol(l), at = lists.findIndex(x => col < x.base + 2), own = lists[at];
    let m = mdItem(l), base = col;
    const next = !!own && !!m && col >= own.base && /\d/.test(m[2]) === own.ordered;
    if (code && (!own || (!next && (own.goes ??= mdGoes(lines, i, own.base, marksFrom))))) return true;
    if (own) lists.length = at + (next ? 1 : 0);
    for (let n = 0; m && n < 30; n++) {  // (an item may begin with an item)
      if (n || !next) lists.push({ base, ordered: /\d/.test(m[2]) });
      base += m[2].length + 1; m = mdItem(m[3]);
    }
    code = mdOpens(l);
    if (code) for (const x of lists) x.goes = null;
    return !!code;
  };
}
const mdCodeOf = (f, code) => mdPlace('fence', `<pre><code>${esc(code)}</code></pre>`, { lang: ((/^\s*\{?\.?([\w+#-]+)/.exec(f[2]) || [])[1] || '').toLowerCase() });  // (the word behind the marks says what it is)
// (a formula on lines of its own, from the one at I: between `$$` and `$$`, or `\[` and `\]`: {tex, to: the line after it}; and
// a part to be opened, `<details>` to its end)
function mdTexFrom(lines, i) {
  const m = /^\s*(\$\$|\\\[)(.*)$/.exec(lines[i]), shut = m && (m[1] === '$$' ? '$$' : '\\]'), rest = s => /^[.,;，。；]?$/.test(s.trim());
  if (!m) return null;
  const own = m[2].indexOf(shut), tex = [m[2]];
  if (own >= 0) return own && rest(m[2].slice(own + 2)) ? { tex: m[2].slice(0, own).trim(), to: i + 1 } : null;
  for (let k = i + 1; k < lines.length && k < i + 300; k++) {
    const at = lines[k].indexOf(shut);
    if (at < 0) { tex.push(lines[k]); continue; }
    tex.push(lines[k].slice(0, at));
    return rest(lines[k].slice(at + 2)) && tex.join('').trim() ? { tex: tex.join('\n').trim(), to: k + 1 } : null;
  }
  return null;
}
const MD_MORE = /^\s*<details(\s+open)?\s*>/i;
function mdMoreFrom(lines, i, deep) {
  if (!MD_MORE.test(lines[i]) || MD.far > 30000) return null;  // (a row of them never closed is not looked through again from each)
  const n = (l, re) => (l.match(re) || []).length;
  let k = i, open = 0;
  for (; k < lines.length && k < i + 3000; k++, MD.far++) { open += n(lines[k], /<details(?:\s+open)?\s*>/gi) - n(lines[k], /<\/details\s*>/gi); if (open <= 0) break; }
  if (open > 0 || k >= lines.length) return null;
  const all = lines.slice(i, k + 1).join('\n').replace(MD_MORE, '').replace(/<\/details\s*>\s*$/i, ''), s = /<summary>([\s\S]*?)<\/summary>/i.exec(all);
  return { html: `<details class="md-more"${/^\s*<details\s+open/i.test(lines[i]) ? ' open' : ''}><summary>${s ? mdInline(s[1].replace(/\s+/g, ' ').trim()) : '…'}</summary>${mdBlocks((s ? all.slice(0, s.index) + all.slice(s.index + s[0].length) : all).split('\n'), deep + 1)}</details>`, to: k + 1 };
}
function mdCut(l, n) { let i = 0, c = 0; while (c < n && (l[i] === ' ' || l[i] === '\t')) c += l[i++] === '\t' ? 4 : 1; return ' '.repeat(Math.max(0, c - n)) + l.slice(i); }
const mdWide = s => [...String(s).replace(/<[^>]*>/g, '')].reduce((n, c) => n + (c.charCodeAt(0) > 0x2e7f ? 2 : 1), 0);  // (a width in half-squares)
function mdBlocks(lines, deep = 0) {
  if (deep > 30) return `<p>${lines.map(mdInline).join('<br>')}</p>`;  // (thirty quotes or lists in one another: a row of marks, not a text)
  const out = [];
  let i = 0;
  const isRow = l => /^\s*\|.*\|\s*$/.test(l), under = l => !!l && l.includes('|') && /^\|?\s*:?-+:?\s*(?:\|\s*:?-+:?\s*)*\|?$/.test(l.trim());
  const bare = k => !isRow(lines[k]) && lines[k].includes('|') && under(lines[k + 1]);  // (also a table without bars at its edges)
  const isHead = k => (isRow(lines[k]) && (/^\s*(?:\|\s*)?:?-{3,}/.test(lines[k + 1] || '') || under(lines[k + 1]))) || bare(k);
  const block = l => /^\s*(#{1,6}\s|>|\$\$|\\\[)/.test(l) || !!mdFence(l) || mdRule(l) || !!mdItem(l) || MD_MORE.test(l);
  const marksFrom = mdMarksIn(lines);
  let own = null;
  while (i < lines.length) {
    const l = lines[i], f = mdFence(l);
    if (f) {
      const code = [], far = mdCol(l);
      for (i++; i < lines.length && !mdShut(lines[i], f); i++) code.push(mdCut(lines[i], far));
      i++;
      out.push(mdCodeOf(f, code.join('\n')));
    } else if (/^\s*#{1,6}\s+/.test(l)) {
      const h = /^\s*(#{1,6})\s+/.exec(l);
      let words = l.slice(h[0].length).trimEnd(), n = words.length;
      while (words[n - 1] === '#') n--;
      if (!n || words[n - 1].trim() === '') words = words.slice(0, n).trimEnd();  // (the marks that may close it, not those of a word: C#)
      out.push(`<h6 class="h${Math.min(h[1].length, 4)}">${mdInline(words)}</h6>`); i++;
    } else if (mdRule(l)) {
      out.push('<hr>'); i++;
    } else if (mdItem(l)) {
      // (one list: its items begin where this one does, and are of its kind; what begins further in belongs to the
      // item above it — its own lines, a list within it, code — and is read as blocks of its own)
      const first = mdItem(l), base = mdCol(l), ordered = /\d/.test(first[2]), items = [];
      const mine = k => { const m = mdItem(lines[k]), c = mdCol(lines[k]); return m && c >= base && c <= base + 1 && ordered === /\d/.test(m[2]) ? m : null; };
      const plain = s => !!s.trim() && !block(s) && !isRow(s);
      let code = null, goes = null;  // (the block of code within the item above that its lines are in; whether it goes on over lines at the margin)
      while (i < lines.length) {
        const cur = lines[i], col = mdCol(cur), m = mine(i);
        if (m) {
          const it = Object.assign([m[3], col + m[2].length + 1], { open: plain(m[3]) });
          code = mdOpens(m[3], true); goes = null; i++;
          if (code) {  // (code that begins with the item: its lines begin where its marks do, or, all of them, less far in)
            const own = mdItem(m[3]) ? m[3] : code[0].trimStart();
            it.far = cur.slice(0, cur.length - own.length).replace(/\t/g, '    ').length;
            for (let k = i; k < lines.length && !mine(k) && !mdShut(lines[k], code); k++) if (lines[k].trim() && mdCol(lines[k]) >= base + 2) it.far = Math.min(it.far, mdCol(lines[k]));
          }
          items.push(it); continue;
        }
        if (!items.length) break;
        const it = items[items.length - 1];
        if (code) {  // (each as it is, up to the line that closes it. Never closed within the item, it ends where the item does)
          const shut = mdShut(cur, code);
          if (!shut && col < base + 2 && cur.trim() && !(goes ??= mdGoes(lines, i, base, marksFrom))) { while (it.length > 2 && !it[it.length - 1].trim()) it.pop(); break; }
          it.push(mdCut(cur, it.far ?? it[1])); it.open = false;
          if (shut) code = it.far = null;
          i++; continue;
        }
        if (!cur.trim()) {  // (an empty line: the list goes on when what follows is its next item, or still inside this one)
          let j = i + 1;
          while (j < lines.length && !lines[j].trim()) j++;
          if (j < lines.length && !mine(j) && mdCol(lines[j]) >= base + 2) { it.push(''); it.open = false; i = j; continue; }
          if (j < lines.length && mine(j)) { i = j; continue; }
          break;
        }
        if (col < base + 2) break;
        const d = cur.replace(/\t/g, '    ').slice(Math.min(col, it[1]));
        code = mdOpens(d); goes = null;
        const words = plain(d);
        if (words && it.open) it[it.length > 2 ? it.length - 1 : 0] += ' ' + d.trim(); else it.push(d);  // (a line of the same sentence, wrapped)
        it.open = words;
        i++;
      }
      const lis = items.map(it => {
        let [head, , ...rest] = it, box = mdBox(head);
        if (box) head = head.slice(box[0].length);
        let h = mdBlocks([head, ...rest], deep + 1);
        if (h.startsWith('<p>') && h.indexOf('<p>', 3) < 0) h = h.replace(/^<p>([\s\S]*?)<\/p>/, '$1');  // (a single line of words needs no paragraph of its own)
        return box ? `<li class="tk"><span class="tkb">${box[1] === ' ' ? '☐' : '☑'}</span>${h}</li>` : `<li>${h}</li>`;
      }).join('');
      const n = ordered ? parseInt(first[2], 10) : 1;
      out.push(ordered ? `<ol${n !== 1 ? ` start="${n}"` : ''}>${lis}</ol>` : `<ul>${lis}</ul>`);
    } else if (/^\s*>/.test(l)) {
      const q = [];
      for (; i < lines.length && /^\s*>/.test(lines[i]); i++) q.push(lines[i].replace(/^\s*>\s?/, ''));
      const name = /^\s*\[!(note|tip|important|warning|caution)\]\s*$/i.exec(q[0]);  // (GitHub's quote with a name; the word is the style's, in the page's language)
      out.push(`<blockquote${name ? ` data-q="${name[1].toLowerCase()}"` : ''}>${mdBlocks(name ? q.slice(1) : q, deep + 1)}</blockquote>`);
    } else if (isHead(i)) {
      // (a short cell stays on one line: a name or a number broken in two reads worse than a table that scrolls)
      // (a bar with a backslash before it is a bar of the text; in a row with more cells than its head, one in code is too)
      const cells = (r, most) => {
        const s = r.trim().replace(/\\\|/g, '\u0001').replace(/^\||\|$/g, '');
        let c = s.split('|');
        if (c.length > most) { const d = s.replace(/`[^`]+`/g, x => x.replace(/\|/g, '\u0001')).split('|'); if (d.length >= most) c = d; }
        return c.map(x => mdInline(x.replace(/\u0001/g, '|').trim()));
      };
      const most = lines[i + 1].trim().replace(/^\||\|$/g, '').split('|').length;
      // (a column is set to the right, or in the middle, where the line under the head says so)
      const side = lines[i + 1].trim().replace(/^\||\|$/g, '').split('|').map(x => (/^\s*:?-+:\s*$/.test(x) ? (/^\s*:/.test(x) ? 'mid' : 'num') : ''));
      const cell = (tag, c, k) => { const of = [mdWide(c) <= 16 ? 'nw' : '', side[k]].filter(Boolean).join(' '); return `<${tag}${of ? ` class="${of}"` : ''}>${c}</${tag}>`; };
      const head = cells(l, most), rows = [], more = bare(i) ? k => lines[k].includes('|') : k => isRow(lines[k]);
      for (i += 2; i < lines.length && more(i); i++) rows.push(cells(lines[i], most));
      out.push(`<table><thead><tr>${head.map((c, k) => cell('th', c, k)).join('')}</tr></thead><tbody>${rows.map(r => `<tr>${r.map((c, k) => cell('td', c, k)).join('')}</tr>`).join('')}</tbody></table>`);
    } else if ((own = mdTexFrom(lines, i))) {
      out.push(mdTex(own.tex, true)); i = own.to;
    } else if ((own = mdMoreFrom(lines, i, deep))) {
      out.push(own.html); i = own.to;
    } else if (!l.trim()) {
      i++;
    } else {
      const para = [mdInline(lines[i++])];
      for (; i < lines.length && lines[i].trim() && !block(lines[i]) && !isHead(i); i++) para.push(mdInline(lines[i]));
      out.push(`<p>${para.join('<br>')}</p>`);
    }
  }
  return out.join('');
}
// (what stands anywhere in a text and is named elsewhere in it: notes, `[^1]: words`, and addresses, `[docs]: https://…`. They
// are taken out, outside of code; the notes that were met stand at the end. ONLY: those of them that the text did name, the
// others stay where they are written)
const mdKey = s => esc(s.trim().replace(/\s+/g, ' ').toLowerCase()).replace(/&amp;(?=(?:amp|lt|gt|quot|#39);)/g, '&');  // (of words as they are written, or escaped already)
function mdTake(lines, only) {
  if (!lines.some(l => /^ {0,3}\[[^\]\n]+\]:\s*\S/.test(l))) return lines;
  const coded = mdCoded(lines), { notes, refs } = MD, mine = k => !only || only.has(k);
  let note = '';
  return lines.filter((l, i) => {
    const code = coded(i), n = !code && /^ {0,3}\[\^([^\]\s]{1,60})\]:\s*(.*)$/.exec(l), r = !code && !n && /^ {0,3}\[([^\]\n^][^\]\n]{0,200})\]:\s*<?(https?:\/\/[^\s>]+)>?(?:\s+(?:"[^"]*"|'[^']*'|\([^)]*\)))?\s*$/.exec(l);
    if (!code && !n && note && /^(?: {2,}|\t)\S/.test(l)) { notes.set(note, `${notes.get(note)} ${l.trim()}`); return false; }
    note = '';
    if (n && !notes.has(n[1]) && mine('^' + n[1])) { note = n[1]; notes.set(note, n[2]); return false; }
    if (r && !refs.has(mdKey(r[1])) && mine(mdKey(r[1]))) { refs.set(mdKey(r[1]), r[2]); return false; }
    return true;
  });
}
const mdNote = key => { if (!MD.notes.has(key)) return 0; if (!MD.used.includes(key)) { MD.used.push(key); MD.met.add('^' + key); } return MD.used.indexOf(key) + 1; };
const mdRef = words => { const key = mdKey(words), u = MD.refs.get(key); if (u) MD.met.add(key); return u; };
function mdNotes() {
  let h = '';
  for (let i = 0; i < MD.used.length; i++) h += `<li>${mdInline(MD.notes.get(MD.used[i]))}</li>`;  // (one may name another, which then stands behind it)
  return h && `<ol class="md-notes">${h}</ol>`;
}
// (a file of Markdown, a README, has HTML in it for how it is laid out: its pictures, films, links and headings are read as
// such, the boxes around them are left out. Not in what someone says: there `<div>` is a word)
function mdHtml(lines) {
  const coded = mdCoded(lines);
  let off = false, film = false;  // (within a remark; of the files a film is there in, one)
  const at = (tag, name) => { const m = new RegExp(`\\s${name}\\s*=\\s*(?:"([^"]*)"|'([^']*)'|([^\\s>]+))`, 'i').exec(tag); return m ? m[1] || m[2] || m[3] || '' : ''; };
  const last = lines.findLastIndex(l => l.includes('-->'));  // (a remark that is never closed is none: it would take the rest with it)
  return lines.map((l, i) => {
    if (off) { const e = l.indexOf('-->'); if (e < 0) return ''; l = l.slice(e + 3); off = false; } else if (coded(i)) return l;
    if (!l.includes('<')) return l;
    const kept = [], all = l;  // (code is as it is written, also where it speaks of such marks)
    let ends = true;  // (whether a remark may end in this line)
    l = mdCode(all, (c, raw) => `\u0001${kept.push(raw) - 1}\u0002`, from => { const e = ends ? all.indexOf('-->', from + 4) : -1; if (e >= 0) return e + 3; ends = false; off = i < last; return off ? all.length : from; });
    return l.replace(/<img\s[^>]*>|<a\s[^>]*>([^[\]<>]*)<\/a>|<h([1-6])(?:\s[^>]*)?>(.*?)<\/h\2>|<\/?(?:div|p|center|span|picture|source|section|article|header|footer|nav|video|audio|figure|figcaption|font|a|h[1-6])(?:\s[^>]*)?\/?>/gi, (all, words, n, head) => {
      if (/^<img/i.test(all)) { const src = at(all, 'src'); return src ? `![${at(all, 'alt').replace(/[[\]]/g, '')}](<${src}>)` : ''; }
      if (/^<\/?(?:video|audio|source)\b/i.test(all)) { const src = all[1] !== '/' && at(all, 'src'), put = src && !(film && /^<source/i.test(all)); film = !!src || film && /^<source/i.test(all); return put ? `![](<${src}>)` : ''; }
      if (n) return `${'#'.repeat(+n)} ${head}`;
      if (words) { const to = at(all.slice(0, all.indexOf('>') + 1), 'href'); return to ? `[${words}](<${to}>)` : words; }
      return '';
    }).replace(/\u0001(\d+)\u0002/g, (_, n) => kept[n]);
  });
}
// (what a file of Markdown says of itself in front, between two lines of `---`: [its names, what stands there, the rest of the
// text]. Only where it is that, a name and a colon and what belongs to them; else it is a part of the text)
function mdFront(text) {
  const m = /^---[ \t]*\n([\s\S]*?)\n---[ \t]*(?:\n|$)/.exec(text), lines = m ? m[1].split('\n') : [], names = lines.map(l => (/^([\w.-][\w .-]{0,60}):(?:\s|$)/.exec(l) || [])[1]).filter(Boolean);
  return names.length && /^[\w.-][\w .-]{0,60}:(?:\s|$)/.test(lines.find(l => l.trim() && l[0] !== '#') || '') && lines.every(l => !l.trim() || /^(?:#|[ \t]|- |[}\]])/.test(l) || /^["']?[\w.-][\w .-]{0,60}["']?:(?:\s|$)/.test(l)) ? [names, m[1], text.slice(m[0].length)] : [[], '', text];
}
function md(src, file) {
  const was = MD, all = String(src ?? '').replace(/[\r\u0001\u0002]/g, '').split(/[\n\u2028\u2029]/), lines = file ? mdHtml(all) : all;
  const read = only => { MD = { notes: new Map(), refs: new Map(), used: [], met: new Set(), far: 0 }; return mdBlocks(mdTake(lines, only)) + mdNotes(); };
  try {
    let h = read();
    for (let n = 0; n < 2 && MD.met.size < MD.notes.size + MD.refs.size; n++) {  // (some are named by nothing: they stay)
      const used = new Set(MD.used);
      if (!n) for (const [name, words] of MD.notes) if (!used.has(name)) mdInline(words);  // (and what these name is named)
      h = read(MD.met);
    }
    return `<div class="md">${h}</div>`;
  } finally { MD = was; }
}
