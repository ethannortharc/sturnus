// What an agent did, opened: one step, with what it was given and what came of it; and the cards for what it says it has
// made or done (docs/design/briefs/75).
//
// A step is read by what is in it, not by the name of its tool: a command, a change to a file, a plan, an address look the
// same whoever's tool they were given to, and a tool nobody here knows still shows what it has. Each reader below looks for
// what it knows in the step, takes it, and gives its HTML; what no reader took stands as names and values.
'use strict';

const SH_READ = [];
// (read(st) → HTML or ''; st: {name, g: what it was given, m: what its program noted of it, text, bad, take(names…): the
// fields that are shown by that, so that they are not listed again})
const shRead = read => SH_READ.push(read);
const shFence = (text, lang) => `<x-show kind="fence" data-lang="${esc(lang || '')}"><pre><code>${esc(text)}</code></pre></x-show>`;
const shFileA = (path, line, end) => `<a class="mf" role="link" tabindex="0" data-f="${esc(path)}" data-l="${line || ''}" title="${esc(path)}">${esc(shPlain(path).split('/').filter(Boolean).pop() || path)}${line ? `<i>:${line}${end && end !== line ? '–' + end : ''}</i>` : ''}</a>`;
const shStr = v => (typeof v === 'string' ? v : '');
const shSecs = s => (s < 1 ? `${Math.round(s * 1000)} ms` : s < 60 ? `${+s.toFixed(1)} s` : `${Math.floor(s / 60)} m ${Math.round(s % 60)} s`);

// (what a terminal shows: its colours kept, its other signs left out; of a line written over again and again, the last)
const SH_SGR = { 31: 'r', 32: 'g', 33: 'y', 34: 'b', 35: 'p', 36: 'c', 90: 'd', 91: 'r', 92: 'g', 93: 'y', 94: 'b', 95: 'p', 96: 'c' };
function shAnsi(text) {
  if (text.includes('\r')) text = text.split('\n').map(l => { let n = l.length; while (l[n - 1] === '\r') n--; return l.slice(l.lastIndexOf('\r', n - 1) + 1, n); }).join('\n');
  if (!text.includes('\x1b') && !text.includes('\u009b')) return esc(text.replace(/[\x00-\x08\x0b-\x1f\x7f]/g, ''));
  let out = '', on = { c: '', b: false, d: false }, was = '';
  for (const part of text.split(/(\x1b\[[0-9;:]*m)/)) {
    const m = /^\x1b\[([0-9;:]*)m$/.exec(part);
    if (m) {
      const n = (m[1] || '0').split(/[;:]/).map(Number);
      for (let i = 0; i < n.length; i++) {
        const c = n[i];
        if (c === 0) on = { c: '', b: false, d: false }; else if (c === 1) on.b = true; else if (c === 2) on.d = true; else if (c === 22) on.b = on.d = false; else if (c === 39) on.c = '';
        else if (c === 38 || c === 48) { const to = c === 38 && n[i + 1] === 5 ? n[i + 2] : -1; if (to >= 0 && to < 16) on.c = SH_SGR[to < 8 ? 30 + to : 82 + to] || ''; i += n[i + 1] === 5 ? 2 : 4; }
        else if (SH_SGR[c] !== undefined || c === 30 || c === 37 || c === 97) on.c = SH_SGR[c] || '';
      }
      continue;
    }
    const words = part.replace(/\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)|\x1b[[(][0-9;?]*[A-Za-z]|\x1b./g, '').replace(/[\x00-\x08\x0b-\x1f\x7f]/g, '');
    if (!words) continue;
    was = [on.c && 'x-' + on.c, on.b && 'x-w', on.d && 'x-d'].filter(Boolean).join(' ');
    out += was ? `<span class="${was}">${esc(words)}</span>` : esc(words);
  }
  return out;
}
const shOut = (text, bad) => (text.trim() ? `<pre class="st-out${bad ? ' bad' : ''}" tabindex="0">${shAnsi(text.trimEnd())}</pre>` : '');
const shSaid = text => `<div class="md st-md">${md(text)}</div>`;

// ---------- changes to files ----------
// (two texts line by line, for a change of which only the before and the after are known: what is the same at both ends is
// left as it is, and in between the longest run of lines both have in common, as long as it is small enough to look for)
function shLines(was, now) {
  const a = was.split('\n'), b = now.split('\n');
  let s = 0, e = 0;
  while (s < a.length && s < b.length && a[s] === b[s]) s++;
  while (e < a.length - s && e < b.length - s && a[a.length - 1 - e] === b[b.length - 1 - e]) e++;
  const x = a.slice(s, a.length - e), y = b.slice(s, b.length - e), out = [...a.slice(Math.max(0, s - 3), s).map(l => ' ' + l)];
  if (x.length * y.length > 400000) out.push(...x.map(l => '-' + l), ...y.map(l => '+' + l));
  else {
    const n = x.length, m = y.length, t = Array.from({ length: n + 1 }, () => new Uint32Array(m + 1));
    for (let i = n - 1; i >= 0; i--) for (let j = m - 1; j >= 0; j--) t[i][j] = x[i] === y[j] ? t[i + 1][j + 1] + 1 : Math.max(t[i + 1][j], t[i][j + 1]);
    let i = 0, j = 0;
    while (i < n || j < m) if (i < n && j < m && x[i] === y[j]) { out.push(' ' + x[i++]); j++; } else if (i < n && (j >= m || t[i + 1][j] >= t[i][j + 1])) out.push('-' + x[i++]); else out.push('+' + y[j++]);
  }
  return [...out, ...a.slice(a.length - e, a.length - e + 3).map(l => ' ' + l)];
}
const shHunks = list => list.filter(h => h && Array.isArray(h.lines)).map(h => `@@ -${h.oldStart},${h.oldLines} +${h.newStart},${h.newLines} @@\n${h.lines.join('\n')}`).join('\n');
const shCount = diff => { let a = 0, d = 0; for (const l of diff.split('\n')) if (/^\+(?!\+\+ )/.test(l)) a++; else if (/^-(?!-- )/.test(l)) d++; return `${a ? `<i class="a">+${a}</i>` : ''}${d ? `<i class="d">−${d}</i>` : ''}`; };
const SH_DID = { add: ['新建', 'New'], create: ['新建', 'New'], delete: ['删除', 'Deleted'], move: ['改名', 'Renamed'] };
const shChange = (path, diff, did, to) => `<div class="st-file"><div class="st-h">${did && SH_DID[did] ? `<em>${tt(...SH_DID[did])}</em>` : ''}${path ? shFileA(path) : ''}${to ? ` → ${shFileA(to)}` : ''}<span class="q">${shCount(diff)}</span></div>${diff.trim() ? shFence(diff, 'diff') : ''}</div>`;
// (a patch as Codex writes it: `*** Update File: a/b`, its parts begun by `@@`)
function shPatch(text) {
  const out = [];
  for (const part of text.split(/^\*\*\* (?=(?:Add|Update|Delete) File: )/m).slice(1)) {
    const [head, ...lines] = part.replace(/^\*\*\* End Patch[\s\S]*$/m, '').split('\n'), m = /^(Add|Update|Delete) File: (.*)$/.exec(head);
    if (!m) continue;
    const to = (/^\*\*\* Move to: (.*)$/.exec(lines[0] || '') || [])[1];
    out.push(shChange(m[2].trim(), lines.slice(to ? 1 : 0).filter(l => !l.startsWith('*** ')).join('\n').replace(/\n+$/, ''), m[1] === 'Add' ? 'add' : m[1] === 'Delete' ? 'delete' : to ? 'move' : '', to));
  }
  return out.join('');
}
const shChanges = all => Object.entries(all && typeof all === 'object' ? all : {}).map(([path, c]) => {
  const did = shStr(c && (c.type || (c.kind && (c.kind.type || c.kind)))), text = shStr(c.unified_diff || c.diff) || shStr(c.content).replace(/\n$/, '').split('\n').map(l => (did === 'delete' ? '-' : '+') + l).join('\n');
  return shChange(path, text, c.move_path ? 'move' : did, shStr(c.move_path));
}).join('');

// ---------- the readers ----------
const shRow2 = (name, html) => `<div class="st-row"><span>${esc(name)}</span><div>${html}</div></div>`;
const SH_HOST = url => { try { return new URL(url).host.replace(/^www\./, ''); } catch (e) { return ''; } };
const shLink = (url, words) => (/^https?:\/\//i.test(url) ? `<a href="${esc(url)}" target="_blank" rel="noopener">${esc(words || url)}</a>` : esc(words || url));
const shFound = list => `<ul class="st-found">${list.slice(0, 40).map(r => `<li>${shLink(shStr(r.url), shStr(r.title) || shStr(r.url))}<span class="q">${esc(shStr(r.domain) || SH_HOST(shStr(r.url)))}</span>${r.snippet ? `<p>${esc(shStr(r.snippet).slice(0, 300))}</p>` : ''}</li>`).join('')}</ul>`;
const shPlanOf = list => `<ul class="st-plan">${list.map(x => { const at = shStr(x.status), on = /^(?:completed|done)$/.test(at) ? 'done' : /progress|active/.test(at) ? 'on' : ''; return `<li class="${on}"><i></i>${esc(shStr(x.content || x.step || x.title || x.text))}</li>`; }).join('')}</ul>`;
// (its exit code stands under it: in red where it failed, and also where one that is not nought says something else, as a search's that found nothing)
const shRan = (cmd, o) => `<div class="st-ran">${shFence(cmd, 'bash')}${shOut(o.out, o.bad)}${o.bad || +o.code || o.secs > 1 ? `<div class="st-end">${o.bad || +o.code ? `<b${o.bad ? ' class="bad"' : ''}>${o.code != null ? tt(`退出码 ${o.code}`, `Exit code ${o.code}`) : tt('失败', 'Failed')}</b>` : ''}${o.secs > 1 ? `<span>${shSecs(o.secs)}</span>` : ''}</div>` : ''}</div>`;
// (a command's answer, HEADED, without the lines Codex and Claude Code put above it for the agent: its code, how long it took)
const shBare = text => text.replace(/^(?:Exit code:? -?\d+(?:\n|$)(?:Wall time: [^\n]*\n)?(?:Total output lines: \d+\n)?(?:Output:(?:\n|$))?|(?:Chunk ID: [^\n]*\n)?Wall time: [^\n]*\nProcess exited with code -?\d+\n(?:Original token count: \d+\n)?(?:Output:(?:\n|$))?)/, '');
const shCmd = c => { c = Array.isArray(c) ? c.map(String) : [shStr(c)]; return c.length === 3 && /(?:^|\/)(?:ba|z|da)?sh$/.test(c[0]) && /^-l?c$/.test(c[1]) ? c[2] : c.length > 1 ? c.map(x => (/^[\w@%+=:,./-]+$/.test(x) ? x : `'${x.replace(/'/g, "'\\''")}'`)).join(' ') : c[0]; };  // (`bash -lc '…'` is how it was run, not what was)

// (what Codex's program did between the call and its answer, in its own account)
const SH_ITEM = {
  CommandExecution: x => shRan(shCmd(x.command), { out: shStr(x.aggregated_output) || shStr(x.stdout) + shStr(x.stderr), bad: x.exit_code != null && x.exit_code !== 0, code: x.exit_code, secs: x.duration ? (x.duration.secs || 0) + (x.duration.nanos || 0) / 1e9 : 0 }),
  FileChange: x => shChanges(x.changes),
  Extension: x => `<div class="st-find">${x.query ? `<b>${esc(shStr(x.query))}</b>` : ''}${Array.isArray(x.results) && x.results.length ? shFound(x.results) : ''}</div>`,
  McpToolCall: x => { const r = x.result || {}, words = (Array.isArray(r.content) ? r.content : []).map(c => shStr(c && c.text)).filter(Boolean).join('\n'); return `<div class="st-mcp"><div class="st-h"><b>${esc([x.server, x.tool].filter(Boolean).join(' · '))}</b></div>${shRest(x.arguments, new Set())}${shWords(words, !!r.isError)}</div>`; },
  ImageView: x => `<div class="st-file"><div class="st-h">${shFileA(shStr(x.path))}</div><x-show kind="media" data-src="${esc(shStr(x.path))}"></x-show></div>`,
  SubAgentActivity: x => `<div class="st-row"><span>${tt('子 agent', 'Sub-agent')}</span><div>${esc([shStr(x.kind), shStr(x.model), shStr(x.reasoning_effort)].filter(Boolean).join(' · '))}</div></div>`,
};
shRead(st => {
  const items = Array.isArray(st.m.items) ? st.m.items.filter(x => x && SH_ITEM[x.type]) : [];
  if (!items.length) return '';
  st.told = !st.bad; st.gave = st.bad ? '' : shGave(st.text, items, /\bwrite_stdin\b/.test(st.words));
  return items.map(x => SH_ITEM[x.type](x)).join('');
});
// (what a program of Codex's gave back, which is what the agent read: mostly the very words of what it ran, or a long piece of
// them, as they are or in JSON; these are shown already. What it made of them itself is shown, too: a count, 2, which stands in
// 2026 only by chance; and how a command ended, where none of those above says so. WAITED: it asked for one that was begun
// before it, whose code may only by chance be that of one above)
const SH_GAVE = new Set(['output', 'chunk_id', 'wall_time_seconds', 'exit_code', 'session_id', 'original_token_count']);
function shGave(text, items, waited) {
  const bare = text.replace(/^Script \w+[^\n]*\n(?:Wall time [^\n]*\n)?(?:Output:(?:\n|$))?/, '').trim(), all = v => (typeof v === 'string' ? [v] : v && typeof v === 'object' ? Object.values(v).flatMap(all) : []);
  let words = bare, end = '';
  if (bare[0] === '{') {
    try {
      const j = JSON.parse(bare), code = j.exit_code;
      if (typeof j.output === 'string' && Object.keys(j).length > 1 && Object.keys(j).every(k => SH_GAVE.has(k)) && [code, j.session_id].every(v => v == null || Number.isInteger(v))) {
        words = j.output.trim();
        end = code ? (!waited && items.some(x => x.exit_code === code) ? '' : `<b class="bad">${tt(`退出码 ${code}`, `Exit code ${code}`)}</b>`) : code == null && j.session_id != null ? `<span>${tt('命令还在跑', 'The command goes on')}</span>` : '';
      }
    } catch (e) { /* no JSON: words */ }
  }
  const seen = [...new Set(items.flatMap(x => (x.type === 'CommandExecution' ? [shStr(x.aggregated_output) || shStr(x.stdout) + shStr(x.stderr)] : all(x.result || x.results))).map(s => s.trim()).filter(Boolean))].sort((a, b) => b.length - a.length);
  const LONG = 80, parts = words.split(/…\d+ (?:tokens|chars) truncated…/).map(s => s.trim()).filter(Boolean), is = s => seen.some(x => x === s || ((parts.length > 1 || s.length >= LONG) && (x.includes(s) || JSON.stringify(x).includes(s))));
  let left = parts.every(is) ? '' : words;
  // (a short one counts as shown only where it stands by itself: on lines of its own, or as the whole of a string)
  for (const s of left ? seen : []) {
    const json = JSON.stringify(s).slice(1, -1), as = x => x.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
    left = s.length >= LONG ? left.split(s).join('').split(json).join('') : left.replace(new RegExp(`(^|\\n)[ \\t]*${as(s)}[ \\t]*(?=\\n|$)|"${as(json)}(?:\\\\n)*"`, 'g'), '$1');
  }
  const say = tt('程序返回的', 'What the program gave back'), gave = !left.trim() ? '' : left.length < words.length / 2 ? `<details class="st-more"><summary>${say}</summary>${shWords(words)}</details>` : `<div class="st-gave"><span class="q">${say}</span>${shWords(words)}</div>`;
  return gave + (end && `<div class="st-gave">${gave ? '' : `<span class="q">${say}</span>`}<div class="st-end">${end}</div></div>`);
}
// (Codex's own form of a tool: a patch, or a small program of JavaScript)
shRead(st => {
  if (!st.words) return '';
  if (/^\*\*\* Begin Patch/m.test(st.words)) { const p = shPatch(st.words); if (p) return p; }
  return st.told ? `<details class="st-more"><summary>${tt('它写的程序', 'The program it wrote')}</summary>${shFence(st.words, 'js')}</details>` : shFence(st.words, /\b(?:await|const|tools\.)/.test(st.words) ? 'js' : '');
});
// (a command, and what the terminal showed)
shRead(st => {
  const c = st.g.command !== undefined ? 'command' : st.g.cmd !== undefined ? 'cmd' : '';
  if (!c) return '';
  st.take(c, 'yield_time_ms', 'max_output_tokens', 'timeout', 'timeout_ms', 'login', 'shell', 'tty', 'run_in_background', 'dangerouslyDisableSandbox');
  const code = st.code ?? st.m.exit_code, out = st.told ? '' : [shStr(st.m.stdout), shStr(st.m.stderr)].filter(s => s.trim()).join('\n') || (st.headed ? shBare(st.text) : st.text);
  st.told = true;
  const d = st.m.duration;
  return shRan(shCmd(st.g[c]), { out, bad: st.bad, code, secs: d && d.secs != null ? d.secs + (d.nanos || 0) / 1e9 : 0 });
});
// (what a command changed, as Claude Code noted it)
shRead(st => (st.m.bashEditDiff && Array.isArray(st.m.bashEditDiff.files) ? st.m.bashEditDiff.files.map(f => shChange(shStr(f.filePath), shHunks(f.hunks || []), f.created ? 'add' : '')).join('') : ''));
// (a change to a file: by the hunks its program noted, or by the two texts)
shRead(st => {
  const path = shStr(st.g.file_path || st.g.notebook_path || st.g.path || st.m.filePath), edits = Array.isArray(st.g.edits) ? st.g.edits : st.g.old_string !== undefined ? [st.g] : [];
  if (st.m.changes) { st.take('input', 'patch'); st.told = !st.bad; return shChanges(st.m.changes); }
  if (Array.isArray(st.m.structuredPatch) && st.m.structuredPatch.length) { st.take('file_path', 'old_string', 'new_string', 'replace_all', 'edits', 'content'); st.told = !st.bad; return shChange(path, shHunks(st.m.structuredPatch)); }
  if (!edits.length) return '';
  st.take('file_path', 'old_string', 'new_string', 'replace_all', 'edits'); st.told = !st.bad;
  return shChange(path, edits.map(e => shLines(shStr(e.old_string), shStr(e.new_string)).join('\n')).join('\n@@\n'));
});
// (a file written whole)
shRead(st => {
  const path = shStr(st.g.file_path || st.g.path), text = st.g.content !== undefined ? st.g.content : st.g.new_source;
  if (st.has('content') || st.has('new_source') || typeof text !== 'string' || !(path || st.g.notebook_path)) return '';
  st.take('file_path', 'path', 'content', 'new_source', 'notebook_path'); st.told = !st.bad;
  return `<div class="st-file"><div class="st-h"><em>${tt('写入', 'Wrote')}</em>${shFileA(path || st.g.notebook_path)}<span class="q">${esc(shBytes(new Blob([text]).size))}</span></div><div class="st-tall">${shFence(text, shExt(path || '') || 'py')}</div></div>`;
});
// (a file read: its words, with the numbers taken off that the agent sees before each line)
shRead(st => {
  const f = st.m.file;
  if (!f || typeof f.content !== 'string') return '';
  st.take('file_path', 'offset', 'limit'); st.told = true;
  return `<div class="st-file"><div class="st-h">${shFileA(shStr(f.filePath), f.startLine > 1 ? f.startLine : 0)}<span class="q">${esc(f.totalLines > f.numLines ? tt(`${f.startLine}–${f.startLine + f.numLines - 1} 行，共 ${f.totalLines} 行`, `lines ${f.startLine}–${f.startLine + f.numLines - 1} of ${f.totalLines}`) : tt(`${f.numLines || 0} 行`, `${f.numLines || 0} lines`))}</span></div><div class="st-tall">${shFence(f.content, shExt(shStr(f.filePath)))}</div></div>`;
});
// (a plan, or the list of what is to do)
shRead(st => {
  const k = ['todos', 'plan', 'steps', 'tasks'].find(k => Array.isArray(st.g[k]) && st.g[k].length && st.g[k].every(x => x && typeof x === 'object' && (x.status !== undefined || x.step || x.content)));
  if (!k) return '';
  st.take(k, 'explanation'); st.told = !st.bad;
  const plan = `${st.g.explanation ? shSaid(shStr(st.g.explanation)) : ''}${shPlanOf(st.g[k])}`;
  return st.bad ? `<div class="st-asked"><span class="q">${tt('它想改成这样，但没有改成：', 'What it wanted it to be; it was not changed:')}</span>${plan}</div>` : plan;  // (what was asked for is not how things stand)
});
// (questions, and what was answered)
shRead(st => {
  if (!Array.isArray(st.g.questions) || !st.g.questions.length) return '';
  st.take('questions');
  const got = st.m.answers && typeof st.m.answers === 'object' ? st.m.answers : null;
  if (got) st.told = true;
  return st.g.questions.map(q => {
    const say = shStr(q.question || q.title), a = got && got[say], all = (Array.isArray(q.options) ? q.options : []).map(o => shStr(o && (o.label || o.title)) || shStr(o));
    // (the answer names what was picked; several of them one behind the other, the longest name first: "Yes, after tests" is
    // not "Yes". What is left of it are the person's own words)
    const on = new Set(), longest = all.filter(Boolean).sort((x, y) => y.length - x.length), many = q.multiSelect !== false;
    const own = (Array.isArray(a) ? a.map(String) : [String(a ?? '')]).map(w => {
      if (all.includes(w)) { on.add(w); return ''; }
      let left = `, ${w}, `;
      for (const l of many ? longest : []) if (left.includes(`, ${l}, `)) { on.add(l); left = left.split(`, ${l}, `).join(', '); }
      return left.replace(/^(?:, )+|(?:, )+$/g, '');
    }).filter(w => w.trim());
    return `<div class="st-ask"><b>${esc(say)}</b><ul>${all.map(l => `<li class="${on.has(l) ? 'on' : ''}">${esc(l)}</li>`).join('')}</ul>${own.map(w => `<p>${esc(w)}</p>`).join('')}</div>`;
  }).join('');
});
// (a search on the net and what it found; a page that was read)
shRead(st => {
  const found = (Array.isArray(st.m.results) ? st.m.results : []).flatMap(r => (r && Array.isArray(r.content) ? r.content : [])).filter(r => r && r.url);
  if (!found.length) return '';
  st.take('query', 'mode'); st.told = true;
  return `<div class="st-find"><b>${esc(shStr(st.g.query))}</b>${shFound(found)}</div>`;
});
// (words for somebody: what a sub-agent was asked, a plan put to the person, a message)
shRead(st => ['description', 'summary', 'title', 'prompt', 'plan', 'message', 'explanation'].filter(k => typeof st.g[k] === 'string' && st.g[k].trim() && !st.has(k)).map(k => {
  st.take(k);
  const v = st.g[k];
  return v.length < 120 && !v.includes('\n') ? `<p class="st-say">${esc(v)}</p>` : `<div class="st-tall">${shSaid(v)}</div>`;
}).join(''));
// (files and addresses it was given)
shRead(st => ['file_path', 'path', 'notebook_path', 'file'].filter(k => typeof st.g[k] === 'string' && st.g[k] && !st.has(k)).map(k => { st.take(k); return `<div class="st-h">${shFileA(st.g[k], st.g.offset || 0)}</div>`; }).join('')
  + ['url', 'ref_id'].filter(k => /^https?:/i.test(st.g[k] || '') && !st.has(k)).map(k => { st.take(k); return `<div class="st-h">${shLink(st.g[k])}</div>`; }).join(''));
function shRest(g, taken) {
  const rows = Object.entries(g && typeof g === 'object' ? g : {}).filter(([k, v]) => !taken.has(k) && v !== '' && v != null);
  return rows.length ? `<div class="st-rows">${rows.slice(0, 40).map(([k, v]) => shRow2(k, typeof v === 'object' ? shFence(JSON.stringify(v, null, 2), 'json') : String(v).length > 200 || String(v).includes('\n') ? `<div class="st-tall">${shFence(String(v), '')}</div>` : esc(String(v)))).join('')}</div>` : '';
}
// (what came of it, in words: JSON as JSON, Markdown as Markdown, the rest as a terminal shows it)
function shWords(text, bad) {
  const t = text.trim();
  if (!t) return '';
  if (/^[[{]/.test(t) && t.length < 200000) { try { return `<div class="st-tall">${shFence(JSON.stringify(JSON.parse(t), null, 2), 'json')}</div>`; } catch (e) { /* it only begins like it */ } }
  if (!bad && t.length < 60000 && /^#{1,4} \S|^\s*[-*] \*\*|^\|.+\|$|^```/m.test(t)) return `<div class="st-tall">${shSaid(t)}</div>`;
  return shOut(text, bad);
}
function shStepHtml(s) {
  const words = typeof s.given === 'string' ? s.given : '', g = s.given && typeof s.given === 'object' ? s.given : {}, taken = new Set();
  const st = { name: s.name || '', g, m: s.more && typeof s.more === 'object' ? s.more : {}, words, text: s.text || '', bad: !!s.bad, code: s.code, headed: !!s.headed, told: false, gave: '', take: (...k) => k.forEach(x => taken.add(x)), has: k => taken.has(k) };
  const parts = SH_READ.map(read => { try { return read(st); } catch (e) { console.error('step', st.name, e); return ''; } }).filter(Boolean), rest = shRest(g, taken), came = st.told ? st.gave : shWords(st.text, st.bad);
  return `${parts.join('')}${rest}${came}${st.bad && !st.told ? `<div class="st-end"><b class="bad">${tt('失败', 'Failed')}</b></div>` : ''}${s.cut ? `<p class="hint">${tt('内容很长，只显示了开头。', 'It is long: only the beginning is shown.')}</p>` : ''}${s.text === null || s.text === undefined ? `<p class="hint">${tt('还没有结果。', 'Nothing has come of it yet.')}</p>` : ''}` || `<p class="hint">${tt('没有内容。', 'There is nothing in it.')}</p>`;
}
// (one that nothing has come of yet is asked for again as the conversation goes on, show.js's shAgain; until then it stays as it is)
SHOW.step = shKind({
  id: 'step', name: ['步骤', 'Step'],
  async draw(el, it, at) {
    const s = await shStepOf(it, at);
    if (!s) return false;
    el.innerHTML = shStepHtml(s);
    shNow(el, at && at.closest('#sess'));
    return true;
  },
});

// (one that was to show something and did not: in EL why, as of any step; and as what is opened in the place of that)
function shFailed(el, it, s, name) {
  const view = box => { box.classList.add('sh-step'); box.innerHTML = shStepHtml(s); };
  view(el);
  return new ShThing({ from: it.from, raw: s.text || '', name, ext: 'txt', failed: true, row: { ...SHOW.step, both: false, view } });
}

// ---------- a page put on claude.ai ----------
const shAddress = v => { let out = ''; (function go(x, deep) { if (out || deep > 5 || x == null) return; if (typeof x === 'string') { const m = /https:\/\/(?:[\w-]+\.)*claude\.(?:ai|site|com)\/[^\s"'<>)\]]+/.exec(x); if (m) out = m[0]; } else if (typeof x === 'object') for (const y of Object.values(x)) go(y, deep + 1); })(v, 0); return out; };
shKind({
  id: 'artifact', name: ['网页', 'Artifact'], sign: SHI.page, tool: ['Artifact', /^mcp__(?:claude-artifacts|claude_ai_[\w-]*rtifacts?)__(?:publish_files|publish_version|edit_version|create_from_type)$/],
  out: line => !/^Artifact\((?!\/.)/.test(line),  // (it is also asked for lists and for what is there: those are steps like any other)
  async draw(el, it, at) {
    const s = await shStepOf(it, at);
    if (!s) return false;
    const g = s.given || {}, m = s.more && typeof s.more === 'object' ? s.more : {}, url = shStr(m.url) || shAddress([m, s.text]);
    const files = [shStr(g.file_path), ...(Array.isArray(g.files) ? g.files : g.files && typeof g.files === 'object' ? Object.values(g.files) : []).map(f => shStr(f && (f.path || f)))].filter(Boolean), first = files.find(f => /\.html?$/i.test(f)) || files[0];
    if (s.bad || (!url && !first && !g.content)) { shFailed(el, it, s, shName(this)); return true; }
    it.file = typeof g.content === 'string' ? new ShThing({ from: it.from, raw: g.content, name: shStr(g.title) || 'index.html', ext: 'html' }) : first ? new ShThing({ from: it.from, path: first }) : null;
    const name = shStr(g.title) || shStr(m.title) || (it.file && it.file.name) || shName(this);
    el.innerHTML = `<div class="sh-card two"><span class="i">${SHI.page}</span><span class="w"><b>${esc(name)}</b><span class="q">${esc([url ? 'claude.ai' : '', it.file && it.file.path ? it.file.name : '', files.length > 1 ? tt(`${files.length} 个文件`, `${files.length} files`) : ''].filter(Boolean).join(' · '))}</span></span>${it.file ? `<button type="button" class="btn" data-sh="look">${phone() ? tt('在这里看', 'View here') : tt('在旁边看', 'View here')}</button>` : ''}${url ? `<a class="btn" href="${esc(url)}" target="_blank" rel="noopener">${tt('打开', 'Open')}</a>` : ''}</div>`;

  },
  acts: { look: el => shOpen(el.shIt.file, el) },
});

// ---------- what Codex says it has done, and what it offers ----------
const shDirOf = it => (it.arg && typeof it.arg === 'object' ? it.arg : {});
shKind({
  id: 'note', name: ['代码意见', 'Code comment'], dir: ['code-comment'], quick: () => true,
  draw(el, it) {
    const a = shDirOf(it), p = /\d/.exec(shStr(a.priority)), from = parseInt(a.start, 10) || 0, to = parseInt(a.end, 10) || 0;
    el.innerHTML = `<div class="st-h">${p ? `<em class="p${p[0]}" title="${tt('轻重，0 最重', 'How serious it is, 0 the most')}">P${p[0]}</em>` : ''}<b>${mdInline(shStr(a.title).replace(/^\[P\d\]\s*/, ''))}</b></div>${a.body ? shSaid(shStr(a.body)) : ''}${a.file ? `<div class="q">${shFileA(shStr(a.file), from, to)}</div>` : ''}`;
  },
});
const SH_GIT = { 'git-stage': ['已暂存改动', 'Changes staged'], 'git-commit': ['已提交', 'Committed'], 'git-push': ['已推送', 'Pushed'], 'git-create-branch': ['已建分支', 'Branch made'], 'git-create-pr': ['已开 PR', 'Pull request opened'] };
shKind({
  id: 'gitdid', name: ['Git', 'Git'], dir: Object.keys(SH_GIT), quick: () => true,
  draw(el, it) { const a = shDirOf(it); el.innerHTML = `<span class="sh-did">${I.check || ''}<b>${tt(...SH_GIT[it.named])}</b>${a.branch ? `<code>${esc(shStr(a.branch))}</code>` : ''}${a.url ? shLink(shStr(a.url), a.isDraft === true || a.isDraft === 'true' ? tt('看草稿', 'See the draft') : tt('打开', 'Open')) : ''}</span>`; },
});
shKind({
  id: 'offer', name: ['下一步', 'Next'], dir: ['codex-followup'], inline: true, quick: () => true,
  draw(el, it) { const a = shDirOf(it), say = shStr(a.prompt) || it.label; el.innerHTML = `<button type="button" class="btn sh-say" data-sh="say" title="${esc(tt('放进回复里：', 'Into the reply: ') + say)}">${esc(it.label || say)}</button>`; },
  acts: { say: el => shfPut(shStr(shDirOf(el.shIt).prompt) || el.shIt.label) },
});
shKind({ id: 'cited', name: ['文件', 'File'], dir: ['codex-file-citation'], inline: true, quick: () => true, draw(el, it) { const a = shDirOf(it); el.innerHTML = a.path ? shFileA(shStr(a.path), parseInt(a.line || a.start, 10) || 0) : esc(it.label || ''); if (a.purpose) el.firstChild.title = `${shStr(a.purpose)}\n${shStr(a.path)}`; } });
shKind({
  id: 'thread', name: ['会话', 'Session'], dir: ['created-thread'], quick: () => true,
  draw(el, it) {
    const a = shDirOf(it), id = shStr(a.threadId || a.clientThreadId), k = id && S && (S.kept || []).find(k => (k.convs || [k.conv]).includes(id));
    el.innerHTML = `<span class="sh-did">${I.check || ''}<b>${tt('新开了一个会话', 'A session was begun')}</b>${k ? `<a href="#/k/${esc(k.id)}">${esc(kTitle(k))}</a>` : ''}</span>`;
  },
});
shKind({ id: 'browsed', name: ['浏览器', 'Browser'], dir: ['browser-complete'], quick: () => true, draw(el, it) { const a = shDirOf(it), url = shStr(a.url); el.innerHTML = `<span class="sh-did">${I.check || ''}<b>${tt('浏览器里做完了', 'Done in the browser')}</b>${url ? shLink(url, shStr(a.title) || SH_HOST(url)) : a.title ? esc(shStr(a.title)) : ''}</span>`; } });
