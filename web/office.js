// Files of Excel, Word and PowerPoint, notebooks and archives, read in the page itself: nothing is sent anywhere, and no
// other program is asked (docs/design/briefs/75). kinds.js loads this when the first of them is opened.
//
// An Office file is an archive of XML. What is drawn from it is made here, piece by piece: words are written as words, a
// colour, a size and a name of a font are taken only where they read as one. Word's files are drawn by docx-preview, which
// writes styles as it finds them, so they are drawn in a frame in which nothing runs and which asks for nothing.
'use strict';

const SHO = (() => {
  const MOST = 192 << 20;  // (what one part may come to: a small archive can hold an endless one)
  const large = () => new Error(tt('里面的内容太大，不在这里显示', 'What is in it is too large to be shown here'));
  const broken = () => new Error(tt('它在压缩包里不完整或者已经损坏，内容不可信，所以不显示', 'It is damaged or cut short in the archive: what is left of it is not shown, for it cannot be relied on'));
  const locked = () => new Error(tt('它加了密码', 'It is locked by a password'));

  // ---------- archives ----------
  async function inflate(bytes, how, most = MOST) {
    if (typeof DecompressionStream !== 'function') throw new Error(tt('这个浏览器不会解压缩', 'This browser cannot unpack it'));
    const from = new Blob([bytes]).stream().pipeThrough(new DecompressionStream(how)).getReader(), out = [];
    let n = 0;
    for (;;) {
      const { done, value } = await from.read().catch(() => { throw broken(); });
      if (done) break;
      n += value.length;
      if (n > most) { from.cancel().catch(() => {}); throw large(); }
      out.push(value);
    }
    if (out.length === 1) return out[0];
    const all = new Uint8Array(n);
    let at = 0;
    for (const b of out) { all.set(b, at); at += b.length; }
    return all;
  }
  // (the sum an archive keeps of each of its files, by which one that was damaged is known)
  let sums = null;
  function crc(b) {
    sums = sums || Uint32Array.from({ length: 256 }, (_, n) => { for (let i = 0; i < 8; i++) n = n & 1 ? 0xedb88320 ^ (n >>> 1) : n >>> 1; return n; });
    let c = -1;
    for (let i = 0; i < b.length; i++) c = sums[(c ^ b[i]) & 255] ^ (c >>> 8);
    return ~c >>> 0;
  }
  // (`list` has every entry, in the order of the archive; by its name the last of those that share it is found, as every program
  // does that unpacks one)
  class Zip {
    constructor(b) {
      const v = (this.v = new DataView(b.buffer, b.byteOffset, b.byteLength)), least = Math.max(0, b.length - 65558);
      this.b = b; this.list = []; this.files = new Map(); this.low = new Map(); this.docs = new Map();
      let e = b.length - 22;
      while (e >= least && v.getUint32(e, true) !== 0x06054b50) e--;
      if (e < least) throw new Error(tt('它不是一个完整的压缩包', 'It is not a whole archive'));
      let n = v.getUint16(e + 10, true), at = v.getUint32(e + 16, true);
      if ((n === 0xffff || at === 0xffffffff) && e >= 20 && v.getUint32(e - 20, true) === 0x07064b50) {
        const z = Number(v.getBigUint64(e - 12, true));
        if (z + 56 <= b.length && v.getUint32(z, true) === 0x06064b50) { n = Number(v.getBigUint64(z + 32, true)); at = Number(v.getBigUint64(z + 48, true)); }
      }
      for (let i = 0; i < Math.min(n, 100000) && at + 46 <= b.length && v.getUint32(at, true) === 0x02014b50; i++) {
        const nl = v.getUint16(at + 28, true), xl = v.getUint16(at + 30, true), cl = v.getUint16(at + 32, true), flags = v.getUint16(at + 8, true);
        const f = { how: v.getUint16(at + 10, true), shut: !!(flags & 1), sum: v.getUint32(at + 16, true), packed: v.getUint32(at + 20, true), size: v.getUint32(at + 24, true), from: v.getUint32(at + 42, true) };
        // (sizes past four gigabytes, or written by a program that did not know them yet, stand behind the name)
        for (let x = at + 46 + nl, end = Math.min(x + xl, b.length); x + 4 <= end; x += 4 + v.getUint16(x + 2, true)) {
          if (v.getUint16(x, true) !== 1) continue;
          let y = x + 4;
          for (const k of ['size', 'packed', 'from']) if (f[k] === 0xffffffff && y + 8 <= end) { f[k] = Number(v.getBigUint64(y, true)); y += 8; }
        }
        f.name = shText(b.subarray(at + 46, at + 46 + nl)).replace(/\\/g, '/');
        f.dir = f.name.endsWith('/');
        this.list.push(f);
        this.files.set(f.name, f);
        this.low.set(f.name.toLowerCase(), f);
        at += 46 + nl + xl + cl;
      }
      this.cut = this.list.length < n;  // (it says it has more than can be read)
    }
    of(name) { const n = String(name).replace(/^\/+/, ''); return this.files.get(n) || this.low.get(n.toLowerCase()) || null; }
    // (what is in one of them, by its name or as `list` has it: as long as the archive says it is, and with the sum it says)
    async bytes(name, most = MOST) {
      const f = typeof name === 'string' ? this.of(name) : name;
      if (!f) return null;
      if (f.shut) throw locked();
      if (f.from + 30 > this.b.length) throw broken();
      const at = f.from + 30 + this.v.getUint16(f.from + 26, true) + this.v.getUint16(f.from + 28, true), raw = this.b.subarray(at, at + f.packed);
      if (f.how !== 0 && f.how !== 8) throw new Error(tt('它的压缩方式这里不认识', 'It is packed in a way not known here'));
      if (f.size > most) throw large();
      const out = f.how ? await inflate(raw, 'deflate-raw', most) : raw;
      if (raw.length < f.packed || out.length !== f.size || crc(out) !== f.sum) throw broken();
      return out;
    }
    async xml(name) {
      const key = String(name).replace(/^\/+/, '');
      if (!this.docs.has(key)) { const b = await this.bytes(key); this.docs.set(key, b ? xmlOf(shText(b)) : null); }
      return this.docs.get(key);
    }
    // (what a part leads to, by its number: {type, to: the other part's name, or an address, out})
    async rels(name) {
      const cut = name.lastIndexOf('/'), dir = name.slice(0, cut + 1), x = await this.xml(`${dir}_rels/${name.slice(cut + 1)}.rels`), out = new Map();
      for (const r of x ? kids(x, 'Relationship') : []) {
        const to = r.getAttribute('Target') || '', far = r.getAttribute('TargetMode') === 'External';
        out.set(r.getAttribute('Id'), { type: (r.getAttribute('Type') || '').split('/').pop(), to: far ? to : join(dir, to), out: far });
      }
      return out;
    }
    async main() { const r = [...(await this.rels('')).values()].find(r => r.type === 'officeDocument'); if (!r) throw new Error(tt('里面没有文档', 'There is no document in it')); return r.to; }
  }
  const join = (dir, to) => { const out = /^\//.test(to) ? [] : dir.split('/').filter(Boolean); for (const x of to.split('/')) if (x === '..') out.pop(); else if (x && x !== '.') out.push(x); return out.join('/'); };
  function xmlOf(text) {
    const d = new DOMParser().parseFromString(text.replace(/^\ufeff/, ''), 'application/xml');
    if (d.getElementsByTagName('parsererror').length) throw new Error(tt('里面的内容读不懂', 'What is in it cannot be read'));
    return d.documentElement;
  }
  // (an Office file opened: one with a password, and those from before 2007, are of another make)
  async function open(it) {
    const b = await it.bytes(256 << 20);
    if (b[0] === 0xd0 && b[1] === 0xcf && b[2] === 0x11) throw new Error(tt('它加了密码，或者是 2007 年以前的老格式，这里打不开。可以下载下来看。', 'It has a password, or is of the make from before 2007: it cannot be opened here. It can be downloaded.'));
    return new Zip(b);
  }

  // ---------- XML by its local names ----------
  // (what newer programs add stands beside what the older ones understand: here the older of the two is read)
  const flat = el => (el ? [...el.children].flatMap(c => (c.localName === 'AlternateContent' ? flat([...c.children].find(x => x.localName === 'Fallback' && x.children.length) || [...c.children].find(x => x.localName === 'Choice')) : [c])) : []);
  const kids = (el, name) => (el ? [...el.children].filter(c => c.localName === name) : []);
  const kid = (el, ...names) => { for (const n of names) el = el ? [...el.children].find(c => c.localName === n) : null; return el || null; };
  const deep = (el, name) => (el ? [...el.getElementsByTagNameNS('*', name)] : []);
  const at = (el, name) => (el && el.hasAttribute(name) ? el.getAttribute(name) : null);
  const val = (el, name) => at(kid(el, name), 'val');
  const num = (v, or = 0) => (v === null || v === '' || !Number.isFinite(+v) ? or : +v);
  const yes = v => v === '1' || v === 'true' || v === 'on';
  const rid = (el, name = 'id') => { for (const a of el ? el.attributes : []) if (a.localName === name && /relationships/.test(a.namespaceURI || '')) return a.value; return ''; };
  const PX = 9525;  // (so many of Office's units are one of the page's)
  const png = { png: 'image/png', jpg: 'image/jpeg', jpeg: 'image/jpeg', gif: 'image/gif', bmp: 'image/bmp', svg: 'image/svg+xml', webp: 'image/webp' };
  async function picture(zip, name) {
    const type = png[shExt(name)], b = type && await zip.bytes(name, 48 << 20);
    if (!b) return '';
    return new Promise((ok, bad) => { const r = new FileReader(); r.onload = () => ok(r.result); r.onerror = () => bad(r.error); r.readAsDataURL(new Blob([b], { type })); });
  }

  // ---------- colours ----------
  const hex = v => (/^[0-9a-f]{6}$/i.test(v || '') ? [0, 2, 4].map(i => parseInt(v.substr(i, 2), 16)) : null);
  const css = c => (c ? (c[3] !== undefined && c[3] < 1 ? `rgba(${c[0]},${c[1]},${c[2]},${+c[3].toFixed(3)})` : `rgb(${c[0]},${c[1]},${c[2]})`) : '');
  const NAMED = { black: '000000', white: 'ffffff', red: 'ff0000', green: '008000', blue: '0000ff', yellow: 'ffff00', gray: '808080', grey: '808080', orange: 'ffa500', purple: '800080', cyan: '00ffff', magenta: 'ff00ff', darkBlue: '00008b', dkBlue: '00008b', lightGray: 'd3d3d3', ltGray: 'd3d3d3', darkGray: 'a9a9a9', dkGray: 'a9a9a9', navy: '000080', teal: '008080', brown: 'a52a2a', pink: 'ffc0cb', gold: 'ffd700' };
  function toHsl([r, g, b]) {
    r /= 255; g /= 255; b /= 255;
    const hi = Math.max(r, g, b), lo = Math.min(r, g, b), l = (hi + lo) / 2, d = hi - lo;
    if (!d) return [0, 0, l];
    return [(hi === r ? (g - b) / d + (g < b ? 6 : 0) : hi === g ? (b - r) / d + 2 : (r - g) / d + 4) / 6, l > .5 ? d / (2 - hi - lo) : d / (hi + lo), l];
  }
  function toRgb([h, s, l]) {
    const q = l < .5 ? l * (1 + s) : l + s - l * s, p = 2 * l - q, f = t => { t = (t + 1) % 1; return Math.round(255 * (t < 1 / 6 ? p + (q - p) * 6 * t : t < 1 / 2 ? q : t < 2 / 3 ? p + (q - p) * (2 / 3 - t) * 6 : p)); };
    return s ? [f(h + 1 / 3), f(h), f(h - 1 / 3)] : [l, l, l].map(x => Math.round(x * 255));
  }
  const held = x => Math.max(0, Math.min(1, x));
  // (a colour as Office writes it: one of its own, or one of the document's twelve, made lighter, darker or thinner)
  function colour(el, ctx) {
    const c = el && [...el.children].find(x => /Clr$/.test(x.localName));
    if (!c) return null;
    const v = at(c, 'val') || '';
    let rgb = c.localName === 'srgbClr' ? hex(v) : c.localName === 'sysClr' ? hex(at(c, 'lastClr') || (/window$/i.test(v) ? 'ffffff' : '000000')) : c.localName === 'prstClr' ? hex(NAMED[v]) : c.localName === 'schemeClr' ? (v === 'phClr' ? ctx.ph : ctx.theme[(ctx.map && ctx.map[v]) || v] || ctx.theme[v]) : null;
    if (!rgb) return null;
    let a = rgb[3] === undefined ? 1 : rgb[3];
    for (const m of c.children) {
      const n = num(at(m, 'val')) / 100000;
      if (m.localName === 'alpha') { a = held(n); continue; }
      if (m.localName === 'shade') { rgb = rgb.slice(0, 3).map(x => Math.round(x * n)); continue; }
      if (m.localName === 'tint') { rgb = rgb.slice(0, 3).map(x => Math.round(x * n + 255 * (1 - n))); continue; }
      const h = toHsl(rgb);
      if (m.localName === 'lumMod') h[2] = held(h[2] * n); else if (m.localName === 'lumOff') h[2] = held(h[2] + n); else if (m.localName === 'satMod') h[1] = held(h[1] * n); else continue;
      rgb = toRgb(h);
    }
    return a < 1 ? [...rgb.slice(0, 3), a] : rgb.slice(0, 3);
  }
  async function themeOf(zip, name) {
    const x = name && await zip.xml(name), out = { font: {} }, of = kid(x, 'themeElements');
    for (const c of of ? kid(of, 'clrScheme').children : []) out[c.localName] = colour(c, { theme: {} }) || [0, 0, 0];
    const from = { dk1: '000000', lt1: 'ffffff', dk2: '44546a', lt2: 'e7e6e6', accent1: '4472c4', accent2: 'ed7d31', accent3: 'a5a5a5', accent4: 'ffc000', accent5: '5b9bd5', accent6: '70ad47', hlink: '0563c1', folHlink: '954f72' };
    for (const k of Object.keys(from)) out[k] = out[k] || hex(from[k]);
    for (const k of ['majorFont', 'minorFont']) out.font[k] = at(kid(of, 'fontScheme', k, 'latin'), 'typeface') || '';
    return out;
  }
  // (a font this machine may not have: what stands in for it is of its sort, and about as wide)
  const fontOf = (name, theme) => { const n = name === '+mj-lt' ? theme.font.majorFont : /^\+/.test(name || '') ? theme.font.minorFont : name; return n && /^[\p{L}\p{N} ._-]{1,60}$/u.test(n) ? `font-family:'${n}',${/cambria|times|georgia|garamond|antiqua|palatino|century|mincho|song|sun$|宋|明/i.test(n) ? "'Times New Roman','Songti SC',serif" : /consol|courier|mono|menlo/i.test(n) ? 'var(--font-mono)' : "Carlito,'Helvetica Neue',Arial,'PingFang SC',sans-serif"}` : ''; };
  // (signs of the fonts Symbol and Wingdings, which stand in no other: the same signs as everybody's)
  const SIGNS = { '\uf0b7': '•', '\uf0a7': '▪', '\uf0d8': '➢', '\uf0fc': '✓', '\uf0fb': '✗', '\uf076': '❖', '\uf0a8': '☐', '\uf06f': '☐', '\uf0fe': '☑', '\uf0fd': '☒', '\uf071': '❑', '\uf072': '❒', '\uf06c': '●', '\uf06e': '■', '\uf0a1': '○', '\uf0e0': '→', '\uf0e8': '➔', '\uf0df': '←', '\uf0e1': '↑', '\uf0e2': '↓', '\uf0f0': '⇨', '\uf04a': '☺', '\uf0be': '—', '\uf02d': '–', '\uf0ae': '→', '\uf0ac': '←', '\uf0b3': '≥', '\uf0a3': '≤', '\uf0b1': '±', '\uf0b4': '×', '\uf0b0': '°', '\uf06d': 'μ', '\uf0e4': '★', '\uf0ab': '★' };
  const signs = t => t.replace(/[\uf020-\uf0ff]/g, c => SIGNS[c] || c);

  // ---------- charts of Excel and PowerPoint, by our own hand ----------
  // (CELLS gives what stands in cells of the workbook, for a chart that only says where its figures are)
  async function chart(el, zip, name, theme, high, cells) {
    const x = await zip.xml(name), plot = kid(x, 'chart', 'plotArea'), sorts = plot ? [...plot.children].filter(c => /Chart$/.test(c.localName)) : [], room = (high || 300) - 20;
    if (!sorts.length) throw new Error(tt('这种图画不出来', 'A chart of this kind cannot be drawn'));
    const one = v => (v === undefined || v === null || v === '' || !Number.isFinite(+v) ? null : +v), codeOf = el => (deep(el, 'formatCode')[0] || {}).textContent || '';
    const points = async (el, say) => {
      if (!el) return [];
      const out = [], code = say ? codeOf(el) : '';
      for (const p of deep(deep(el, 'lvl')[0] || el, 'pt')) { const v = (kid(p, 'v') || {}).textContent; out[num(at(p, 'idx'))] = code && !/^general$/i.test(code) && Number.isFinite(+v) ? number(+v, code)[0] : v; }
      const f = !out.length && cells && deep(el, 'f')[0];
      return f ? (await cells(f.textContent)).map(c => (say ? c.say : c.v)) : out;
    };
    const title = deep(kid(x, 'chart', 'title'), 't').map(t => t.textContent).join('').trim(), groups = [];
    for (const c of sorts) { const ax = kids(c, 'axId').map(a => at(a, 'val')).join(), g = groups.find(g => g.ax === ax && ax); if (g) g.sorts.push(c); else groups.push({ ax, sorts: [c] }); }
    const box = document.createElement('div');
    box.className = 'sho-ch';
    if (title) { const b = document.createElement('b'); b.textContent = title; box.appendChild(b); }
    // (figures against two scales in one picture are two pictures, one above the other: neither scale says anything of the other)
    let drawn = 0;
    for (const g of groups) {
      const kind = g.sorts[0].localName, dots = /^(scatter|bubble)/.test(kind), series = [];
      for (const s of g.sorts.flatMap(c => kids(c, 'ser')).slice(0, 255)) {  // (as many as Excel itself draws)
        const val_ = kid(s, 'val') || kid(s, 'yVal'), code = codeOf(val_), hundred = /%/.test(code), own = colour(kid(s, 'spPr', 'solidFill') || kid(s, 'spPr', 'ln', 'solidFill'), { theme });
        series.push({ name: (await points(kid(s, 'tx'), true))[0] || (kid(s, 'tx', 'v') || {}).textContent || tt(`系列 ${series.length + 1}`, `Series ${series.length + 1}`), cats: await points(kid(s, 'cat') || kid(s, 'xVal'), !dots), v: (await points(val_)).map(v => { const n = one(v); return n === null || !hundred ? n : +(n * 100).toPrecision(12); }), unit: hundred ? '%' : (/^(?:"|\[\$|\\)?([$¥€£])/.exec(code) || [])[1] || '', own, points: new Map(kids(s, 'dPt').map(p => [num(val(p, 'idx')), colour(kid(p, 'spPr', 'solidFill'), { theme })])), bare: dots && !!kid(s, 'spPr', 'ln', 'noFill') });
      }
      const n = Math.max(0, ...series.map(s => Math.max(s.v.length, s.cats.length)));
      if (!series.some(s => s.v.some(v => v !== null && v !== undefined))) continue;
      const in_ = document.createElement('div'), round = /^(pie|doughnut|ofPie)/.test(kind), tall = Math.max(70, (room - (title ? 25 : 0)) / groups.length - (round || series.length < 2 ? 0 : 27)), named = (series.find(s => s.cats.length) || { cats: [] }).cats;
      in_.className = 'sh-chart';
      series.forEach((s, i) => { const c = s.own || accent(theme, i); s.ink = c ? css(c) : ''; });
      box.appendChild(in_); if (!drawn++) el.appendChild(box);
      if (round) { in_.innerHTML = pie(Array.from({ length: n }, (_, i) => String(named[i] ?? i + 1)), kind.startsWith('doughnut') ? series : series.slice(0, 1), theme, kind.startsWith('doughnut'), tall); continue; }
      let xs = Array.from({ length: n }, (_, i) => String(named[i] ?? i + 1)), all = series.map(s => ({ name: s.name, ink: s.ink, v: Array.from({ length: n }, (_, i) => s.v[i] ?? null) }));
      const lying = kind.startsWith('bar') && val(g.sorts[0], 'barDir') === 'bar', how = val(g.sorts[0], 'grouping'), tags = [g.sorts[0], ...g.sorts.flatMap(c => kids(c, 'ser'))].some(c => val(kid(c, 'dLbls'), 'showVal') === '1');
      if (dots) {  // (each point for itself, in the order of the file: two may stand at one x)
        const pts = series.flatMap((s, k) => s.v.map((v, i) => [one(s.cats[i]) ?? i + 1, k, i, v])).filter(p => p[3] !== null && p[3] !== undefined).sort((a, b) => a[0] - b[0]);
        xs = pts.map(p => p[0]);
        all = series.map((s, k) => ({ name: s.name, ink: s.ink, v: pts.map(p => (p[1] === k ? p[3] : null)), bare: s.bare || kind.startsWith('bubble'), dots: pts.map((p, j) => [p, j]).filter(([p]) => p[1] === k).sort((a, b) => a[0][2] - b[0][2]).map(([, j]) => j) }));
      } else if (lying && !kids(plot, 'catAx').some(a => val(kid(a, 'scaling'), 'orientation') === 'maxMin')) { xs.reverse(); for (const s of all) s.v.reverse(); }  // (Excel lays the first at the bottom)
      shChart(in_, { xs, all, form: how === 'percentStacked' ? 'share' : kind.startsWith('bar') ? (lying ? 'bars' : 'columns') : 'line', stack: how === 'stacked' && kind.startsWith('bar'), tags, time: false, number: dots, x: '', unit: series.every(s => s.unit === series[0].unit) ? series[0].unit : '', log: false, utc: false, marks: [], title }, tall);
    }
    if (!drawn) throw new Error(tt('图里没有数字', 'There are no figures in the chart'));
  }
  // (the theme's six colours by turns, each time lighter; an area of a circle is told from the one beside it by them)
  const accent = (theme, i) => { const c = theme[`accent${i % 6 + 1}`], turn = Math.floor(i / 6) % 3; return c && (turn ? c.map(x => Math.round(x * (turn === 1 ? .62 : .36) + (turn === 1 ? 95 : 160))) : c); };
  // (SERIES: one circle; or the rings of one with a hole in it, the first of them the innermost)
  function pie(names, series, theme, hole, high) {
    const R = 80, least = hole ? 46 : 0, thick = (R - least) / series.length, side = Math.round(Math.max(90, Math.min(high || 220, 340)));
    let svg = '', lists = '';
    for (let k = series.length - 1; k >= 0; k--) {  // (from the outermost: each lies on the one round it)
      const s = series[k], all = s.v.reduce((a, b) => a + Math.max(0, b || 0), 0) || 1, r = least + thick * (k + 1);
      let from = -Math.PI / 2, list = '';
      s.v.forEach((n, i) => {
        if (!n || n < 0) return;
        const to = from + n / all * Math.PI * 2, far = to - from > Math.PI ? 1 : 0, p = a => `${(100 + r * Math.cos(a)).toFixed(2)} ${(100 + r * Math.sin(a)).toFixed(2)}`, c = s.points.get(i) || accent(theme, i), fill = c ? css(c) : 'var(--faint)';
        svg += n / all > .9999 ? `<circle cx="100" cy="100" r="${r}" fill="${fill}"/>` : `<path d="M100 100L${p(from)}A${r} ${r} 0 ${far} 1 ${p(to)}Z" fill="${fill}" class="e"/>`;
        list += `<li><i style="background:${fill}"></i><span>${esc(names[i])}</span><b>${esc(shcFull(n, s.unit))}</b><em>${(n / all * 100).toFixed(n / all < .1 ? 1 : 0)}%</em></li>`;
        from = to;
      });
      lists = `${series.length > 1 ? `<h5>${esc(s.name)}</h5>` : ''}<ul>${list}</ul>${lists}`;
    }
    return `<div class="sho-pie"><svg viewBox="16 16 168 168" style="width:min(${side}px,52%);height:auto">${svg}${hole ? `<circle cx="100" cy="100" r="${least}" fill="var(--panel)"/>` : ''}</svg><div>${lists}</div></div>`;
  }

  // ---------- numbers as Excel writes them ----------
  const FMT = { 1: '0', 2: '0.00', 3: '#,##0', 4: '#,##0.00', 9: '0%', 10: '0.00%', 11: '0.00E+00', 12: '# ?/?', 13: '# ??/??', 14: 'yyyy/m/d', 15: 'd-mmm-yy', 16: 'd-mmm', 17: 'mmm-yy', 18: 'h:mm AM/PM', 19: 'h:mm:ss AM/PM', 20: 'h:mm', 21: 'h:mm:ss', 22: 'yyyy/m/d h:mm', 27: 'yyyy"年"m"月"', 28: 'm"月"d"日"', 29: 'm"月"d"日"', 30: 'm-d-yy', 31: 'yyyy"年"m"月"d"日"', 32: 'h"时"mm"分"', 33: 'h"时"mm"分"ss"秒"', 34: 'h"时"mm"分"', 35: 'h"时"mm"分"ss"秒"', 36: 'yyyy"年"m"月"', 37: '#,##0;(#,##0)', 38: '#,##0;[Red](#,##0)', 39: '#,##0.00;(#,##0.00)', 40: '#,##0.00;[Red](#,##0.00)', 45: 'mm:ss', 46: '[h]:mm:ss', 47: 'mm:ss.0', 48: '##0.0E+0', 49: '@', 50: 'yyyy"年"m"月"', 57: 'yyyy"年"m"月"', 58: 'm"月"d"日"' };
  const COLOURS = { black: '#000', blue: '#00f', cyan: '#0aa', green: '#080', magenta: '#f0f', red: '#e00000', white: '#fff', yellow: '#aa0' };
  // (a format cut into its sections, each into pieces: words as they stand, places for figures, parts of a date)
  const cut = new Map();
  function pieces(code) {
    if (cut.has(code)) return cut.get(code);
    const out = [];
    let sec = { list: [], colour: '', when: null, date: false, text: false };
    const say = s => { const l = sec.list[sec.list.length - 1]; if (l && l.t === 'say') l.v += s; else sec.list.push({ t: 'say', v: s }); };
    for (let i = 0; i < code.length; ) {
      const c = code[i], rest = code.slice(i);
      let m;
      if (c === ';') { out.push(sec); sec = { list: [], colour: '', when: null, date: false, text: false }; i++; continue; }
      if (c === '"') { const e = code.indexOf('"', i + 1); say(code.slice(i + 1, e < 0 ? code.length : e)); i = e < 0 ? code.length : e + 1; continue; }
      if (c === '\\') { say(code[i + 1] || ''); i += 2; continue; }
      if (c === '_') { say('\u2002'); i += 2; continue; }
      if (c === '*') { i += 2; continue; }
      if ((m = /^\[([^\]]*)\]/.exec(rest))) {
        const b = m[1], w = /^(<=|>=|<>|=|<|>)\s*(-?[\d.]+)$/.exec(b);
        if (/^[hms]+$/i.test(b)) { sec.list.push({ t: 'span', v: b.toLowerCase() }); sec.date = true; } else if (COLOURS[b.toLowerCase()]) sec.colour = COLOURS[b.toLowerCase()]; else if (w) sec.when = [w[1], +w[2]]; else if (b[0] === '$') say(b.slice(1).replace(/-[0-9a-f]+$/i, ''));
        i += m[0].length; continue;
      }
      if ((m = /^General/i.exec(rest))) { sec.list.push({ t: 'any' }); i += 7; continue; }
      if ((m = /^(AM\/PM|A\/P|上午\/下午)/i.exec(rest))) { sec.list.push({ t: 'noon', v: m[0] }); sec.date = true; i += m[0].length; continue; }
      if ((m = /^E[+-]/i.exec(rest))) { sec.list.push({ t: 'exp', v: m[0][1] }); i += 2; continue; }
      if ((m = /^(y+|m+|d+|h+|s+|a{3,4}|e+)/i.exec(rest))) { sec.list.push({ t: 'when', v: m[0].toLowerCase() }); sec.date = true; i += m[0].length; continue; }
      if (sec.date && (m = /^\.0+/.exec(rest))) { sec.list.push({ t: 'when', v: m[0] }); i += m[0].length; continue; }
      if ((m = /^\/([1-9]\d*)/.exec(rest))) { sec.list.push({ t: '/', v: '/', by: +m[1] }); i += m[0].length; continue; }  // (eighths, whatever the figure)
      if (/[0#?.,%/]/.test(c)) { sec.list.push({ t: c === '%' ? '%' : c === '/' ? '/' : c === '.' ? '.' : c === ',' ? ',' : 'n', v: c }); i++; continue; }
      if (c === '@') { sec.list.push({ t: '@' }); sec.text = true; i++; continue; }
      say(c); i++;
    }
    out.push(sec);
    cut.set(code, out);
    return out;
  }
  const round = (v, d) => { const s = String(+v.toPrecision(15)); return /e/.test(s) || d > 15 ? v.toFixed(Math.min(d, 20)) : Number(`${Math.round(Number(`${s}e${d}`))}e-${d}`).toFixed(d); };
  // (a figure with no format of its own: eleven places at most, the point counted; past that, or too small for it, by its power)
  function any(v) {
    const a = Math.abs(v);
    if (!a) return '0';
    const short = +a.toFixed(Math.max(0, Math.min(9, 10 - String(Math.floor(a)).length)));
    if (a < 1e11 && (a >= 1e-4 || short === +a.toPrecision(15))) return (v < 0 ? '-' : '') + short.toFixed(9).replace(/\.?0+$/, '');
    const [m, e] = v.toExponential(5).split('e');
    return `${+m}E${e[0]}${e.slice(1).padStart(2, '0')}`;
  }
  const MON = ['January', 'February', 'March', 'April', 'May', 'June', 'July', 'August', 'September', 'October', 'November', 'December'], DAY = ['Sunday', 'Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday'];
  function dateSay(v, sec, from1904, zh) {
    const parts = Math.max(0, ...sec.list.map(p => (p.t === 'when' && p.v[0] === '.' ? p.v.length - 1 : 0))), ten = 10 ** parts, all = Math.round(v * 86400 * ten), day = Math.floor(all / (86400 * ten)), secs = Math.floor(all / ten) - day * 86400;
    const d = new Date(Date.UTC(from1904 ? 1904 : 1899, from1904 ? 0 : 11, from1904 ? 1 : day < 61 ? 31 : 30) + day * 86400000), h = Math.floor(secs / 3600), mi = Math.floor(secs / 60) % 60, s = secs % 60, noon = sec.list.find(p => p.t === 'noon'), two = n => String(n).padStart(2, '0');
    const whens = sec.list.filter(p => p.t === 'when' || p.t === 'span');
    return sec.list.map(p => {
      if (p.t === 'say') return p.v;
      if (p.t === 'noon') return /上/.test(p.v) ? (h < 12 ? '上午' : '下午') : p.v.length > 3 ? (h < 12 ? 'AM' : 'PM') : p.v[h < 12 ? 0 : 2];
      if (p.t === 'span') return String(Math.floor(all / ten / { h: 3600, m: 60, s: 1 }[p.v[0]])).padStart(p.v.length, '0');
      if (p.t !== 'when') return p.v || '';
      const i = whens.indexOf(p), l = p.v.length;
      switch (p.v[0]) {
        case 'y': case 'e': return l > 2 || p.v[0] === 'e' ? String(d.getUTCFullYear()) : two(d.getUTCFullYear() % 100);
        case 'm': {
          if ((i > 0 && /^[hs]/.test(whens[i - 1].v)) || (whens[i + 1] && /^s/.test(whens[i + 1].v))) return l > 1 ? two(mi) : String(mi);
          const m = d.getUTCMonth();
          return l === 1 ? String(m + 1) : l === 2 ? two(m + 1) : zh ? `${m + 1}月` : l === 3 ? MON[m].slice(0, 3) : l === 5 ? MON[m][0] : MON[m];
        }
        case 'd': return l === 1 ? String(d.getUTCDate()) : l === 2 ? two(d.getUTCDate()) : zh ? `${l === 3 ? '周' : '星期'}${'日一二三四五六'[d.getUTCDay()]}` : l === 3 ? DAY[d.getUTCDay()].slice(0, 3) : DAY[d.getUTCDay()];
        case 'a': return `${l === 4 ? '星期' : ''}${'日一二三四五六'[d.getUTCDay()]}`;
        case 'h': { const x = noon ? h % 12 || 12 : h; return l > 1 ? two(x) : String(x); }
        case 's': return l > 1 ? two(s) : String(s);
        default: return `.${String(((all % ten) + ten) % ten).padStart(parts, '0').slice(0, l - 1)}`;
      }
    }).join('');
  }
  function figures(v, sec) {
    const L = sec.list, exp = L.findIndex(p => p.t === 'exp');
    v *= 100 ** L.filter(p => p.t === '%').length;
    // (a comma behind the last place is a thousand left out, one between two groups them)
    const places = L.map((p, i) => (p.t === 'n' ? i : -1)).filter(i => i >= 0), dot = L.findIndex(p => p.t === '.'), whole = places.filter(i => (dot < 0 || i < dot) && (exp < 0 || i < exp)), after = places.filter(i => dot >= 0 && i > dot && (exp < 0 || i < exp));
    if (!places.length) return L.map(p => (p.t === '%' ? '%' : p.t === 'any' ? any(v) : p.v || '')).join('');
    let group = false;
    const last = whole[whole.length - 1] ?? -1;
    L.forEach((p, i) => { if (p.t !== ',') return; if (i > last && (dot < 0 || i < dot || i > (after[after.length - 1] ?? dot))) v /= 1000; else if (i < last && i > (whole[0] ?? 0)) group = true; });
    const slash = L.findIndex(p => p.t === '/');
    if (slash > 0) {  // (a fraction: by the figure below the line it asks for, or the nearest with that many places there)
      const by = L[slash].by, most = by || 10 ** Math.min(4, L.slice(slash).filter(p => p.t === 'n').length) - 1, up = L.slice(0, slash).findLastIndex(p => p.t !== 'n'), mixed = places[0] < up, words = (a, b) => L.slice(a, b).map(p => (p.t === 'say' ? p.v : '')).join('');
      let n = mixed ? Math.floor(v) : 0, best = [0, 1, Infinity];
      for (let q = by || 1; q <= most; q++) { const p = Math.round((v - n) * q), e = Math.abs(v - n - p / q); if (e < best[2] - 1e-12) best = [p, q, e]; }
      if (mixed && best[0] === best[1]) { n++; best[0] = 0; }
      return `${words(0, places[0])}${mixed && (n || !best[0]) ? n : ''}${best[0] || !mixed ? `${mixed && n ? ' ' : ''}${best[0]}/${best[1]}` : ''}${words(by ? slash : places[places.length - 1], L.length)}`;
    }
    let e = 0;
    if (exp >= 0 && v) { e = Math.floor(Math.log10(v)); const step = whole.length > 1 ? whole.length : 1; e = Math.floor(e / step) * step; v /= 10 ** e; if (+round(v, after.length) >= 10 ** step) { v /= 10 ** step; e += step; } }
    let [int, frac = ''] = round(v, after.length).split('.');
    if (int === '0' && whole.length && whole.every(i => L[i].v === '#')) int = '';
    let keep = frac.length;
    while (keep && frac[keep - 1] === '0' && L[after[keep - 1]].v !== '0') keep--;
    frac = frac.slice(0, keep);
    // (the places of the whole part are filled from the right; what is left goes before the first)
    const at_ = new Map(), grouped = (s, from) => (group ? [...s].map((ch, k) => (k && (s.length - k + from) % 3 === 0 ? ',' + ch : ch)).join('') : s);
    let left = int, done = 0;
    for (let k = whole.length - 1; k >= 0; k--) {
      const p = L[whole[k]], take = k ? left.slice(-1) : left, fill = take || (p.v === '0' ? '0' : p.v === '?' ? '\u2007' : '');
      left = k ? left.slice(0, -1) : '';
      at_.set(whole[k], grouped(fill, done) + (group && fill && done && done % 3 === 0 ? (/\d/.test(fill) ? ',' : '\u2008') : ''));
      done += fill.length;
    }
    after.forEach((i, k) => at_.set(i, frac[k] ?? (L[i].v === '?' ? '\u2007' : '')));
    return L.map((p, i) => (p.t === 'n' ? (exp >= 0 && i > exp ? '' : at_.get(i) ?? '') : p.t === ',' ? '' : p.t === '.' ? '.' : p.t === 'exp' ? `E${e < 0 ? '-' : p.v === '+' ? '+' : ''}${String(Math.abs(e)).padStart(places.filter(x => x > exp).length, '0')}` : p.t === 'any' ? any(v) : p.v || '')).join('');
  }
  // (V by CODE: [words, a colour of the format's own])
  function number(v, code, from1904) {
    if (!code || /^general$/i.test(code)) return [any(v), ''];
    const all = pieces(code), nums = all.filter((s, i) => !(s.text && (i === 3 || all.length === 1))), test = (w, x) => ({ '<': x < w[1], '>': x > w[1], '=': x === w[1], '<=': x <= w[1], '>=': x >= w[1], '<>': x !== w[1] }[w[0]]);
    if (!nums.length) return [any(v), ''];
    let sec, minus = false;
    if (nums.some(s => s.when)) { sec = nums.find(s => s.when && test(s.when, v)) || nums.find(s => !s.when); minus = v < 0; if (!sec) return [any(v), '']; } else if (nums.length === 1) { sec = nums[0]; minus = v < 0; } else sec = v < 0 ? nums[1] : v === 0 && nums[2] ? nums[2] : nums[0];
    if (sec.date && v < 0 && sec.list.some(p => p.t === 'span')) return [`-${dateSay(-v, sec, from1904, false)}`, sec.colour];
    if (sec.date) return [v < 0 ? any(v) : dateSay(v, sec, from1904, /\[\$-(?:0*804|0*404)\]/.test(code) || /[年月日]/.test(code)), sec.colour];
    const said = figures(Math.abs(v), sec);
    return [(minus && /[1-9]/.test(said) ? '-' : '') + said, sec.colour];
  }

  // ---------- Excel ----------
  const colName = n => { let s = ''; for (n++; n > 0; n = Math.floor((n - 1) / 26)) s = String.fromCharCode(65 + (n - 1) % 26) + s; return s; };
  const cellAt = ref => { const m = /^\$?([A-Z]{1,3})\$?(\d{1,7})$/.exec(ref || ''); return m ? [[...m[1]].reduce((n, c) => n * 26 + c.charCodeAt(0) - 64, 0) - 1, +m[2] - 1] : null; };
  const INDEXED = '000000 ffffff ff0000 00ff00 0000ff ffff00 ff00ff 00ffff 000000 ffffff ff0000 00ff00 0000ff ffff00 ff00ff 00ffff 800000 008000 000080 808000 800080 008080 c0c0c0 808080 9999ff 993366 ffffcc ccffff 660066 ff8080 0066cc ccccff 000080 ff00ff ffff00 00ffff 800080 800000 008080 0000ff 00ccff ccffff ccffcc ffff99 99ccff ff99cc cc99ff ffcc99 3366ff 33cccc 99cc00 ffcc00 ff9900 ff6600 666699 969696 003366 339966 003300 333300 993300 993366 333399 333333'.split(' ');
  function cellColour(el, theme) {
    if (!el) return null;
    const i = at(el, 'indexed'), t = at(el, 'theme'), order = ['lt1', 'dk1', 'lt2', 'dk2', 'accent1', 'accent2', 'accent3', 'accent4', 'accent5', 'accent6', 'hlink', 'folHlink'];
    let c = at(el, 'rgb') ? hex(at(el, 'rgb').slice(-6)) : t !== null ? theme[order[+t]] : i !== null ? hex(INDEXED[+i]) : null;
    const tint = num(at(el, 'tint'));
    if (c && tint) { const h = toHsl(c); h[2] = held(tint < 0 ? h[2] * (1 + tint) : h[2] * (1 - tint) + tint); c = toRgb(h); }
    return c;
  }
  async function cellStyles(zip, name, theme) {
    const x = name ? await zip.xml(name) : null, own = new Map(kids(kid(x, 'numFmts'), 'numFmt').map(f => [+at(f, 'numFmtId'), at(f, 'formatCode')]));
    const typed = (f, i, all) => {
      const on = n => { const k = kid(f, n); return k && at(k, 'val') !== '0' && at(k, 'val') !== 'false' && at(k, 'val') !== 'none'; }, c = cellColour(kid(f, 'color'), theme), sz = num(val(f, 'sz')), base = num(val(all[0], 'sz'), 11);
      return `${on('b') ? 'font-weight:600;' : ''}${on('i') ? 'font-style:italic;' : ''}${on('u') || on('strike') ? `text-decoration:${on('u') ? 'underline ' : ''}${on('strike') ? 'line-through' : ''};` : ''}${c && c.join() !== '0,0,0' ? `color:${css(c)};` : ''}${sz && sz !== base ? `font-size:${Math.max(8, Math.min(48, sz / base * 12.5)).toFixed(1)}px;` : ''}`;
    }, fonts = kids(kid(x, 'fonts'), 'font').map(typed);
    const filled = f => { const p = kid(f, 'patternFill'), g = kid(f, 'gradientFill'); if (g) { const c = cellColour(kid(kids(g, 'stop')[0], 'color'), theme); return c ? `background:${css(c)};` : ''; } const c = p && at(p, 'patternType') !== 'none' && at(p, 'patternType') !== 'gray125' ? cellColour(kid(p, 'fgColor'), theme) || cellColour(kid(p, 'bgColor'), theme) : null; return c ? `background:${css(c)};` : ''; }, fills = kids(kid(x, 'fills'), 'fill').map(filled);
    const borders = kids(kid(x, 'borders'), 'border').map(b => ['left', 'right', 'top', 'bottom'].map(s => { const e = kid(b, s), how = at(e, 'style'); if (!how || how === 'none') return ''; const c = cellColour(kid(e, 'color'), theme) || [0, 0, 0]; return `border-${s}:${/thick/.test(how) ? 2.5 : /medium/.test(how) ? 1.5 : 1}px ${/dash/i.test(how) ? 'dashed' : /dot|hair/i.test(how) ? 'dotted' : how === 'double' ? 'double' : 'solid'} ${css(c)};`; }).join(''));
    const looks = kids(kid(x, 'cellXfs'), 'xf').map(f => {
      const a = kid(f, 'alignment'), h = at(a, 'horizontal'), v = at(a, 'vertical'), id = num(at(f, 'numFmtId')), side = { left: 'left', right: 'right', center: 'center', centerContinuous: 'center', justify: 'justify', distributed: 'justify' }[h];
      return { code: own.get(id) ?? FMT[id] ?? '', side: !!side, css: `${fonts[num(at(f, 'fontId'))] || ''}${fills[num(at(f, 'fillId'))] || ''}${borders[num(at(f, 'borderId'))] || ''}${side ? `text-align:${side};` : ''}${v === 'center' ? 'vertical-align:middle;' : v === 'top' ? 'vertical-align:top;' : ''}${yes(at(a, 'wrapText')) ? 'white-space:pre-wrap;overflow-wrap:anywhere;' : ''}${num(at(a, 'indent')) ? `padding-left:${6 + 9 * Math.min(15, num(at(a, 'indent')))}px;` : ''}` };
    });
    // (the looks that rules put on: a rule's fill says its colour as the one behind)
    looks.dxfs = kids(kid(x, 'dxfs'), 'dxf').map(d => { const p = kid(d, 'fill', 'patternFill'), c = cellColour(kid(p, 'bgColor'), theme) || (kid(d, 'fill') && cellColour(kid(p, 'fgColor'), theme)); return `${kid(d, 'font') ? typed(kid(d, 'font'), 0, [kid(d, 'font')]) : ''}${c ? `background:${css(c)};` : ''}`; });
    return looks;
  }
  // (a table within a sheet, as Excel's own styles dress it: the file says only the style's name. {of: which cells, css})
  async function dressed(zip, rels, theme) {
    const out = [], soft = (c, n) => css(c.map(v => Math.round(v * n + 255 * (1 - n))));
    for (const r of rels.values()) {
      if (r.type !== 'table') continue;
      const t = await zip.xml(r.to), [a, b] = (at(t, 'ref') || '').split(':').map(cellAt), info = kid(t, 'tableStyleInfo'), m = /^TableStyle(Light|Medium|Dark)(\d+)$/.exec(at(info, 'name') || '');
      if (!a || !b || !m) continue;
      const k = (+m[2] - 1) % 7, c = theme[k ? `accent${k}` : 'dk1'], light = m[1] === 'Light', plain = light && +m[2] < 8, head = num(at(t, 'headerRowCount'), 1), foot = num(at(t, 'totalsRowCount')), bands = at(info, 'showRowStripes') !== '0', line = `1px solid ${soft(c, .4)}`;
      out.push((i, j) => {
        if (i < a[0] || i > b[0] || j < a[1] || j > b[1]) return '';
        if (j < a[1] + head) return plain ? `font-weight:600;color:${css(c)};border-top:1px solid ${css(c)};border-bottom:1px solid ${css(c)};` : `font-weight:600;color:#fff;background:${css(c)};`;
        if (foot && j > b[1] - foot) return `font-weight:600;border-top:1px solid ${css(c)};`;
        const band = bands && (j - a[1] - head) % 2 === 0;
        return `${band ? `background:${soft(c, plain ? .14 : .2)};` : light || +m[2] < 8 ? '' : `background:${soft(c, .1)};`}border-bottom:${line};`;
      });
    }
    return out;
  }
  // (rules that colour a cell by what is in it: scales, bars, and comparisons with a figure or a word)
  function ruled(x, dxfs, theme, value) {
    const out = [];
    for (const f of kids(x, 'conditionalFormatting')) {
      const areas = (at(f, 'sqref') || '').split(/\s+/).map(a => { const [p, q = p] = a.split(':').map(cellAt); return p && q && [p, q]; }).filter(Boolean), inside = (i, j) => areas.some(([p, q]) => i >= p[0] && i <= q[0] && j >= p[1] && j <= q[1]);
      let all = null;
      const nums = () => { if (!all) { all = []; for (const [p, q] of areas) for (let j = p[1]; j <= Math.min(q[1], p[1] + 20000); j++) for (let i = p[0]; i <= Math.min(q[0], 399); i++) { const v = value(i, j); if (typeof v === 'number') all.push(v); } all.sort((a, b) => a - b); } return all; };
      const mark = v => { const n = nums(), t = at(v, 'type'), k = num(at(v, 'val')); return !n.length ? 0 : t === 'min' || t === 'autoMin' ? n[0] : t === 'max' || t === 'autoMax' ? n[n.length - 1] : t === 'percent' ? n[0] + (n[n.length - 1] - n[0]) * k / 100 : t === 'percentile' ? n[Math.round((n.length - 1) * k / 100)] : k; };
      for (const r of kids(f, 'cfRule')) {
        const type = at(r, 'type'), scale = kid(r, 'colorScale'), bar = kid(r, 'dataBar'), look = dxfs[num(at(r, 'dxfId'), -1)] || '', asks = kids(r, 'formula').map(q => q.textContent.trim()), of = q => (/^-?[\d.]+(e[+-]?\d+)?$/i.test(q) ? +q : /^"[^]*"$/.test(q) ? q.slice(1, -1).replace(/""/g, '"') : undefined);
        if (scale) {
          const cols = kids(scale, 'color').map(c => cellColour(c, theme) || [255, 255, 255]);
          let marks = null;
          out.push([inside, v => {
            if (typeof v !== 'number') return '';
            marks = marks || kids(scale, 'cfvo').map(mark);
            let k = 0;
            while (k < marks.length - 2 && v > marks[k + 1]) k++;
            const t = held((v - marks[k]) / ((marks[k + 1] - marks[k]) || 1));
            return `background:${css(cols[k].map((c, i) => Math.round(c + (cols[k + 1][i] - c) * t)))};`;
          }]);
        } else if (bar) {
          const c = css([...(cellColour(kid(bar, 'color'), theme) || [99, 142, 198]).slice(0, 3), .55]);
          let ends = null;
          out.push([inside, v => { if (typeof v !== 'number') return ''; ends = ends || kids(bar, 'cfvo').map(mark); const lo = Math.min(0, ends[0]); return `background:linear-gradient(90deg,${c} ${(held((v - lo) / ((ends[1] - lo) || 1)) * 100).toFixed(1)}%,transparent 0);`; }]);
        } else if (look && type === 'cellIs') {
          const [p, q] = asks.map(of), op = at(r, 'operator'), tests = { lessThan: v => v < p, lessThanOrEqual: v => v <= p, greaterThan: v => v > p, greaterThanOrEqual: v => v >= p, equal: v => v === p, notEqual: v => v !== p, between: v => v >= p && v <= q, notBetween: v => v < p || v > q };
          if (p !== undefined && tests[op]) out.push([inside, v => (typeof v === typeof p && tests[op](v) ? look : '')]);
        } else if (look && /^(containsText|notContainsText|beginsWith|endsWith)$/.test(type)) {
          const t = (at(r, 'text') || '').toLowerCase();
          if (t) out.push([inside, v => { const s = String(v ?? '').toLowerCase(); return (type === 'containsText' ? s.includes(t) : type === 'notContainsText' ? !s.includes(t) : type === 'beginsWith' ? s.startsWith(t) : s.endsWith(t)) ? look : ''; }]);
        }
      }
    }
    return out;
  }
  const runs = el => [...(el ? el.children : [])].map(c => (c.localName === 't' ? c.textContent : c.localName === 'r' ? (kid(c, 't') || {}).textContent || '' : '')).join('');
  // ---------- formulas ----------
  // A library that writes a workbook leaves out what its formulas come to: Excel finds that out when it first opens the file.
  // The common ones are worked out here, and said to be. Nothing is guessed: what asks for more than these, what Excel reads by
  // the country it is in, and what it comes upon only by the way it looks for it, is UNKNOWN, and the formula is shown as it is
  // written.
  class Err extends Error {}  // (#DIV/0! and its kin: a result like another, that goes on into what is made of it)
  // (not now: CELL is to be worked out first, standing too far down a row of formulas each of which asks for the next; or without
  // one, this has taken long enough, and the page is let go on for a moment)
  class Later extends Error { constructor(cell) { super('later'); this.cell = cell; } }
  const ODD = {}, unknown = () => { throw new Error('unknown'); }, bad = what => { throw new Err(what); }, missing = () => bad('#N/A');
  const same15 = v => (Number.isInteger(v) ? v : +v.toPrecision(14)), keyOf = v => (typeof v === 'number' ? same15(v) : typeof v === 'string' ? 's' + v.toLowerCase() : 'b' + v), loose = v => { const t = typeof v === 'string' ? v.trim() : ''; return t !== '' && Number.isFinite(+t) ? +t : v; };
  // (a row or a column in which many formulas look something up: where each thing stands in it is found out once)
  class Line {
    constructor(list) { this.list = list; this.in = new Map(); }
    // the places of what has this KEY (LOOSELY: "5" is 5, as COUNTIF has it)
    places(key, loosely) {
      let at = this.in.get(!!loosely);
      if (!at) { at = new Map(); this.list.forEach((x, i) => { if (x === null || x instanceof Err) return; const k = keyOf(loosely ? loose(x) : x), was = at.get(k); if (was) was.push(i); else at.set(k, [i]); }); this.in.set(!!loosely, at); }
      return at.get(key) || [];
    }
    exact(v, last) { const l = this.places(keyOf(v)); return l.length ? l[last ? l.length - 1 : 0] : -1; }
    like(v, last) { const is = asks('=' + v); return last ? this.list.findLastIndex(is) : this.list.findIndex(is); }
    // the last that is not above V (DOWN: not below it) in a list that is in that order. What Excel comes upon in one that is in
    // none, or among several alike on the way down, goes by where it looks first
    near(v, down) {
      const key = `${typeof v} ${!!down}`;
      if (!this.in.has(key)) { const at = this.list.flatMap((x, i) => (x !== null && typeof x === typeof v ? [i] : [])); this.in.set(key, at.every((i, n) => { const c = n ? cmp(this.list[at[n - 1]], this.list[i]) : 0; return !n || (down ? c > 0 : c <= 0); }) ? at : null); }
      const at = this.in.get(key) || unknown();
      let lo = 0, hi = at.length;
      while (lo < hi) { const m = (lo + hi) >> 1, c = cmp(this.list[at[m]], v); if (down ? c >= 0 : c <= 0) lo = m + 1; else hi = m; }
      return lo ? at[lo - 1] : -1;
    }
  }
  // (cells laid out in rows, R by C. Of a very large area only that part is held in which anything stands: LEFT is how many empty
  // ones are not. One that cannot be worked out is in nobody's way until it is asked for)
  class Area {
    constructor(rows, R = rows.length, C = rows.length ? rows[0].length : 0) { this.rows = rows; this.R = R; this.C = C; this.wide = rows.length ? rows[0].length : 0; this.left = R * C - rows.length * this.wide; this.lines = new Map(); }
    get(i, j) { const r = this.rows[i], v = r && r[j]; if (v === ODD) unknown(); return v === undefined ? null : v; }
    all() { const l = this.flat || (this.flat = this.rows.flat()); if (this.sound === undefined) this.sound = !l.includes(ODD); return this.sound ? l : unknown(); }
    line(n, lying) {
      const key = lying ? -1 - n : n;
      if (!this.lines.has(key)) { const l = lying ? (this.rows[n] || []).slice() : this.rows.map(r => r[n] ?? null); this.lines.set(key, l.includes(ODD) ? null : new Line(l)); }
      return this.lines.get(key) || unknown();
    }
  }
  const areaOf = v => (v instanceof Area ? v : new Area([[v]]));
  const first = v => { if (v instanceof Area) { if (v.R * v.C !== 1) unknown(); v = v.get(0, 0); } if (v instanceof Err) throw v; return v; };
  const calm = f => { try { return f(); } catch (e) { if (e instanceof Err) return e; throw e; } };  // (for those that ask whether it is an error)
  // (a figure written as words, as Excel reads one; null where it is none. For CTX a day too, in the one way of writing it that is
  // the same everywhere. Any other day, an hour, a sum of money is read by the country)
  const ABOUT = /^[-+(]*\s*[$¥€£]\s*\d|^\(?\d[\d.,]*\)?\s*[$¥€£)]$|^\d{1,4}\s*[-/.:年月]\s*\d|^\d{1,2}[- ]?(?:jan|feb|mar|apr|may|jun|jul|aug|sep|oct|nov|dec)|^(?:jan|feb|mar|apr|may|jun|jul|aug|sep|oct|nov|dec)[a-z]*\.?[- ]*\d/i;
  function figure(text, ctx) {
    const t = text.trim(), m = /^([-+]?)(\d{1,3}(?:,\d{3})+(?:\.\d*)?|(?:\d+\.?\d*|\.\d+)(?:e[-+]?\d+)?)(%?)$/i.exec(t), d = ctx && /^(\d{4})([-/])(\d{1,2})\2(\d{1,2})$/.exec(t);
    if (m) return (m[1] === '-' ? -1 : 1) * +m[2].replace(/,/g, '') / (m[3] ? 100 : 1);
    if (d) return dayOf(+d[1], +d[3], +d[4], ctx);
    return ABOUT.test(t) ? unknown() : null;
  }
  const toN = v => { v = first(v); if (typeof v === 'number') return v; if (v === null) return 0; if (typeof v === 'boolean') return +v; const n = figure(v); return n === null ? bad('#VALUE!') : n; };
  const toS = v => { v = first(v); return v === null ? '' : typeof v === 'number' ? any(v) : typeof v === 'boolean' ? String(v).toUpperCase() : v; };
  const toB = v => { v = first(v); if (typeof v === 'string') { if (/^(true|false)$/i.test(v)) return /^t/i.test(v); bad('#VALUE!'); } return !!v; };
  function cmp(a, b) {
    const none = o => (typeof o === 'string' ? '' : typeof o === 'boolean' ? false : 0), rank = v => (typeof v === 'number' ? 0 : typeof v === 'string' ? 1 : 2);
    if (a === null) a = none(b);
    if (b === null) b = none(a);
    if (rank(a) !== rank(b)) return rank(a) - rank(b);
    if (typeof a === 'string') { a = a.toLowerCase(); b = b.toLowerCase(); } else if (typeof a === 'number') { a = same15(a); b = same15(b); }
    return a < b ? -1 : a > b ? 1 : 0;
  }
  const good = v => (Number.isFinite(v) ? v : bad('#NUM!'));
  const OPS = { '+': (a, b) => good(toN(a) + toN(b)), '-': (a, b) => good(toN(a) - toN(b)), '*': (a, b) => good(toN(a) * toN(b)), '/': (a, b) => { const d = toN(b), n = toN(a); if (!d) bad('#DIV/0!'); return good(n / d); }, '^': (a, b) => good(toN(a) ** toN(b)), '&': (a, b) => toS(a) + toS(b), '=': (a, b) => cmp(a, b) === 0, '<>': (a, b) => cmp(a, b) !== 0, '<': (a, b) => cmp(a, b) < 0, '>': (a, b) => cmp(a, b) > 0, '<=': (a, b) => cmp(a, b) <= 0, '>=': (a, b) => cmp(a, b) >= 0 };
  // (one operation on two values; or, where the formula is one of MANY results, on each of two areas laid over one another: of one
  // size, or one row or column of it. Elsewhere Excel takes the cell of the area that stands beside the formula)
  function lift(f, a, b, many) {
    const on = [a, b].filter(x => x instanceof Area && x.R * x.C !== 1);
    if (!on.length) return f(first(a), first(b));
    const R = Math.max(...on.map(x => x.R)), C = Math.max(...on.map(x => x.C)), pick = (x, i, j) => (on.includes(x) ? x.get(x.R === 1 ? 0 : i, x.C === 1 ? 0 : j) : x);
    if (!many || on.some(x => x.left || (x.R !== 1 && x.R !== R) || (x.C !== 1 && x.C !== C))) unknown();
    return new Area(Array.from({ length: R }, (_, i) => Array.from({ length: C }, (_, j) => calm(() => f(first(pick(a, i, j)), first(pick(b, i, j)))))));
  }
  const WORD = /\s*(?:("(?:[^"]|"")*")|((?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?)|((?:'(?:[^']|'')+'|[\p{L}_][\p{L}\p{N}_.]*)!)?(\$?[A-Z]{1,3}\$?\d{1,7}(?::\$?[A-Z]{1,3}\$?\d{1,7})?|\$?[A-Z]{1,3}:\$?[A-Z]{1,3})(?![\p{L}\p{N}_.(!])|([\p{L}_][\p{L}\p{N}_.]*)(\()?|(<=|>=|<>|[-+*\/^&=<>(),%{};]))/iuy;
  const NONE = () => null;  // (a place between two commas in which nothing is said)
  // (a formula as a function that works it out; CTX gives cells, names and the day. MANY: it was entered as one that gives many)
  function parse(text, sheet, ctx, many) {
    const all = [];
    for (let i = 0; i < text.length && text.slice(i).trim(); i = WORD.lastIndex) { WORD.lastIndex = i; const m = WORD.exec(text); if (!m) unknown(); all.push(m); }
    let p = 0;
    const sign = () => all[p] && all[p][7], take = s => (sign() === s ? (p++, true) : false), need = s => { if (!take(s)) unknown(); };
    const chain = (next, ops) => () => { let a = next(); while (sign() && ops.includes(sign())) { const f = OPS[all[p++][7]], l = a, r = next(), on = many; a = () => lift(f, l(), r(), on); } return a; };
    const atom = () => {
      const t = all[p++] || unknown();
      if (t[1]) { const v = t[1].slice(1, -1).replace(/""/g, '"'); return () => v; }
      if (t[2]) { const v = +t[2]; return () => v; }
      if (t[4]) { const of = t[3] ? t[3].slice(0, -1).replace(/^'|'$/g, '').replace(/''/g, "'") : sheet, at_ = t[4].replace(/\$/g, '').toUpperCase(); return Object.assign(() => ctx.ref(of, at_), { cell: true }); }
      if (t[5]) {
        const name = t[5].toUpperCase().replace(/^_XLFN\.|^_XLWS\./g, '');
        if (!t[6]) return name === 'TRUE' ? () => true : name === 'FALSE' ? () => false : ctx.name(t[5], sheet);
        const f = Object.hasOwn(FN, name) ? FN[name] : unknown(), args = [], was = many;
        if (name === 'SUMPRODUCT') many = true;
        if (!take(')')) { do args.push(sign() === ',' || sign() === ')' ? NONE : expr()); while (take(',')); need(')'); }
        many = was;
        return () => f(args, ctx);
      }
      if (t[7] === '(') { const a = expr(); need(')'); return a; }
      if (t[7] === '{') { const rows = [[]]; for (;;) { const a = sign() === '-' ? (p++, -1) : 1, c = all[p++] || unknown(); rows[rows.length - 1].push(c[1] ? c[1].slice(1, -1).replace(/""/g, '"') : c[2] ? a * +c[2] : unknown()); if (take(',')) continue; if (take(';')) { rows.push([]); continue; } need('}'); break; } if (rows.some(r => r.length !== rows[0].length)) unknown(); const v = new Area(rows); return () => v; }
      return unknown();
    };
    const post = () => { let a = atom(); while (take('%')) { const l = a; a = () => toN(l()) / 100; } return a; };
    const unary = () => { if (take('-')) { const a = unary(), on = many; return () => lift((x, y) => toN(x) * y, a(), -1, on); } return take('+') ? unary() : post(); };
    const expr = chain(chain(chain(chain(chain(unary, ['^']), ['*', '/']), ['+', '-']), ['&']), ['=', '<>', '<', '>', '<=', '>=']), out = expr();
    if (p < all.length) unknown();
    return out;
  }
  // (the figures of what a function is given: of cells only the figures count, words and TRUE among them do not)
  const nums = a => { const out = [], cells = l => { for (const x of l) { if (x instanceof Err) throw x; if (typeof x === 'number') out.push(x); } }; for (const f of a) { const v = f(); if (v instanceof Area) cells(v.all()); else if (f.cell) cells([v]); else if (f !== NONE) out.push(toN(v)); } return out; };
  const sum = a => { let t = 0, c = 0; for (const x of a) { const y = x - c, n = t + y; c = n - t - y; t = n; } return t; };
  const list = f => areaOf(f()).all(), most = (l, f) => (l.length ? l.reduce((a, b) => f(a, b)) : 0), truths = a => a.flatMap(list).filter(v => v !== null && typeof v !== 'string').map(toB);
  // (what a condition of COUNTIF and its kin asks for: a figure, words with * and ?, >5, <>x, >=2026-01-31. KEY: the one thing it
  // can be, where it asks for one)
  function asks(c, ctx) {
    c = first(c);
    if (typeof c === 'boolean') return v => v === c;
    const m = typeof c === 'string' ? /^(<=|>=|<>|=|<|>)?([\s\S]*)$/.exec(c) : ['', '', ''], op = m[1] || '=', words = m[2].toLowerCase(), n = typeof c === 'string' ? figure(m[2], ctx) : c || 0;
    if (/^(#|true$|false$)/.test(words)) unknown();
    if (op !== '=' && op !== '<>') { if (n === null && !words) unknown(); return v => typeof v === (n === null ? 'string' : 'number') && OPS[op](v, n === null ? words : n); }
    const wild = n === null && /[*?~]/.test(words) && new RegExp('^' + words.replace(/[.+^$(){}|[\]\\]/g, '\\$&').replace(/~[*?~]|[*?]/g, x => (x[1] ? (x[1] === '~' ? '~' : '\\' + x[1]) : x === '*' ? '[\\s\\S]*' : '[\\s\\S]')) + '$', 'i'), one = n !== null || (words && !wild), key = keyOf(n === null ? words : n);
    const is = one ? v => v !== null && !(v instanceof Err) && keyOf(loose(v)) === key : wild ? v => typeof v === 'string' && wild.test(v) : v => v === null || (v === '' && !m[1]);
    if (op === '<>') return v => !is(v);
    if (one) is.key = key;
    return is;
  }
  // (where in areas of one size all the conditions of A, from FROM on, hold: [row, column] of each, and how many MORE among the
  // empty ones that are not held)
  function picked(a, from, ctx) {
    const on = [];
    for (let i = from; i + 1 < a.length; i += 2) on.push([areaOf(a[i]()), asks(a[i + 1](), ctx)]);
    const one = (on[0] || unknown())[0], at_ = [], R = Math.max(...on.map(([x]) => x.rows.length)), C = Math.max(...on.map(([x]) => x.wide)), all = (i, j) => on.every(([x, is]) => is(x.get(i, j))), quick = one.C === 1 && on.find(([, is]) => is.key !== undefined);
    if (on.some(([x]) => x.R !== one.R || x.C !== one.C)) bad('#VALUE!');
    if (quick) { for (const i of quick[0].line(0).places(quick[1].key, true)) if (all(i, 0)) at_.push([i, 0]); } else for (let i = 0; i < R; i++) for (let j = 0; j < C; j++) if (all(i, j)) at_.push([i, j]);
    return { at: at_, one, R, C, more: on.every(([, is]) => is(null)) ? one.R * one.C - R * C : 0 };
  }
  // (the figures of FROM that stand there, also beside those empty ones that are not held. One of them an error: so is what is
  // made of them)
  const those = (p, from) => {
    from = areaOf(from);
    if (from.R !== p.one.R || from.C !== p.one.C) unknown();
    const all = p.at.map(([i, j]) => from.get(i, j));
    if (p.more) for (let i = 0; i < from.rows.length; i++) for (let j = i < p.R ? p.C : 0; j < from.wide; j++) all.push(from.get(i, j));
    return all.filter(v => { if (v instanceof Err) throw v; return typeof v === 'number'; });
  };
  const if_ = (a, c) => { const p = picked(a.slice(0, 2), 0, c); return those(p, a[2] ? a[2]() : p.one); }, ifs = (a, c) => those(picked(a, 1, c), a[0]()), many_ = (a, c) => { const p = picked(a, 0, c); return p.at.length + p.more; };
  const mean = v => (v.length ? sum(v) / v.length : bad('#DIV/0!')), spread = (v, less) => { if (v.length <= less) bad('#DIV/0!'); const m = mean(v); return sum(v.map(x => (x - m) ** 2)) / (v.length - less); };
  const away = (v, d, how) => { d = Math.trunc(d); const k = 10 ** Math.abs(d), x = d < 0 ? v / k : v * k, r = how(+Math.abs(x).toPrecision(15)) * Math.sign(x); return d < 0 ? r * k : +(r / k).toPrecision(15); }, step = (a, how) => { const s = opt(a, 1, 1); return s ? +(how(+(toN(a[0]()) / s).toPrecision(15)) * s).toPrecision(15) : 0; };
  // (days are counted from 1900, which Excel takes for a leap year, or in some files from 1904)
  const dayOf = (y, m, d, c) => { const n = Date.UTC(y < 1900 ? y + 1900 : y, m - 1, d) / 864e5 + 25569 - (c.from1904 ? 1462 : 0); return c.from1904 || n > 60 ? n : n - 1; }, dateOf = (n, c) => (n < 0 ? bad('#NUM!') : new Date((Math.floor(n) + (c.from1904 ? 1462 : n < 60 ? 1 : 0) - 25569) * 864e5));
  const date = (a, c) => { const n = toN(a[0]()), d = dateOf(n, c); return Math.floor(n) || c.from1904 ? [d.getUTCFullYear(), d.getUTCMonth() + 1, d.getUTCDate(), d.getUTCDay()] : [1900, 1, 0, 6]; };
  const months = (a, c, more, day) => { const [y, m, d] = date(a, c), last = new Date(Date.UTC(y, m - 1 + Math.trunc(toN(a[1]())) + more + 1, 0)); return dayOf(last.getUTCFullYear(), last.getUTCMonth() + 1, day ? Math.min(d, last.getUTCDate()) : last.getUTCDate(), c); }, now = c => { const d = new Date(); return dayOf(d.getFullYear(), d.getMonth() + 1, d.getDate(), c) + (d.getHours() * 60 + d.getMinutes()) / 1440; };
  // (V in LINE: HOW 0 as it is, with * and ?; 1 the last that is not above it; -1 not below it)
  const find = (v, line, how) => { v = first(v) ?? 0; return how ? line.near(v, how < 0) : typeof v === 'string' && /[*?~]/.test(v) ? line.like(v) : line.exact(v); };
  const nth = n => (n < 1 ? bad('#VALUE!') : Math.trunc(n)), long = n => (n < 0 ? bad('#VALUE!') : Math.trunc(n)), along = x => (x.C === 1 ? x.line(0) : x.R === 1 ? x.line(0, true) : missing()), row = (t, i) => new Area([Array.from({ length: t.C }, (_, j) => t.get(i, j))]), column = (t, j) => (t.left ? unknown() : new Area(Array.from({ length: t.R }, (_, i) => [t.get(i, j)])));
  const flow = (r, n, pmt, pv, fv, due) => (r ? pv * (1 + r) ** n + pmt * (1 + r * due) * (((1 + r) ** n - 1) / r) + fv : pv + pmt * n + fv), opt = (a, i, or) => (a[i] ? toN(a[i]()) : or), ordered = (a, down) => { const v = nums([a[0]]).sort((x, y) => (down ? y - x : x - y)), k = Math.ceil(toN(a[1]())); return k < 1 || k > v.length ? bad('#NUM!') : v[k - 1]; };
  const FN = {
    SUM: a => sum(nums(a)), PRODUCT: a => { const v = nums(a); return v.length ? v.reduce((x, y) => x * y, 1) : 0; }, AVERAGE: a => mean(nums(a)), MIN: a => most(nums(a), Math.min), MAX: a => most(nums(a), Math.max), SUMSQ: a => sum(nums(a).map(x => x * x)),
    COUNT: a => a.reduce((n, f) => { const v = calm(f); return n + (v instanceof Area ? v.all().filter(x => typeof x === 'number').length : typeof v === 'number' ? 1 : 0); }, 0), COUNTA: a => a.reduce((n, f) => { const v = calm(f); return n + (v instanceof Area ? v.all().filter(x => x !== null).length : v === null ? 0 : 1); }, 0), COUNTBLANK: a => { const x = areaOf(a[0]()); return x.all().filter(v => v === null || v === '').length + x.left; }, ROWS: a => areaOf(a[0]()).R, COLUMNS: a => areaOf(a[0]()).C,
    MEDIAN: a => { const v = nums(a).sort((x, y) => x - y), n = v.length; if (!n) bad('#NUM!'); return n % 2 ? v[(n - 1) / 2] : (v[n / 2 - 1] + v[n / 2]) / 2; }, LARGE: a => ordered(a, true), SMALL: a => ordered(a), RANK: a => { const v = toN(a[0]()), l = nums([a[1]]), up = opt(a, 2, 0); return l.includes(v) ? 1 + l.filter(x => (up ? x < v : x > v)).length : missing(); },
    PERCENTILE: a => { const v = nums([a[0]]).sort((x, y) => x - y), k = toN(a[1]()) * (v.length - 1), i = Math.floor(k); if (!v.length || k < 0 || i >= v.length) bad('#NUM!'); return v[i] + ((v[i + 1] ?? v[i]) - v[i]) * (k - i); },
    VAR: a => spread(nums(a), 1), VARP: a => spread(nums(a), 0), STDEV: a => Math.sqrt(spread(nums(a), 1)), STDEVP: a => Math.sqrt(spread(nums(a), 0)),
    IF: a => (toB(a[0]()) ? (a[1] ? a[1]() : true) : a[2] ? a[2]() : false), IFS: a => { for (let i = 0; i + 1 < a.length; i += 2) if (toB(a[i]())) return a[i + 1](); return missing(); }, IFERROR: a => { const v = calm(() => first(a[0]())); return v instanceof Err ? a[1]() : v; }, IFNA: a => { const v = calm(() => first(a[0]())); return v instanceof Err && v.message === '#N/A' ? a[1]() : v; },
    AND: a => { const l = truths(a); return l.length ? l.every(Boolean) : bad('#VALUE!'); }, OR: a => { const l = truths(a); return l.length ? l.some(Boolean) : bad('#VALUE!'); }, NOT: a => !toB(a[0]()), CHOOSE: a => (a[nth(toN(a[0]()))] || (() => bad('#VALUE!')))(), SWITCH: a => { const v = first(a[0]()); let i = 1; for (; i + 1 < a.length; i += 2) if (cmp(v, first(a[i]())) === 0) return a[i + 1](); return i < a.length ? a[i]() : missing(); },
    ROUND: a => away(toN(a[0]()), opt(a, 1, 0), Math.round), ROUNDUP: a => away(toN(a[0]()), opt(a, 1, 0), Math.ceil), ROUNDDOWN: a => away(toN(a[0]()), opt(a, 1, 0), Math.floor), TRUNC: a => away(toN(a[0]()), opt(a, 1, 0), Math.floor), INT: a => Math.floor(toN(a[0]())), CEILING: a => step(a, Math.ceil), FLOOR: a => step(a, Math.floor), MROUND: a => { const s = toN(a[1]()), x = s ? toN(a[0]()) / s : 0; return x < 0 ? bad('#NUM!') : +(Math.round(+x.toPrecision(15)) * s).toPrecision(15); }, QUOTIENT: a => { const d = toN(a[1]()); return d ? Math.trunc(toN(a[0]()) / d) : bad('#DIV/0!'); },
    ABS: a => Math.abs(toN(a[0]())), SQRT: a => good(Math.sqrt(toN(a[0]()))), POWER: a => good(toN(a[0]()) ** toN(a[1]())), EXP: a => good(Math.exp(toN(a[0]()))), LN: a => good(Math.log(toN(a[0]()))), LOG: a => good(Math.log(toN(a[0]())) / Math.log(opt(a, 1, 10))), LOG10: a => good(Math.log10(toN(a[0]()))), MOD: a => { const n = toN(a[0]()), d = toN(a[1]()); if (!d) bad('#DIV/0!'); return n - d * Math.floor(n / d); }, SIGN: a => Math.sign(toN(a[0]())), PI: () => Math.PI,
    COUNTIF: many_, COUNTIFS: many_, SUMIF: (a, c) => sum(if_(a, c)), SUMIFS: (a, c) => sum(ifs(a, c)), AVERAGEIF: (a, c) => mean(if_(a, c)), AVERAGEIFS: (a, c) => mean(ifs(a, c)), MAXIFS: (a, c) => most(ifs(a, c), Math.max), MINIFS: (a, c) => most(ifs(a, c), Math.min),
    // (what is no figure counts as 0 in it, TRUE too: that is why one writes --(A1:A9="x"))
    SUMPRODUCT: a => { const l = a.map(f => areaOf(f())), out = [], R = Math.max(...l.map(x => x.rows.length)), C = Math.max(...l.map(x => x.wide)); if (l.some(x => x.R !== l[0].R || x.C !== l[0].C)) bad('#VALUE!'); for (let i = 0; i < R; i++) for (let j = 0; j < C; j++) out.push(l.reduce((t, x) => { const v = first(x.get(i, j)); return t * (typeof v === 'number' ? v : 0); }, 1)); return sum(out); },
    VLOOKUP: a => { const t = areaOf(a[1]()), k = nth(toN(a[2]())), i = find(a[0](), t.line(0), a[3] && !toB(a[3]()) ? 0 : 1); return k > t.C ? bad('#REF!') : i < 0 ? missing() : t.get(i, k - 1); }, HLOOKUP: a => { const t = areaOf(a[1]()), k = nth(toN(a[2]())), i = find(a[0](), t.line(0, true), a[3] && !toB(a[3]()) ? 0 : 1); return k > t.R ? bad('#REF!') : i < 0 ? missing() : t.get(k - 1, i); },
    MATCH: a => { const i = find(a[0](), along(areaOf(a[1]())), Math.sign(opt(a, 2, 1))); return i < 0 ? missing() : i + 1; },
    INDEX: a => { const t = areaOf(a[0]()), n = [1, 2].map(i => Math.trunc(opt(a, i, 0))), [r, c] = !a[2] && t.R === 1 ? [1, n[0]] : n; if (r < 0 || c < 0) bad('#VALUE!'); if (r > t.R || c > t.C) bad('#REF!'); const i = r || (t.R === 1 ? 1 : 0), j = c || (t.C === 1 ? 1 : 0); return i && j ? t.get(i - 1, j - 1) : i ? row(t, i - 1) : j ? column(t, j - 1) : t; },
    XLOOKUP: a => { const on = areaOf(a[1]()), from = areaOf(a[2]()), said = i => (a[i] && a[i] !== NONE ? toN(a[i]()) : 0), how = said(4), way = said(5) || 1, v = first(a[0]()) ?? 0, line = along(on), down = on.C === 1; if (![0, 2].includes(how) || Math.abs(way) !== 1) unknown(); if ((down ? from.R : from.C) !== (down ? on.R : on.C)) bad('#VALUE!'); const i = how && typeof v === 'string' ? line.like(v, way < 0) : line.exact(v, way < 0); return i < 0 ? (a[3] && a[3] !== NONE ? a[3]() : missing()) : down ? row(from, i) : column(from, i); },
    CONCATENATE: a => a.map(f => toS(f())).join(''), CONCAT: a => a.flatMap(list).map(toS).join(''), TEXTJOIN: a => { const v = a.slice(2).flatMap(list).map(toS); return (toB(a[1]()) ? v.filter(Boolean) : v).join(toS(a[0]())); }, TEXT: (a, c) => { const v = first(a[0]()); return typeof v === 'string' && figure(v) === null ? v : number(toN(v), toS(a[1]()), c.from1904)[0]; }, VALUE: a => toN(a[0]()),
    LEFT: a => toS(a[0]()).slice(0, long(opt(a, 1, 1))), RIGHT: a => { const n = long(opt(a, 1, 1)); return n ? toS(a[0]()).slice(-n) : ''; }, MID: a => { const i = nth(toN(a[1]())) - 1; return toS(a[0]()).slice(i, i + long(toN(a[2]()))); }, LEN: a => toS(a[0]()).length, UPPER: a => toS(a[0]()).toUpperCase(), LOWER: a => toS(a[0]()).toLowerCase(), PROPER: a => toS(a[0]()).toLowerCase().replace(/(^|[^\p{L}])(\p{L})/gu, (_, x, y) => x + y.toUpperCase()), TRIM: a => toS(a[0]()).replace(/ +/g, ' ').replace(/^ | $/g, ''), REPT: a => { const s = toS(a[0]()), n = long(toN(a[1]())); return s.length * n > 32767 ? bad('#VALUE!') : s.repeat(n); }, EXACT: a => toS(a[0]()) === toS(a[1]()),
    SUBSTITUTE: a => (a[3] ? unknown() : toS(a[0]()).split(toS(a[1]()) || unknown()).join(toS(a[2]()))), FIND: a => { const i = toS(a[1]()).indexOf(toS(a[0]()), nth(opt(a, 2, 1)) - 1); return i < 0 ? bad('#VALUE!') : i + 1; }, SEARCH: a => { const w = toS(a[0]()).toLowerCase(), i = /[*?~]/.test(w) ? unknown() : toS(a[1]()).toLowerCase().indexOf(w, nth(opt(a, 2, 1)) - 1); return i < 0 ? bad('#VALUE!') : i + 1; },
    ISBLANK: a => calm(a[0]) === null, ISNUMBER: a => { const v = calm(a[0]); return v instanceof Area ? unknown() : typeof v === 'number'; }, ISTEXT: a => { const v = calm(a[0]); return v instanceof Area ? unknown() : typeof v === 'string'; }, ISERROR: a => calm(() => first(a[0]())) instanceof Err, ISNA: a => { const v = calm(() => first(a[0]())); return v instanceof Err && v.message === '#N/A'; }, NA: () => missing(),
    DATE: (a, c) => dayOf(toN(a[0]()), toN(a[1]()), toN(a[2]()), c), YEAR: (a, c) => date(a, c)[0], MONTH: (a, c) => date(a, c)[1], DAY: (a, c) => date(a, c)[2], WEEKDAY: (a, c) => { const d = date(a, c)[3], how = opt(a, 1, 1); return how === 1 ? d + 1 : how === 2 ? d || 7 : how === 3 ? (d + 6) % 7 : unknown(); }, TODAY: (a, c) => Math.floor(now(c)), NOW: (a, c) => now(c), EDATE: (a, c) => months(a, c, 0, true), EOMONTH: (a, c) => months(a, c, 0), DAYS: a => toN(a[0]()) - toN(a[1]()), HOUR: a => Math.floor((toN(a[0]()) % 1) * 24 + 1e-9), MINUTE: a => Math.floor((toN(a[0]()) % 1) * 1440 + 1e-9) % 60,
    PMT: a => { const r = toN(a[0]()), n = toN(a[1]()), pv = toN(a[2]()), fv = opt(a, 3, 0), due = opt(a, 4, 0); return good(r ? -(pv * (1 + r) ** n + fv) * r / ((1 + r * due) * ((1 + r) ** n - 1)) : -(pv + fv) / n); }, FV: a => good(-flow(toN(a[0]()), toN(a[1]()), toN(a[2]()), opt(a, 3, 0), 0, opt(a, 4, 0))), PV: a => { const r = toN(a[0]()), n = toN(a[1]()); return good(-(flow(r, n, toN(a[2]()), 0, opt(a, 3, 0), opt(a, 4, 0))) / (1 + r) ** n); }, NPV: a => { const r = toN(a[0]()); return good(sum(nums(a.slice(1)).map((v, i) => v / (1 + r) ** (i + 1)))); },
    IRR: a => { const v = nums([a[0]]), worth = r => sum(v.map((x, i) => x / (1 + r) ** i)); let lo = -.99, hi = 1; while (worth(lo) * worth(hi) > 0 && hi < 1e4) hi *= 4; if (worth(lo) * worth(hi) > 0) bad('#NUM!'); for (let i = 0; i < 200; i++) { const m = (lo + hi) / 2; if (worth(lo) * worth(m) <= 0) hi = m; else lo = m; } return (lo + hi) / 2; },
  };
  Object.assign(FN, { 'STDEV.S': FN.STDEV, 'STDEV.P': FN.STDEVP, 'VAR.S': FN.VAR, 'VAR.P': FN.VARP, 'RANK.EQ': FN.RANK, 'PERCENTILE.INC': FN.PERCENTILE, 'CEILING.MATH': FN.CEILING, 'FLOOR.MATH': FN.FLOOR });

  // ---------- a workbook ----------
  const ROWS = 400, COLS = 400;  // (as much of a sheet as is drawn at once, and as many of its columns as are drawn at all)
  // (a sheet's cells as the file holds them, and how far they go: `endC` counts also the columns past those drawn, `todo` are the
  // cells of which only the formula is there. What each says and looks like is found out when it is drawn. Of a very large sheet
  // the beginning is read)
  async function cellsOf(bk, name) {
    if (bk.got.has(name)) return bk.got.get(name);
    const bytes = await bk.zip.bytes(name);
    if (!bytes) throw new Error(tt('这张表在文件里找不到', 'This sheet is not in the file'));
    let text = shText(bytes), cut = false;
    if (text.length > 30e6) { const m = /<(\w+:)?sheetData/.exec(text.slice(0, 2e6)), p = (m && m[1]) || '', a = text.lastIndexOf('</' + p + 'row>', 30e6), b = text.lastIndexOf('</' + p + 'sheetData>'); if (a > 0 && b > a) { text = text.slice(0, a) + '</' + p + 'row>' + text.slice(b); cut = true; } }
    const x = xmlOf(text), out = { x, name, rows: new Map(), maxR: -1, maxC: 0, endC: 0, onlyR: -1, onlyC: 0, cut, todo: [] }, data = kid(x, 'sheetData'), many = [];
    // (a library that works nothing out writes 0 for what each formula comes to, and that all are to be worked out anew)
    const none = v => v === undefined || (bk.anew && v === '0');
    let r = -1;
    for (const row of kids(data, 'row')) {
      r = at(row, 'r') ? +at(row, 'r') - 1 : r + 1;
      if (!(r >= 0 && r < 1048576)) break;
      const cells = new Map();
      let k = -1;
      for (const c of row.children) {
        if (c.localName !== 'c') continue;
        const a = cellAt(at(c, 'r'));
        k = a ? a[0] : k + 1;
        if (k > 16383) continue;
        const t = at(c, 't') || 'n', v = kid(c, 'v'), f = kid(c, 'f'), cell = { t, v: t === 'inlineStr' ? runs(kid(c, 'is')) : v && v.textContent !== '' ? v.textContent : undefined, s: num(at(c, 's')), f: f ? f.textContent || (at(f, 't') === 'shared' ? '?' : '') : '', many: at(f, 't') === 'array' };
        if (cell.f && t === 'n' && none(cell.v)) { cell.v = undefined; out.todo.push([k, r]); if (cell.many) many.push([at(f, 'ref'), k, r]); } else if (cell.f && cell.v === undefined) out.todo.push([k, r]);
        cells.set(k, cell);
        if (cell.v !== undefined || cell.f) { out.endC = Math.max(out.endC, k); out.maxR = Math.max(out.maxR, r); if (k < COLS) out.maxC = Math.max(out.maxC, k); } else if (k < COLS && /background|border/.test((bk.looks[cell.s] || { css: '' }).css)) { out.onlyC = Math.max(out.onlyC, k); out.onlyR = Math.max(out.onlyR, r); }
      }
      out.rows.set(r, { cells, high: yes(at(row, 'customHeight')) ? num(at(row, 'ht')) * 4 / 3 : 0, off: yes(at(row, 'hidden')) });
    }
    // (a formula that fills several cells: what comes into the others is not known either)
    for (const [ref, k0, r0] of many) {
      const [p, q] = (ref || '').split(':').map(cellAt);
      if (!p || !q || (q[0] - p[0] + 1) * (q[1] - p[1] + 1) > 20000) continue;
      for (let j = p[1]; j <= q[1]; j++) for (let i = p[0]; i <= q[0]; i++) {
        if (i === k0 && j === r0) continue;
        if (!out.rows.has(j)) out.rows.set(j, { cells: new Map(), high: 0, off: false });
        const { cells } = out.rows.get(j), was = cells.get(i);
        if (!was || (!was.f && none(was.v))) cells.set(i, { t: 'n', v: undefined, s: was ? was.s : 0, f: '?' });
        out.endC = Math.max(out.endC, i); out.maxR = Math.max(out.maxR, j); if (i < COLS) out.maxC = Math.max(out.maxC, i);
      }
    }
    if (data) data.remove();
    bk.got.set(name, out);
    return out;
  }
  // (a day as a cell of days writes it, by the clock it names; what is none is a word)
  const dayIn = (text, from1904) => {
    const m = /^(\d{4})-(\d\d)-(\d\d)(?:T(\d\d)(?::(\d\d)(?::(\d\d(?:\.\d+)?))?)?(?:Z|[-+]\d\d(?::?\d\d)?)?)?$/i.exec(text.trim()), [y, mo, d, h, mi, s] = m ? m.slice(1).map(x => +(x || 0)) : [], day = m && new Date(Date.UTC(y, mo - 1, d));
    return m && y >= 1900 && day.getUTCMonth() === mo - 1 && day.getUTCDate() === d && h < 25 && mi < 60 && s < 60 ? dayOf(y, mo, d, { from1904 }) + (h * 3600 + mi * 60 + s) / 86400 : text;
  };
  // (what stands in a cell, as a value: worked out where the file has only the formula, and once. One that comes back to itself has
  // none, nor has one past what was read of a very large sheet)
  function valueOf(bk, s, k, r) {
    const row = s.rows.get(r), c = row && row.cells.get(k);
    if (!c) return s.cut && r > s.maxR ? unknown() : null;
    if (c.odd) unknown();
    if (c.val !== undefined) return c.val;
    if (c.v !== undefined) return (c.val = c.t === 's' ? bk.strings[+c.v] ?? '' : c.t === 'b' ? c.v === '1' : c.t === 'e' ? new Err(c.v) : c.t === 'n' ? (Number.isFinite(+c.v) ? +c.v : c.v) : c.t === 'd' ? dayIn(c.v, bk.from1904) : c.v);
    if (!c.f) return null;
    if (c.busy) unknown();
    if (bk.deep > 60) throw new Later([s, k, r]);
    if (bk.done && Date.now() > bk.until) throw new Later();
    c.busy = true; bk.deep++;
    try {
      c.go = c.go || parse(c.f, bk.nameOf.get(s.name), bk.ctx, c.many);
      const v = c.go(), one = v instanceof Area ? (c.many || v.R * v.C === 1 ? v.get(0, 0) : unknown()) : v;
      c.val = one === null ? 0 : one;
    } catch (e) {
      if (e instanceof Later) throw e;
      if (!(e instanceof Err)) { c.odd = bk.done = true; throw e; }
      c.val = e;
    } finally { c.busy = false; bk.deep--; }
    c.ours = true; c.go = null;
    bk.done = true;
    return c.val;
  }
  // (works CELLS out with whatever they ask for, and after every 30 ms of it, with one of them DONE at least, whether anything
  // came of it or not, lets the page go on for a moment. One that stands too far down a row of cells each of which asks for the
  // next is taken by itself first; one that is waited for already asks for itself)
  const breath = () => new Promise(f => setTimeout(f));
  async function settle(bk, cells) {
    let until = 0;
    for (const cell of cells) {
      for (const wait = [cell]; wait.length;) {
        const [s, k, r] = wait[wait.length - 1];
        let late = null;
        if (!until) { until = Date.now() + 30; bk.done = false; }
        bk.until = until; bk.deep = 0;
        try { valueOf(bk, s, k, r); } catch (e) { late = e instanceof Later ? e : null; }
        bk.until = Infinity;
        if (!late) wait.pop();
        else if (!late.cell) { await breath(); until = 0; }
        else if (wait.some(w => w.every((x, i) => x === late.cell[i]))) late.cell[0].rows.get(late.cell[2]).cells.get(late.cell[1]).odd = true;
        else wait.push(late.cell);
      }
    }
  }
  // (a cell as it is seen: its words, how it looks, how wide it asks to be)
  function seen(bk, s, k, r) {
    const c = s.rows.get(r).cells.get(k);
    if (c.see) return c.see;
    const look = bk.looks[c.s] || { code: '', css: '' };
    let v, say = '', side = '', ink = '', odd = false, late = false;
    try { v = valueOf(bk, s, k, r); } catch (e) { odd = true; late = e instanceof Later; }
    if (odd) { say = c.f === '?' ? '…' : '=' + c.f; ink = 'var(--faint)'; } else if (typeof v === 'number') { [say, ink] = number(v, look.code, bk.from1904); side = 'right'; } else if (typeof v === 'boolean') { say = v ? 'TRUE' : 'FALSE'; side = 'center'; } else if (v instanceof Err) { say = v.message; side = 'center'; } else if (typeof v === 'string') { const t = /@/.test(look.code) && pieces(look.code).find(q => q.text); say = t && look.code !== '@' ? t.list.map(q => (q.t === '@' ? v : q.v || '')).join('') : v; }
    const note = c.f && c.f !== '?' ? '=' + c.f.slice(0, 500) + (odd ? tt('\n文件里没有存它的结果，这里也算不出来。', '\nThe file does not hold what it comes to, and it cannot be worked out here.') : c.ours ? tt('\n文件里没有存它的结果，这是在这里算的。', '\nThe file does not hold what it comes to: worked out here.') : '') : '';
    const out = { say, v: odd ? undefined : v, wide: side === 'right' ? [...say].reduce((n, ch) => n + (ch > '⺀' ? 13 : 7.6), 14) : 0, css: (side && !look.side ? 'text-align:' + side + ';' : '') + look.css + (ink ? 'color:' + ink + ';' : ''), note };
    if (!late) c.see = out;
    return out;
  }
  // (whether a name's text goes by where it is used: a cell in it without its $)
  const drifts = text => [...text.replace(/"[^"]*"|'(?:[^']|'')*'/g, '0').matchAll(/(?:^|[^\p{L}\p{N}_.$])(\$?[A-Z]{1,3}(?:\$?\d{1,7}|:\$?[A-Z]{1,3}))(?![\p{L}\p{N}_.(!])/giu)].some(m => !/^\$[A-Z]+(\$\d+|:\$[A-Z]+)$/i.test(m[1]));
  async function book(el, it) {
    const zip = await open(it), main = await zip.main(), wb = await zip.xml(main), rels = await zip.rels(main), to = t => ([...rels.values()].find(r => r.type === t) || {}).to;
    if (!wb || !kid(wb, 'sheets')) throw new Error(tt('这种表格打不开', 'A sheet of this make cannot be opened'));
    const all = kids(kid(wb, 'sheets'), 'sheet').map(s => ({ name: at(s, 'name') || '', off: /hidden/i.test(at(s, 'state') || ''), to: (rels.get(rid(s)) || {}).to })), sheets = all.filter(s => s.to && !s.off), theme = await themeOf(zip, to('theme'));
    if (!sheets.length) throw new Error(tt('里面没有可以看的表', 'There is no sheet in it to look at'));
    const byName = new Map(all.map(s => [s.name.toLowerCase(), s.to])), names = new Map();
    for (const n of kids(kid(wb, 'definedNames'), 'definedName')) {
      const key = (at(n, 'name') || '').toLowerCase(), own = at(n, 'localSheetId');
      names.set(key, [...(names.get(key) || []), { of: own === null ? null : (all[+own] || {}).name, text: n.textContent }]);
    }
    const bk = { zip, theme, got: new Map(), areas: new Map(), held: 0, deep: 0, until: Infinity, anew: yes(at(kid(wb, 'calcPr'), 'fullCalcOnLoad')), nameOf: new Map(all.map(s => [s.to, s.name])), strings: kids(to('sharedStrings') ? await zip.xml(to('sharedStrings')) : null, 'si').map(runs), looks: await cellStyles(zip, to('styles'), theme), from1904: yes(at(kid(wb, 'workbookPr'), 'date1904')) };
    bk.ctx = {
      from1904: bk.from1904,
      // (one sheet's own names come before the workbook's; another sheet's is none here)
      name(n, sheet) {
        const l = names.get(n.toLowerCase()) || [], d = l.find(d => d.of === sheet) || l.find(d => d.of === null) || unknown();
        return drifts(d.text) ? unknown() : parse(d.text, sheet, this);
      },
      ref(sheet, ref) {
        const path = String(sheet).toLowerCase(), s = byName.has(path) ? bk.got.get(byName.get(path)) || unknown() : bad('#REF!'), [a, b] = ref.split(':'), p = cellAt(a);
        if (!b) return p ? valueOf(bk, s, p[0], p[1]) : unknown();
        const key = `${path}!${ref}`;
        if (bk.areas.has(key)) return bk.areas.get(key);
        // (A:C is all the rows there can be. What is held of an area ends where the sheet does)
        const f = p || cellAt(a + 1), t = cellAt(b) || [cellAt(b + 1)[0], 1048575], [i0, i1] = f[0] < t[0] ? [f[0], t[0]] : [t[0], f[0]], [j0, j1] = f[1] < t[1] ? [f[1], t[1]] : [t[1], f[1]], i2 = Math.min(i1, s.endC), j2 = Math.min(j1, s.maxR), n = Math.max(0, i2 - i0 + 1) * Math.max(0, j2 - j0 + 1), rows = [];
        if (n > 25e5 || (s.cut && j1 > s.maxR)) unknown();
        for (let j = j0; j <= j2; j++) { const l = []; for (let i = i0; i <= i2; i++) { let v; try { v = valueOf(bk, s, i, j); } catch (e) { if (e instanceof Later) throw e; v = ODD; } l.push(v); } rows.push(l); }
        const out = new Area(rows, j1 - j0 + 1, i1 - i0 + 1);
        // (kept, as the next formula asks for the same one as a rule; the oldest is let go of when they come to too much)
        if (n > 50) { bk.areas.set(key, out); bk.held += n; }
        while (bk.held > 4e6 && bk.areas.size > 1) { const [k, x] = bk.areas.entries().next().value; bk.areas.delete(k); bk.held -= x.rows.length * x.wide; }
        return out;
      },
    };
    // (a formula may ask for any of the sheets: all are read. One that cannot be is asked for in vain)
    bk.whole = () => (bk.wholly = bk.wholly || (async () => { for (const s of all) if (s.to && /worksheets?\//i.test(s.to)) await cellsOf(bk, s.to).catch(() => {}); })());
    // (the cells a chart names, one after another)
    bk.list = async text => {
      const cells = [];
      for (const m of text.matchAll(/((?:'(?:[^']|'')+'|[^'!,()]+)!)\$?([A-Z]{1,3})\$?(\d+)(?::\$?([A-Z]{1,3})\$?(\d+))?/g)) {
        const path = byName.get(m[1].slice(0, -1).replace(/^'|'$/g, '').replace(/''/g, "'").toLowerCase()), p = cellAt(m[2] + m[3]), q = m[4] ? cellAt(m[4] + m[5]) : p;
        if (!path) continue;
        const s = await cellsOf(bk, path);
        if (s.todo.length) await bk.whole();
        for (let j = p[1]; j <= Math.min(q[1], p[1] + 5000); j++) for (let i = p[0]; i <= q[0]; i++) cells.push([s, i, j]);
      }
      await settle(bk, cells);
      return cells.map(([s, i, j]) => { const row = s.rows.get(j); return row && row.cells.has(i) ? seen(bk, s, i, j) : { say: '', v: null }; });
    };
    el.innerHTML = `<div class="sho-x"></div>${sheets.length > 1 ? `<div class="sho-tabs" role="tablist">${sheets.map((s, i) => `<button type="button" role="tab" data-i="${i}">${esc(s.name)}</button>`).join('')}</div>` : ''}`;
    const room = el.querySelector('.sho-x'), show = async i => {
      const s = sheets[i];
      for (const b of el.querySelectorAll('.sho-tabs button')) { b.classList.toggle('on', +b.dataset.i === i); b.setAttribute('aria-selected', String(+b.dataset.i === i)); }
      for (const x of room.children) x.hidden = true;
      if (s.el) { s.el.hidden = false; if (s.el.shUp) s.el.shUp(); return; }
      s.el = document.createElement('div'); s.el.className = 'sho-g'; s.el.tabIndex = 0;
      s.el.innerHTML = `<div class="hint"><i class="kspin sm"></i>${tt('打开……', 'Opening…')}</div>`;
      room.appendChild(s.el);
      try { await sheet(s.el, bk, s.to); } catch (e) { s.el.innerHTML = `<div class="shv-no"><p>${esc(e.message)}</p></div>`; }
    };
    el.addEventListener('click', e => { const b = e.target.closest('.sho-tabs button'); if (b) show(+b.dataset.i); });
    const active = all[num(at(kid(wb, 'bookViews', 'workbookView'), 'activeTab'))];
    await show(Math.max(0, sheets.indexOf(active)));
  }
  async function sheet(el, bk, name) {
    const s = await cellsOf(bk, name), x = s.x, rels = await bk.zip.rels(name), wide = new Map(), base = num(at(kid(x, 'sheetFormatPr'), 'defaultColWidth'), 8.43), things = await drawings(bk.zip, rels, rid(kid(x, 'drawing')));
    // (nothing is measured on a sheet that is out of sight: another was asked for meanwhile)
    const insight = () => (el.hidden ? new Promise(f => { el.shUp = f; }) : null);
    if (s.todo.length) await bk.whole();
    if (x.localName === 'chartsheet') {  // (a sheet that is one chart and nothing else)
      const c = things.find(t => t.chart);
      await insight();
      el.innerHTML = '<div class="sho-1"></div>';
      if (c) await chart(el.firstElementChild, bk.zip, c.chart, bk.theme, Math.max(300, Math.min(600, el.clientHeight - 50)), bk.list);
      return;
    }
    for (const c of kids(kid(x, 'cols'), 'col')) for (let i = num(at(c, 'min'), 1); i <= Math.min(num(at(c, 'max'), 1), 1000); i++) wide.set(i - 1, yes(at(c, 'hidden')) ? 0 : num(at(c, 'width'), base));
    const merged = kids(kid(x, 'mergeCells'), 'mergeCell').map(m => (at(m, 'ref') || '').split(':').map(cellAt)).filter(([a, b]) => a && b && a[0] <= b[0] && a[1] <= b[1]);
    let { maxR, maxC } = s;
    for (const [a, b] of merged) if (a[1] <= maxR) maxC = Math.max(maxC, Math.min(b[0], COLS - 1));
    const links = new Map(kids(kid(x, 'hyperlinks'), 'hyperlink').map(h => [at(h, 'ref'), (rels.get(rid(h)) || {}).to]).filter(([, u]) => /^(https?:\/\/|mailto:)/i.test(u || '')));
    // (cells with a colour or a line and nothing in them: a little way past the last that says something)
    if (s.onlyR >= 0) { maxC = maxR < 0 ? s.onlyC : Math.max(maxC, Math.min(s.onlyC, maxC + 12)); maxR = maxR < 0 ? Math.min(s.onlyR, ROWS) : Math.max(maxR, Math.min(s.onlyR, maxR + 40)); }
    if (maxR < 0 && !things.length) { el.innerHTML = `<p class="hint">${tt('这张表是空的。', 'This sheet is empty.')}</p>`; return; }
    const laid = things.filter(t => t.from), far = Math.min(1500, laid.reduce((n, t) => Math.max(n, t.to ? t.to[2] : t.from[2] + 14), -1));
    maxC = Math.min(COLS - 1, laid.reduce((n, t) => Math.max(n, Math.min(t.to ? t.to[0] : t.from[0] + 7, 60)), maxC)); maxR = Math.max(maxR, far, 0);
    const pane = kid(x, 'sheetViews', 'sheetView', 'pane'), froze = /frozen/.test(at(pane, 'state') || ''), still = froze ? num(at(pane, 'ySplit')) : 0, stay = froze ? num(at(pane, 'xSplit')) : 0, lines = at(kid(x, 'sheetViews', 'sheetView'), 'showGridLines') !== '0', cols = Array.from({ length: maxC + 1 }, (_, i) => i).filter(i => wide.get(i) !== 0);
    // (what is merged stands where the first of its rows and of its columns in sight cross, spans those in sight, and says what
    // its first cell says, whether that one is in sight or not)
    const spans = new Map(), under = new Set(), off = j => { const row = s.rows.get(j); return !!row && row.off; };
    for (const [a, b] of merged) {
      const across = cols.filter(i => i >= a[0] && i <= b[0]), down = [];
      for (let j = a[1]; j <= Math.min(b[1], maxR); j++) if (!off(j)) down.push(j);
      if (!across.length || !down.length || under.size + across.length * down.length > 400000) continue;
      spans.set(`${across[0]},${down[0]}`, [across.length, down.length, a]);
      for (const j of down) for (const i of across) if (i !== across[0] || j !== down[0]) under.add(`${i},${j}`);
    }
    // (the formulas of the rows down to TO are worked out before those are drawn; before the first, also those a rule goes by that
    // colours a cell by how it stands among all of an area)
    let next = 0;
    const cells = l => l.map(([k, r]) => [s, k, r]), ready = async to => { const from = next; while (next < s.todo.length && s.todo[next][1] < to) next++; await settle(bk, cells(s.todo.slice(from, next))); };
    const among = kids(x, 'conditionalFormatting').filter(f => kids(f, 'cfRule').some(r => kid(r, 'colorScale') || kid(r, 'dataBar'))).flatMap(f => (at(f, 'sqref') || '').split(/\s+/)).map(a => a.split(':').map(cellAt)).filter(([p]) => p);
    s.todo.sort((a, b) => a[1] - b[1]);
    await ready(Math.max(ROWS, far + 1));
    if (among.length) await settle(bk, cells(s.todo.filter(([k, r]) => among.some(([p, q]) => q && k >= p[0] && k <= q[0] && r >= p[1] && r <= Math.min(q[1], p[1] + 20000)))));
    const value = (i, j) => { try { return valueOf(bk, s, i, j); } catch (e) { return undefined; } }, dress = await dressed(bk.zip, rels, bk.theme), rules = ruled(x, bk.looks.dxfs, bk.theme, value);
    const least = new Map(), px = i => Math.max(24, least.get(i) || 0, Math.min(700, Math.round((wide.get(i) ?? base) * 7 + 5)));
    // (a figure that does not fit is not cut, and not made ##### as Excel does: its column is made as wide as it needs)
    for (let j = 0; j <= Math.min(maxR, ROWS - 1); j++) { const row = s.rows.get(j); if (row) for (const i of row.cells.keys()) if (i <= maxC) { const c = seen(bk, s, i, j); if (c.wide && !spans.has(`${i},${j}`)) least.set(i, Math.max(least.get(i) || 0, Math.min(240, Math.round(c.wide)))); } }
    const left = c => { let n = 46; for (let i = 0; i < Math.min(c, 16384); i++) if (wide.get(i) !== 0) n += px(i); return n; }, stays = new Map(cols.filter(i => i < Math.min(stay, 12)).map(i => [i, `position:sticky;left:${left(i)}px;`]));
    await insight();
    el.innerHTML = `${s.endC >= COLS ? `<p class="hint">${tt(`这张表有 ${(s.endC + 1).toLocaleString()} 列，这里显示前 ${COLS} 列。`, `This sheet has ${(s.endC + 1).toLocaleString()} columns; its first ${COLS} are shown.`)}</p>` : ''}<div class="sho-in${lines ? '' : ' bare'}"><table style="width:${left(maxC + 1)}px"><colgroup><col style="width:46px">${cols.map(i => `<col style="width:${px(i)}px">`).join('')}</colgroup><thead><tr><th></th>${cols.map(i => `<th${stays.has(i) ? ` style="${stays.get(i)}z-index:4"` : ''}>${colName(i)}</th>`).join('')}</tr></thead><tbody></tbody></table></div>`;
    const body = el.querySelector('tbody');
    let shown = 0;
    const cell = (i, j, row, k) => {
      if (under.has(`${i},${j}`)) return '';
      const span = spans.get(`${i},${j}`), [ci, cj] = span ? span[2] : [i, j], from = span ? s.rows.get(cj) : row, c = from && from.cells.has(ci) ? seen(bk, s, ci, cj) : null, u = links.get(colName(ci) + (cj + 1)), next = cols[k + 1];
      let look = dress.map(f => f(ci, cj)).join('') + (c ? c.css + (c.say.includes('\n') && !/white-space/.test(c.css) ? 'white-space:pre;' : '') : '');
      for (const [inside, by] of rules) if (inside(ci, cj)) look += by(c && c.v instanceof Error ? undefined : c && c.v);
      if (stays.has(i) && !span) look += `${stays.get(i)}z-index:1;${/background/.test(look) ? '' : 'background:#fff;'}`;
      // (words run on over the empty cells to their right)
      const on = c && !span && c.say && !/text-align:(?!left)|white-space:pre-wrap/.test(c.css) && (next === undefined || !(row.cells.has(next) && seen(bk, s, next, j).say) && !under.has(`${next},${j}`));
      const note = c ? [c.note, c.say.length > 24 ? c.say.slice(0, 1000) : ''].filter(Boolean).join('\n') : '';
      return `<td${on ? ' class="o"' : ''}${span ? `${span[0] > 1 ? ` colspan="${span[0]}"` : ''}${span[1] > 1 ? ` rowspan="${span[1]}"` : ''}` : ''}${look ? ` style="${esc(look)}"` : ''}${note ? ` title="${esc(note)}"` : ''}>${c ? (u ? `<a href="${esc(u)}" target="_blank" rel="noopener noreferrer">${esc(c.say)}</a>` : esc(c.say)) : ''}</td>`;
    };
    // (MOST more rows, some twelve thousand cells at a time: between them the page goes on)
    const more = async most => {
      const end = Math.min(maxR + 1, shown + most), piece = Math.max(40, Math.floor(12000 / (cols.length + 1)));
      let b = el.querySelector('.sho-more');
      if (b) b.disabled = true;
      await ready(end);
      while (shown < end) {
        let h = '';
        for (const to = Math.min(end, shown + piece); shown < to; shown++) {
          if (off(shown)) continue;
          const row = s.rows.get(shown);
          h += `<tr data-r="${shown}"${row && row.high ? ` style="height:${Math.min(600, row.high).toFixed(0)}px"` : ''}><th>${shown + 1}</th>${cols.map((i, k) => cell(i, shown, row, k)).join('')}</tr>`;
        }
        body.insertAdjacentHTML('beforeend', h);
        if (shown < end) await breath();
      }
      if (b) b.remove();
      if (shown <= maxR) { b = document.createElement('button'); b.type = 'button'; b.className = 'sho-more'; b.textContent = tt(`再显示 ${Math.min(2000, maxR + 1 - shown).toLocaleString()} 行（共 ${(maxR + 1).toLocaleString()} 行）`, `${Math.min(2000, maxR + 1 - shown).toLocaleString()} more rows (of ${(maxR + 1).toLocaleString()})`); b.onclick = () => more(2000); el.appendChild(b); } else if (s.cut) { b = document.createElement('p'); b.className = 'hint'; b.textContent = tt(`这张表很大，只读了前 ${(maxR + 1).toLocaleString()} 行。`, `A very large sheet: its first ${(maxR + 1).toLocaleString()} rows were read.`); el.appendChild(b); }
    };
    await more(Math.max(ROWS, far + 1));
    await insight();
    // (the first rows stay in sight where the file says so: each as far down as those above it are high)
    if (still) { let top = el.querySelector('thead').offsetHeight; for (const tr of body.rows) { if (+tr.dataset.r >= still) break; tr.classList.add('still'); for (const c of tr.cells) c.style.top = `${top}px`; top += tr.offsetHeight; } }
    // (what lies on the sheet: from the corner of a cell, up to another's or as large as it says)
    const room = el.querySelector('.sho-in'), top = r => { const l = body.rows, tr = l[r] && +l[r].dataset.r === r ? l[r] : [...l].find(t => +t.dataset.r >= r), last = l[l.length - 1]; return tr ? tr.offsetTop : last ? last.offsetTop + last.offsetHeight + 21 * (r - +last.dataset.r - 1) : 22; };
    let w = 0, h = 0;
    for (const t of things) {
      const a = t.from ? [left(t.from[0]) + t.from[1] / PX, top(t.from[2]) + t.from[3] / PX] : [46 + t.pos[0], 22 + t.pos[1]], b = t.to && [left(t.to[0]) + t.to[1] / PX, top(t.to[2]) + t.to[3] / PX], size = b ? [b[0] - a[0], b[1] - a[1]] : t.ext || [480, 288], box = document.createElement('div');
      size[0] = Math.max(4, size[0]); size[1] = Math.max(1, size[1]);
      box.className = 'sho-on';
      Object.assign(box.style, { left: `${a[0].toFixed(1)}px`, top: `${a[1].toFixed(1)}px`, width: `${size[0].toFixed(1)}px`, height: `${size[1].toFixed(1)}px` });
      room.appendChild(box);
      w = Math.max(w, a[0] + size[0] + 20); h = Math.max(h, a[1] + size[1] + 20);
      try {
        const late = [], ctx = { zip: bk.zip, theme: bk.theme, map: { bg1: 'lt1', tx1: 'dk1', bg2: 'lt2', tx2: 'dk2' }, rels: t.rels, size: 1100, first: null, on: { x: 0, y: 0, w: size[0], h: size[1], turn: 0 } };
        box.innerHTML = await tree([t.el], ctx, late, q => { q.x = 0; q.y = 0; q.w = size[0]; q.h = size[1]; });
        for (const c of box.querySelectorAll('[data-ch]')) { await insight(); await chart(c, bk.zip, late[+c.dataset.ch].to, bk.theme, Math.max(110, size[1]), bk.list); }
      } catch (e) { box.innerHTML = `<p class="hint">${esc(e.message)}</p>`; }
    }
    if (w > room.offsetWidth) room.style.minWidth = `${Math.round(w)}px`;
    if (h > room.offsetHeight) room.style.minHeight = `${Math.round(h)}px`;
  }
  // (pictures, charts and shapes that lie on a sheet)
  async function drawings(zip, rels, id) {
    const name = id && (rels.get(id) || {}).to, x = name && await zip.xml(name), out = [];
    if (!x) return out;
    const own = await zip.rels(name), corner = el => (el ? ['col', 'colOff', 'row', 'rowOff'].map(k => num((kid(el, k) || {}).textContent)) : null);
    for (const a of flat(x)) {
      const thing = flat(a).find(c => /^(pic|graphicFrame|sp|cxnSp|grpSp)$/.test(c.localName)), from = corner(kid(a, 'from')), ext = kid(a, 'ext'), pos = kid(a, 'pos');
      if (!thing || !(from || pos)) continue;
      const c = thing.localName === 'graphicFrame' && deep(thing, 'chart')[0];
      out.push({ el: thing, from, pos: pos && [num(at(pos, 'x')) / PX, num(at(pos, 'y')) / PX], to: corner(kid(a, 'to')), ext: ext && [num(at(ext, 'cx')) / PX, num(at(ext, 'cy')) / PX], chart: c ? (own.get(rid(c)) || {}).to : '', rels: own });
    }
    return out.slice(0, 80);
  }

  // ---------- PowerPoint ----------
  const SHAPES = {  // (corners, in hundredths of the shape's width and height)
    triangle: '50 0 100 100 0 100', rtTriangle: '0 0 100 100 0 100', diamond: '50 0 100 50 50 100 0 50', flowChartDecision: '50 0 100 50 50 100 0 50', parallelogram: '25 0 100 0 75 100 0 100', flowChartInputOutput: '20 0 100 0 80 100 0 100', trapezoid: '25 0 75 0 100 100 0 100', flowChartManualOperation: '0 0 100 0 80 100 20 100', hexagon: '25 0 75 0 100 50 75 100 25 100 0 50', flowChartPreparation: '20 0 80 0 100 50 80 100 20 100 0 50', octagon: '29 0 71 0 100 29 100 71 71 100 29 100 0 71 0 29', pentagon: '50 0 100 38 81 100 19 100 0 38',
    homePlate: '0 0 80 0 100 50 80 100 0 100', chevron: '0 0 75 0 100 50 75 100 0 100 25 50', rightArrow: '0 25 60 25 60 0 100 50 60 100 60 75 0 75', leftArrow: '100 25 40 25 40 0 0 50 40 100 40 75 100 75', upArrow: '25 100 25 40 0 40 50 0 100 40 75 40 75 100', downArrow: '25 0 25 60 0 60 50 100 100 60 75 60 75 0', leftRightArrow: '0 50 25 0 25 25 75 25 75 0 100 50 75 100 75 75 25 75 25 100', upDownArrow: '50 0 100 25 75 25 75 75 100 75 50 100 0 75 25 75 25 25 0 25', plus: '33 0 67 0 67 33 100 33 100 67 67 67 67 100 33 100 33 67 0 67 0 33 33 33', mathPlus: '40 10 60 10 60 40 90 40 90 60 60 60 60 90 40 90 40 60 10 60 10 40 40 40',
    star4: '50 0 61 39 100 50 61 61 50 100 39 61 0 50 39 39', star5: '50 0 62 36 100 38 70 60 81 97 50 75 19 97 30 60 0 38 38 36', wedgeRectCallout: '0 0 100 0 100 80 50 80 30 100 28 80 0 80',
  };
  const ROUND = new Set(['ellipse', 'flowChartConnector', 'flowChartOr', 'donut', 'cloud', 'cloudCallout', 'wedgeEllipseCallout']);
  function outline(sp, w, h) {
    const g = kid(sp, 'prstGeom'), own = kid(sp, 'custGeom', 'pathLst'), name = at(g, 'prst') || 'rect', R = v => +v.toFixed(2);
    if (own) {
      let d = '';
      for (const p of kids(own, 'path')) {
        const kx = num(at(p, 'w')) ? w / num(at(p, 'w')) : 1 / PX, ky = num(at(p, 'h')) ? h / num(at(p, 'h')) : 1 / PX;
        let x = 0, y = 0;
        for (const c of p.children) {
          const pts = kids(c, 'pt').map(q => [num(at(q, 'x')) * kx, num(at(q, 'y')) * ky]), last = pts[pts.length - 1];
          if (c.localName === 'arcTo') {
            const rx = num(at(c, 'wR')) * kx, ry = num(at(c, 'hR')) * ky, a = num(at(c, 'stAng')) / 60000 * Math.PI / 180, s = num(at(c, 'swAng')) / 60000 * Math.PI / 180, half = a + s / 2, put = b => [x - rx * Math.cos(a) + rx * Math.cos(b), y - ry * Math.sin(a) + ry * Math.sin(b)], m = put(half), e = put(a + s);
            for (const q of [m, e]) d += `A${R(rx)} ${R(ry)} 0 0 ${s < 0 ? 0 : 1} ${R(q[0])} ${R(q[1])}`;
            [x, y] = e;
          } else if (c.localName === 'close') d += 'Z';
          else if (last) { d += { moveTo: 'M', lnTo: 'L', cubicBezTo: 'C', quadBezTo: 'Q' }[c.localName] + pts.map(q => `${R(q[0])} ${R(q[1])}`).join(' '); [x, y] = last; }
        }
      }
      return d;
    }
    const adj = (n, or) => { const f = kids(kid(g, 'avLst'), 'gd')[n], m = f && /val (-?\d+)/.exec(at(f, 'fmla') || ''); return (m ? +m[1] : or) / 100000; };
    if (/^round|^flowChartAlternateProcess|^wedgeRoundRect|Rect$/.test(name) && name !== 'rect' && name !== 'wedgeRectCallout') {
      const r = Math.min(w, h) * Math.max(0, Math.min(.5, adj(0, 16667))), one = (on, a, b) => (on ? `A${R(r)} ${R(r)} 0 0 1 ${R(a)} ${R(b)}` : `L${R(a)} ${R(b)}`), only = { round1Rect: [0, 1, 0, 0], round2SameRect: [1, 1, 0, 0], round2DiagRect: [1, 0, 1, 0] }[name] || [1, 1, 1, 1], q = i => (only[i] ? r : 0);
      return `M${R(q(0))} 0L${R(w - q(1))} 0${one(only[1], w, q(1))}L${R(w)} ${R(h - q(2))}${one(only[2], w - q(2), h)}L${R(q(3))} ${R(h)}${one(only[3], 0, h - q(3))}L0 ${R(q(0))}${one(only[0], q(0), 0)}Z`;
    }
    if (ROUND.has(name)) return `M0 ${R(h / 2)}A${R(w / 2)} ${R(h / 2)} 0 1 1 ${R(w)} ${R(h / 2)}A${R(w / 2)} ${R(h / 2)} 0 1 1 0 ${R(h / 2)}Z${name === 'donut' ? `M${R(w * .25)} ${R(h / 2)}A${R(w / 4)} ${R(h / 4)} 0 1 0 ${R(w * .75)} ${R(h / 2)}A${R(w / 4)} ${R(h / 4)} 0 1 0 ${R(w * .25)} ${R(h / 2)}Z` : ''}`;
    if (name === 'flowChartTerminator') { const r = Math.min(w, h) / 2; return `M${R(r)} 0L${R(w - r)} 0A${R(r)} ${R(r)} 0 0 1 ${R(w - r)} ${R(h)}L${R(r)} ${R(h)}A${R(r)} ${R(r)} 0 0 1 ${R(r)} 0Z`; }
    if (name === 'can' || name === 'flowChartMagneticDisk') { const e = Math.min(h * .25, w * .16); return `M0 ${R(e)}A${R(w / 2)} ${R(e)} 0 0 1 ${R(w)} ${R(e)}L${R(w)} ${R(h - e)}A${R(w / 2)} ${R(e)} 0 0 1 0 ${R(h - e)}ZM0 ${R(e)}A${R(w / 2)} ${R(e)} 0 0 0 ${R(w)} ${R(e)}`; }
    if (/^line$|Connector1$/.test(name)) return `M0 0L${R(w)} ${R(h)}`;
    if (/^bentConnector/.test(name)) { const m = w * (name.endsWith('2') ? 1 : adj(0, 50000)); return `M0 0L${R(m)} 0L${R(m)} ${R(h)}L${R(w)} ${R(h)}`; }
    if (/^curvedConnector/.test(name)) return `M0 0C${R(w / 2)} 0 ${R(w / 2)} ${R(h)} ${R(w)} ${R(h)}`;
    const p = SHAPES[name];
    if (p) { const n = p.split(' ').map(Number); let d = ''; for (let i = 0; i < n.length; i += 2) d += `${i ? 'L' : 'M'}${R(n[i] / 100 * w)} ${R(n[i + 1] / 100 * h)}`; return d + 'Z'; }
    return `M0 0L${R(w)} 0L${R(w)} ${R(h)}L0 ${R(h)}Z`;
  }
  // (what a shape is filled with, as a background: null, it does not say; 'none', with nothing)
  async function fill(el, ctx) {
    for (const f of el ? el.children : []) {
      if (f.localName === 'noFill') return 'none';
      if (f.localName === 'solidFill') { const c = colour(f, ctx); return c ? css(c) : null; }
      if (f.localName === 'pattFill') { const c = colour(kid(f, 'bgClr'), ctx) || colour(kid(f, 'fgClr'), ctx); return c ? css(c) : null; }
      if (f.localName === 'gradFill') {
        const stops = kids(kid(f, 'gsLst'), 'gs').map(g => [num(at(g, 'pos')) / 1000, colour(g, ctx)]).filter(g => g[1]).sort((a, b) => a[0] - b[0]).map(([p, c]) => `${css(c)} ${p.toFixed(1)}%`);
        return stops.length ? (kid(f, 'path') ? `radial-gradient(circle,${stops.join(',')})` : `linear-gradient(${(num(at(kid(f, 'lin'), 'ang')) / 60000 + 90).toFixed(0)}deg,${stops.join(',')})`) : null;
      }
      if (f.localName === 'blipFill') { const to = (ctx.rels.get(rid(kid(f, 'blip'), 'embed')) || {}).to, src = to && await picture(ctx.zip, to); const thin = 1 - num(at(kid(f, 'blip', 'alphaModFix'), 'amt'), 100000) / 100000; return src ? `${thin > 0 ? `linear-gradient(rgba(255,255,255,${thin.toFixed(2)}) 0 0),` : ''}url("${src}") center/100% 100% no-repeat` : null; }
      if (f.localName === 'grpFill') return ctx.group || null;
    }
    return null;
  }
  // (a line of a shape's edge: {w, ink, dash, from, to}; null, it does not say)
  function edge(ln, ctx) {
    if (!ln || kid(ln, 'noFill')) return ln ? { w: 0 } : null;
    const c = colour(kid(ln, 'solidFill'), ctx) || colour(kid(ln, 'gradFill', 'gsLst', 'gs'), ctx), w = at(ln, 'w') === null ? null : num(at(ln, 'w')) / PX, dash = val(ln, 'prstDash'), end = n => { const t = at(kid(ln, n), 'type'); return t && t !== 'none'; };
    return { w, ink: c && css(c), dash: dash && dash !== 'solid' ? (/dot/i.test(dash) && !/dash/i.test(dash) ? [1, 2] : [4, 3]) : null, from: end('headEnd'), to: end('tailEnd') };
  }
  const box = x => { const o = kid(x, 'off'), e = kid(x, 'ext'); return o && e ? { x: num(at(o, 'x')) / PX, y: num(at(o, 'y')) / PX, w: num(at(e, 'cx')) / PX, h: num(at(e, 'cy')) / PX, turn: num(at(x, 'rot')) / 60000, fh: yes(at(x, 'flipH')), fv: yes(at(x, 'flipV')) } : null; };
  const spot = b => `left:${b.x.toFixed(2)}px;top:${b.y.toFixed(2)}px;width:${b.w.toFixed(2)}px;height:${b.h.toFixed(2)}px;${b.turn ? `transform:rotate(${b.turn}deg);` : ''}`;
  const phOf = sp => kid(sp, 'nvSpPr', 'nvPr', 'ph') || kid(sp, 'nvPicPr', 'nvPr', 'ph') || kid(sp, 'nvGraphicFramePr', 'nvPr', 'ph');
  const typeOf = ph => { const t = at(ph, 'type') || 'body'; return t === 'ctrTitle' ? 'title' : ['subTitle', 'obj', 'tbl', 'chart', 'dgm', 'media', 'clipArt', 'pic'].includes(t) ? 'body' : t; };
  // (the shape of the layout, and of the master, that a slide's own takes its place and its looks from)
  function above(ph, tree, byIdx) {
    const all = deep(tree, 'sp').map(s => [s, phOf(s)]).filter(([, p]) => p), i = at(ph, 'idx');
    return ((byIdx && i !== null && all.find(([, p]) => at(p, 'idx') === i)) || all.find(([, p]) => typeOf(p) === typeOf(ph)) || [null])[0];
  }
  const ROMAN = n => ['m', 1000, 'cm', 900, 'd', 500, 'cd', 400, 'c', 100, 'xc', 90, 'l', 50, 'xl', 40, 'x', 10, 'ix', 9, 'v', 5, 'iv', 4, 'i', 1].reduce(([s, k], x, i, a) => (i % 2 ? [s, k] : [s + x.repeat(Math.floor(k / a[i + 1])), k % a[i + 1]]), ['', n])[0];
  const counted = (n, how) => { const s = /^alpha/.test(how) ? colName(n - 1).toLowerCase() : /^roman/.test(how) ? ROMAN(n) : /^ea1/.test(how) && n < 11 ? '一二三四五六七八九十'[n - 1] : /^circle/.test(how) && n < 21 ? String.fromCharCode(0x245f + n) : String(n), u = /Uc/.test(how) ? s.toUpperCase() : s; return /^circle/.test(how) ? u : /ParenBoth$/.test(how) ? `(${u})` : /ParenR$/.test(how) ? `${u})` : /Plain$/.test(how) ? u : /^ea1/.test(how) ? `${u}、` : `${u}.`; };
  // (the words of a shape. CHAIN: the lists of styles of its own and of the shapes it takes after, the nearest first;
  // O.base: those every shape has, which a colour the shape's style gives, O.ink, comes before)
  function words(tx, chain, ctx, o) {
    const fit = kid(tx, 'bodyPr', 'normAutofit') || kid(o.body, 'normAutofit'), k = num(at(fit, 'fontScale'), 100000) / 100000, less = num(at(fit, 'lnSpcReduction')) / 100000, count = {};
    return kids(tx, 'p').map(p => {
      const pPr = kid(p, 'pPr'), lvl = num(at(pPr, 'lvl')), of = c => kid(c, `lvl${lvl + 1}pPr`) || kid(c, 'defPPr'), near = [pPr, ...chain.map(of)].filter(Boolean), from = [...near, ...o.base.map(of).filter(Boolean)], a = n => { for (const f of from) if (at(f, n) !== null) return at(f, n); return null; }, c = (...n) => { for (const f of from) for (const x of n) { const e = kid(f, x); if (e) return e; } return null; };
      const defs = from.map(f => kid(f, 'defRPr')).filter(Boolean), px = v => num(v) / 100 * 4 / 3 * k;
      const look = rPr => {
        const all = [rPr, ...defs].filter(Boolean), own = [rPr, ...near.map(f => kid(f, 'defRPr'))].map(r => kid(r, 'solidFill')).find(Boolean), get = n => { for (const r of all) if (at(r, n) !== null) return at(r, n); return null; }, el = n => { for (const r of all) { const e = kid(r, n); if (e) return e; } return null; };
        const link = kid(rPr, 'hlinkClick'), ink = (link && !kid(rPr, 'solidFill') ? ctx.theme.hlink : null) || colour(own, ctx) || o.ink || colour(el('solidFill'), ctx), sz = px(get('sz') || ctx.size || 1800), up = num(get('baseline')), font = fontOf(at(el('latin'), 'typeface') || '+mn-lt', ctx.theme), u = get('u'), st = get('strike'), sp = num(get('spc'));
        return { sz, css: `font-size:${(up ? sz * .66 : sz).toFixed(1)}px;${ink ? `color:${css(ink)};` : ''}${yes(get('b')) ? 'font-weight:700;' : ''}${yes(get('i')) ? 'font-style:italic;' : ''}${(u && u !== 'none') || (st && st !== 'noStrike') || link ? `text-decoration:${(u && u !== 'none') || link ? 'underline ' : ''}${st && st !== 'noStrike' ? 'line-through' : ''};` : ''}${up ? `vertical-align:${up > 0 ? 'super' : 'sub'};` : ''}${sp ? `letter-spacing:${(sp / 100 * 4 / 3).toFixed(2)}px;` : ''}${get('cap') === 'all' ? 'text-transform:uppercase;' : ''}${font ? font + ';' : ''}` };
      };
      let h = '', first = null;
      for (const r of flat(p)) {
        if (r.localName === 'br') { h += '<br>'; continue; }
        if (r.localName !== 'r' && r.localName !== 'fld') { if (r.localName === 'm' || r.localName === 'oMath') h += esc(r.textContent); continue; }
        const l = look(kid(r, 'rPr')), t = signs((kid(r, 't') || {}).textContent || ''), to = (ctx.rels.get(rid(kid(r, 'rPr', 'hlinkClick'))) || {}).to, s = `style="${esc(l.css)}"`;
        first = first || l;
        h += /^(https?:\/\/|mailto:)/i.test(to || '') ? `<a href="${esc(to)}" target="_blank" rel="noopener noreferrer" ${s}>${esc(t)}</a>` : `<span ${s}>${esc(t)}</span>`;
      }
      first = first || look(kid(p, 'endParaRPr'));
      const left = num(a('marL')) / PX, ind = num(a('indent')) / PX, bu = c('buNone', 'buChar', 'buAutoNum', 'buBlip'), space = n => { const e = c(n), pts = kid(e, 'spcPts'), pct = kid(e, 'spcPct'); return pts ? num(at(pts, 'val')) / 100 * 4 / 3 * k : pct ? num(at(pct, 'val')) / 100000 * first.sz : 0; }, ln = c('lnSpc'), pts = kid(ln, 'spcPts'), high = pts ? `${(num(at(pts, 'val')) / 100 * 4 / 3 * k).toFixed(1)}px` : ((num(at(kid(ln, 'spcPct'), 'val'), 100000) / 100000 - less) * 1.2).toFixed(3);
      let mark = '';
      for (const l of Object.keys(count)) if (+l > lvl) delete count[l];
      if (h && bu && bu.localName !== 'buNone') {
        const how = at(bu, 'type') || '', ch = at(bu, 'char') || '•', s = bu.localName === 'buChar' ? signs(ch.length === 1 && ch < 'Ā' && /wingdings|symbol/i.test(at(c('buFont'), 'typeface') || '') ? String.fromCharCode(0xf000 + ch.charCodeAt(0)) : ch).replace(/[\ue000-\uf8ff]/g, '•') : bu.localName === 'buAutoNum' ? counted((count[lvl] = (count[lvl] || num(at(bu, 'startAt'), 1) - 1) + 1), how) : '•', ink = colour(c('buClr'), ctx), big = num(at(c('buSzPct'), 'val'), 100000) / 100000;
        mark = `<i style="${esc(first.css)}${ink ? `color:${css(ink)};` : ''}font-style:normal;font-size:${(first.sz * big).toFixed(1)}px;${ind < 0 ? `display:inline-block;min-width:${(-ind).toFixed(1)}px;text-indent:0;` : 'margin-right:.4em;'}">${esc(s)}</i>`;
      } else if (h) delete count[lvl];
      return `<p style="margin:${space('spcBef').toFixed(1)}px 0 ${space('spcAft').toFixed(1)}px;text-align:${{ ctr: 'center', r: 'right', just: 'justify', dist: 'justify' }[a('algn')] || 'left'};padding-left:${left.toFixed(1)}px;text-indent:${mark || ind > 0 ? ind.toFixed(1) : 0}px;line-height:${high};font-size:${first.sz.toFixed(1)}px">${mark}${h || '&#8203;'}</p>`;
    }).join('');
  }
  let marks = 0;
  async function shape(sp, ctx, o = {}) {
    const ph = phOf(sp), lay = ph && ctx.layout ? above(ph, ctx.layout, true) : null, mas = ph && ctx.master ? above(lay ? phOf(lay) : ph, ctx.master, false) : null, spPr = kid(sp, 'spPr'), look = kid(sp, 'style');
    const b = box(kid(spPr, 'xfrm')) || box(kid(lay, 'spPr', 'xfrm')) || box(kid(mas, 'spPr', 'xfrm')) || (ctx.on && { ...ctx.on });
    if (!b) return '';
    if (o.map) o.map(b);
    const ref = n => { const r = kid(look, n), i = num(at(r, 'idx')); return i ? [i, colour(r, ctx)] : null; }, near = [spPr, kid(lay, 'spPr'), kid(mas, 'spPr')].filter(Boolean);
    let bg = null, ln = null;
    for (const s of near) { if (bg === null) bg = await fill(s, ctx); if (!ln) ln = edge(kid(s, 'ln'), ctx); }
    const fr = ref('fillRef'), lr = ref('lnRef');
    if (bg === null && fr && fr[1]) bg = css(fr[1]);
    ln = { w: null, ink: null, ...ln };
    if (ln.w !== 0 && !ln.ink && lr && lr[1]) ln.ink = css(lr[1]);
    const w = ln.ink ? (ln.w === null ? [1, .67, 1.33, 2][lr ? lr[0] : 0] || 1 : ln.w) : 0, geo = near.find(s => kid(s, 'prstGeom') || kid(s, 'custGeom')) || spPr, d = outline(geo, b.w, b.h), line = /Connector|^line$/.test(at(kid(geo, 'prstGeom'), 'prst') || ''), square = /^M0 0L[\d.]+ 0L[\d.]+ [\d.]+L0 [\d.]+Z$/.test(d);
    const turned = b.fh || b.fv ? `transform:scale(${b.fh ? -1 : 1},${b.fv ? -1 : 1});` : '', id = `shoA${++marks}`;
    let h = '';
    if (bg && bg !== 'none' && !line) h += `<div class="f" style="background:${esc(bg)};${square ? '' : `clip-path:path('${d}');`}${turned}"></div>`;
    if (w) h += `<svg class="f" style="${turned}" width="${b.w.toFixed(2)}" height="${b.h.toFixed(2)}">${ln.from || ln.to ? `<marker id="${id}" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="5" markerHeight="5" orient="auto-start-reverse"><path d="M0 0L10 5L0 10Z" fill="${ln.ink}"/></marker>` : ''}<path d="${d}" fill="none" stroke="${ln.ink}" stroke-width="${w.toFixed(2)}"${ln.dash ? ` stroke-dasharray="${ln.dash.map(x => (x * Math.max(1, w)).toFixed(1)).join(' ')}"` : ''}${ln.from ? ` marker-start="url(#${id})"` : ''}${ln.to ? ` marker-end="url(#${id})"` : ''}/></svg>`;
    const tx = kid(sp, 'txBody');
    if (tx && deep(tx, 'r').length + deep(tx, 'fld').length) {
      const type = ph ? typeOf(ph) : '', bodies = [kid(tx, 'bodyPr'), kid(lay, 'txBody', 'bodyPr'), kid(mas, 'txBody', 'bodyPr')].filter(Boolean), a = (n, or) => { for (const x of bodies) if (at(x, n) !== null) return at(x, n); return or; }, up = a('vert', 'horz'), own = ctx.styles && kid(ctx.styles, type === 'title' ? 'titleStyle' : type === 'body' ? 'bodyStyle' : 'otherStyle'), fo = kid(look, 'fontRef');
      const chain = [kid(tx, 'lstStyle'), kid(lay, 'txBody', 'lstStyle'), kid(mas, 'txBody', 'lstStyle')].filter(Boolean), pad = ['tIns', 'rIns', 'bIns', 'lIns'].map((n, i) => (num(a(n, i % 2 ? 91440 : 45720)) / PX).toFixed(1) + 'px').join(' '), txb = kid(sp, 'txXfrm') && box(kid(sp, 'txXfrm'));
      if (txb) { txb.x -= b.x; txb.y -= b.y; }  // (its turn is said beside the shape's own)
      h += `<div class="t${a('wrap', 'square') === 'none' ? ' one' : ''}" style="${txb ? spot(txb) : 'inset:0;'}padding:${pad};justify-content:${{ ctr: 'center', b: 'flex-end' }[a('anchor', 't')] || 'flex-start'};${/^vert270/.test(up) ? 'writing-mode:vertical-rl;transform:rotate(180deg);' : /^(vert|eaVert|wordArtVert)/.test(up) ? 'writing-mode:vertical-rl;' : ''}${at(kid(tx, 'bodyPr'), 'anchorCtr') === '1' ? 'align-items:center;' : ''}">${words(tx, chain, ctx, { ink: fo && colour(fo, ctx), body: bodies.find(x => kid(x, 'normAutofit')), base: [own, ctx.first].filter(Boolean) })}</div>`;
    }
    return h ? `<div class="a" style="${spot(b)}">${h}</div>` : '';
  }
  async function pictured(p, ctx, map) {
    const ph = phOf(p), lay = ph && ctx.layout ? above(ph, ctx.layout, true) : null, b = box(kid(p, 'spPr', 'xfrm')) || box(kid(lay, 'spPr', 'xfrm')) || (ctx.on && { ...ctx.on }), f = kid(p, 'blipFill'), to = (ctx.rels.get(rid(kid(f, 'blip'), 'embed')) || {}).to;
    if (!b) return '';
    map(b);
    const src = to ? await picture(ctx.zip, to) : '', r = kid(f, 'srcRect'), [l, t, rt, bt] = ['l', 't', 'r', 'b'].map(n => num(at(r, n)) / 100000), W = b.w / Math.max(.01, 1 - l - rt), H = b.h / Math.max(.01, 1 - t - bt), thin = num(at(kid(f, 'blip', 'alphaModFix'), 'amt'), 100000) / 100000, d = outline(kid(p, 'spPr'), b.w, b.h), plain = !kid(p, 'spPr', 'custGeom') && ['rect', null].includes(at(kid(p, 'spPr', 'prstGeom'), 'prst'));
    if (!src) return `<div class="a no" style="${spot(b)}"><span>${esc(tt('这张图的格式浏览器不认识', 'A picture the browser cannot read'))}</span></div>`;
    return `<div class="a" style="${spot(b)}overflow:hidden;${plain ? '' : `clip-path:path('${d}');`}${thin < 1 ? `opacity:${thin.toFixed(2)};` : ''}"><img alt="${esc(at(kid(p, 'nvPicPr', 'cNvPr'), 'descr') || '')}" src="${src}" style="left:${(-l * W).toFixed(2)}px;top:${(-t * H).toFixed(2)}px;width:${W.toFixed(2)}px;height:${H.toFixed(2)}px;${b.fh || b.fv ? `transform:scale(${b.fh ? -1 : 1},${b.fv ? -1 : 1});` : ''}"></div>`;
  }
  // (Office's own table styles are not written into the file: the ones it gives by itself, as they look)
  const TABLES = { '5C22544A-7EE6-4342-B048-85BDC9FD1C3A': 'accent1', '21E4AEA4-8DFA-4A89-87EB-49C32662AFE0': 'accent2', 'F5AB1C69-6EDB-4FF4-983F-18BD219EF322': 'accent3', '00A15C55-8517-42AA-B614-E9B94910E393': 'accent4', '7DF18680-E054-41AD-8BC1-D1AEF772440D': 'accent5', '93296810-A885-4BE3-A3E7-6D5BEEA58F35': 'accent6', '073A0DAA-6AF3-43AB-8588-CEC1D06C72B9': 'dk1' };
  async function table(t, ctx) {
    const pr = kid(t, 'tblPr'), id = ((kid(pr, 'tableStyleId') || {}).textContent || '').replace(/[{}]/g, '').toUpperCase(), key = TABLES[id], tone = key && ctx.theme[key], head = yes(at(pr, 'firstRow')), band = yes(at(pr, 'bandRow')), light = (c, n) => css(c.slice(0, 3).map(x => Math.round(x * n + 255 * (1 - n)))), cols = kids(kid(t, 'tblGrid'), 'gridCol').map(c => num(at(c, 'w')) / PX);
    let h = '', i = 0;
    for (const tr of kids(t, 'tr')) {
      h += `<tr style="height:${(num(at(tr, 'h')) / PX).toFixed(1)}px">`;
      for (const tc of kids(tr, 'tc')) {
        if (yes(at(tc, 'hMerge')) || yes(at(tc, 'vMerge'))) continue;
        const p = kid(tc, 'tcPr'), own = await fill(p, ctx), top = head && i === 0, bg = own || (tone ? (top ? css(tone) : light(tone, band && (i - (head ? 1 : 0)) % 2 === 0 ? .4 : .2)) : ''), sides = ['L', 'R', 'T', 'B'].map((s, k) => { const e = edge(kid(p, 'ln' + s), ctx); return e ? `border-${['left', 'right', 'top', 'bottom'][k]}:${e.w && e.ink ? `${Math.max(.5, e.w).toFixed(1)}px solid ${e.ink}` : 'none'};` : ''; }).join(''), pad = ['marT', 'marR', 'marB', 'marL'].map((n, k) => (num(at(p, n), k % 2 ? 91440 : 45720) / PX).toFixed(1) + 'px').join(' ');
        h += `<td${num(at(tc, 'gridSpan')) > 1 ? ` colspan="${num(at(tc, 'gridSpan'))}"` : ''}${num(at(tc, 'rowSpan')) > 1 ? ` rowspan="${num(at(tc, 'rowSpan'))}"` : ''} style="${bg && bg !== 'none' ? `background:${esc(bg)};` : ''}${tone ? 'border:1px solid #fff;' : id === '5940675A-B579-460E-94D1-54222C63F5DA' ? 'border:1px solid #000;' : ''}${sides}padding:${pad};vertical-align:${{ ctr: 'middle', b: 'bottom' }[at(p, 'anchor')] || 'top'};${top && tone ? 'font-weight:700;' : ''}">${words(kid(tc, 'txBody'), [kid(tc, 'txBody', 'lstStyle')].filter(Boolean), ctx, { ink: top && tone ? ctx.theme.lt1 : ctx.theme.dk1, base: [ctx.first].filter(Boolean) })}</td>`;
      }
      h += '</tr>'; i++;
    }
    return `<table style="width:${cols.reduce((a, c) => a + c, 0).toFixed(1)}px"><colgroup>${cols.map(c => `<col style="width:${c.toFixed(1)}px">`).join('')}</colgroup>${h}</table>`;
  }
  // (everything in a tree of shapes, one after another; MAP: from a group's own measure to the slide's)
  async function tree(el, ctx, late, map = () => {}) {
    let h = '';
    for (const n of Array.isArray(el) ? el : flat(el)) {
      if (yes(at(kid(n, 'nvSpPr', 'cNvPr') || kid(n, 'nvPicPr', 'cNvPr') || kid(n, 'nvGrpSpPr', 'cNvPr') || kid(n, 'nvGraphicFramePr', 'cNvPr'), 'hidden'))) continue;
      if (n.localName === 'sp' || n.localName === 'cxnSp') { if (!(ctx.behind && phOf(n))) h += await shape(n, ctx, { map }); }
      else if (n.localName === 'pic') { if (!(ctx.behind && phOf(n))) h += await pictured(n, ctx, map); }
      else if (n.localName === 'grpSp') {
        const x = kid(n, 'grpSpPr', 'xfrm'), b = box(x), co = kid(x, 'chOff'), ce = kid(x, 'chExt');
        if (!b) { h += await tree(n, ctx, late, map); continue; }
        const cx = num(at(co, 'x')) / PX, cy = num(at(co, 'y')) / PX, kx = num(at(ce, 'cx')) ? b.w / (num(at(ce, 'cx')) / PX) : 1, ky = num(at(ce, 'cy')) ? b.h / (num(at(ce, 'cy')) / PX) : 1, w = b.w, hh = b.h;
        map(b);
        const mx = w ? b.w / w : 1, my = hh ? b.h / hh : 1, group = await fill(kid(n, 'grpSpPr'), ctx);
        h += `<div class="a" style="${spot(b)}${b.fh || b.fv ? `transform:rotate(${b.turn}deg) scale(${b.fh ? -1 : 1},${b.fv ? -1 : 1});` : ''}">${await tree(n, { ...ctx, on: null, ...(group ? { group } : {}) }, late, c => { c.x = (c.x - cx) * kx * mx; c.y = (c.y - cy) * ky * my; c.w *= kx * mx; c.h *= ky * my; })}</div>`;
      } else if (n.localName === 'graphicFrame') {
        const ph = phOf(n), lay = ph && ctx.layout ? above(ph, ctx.layout, true) : null, b = box(kid(n, 'xfrm')) || box(kid(lay, 'spPr', 'xfrm')) || (ctx.on && { ...ctx.on }), data = kid(n, 'graphic', 'graphicData');
        if (!b) continue;
        map(b);
        const t = kid(data, 'tbl'), c = kid(data, 'chart'), d = kid(data, 'relIds');
        if (t) h += `<div class="a tb" style="${spot(b)}">${await table(t, ctx)}</div>`;
        else if (c) { const to = (ctx.rels.get(rid(c)) || {}).to, id = late.length; if (to) { late.push({ to, wide: b.w, high: b.h }); h += `<div class="a ch" data-ch="${id}" style="${spot(b)}"></div>`; } }
        else if (d) {  // (a drawing PowerPoint made by itself from a list: the shapes it came to stand beside the list)
          const dm = (ctx.rels.get(rid(d, 'dm')) || {}).to, x = dm && await ctx.zip.xml(dm), e = deep(x, 'dataModelExt')[0], to = (ctx.rels.get(at(e, 'relId')) || [...ctx.rels.values()].find(r => r.type === 'diagramDrawing') || {}).to, dr = to && await ctx.zip.xml(to);
          if (dr) h += `<div class="a" style="${spot(b)}">${await tree(kid(dr, 'spTree'), { ...ctx, layout: null, master: null, rels: await ctx.zip.rels(to) }, late)}</div>`;
        }
      }
    }
    return h;
  }
  async function backdrop(x, ctx) {
    const bg = kid(x, 'cSld', 'bg');
    if (!bg) return null;
    const own = await fill(kid(bg, 'bgPr'), ctx), ref = colour(kid(bg, 'bgRef'), ctx);
    return own || (ref ? css(ref) : null);
  }
  async function slides(el, it) {
    const zip = await open(it), main = await zip.main(), pres = await zip.xml(main), rels = await zip.rels(main), sz = kid(pres, 'sldSz'), W = num(at(sz, 'cx'), 12192000) / PX, H = num(at(sz, 'cy'), 6858000) / PX;
    const all = kids(kid(pres, 'sldIdLst'), 'sldId').map(s => (rels.get(rid(s)) || {}).to || ''), first = kid(pres, 'defaultTextStyle'), themes = new Map();  // ('' for one the file names and does not hold)
    if (!all.length) throw new Error(tt('里面没有幻灯片', 'There are no slides in it'));
    el.innerHTML = `<div class="sho-p">${all.map((_, i) => `<section class="sho-s" data-i="${i}"><div class="sho-w" style="aspect-ratio:${W}/${H}"><div class="sho-sl" style="width:${W}px;height:${H}px"></div></div><footer>${i + 1} / ${all.length}</footer></section>`).join('')}</div>`;
    const room = el.querySelector('.sho-p'), fit = () => { const w = room.querySelector('.sho-w').clientWidth; if (w) room.style.setProperty('--k', String(w / W)); };
    fit();
    if (typeof ResizeObserver === 'function') new ResizeObserver(fit).observe(room);
    const theme = async name => { if (!themes.has(name)) themes.set(name, await themeOf(zip, name)); return themes.get(name); };
    const one = async i => {
      const s = room.children[i], slide = s.querySelector('.sho-sl');
      if (s.dataset.on) return;
      s.dataset.on = '1';
      try {
        const name = all[i], x = name && await zip.xml(name);
        if (!x) throw new Error(tt('文件里没有这一页的内容', 'the file does not hold it'));
        const own = await zip.rels(name), to = (r, t) => ([...r.values()].find(y => y.type === t) || {}).to, ln = to(own, 'slideLayout'), lx = ln && await zip.xml(ln), lr = ln ? await zip.rels(ln) : new Map(), mn = to(lr, 'slideMaster'), mx = mn && await zip.xml(mn), mr = mn ? await zip.rels(mn) : new Map(), th = await theme(to(mr, 'theme') || '');
        const mapOf = m => Object.fromEntries([...(m ? m.attributes : [])].map(a => [a.name, a.value])), base = { bg1: 'lt1', tx1: 'dk1', bg2: 'lt2', tx2: 'dk2', ...mapOf(kid(mx, 'clrMap')) }, swap = [x, lx].map(y => kid(y, 'clrMapOvr', 'overrideClrMapping')).find(Boolean), map = swap ? mapOf(swap) : base;
        const ctx = { zip, theme: th, map, styles: kid(mx, 'txStyles'), first, layout: kid(lx, 'cSld', 'spTree'), master: kid(mx, 'cSld', 'spTree') }, late = [], on = y => at(y, 'showMasterSp') !== '0';
        let h = '';
        if (mx && on(x) && on(lx)) h += await tree(ctx.master, { ...ctx, rels: mr, behind: true, layout: null, master: null }, late);
        if (lx && on(x)) h += await tree(ctx.layout, { ...ctx, rels: lr, behind: true, layout: null }, late);
        h += await tree(kid(x, 'cSld', 'spTree'), { ...ctx, rels: own }, late);
        slide.style.background = (await backdrop(x, { ...ctx, rels: own })) || (await backdrop(lx, { ...ctx, rels: lr })) || (await backdrop(mx, { ...ctx, rels: mr })) || css(th[map.bg1] || th.lt1);
        slide.innerHTML = h;
        for (const b of slide.querySelectorAll('[data-ch]')) {  // (its letters as large as those of the slide)
          const c = late[+b.dataset.ch], k = Math.min(1.7, c.wide / 260, c.high / 150), in_ = document.createElement('div');
          in_.style.cssText = `width:${(c.wide / k).toFixed(1)}px;height:${(c.high / k).toFixed(1)}px;transform:scale(${k.toFixed(3)});transform-origin:0 0`;
          b.appendChild(in_);
          try { await chart(in_, zip, c.to, th, c.high / k); } catch (e) { b.innerHTML = `<p class="hint">${esc(e.message)}</p>`; }
        }
        const nn = to(own, 'notesSlide'), nx = nn && await zip.xml(nn), said = nx ? deep(nx, 'sp').filter(y => at(phOf(y), 'type') === 'body').flatMap(y => kids(kid(y, 'txBody'), 'p').map(p => deep(p, 't').map(t => t.textContent).join(''))).join('\n').trim() : '';
        if (said) s.querySelector('footer').insertAdjacentHTML('beforeend', `<details><summary>${tt('备注', 'Notes')}</summary><p>${esc(said)}</p></details>`);
      } catch (e) { slide.innerHTML = `<div class="shv-no"><p>${esc(tt('这一页没画出来：', 'This slide could not be drawn: ') + e.message)}</p></div>`; }
    };
    const see = typeof IntersectionObserver === 'function' ? new IntersectionObserver(xs => { for (const x of xs) if (x.isIntersecting) { see.unobserve(x.target); one(+x.target.dataset.i); } }, { rootMargin: '1200px 0px' }) : null;
    await one(0);
    for (let i = 1; i < all.length; i++) if (see) see.observe(room.children[i]); else await one(i);
  }

  // ---------- Word ----------
  async function word(el, it) {
    const bytes = await it.bytes(256 << 20), zip = await open(it);
    if (!zip.of('word/document.xml') && !(await zip.main())) throw new Error(tt('里面没有文档', 'There is no document in it'));
    // (docx-preview asks its archive of a library by this name: it gets ours)
    if (!window.JSZip) window.JSZip = { loadAsync: async b => { const z = new Zip(b instanceof Uint8Array ? b : new Uint8Array(await new Blob([b]).arrayBuffer())); return { files: Object.fromEntries([...z.files.keys()].map(n => [n, { name: n, async: how => z.bytes(n).then(x => (how === 'string' ? shText(x) : how === 'blob' ? new Blob([x]) : how === 'base64' ? new Promise(ok => { const r = new FileReader(); r.onload = () => ok(String(r.result).split(',')[1] || ''); r.readAsDataURL(new Blob([x])); }) : x)) }])) }; } };
    const lib = shLib('vendor/docx-preview.min.js');
    if (lib) await lib;
    const f = document.createElement('iframe'), up = new Promise(ok => { f.onload = ok; });
    f.className = 'sh-f'; f.style.height = '100%'; f.title = it.name;
    f.setAttribute('sandbox', 'allow-same-origin allow-popups allow-popups-to-escape-sandbox'); f.setAttribute('referrerpolicy', 'no-referrer');
    f.srcdoc = `<!doctype html><meta charset="utf-8"><meta http-equiv="Content-Security-Policy" content="default-src 'none'; img-src data: blob:; font-src data: blob:; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'"><style>html{height:100%;overflow:auto}body{margin:0}.docx-wrapper{background:none!important;padding:20px 12px 40px!important}.docx-wrapper>section.docx{width:612pt;min-height:792pt;padding:72pt;box-shadow:0 0 0 1px rgba(0,0,0,.09),0 8px 24px -14px rgba(0,0,0,.35)!important;margin-bottom:18px!important}</style><body><div id="s"></div><div id="b"></div></body>`;
    el.classList.add('fill');
    el.appendChild(f);
    await up;
    const d = f.contentDocument, b = d.getElementById('b');
    try {
      await docx.renderAsync(bytes, b, d.getElementById('s'), { className: 'docx', inWrapper: true, breakPages: true, ignoreLastRenderedPageBreak: false, useBase64URL: true, renderAltChunks: false, renderChanges: false, renderComments: false, experimental: false });
    } catch (e) {  // (its words at least)
      const said = shText(await zip.bytes(zip.of('word/document.xml') ? 'word/document.xml' : await zip.main()) || new Uint8Array()), t = document.createElement('textarea'), lines = said.split(/<\/(?:\w+:)?p>/).map(p => [...p.matchAll(/<(?:\w+:)?t(?: [^>]*)?>([^<]*)<|<(?:\w+:)?(tab|br)\b/g)].map(m => (m[2] === 'tab' ? '\t' : m[2] ? '\n' : m[1])).join('')).join('\n').replace(/\n{3,}/g, '\n\n').trim();
      f.remove(); el.classList.remove('fill');
      if (!lines) throw new Error(tt('这份文档画不出来', 'This document cannot be drawn'));
      t.innerHTML = lines.replace(/</g, '&lt;');
      el.innerHTML = `<p class="hint">${tt('这份文档的排版画不出来，下面只有文字。', 'The layout of this document cannot be drawn: these are its words.')}</p><div class="sho-t"></div>`;
      el.lastElementChild.textContent = signs(t.value);
      return;
    }
    for (const s of d.querySelectorAll('#s style')) if (/[\uf020-\uf0ff]/.test(s.textContent)) s.textContent = signs(s.textContent).replace(/[\uf020-\uf0ff]/g, '•');
    for (const w = d.createTreeWalker(b, 4); w.nextNode();) { const n = w.currentNode, own = n.length === 1 && n.data > ' ' && n.data < 'Ā' && /wingdings|symbol/i.test(n.parentNode.style.fontFamily) ? String.fromCharCode(0xf000 + n.data.charCodeAt(0)) : n.data; if (/[\uf020-\uf0ff]/.test(own)) { n.data = signs(own); if (n.length === 1) n.parentNode.style.fontFamily = ''; } }
    for (const x of d.querySelectorAll('iframe, script, object, embed, form, base, link, meta[http-equiv="refresh"]')) x.remove();
    for (const a of d.querySelectorAll('a[href]')) { const u = a.getAttribute('href'); if (/^(https?:\/\/|mailto:)/i.test(u)) { a.target = '_blank'; a.rel = 'noopener noreferrer'; } else if (u[0] !== '#') a.removeAttribute('href'); }
    for (const i of d.querySelectorAll('img')) if (/^data:[^,]*,(AQAAA|183Gm|H4sI|AAAAAAAAAA|SUkq|TU0A)/.test(i.src.slice(0, 90))) {  // (wmf, emf, pict, tiff)
      const s = d.createElement('span');
      s.style.cssText = `display:inline-grid;place-items:center;box-sizing:border-box;width:${i.style.width || '140px'};height:${i.style.height || '60px'};padding:6px;overflow:hidden;background:#f3f3f5;color:#8a8a92;font:12px/1.4 sans-serif;text-align:center`;
      s.textContent = tt('这张图的格式浏览器不认识', 'A picture the browser cannot read');
      i.replaceWith(s);
    }
    await wordCharts(d, b, zip).catch(() => {});
    const wrap = d.querySelector('.docx-wrapper'), wide = Math.max(1, ...[...d.querySelectorAll('section.docx')].map(s => s.offsetWidth)), fit = () => { if (wrap && f.clientWidth) wrap.style.zoom = String(Math.min(1, (f.clientWidth - 26) / wide)); };
    fit();
    if (typeof ResizeObserver === 'function') new ResizeObserver(fit).observe(f);
  }

  // (a chart made in Word itself: the library leaves an empty place as large as it is, and ours goes there. The places and the
  // drawings are matched one by one, and only where there are as many of the one as of the other)
  async function wordCharts(d, b, zip) {
    const name = zip.of('word/document.xml') ? 'word/document.xml' : await zip.main(), x = await zip.xml(name), all = deep(x, 'drawing').filter(q => {
      if (deep(q, 'pic').length) return false;
      for (let p = q.parentNode; p && p.localName !== 'body'; p = p.parentNode) if (p.localName === 'Fallback' || (p.localName === 'Choice' && !/wordprocessingShape$/.test(p.lookupNamespaceURI(at(p, 'Requires')) || ''))) return false;
      return true;
    }), holes = [...b.querySelectorAll('div')].filter(q => q.style.textIndent === '0px' && q.style.display && !q.firstChild && !q.closest('header, footer'));
    if (all.length !== holes.length || !all.some(q => deep(q, 'chart').length)) return;
    const rels = await zip.rels(name), theme = await themeOf(zip, ([...rels.values()].find(r => r.type === 'theme') || {}).to), own = getComputedStyle(document.documentElement), look = d.createElement('style');
    look.textContent = `:root{--font-ui:${own.getPropertyValue('--font-ui')};--shadow-1:${own.getPropertyValue('--shadow-1')}}` + [...document.styleSheets].flatMap(s => { try { return [...s.cssRules]; } catch (e) { return []; } }).filter(r => /\.(sho-ch|sho-pie|sh-chart|shc-)|^\.sho-g, \.sho-sl$/.test(r.selectorText || '')).map(r => r.cssText).join('\n');
    d.head.appendChild(look);
    for (const [i, q] of all.entries()) {
      const c = deep(q, 'chart')[0], to = c && (rels.get(rid(c)) || {}).to, size = deep(q, 'extent')[0];
      if (!to) continue;
      const at_ = d.createElement('div'), w = num(at(size, 'cx'), 4572000) / PX, h = num(at(size, 'cy'), 2743200) / PX;
      at_.className = 'sho-g'; at_.style.cssText = `width:${w.toFixed(1)}px;height:${h.toFixed(1)}px;text-align:left`;
      holes[i].appendChild(at_);
      try { await chart(at_, zip, to, theme, h); } catch (e) { at_.textContent = e.message; }
    }
  }

  // ---------- notebooks ----------
  const said = v => (Array.isArray(v) ? v.join('') : typeof v === 'string' ? v : '');
  const SHO_OUT = 200000;  // (so many characters of what one cell printed are shown at once)
  async function notebook(el, it) {
    const w = await it.words(96 << 20);  // (what keeps it from being read is said as it is)
    if (w.cut) throw large();
    let nb = null;
    try { nb = JSON.parse(w.text); } catch (e) { /* said below */ }
    const { metadata, cells = (((nb || {}).worksheets || [])[0] || {}).cells } = nb || {}, meta = metadata || {}, lang = String((meta.language_info || {}).name || (meta.kernelspec || {}).language || 'python');
    if (!Array.isArray(cells)) throw new Error(tt('它不是一个完整的笔记本', 'It is not a whole notebook'));
    const room = document.createElement('div');
    room.className = 'sho-n';
    // (a table of pandas asks for lines of its own; they are taken off, its figures stand at the right)
    const plain = '<style>table:is(.dataframe, [border]) { width: auto; border: 0; border-collapse: collapse; font-size: 13px; } :is(.dataframe, [border]) tr { text-align: right !important; } :is(.dataframe, table[border]) :is(th, td) { padding: 5px 12px; border: 0; border-bottom: 1px solid var(--d-hair); text-align: right; font-variant-numeric: tabular-nums; } :is(.dataframe, table[border]) thead th { color: var(--d-muted); font-weight: 600; }</style>';
    el.appendChild(room);
    const soon = typeof IntersectionObserver === 'function' ? new IntersectionObserver(xs => { for (const x of xs) if (x.isIntersecting) { soon.unobserve(x.target); x.target.shoGo(); } }, { rootMargin: '800px 0px' }) : null;
    const later = (box, go) => { box.shoGo = () => Promise.resolve().then(go).catch(e => { box.innerHTML = `<span class="sh-bad">${esc(e.message)}</span>`; }); if (soon) soon.observe(box); else box.shoGo(); };
    const add = (at_, cls) => { const d = document.createElement('div'); d.className = cls; at_.appendChild(d); return d; };
    const words = (box, text) => { shHome(box, it); box.innerHTML = `<div class="md">${md(text)}</div>`; };  // (what they name lies beside the notebook)
    const draw = async c => {
      const src = said(c.source ?? c.input), row = add(room, c.cell_type === 'code' ? 'nc' : 'ns');
      if (c.cell_type === 'markdown' || c.cell_type === 'heading') {
        const pics = c.attachments || {}, text = src.replace(/\(attachment:([^)\s]+)\)/g, (all_, n) => { const p = pics[n] || pics[shPlain(n)], type = p && Object.keys(p).find(k => /^image\/(png|jpeg|gif|webp)$/.test(k)); return type ? `(data:${type};base64,${said(p[type]).replace(/\s/g, '')})` : all_; });
        words(add(row, 'fl-md'), c.cell_type === 'heading' ? `${'#'.repeat(c.level || 1)} ${text}` : text);
        return;
      }
      if (c.cell_type !== 'code') { add(row, 'st-out').textContent = src; return; }
      const n = c.execution_count ?? c.prompt_number;
      add(row, 'nn').textContent = `[${n ?? ' '}]`;
      const right = add(row, 'nr');
      if (src.trim()) await shCode(add(right, 'ni'), src, lang);
      for (const o of c.outputs || []) {
        const d = o.data || o, box = add(right, 'no'), of = k => said(d[k] ?? d[{ 'text/plain': 'text', 'text/html': 'html', 'image/png': 'png', 'image/jpeg': 'jpeg', 'image/svg+xml': 'svg' }[k]]), pic = ['image/png', 'image/jpeg', 'image/gif', 'image/webp'].find(k => of(k));
        const out = (text, bad) => {
          const p = document.createElement('pre'), all = text.replace(/\n$/, '');
          p.className = `st-out${bad ? ' bad' : ''}`; p.tabIndex = 0;
          box.appendChild(p);
          const upto = (most, had = 0) => {  // (whole lines of it, about as far as MOST; of a very long line a part. HAD of it are there)
            const line = all.lastIndexOf('\n', most) + 1, end = all.length <= most * 1.2 ? all.length : line > (had + most) / 2 ? line : most, rest = all.length - end;
            p.innerHTML = shAnsi(all.slice(0, end));
            if (!rest) return;
            const b = document.createElement('button');
            b.type = 'button'; b.className = 'sho-more';
            b.textContent = tt(`后面还有 ${rest.toLocaleString()} 个字符，接着显示`, `${rest.toLocaleString()} more characters: show them`);
            b.onclick = () => { b.remove(); upto(end + 10 * SHO_OUT, end); };
            p.after(b);
          };
          upto(SHO_OUT);
        };
        if (o.output_type === 'stream' || o.output_type === 'pyout_stream') out(said(o.text), o.name === 'stderr');
        else if (o.output_type === 'error' || o.output_type === 'pyerr') out((o.traceback || []).join('\n') || `${o.ename}: ${o.evalue}`, true);
        else if (of('text/html')) later(box, async () => shPage(box, await shNear(plain + of('text/html'), it), { way: 'claude', title: tt('这一格的结果', 'What this cell gave'), most: 900 }));
        else if (pic) { const img = document.createElement('img'), b64 = of(pic).replace(/\s/g, ''); if (/^[\w+/=]+$/.test(b64)) { img.src = `data:${pic};base64,${b64}`; img.alt = tt('这一格画的图', 'What this cell drew'); box.appendChild(img); } }
        else if (of('image/svg+xml')) await shSvg(box, of('image/svg+xml')).catch(() => out(of('text/plain')));
        else if (of('text/markdown')) words(box, of('text/markdown'));
        else if (of('text/latex')) words(box, of('text/latex').replace(/^\$(?!\$)([\s\S]+)\$$/, '$$$$$1$$$$'));
        else if ('application/json' in d) await shCode(box, JSON.stringify(d['application/json'], null, 2), 'json');
        else if (of('text/plain')) out(of('text/plain')); else box.remove();
      }
    };
    let shown = 0;
    const more = async most => {
      for (const end = Math.min(cells.length, shown + most); shown < end; shown++) await draw(cells[shown] || {});
      if (shown === cells.length) return;
      const b = document.createElement('button');
      b.type = 'button'; b.className = 'sho-more';
      b.textContent = tt(`再显示 ${Math.min(500, cells.length - shown)} 格（共 ${cells.length.toLocaleString()} 格）`, `${Math.min(500, cells.length - shown)} more cells (of ${cells.length.toLocaleString()})`);
      b.onclick = () => { b.remove(); return more(500); };
      room.appendChild(b);
    };
    await more(500);
  }

  // ---------- an archive as a list, each of its files opened by the same viewers ----------
  function tarList(b) {
    const out = Object.assign([], { cut: false }), word_ = (at_, n) => { let e = at_; while (e < at_ + n && b[e]) e++; return shText(b.subarray(at_, e)); };
    for (let i = 0, long = ''; i + 512 <= b.length && out.length < 100000; ) {
      if (!b[i]) { i += 512; continue; }
      // (each head has a sum of itself, in which the eight places of the sum count as blanks; older programs counted signed)
      let sum = 256, minus = 0;
      for (let j = i; j < i + 512; j++) if (j < i + 148 || j > i + 155) { sum += b[j]; minus += b[j] > 127 ? 256 : 0; }
      if (![sum, sum - minus].includes(parseInt(word_(i + 148, 8).trim(), 8))) { out.cut = true; i += 512; continue; }
      const size = b[i + 124] & 0x80 ? b.subarray(i + 128, i + 136).reduce((n, x) => n * 256 + x, 0) : parseInt(word_(i + 124, 12).trim() || '0', 8) || 0, type = String.fromCharCode(b[i + 156] || 48), pre = word_(i + 257, 5) === 'ustar' ? word_(i + 345, 155) : '', name = long || (pre ? `${pre}/` : '') + word_(i, 100), data = b.subarray(i + 512, i + 512 + size);
      i += 512 + Math.ceil(size / 512) * 512;
      if (type === 'L') { long = shText(data).replace(/\0+$/, ''); continue; }
      if (type === 'x') { const m = /\d+ path=([^\n]*)\n/.exec(shText(data)); if (m) long = m[1]; continue; }
      long = '';
      if (type === 'g') continue;
      if (data.length < size) out.cut = true;
      if (type === '0' || type === '7') out.push({ name: name.replace(/^\.\//, ''), size, read: async () => { if (data.length < size) throw broken(); return data; } });
    }
    return out;
  }
  async function pack(el, it) {
    let b = await it.bytes(512 << 20), list;
    const name = it.name.toLowerCase();
    if (b[0] === 0x1f && b[1] === 0x8b) {
      b = await inflate(b, 'gzip', 512 << 20);
      if (!/\.t(ar\.)?gz$/.test(name) && !(b.length > 262 && shText(b.subarray(257, 262)) === 'ustar')) { const own = it.name.replace(/\.gz$/i, '') || it.name; await shLook(el, new ShThing({ data: b, name: own, in: it.name })); return; }
      list = tarList(b);
    } else if (b[0] === 0x50 && b[1] === 0x4b) {
      const z = new Zip(b);
      list = Object.assign(z.list.filter(f => !f.dir && !/^__MACOSX\//.test(f.name)).map(f => ({ name: f.name, size: f.size, read: () => z.bytes(f, 256 << 20) })), { cut: z.cut });
    } else if (b.length > 262 && shText(b.subarray(257, 262)) === 'ustar') list = tarList(b);
    else throw new Error(tt('这种压缩包这里打不开，可以下载下来看。', 'An archive of this make cannot be opened here; it can be downloaded.'));
    if (list.cut) el.innerHTML = `<p class="hint">${tt('这个压缩包不完整：有一部分读不出来，下面是读得到的。', 'This archive is not whole: a part of it cannot be read. What can be is below.')}</p>`;
    if (!list.length) { if (!list.cut) el.innerHTML = `<p class="hint">${tt('里面是空的。', 'There is nothing in it.')}</p>`; return; }
    list.sort((x, y) => { const a = x.name.split('/'), c = y.name.split('/'); for (let i = 0; ; i++) { if (i === a.length - 1 || i === c.length - 1) { if (a.length !== c.length && (i === a.length - 1) !== (i === c.length - 1)) return i === a.length - 1 ? -1 : 1; return a[i].localeCompare(c[i], undefined, { numeric: true }); } if (a[i] !== c[i]) return a[i].localeCompare(c[i], undefined, { numeric: true }); } });
    // (one name may be there more than once: each is an entry for itself, and says the how manieth of them it is. What names a
    // file beside it means the last)
    const by = new Map(list.map(f => [f.name, f])), times = new Map();
    for (const f of list) if (by.get(f.name) !== f || times.has(f.name)) times.set(f.name, f.nth = (times.get(f.name) || 0) + 1);
    const same = f => (f.nth ? tt(`同名的第 ${f.nth} 个`, `no. ${f.nth} of this name`) : ''), thing = f => new ShThing({ name: f.name.split('/').pop(), path: f.name, in: [it.name, same(f)].filter(Boolean).join(' · '), read: f.read, near: p => { const x = by.get(p); return x ? thing(x) : null; } });
    const room = document.createElement('div');
    room.className = 'sho-z';
    let shown = 0, dir = '';
    const more = () => {
      let h = '';
      for (const end = Math.min(list.length, shown + 500); shown < end; shown++) {
        const f = list[shown], cut_ = f.name.lastIndexOf('/'), d = cut_ < 0 ? '' : f.name.slice(0, cut_), row = shRow('ext', shExt(f.name));
        if (d !== dir) { dir = d; h += `<h4>${esc(d.split('/').join(' / ')) || '/'}</h4>`; }
        h += `<button type="button" data-n="${shown}">${(row && row.sign) || SHI.file}<b>${esc(f.name.slice(cut_ + 1))}</b>${f.nth ? `<em>${same(f)}</em>` : ''}<span>${shBytes(f.size)}</span></button>`;
      }
      const last = room.querySelector('.sho-more');
      if (last) last.remove();
      room.insertAdjacentHTML('beforeend', h + (shown < list.length ? `<button type="button" class="sho-more">${tt(`再显示一些（共 ${list.length.toLocaleString()} 个）`, `Some more (of ${list.length.toLocaleString()})`)}</button>` : ''));
    };
    more();
    el.appendChild(room);
    room.addEventListener('click', e => {
      const btn = e.target.closest('button');
      if (!btn) return;
      if (btn.classList.contains('sho-more')) more(); else shOpen(thing(list[+btn.dataset.n]), 'in');
    });
  }
  return { book, slides, word, notebook, pack, Zip, number };
})();
