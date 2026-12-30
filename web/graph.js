// Drawings made of words and of figures: Mermaid's diagrams, and the charts an agent asks for by a tool
// (docs/design/briefs/75).
'use strict';

// (colours for those who take them only as figures: a mark's own, or two of them mixed, P of the first)
const shgHex = c => { const m = /^#([\da-f]{3,8})$/i.exec(String(c).trim()), h = m && (m[1].length < 6 ? [...m[1]].map(x => x + x).join('') : m[1]); return h ? [0, 2, 4].map(i => parseInt(h.slice(i, i + 2), 16)) : [128, 128, 128]; };
const shgMix = (a, b, p) => { const x = shgHex(a), y = shgHex(b); return '#' + x.map((v, i) => Math.round(v * p + y[i] * (1 - p)).toString(16).padStart(2, '0')).join(''); };
const shgTokens = () => { const at = getComputedStyle(document.documentElement); return k => at.getPropertyValue(k).trim(); };

// ---------- Mermaid ----------
// The library is given words nobody has read, and is large. It works in a frame of its own that reaches nothing, brought up
// when the first diagram asks for it and let go a while after the last; what it gives back is shown as a picture, in which
// nothing runs.
const SHG = { up: null, el: null, jobs: new Map(), n: 0, made: new Map(), rest: 0 };
const SHG_IN = `let code;addEventListener('message',async e=>{if(e.source!==parent)return;const m=e.data;
if(m.code){const s=document.createElement('script');s.textContent=m.code;document.head.appendChild(s);parent.postMessage({shg:0,up:typeof mermaid},'*');return}
try{mermaid.initialize(m.set);const r=await mermaid.render('d'+m.n,m.text);document.getElementById('d'+m.n)?.remove();parent.postMessage({shg:m.n,svg:r.svg},'*')}
catch(x){document.querySelectorAll('body>*:not(script)').forEach(n=>n.remove());parent.postMessage({shg:m.n,bad:String((x&&x.message)||x)},'*')}});`;
function shgDown() { clearTimeout(SHG.rest); if (SHG.el) SHG.el.remove(); SHG.el = SHG.up = null; for (const j of SHG.jobs.values()) j.bad(new Error(tt('画得太久，停下了', 'It took too long and was stopped'))); SHG.jobs.clear(); }
function shgUp() {
  clearTimeout(SHG.rest);
  if (SHG.up) return SHG.up;
  return (SHG.up = (async () => {
    const r = await fetch('vendor/mermaid.min.js');
    if (!r.ok) throw new Error(tt('没连上服务', 'The service could not be reached'));
    const code = await r.text(), el = (SHG.el = document.createElement('iframe'));
    el.className = 'shg-in'; el.setAttribute('sandbox', 'allow-scripts'); el.setAttribute('aria-hidden', 'true'); el.tabIndex = -1;
    el.srcdoc = `<!doctype html><meta charset="utf-8"><meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data:"><body><script>${SHG_IN}</script>`;
    document.body.appendChild(el);
    await new Promise(ok => el.addEventListener('load', ok, { once: true }));
    await new Promise((ok, bad) => { SHG.jobs.set(0, { ok, bad }); el.contentWindow.postMessage({ code }, '*'); });
  })().catch(e => { shgDown(); throw e; }));
}
window.addEventListener('message', e => {
  if (!SHG.el || e.source !== SHG.el.contentWindow || !e.data || typeof e.data.shg !== 'number') return;
  const j = SHG.jobs.get(e.data.shg);
  SHG.jobs.delete(e.data.shg);
  if (!j) return;
  if (typeof e.data.svg === 'string') j.ok(e.data.svg); else if (e.data.shg === 0 && e.data.up !== 'undefined') j.ok(); else j.bad(new Error(e.data.bad || '?'));
});
// (its colours are the page's: quiet boxes, ink for words, and the series' colours, thinned, where it tells things apart)
function shgLook() {
  const t = shgTokens(), ink = t('--ink'), panel = t('--panel'), soft = shgMix(ink, panel, .055), line = shgMix(ink, panel, .34), edge = shgMix(ink, panel, .52), font = '-apple-system, "PingFang SC", "Helvetica Neue", "Noto Sans CJK SC", sans-serif';
  const s = [1, 2, 3, 4, 5, 6, 7, 8].map(i => shgMix(t(`--s${i}`), panel, .26)), full = [1, 2, 3, 4, 5, 6, 7, 8].map(i => shgMix(t(`--s${i}`), panel, .62)), each = (name, all, n) => Object.fromEntries(Array.from({ length: n }, (_, i) => [`${name}${i}`, all[i % 8]]));
  const v = { darkMode: shfDark(), background: panel, fontFamily: font, fontSize: '14px', primaryColor: soft, primaryTextColor: ink, primaryBorderColor: line, secondaryColor: s[0], secondaryTextColor: ink, secondaryBorderColor: line, tertiaryColor: shgMix(ink, panel, .03), tertiaryTextColor: ink, tertiaryBorderColor: line,
    lineColor: edge, textColor: ink, mainBkg: soft, nodeBorder: line, clusterBkg: shgMix(ink, panel, .025), clusterBorder: shgMix(ink, panel, .2), edgeLabelBackground: panel, titleColor: ink, nodeTextColor: ink,
    actorBkg: soft, actorBorder: line, actorTextColor: ink, actorLineColor: shgMix(ink, panel, .22), signalColor: edge, signalTextColor: ink, labelBoxBkgColor: soft, labelBoxBorderColor: line, labelTextColor: ink, loopTextColor: ink, noteBkgColor: s[3], noteTextColor: ink, noteBorderColor: full[3], activationBkgColor: shgMix(ink, panel, .12), activationBorderColor: line, sequenceNumberColor: panel,
    sectionBkgColor: shgMix(ink, panel, .035), altSectionBkgColor: panel, sectionBkgColor2: shgMix(ink, panel, .035), taskBkgColor: full[0], taskBorderColor: full[0], taskTextColor: ink, taskTextOutsideColor: ink, taskTextLightColor: ink, taskTextDarkColor: ink, activeTaskBkgColor: s[0], activeTaskBorderColor: full[0], doneTaskBkgColor: shgMix(ink, panel, .14), doneTaskBorderColor: line, critBkgColor: s[7], critBorderColor: full[7], gridColor: shgMix(ink, panel, .12), todayLineColor: t('--bad'),
    ...each('pie', [full[7], ...full.slice(0, 7)], 13), pieStrokeColor: panel, pieOuterStrokeColor: panel, pieStrokeWidth: '2px', pieOuterStrokeWidth: '0px', pieOpacity: '1', pieTitleTextColor: ink, pieSectionTextColor: ink, pieLegendTextColor: ink,
    ...each('cScale', s, 12), ...each('cScaleLabel', Array(8).fill(ink), 12), ...each('cScaleInv', full, 12), ...each('git', full, 8), ...each('gitBranchLabel', Array(8).fill(ink), 8), ...each('gitInv', s, 8), commitLabelColor: ink, commitLabelBackground: soft, tagLabelColor: ink, tagLabelBackground: soft, tagLabelBorder: line,
    ...each('fillType', s, 8), quadrant1Fill: s[0], quadrant2Fill: s[2], quadrant3Fill: soft, quadrant4Fill: s[3], quadrantPointFill: t('--s1'), quadrantPointTextFill: ink, quadrantTitleFill: ink, xyChart: { backgroundColor: panel, titleColor: ink, xAxisLabelColor: ink, yAxisLabelColor: ink, xAxisLineColor: line, yAxisLineColor: line, xAxisTickColor: line, yAxisTickColor: line, xAxisTitleColor: ink, yAxisTitleColor: ink, plotColorPalette: [1, 2, 3, 4, 5, 6, 7, 8].map(i => t(`--s${i}`)).join(', ') } };
  const own = Object.fromEntries(['flowchart', 'sequence', 'gantt', 'journey', 'timeline', 'class', 'state', 'er', 'pie', 'quadrantChart', 'xyChart', 'requirement', 'mindmap', 'gitGraph', 'c4', 'sankey', 'block', 'radar', 'packet', 'architecture', 'kanban', 'treemap'].map(k => [k, { useMaxWidth: false, ...(['flowchart', 'class', 'state'].includes(k) ? { htmlLabels: false } : {}) }]));
  return { startOnLoad: false, securityLevel: 'strict', suppressErrorRendering: true, htmlLabels: false, theme: 'base', themeVariables: v, fontFamily: font, maxTextSize: 200000, maxEdges: 3000, ...own };
}
async function shgSvg(text) {
  const set = shgLook(), key = `${shgTokens()('--ink')}${shgTokens()('--panel')}${text}`, had = SHG.made.get(key);
  if (had) return had;
  await shgUp();
  const n = ++SHG.n, late = setTimeout(shgDown, 20000);
  try {
    const svg = await new Promise((ok, bad) => { SHG.jobs.set(n, { ok, bad }); SHG.el.contentWindow.postMessage({ n, text, set }, '*'); });
    const box = /viewBox="([-\d.\s]+)"/.exec(svg), [, , w, h] = box ? box[1].trim().split(/\s+/).map(Number) : [];
    // (as large as it was drawn: a picture that says "all the width there is" has no size of its own)
    const out = w && h ? svg.replace(/^<svg([^>]*)>/, (all, a) => `<svg${a.replace(/\s(?:width|height)="[^"]*"/g, '').replace(/max-width:[^;"]*;?/, '')} width="${Math.ceil(w)}" height="${Math.ceil(h)}">`) : svg;
    SHG.made.set(key, out);
    if (SHG.made.size > 80) SHG.made.delete(SHG.made.keys().next().value);
    return out;
  } finally { clearTimeout(late); clearTimeout(SHG.rest); if (!SHG.jobs.size) SHG.rest = setTimeout(shgDown, 90000); }
}
const SHG_NAMES = { flowchart: ['流程图', 'Flowchart'], graph: ['流程图', 'Flowchart'], sequencediagram: ['时序图', 'Sequence diagram'], classdiagram: ['类图', 'Class diagram'], statediagram: ['状态图', 'State diagram'], erdiagram: ['实体关系图', 'Entities and relations'], gantt: ['甘特图', 'Gantt chart'], pie: ['饼图', 'Pie chart'], mindmap: ['思维导图', 'Mind map'], timeline: ['时间线', 'Timeline'], journey: ['旅程图', 'Journey'], gitgraph: ['分支图', 'Git graph'], quadrantchart: ['四象限图', 'Quadrant chart'], xychart: ['图表', 'Chart'], sankey: ['流量图', 'Sankey diagram'] };
const shgKind = text => { const w = (/^\s*([A-Za-z]+)/m.exec(String(text).replace(/^\s*---\n[\s\S]*?\n---\n/, '').replace(/%%[^\n]*/g, '')) || [])[1] || ''; return SHG_NAMES[w.toLowerCase()] || ['图', 'Diagram']; };
shKind({
  id: 'mermaid', name: ['图', 'Diagram'], fence: ['mermaid', 'mmd'], ext: ['mmd', 'mermaid'], sign: SHI.flow, both: true, lang: 'plaintext', theme: true,
  async draw(el, it) {
    const svg = await shgSvg(it.raw);
    it.name = it.name || tt(...shgKind(it.raw));
    shOpens(await shSvg(shBox(el, { bare: true, sign: SHI.flow, name: it.name, acts: ['copy', 'source', 'open'] }), svg));
  },
  async view(el, it) { await shSvg(el, await shgSvg(it.raw !== null ? it.raw : await it.text()), true); },
  save: async it => ({ name: `${it.name || 'diagram'}.svg`, bytes: await shgSvg(it.raw !== null ? it.raw : await it.text()), type: 'image/svg+xml' }),
});

// ---------- charts ----------
// (a chart as an agent's tool is given it: DATA as records, or as a table in words; X, the column along the bottom; Y, those
// that are measured; BY, those that tell one line from another. What is not said is worked out from the table; a column that
// is asked for and not there is said, and so is what is left out)
// (a number as it is written, its decimals after a point, or, where COMMA says so, after a comma. What sets its thousands apart
// stands where thousands are: 1,2,3 is no number, nor is 10.0.0.1)
const SHC_POINT = /^([-+−]?) ?[$¥€£]? ?((?:[1-9]\d{0,2}(?:,\d{2,3})*,\d{3}|[1-9]\d{0,2}(?:[ \u00a0\u202f']\d{3})+|\d+)?(?:\.\d+)?)(e[-+]?\d+)?\s?[%€]?$/i;
const SHC_COMMA = /^([-+−]?) ?[$¥€£]? ?((?:[1-9]\d{0,2}(?:\.\d{3})+|[1-9]\d{0,2}(?:[ \u00a0\u202f']\d{3})+|\d+)?(?:,\d+)?)(e[-+]?\d+)?\s?[%€]?$/i;
function shcNumber(v, comma) {
  if (typeof v !== 'string') return typeof v === 'number' ? v : NaN;
  const s = v.trim(), m = s.length < 49 && (comma ? SHC_COMMA : SHC_POINT).exec(s);
  if (!m || !m[2]) return NaN;
  return parseFloat((m[1] === '−' ? '-' : m[1]) + m[2].replace(comma ? /[.\s']/g : /[,\s']/g, '').replace(',', '.') + (m[3] || ''));
}
// (whether these write their decimals after a comma: 3,5 is no other number, nor is 1.234.567, as 3.5 and 1,234,567 are none
// with a comma. 1,234 alone may be either: thousands, but for a table that sets its cells apart by semicolons, which is done
// where the comma is taken. null: they do not agree, or cannot be told)
function shcComma(values, semicolon) {
  let yes = false, no = false, comma = false, point = false;
  for (const v of values) {
    if (typeof v !== 'string' || !/[.,]/.test(v)) continue;
    const c = Number.isFinite(shcNumber(v, true)), p = Number.isFinite(shcNumber(v));
    if (c && p) { if (v.includes(',')) comma = true; else point = true; } else if (c) yes = true; else if (p) no = true;
  }
  if (yes || no) return yes && no ? null : yes;
  return comma && point ? null : comma ? !!semicolon : point && semicolon ? null : false;
}
// (a number in a column that writes them in both ways, as it can be read in one of them only: 12,50 beside 1.50. 1,234 may be
// either there: none)
const shcEither = v => { const c = shcNumber(v, true), p = shcNumber(v); return !Number.isFinite(c) ? p : !Number.isFinite(p) || c === p ? c : NaN; };
// (figures that are a name: 011 is not 11, and one longer than a number holds would become another)
const shcName = v => typeof v === 'string' && /^\s*[-+]?(0\d|\d{16})/.test(v);
// (a time as it is written. One that names no zone is shown as it stands: it is read in the zone it is shown in, UTC or here)
function shcTime(v, utc) {
  const s = String(v).trim(), two = n => String(n).padStart(2, '0'), day = (...a) => (utc ? Date.UTC(...a) : new Date(...a).getTime());
  let m = /^(\d{4})[-/](\d{1,2})(?:[-/](\d{1,2})(?:[T ]+(\d{1,2}):(\d{2})(?::(\d{2})(\.\d{1,9})?)?\s*(Z|UTC|GMT|[-+]\d{2}(?::?\d{2})?)?)?)?$/i.exec(s);
  if (m) return Date.parse(`${m[1]}-${two(m[2])}-${two(m[3] || 1)}T${two(m[4] || 0)}:${m[5] || '00'}:${m[6] || '00'}${m[7] ? m[7].padEnd(4, '0').slice(0, 4) : ''}${!m[8] ? (utc ? 'Z' : '') : /^[zug]/i.test(m[8]) ? 'Z' : m[8].length < 4 ? m[8] + ':00' : m[8].replace(/^(.\d\d):?(\d\d)$/, '$1:$2')}`);
  if ((m = /^(\d{4})-?W(\d{2})$/i.exec(s))) return day(+m[1], 0, 4 - (new Date(Date.UTC(+m[1], 0, 4)).getUTCDay() + 6) % 7 + (m[2] - 1) * 7);  // (a week, by its Monday)
  if (/^(\d{1,2} [a-z]{3,9}\.? \d{4}|[a-z]{3,9}\.? \d{1,2}, \d{4})$/i.test(s)) return Date.parse(s.replace('.', '') + (utc ? ' UTC' : ''));
  return /^1[5-9]\d{8}$/.test(s) ? s * 1000 : /^1[5-9]\d{11}$/.test(s) ? +s : NaN;
}
function shcRows(data) {
  if (typeof data === 'string') {
    const text = data.trim();
    if (/^[[{]/.test(text)) { try { return shcRows(JSON.parse(text)); } catch (e) { /* no JSON: a table */ } }
    const lines = text.split('\n').filter(l => l.trim() && !/^[\s|:+-]+$/.test(l)), cut = l => (l.includes('|') ? l.replace(/^\s*\|/, '').replace(/\|\s*$/, '').split('|') : l.includes('\t') ? l.split('\t') : l.includes(',') ? shCsv(l + '\n', ',')[0] : l.trim().split(/\s{2,}/)).map(c => c.trim());
    const names = lines.length > 1 ? cut(lines[0]) : [];
    return lines.slice(1).map(l => Object.fromEntries(cut(l).map((c, i) => [names[i] || `#${i + 1}`, c])));
  }
  if (Array.isArray(data)) return Array.isArray(data[0]) ? data.slice(1).map(r => Object.fromEntries(r.map((c, i) => [String(data[0][i]), c]))) : data.filter(r => r && typeof r === 'object');
  if (data && typeof data === 'object') {
    if (Array.isArray(data.rows) && Array.isArray(data.columns)) return data.rows.map(r => (Array.isArray(r) ? Object.fromEntries(r.map((c, i) => [String((data.columns[i] && data.columns[i].name) || data.columns[i]), c])) : r));
    const list = Object.values(data).find(v => Array.isArray(v) && v.length && typeof v[0] === 'object');
    if (list) return shcRows(list);
    const cols = Object.entries(data).filter(([, v]) => Array.isArray(v));
    if (cols.length > 1) return cols[0][1].map((_, i) => Object.fromEntries(cols.map(([k, v]) => [k, v[i]])));
    // (a name and its figure each: as they are written, for all of them together say which mark their decimals follow)
    const pairs = Object.entries(data).filter(([, v]) => v === null || Number.isFinite(shcNumber(v)) || Number.isFinite(shcNumber(v, true)));
    if (pairs.filter(([, v]) => v !== null).length > 1) return pairs.map(([name, value]) => ({ name, value }));
  }
  return [];
}
const shcSum = a => a.reduce((x, y) => x + y, 0), shcMost = a => a.reduce((x, y) => Math.max(x, y), -Infinity), shcLeast = a => a.reduce((x, y) => Math.min(x, y), Infinity);
const SHC_JOIN = new Map([['sum', shcSum], ['mean', a => shcSum(a) / a.length], ['max', shcMost], ['min', shcLeast]]);
function shcRead(o) {
  // (white space around a cell is how its table was set, and no part of a name)
  const rows = shcRows(o.data).map(r => Object.fromEntries(Object.entries(r).map(([k, v]) => [k, typeof v === 'string' ? v.trim() : v]))), list = v => (v == null || v === '' ? [] : Array.isArray(v) ? v.map(String) : [String(v)]), none = () => new Error(tt('里面没有可以画的数字', 'There are no figures in it to draw'));
  if (!rows.length) throw none();
  const cols = [...new Set(rows.flatMap(r => Object.keys(r)))], utc = o.zone !== 'local', low = c => c.trim().toLowerCase(), there = v => v != null && v !== '', is = (c, test) => { const v = rows.map(r => r[c]).filter(there); return v.length > 0 && v.filter(test).length >= v.length * .8; };
  const asked = v => list(v).map(c => { const k = cols.includes(c) ? c : cols.find(k => low(k) === low(c)); if (k === undefined) throw new Error(tt(`表里没有「${c}」这一列，有的是：${cols.slice(0, 12).join('、')}`, `The table has no column “${c}”. It has: ${cols.slice(0, 12).join(', ')}`)); return k; });
  // (figures with the unit written behind each of them, one and the same; and whether a column writes them with a comma)
  const wrote = v => Number.isFinite(shcNumber(v)) || Number.isFinite(shcNumber(v, true)), tail = c => { const all = is(c, wrote) ? [] : [...new Set(rows.map(r => r[c]).filter(there).map(v => (/^[-+−]?[\d.,]*\d ?([a-zµμ°][\w/%°µμ]{0,7})$/i.exec(String(v).trim()) || [])[1]))]; return all.length === 1 ? all[0] : undefined; };
  const units = new Map(cols.map(c => [c, tail(c)])), bare = (v, c) => (units.get(c) && there(v) ? String(v).trim().slice(0, -units.get(c).length) : v), comma = new Map(cols.map(c => [c, shcComma(rows.map(r => bare(r[c], c)))]));
  const time_ = c => rows.every(r => Number.isFinite(shcTime(r[c], utc))), fig = (v, c) => (comma.get(c) === null ? shcEither(v) : shcNumber(v, comma.get(c))), figure = (r, c) => fig(bare(r[c], c), c);
  // (a column in which any is a name, 001 beside 12, is one of names)
  const num = c => is(c, comma.get(c) === null ? wrote : v => Number.isFinite(fig(v, c))) && !rows.some(r => shcName(r[c]));
  // (along the bottom, where it is not said: no column that is to be measured; where there is no other, the rows by their number)
  const by = asked(o.by), y = asked(o.y), free = cols.filter(c => !by.includes(c) && !y.includes(c));
  let x = asked(o.x)[0] ?? free.find(time_) ?? free.find(c => !num(c)) ?? free[0] ?? cols.find(c => !y.includes(c));
  if (x === undefined) { x = '#'; while (cols.includes(x)) x += '#'; rows.forEach((r, i) => { r[x] = i + 1; }); units.set(x, undefined); comma.set(x, false); }
  const ys = y.length ? y : cols.filter(c => c !== x && !by.includes(c) && num(c));
  const either = ys.filter(c => comma.get(c) === null).flatMap(c => rows.map(r => bare(r[c], c)).filter(v => Number.isFinite(shcNumber(v)) && Number.isNaN(shcEither(v)))), these = either.slice(0, 3);
  if (!ys.some(c => rows.some(r => Number.isFinite(figure(r, c))))) throw either.length ? new Error(tt(`看不出逗号和点哪个是小数点（${these.join('、')}），没法画`, `Which mark their decimals follow cannot be told (${these.join('; ')})`)) : none();
  const time = time_(x), number = !time && !['bars', 'share'].includes(o.form) && rows.every(r => Number.isFinite(fig(r[x], x)) && !shcName(r[x]));
  const written = new Map(), series = new Map();
  for (const r of rows) for (const c of ys) {
    const v = figure(r, c), key = time ? shcTime(r[x], utc) : number ? fig(r[x], x) : String(r[x] ?? ''), name = [...by.map(b => String(r[b] ?? '')), ...(ys.length > 1 || !by.length ? [c] : [])].join(' · ');
    if (!series.has(name)) series.set(name, new Map());
    if (!written.has(key)) written.set(key, r[x]);
    if (Number.isFinite(v)) { const s = series.get(name); if (!s.has(key)) s.set(key, []); s.get(key).push(v); }
  }
  // (each figure keeps what it was made of: a mean of what is left over is one of the figures, not of means, nor their sum)
  const join = SHC_JOIN.get(o.combine) || shcSum, joins = SHC_JOIN.has(o.combine) || o.form === 'share', of = raw => (raw.length ? join(raw) : null), line = (name, raw, more) => ({ name, raw, v: raw.map(of), ...more });
  let xs = [...written.keys()];
  if (time || number) xs.sort((a, b) => a - b);
  let all = [...series].map(([name, m]) => line(name, xs.map(k => m.get(k) || [])));
  const whole = { xs, all, written }, size = s => shcSum(s.v.map(v => Math.abs(v || 0))), top = Math.floor(+o.top) > 0 ? Math.floor(+o.top) : 0, note = [];
  const others = n => tt(`其余 ${n} 项`, `${n} others`) + ({ mean: tt('（平均）', ' (mean)'), max: tt('（最大）', ' (largest)'), min: tt('（最小）', ' (smallest)') }[o.combine] || ''), left = names => note.push(tt(`只画了最大的一部分，另有 ${names.length} 项（${names.slice(0, 3).join('、')}${names.length > 3 ? ' 等' : ''}）在「看数字」里`, `The largest are drawn; ${names.length} more (${names.slice(0, 3).join(', ')}${names.length > 3 ? ' …' : ''}) are among the figures`));
  let form = ['line', 'columns', 'bars', 'sparks', 'share'].includes(o.form) ? o.form : time || number ? 'line' : xs.some(k => mdWide(String(k)) > 14) || xs.length > 12 ? 'bars' : 'columns';
  // (the parts of a whole: what a pie shows, as one bar)
  if (form === 'share' && all.length === 1 && !time) { all = xs.map((k, i) => line(String(k), [whole.all[0].raw[i]])).sort((a, b) => size(b) - size(a)); xs = [whole.all[0].name]; }
  const log = !!o.log && form !== 'share' && all.some(s => s.v.some(v => v > 0)), adds = o.combine === 'sum' || form === 'share', stack = adds && !log && all.length > 1 && !['line', 'sparks'].includes(form);
  const most = form === 'sparks' ? Math.min(40, top || 24) : form === 'line' ? Math.min(8, top || 8) : form === 'share' ? 9 : form === 'columns' && !stack && xs.length > 12 ? 4 : 8;
  if (all.length > most) {
    const order = [...all].sort((a, b) => size(b) - size(a)), more = joins && most > 1 && form !== 'sparks', rest = order.slice(more ? most - 1 : most);
    all = order.slice(0, more ? most - 1 : most);
    if (more) all.push(line(others(rest.length), xs.map((_, i) => rest.flatMap(s => s.raw[i])), { rest: true })); else left(rest.map(s => s.name));
  }
  if (!time && !number && ['bars', 'columns'].includes(form)) {  // (the largest first, where the order says nothing; TOP of them)
    const bars = form === 'bars', many = Math.min(40, top || (!bars ? 40 : stack ? 24 : Math.max(4, Math.floor(24 / all.length)))), sum = xs.map((_, i) => shcSum(all.map(s => Math.abs(s.v[i] || 0)))), order = xs.map((_, i) => i);
    if (top || bars) order.sort((a, b) => sum[b] - sum[a]);
    const keep = order.slice(0, many), rest = order.slice(many), more = joins && rest.length > 0;
    if (rest.length && !joins) left(rest.map(i => String(xs[i])));
    all = all.map(s => line(s.name, [...keep.map(i => s.raw[i]), ...(more ? [rest.flatMap(i => s.raw[i])] : [])], { rest: s.rest }));
    xs = [...keep.map(i => xs[i]), ...(more ? [others(rest.length)] : [])];
  }
  const gone = log ? all.flatMap(s => s.v).filter(v => v !== null && v <= 0).length : 0, unit = new Set(ys.map(c => units.get(c)));
  if (either.length) note.push(tt(`有 ${either.length} 个数看不出逗号和点哪个是小数点（${these.join('、')}），没有算进去`, `${either.length} left out, for which mark their decimals follow cannot be told (${these.join('; ')})`));
  if (gone) note.push(tt(`${gone} 个不大于 0 的数在这种刻度上画不出来`, `${gone} not above zero cannot stand on this scale`));
  return { xs, all, form, stack, time, number, x, unit: typeof o.unit === 'string' && o.unit ? o.unit : (unit.size === 1 && [...unit][0]) || '', log, utc, note: note.join(tt('；', '; ')), whole, marks: (Array.isArray(o.marks) ? o.marks : []).filter(m => m && m.at != null).slice(0, 12).map(m => ({ at: time ? shcTime(m.at, utc) : number ? fig(m.at, x) : String(m.at), label: String(m.label || '') })), title: typeof o.title === 'string' ? o.title : '' };
}
const shcSay = v => { if (v == null) return '–'; const a = Math.abs(v), f = (n, u) => `${+(v / n).toFixed(a / n >= 100 ? 0 : a / n >= 10 ? 1 : 2)}${u}`; return LANG === 'en' ? (a >= 1e9 ? f(1e9, 'B') : a >= 1e6 ? f(1e6, 'M') : a >= 1e4 ? f(1e3, 'K') : String(+v.toPrecision(4))) : a >= 1e8 ? f(1e8, ' 亿') : a >= 1e4 ? f(1e4, ' 万') : String(+v.toPrecision(4)); };
const shcFull = (v, unit) => { if (v == null) return '–'; const n = v.toLocaleString(LANG === 'en' ? 'en-US' : 'zh-CN', { maximumFractionDigits: Math.abs(v) < 1 ? 4 : 2 }); return !unit ? n : /^[$¥€£]$/.test(unit) ? unit + n : unit === '%' ? n + unit : `${n} ${unit}`; };
function shcWhen(c, long) {
  const zone = c.utc ? { timeZone: 'UTC' } : {}, span = c.xs[c.xs.length - 1] - c.xs[0], day = 86400000, step = c.xs.length > 1 ? shcLeast(c.xs.slice(1).map((v, i) => v - c.xs[i])) : day, fine = step < .9 * day, loc = LANG === 'en' ? 'en-US' : 'zh-CN';  // (a day on which the clock is put forward has 23 hours)
  const o = long ? { year: span > 300 * day || step >= 27 * day ? 'numeric' : undefined, month: 'numeric', day: step < 27 * day ? 'numeric' : undefined, ...(fine ? { hour: '2-digit', minute: '2-digit', hour12: false } : {}) } : fine && span < 2 * day ? { hour: '2-digit', minute: '2-digit', hour12: false } : span > 700 * day ? { year: 'numeric', ...(step < 300 * day ? { month: 'numeric' } : {}) } : { month: 'numeric', ...(step < 27 * day ? { day: 'numeric' } : {}) };
  const f = new Intl.DateTimeFormat(loc, { ...o, ...zone });
  return v => f.format(new Date(v));
}
const shcTicks = (lo, hi, n) => { const raw = (hi - lo) / Math.max(1, n), p = 10 ** Math.floor(Math.log10(raw || 1)), step = [1, 2, 2.5, 5, 10].map(m => m * p).find(s => s >= raw * .999) || 10 * p, out = []; for (let v = Math.ceil(lo / step - 1e-9) * step; v <= hi + step * 1e-6; v += step) out.push(+v.toPrecision(12)); return out; };
const shcFit = (s, w) => { s = String(s); let n = 0, i = 0; for (const c of s) { n += c.charCodeAt(0) > 0x2e7f ? 12 : 6.6; if (n > w) return s.slice(0, Math.max(1, i - 1)) + '…'; i += c.length; } return s; };
// (the same on a scale of powers: those of ten, or where fewer than two of them lie within, what stands between)
const shcPowers = (lo, hi) => { const a = Math.floor(Math.log10(lo)), n = Math.ceil(Math.log10(hi)) - a + 1, by = m => Array.from({ length: n }, (_, i) => m.map(k => +(k * 10 ** (a + i)).toPrecision(12))).flat().filter(v => v >= lo * .99 && v <= hi * 1.01), all = [by([1]), by([1, 2, 5]), shcTicks(lo, hi, 4)]; return all.find(t => t.length > 1) || [lo, hi]; };
const shcWide = s => [...String(s)].reduce((n, c) => n + (c.charCodeAt(0) > 0x2e7f ? 12 : 6.6), 0);
// (from where to where the scale goes for these figures: from nought, but for a line high above it)
function shcSpan(vals, line, log) {
  const on = log ? vals.filter(v => v > 0) : vals, a = shcLeast(on), z = shcMost(on);
  if (!on.length) return log ? [1, 10] : [0, 1];
  const [lo, hi] = log ? [line ? a : 10 ** Math.floor(Math.log10(a) - 1e-9), z] : [line && a > 0 && a > z * .7 ? a - (z - a) * .15 : Math.min(a, 0), Math.max(z, 0)];
  return [lo, hi === lo ? lo + (Math.abs(lo) || 1) : hi];
}
// (writes the chart into EL, W wide: a picture made of marks as thin as they can be, the axis barely there, the figures under
// the pointer. A line's name stands at its end where there are few of them. What is stacked goes up from nought and down from it)
function shcDraw(el, c, W, high) {
  const n = c.all.length, one = n === 1, col = i => (c.all[i].rest ? 'var(--faint)' : c.all[i].ink || (i < 8 ? `var(--s${i + 1})` : `color-mix(in srgb, var(--s${i % 8 + 1}) ${i < 16 ? 55 : 30}%, var(--panel))`)), first = c.all[0].ink || 'var(--s1)', share = c.form === 'share', rows = c.form === 'bars' || (share && c.xs.length === 1), say = c.time ? shcWhen(c) : v => String(v), vals = c.all.flatMap(s => s.v).filter(v => v != null);
  const stack = share || (!!c.stack && !c.log && c.form !== 'line'), sums = c.xs.map((_, i) => shcSum(c.all.map(s => s.v[i] || 0))), full = share && c.xs.map((_, i) => shcSum(c.all.map(s => Math.abs(s.v[i] || 0)))), val = (s, i) => (s.v[i] == null ? null : share ? (full[i] ? s.v[i] / full[i] * 100 : 0) : s.v[i]), unit = share ? '%' : c.unit, pc = unit === '%' ? '%' : '';
  const ups = c.xs.map((_, i) => shcSum(c.all.map(s => Math.max(0, val(s, i) || 0)))), downs = c.xs.map((_, i) => shcSum(c.all.map(s => Math.min(0, val(s, i) || 0)))), [lo, hi] = c.within || (share && downs.every(v => !v) ? [0, 100] : shcSpan(stack ? [...ups, ...downs] : vals, c.form === 'line', c.log));
  const f = v => (c.log ? Math.log10(Math.max(v, 1e-12)) : v), legend = one ? '' : `<div class="shc-names">${c.all.map((s, i) => `<span><i style="background:${col(i)}"></i>${esc(s.name)}${share && c.xs.length === 1 ? ` <b>${s.v[0] == null ? tt('没有数', 'no figure') : esc(shcFull(+val(s, 0).toFixed(1), '%'))}</b>` : ''}</span>`).join('')}</div>`;
  // (the last of its side: none after it goes the same way)
  const last = (k, i, v) => !stack || c.all.slice(k + 1).every(s => !(v < 0 ? s.v[i] < 0 : s.v[i] > 0));
  let svg = '', H = high || 260, hit = null;
  if (rows) {
    const beside = stack || one ? 1 : n, least = beside > 1 ? beside * 13 + 13 : 28, h = Math.max(least, Math.min(least * 2.2, ((high || 0) - 8) / c.xs.length)), part = beside > 1 ? (h - 13) / beside : 0, thick = beside > 1 ? part - 2 : Math.max(16, h * .55), left = Math.min(W * .38, Math.max(0, ...c.xs.map(x => shcWide(say(x)))) + 14), right = 66;
    H = c.xs.length * h + 8;
    const from = c.log ? f(lo) : Math.min(0, lo), X = v => left + (f(v) - from) / ((f(hi) - from) || 1) * (W - left - right), zero = X(c.log ? lo : 0);
    c.xs.forEach((x, i) => {
      const y = 4 + i * h; let up = 0, down = 0;
      svg += `<text x="${left - 10}" y="${y + h / 2 + 4}" text-anchor="end" class="t">${esc(shcFit(say(x), left - 14))}</text>`;
      c.all.forEach((s, k) => {
        const v = val(s, i); if (v == null || (c.log && v <= 0)) return;
        const a = stack ? X(v < 0 ? down + v : up) : Math.min(zero, X(v)), b = stack ? X(v < 0 ? down : up + v) : Math.max(zero, X(v)), end = last(k, i, v), gap = stack && !end ? 2 : 0;
        if (v < 0) down += v; else up += v;
        if (b - a > .2) svg += `<path d="${shcBar(a + (v < 0 ? gap : 0), beside > 1 ? y + 6 + k * part : y + (h - thick) / 2, Math.max(1, b - a - gap), thick, end ? 4 : 0, v < 0 ? 'l' : 'r')}" fill="${one ? first : col(k)}"/>`;
        if (beside > 1) svg += `<text x="${b + 6}" y="${y + 6 + (k + .5) * part + 3}" class="t">${esc(shcSay(v))}${pc}</text>`;
      });
      if (beside === 1) svg += `<text x="${X(c.log ? Math.max(lo, val(c.all[0], i) || 0) : stack ? ups[i] : Math.max(0, val(c.all[0], i) || 0)) + 8}" y="${y + h / 2 + 4}" class="v">${esc(shcSay(stack ? sums[i] : val(c.all[0], i)))}${share ? '' : pc}</text>`;
    });
    hit = (mx, my) => { const i = Math.floor((my - 4) / h); return i >= 0 && i < c.xs.length ? { i, x: Math.max(left, Math.min(mx, W - 40)), y: 4 + i * h + h / 2, bar: [0, 4 + i * h, W, h] } : null; };
  } else {
    const ticks = c.log ? shcPowers(lo, hi) : shcTicks(lo, hi, 4), top = Math.max(hi, ticks[ticks.length - 1] ?? hi), bottom = c.log ? lo : Math.min(lo, ticks[0] ?? lo);
    const far = s => { let i = s.v.length; while (i-- && s.v[i] == null); return i; }, dots = c.all.some(s => s.dots), names = c.form === 'line' && !one && !dots && n <= 4 && W > 460 && c.all.every(s => far(s) >= (c.xs.length - 1) * .95), room = names ? Math.min(150, Math.max(...c.all.map(s => shcWide(s.name))) + 16) : 10, left = Math.max(...ticks.map(v => shcWide(shcSay(v) + pc))) + 12, right = room, foot = 24, head = c.marks.length ? 24 : 8;
    const Y = v => head + (1 - (f(v) - f(bottom)) / ((f(top) - f(bottom)) || 1)) * (H - foot - head), cw = (W - left - right) / c.xs.length, cont = (c.time || c.number) && c.form === 'line', x0 = c.xs[0], x1 = c.xs[c.xs.length - 1];
    const X = i => (cont && x1 > x0 ? left + 4 + (c.xs[i] - x0) / (x1 - x0) * (W - left - right - 8) : left + (i + .5) * cw), Xv = v => (cont && x1 > x0 ? left + 4 + (v - x0) / (x1 - x0) * (W - left - right - 8) : c.xs.indexOf(v) < 0 ? null : X(c.xs.indexOf(v)));
    for (const v of ticks) svg += `<line x1="${left}" x2="${W - right}" y1="${Y(v)}" y2="${Y(v)}" class="g${v === 0 ? ' z' : ''}"/><text x="${left - 8}" y="${Y(v) + 4}" text-anchor="end" class="t">${esc(shcSay(v))}${pc}</text>`;
    const wide = shcMost(c.xs.map(x => shcWide(say(x)))) + 14, every = Math.max(1, Math.ceil(wide * c.xs.length / Math.max(60, W - left - right)));
    let end = -1e9;
    if (dots) for (const v of shcTicks(x0, x1, Math.max(2, Math.floor((W - left - right) / 80)))) { const at = Xv(v); if (at !== null && at >= left && at <= W - right + 1) svg += `<text x="${at}" y="${H - 6}" text-anchor="middle" class="t">${esc(shcSay(v))}</text>`; } else c.xs.forEach((x, i) => { if (i % every) return; const s = shcFit(say(x), 150), w = shcWide(s), at = Math.min(Math.max(X(i), left + w / 2 - 6), W - right - w / 2 + 6); if (at - w / 2 < end + 6) return; end = at + w / 2; svg += `<text x="${at}" y="${H - 6}" text-anchor="middle" class="t">${esc(s)}</text>`; });
    // (a day that is marked: its name stands above the figures, beside its line, as far as the next one; before it where there is more room)
    const marks = c.marks.map(m => ({ x: Xv(m.at), label: m.label })).filter(m => m.x != null && m.x >= left - 1 && m.x <= W - right + 1).sort((a, b) => a.x - b.x);
    let till = 0;
    marks.forEach((m, i) => {
      const wide = shcWide(m.label), after = (i + 1 < marks.length ? marks[i + 1].x - 6 : W) - m.x - 6, before = m.x - 6 - till, back = wide > after && before > after, fit = back ? before : after;
      svg += `<g><title>${esc(m.label)}</title><line x1="${m.x}" x2="${m.x}" y1="4" y2="${H - foot}" class="m"/>${fit >= 24 ? `<text x="${m.x + (back ? -6 : 6)}" y="14"${back ? ' text-anchor="end"' : ''} class="t">${esc(shcFit(m.label, fit))}</text>` : ''}</g>`;
      till = back ? m.x : m.x + 12 + Math.min(wide, after);
    });
    if (c.form === 'line') {
      const ends = [];
      c.all.forEach((s, k) => {
        const ink = one ? first : col(k);
        let d = '', on = false, last = null;
        if (s.dots) {  // (points, each for itself; joined in the order they were given in)
          const at = s.dots.map(i => [X(i).toFixed(1), Y(s.v[i]).toFixed(1)]);
          if (!s.bare && at.length > 1) svg += `<path d="M${at.map(p => p.join(' ')).join('L')}" class="l" stroke="${ink}"/>`;
          svg += at.map(p => `<circle cx="${p[0]}" cy="${p[1]}" r="${at.length > 400 ? 2 : 3.5}" fill="${ink}"${s.bare ? ' fill-opacity=".8"' : ' class="e"'}/>`).join('');
          return;
        }
        s.v.forEach((v, i) => { if (v == null || (c.log && v <= 0)) { on = false; return; } d += `${on ? 'L' : 'M'}${X(i).toFixed(1)} ${Y(v).toFixed(1)}`; if (!on && (i + 1 >= s.v.length || s.v[i + 1] == null)) svg += `<circle cx="${X(i)}" cy="${Y(v)}" r="2.5" fill="${ink}"/>`; on = true; last = [X(i), Y(v)]; });
        svg += `<path d="${d}" class="l" stroke="${ink}"/>`;
        if (last) { svg += `<circle cx="${last[0]}" cy="${last[1]}" r="3.5" fill="${ink}" class="e"/>`; if (names) ends.push({ y: last[1], x: last[0], name: s.name }); }
      });
      ends.sort((a, b) => a.y - b.y); ends.forEach((e, i) => { if (i && e.y < ends[i - 1].y + 15) e.y = ends[i - 1].y + 15; }); for (let i = ends.length - 1, most = H - foot; i >= 0; i--) { if (ends[i].y > most) ends[i].y = most; most = ends[i].y - 15; }
      for (const e of ends) svg += `<text x="${e.x + 9}" y="${e.y + 4}" class="n">${esc(shcFit(e.name, room - 14))}</text>`;
    } else {
      const m = stack ? 1 : n, apart = cw * .74 / m > 5 ? 2 : .4, w = Math.min(stack || one ? 34 : 22, Math.max(.8, (cw * .74 - (m - 1) * apart) / m)), base = Y(c.log ? lo : 0);
      c.xs.forEach((_, i) => {
        let up = 0, down = 0;
        c.all.forEach((s, k) => {
          const v = val(s, i); if (v == null || !v || (c.log && v < 0)) return;
          const x = X(i) - (m * w + (m - 1) * apart) / 2 + (stack ? 0 : k * (w + apart)), a = stack ? Y(v < 0 ? down : up + v) : Math.min(base, Y(v)), b = stack ? Y(v < 0 ? down + v : up) : Math.max(base, Y(v)), gap = stack && (v < 0 ? down : up) ? 2 : 0, said = shcSay(v) + pc;
          if (v < 0) down += v; else up += v;
          svg += `<path d="${shcBar(x, a + (v < 0 ? gap : 0), w, Math.max(1, b - a - gap), last(k, i, v) ? Math.min(4, w / 2) : 0, v < 0 ? 'b' : 't')}" fill="${one ? first : col(k)}"/>`;
          if (c.tags && !stack && shcWide(said) <= Math.max(w + 12, cw / m)) svg += `<text x="${x + w / 2}" y="${v < 0 ? b + 12 : a - 4}" text-anchor="middle" class="t">${esc(said)}</text>`;
        });
      });
    }
    if (dots) hit = (mx, my) => { let best = null; c.all.forEach((s, k) => s.dots && s.dots.forEach(i => { const x = X(i), y = Y(s.v[i]), far = Math.hypot(x - mx, y - my); if (far < 40 && (!best || far < best.far)) best = { far, i, x, y, dots: [[x, y, one ? first : col(k)]] }; })); return best; };
    else hit = mx => { if (mx < left - 8 || mx > W - right + 12) return null; let i = 0; for (let k = 1; k < c.xs.length; k++) if (Math.abs(X(k) - mx) < Math.abs(X(i) - mx)) i = k; return { i, x: X(i), y: head + 20, ...(c.form === 'line' ? { line: [X(i), head, H - foot], dots: c.all.map((s, k) => (s.v[i] == null || (c.log && s.v[i] <= 0) ? null : [X(i), Y(val(s, i)), one ? first : col(k)])).filter(Boolean) } : { bar: [X(i) - cw / 2, head, cw, H - foot - head] }) }; };
  }
  el.innerHTML = `${legend}<div class="shc-in"><svg viewBox="0 0 ${W} ${H}" width="${W}" height="${H}" role="img" aria-label="${esc(c.title || tt('图表', 'Chart'))}"><g class="o"></g>${svg}<g class="h"></g></svg><div class="shc-tip" hidden></div></div>${c.note ? `<p class="shc-note">${esc(c.note)}</p>` : ''}`;
  const box = el.querySelector('.shc-in'), pic = box.querySelector('svg'), tip = box.querySelector('.shc-tip'), long = c.time ? shcWhen(c, true) : say, over = pic.querySelector('.h'), under = pic.querySelector('.o');
  const show = h => {
    tip.hidden = !h; over.innerHTML = under.innerHTML = '';
    if (!h) return;
    if (h.line) under.innerHTML = `<line x1="${h.line[0]}" x2="${h.line[0]}" y1="${h.line[1]}" y2="${h.line[2]}" class="c"/>`;
    if (h.bar) under.innerHTML = `<rect x="${h.bar[0]}" y="${h.bar[1]}" width="${h.bar[2]}" height="${h.bar[3]}" class="c"/>`;
    if (h.dots) over.innerHTML = h.dots.map(d => `<circle cx="${d[0]}" cy="${d[1]}" r="4" fill="${d[2]}" class="e"/>`).join('');
    const all = c.all.map((s, k) => [s, k]).filter(([s]) => s.v[h.i] != null);
    tip.innerHTML = `<b>${esc(long(c.xs[h.i]))}</b>${all.map(([s, k]) => `<span>${one ? '' : `<i style="background:${col(k)}"></i>`}${one && s.name === 'value' ? '' : `<em>${esc(s.name)}</em>`}<strong>${esc(shcFull(s.v[h.i], c.unit))}${share ? ` · ${shcFull(+val(s, h.i).toFixed(1), '%')}` : ''}</strong></span>`).join('')}${stack && all.length > 1 && !share ? `<span class="all"><em>${tt('合计', 'All')}</em><strong>${esc(shcFull(sums[h.i], c.unit))}</strong></span>` : ''}`;
    const w = tip.offsetWidth, x = h.x + 14 + w > W ? h.x - 14 - w : h.x + 14;
    tip.style.transform = `translate(${Math.max(0, Math.min(W - w, x))}px, ${Math.max(0, Math.min(H - tip.offsetHeight, h.y - 12))}px)`;
  };
  const to = e => { const r = pic.getBoundingClientRect(); show(hit((e.clientX - r.left) * W / r.width, (e.clientY - r.top) * H / r.height)); };
  box.addEventListener('pointermove', to); box.addEventListener('pointerdown', to); box.addEventListener('pointerleave', () => show(null));
}
// (a bar with its far end rounded: at the top, at the bottom, at the right, at the left)
function shcBar(x, y, w, h, r, end) {
  r = Math.min(r, (end === 'r' || end === 'l' ? h : w) / 2, end === 'r' || end === 'l' ? w : h);
  if (r <= 0) return `M${x} ${y}h${w}v${h}h${-w}Z`;
  if (end === 'r') return `M${x} ${y}h${w - r}a${r} ${r} 0 0 1 ${r} ${r}v${Math.max(0, h - 2 * r)}a${r} ${r} 0 0 1 ${-r} ${r}h${-(w - r)}Z`;
  if (end === 'l') return `M${x + w} ${y}v${h}h${-(w - r)}a${r} ${r} 0 0 1 ${-r} ${-r}v${-Math.max(0, h - 2 * r)}a${r} ${r} 0 0 1 ${r} ${-r}Z`;
  if (end === 'b') return `M${x} ${y}h${w}v${h - r}a${r} ${r} 0 0 1 ${-r} ${r}h${-(w - 2 * r)}a${r} ${r} 0 0 1 ${-r} ${-r}Z`;
  return `M${x} ${y + h}v${-(h - r)}a${r} ${r} 0 0 1 ${r} ${-r}h${w - 2 * r}a${r} ${r} 0 0 1 ${r} ${r}v${h - r}Z`;
}
// (drawn for the width there is, and again when that changes. Many lines, `sparks`, stand under one another, on one scale)
function shChart(el, c, high) {
  const put = () => {
    const W = Math.max(260, Math.round(el.clientWidth || 640));
    if (el.shcW === W) return;
    el.shcW = W;
    if (c.form !== 'sparks') { shcDraw(el, c, W, high); return; }
    const within = shcSpan(c.all.flatMap(s => s.v).filter(v => v != null), true, c.log);
    el.innerHTML = c.all.map(s => `<div class="shc-spark"><b>${esc(s.name)}</b><div></div></div>`).join('') + (c.note ? `<p class="shc-note">${esc(c.note)}</p>` : '');
    c.all.forEach((s, i) => shcDraw(el.children[i].lastElementChild, { ...c, all: [s], form: 'line', note: '', within }, W, 120));
  };
  put();
  if (typeof ResizeObserver === 'function') { const see = new ResizeObserver(() => { if (el.isConnected) put(); else see.disconnect(); }); see.observe(el); }
}
// (the figures themselves: all of them, also those there is no room for in the picture, and each time as it was written)
function shcTable(c) {
  const { xs, all, written } = c.whole || c, long = c.time ? shcWhen({ ...c, xs }, true) : String, say = x => { const w = written && written.get(x); return w == null || (c.time && /^\d{9,}$/.test(String(w))) ? long(x) : String(w); };
  return [[c.x, ...all.map(s => s.name)], ...xs.map((x, i) => [say(x), ...all.map(s => (s.v[i] == null ? '' : s.v[i]))])];
}
shKind({
  id: 'chart', name: ['图表', 'Chart'], tool: [/^mcp__[\w-]*easel[\w-]*__chart$/], sign: SHI.chart, out: true, both: true,
  async draw(el, it, at) {
    const s = await shStepOf(it, at, true);
    if (!s) return false;
    const o = { ...(s.given || {}) };
    if (s.bad) { it.file = shFailed(el, it, s, shName(this)); return true; }  // (it was not drawn for the agent either: why, as of any step)
    if (o.data == null) o.data = await shcBefore(at);  // (figures it did not say: those of the step before)
    const c = shcRead(o), name = c.title || shName(this);
    it.file = new ShThing({ from: it.from, raw: shcTable(c).map(r => r.join('\t')).join('\n'), name, ext: 'tsv', row: this, chart: c });
    shChart(shBox(el, { sign: SHI.chart, name, acts: ['figures', 'open'].map(a => (a === 'figures' ? `<button type="button" class="w" data-sh="figures">${tt('看数字', 'Figures')}</button>` : a)) }), c);
    return true;
  },
  view(el, it) { el.classList.add('shc-big'); shChart(el, it.chart, 420); },
  acts: { open: el => shOpen(el.shIt.file, el), figures: el => { const b = el.querySelector('.sh-b'), was = shSrcOf(b); if (was) { was.remove(); b.hidden = false; return; } const d = document.createElement('div'); d.className = 'sh-src t'; shTable(d, shcTable(el.shIt.file.chart), { head: true }); b.after(d); b.hidden = true; } },
});
async function shcBefore(at) {
  const all = [...document.querySelectorAll('.kst[data-from]')].filter(x => at.compareDocumentPosition(x) & 2), last = all[all.length - 1];
  if (!last) throw new Error(tt('它用的是上一步的结果，那一步找不到了', 'It draws what the step before gave, which is not found'));
  return (await new ShThing({ from: last.dataset.from }).step()).text || '';
}
