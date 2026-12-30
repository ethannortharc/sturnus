// Files of Excel, Word and PowerPoint, notebooks and archives, opened as the page opens them (web/office.js, by way of
// web/kinds.js), over the whole page (show_world.js). For tests/show.rs, one scene a run. Every file is made here, and every
// name and word in it holds markup, none of which may be read as markup.
//
// stdin: {"root": the repository, "scene": which}
'use strict';

const assert = require('assert'), zlib = require('zlib');
const { open, say, has, frames, run } = require('./show_world.js');
const MARK = '"><xss onx="1">&', X = MARK.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;'), QQ = X.replace(/&quot;/g, '&quot;&quot;');  // (as it stands in XML, and in the words of a formula)
// (the sum an archive keeps of each file; an older node has none of its own)
const crc = zlib.crc32 || (b => { let c = ~0; for (const x of b) { c ^= x; for (let i = 0; i < 8; i++) c = (c >>> 1) ^ (c & 1 && 0xedb88320); } return ~c >>> 0; });
const DOT = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==', 'base64');

// ---------- files made here ----------
// (FILES: {name: words or bytes, or [them, {how: packed, flags, size and sum: what it says it comes to, far: written as in an
// archive of more than four gigabytes}]}, or a list of such pairs, where one name may come twice)
function zip(files) {
  const parts = [], dir = [], all = Array.isArray(files) ? files : Object.entries(files);
  let at = 0;
  for (const [name, x] of all) {
    const [what, o = {}] = Array.isArray(x) ? x : [x], b = Buffer.from(what), n = Buffer.from(name), how = o.how ?? 8, packed = how === 8 ? zlib.deflateRawSync(b) : b, head = Buffer.alloc(26), end = Buffer.alloc(14), extra = Buffer.alloc(o.far ? 28 : 0);
    head.writeUInt16LE(o.flags || 0, 2); head.writeUInt16LE(how, 4); head.writeUInt32LE(o.sum ?? crc(b), 10); head.writeUInt32LE(packed.length, 14); head.writeUInt32LE(o.size ?? b.length, 18); head.writeUInt16LE(n.length, 22);
    parts.push(Buffer.from('PK\x03\x04', 'latin1'), Buffer.from(head), n, packed);
    end.writeUInt32LE(at, 10);
    if (o.far) { head.writeUInt32LE(0xffffffff, 14); head.writeUInt32LE(0xffffffff, 18); head.writeUInt16LE(28, 24); end.writeUInt32LE(0xffffffff, 10); extra.writeUInt16LE(1, 0); extra.writeUInt16LE(24, 2); extra.writeBigUInt64LE(BigInt(b.length), 4); extra.writeBigUInt64LE(BigInt(packed.length), 12); extra.writeBigUInt64LE(BigInt(at), 20); }
    dir.push(Buffer.from('PK\x01\x02\x14\x00', 'latin1'), head, end, n, extra);
    at += 30 + n.length + packed.length;
  }
  const d = Buffer.concat(dir), e = Buffer.alloc(22), many = all.length;
  e.write('PK\x05\x06', 'latin1'); e.writeUInt16LE(many, 8); e.writeUInt16LE(many, 10); e.writeUInt32LE(d.length, 12); e.writeUInt32LE(at, 16);
  return Buffer.concat([...parts, d, e]);
}
// (FILES: [[name, words, {type, pre: the folder before it, where a name is too long}]])
function tar(files) {
  const out = [];
  for (const [name, what, o = {}] of files) {
    const h = Buffer.alloc(512), b = Buffer.from(what);
    h.write(name, 0, 100); h.write(b.length.toString(8).padStart(11, '0'), 124); h.write(o.type || '0', 156); h.write('ustar', 257); h.write(o.pre || '', 345, 155);
    h.fill(' ', 148, 156); h.write(`${h.reduce((n, x) => n + x, 0).toString(8).padStart(6, '0')}\0 `, 148);
    out.push(h, b, Buffer.alloc((512 - b.length % 512) % 512));
  }
  return Buffer.concat([...out, Buffer.alloc(1024)]);
}
const REL = 'http://schemas.openxmlformats.org/officeDocument/2006/relationships', MAIN = `xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="${REL}"`, DRAW = `xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="${REL}" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing"`;
// (what a part leads to: [[id, type, target, out of the file]])
const rels = list => `<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">${list.map(([id, type, to, out]) => `<Relationship Id="${id}" Type="${REL}/${type}" Target="${to}"${out ? ' TargetMode="External"' : ''}/>`).join('')}</Relationships>`;
const THEME = `<a:theme ${DRAW}><a:themeElements><a:clrScheme name="x">${Object.entries({ dk1: '000000', lt1: 'FFFFFF', dk2: '1F2937', lt2: 'EEEEEE', accent1: '4472C4', accent2: 'ED7D31', accent3: 'A5A5A5', accent4: 'FFC000', accent5: '5B9BD5', accent6: '70AD47', hlink: '0563C1', folHlink: '954F72' }).map(([n, c]) => `<a:${n}><a:srgbClr val="${c}"/></a:${n}>`).join('')}</a:clrScheme><a:fontScheme name="x"><a:majorFont><a:latin typeface="Made Up ${X}"/></a:majorFont><a:minorFont><a:latin typeface="Calibri"/></a:minorFont></a:fontScheme></a:themeElements></a:theme>`;

// ---------- as much of a browser's reading of XML as it takes ----------
class Tag {
  constructor(name, up) { this.nodeName = name; this.up = up; this.parts = []; this.attributes = []; this.spaces = new Map(up ? up.spaces : []); }
  get localName() { return this.nodeName.split(':').pop(); }
  get children() { return this.parts.filter(x => typeof x !== 'string'); }
  get parentNode() { return this.up; }
  get textContent() { return this.parts.map(x => (typeof x === 'string' ? x : x.textContent)).join(''); }
  hasAttribute(n) { return this.attributes.some(a => a.name === n); }
  getAttribute(n) { const a = this.attributes.find(x => x.name === n); return a ? a.value : null; }
  getElementsByTagNameNS(any, n) { return this.children.flatMap(c => [...(c.localName === n ? [c] : []), ...c.getElementsByTagNameNS(any, n)]); }
  lookupNamespaceURI(p) { return this.spaces.get(p) || null; }
  remove() { this.up.parts.splice(this.up.parts.indexOf(this), 1); }
}
class DOMParser {
  constructor(html) { this.html = html; }
  parseFromString(text, type) {
    if (type === 'text/html') return this.html.parseFromString(text);
    const plain = s => s.replace(/&(?:#x([\da-f]+)|#(\d+)|(\w+));/gi, (_, h, d, n) => (h || d ? String.fromCodePoint(h ? parseInt(h, 16) : +d) : { amp: '&', lt: '<', gt: '>', quot: '"', apos: "'" }[n])), top = new Tag('#', null);
    let at = top, end = 0;
    for (const m of text.matchAll(/<\?[^]*?\?>|<!--[^]*?-->|<!\[CDATA\[([^]*?)\]\]>|<\/([\w:.-]+)\s*>|<([\w:.-]+)((?:\s+[\w:.-]+\s*=\s*(?:"[^"<]*"|'[^'<]*'))*)\s*(\/?)>|([^<]+)/g)) {
      if (m.index !== end) break;
      end += m[0].length;
      if (m[1] !== undefined) at.parts.push(m[1]);
      else if (m[2]) { if (at.nodeName !== m[2]) { end = -1; break; } at = at.up; }
      else if (m[3]) {
        const el = new Tag(m[3], at);
        for (const a of m[4].matchAll(/([\w:.-]+)\s*=\s*(?:"([^"]*)"|'([^']*)')/g)) el.attributes.push({ name: a[1], localName: a[1].split(':').pop(), value: plain(a[2] ?? a[3]) });
        for (const a of el.attributes) if (/^xmlns(:|$)/.test(a.name)) el.spaces.set(a.name.slice(6), a.value);
        for (const a of el.attributes) a.namespaceURI = a.name.includes(':') ? el.spaces.get(a.name.split(':')[0]) || null : null;
        at.parts.push(el);
        if (!m[5]) at = el;
      } else if (m[6] && at !== top) at.parts.push(plain(m[6]));
    }
    const bad = end !== text.length || at !== top || top.children.length !== 1;
    return { documentElement: top.children[0], getElementsByTagName: n => (bad && n === 'parsererror' ? [top] : []) };
  }
}
class FileReader { readAsDataURL(b) { b.arrayBuffer().then(x => { this.result = `data:${b.type};base64,${Buffer.from(x).toString('base64')}`; this.onload(); }); } }

// The page, and the file of NAME drawn in a box of it as the viewer draws it
function start() {
  const o = open('#/'), { p, page } = o, w = p.world;
  const html = new w.DOMParser();
  Object.assign(w, { DOMParser: class extends DOMParser { constructor() { super(html); } }, FileReader });
  for (const k of ['offsetTop', 'offsetHeight', 'offsetWidth', 'clientWidth', 'clientHeight']) if (!(k in page.body)) Object.defineProperty(Object.getPrototypeOf(page.body), k, { get: () => 0, configurable: true });
  const thing = p.run('o => new ShThing(o)'), look = p.run('shLook');
  o.thing = (name, data, more) => thing({ name, data: new Uint8Array(Buffer.from(data)), ...more });
  o.draw = async (name, data, more) => {
    const el = page.make('div');
    page.body.appendChild(el);
    const done = look(el, o.thing(name, data, more));
    done.catch(() => {});
    await o.quiet();
    await done;
    await o.quiet();
    o.clean();
    return el;
  };
  o.fails = (f, words) => assert.rejects(f, e => { has(e.message, words); return true; });
  return o;
}
const one = (el, s) => { const l = el.querySelectorAll(s); assert.strictEqual(l.length, 1, `${l.length} of ${s} in ${say(el).slice(0, 300)}`); return l[0]; }, texts = (el, s) => el.querySelectorAll(s).map(say);

const SCENES = {
  // An archive read: what is whole, what is not, and what would come to more than there is room for
  async archives() {
    const o = start();
    await o.draw('a.zip', zip({ 'a.txt': 'one' }));  // (by which office.js is there)
    const Zip = o.run('SHO.Zip'), text = async (z, n, most) => { const b = await z.bytes(n, most); return b && Buffer.from(b).toString(); };
    const z = new Zip(new Uint8Array(zip({ 'Dir\\Words.xml': 'as they are', 'plain.txt': ['not packed', { how: 0 }], 'far.txt': ['past four gigabytes', { far: true }], 'lock.txt': ['x', { flags: 1 }], 'odd.txt': ['x', { how: 12 }], 'lies.txt': ['0'.repeat(50000), { size: 10 }], 'huge.txt': ['x', { size: 0x7fffffff }] })));
    assert.deepStrictEqual([await text(z, 'dir/words.XML'), await text(z, '/plain.txt'), await text(z, 'far.txt'), await z.bytes('none')], ['as they are', 'not packed', 'past four gigabytes', null]);
    await o.fails(() => z.bytes('lock.txt'), '加了密码');
    await o.fails(() => z.bytes('odd.txt'), '压缩方式');
    await o.fails(() => z.bytes('huge.txt'), '太大');
    await o.fails(() => z.bytes('lies.txt', 1000), '太大');  // (what it says of itself is not believed)
    for (const n of [0, 10, 40]) await o.fails(async () => new Zip(new Uint8Array(zip({ 'a.txt': 'one' })).subarray(0, n)), '完整的压缩包');
    // what was damaged on its way is not given out as if it were whole; a sum of 0 is one like any other
    const hurt = (b, words, to) => { const at = b.indexOf(words); assert(at > 0); b.write(to, at); return b; };
    for (const [name, b] of [
      ['another word', hurt(zip({ 'a.txt': ['Amount 12', { how: 0 }] }), 'Amount 12', 'Amount 92')], ['packed', zip({ 'a.txt': ['Amount 12', { sum: 7 }] })], ['none', zip({ 'a.txt': ['Amount 12', { sum: 0 }] })], ['shorter than it says', zip({ 'a.txt': ['Amount 12', { how: 0, size: 12, sum: 0 }] })],
      ['no packed words', (x => { x.fill(255, 35, 38); return x; })(zip({ 'a.txt': 'Amount 12, and more of it' }))],
    ]) await assert.rejects(new Zip(new Uint8Array(b)).bytes('a.txt'), e => { has(e.message, '不可信'); return true; }, name);
    assert.strictEqual(await text(new Zip(new Uint8Array(zip({ 'a.txt': '' }))), 'a.txt'), '', 'of nothing it is 0');
    const two = new Zip(new Uint8Array(zip([['a.txt', 'first'], ['a.txt', 'second']]))), less = zip({ 'a.txt': 'one', 'b.txt': 'two' });
    assert.deepStrictEqual([await text(two, 'a.txt'), await text(two, two.list[0]), two.cut], ['second', 'first', false]);
    less.writeUInt16LE(3, less.length - 12);
    assert.strictEqual(new Zip(new Uint8Array(less)).cut, true, 'it says it has more than it holds');
    const r = await new Zip(new Uint8Array(zip({ 'xl/_rels/a.xml.rels': rels([['1', 'x', '../media/a.png'], ['2', 'y', '/top.xml'], ['3', 'z', `https://written.example/?${X}`, true], ['4', 'w', '../../../../b.xml']]) }))).rels('xl/a.xml');
    assert.deepStrictEqual([...r.values()].map(x => [x.type, x.to]), [['x', 'media/a.png'], ['y', 'top.xml'], ['z', `https://written.example/?${MARK}`], ['w', 'b.xml']]);
    // a file of the makes that cannot be read says so, and can still be saved
    for (const [name, data, words] of [['old.xls', Buffer.from([0xd0, 0xcf, 0x11, 0xe0, 0, 0, 0, 0]), '2007'], ['cut.xlsx', zip({ 'a.xml': '<a/>' }).subarray(0, 20), '完整的压缩包'], ['empty.docx', zip({ 'a.xml': '<a/>' }), '没有文档'], ['odd.xlsx', zip({ '_rels/.rels': '<a><b></a>' }), '读不懂']]) {
      o.run('shOpen')(o.thing(name, data));
      await o.quiet();
      has(say(one(o.body, '.shv-no')), words);
      assert(one(o.body, '#shv').querySelectorAll('[data-shv="save"]').length, name);
      o.clean();
    }
  },
  // Figures as Excel writes them
  async figures() {
    const o = start();
    await o.draw('a.zip', zip({ 'a.txt': 'one' }));
    const number = o.run('SHO.number');
    for (const [v, code, said, ink = ''] of [
      [1234.5, '#,##0.00', '1,234.50'], [.256, '0.0%', '25.6%'], [-5, '#,##0;[Red](#,##0)', '(5)', '#e00000'], [1234567, '#,##0,"k"', '1,235k'], [5, '"no. "0', 'no. 5'], [0, '0;-0;"none"', 'none'], [7, '000', '007'], [12345.678, '0.00E+00', '1.23E+04'], [2.5, '# ?/?', '2 1/2'],
      [1, 'General', '1'], [.1 + .2, '', '0.3'], [1e15, '', '1E+15'], [123456789012, '', '1.23457E+11'], [-.00001, '', '-0.00001'], [.000012345678, '', '1.23457E-05'], [150, '[>100]"much";[<=100]0', 'much'], [50, '[>100]"much";[<=100]0', '50'], [1.005, '0.00', '1.01'], [-.001, '0.00', '0.00'],
      [45000, 'yyyy-mm-dd', '2023-03-15'], [1, 'yyyy-mm-dd', '1900-01-01'], [45000.75, 'h:mm AM/PM', '6:00 PM'], [1.5, '[h]:mm', '36:00'], [45000, 'yyyy"年"m"月"d"日" aaaa', '2023年3月15日 星期三'], [45000.5, 'd mmm yy hh:mm', '15 Mar 23 12:00'], [3, '0"<xss onx=1>&"', '3<xss onx=1>&'],
    ]) assert.deepStrictEqual([...number(v, code)], [said, ink], `${v} by ${code}`);
  },
  // A workbook: its words, figures, days and looks, what its formulas come to, what is merged, hidden and coloured by a rule,
  // its links, a chart and a picture on it, and its other sheets
  async workbook() {
    const o = start(), c = (r, s, inner, t = '') => `<c r="${r}" s="${s}"${t ? ` t="${t}"` : ''}>${inner}</c>`, v = x => `<v>${x}</v>`;
    const one_ = `<worksheet ${MAIN}><sheetViews><sheetView showGridLines="0"><pane xSplit="1" ySplit="1" state="frozen"/></sheetView></sheetViews><cols><col min="1" max="1" width="20"/><col min="6" max="6" width="9" hidden="1"/></cols><sheetData>`
      + `<row r="1">${c('A1', 1, v(0), 's')}${c('B1', 1, '<is><t>count</t></is>', 'inlineStr')}${c('C1', 0, v('share'), 'str')}${c('F1', 0, v('not seen'), 'str')}</row>`
      + `<row r="2">${c('A2', 0, v(1), 's')}${c('B2', 2, v(1234.5))}${c('C2', 3, v('.256'))}${c('D2', 4, v(45000))}${c('E2', 0, `<is><t>two\nlines ${X}</t></is>`, 'inlineStr')}</row>`
      + `<row r="3">${c('A3', 0, v('owl'), 'str')}${c('B3', 2, `<f>B2*2</f>${v(2469)}`)}${c('C3', 2, '<f>SUM(B2:B3)*rate</f>')}${c('D3', 0, `<f>UNHEARD("${X}")</f>`)}${c('E3', 0, v(1), 'b')}</row>`
      + `<row r="4">${c('A4', 0, v('#N/A'), 'e')}${c('B4', 5, v(-5))}${c('C4', 0, '<f>1/0</f>')}${c('D4', 0, `<f>IF(B4&lt;0,"below ${QQ}","above")</f>`)}</row>`
      + `<row r="5" hidden="1">${c('A5', 0, v('a hidden row'), 'str')}</row>`
      + `<row r="6">${c('A6', 0, v('together'), 'str')}${c('C6', 0, v('out'), 'str')}${c('D6', 0, v('no way out'), 'str')}</row>`
      + `</sheetData><mergeCells><mergeCell ref="A6:B7"/></mergeCells>`
      + `<conditionalFormatting sqref="B2:B4"><cfRule type="cellIs" dxfId="0" operator="greaterThan"><formula>2000</formula></cfRule></conditionalFormatting>`
      + `<hyperlinks><hyperlink ref="C6" r:id="rId1"/><hyperlink ref="D6" r:id="rId2"/></hyperlinks><drawing r:id="rId3"/></worksheet>`;
    const styles = `<styleSheet ${MAIN}><numFmts><numFmt numFmtId="170" formatCode="yyyy-mm-dd"/><numFmt numFmtId="171" formatCode="#,##0;[Red]\\(#,##0\\)"/><numFmt numFmtId="172" formatCode="0.0%"/></numFmts><fonts><font><sz val="11"/><name val="Calibri"/></font><font><b/><sz val="14"/><color theme="4"/><name val="Odd ${X};}"/></font></fonts><fills><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="solid"><fgColor rgb="FFFFEECC"/></patternFill></fill></fills><borders><border/><border><bottom style="thin"><color rgb="FF112233"/></bottom></border></borders>`
      + `<cellXfs><xf numFmtId="0"/><xf numFmtId="0" fontId="1" fillId="1" borderId="1"><alignment horizontal="center"/></xf><xf numFmtId="4"/><xf numFmtId="172"/><xf numFmtId="170"/><xf numFmtId="171"/></cellXfs><dxfs><dxf><fill><patternFill><bgColor rgb="FFC6EFCE"/></patternFill></fill></dxf></dxfs></styleSheet>`;
    const anchor = (from, to, what) => `<xdr:twoCellAnchor><xdr:from><xdr:col>${from[0]}</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>${from[1]}</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from><xdr:to><xdr:col>${to[0]}</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>${to[1]}</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:to>${what}</xdr:twoCellAnchor>`;
    const cache = (kind, list) => `<c:${kind}><c:ptCount val="${list.length}"/>${list.map((x, i) => `<c:pt idx="${i}"><c:v>${x}</c:v></c:pt>`).join('')}</c:${kind}>`;
    const chart = `<c:chartSpace ${DRAW}><c:chart><c:title><c:tx><c:rich><a:p><a:r><a:t>Seen ${X}</a:t></a:r></a:p></c:rich></c:tx></c:title><c:plotArea><c:barChart><c:barDir val="col"/><c:grouping val="clustered"/>`
      + ['herons', 'owls'].map((n, i) => `<c:ser><c:idx val="${i}"/><c:order val="${i}"/><c:tx><c:strRef>${cache('strCache', [`${n} ${X}`])}</c:strRef></c:tx><c:cat><c:strRef>${cache('strCache', ['Mon', 'Tue', 'Wed'])}</c:strRef></c:cat><c:val><c:numRef>${cache('numCache', i ? [1, 2, 4] : [3, 5, 8])}</c:numRef></c:val></c:ser>`).join('') + `</c:barChart><c:catAx/><c:valAx/></c:plotArea></c:chart></c:chartSpace>`;
    const book = {
      '_rels/.rels': rels([['rId1', 'officeDocument', 'xl/workbook.xml']]),
      'xl/workbook.xml': `<?xml version="1.0"?><workbook ${MAIN}><workbookPr/><bookViews><workbookView activeTab="0"/></bookViews><sheets><sheet name="Birds" sheetId="1" r:id="rId1"/><sheet name="Put away" sheetId="2" state="hidden" r:id="rId2"/><sheet name="Long ${X}" sheetId="3" r:id="rId3"/><sheet name="Broken" sheetId="4" r:id="rId7"/></sheets><definedNames><definedName name="rate">'Put away'!$A$1</definedName></definedNames></workbook>`,
      'xl/_rels/workbook.xml.rels': rels([['rId1', 'worksheet', 'worksheets/sheet1.xml'], ['rId2', 'worksheet', 'worksheets/sheet2.xml'], ['rId3', 'worksheet', 'worksheets/sheet3.xml'], ['rId4', 'sharedStrings', 'sharedStrings.xml'], ['rId5', 'styles', 'styles.xml'], ['rId6', 'theme', 'theme/theme1.xml'], ['rId7', 'worksheet', 'worksheets/none.xml']]),
      'xl/sharedStrings.xml': `<sst ${MAIN}><si><t>name</t></si><si><r><t>her</t></r><r><rPr><b/></rPr><t>on ${X}</t></r><rPh sb="0" eb="1"><t>not said</t></rPh></si></sst>`,
      'xl/styles.xml': styles, 'xl/theme/theme1.xml': THEME, 'xl/worksheets/sheet1.xml': one_,
      'xl/worksheets/sheet2.xml': `<worksheet ${MAIN}><sheetData><row r="1">${c('A1', 0, v(10))}</row></sheetData></worksheet>`,
      'xl/worksheets/sheet3.xml': `<worksheet ${MAIN}><sheetData>${Array.from({ length: 1000 }, (_, i) => `<row r="${i + 1}">${c(`A${i + 1}`, 0, v(i + 1))}</row>`).join('')}</sheetData></worksheet>`,
      'xl/worksheets/_rels/sheet1.xml.rels': rels([['rId1', 'hyperlink', `https://written.example/?q=${X}`, true], ['rId2', 'hyperlink', 'javascript:alert(1)', true], ['rId3', 'drawing', '../drawings/drawing1.xml']]),
      'xl/drawings/drawing1.xml': `<xdr:wsDr ${DRAW}>${anchor([6, 1], [12, 12], '<xdr:graphicFrame><xdr:nvGraphicFramePr><xdr:cNvPr id="2" name="c"/></xdr:nvGraphicFramePr><a:graphic><a:graphicData><c:chart r:id="rId1"/></a:graphicData></a:graphic></xdr:graphicFrame>')}${anchor([6, 14], [8, 18], `<xdr:pic><xdr:nvPicPr><xdr:cNvPr id="3" name="p" descr="a dot ${X}"/></xdr:nvPicPr><xdr:blipFill><a:blip r:embed="rId2"/></xdr:blipFill><xdr:spPr><a:prstGeom prst="rect"/></xdr:spPr></xdr:pic>`)}</xdr:wsDr>`,
      'xl/drawings/_rels/drawing1.xml.rels': rels([['rId1', 'chart', '../charts/chart1.xml'], ['rId2', 'image', '../media/dot.png']]), 'xl/charts/chart1.xml': chart, 'xl/media/dot.png': DOT,
    };
    const el = await o.draw('birds.xlsx', zip(book)), sheet = el.querySelectorAll('.sho-g')[0], cell = (r, k) => sheet.querySelectorAll('tbody tr').find(x => x.dataset.r === String(r - 1)).cells[k], look = (r, k) => cell(r, k).attrs.style || '';
    assert.deepStrictEqual([texts(el, '.sho-tabs button'), texts(sheet, 'thead th').slice(0, 7)], [['Birds', `Long ${MARK}`, 'Broken'], ['', 'A', 'B', 'C', 'D', 'E', 'G']], 'a hidden sheet and a hidden column are not shown');
    assert.deepStrictEqual([1, 2, 3, 4].map(r => [1, 2, 3, 4, 5].map(k => cell(r, k).textContent)), [
      ['name', 'count', 'share', '', ''], [`heron ${MARK}`, '1,234.50', '25.6%', '2023-03-15', `two\nlines ${MARK}`], ['owl', '2,469.00', '37,035.00', `=UNHEARD("${MARK}")`, 'TRUE'], ['#N/A', '(5)', '#DIV/0!', `below ${MARK}`, ''],
    ]);
    has(look(1, 1), 'font-weight:600', 'text-align:center', 'background:', 'border-bottom:'); has(look(2, 2), 'text-align:right'); has(look(4, 2), '#e00000');
    assert(!/[<>{}]/.test(look(1, 1)), look(1, 1));
    assert.deepStrictEqual([/198|c6efce/i.test(look(3, 2)), /198|c6efce/i.test(look(2, 2))], [true, false], 'the rule colours what is above its figure');
    has(cell(3, 3).title || cell(3, 3).attrs.title, '=SUM(B2:B3)*rate', '在这里算的'); has(cell(3, 4).attrs.title, '也算不出来'); assert(!/在这里算/.test(cell(3, 2).attrs.title), 'what the file holds is taken from it');
    assert.deepStrictEqual([sheet.querySelectorAll('tbody tr').some(r => r.dataset.r === '4'), cell(6, 1).attrs.colspan, cell(6, 1).attrs.rowspan, cell(6, 1).textContent], [false, '2', '2', 'together']);
    assert.deepStrictEqual(sheet.querySelectorAll('td a').map(a => [a.textContent, a.attrs.href, a.attrs.rel]), [['out', `https://written.example/?q=${MARK}`, 'noopener noreferrer']]);
    has(look(2, 1), 'position:sticky');
    const [made, dot] = sheet.querySelectorAll('.sho-on');
    assert.deepStrictEqual([texts(made, '.shc-names span'), say(one(made, '.sho-ch b, b')), one(dot, 'img').attrs.src, one(dot, 'img').attrs.alt], [[`herons ${MARK}`, `owls ${MARK}`], `Seen ${MARK}`, `data:image/png;base64,${DOT.toString('base64')}`, `a dot ${MARK}`]);
    // another sheet, when it is asked for; a long one as far as is seen at once
    await o.press(el.querySelectorAll('.sho-tabs button')[1]);
    const long = el.querySelectorAll('.sho-g')[1];
    assert.deepStrictEqual([sheet.hidden, long.querySelectorAll('tbody tr').length, say(one(long, '.sho-more'))], [true, 400, '再显示 600 行（共 1,000 行）']);
    one(long, '.sho-more').onclick();
    assert(one(long, '.sho-more').disabled, 'a second press while they are being drawn draws nothing twice');
    await o.quiet();
    assert.deepStrictEqual([long.querySelectorAll('tbody tr').length, long.querySelectorAll('.sho-more').length, texts(long, 'tbody td').pop()], [1000, 0, '1000']);
    await o.press(el.querySelectorAll('.sho-tabs button')[2]);
    has(say(el.querySelectorAll('.sho-g')[2]), '找不到');
    await o.press(el.querySelectorAll('.sho-tabs button')[0]);
    assert.deepStrictEqual(el.querySelectorAll('.sho-g').map(x => !!x.hidden), [false, true, true]);
    o.clean();
  },
  // What a workbook leaves out: the formulas a library wrote without what they come to. Each comes to what it comes to in
  // Excel, or it is shown as it is written, and never as something near it
  async formulas() {
    const o = start(), text = x => String(x).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/"/g, '&quot;'), name = (k, r) => String.fromCharCode(65 + k) + (r + 1);
    // (SHEETS: {name: [rows of cells: a figure, words, {f: a formula, v: what is kept with it, t: of which kind, s: its look, many:
    // the area it fills}, null]}, or {name: the whole of its XML})
    const book = (sheets, { and = {}, names = '', wb = '' } = {}) => zip({
      '_rels/.rels': rels([['r1', 'officeDocument', 'xl/workbook.xml']]), 'xl/theme/theme1.xml': THEME,
      'xl/workbook.xml': `<workbook ${MAIN}>${wb}<sheets>${Object.keys(sheets).map((n, i) => `<sheet name="${n}" sheetId="${i + 1}" r:id="r${i + 1}"/>`).join('')}</sheets><definedNames>${names}</definedNames>${and.calc || ''}</workbook>`,
      'xl/_rels/workbook.xml.rels': rels([...Object.keys(sheets).map((_, i) => [`r${i + 1}`, 'worksheet', `worksheets/s${i + 1}.xml`]), ['r90', 'styles', 'styles.xml'], ['r91', 'theme', 'theme/theme1.xml']]),
      'xl/styles.xml': `<styleSheet ${MAIN}><cellXfs><xf numFmtId="0"/><xf numFmtId="14"/></cellXfs></styleSheet>`,
      ...Object.fromEntries(Object.entries(sheets).map(([n, rows], i) => [`xl/worksheets/s${i + 1}.xml`, typeof rows === 'string' ? `<worksheet ${MAIN}>${rows}</worksheet>` : `<worksheet ${MAIN}><sheetData>${rows.map((row, r) => `<row r="${r + 1}">${row.map((x, k) => (x === null ? '' : typeof x === 'object' ? (x.xml || `<c r="${name(k, r)}" s="${x.s || 0}"${x.t ? ` t="${x.t}"` : ''}>${x.f ? `<f${x.many ? ` t="array" ref="${x.many}"` : ''}>${text(x.f)}</f>` : ''}${x.v === undefined ? '' : `<v>${text(x.v)}</v>`}</c>`) : `<c r="${name(k, r)}"${typeof x === 'string' ? ' t="str"' : ''}><v>${text(x)}</v></c>`)).join('')}</row>`).join('')}</sheetData></worksheet>`])),
    });
    const see = async (...a) => { const el = await o.draw('sums.xlsx', book(...a)); return { el, rows: el.querySelectorAll('tbody tr').map(r => r.cells.slice(1).map(c => c.textContent)) }; };
    // (these stand in A1:F6; each formula in a row of its own below)
    const data = [
      [-10, 1, 'pear', 45000, .25, 100], [-5, 1, 'Plum', { t: 'e', v: '#N/A' }, .5, 200], [7, 2, 'pear', null, 1, 300], [0, 3, 'fig', null, 2, 400], ['7', '', '*', null, null, 500], [null, null, 'quince', null, 4, 600],
    ], all = [
      // areas with figures, words, nothing and what went wrong in them
      ['SUM(A1:A4)', '-8'], ['SUM(F:F)', '2100'], ['SUM(A:A)', null], ['SUM(A1:A5)', '-8'], ['SUM(D1:D2)', '#N/A'], ['COUNT(A1:A6)', '4'], ['COUNTA(A1:A6)', '5'], ['COUNTBLANK(A1:A6)', '1'], ['AVERAGE(E1:E6)', '1.55'], ['MAX(A1:A2)', '-5'], ['MIN(E1:E6)', '0.25'], ['MEDIAN(E1:E6)', '1'], ['PRODUCT(E1:E4)', '0.25'],
      ['MAXIFS(A1:A2,B1:B2,1)', '-5'], ['MINIFS(F1:F6,C1:C6,"pear")', '100'], ['SUMIF(C1:C6,"pear",F1:F6)', '400'], ['SUMIF(C1:C6,"p*",F1:F6)', '600'], ['SUMIF(C1:C6,"~*",F1:F6)', '500'], ['SUMIF(A1:A6,">-6",F1:F6)', '900'], ['SUMIF(B1:B2,1,D1:D2)', '#N/A'], ['SUMIFS(F1:F6,C1:C6,"pear",A1:A6,"<0")', '100'],
      // (the empty ones asked for, over an area that goes further than anything stands in it, but not than what is added up)
      ...['SUMIF(#,"",F1:F10)', 'SUMIFS(F1:F10,#,"")', 'AVERAGEIF(#,"",F1:F10)', 'MAXIFS(F1:F10,#,"")', 'MINIFS(F1:F10,#,"")', 'SUMIF(#,"<>10",F1:F10)', 'COUNTIF(#,"")', 'SUMIF(#,"<>",F1:F10)'].map((f, i) => [f.replace('#', "'Its ''own'' words'!A1:A10"), ['1800', '1800', '450', '600', '300', '2000', '8', '300'][i]]),
      ['COUNTIF(C1:C6,"PLUM")', '1'], ['COUNTIF(A1:A6,"")', '1'], ['COUNTIF(B1:B10,"")', '6'], ['COUNTIF(C1:C6,"<>pear")', '4'], ['AVERAGEIF(C1:C6,"pear",F1:F6)', '200'], ['SUMPRODUCT((C1:C6="pear")*F1:F6)', '400'], ['SUMPRODUCT(E1:E4,F1:F4)', '1225'],
      // looked up: the first that is it, from the end too, by a sorted row, past what there is
      ['VLOOKUP("pear",C1:F6,4,FALSE)', '100'], ['VLOOKUP("PLUM",C1:F6,4,0)', '200'], ['VLOOKUP("none",C1:F6,4,FALSE)', '#N/A'], ['IFERROR(VLOOKUP("pear",C1:F6,9,FALSE),99)', '99'], ['VLOOKUP(1.7,E1:F4,2)', '300'], ['INDEX(F1:F6,MATCH("fig",C1:C6,0))', '400'], ['INDEX(A1:F6,2,6)', '200'], ['IFERROR(INDEX(F1:F6,9),"past it")', 'past it'], ['MATCH(350,F1:F6,1)', '3'],
      ['XLOOKUP("pear",C1:C6,F1:F6)', '100'], ['XLOOKUP("pear",C1:C6,F1:F6,"no",0,-1)', '300'], ['XLOOKUP("none",C1:C6,F1:F6,"no")', 'no'], ['HLOOKUP(-10,A1:F2,2,FALSE)', '-5'],
      // figures and words
      ['ROUND(2.5,0)', '3'], ['ROUND(-2.5,0)', '-3'], ['ROUND(1234.5,-2)', '1200'], ['MOD(-7,3)', '2'], ['INT(-1.5)', '-2'], ['-2^2', '4'], ['2^3^2', '64'], ['10%', '0.1'], ['1/0', '#DIV/0!'], ['"3"+4', '7'], ['"x"+4', '#VALUE!'], ['TRUE+1', '2'], ['A1&"/"&C2', '-10/Plum'], ['LEFT(C2,2)&RIGHT(C6,3)', 'Plnce'], ['TEXT(E1,"0.0%")', '25.0%'], ['LEN("四个字符")', '4'],
      ['IF(A1<0,"below","above")', 'below'], ['IF(D9="","nothing","something")', 'nothing'], ['IF("a"="A",1,2)', '1'], ['IFERROR(D2,"left out")', 'left out'], ['AND(A1<0,B1=1)', 'TRUE'], ['OR(A1>0,FALSE)', 'FALSE'], ['ISNUMBER(SEARCH("lu",C2))', 'TRUE'], ['ISNUMBER(SEARCH("x",C2))', 'FALSE'],
      ['YEAR(D1)', '2023'], ['MONTH(D1)', '3'], ['DATE(2026,14,1)-DATE(2026,12,1)', '62'], ['EOMONTH(D1,0)-D1', '16'], ['TEXT(D1,"yyyy-mm-dd")', '2023-03-15'], ['PMT(0.01,12,1000)', '-88.84878868'], ['NPV(0.1,F1:F2)', '256.1983471'],
      // one that asks for another below it, for another sheet, by the names of its own sheet and of the workbook
      ['SUM(F1:F6)*rate', '210'], ["SUM('Its ''own'' words'!A1:A2)", '30'], ['own', '7'], ["'Not there'!A1", '#REF!'],
      // what is not known here, or what Excel reads by where the formula stands, stays as it is written
      ['UNHEARD(1)', null], ['INDIRECT("A1")', null], ['A1:A4', null], ['A1:A4*2', null], ['theirs', null], ['drifting', null], ['SUM(UNHEARD(1),2)', null], ['IFERROR(UNHEARD(1),2)', null], ['XLOOKUP("p*",C1:C6,F1:F6,,2)', '100'],
    ];
    const names = '<definedName name="rate">Sums!$H$1</definedName><definedName name="own" localSheetId="0">Sums!$H$2</definedName><definedName name="own">Sums!$A$1</definedName><definedName name="theirs" localSheetId="1">Sums!$H$2</definedName><definedName name="drifting">Sums!A1</definedName>';
    const rows = [...data.map(r => [...r, null]), ...all.map(([f]) => [{ f }])];
    rows[0].push(.1); rows[1].push(7);
    const first = await see({ Sums: rows, "Its 'own' words": [[10], [{ f: 'A1*2' }]] }, { names });
    const wrong = all.map(([f, to], i) => [f, first.rows[data.length + i][0], to ?? `=${f}`]).filter(([, is, to]) => is !== to);
    assert.deepStrictEqual(wrong, [], 'what it says, and what it should');
    // an area a formula fills: what comes into its other cells is not known, and nothing that asks for them is
    const wide = await see({ Sums: [[1, 2, { f: 'A1:A2*B1:B2', many: 'C1:C2' }, { f: 'SUM(C1:C2)' }], [3, 4, null, { f: 'SUM(A1:B2)' }]] });
    assert.deepStrictEqual(wide.rows, [['1', '2', '2', '=SUM(C1:C2)'], ['3', '4', '…', '10']]);
    // a row of cells each of which asks for the one before it, as long as there are; and two that ask for each other
    const chain = Array.from({ length: 6000 }, (_, i) => [i ? { f: `A${i}+1` } : 1]), long = await see({ Sums: [[{ f: 'A6001*2' }], ...chain.map(([x], i) => [x.f ? { f: `A${i + 1}+1` } : x])] });
    assert.strictEqual(long.rows[0][0], '12000');
    const round = await see({ Sums: [[{ f: 'B1+1' }, { f: 'A1+1' }, { f: 'A1+1' }, { f: '1+1' }]] });
    assert.deepStrictEqual(round.rows, [['=B1+1', '=A1+1', '=A1+1', '2']]);
    // (after every 30 ms of it the page goes on for a moment, also where nothing can be worked out. By a clock that goes on by
    // one each time it is asked)
    const w = o.p.world, later = w.setTimeout, now = o.run('Date.now');
    let rests = 0;
    w.setTimeout = (f, ms) => { if (!ms) rests++; return later(f, ms); }; o.run('{ let t = 0; Date.now = () => ++t; }');
    for (const f of [i => `UNHEARD(${i})`, i => `A${i + 1}/0`, i => `SUM(1,${i})`]) {
      rests = 0;
      const { rows } = await see({ Sums: Array.from({ length: 390 }, (_, i) => [i, { f: f(i) }]) });
      assert(rests > 9 && rows.length === 390, `${f(1)}: ${rests} rests`);
    }
    o.run('was => { Date.now = was; }')(now); w.setTimeout = later;
    // a library that works nothing out writes 0 for each, and that they are to be worked out; without that a 0 is a 0
    const zeros = [[2, 3, { f: 'A1*B1', v: 0 }, { f: 'A1-2', v: 0 }, { f: 'UNHEARD(A1)', v: 0 }, { f: 'A1+B1', v: 5 }, { f: 'IF(A1=2,"yes","no")', v: 'yes', t: 'str' }]];
    assert.deepStrictEqual((await see({ Sums: zeros }, { and: { calc: '<calcPr calcId="124519" fullCalcOnLoad="1"/>' } })).rows, [['2', '3', '6', '0', '=UNHEARD(A1)', '5', 'yes']]);
    assert.deepStrictEqual((await see({ Sums: zeros })).rows, [['2', '3', '0', '0', '0', '5', 'yes']]);
    // days by the epoch of the workbook
    const days = await see({ Sums: [[{ v: 1, s: 1 }, { f: 'YEAR(A1)' }, { f: 'DATE(2026,1,1)', s: 1 }, { f: 'DAY(A1)' }, { xml: '<c r="E1" t="d" s="1"><v>2026-01-01</v></c>' }, { f: 'E1-C1' }]] }, { wb: '<workbookPr date1904="1"/>' });
    assert.deepStrictEqual(days.rows, [['1904/1/2', '1904', '2026/1/1', '2', '2026/1/1', '0']]);
    // (a day written as one, by the clock it names, whichever that is; and what is no day stays the word it is)
    const written = ['2026-01-01', '2026-01-01T06:00:00', '2026-01-01T06:00:00Z', '2026-01-01T06:00:00.000+09:00', 'soon'], clocks = [written.map((x, i) => ({ xml: `<c r="${name(i, 0)}" t="d"><v>${x}</v></c>` })), ['A', 'B', 'C', 'D'].map(k => ({ f: `TEXT(${k}1,"yyyy-mm-dd hh:mm")` }))];
    for (const wb of ['', '<workbookPr date1904="1"/>']) assert.deepStrictEqual((await see({ Sums: clocks }, { wb })).rows.map((r, i) => (i ? r.slice(0, 4) : r[4])), ['soon', ['2026-01-01 00:00', ...Array(3).fill('2026-01-01 06:00')]]);
    // (the first days there are, which are counted by one too few; and days that there are not)
    for (const [day, want] of [['1900-01-01', '1900-01-01 1'], ['1900-02-27T12:00:00Z', '1900-02-27 58.5'], ['1900-03-01', '1900-03-01 61'], ['2026-02-29', null], ['2026-02-29T01:00:00Z', null], ['2026-13-01', null], ['1899-12-31', null], ['2026-01-01T25:30:00', null]]) {
      const { rows } = await see({ Sums: [[{ xml: `<c r="A1" t="d"><v>${day}</v></c>` }, { f: 'TEXT(A1,"yyyy-mm-dd")&" "&(A1+0)' }]] });
      assert.deepStrictEqual(want ? rows[0][1] : rows[0][0], want || day, day);
    }
    // what is merged, where some of its rows and columns are put away: the first of them in sight has its words
    const cell = (r, x) => `<c r="${r}"><v>${x}</v></c>`, put = `<cols><col min="1" max="1" hidden="1"/></cols><sheetData><row r="1" hidden="1">${cell('A1', 10)}${cell('D1', 1)}</row><row r="2">${cell('D2', 2)}</row><row r="3" hidden="1">${cell('D3', 3)}</row><row r="4">${cell('D4', 4)}</row><row r="5">${cell('B5', 5)}${cell('D5', 5)}</row></sheetData><mergeCells><mergeCell ref="A1:C4"/><mergeCell ref="A5:A6"/></mergeCells>`;
    assert.deepStrictEqual((await see({ Sums: put })).el.querySelectorAll('tbody tr').map(r => r.cells.map(c => [c.textContent, c.attrs.colspan, c.attrs.rowspan].filter(Boolean).join('x'))), [['2', '10x2x2', '2'], ['4', '4'], ['5', '5', '', '5']]);
    // more columns than are drawn: it says so, and they count
    const far = Array.from({ length: 401 }, (_, i) => cell(`${i < 26 ? '' : String.fromCharCode(64 + Math.floor(i / 26))}${String.fromCharCode(65 + i % 26)}1`, i ? 1 : 0)).join('').replace(cell('A1', 0), '<c r="A1"><f>SUM(B1:OK1)</f></c>');
    const over = (await see({ Sums: `<sheetData><row r="1">${far}</row></sheetData>` })).el;
    assert.deepStrictEqual([texts(over, '.hint'), over.querySelectorAll('tbody td').length, say(over.querySelectorAll('tbody td')[0])], [['这张表有 401 列，这里显示前 400 列。'], 400, '400']);
  },
  // Slides: the words where the layout puts them, their looks from the master, lists, links, a table, a group, a picture, a
  // chart, what was noted; and one that cannot be read, which says so and leaves the others as they are
  async slides() {
    const o = start(), xfrm = (x, y, w, h, more = '') => `<a:xfrm><a:off x="${x * 9525}" y="${y * 9525}"/><a:ext cx="${w * 9525}" cy="${h * 9525}"/>${more}</a:xfrm>`, sp = (n, ph, pr, body) => `<p:sp><p:nvSpPr><p:cNvPr id="${n}" name="s${n}"/><p:cNvSpPr/><p:nvPr>${ph}</p:nvPr></p:nvSpPr><p:spPr>${pr}</p:spPr>${body ? `<p:txBody><a:bodyPr/><a:lstStyle/>${body}</p:txBody>` : ''}</p:sp>`, r = (t, pr = '<a:rPr/>') => `<a:r>${pr}<a:t>${t}</a:t></a:r>`;
    const list = `<a:p><a:pPr marL="342900" indent="-342900"><a:buChar char="•"/></a:pPr>${r(`first ${X}`)}</a:p><a:p><a:pPr><a:buFont typeface="+mj-lt"/><a:buAutoNum type="arabicPeriod"/></a:pPr>${r('one')}</a:p><a:p><a:pPr><a:buAutoNum type="arabicPeriod"/></a:pPr>${r('two')}</a:p><a:p>${r('out', '<a:rPr><a:hlinkClick r:id="rId3"/></a:rPr>')}${r('no way out', '<a:rPr><a:hlinkClick r:id="rId4"/></a:rPr>')}</a:p>`;
    const cell = (t, pr = '') => `<a:tc><a:txBody><a:bodyPr/><a:p>${r(t)}</a:p></a:txBody><a:tcPr${pr}/></a:tc>`;
    const table = `<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id="6" name="t"/><p:nvPr/></p:nvGraphicFramePr><p:xfrm><a:off x="0" y="3810000"/><a:ext cx="3810000" cy="952500"/></p:xfrm><a:graphic><a:graphicData><a:tbl><a:tblPr firstRow="1"/><a:tblGrid><a:gridCol w="1905000"/><a:gridCol w="1905000"/></a:tblGrid><a:tr h="476250">${cell(`head ${X}`)}${cell('B')}</a:tr><a:tr h="476250">${cell('a')}${cell('b')}</a:tr></a:tbl></a:graphicData></a:graphic></p:graphicFrame>`;
    const group = `<p:grpSp><p:nvGrpSpPr><p:cNvPr id="7" name="g"/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr>${xfrm(100, 100, 200, 100, '<a:chOff x="0" y="0"/><a:chExt cx="952500" cy="952500"/>')}</p:grpSpPr>${sp(8, '', `${xfrm(50, 50, 50, 50)}<a:prstGeom prst="ellipse"/><a:solidFill><a:srgbClr val="112233"/></a:solidFill>`)}</p:grpSp>`;
    const picture = `<p:pic><p:nvPicPr><p:cNvPr id="9" name="p" descr="a dot ${X}"/><p:nvPr/></p:nvPicPr><p:blipFill><a:blip r:embed="rId5"/></p:blipFill><p:spPr>${xfrm(600, 300, 40, 40)}<a:prstGeom prst="rect"/></p:spPr></p:pic>`;
    const slide = (title, more) => `<p:sld ${DRAW}><p:cSld><p:spTree><p:nvGrpSpPr/><p:grpSpPr/>${sp(2, '<p:ph type="title"/>', '', `<a:p>${r(title, '<a:rPr b="1"/>')}</a:p>`)}${more}</p:spTree></p:cSld></p:sld>`;
    const show = {
      '_rels/.rels': rels([['rId1', 'officeDocument', 'ppt/presentation.xml']]),
      'ppt/presentation.xml': `<p:presentation ${DRAW}><p:sldIdLst><p:sldId id="256" r:id="rId1"/><p:sldId id="257" r:id="rId2"/><p:sldId id="258" r:id="rId3"/></p:sldIdLst><p:sldSz cx="9525000" cy="5357812"/></p:presentation>`,
      'ppt/_rels/presentation.xml.rels': rels([['rId1', 'slide', 'slides/slide1.xml'], ['rId2', 'slide', 'slides/slide2.xml'], ['rId3', 'slide', 'slides/slide3.xml']]),
      'ppt/slides/slide1.xml': slide(`The title ${X}`, sp(3, '<p:ph idx="1"/>', xfrm(50, 150, 500, 200), list) + table + group + picture + sp(10, '', `${xfrm(0, 0, 10, 10)}<a:prstGeom prst="rect"/>`, '').replace('<p:cNvPr id="10"', '<p:cNvPr hidden="1" id="10"')),
      'ppt/slides/_rels/slide1.xml.rels': rels([['rId1', 'slideLayout', '../slideLayouts/slideLayout1.xml'], ['rId2', 'notesSlide', '../notesSlides/notesSlide1.xml'], ['rId3', 'hyperlink', `https://written.example/?q=${X}`, true], ['rId4', 'hyperlink', 'javascript:alert(1)', true], ['rId5', 'image', '../media/dot.png']]),
      'ppt/slides/slide2.xml': '<p:sld><not whole', 'ppt/slides/slide3.xml': slide('The last', ''), 'ppt/slides/_rels/slide3.xml.rels': rels([['rId1', 'slideLayout', '../slideLayouts/slideLayout1.xml']]),
      'ppt/slideLayouts/slideLayout1.xml': `<p:sldLayout ${DRAW}><p:cSld><p:spTree>${sp(2, '<p:ph type="title"/>', xfrm(40, 30, 900, 80), `<a:p>${r('Click to edit')}</a:p>`)}${sp(5, '', `${xfrm(0, 500, 1000, 10)}<a:prstGeom prst="rect"/><a:solidFill><a:schemeClr val="accent2"/></a:solidFill>`)}</p:spTree></p:cSld></p:sldLayout>`,
      'ppt/slideLayouts/_rels/slideLayout1.xml.rels': rels([['rId1', 'slideMaster', '../slideMasters/slideMaster1.xml']]),
      'ppt/slideMasters/slideMaster1.xml': `<p:sldMaster ${DRAW}><p:cSld><p:bg><p:bgPr><a:solidFill><a:srgbClr val="F0F8FF"/></a:solidFill></p:bgPr></p:bg><p:spTree/></p:cSld><p:clrMap bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2"/><p:txStyles><p:titleStyle><a:lvl1pPr algn="ctr"><a:defRPr sz="4400"><a:solidFill><a:schemeClr val="accent1"/></a:solidFill><a:latin typeface="+mj-lt"/></a:defRPr></a:lvl1pPr></p:titleStyle><p:bodyStyle/></p:txStyles></p:sldMaster>`,
      'ppt/slideMasters/_rels/slideMaster1.xml.rels': rels([['rId1', 'theme', '../theme/theme1.xml']]), 'ppt/theme/theme1.xml': THEME, 'ppt/media/dot.png': DOT,
      'ppt/notesSlides/notesSlide1.xml': `<p:notes ${DRAW}><p:cSld><p:spTree>${sp(2, '<p:ph type="body"/>', '', `<a:p>${r(`Say it slowly ${X}`)}</a:p>`)}</p:spTree></p:cSld></p:notes>`,
    };
    const el = await o.draw('talk.pptx', zip(show)), all = el.querySelectorAll('.sho-s'), [first, second, last] = all, css = x => x.attrs.style || '';
    assert.deepStrictEqual(all.map(s => say(s.querySelector('footer')).slice(0, 5)), ['1 / 3', '2 / 3', '3 / 3']);
    const title = first.querySelectorAll('.t')[0], line = one(title, 'p'), word = one(title, 'span');
    assert.strictEqual(title.textContent, `The title ${MARK}`);
    has(css(title.closest('.a')), 'left:40.00px;top:30.00px;width:900.00px;height:80.00px'); has(css(line), 'text-align:center'); has(css(word), 'font-size:58.7px', 'font-weight:700', 'rgb(68,114,196)'.replace(/,/g, css(word).includes(', ') ? ', ' : ','));
    assert(!/[<>]/.test(css(word)), css(word));
    const lines = first.querySelectorAll('.t')[1].querySelectorAll('p');
    assert.deepStrictEqual(lines.map(p => [texts(p, 'i')[0] || '', texts(p, 'span, a').join('|')]), [['•', `first ${MARK}`], ['1.', 'one'], ['2.', 'two'], ['', 'out|no way out']]);
    assert.deepStrictEqual(first.querySelectorAll('a').map(a => [a.textContent, a.attrs.href, a.attrs.rel]), [['out', `https://written.example/?q=${MARK}`, 'noopener noreferrer']]);
    assert.deepStrictEqual(one(first, 'table').querySelectorAll('tr').map(x => x.querySelectorAll('td').map(say)), [[`head ${MARK}`, 'B'], ['a', 'b']]);
    // (a shape in a group is moved and stretched with it: 50 of 100 is 100 of 200)
    const round = first.querySelectorAll('.f').find(f => /17,\s?34,\s?51/.test(css(f)));
    has(css(round), "clip-path:path('"); has(css(round.closest('.a')), 'left:100.00px;top:50.00px;width:100.00px;height:50.00px');
    assert.deepStrictEqual([one(first, 'img').attrs.src, one(first, 'img').attrs.alt], [`data:image/png;base64,${DOT.toString('base64')}`, `a dot ${MARK}`]);
    assert.deepStrictEqual(first.querySelectorAll('.f').filter(f => /237,\s?125,\s?49/.test(css(f))).length, 1, 'what the layout itself draws, and not its words for a place');
    assert(!first.textContent.includes('Click to edit'));
    has(one(first, '.sho-sl').style.background, '240'); has(say(one(first, 'details')), `Say it slowly ${MARK}`);
    has(say(second), '没画出来'); has(say(last), 'The last');
    // (one the file names and does not hold says so: it is not an empty one. The others stand where they stood)
    delete show['ppt/slides/slide2.xml'];
    show['ppt/_rels/presentation.xml.rels'] = rels([['rId1', 'slide', 'slides/slide3.xml'], ['rId2', 'slide', 'slides/slide2.xml']]);
    const less = (await o.draw('less.pptx', zip(show))).querySelectorAll('.sho-s');
    assert.deepStrictEqual(less.map(s => [say(s.querySelector('footer')).slice(0, 5), /The last/.test(say(s)), /文件里没有这一页/.test(say(s))]), [['1 / 3', true, false], ['2 / 3', false, true], ['3 / 3', false, true]]);
  },
  // A chart of an Office file: every series of it, each in a colour of its own, and every ring of a ring
  async charts() {
    const o = start(), list = (kind, l) => `<c:${kind}><c:ptCount val="${l.length}"/>${l.map((x, i) => `<c:pt idx="${i}"><c:v>${x}</c:v></c:pt>`).join('')}</c:${kind}>`;
    const ser = (n, i, v) => `<c:ser><c:idx val="${i}"/><c:order val="${i}"/><c:tx><c:strRef>${list('strCache', [n])}</c:strRef></c:tx><c:cat><c:strRef>${list('strCache', ['North', 'South'])}</c:strRef></c:cat><c:val><c:numRef>${list('numCache', v)}</c:numRef></c:val></c:ser>`;
    const draw = async plot => {
      const frame = '<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id="2" name="c"/><p:nvPr/></p:nvGraphicFramePr><p:xfrm><a:off x="0" y="0"/><a:ext cx="7620000" cy="3810000"/></p:xfrm><a:graphic><a:graphicData><c:chart r:id="rId1"/></a:graphicData></a:graphic></p:graphicFrame>';
      return o.draw('c.pptx', zip({
        '_rels/.rels': rels([['rId1', 'officeDocument', 'ppt/presentation.xml']]), 'ppt/presentation.xml': `<p:presentation ${DRAW}><p:sldIdLst><p:sldId id="256" r:id="rId1"/></p:sldIdLst><p:sldSz cx="9525000" cy="5357812"/></p:presentation>`,
        'ppt/_rels/presentation.xml.rels': rels([['rId1', 'slide', 'slides/slide1.xml']]), 'ppt/slides/slide1.xml': `<p:sld ${DRAW}><p:cSld><p:spTree><p:nvGrpSpPr/><p:grpSpPr/>${frame}</p:spTree></p:cSld></p:sld>`,
        'ppt/slides/_rels/slide1.xml.rels': rels([['rId1', 'chart', '../charts/chart1.xml'], ['rId2', 'slideLayout', '../slideLayouts/l.xml']]), 'ppt/slideLayouts/l.xml': `<p:sldLayout ${DRAW}><p:cSld><p:spTree/></p:cSld></p:sldLayout>`, 'ppt/slideLayouts/_rels/l.xml.rels': rels([['rId1', 'slideMaster', '../slideMasters/m.xml']]),
        'ppt/slideMasters/m.xml': `<p:sldMaster ${DRAW}><p:cSld><p:spTree/></p:cSld></p:sldMaster>`, 'ppt/slideMasters/_rels/m.xml.rels': rels([['rId1', 'theme', '../theme/t.xml']]), 'ppt/theme/t.xml': THEME,
        'ppt/charts/chart1.xml': `<c:chartSpace ${DRAW}><c:chart><c:plotArea>${plot}<c:catAx/><c:valAx/></c:plotArea></c:chart></c:chartSpace>`,
      }));
    };
    const months = Array.from({ length: 13 }, (_, i) => `Month ${i + 1}`), many = await draw(`<c:barChart><c:barDir val="col"/><c:grouping val="clustered"/>${months.map((n, i) => ser(n, i, [i + 1, i + 2])).join('')}</c:barChart>`);
    const inks = many.querySelectorAll('.shc-names i').map(i => i.attrs.style || i.style.background);
    assert.deepStrictEqual([texts(many, '.shc-names span'), many.querySelectorAll('svg path').length, new Set(inks).size], [months, 26, 13]);
    const ring = await draw(`<c:doughnutChart>${ser('this year', 0, [3, 1])}${ser(`last ${X}`, 1, [1, 1])}</c:doughnutChart>`);
    assert.deepStrictEqual([texts(ring, '.sho-pie h5'), ring.querySelectorAll('.sho-pie ul').map(u => texts(u, 'li')), ring.querySelectorAll('.sho-pie path').length, ring.querySelectorAll('.sho-pie circle').length], [['this year', `last ${MARK}`], [['North375%', 'South125%'], ['North150%', 'South150%']], 4, 1]);
    // (of a round one without a hole the first alone is drawn, as Excel does)
    const round = await draw(`<c:pieChart>${ser('this year', 0, [3, 1])}${ser('last', 1, [1, 1])}</c:pieChart>`);
    assert.deepStrictEqual([round.querySelectorAll('.sho-pie h5').length, round.querySelectorAll('.sho-pie path').length], [0, 2]);
  },
  // A notebook: words, code, and what each kind of result is; its pages are shut in as those of an agent are
  async notebook() {
    const o = start(), code = (n, source, outputs) => ({ cell_type: 'code', execution_count: n, metadata: {}, source, outputs }), data = d => ({ output_type: 'execute_result', data: d, metadata: {} });
    const el = await o.draw('look.ipynb', JSON.stringify({
      nbformat: 4, metadata: { language_info: { name: 'python' } }, cells: [
        { cell_type: 'markdown', source: ['# Herons\n', `seen **often** ${MARK}\n`, '![p](attachment:dot.png)'], attachments: { 'dot.png': { 'image/png': DOT.toString('base64') } } },
        code(1, [`print("${MARK}")`], [{ output_type: 'stream', name: 'stdout', text: [`${MARK}\n`, 'done\n'] }, { output_type: 'stream', name: 'stderr', text: 'careful' }]),
        code(2, '1/0', [{ output_type: 'error', ename: 'ZeroDivisionError', evalue: 'x', traceback: [`\u001b[31mZeroDivisionError\u001b[0m ${MARK}`] }]),
        code(null, '', [data({ 'text/html': ['<table border="1"><tr><td>7</td></tr></table>', '<script>top.x = 1</script>'], 'text/plain': 'a table' }), data({ 'image/png': `${DOT.toString('base64')}\n` }), data({ 'image/png': 'x" onerror="1', 'text/plain': 'odd' }), data({ 'application/json': { [MARK]: 1 } }), data({ 'text/markdown': '*soft*' }), data({ 'text/latex': '$x^2$' }), data({ 'text/plain': `<Figure ${MARK}>` }), data({ 'application/x-unheard': 'x' })]),
        { cell_type: 'raw', source: `raw ${MARK}` },
      ],
    })), rows = el.querySelectorAll('.nc'), outs = el.querySelectorAll('.st-out');
    assert.deepStrictEqual([say(one(el, '.h1')), one(el, '.fl-md img').src, texts(el, '.nn')], ['Herons', `data:image/png;base64,${DOT.toString('base64')}`, ['[1]', '[2]', '[ ]']]);
    assert.deepStrictEqual(outs.map(x => [x.attrs.class, x.textContent]), [['st-out', `${MARK}\ndone`], ['st-out bad', 'careful'], ['st-out bad', `ZeroDivisionError ${MARK}`], ['st-out', `<Figure ${MARK}>`], ['st-out', `raw ${MARK}`]]);
    assert.strictEqual(one(outs[2], '.x-r').textContent, 'ZeroDivisionError');
    frames(o, one(rows[2], 'iframe'), '<table border="1"><tr><td>7</td></tr></table><script>top.x = 1</script>');
    assert.deepStrictEqual(rows[2].querySelectorAll('img').map(i => i.src || i.attrs.src), [`data:image/png;base64,${DOT.toString('base64')}`], 'what is no picture is not made one');
    has(rows[2].textContent, '"\\"><xss onx=\\"1\\">&": 1', 'soft');
    assert(rows[2].querySelectorAll('math').length === 1, 'a formula');
    // one of the third make, and one that is no notebook
    const old = await o.draw('old.ipynb', JSON.stringify({ nbformat: 3, metadata: {}, worksheets: [{ cells: [{ cell_type: 'heading', level: 2, source: 'Before' }, { cell_type: 'code', prompt_number: 9, input: 'x', outputs: [{ output_type: 'pyout', text: ['3'], png: DOT.toString('base64') }, { output_type: 'pyerr', ename: 'E', evalue: 'v', traceback: [] }] }] }] }));
    assert.deepStrictEqual([say(one(old, '.h2')), texts(old, '.nn'), old.querySelectorAll('img').length, texts(old, '.st-out')], ['Before', ['[9]'], 1, ['E: v']]);
    for (const words of ['{', '{"cells": 3}', 'null', '7']) await o.fails(() => o.draw('no.ipynb', words), '完整的笔记本');
    // (what could not be read is not said to be no notebook)
    const gone = o.p.run('o => new ShThing(o)')({ name: 'far.ipynb', read: async () => { throw Object.assign(new Error('it is away'), { status: 503 }); } });
    await assert.rejects(o.p.run('shLook')(o.page.make('div'), gone), e => e.message === 'it is away' && e.status === 503);
    // every result that is there, whatever it is worth; and all of what was printed, a part at a time
    const long = `${'a line of figures\n'.repeat(20000)}Total 7`, all = await o.draw('all.ipynb', JSON.stringify({ metadata: {}, cells: [
      code(1, 'x', [0, false, null, '', 42].map(v => data({ 'application/json': v, 'text/plain': 'not this' }))), code(2, 'y', [{ output_type: 'stream', name: 'stdout', text: long }]),
      ...Array.from({ length: 1100 }, (_, i) => ({ cell_type: 'markdown', source: `cell ${i + 1}` })),
    ] })), printed = () => one(all.querySelectorAll('.nc')[1], '.st-out').textContent;
    assert.deepStrictEqual(all.querySelectorAll('.nc')[0].querySelectorAll('.no').map(say), ['0', 'false', 'null', '""', '42']);
    assert(printed().endsWith('a line of figures\n') && printed().length <= 200000 && !printed().includes('Total'));
    has(say(one(all.querySelectorAll('.nc')[1], '.sho-more')), `后面还有 ${(long.length - printed().length).toLocaleString()} 个字符`);
    one(all.querySelectorAll('.nc')[1], '.sho-more').onclick();
    assert.deepStrictEqual([printed() === long, all.querySelectorAll('.nc')[1].querySelectorAll('.sho-more').length], [true, 0]);
    // (one line longer than any part of it that is shown at once, behind a short one: it goes on, press by press)
    const bar = `start\n${'#'.repeat(5000000)}\nend`, seen = await o.draw('bar.ipynb', JSON.stringify({ metadata: {}, cells: [code(1, 'x', [{ output_type: 'stream', name: 'stdout', text: bar }])] })), parts = [];
    for (;;) { parts.push(one(seen, '.st-out').textContent.length); const b = seen.querySelectorAll('.sho-more')[0]; if (!b || parts.length > 5) break; b.onclick(); }
    assert.deepStrictEqual([parts, one(seen, '.st-out').textContent === bar], [[200000, 2200000, bar.length], true]);
    const cells = () => all.querySelectorAll('.ns').map(say), next = () => one(all, '.sho-more');
    assert.deepStrictEqual([cells().length, say(next())], [498, '再显示 500 格（共 1,102 格）']);
    next().onclick(); await o.quiet(); next().onclick(); await o.quiet();
    assert.deepStrictEqual([cells().length, cells().pop(), all.querySelectorAll('.sho-more').length], [1100, 'cell 1100', 0]);
    // what its words name lies beside it
    for (const n of ['fig.png', 'g.png']) o.answers[`/api/shown?kept=s1&seg=1&n=3&path=dir%2F${n}&beside=dir%2Fnote.ipynb`] = { body: DOT };
    const near = await o.draw('note.ipynb', JSON.stringify({ metadata: {}, cells: [{ cell_type: 'markdown', source: '![f](./fig.png) [sum](summary.md)' }, code(1, 'x', [data({ 'text/markdown': '![g](g.png)' })])] }), { from: 'said:s1:1:3', path: 'dir/note.ipynb' });
    assert.deepStrictEqual(near.querySelectorAll('x-show').map(x => x.shIt.url()), ['fig.png', 'g.png'].map(n => `/api/shown?kept=s1&seg=1&n=3&path=dir%2F${n}&beside=dir%2Fnote.ipynb`));
    assert.strictEqual(o.run('shBeside')(one(near, 'a.mf'), one(near, 'a.mf').dataset.f).path, 'dir/summary.md');
  },
  // An archive as a list, whose files open as any file does, one beside another; and one that holds a single file
  async lists() {
    const o = start(), names = el => el.querySelectorAll('.sho-z button b').map(b => b.textContent), page = '<link rel="stylesheet" href="look.css"><p>within</p>';
    const el = await o.draw('all.zip', zip({ 'b/page.html': page, 'b/look.css': 'p{color:red}', [`b/${MARK.replace('/', '')}.txt`]: `its words ${MARK}`, '__MACOSX/b/._page.html': 'x', 'b/': '', 'a10.txt': 'ten', 'a9.txt': 'nine', 'c/deep/x.md': '# Deep', 'lock.txt': ['x', { flags: 1 }] }));
    assert.deepStrictEqual([names(el), texts(el, 'h4')], [['a9.txt', 'a10.txt', 'lock.txt', `${MARK}.txt`, 'look.css', 'page.html', 'x.md'], ['b', 'c / deep']]);
    const go = async n => { await o.press(el.querySelectorAll('.sho-z button').find(b => b.querySelector('b').textContent === n)); return o.all('#shv')[0]; };
    let v = await go(`${MARK}.txt`);
    assert.deepStrictEqual([say(one(v, '.shv-n b')), one(v, '#shvB pre').textContent], [`${MARK}.txt`, `its words ${MARK}`]);
    v = await go('page.html');
    const inner = frames(o, one(v, '#shvB iframe'), '<p>within</p>');
    assert.deepStrictEqual([/href="look\.css"/.test(inner), Buffer.from(/href="data:text\/css;base64,([^"]*)"/.exec(inner)[1], 'base64').toString()], [false, 'p{color:red}'], 'what lies beside it in the archive is put into it');
    o.clean();
    has(say(one(await go('lock.txt'), '#shvB')), '它加了密码');
    // two of one name are two; what one names beside it is the last of that name
    const kept = el.querySelectorAll('.sho-z').length, open_ = async (from, i) => { await o.press(from.querySelectorAll('.sho-z button')[i]); return one(o.body, '#shv'); };
    const twice = await o.draw('two.zip', zip([['note.md', '![d](d.png)'], ['stats.txt', 'Revenue 10'], ['stats.txt', 'Revenue 20'], ['d.png', 'not this'], ['d.png', DOT]]));
    assert.deepStrictEqual([kept, twice.querySelectorAll('.sho-z button').map(b => [b.querySelector('b').textContent, texts(b, 'em').join()])], [1, [['d.png', '同名的第 1 个'], ['d.png', '同名的第 2 个'], ['note.md', ''], ['stats.txt', '同名的第 1 个'], ['stats.txt', '同名的第 2 个']]]);
    assert.deepStrictEqual([say(one(await open_(twice, 3), '#shvB')), say(one(await open_(twice, 4), '#shvB'))], ['Revenue 10', 'Revenue 20']);
    const pic = one(one(await open_(twice, 2), '#shvB'), 'x-show').shIt;
    assert(Buffer.from(await pic.bytes()).equals(DOT));
    // an archive within one, and what a text in that one names beside it
    const outer = await o.draw('outer.zip', zip({ 'inner.zip': zip({ 'docs/info.md': '![bird](bird.png)\n\n[table](table.csv)', 'docs/bird.png': DOT, 'docs/table.csv': 'a,b\n1,2' }) }));
    v = await open_(outer, 0);
    v = await open_(one(v, '#shvB'), 1);
    assert.deepStrictEqual([say(one(v, '.shv-n b')), Buffer.from(await one(v, '#shvB x-show').shIt.bytes()).equals(DOT)], ['info.md', true]);
    await o.press(one(v, '#shvB a.mf'));
    assert.strictEqual(o.run('SHOW').one.name, 'table.csv');
    // (a name too long for its place is said before it, in either of two ways)
    const long = `${'long/'.repeat(30)}name.txt`, t = tar([['./one.txt', 'one'], ['././@LongLink', `${long}\0`, { type: 'L' }], ['cut short', 'by the first way'], ['pax', `${(`x path=${long}2\n`).length + 1} path=${long}2\n`, { type: 'x' }], ['cut short', 'by the second'], ['three.txt', '3', { pre: 'before/it' }], ['folder/', '', { type: '5' }], ['link', '', { type: '2' }]]);
    for (const [name, data] of [['all.tar', t], ['all.tar.gz', zlib.gzipSync(t)], ['all.tgz', zlib.gzipSync(t)]]) {
      const x = await o.draw(name, data);
      assert.deepStrictEqual([names(x), texts(x, 'h4')], [['one.txt', 'three.txt', 'name.txt', 'name.txt2'], ['before / it', long.split('/').slice(0, -1).join(' / ')]], name);
    }
    // one cut short: what was there before the cut is given out, what was cut is not, and it is said
    const cut = await o.draw('cut.tar', tar([['whole.txt', 'whole'], ['data.txt', 'total 1000\nnet 900']]).subarray(0, 1024 + 512 + 9));
    assert.deepStrictEqual([texts(cut, '.hint'), names(cut)], [['这个压缩包不完整：有一部分读不出来，下面是读得到的。'], ['data.txt', 'whole.txt']]);
    has(say(one(await open_(cut, 0), '#shvB')), '不可信'); assert.strictEqual(say(one(await open_(cut, 1), '#shvB')), 'whole');
    const odd = Buffer.from(t); odd[0] = 65;  // (a head that is not as it was written: it and what it heads are passed over)
    const rest = await o.draw('odd.tar', odd);
    assert.deepStrictEqual([texts(rest, '.hint').length, names(rest).includes('three.txt')], [1, true]);
    const single = await o.draw('words.txt.gz', zlib.gzipSync(`alone ${MARK}`));
    assert.strictEqual(one(single, 'pre').textContent, `alone ${MARK}`);
    assert.strictEqual(say(await o.draw('none.zip', zip({}))), '里面是空的。');
    await o.fails(() => o.draw('x.zip', 'not an archive'), '打不开');
    // more files than are shown at once
    const many = await o.draw('many.zip', zip(Object.fromEntries(Array.from({ length: 520 }, (_, i) => [`f${i}.txt`, ['x', { how: 0 }]]))));
    assert.strictEqual(names(many).length, 500);
    await o.press(one(many, '.sho-more'));
    assert.deepStrictEqual([names(many).length, many.querySelectorAll('.sho-more').length], [520, 0]);
  },
  // Word's files are drawn by a library in a frame in which nothing runs; where it cannot, the words at least
  async words() {
    const o = start(), w = o.p.world, W = 'xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"', asked = [];
    w.docx = { renderAsync: async (bytes, ...more) => { asked.push(more[2]); throw new Error('it cannot'); } };
    w.document.head.appendChild = el => { if (/docx/.test(el.src || '')) { setImmediate(() => el.onload && el.onload()); return; } if (el.src) o.p.load('web/' + el.src); setImmediate(() => el.onload && el.onload()); };
    const El = Object.getPrototypeOf(o.page.body);
    Object.defineProperty(El, 'contentDocument', { get: () => ({ getElementById: () => null }), configurable: true });
    const doc = zip({ '_rels/.rels': rels([['rId1', 'officeDocument', 'word/document.xml']]), 'word/document.xml': `<w:document ${W}><w:body><w:p><w:r><w:t>First ${X}</w:t></w:r><w:r><w:tab/><w:t xml:space="preserve"> and on</w:t></w:r></w:p><w:p><w:r><w:t>Second</w:t><w:br/><w:t>line</w:t></w:r></w:p></w:body></w:document>` });
    const seen = [], append = El.appendChild;
    El.appendChild = function (x) { if (x.tagName === 'IFRAME') { seen.push(x); setImmediate(() => x.onload && x.onload()); } return append.call(this, x); };
    const el = await o.draw('note.docx', doc);
    El.appendChild = append;
    assert.deepStrictEqual([one(el, '.sho-t').textContent, el.querySelectorAll('iframe').length], [`First ${MARK}\t and on\nSecond\nline`, 0]);
    has(say(el), '排版画不出来');
    const f = seen[0];
    assert.deepStrictEqual([f.attrs.sandbox, asked[0].renderAltChunks], ['allow-same-origin allow-popups allow-popups-to-escape-sandbox', false]);
    has(f.srcdoc, "default-src 'none'", 'img-src data: blob:', "form-action 'none'");
    assert(!/script-src|connect-src/.test(f.srcdoc));
  },
};

run(SCENES);
