// Sturnus: what the agents of this machine can use (the built-in plugin `tools`, crates/tools). Two places:
//
// - 「工具」 (`#/tools`, one opened: `#/tools/<id>`), in the row over the sessions' list after 「统计」: a line a tool, the
//   person's own first and what was installed folded under them. A line opened says how the tool is used, which keys it
//   needs, what it does outside this machine, and who used it.
// - On the desk, a card that is called up: the few used last; one pulled out of it is a card of its own, a sentence and
//   what can be pulled from it.
//
// Drawn from GET /api/tools (`?id=` for one), asked for only while something of it is in sight, twice a minute at most.
// Every word the deck sends is escaped before it is drawn, and only what has the shape the deck gives is drawn at all.
//
// Carried in the program and given to the page only while the plugin is on (plug.js loads it after the page's own
// scripts).

'use strict';

// (`came`: when what is held was asked for; `turn`: how often the person said whose a tool is; `sought`: since when the
// tool of the address is looked for in the list)
const TL = { rows: null, names: {}, days: 30, tried: -1e9, came: 0, turn: 0, busy: false, failed: false, one: {}, open: new Set(), doc: new Set(), all: new Set(), at: '', sought: 0 };
const TL_ID = /^(skill|plugin|script):[^\s/"<>\\]{1,120}$/, TL_HASH = /^#\/tools(?:\/([^/]+))?$/;
const TL_ICON = '<svg viewBox="0 0 20 20"><path d="M12.6 4.1a3.6 3.6 0 0 0-4.500 4.500l-4.300 4.300a1.500 1.500 0 0 0 0 2.100l1.200 1.200a1.500 1.500 0 0 0 2.100 0l4.300-4.300a3.600 3.600 0 0 0 4.500-4.500l-2.300 2.300-2.300-.900-.900-2.300z"/></svg>';
const TL2 = { parseRoute: window.parseRoute, dkCardKey: window.dkCardKey };
const TL_EVERY = 30000;

// ---------- what came, brought into shape as it is taken ----------
const tlS = v => (typeof v === 'string' ? v : ''), tlN = v => (typeof v === 'number' && isFinite(v) && v > 0 ? v : 0), tlO = v => (v && typeof v === 'object' && !Array.isArray(v) ? v : {}), tlL = v => (Array.isArray(v) ? v : []);
function tlRow(x) {
  x = tlO(x);
  const u = tlO(x.uses), c = tlO(x.count);
  return TL_ID.test(tlS(x.id)) ? { id: x.id, kind: x.id.split(':')[0], name: tlS(x.name), text: tlS(x.text), unread: x.unread === true, own: x.own === true, from: tlS(x.from), version: tlS(x.version), off: x.off === true,
    agents: tlL(x.agents).filter(a => a === 'claude' || a === 'codex'),
    keys: tlL(x.keys).map(tlO).map(k => ({ name: tlS(k.name), at: tlS(k.at), backup: tlS(k.backup), can: tlS(k.can) })), acts: tlL(x.acts).map(tlO).map(a => ({ what: tlS(a.what), ask: tlS(a.ask) })),
    uses: { n: tlN(u.n), sessions: tlN(u.sessions), day: tlN(u.day), last: tlN(u.last), by: tlS(u.by) }, count: { n: tlN(c.n), last: tlN(c.last) } } : null;
}
function tlWhole(x) {
  const r = tlRow(x);
  return r && { ...r, places: tlL(x.places).map(tlO).map(p => ({ agent: tlS(p.agent), path: tlS(p.path), leads: tlS(p.leads) })), files: tlL(x.files).filter(f => typeof f === 'string'), mcp: x.mcp === true, doc: tlS(x.doc), cut: x.cut === true,
    inside: tlL(x.inside).map(tlO).map(i => ({ command: i.command === true, name: tlS(i.name), text: tlS(i.text) })),
    who: tlL(x.who).map(tlO).map(w => ({ kept: tlS(w.kept), n: tlN(w.n), last: tlN(w.last), bad: tlN(w.bad), looked: tlN(w.looked), what: tlL(w.what).filter(a => Array.isArray(a)).map(a => [tlS(a[0]), tlN(a[1])]) })) };
}
const tlNames = j => { for (const [k, v] of Object.entries(tlO(j.names))) if (typeof v === 'string') TL.names[k] = v; };

// ---------- reading ----------
const tlNow = () => performance.now();
async function tlLoad() {
  if (TL.busy || document.hidden || tlNow() - TL.tried < TL_EVERY) return;
  const asked = TL.tried = tlNow(), turn = TL.turn;
  TL.busy = true;
  let j = null;
  try { j = await dkGet('/api/tools'); } catch {}
  TL.busy = false;
  // (it may not know yet what the person said meanwhile: it is asked for again, if it is still looked at)
  if (turn !== TL.turn) { TL.tried = -1e9; if (S) render(); return; }
  TL.failed = !j || j.ok !== true || !Array.isArray(j.tools);
  if (!TL.failed) { TL.rows = j.tools.map(tlRow).filter(Boolean); TL.came = asked; TL.days = tlN(j.days) || 30; tlNames(j); }
  else if (typeof plugLoad === 'function') plugLoad();  // (perhaps another window switched the plugin off: the page asks which are on)
  if (S) render();
}
async function tlOne(id) {
  const o = TL.one[id] = TL.one[id] || { v: null, tried: -1e9, came: 0, busy: false, gone: false, failed: false };
  if (o.busy || document.hidden || tlNow() - o.tried < TL_EVERY) return;
  const asked = o.tried = tlNow();
  o.busy = true;
  let j = null;
  try { j = await dkGet(`/api/tools?id=${encodeURIComponent(id)}`); } catch {}
  o.busy = false;
  // (there is no such tool any more: nothing of it is kept; an answer that did not come leaves what was there, and says so)
  const v = j && j.ok === true && tlWhole(tlO(j.tool));
  o.gone = !!j && j.ok === true && j.tool === null; o.failed = !v && !o.gone;
  if (!o.failed) o.came = asked;
  if (v) { o.v = v; tlNames(j); } else if (o.gone) o.v = null;
  if (S) render();
}
// (the tool ID as it was told last: what the list says of it is taken where that came after its details; what its file
// says stays where the list did not read it, as it may with a great many of them)
function tlOf(id) {
  const t = (TL.rows || []).find(x => x.id === id) || null, o = TL.one[id] || { v: null, came: 0, gone: false };
  if (TL.came <= o.came) return { v: o.v, gone: o.gone };
  const { text, unread, keys, acts } = o.v || {};
  return { v: t && o.v ? { ...o.v, ...t, ...(t.unread && { text, unread, keys, acts }) } : t, gone: !t };
}

// ---------- words ----------
const tlOld = () => `<p class="tls-foot old">${tt('刚才没读到，下面是上次读到的。', 'It could not be read just now: this was read before.')}</p>`;
const tlPart = () => `<p class="tls-foot old">${tt('刚才没读全，下面有些是上次读到的。', 'Not all of it could be read just now: some of this was read before.')}</p>`;
const tlUnread = () => tt('它的说明没读到。', 'Its file could not be read.');
const tlLabel = t => (t.kind === 'plugin' ? t.name.split('@')[0] : t.name);
const tlSession = id => (S.kept || []).find(k => k.id === id) || null;
function tlWho(id) {  // (a session by its name, and the way to it while it is there)
  const k = tlSession(id), name = k ? kTitle(k) : TL.names[id] || tt('一条已经不在的会话', 'A session that is gone');
  return k ? `<a href="${dkK(k.id)}" data-tls-key="s:${esc(k.id)}">${mark(k.kind, '', 'xs')}<b>${esc(name)}</b></a>` : `<span><b>${esc(name)}</b></span>`;
}
const tlUsed = t => (t.uses.n ? tt(`${t.uses.n} 次`, `${t.uses.n}`) : '');
const tlWhat = w => w.what.map(([x, n]) => `${x === 'read' ? tt('读了说明', 'read it') : x}${n > 1 ? ` ×${n}` : ''}`).join(tt('、', ', '));
// (how a session's last uses ended, where that could be told: so it is said of how many that is; FEW: only what went wrong)
function tlEnd(w, few) {
  if (!w.looked || (few && !w.bad)) return '';
  const say = w.n < 2 ? (w.bad ? tt('报错了', 'an error') : tt('没有报错', 'no error')) : w.bad ? tt(`${w.bad} 次报错`, `${w.bad} in error`) : w.looked < w.n ? tt(`${w.looked} 次没有报错`, `${w.looked} without error`) : tt('都没有报错', 'none in error');
  return `<em class="${w.bad ? 'bad' : 'fine'}" title="${tt(`最近几次里，看得出结果的有 ${w.looked} 次`, `Of the last uses, ${w.looked} say how they ended`)}">${say}</em>`;
}
// (the person's own by when each was last used, by its sessions or as Claude Code counted it; then by name)
const tlLast = t => Math.max(t.uses.last, t.count.last);
const tlSort = l => l.slice().sort((a, b) => tlLast(b) - tlLast(a) || a.name.localeCompare(b.name));
const TL_GROUPS = [
  ['own', '你自己的', 'Your own', t => t.own && t.kind !== 'plugin'],
  ['skills', '装来的技能', 'Skills installed', t => !t.own && t.kind === 'skill'],
  ['plugins', '插件', 'Plugins', t => t.kind === 'plugin'],
];

// ---------- the page 「工具」 ----------
window.parseRoute = function () {
  const m = location.hash.match(TL_HASH);
  if (!m) return TL2.parseRoute();
  let id = '';
  try { id = decodeURIComponent(m[1] || ''); } catch {}
  return { name: 'tools', id: TL_ID.test(id) ? id : '' };
};
DKPLUG.pages.tools = { zh: '工具', en: 'Tools', build: tlBuild, draw: tlDraw };
function tlBuild() {
  $('#view').innerHTML = `<div class="page tls"><div class="h-title"><h2>${tt('工具', 'Tools')}</h2><span class="sub">${tt('这台机器上的 agent 能用的技能、插件和脚本：怎么用，谁用过，要哪把密钥，会不会动到外面', 'The skills, plugins and scripts the agents of this machine can use: how, by whom, with which key, and what they do outside')}</span></div>
    <div id="tlList"></div><p class="tls-foot">${tt('「谁用过」是从会话记录里认出来的：按名字调用的技能、运行的脚本、Codex 读过的说明、插件的工具。绕开这些的用法认不出来，所以可能不全。报没报错，只有从结果看得出来时才写。', 'Who used a tool is told from the record of the conversations: a skill called by name, a script that was run, instructions Codex read, a plugin’s tool. Use by any other way is not seen, so this may not be all. Whether it ended in an error is said only where its result tells.')}</p></div>`;
  TL.at = route.id || '';
  const t = TL.at && (TL.rows || []).find(x => x.id === TL.at);
  TL.sought = TL.at && !t ? tlNow() : 0;  // (opened at a tool that is not known yet: its group is unfolded once it is)
  if (t) tlUnfold(t);
  for (const k of Object.keys(sig)) if (k.startsWith('tls-')) delete sig[k];
  tlLoad();
}
function tlUnfold(t) { const g = TL_GROUPS.find(x => x[3](t)); if (g && g[0] !== 'own') TL.open.add(g[0]); }
function tlDraw() {
  const box = $('#tlList');
  if (!box) return tlBuild(), tlDraw();
  tlLoad();
  if (TL.at && (!TL.rows || TL.rows.some(t => t.id === TL.at))) tlOne(TL.at);
  if (!TL.rows) return void draw('tls-list', [0, TL.failed, LANG], () => { box.innerHTML = `<p class="tls-foot">${TL.failed ? tt('读不到，稍后再试。', 'They could not be read; it is tried again shortly.') : tt('读取中……', 'Loading…')}</p>`; });
  if (TL.sought) { const t = TL.rows.find(x => x.id === TL.at); if (t) tlUnfold(t); if (t || TL.came >= TL.sought) TL.sought = 0; }
  const o = TL.one[TL.at] || {}, titles = [...new Set([...TL.rows.map(t => t.uses.by), ...((o.v || {}).who || []).map(w => w.kept)])].map(id => { const k = tlSession(id); return k ? [kTitle(k), k.kind] : TL.names[id]; });
  draw('tls-list', [TL.rows, TL.failed, TL.at, o.v, o.gone, o.failed, [...TL.open], [...TL.doc], [...TL.all], titles, Math.floor(Date.now() / 60000), LANG], () => {
    // (what is being read stays where it is: the instructions' place in their box, and the focus)
    const held = box.querySelector('.tls-doc'), top = held && held.dataset.of === TL.at ? held.scrollTop : 0, act = document.activeElement, on = act && box.contains(act) ? act.closest('[data-tls-key]') : null, key = on ? on.dataset.tlsKey : '';
    box.innerHTML = (TL.failed ? tlOld() : '') + TL_GROUPS.map(([k, zh, en, is]) => {
      const l = tlSort(TL.rows.filter(is)), fold = k !== 'own', open = !fold || TL.open.has(k), used = l.filter(t => t.uses.n).length;
      if (!l.length) return fold ? '' : `<section class="tls-g"><p class="tls-foot">${tt('还没有你自己写的技能。写好的放进 ~/.claude/skills 或 ~/.codex/skills，就会出现在这里。', 'No skill of your own yet. One put into ~/.claude/skills or ~/.codex/skills appears here.')}</p></section>`;
      const say = `<b>${tt(zh, en)}</b><span class="n">${l.length}</span>${fold ? `<small>${used ? tt(`${TL.days} 天里用过 ${used} 个`, `${used} used in ${TL.days} days`) : tt(`${TL.days} 天里没有用过`, `none used in ${TL.days} days`)}</small>` : ''}`;
      return `<section class="tls-g${open ? ' on' : ''}">${fold ? `<button type="button" class="tls-gh" data-tls-group="${k}" data-tls-key="g:${k}" aria-expanded="${open}">${say}<span class="chev">${I.chev}</span></button>` : `<div class="tls-gh">${say}</div>`}
        ${open ? `<div class="tls-t"><div class="tls-r th" aria-hidden="true"><span>${tt('名字和用途', 'Name and purpose')}</span><span>${tt('谁能用', 'For')}</span><span>${tt('密钥', 'Keys')}</span><span>${tt('对外操作', 'Outside')}</span><span class="r">${tt(`${TL.days} 天里`, `${TL.days} days`)}</span><span>${tt('上次', 'Last used')}</span><span></span></div>${l.map(tlLine).join('')}</div>` : ''}</section>`;
    }).join('');
    const doc = box.querySelector('.tls-doc'), back = key && [...box.querySelectorAll('[data-tls-key]')].find(x => x.dataset.tlsKey === key);
    if (doc) doc.scrollTop = top;
    if (back) back.focus({ preventScroll: true });
  });
}
function tlLine(t) {
  const on = TL.at === t.id, bare = !t.own ? '' : `<i class="no">${t.unread ? tt('没读到', 'not read') : tt('没写', 'not said')}</i>`, ask = t.acts.some(a => a.ask), last = tlLast(t), k = t.uses.by && tlSession(t.uses.by), by = t.uses.last < last ? '' : k ? kTitle(k) : TL.names[t.uses.by] || '';  // (Claude Code's own count names no session)
  const acts = t.acts.length ? `<span class="a" title="${esc(t.acts.map(a => a.what).join('\n'))}">${esc(t.acts[0].what)}</span>${t.acts.length > 1 ? `<small>+${t.acts.length - 1}</small>` : ''}${ask ? `<em>${tt('先问你', 'asks you')}</em>` : ''}` : bare;
  return `<div class="tls-i${on ? ' on' : ''}${t.off ? ' off' : ''}"><button type="button" class="tls-r" data-tls="${esc(t.id)}" data-tls-key="${esc(t.id)}" aria-expanded="${on}">
      <span class="tls-c-nm"><b>${esc(tlLabel(t))}</b>${t.off ? `<em>${tt('停用', 'off')}</em>` : ''}<span class="t">${t.unread ? tlUnread() : esc(t.text)}</span></span>
      <span class="tls-c-ag">${t.agents.map(a => mark(a, '', 'xs')).join('') || `<small>${tt('命令行', 'by hand')}</small>`}</span>
      <span class="tls-c-ky">${t.keys.length ? `<span class="a" title="${esc(t.keys.map(x => x.name).join('\n'))}">${esc(t.keys[0].name)}</span>${t.keys.length > 1 ? `<small>+${t.keys.length - 1}</small>` : ''}` : bare}</span>
      <span class="tls-c-ac">${acts}</span><span class="r tls-c-us">${tlUsed(t)}</span>
      <span class="tls-c-ls"${by ? ` title="${esc(by)}"` : ''}>${last ? esc(agoT(last)) : ''}</span><span class="chev">${I.chev}</span></button>${on ? tlOpen(t) : ''}</div>`;
}
const tlCode = s => `<code>${esc(s)}</code>`;
const tlKeyHtml = k => `<li><b>${esc(k.name)}</b><dl>${[[tt('放在', 'Kept in'), k.at], [tt('备份', 'Copy'), k.backup], [tt('能做什么', 'Rights'), k.can]].filter(x => x[1]).map(([a, b]) => `<dt>${a}</dt><dd>${esc(b)}</dd>`).join('')}</dl></li>`;
const tlActHtml = a => `<li><b>${esc(a.what)}</b><span class="${a.ask ? 'ask' : 'free'}">${a.ask ? tt(`先问你：${esc(a.ask)}`, `Asks you first: ${esc(a.ask)}`) : tt('不用问你', 'Does not ask')}</span></li>`;
const tlWhoHtml = (w, few) => `<li>${tlWho(w.kept)}<span class="w">${esc(tlWhat(w))}</span>${tlEnd(w, few)}<span class="n">${tt(`${w.n} 次`, `${w.n}×`)}</span><time>${esc(agoT(w.last))}</time></li>`;
function tlHow(t) {  // (how it is called: by saying what is wanted, or by its name)
  const n = tlLabel(t), ways = [t.agents.includes('claude') ? `${tlCode('/' + n)} <small>Claude Code</small>` : '', t.agents.includes('codex') ? `${tlCode('$' + n)} <small>Codex</small>` : ''].filter(Boolean).join('');
  return t.kind === 'skill' ? `<p class="tls-how">${tt('直接说要做的事，agent 会自己用上。点名用：', 'Say what you want done and the agent uses it by itself. By name: ')}${ways}</p>` : '';
}
function tlOpen(t) {
  const o = TL.one[t.id] || {}, v = o.v && tlOf(t.id).v;
  if (!v) return `<div class="tls-o"><p class="tls-foot">${o.gone ? tt('没有这个工具了。', 'This tool is gone.') : o.failed ? tt('读不到它的详情，稍后再试。', 'Its details could not be read; it is tried again shortly.') : tt('读取中……', 'Loading…')}</p></div>`;
  const sec = (zh, en, body) => (body ? `<section><h4>${tt(zh, en)}</h4>${body}</section>` : ''), all = TL.all.has(t.id), few = l => (all ? l : l.slice(0, 8));
  const more = l => (l.length > 8 ? `<button type="button" class="tls-more" data-tls-all="${esc(t.id)}" data-tls-key="all:${esc(t.id)}">${all ? tt('收起', 'Show fewer') : tt(`另外 ${l.length - 8} 个`, `${l.length - 8} more`)}</button>` : '');
  const written = t.own && t.kind === 'skill', keyNone = !written ? '' : v.unread ? tlUnread() : tt('它的说明里没写。', 'Its file does not say.'), docOn = TL.doc.has(t.id);
  const places = v.places.map(p => `<li>${p.agent ? `${mark(p.agent, '', 'xs')}` : ''}${tlCode(p.path)}${p.leads ? `<small>${tt('实际在', 'is')} ${tlCode(p.leads)}</small>` : ''}</li>`).join('');
  const counted = v.count.n ? tt(`Claude Code 自己数的：一共 ${v.count.n} 次，最近一次：${agoT(v.count.last)}。`, `Claude Code’s own count: ${v.count.n} in all, last ${agoT(v.count.last)}.`) : '';
  return `<div class="tls-o">${o.failed ? tlPart() : ''}<div class="tls-c">
      ${sec('怎么用', 'How it is used', `<p>${esc(v.text) || (v.unread ? tlUnread() : tt('它没有写用途。', 'It does not say what it is for.'))}</p>${tlHow(t)}${v.doc ? `<button type="button" class="tls-more" data-tls-doc="${esc(t.id)}" data-tls-key="doc:${esc(t.id)}" aria-expanded="${docOn}">${docOn ? tt('收起完整说明', 'Hide its instructions') : tt('看完整说明', 'Its instructions, whole')}</button>${docOn ? `<div class="tls-doc" data-of="${esc(t.id)}" data-tls-key="text:${esc(t.id)}" tabindex="0">${md(v.doc)}</div>${v.cut ? `<p class="tls-how">${tt('说明很长，这里是前面的 6 万字，全文在它的 SKILL.md 里。', 'It is long: these are its first 60,000 characters; all of it is in its SKILL.md.')}</p>` : ''}` : ''}` : ''}`)}
      ${sec('里面有', 'What it holds', v.inside.length || v.mcp ? `<ul class="tls-in">${few(v.inside).map(i => `<li>${tlCode((i.command ? '/' : '') + i.name)}<span>${esc(i.text)}</span></li>`).join('')}${v.mcp ? `<li><b>MCP</b><span>${tt('带一组可以直接调用的工具', 'brings tools that are called directly')}</span></li>` : ''}</ul>${more(v.inside)}` : '')}
      ${sec('在哪里', 'Where it is', `<ul class="tls-pl">${places}</ul>${v.files.length ? `<p class="tls-how">${tt('它的程序：', 'Its programs: ')}${v.files.map(tlCode).join(' ')}</p>` : ''}${v.from || v.version ? `<p class="tls-how">${v.from ? `${tt('来自', 'From')} ${esc(v.from)}` : ''}${v.version ? ` · ${esc(v.version)}` : ''}</p>` : ''}
        ${t.kind === 'skill' ? `<button type="button" class="tls-more" data-tls-own="${t.own ? 0 : 1}" data-id="${esc(t.id)}" data-tls-key="own:${esc(t.id)}">${t.own ? tt('这不是我自己的，放到「装来的技能」', 'Not mine: put it with the installed ones') : tt('这是我自己的', 'This one is mine')}</button>` : ''}`)}
    </div><div class="tls-c">
      ${sec('谁用过', 'Who used it', `${v.who.length ? `<ul class="tls-who">${v.who.map(w => tlWhoHtml(w)).join('')}</ul>` : `<p class="no">${tt(`${TL.days} 天里没有认出来的使用。`, `No use seen in ${TL.days} days.`)}</p>`}${counted ? `<p class="tls-how">${counted}</p>` : ''}`)}
      ${sec('密钥', 'Keys', v.keys.length ? `<ul class="tls-ky">${v.keys.map(tlKeyHtml).join('')}</ul><p class="tls-how">${tt('这里只有名字和位置，Sturnus 不打开密钥。', 'Names and places only: Sturnus never opens a key.')}</p>` : keyNone && `<p class="no">${keyNone}</p>`)}
      ${sec('对外操作', 'Outside this machine', v.acts.length ? `<ul class="tls-ac">${v.acts.map(tlActHtml).join('')}</ul><p class="tls-how">${tt('这是它自己写明的规矩，Sturnus 只标出来，不拦。', 'The tool’s own word: Sturnus shows it, and stops nothing.')}</p>` : keyNone && `<p class="no">${keyNone}</p>`)}
    </div></div>`;
}

// ---------- the desk: what is called up ----------
DKPLUG.cards.push(/^tools$/, /^tool:(skill|plugin|script):[^\s/"<>\\]{1,120}$/);
DKPLUG.docks.push({ key: 'tools', href: '#/tools', zh: '工具', en: 'Tools' });
window.dkCardKey = function (href) {
  const m = String(href || '').match(TL_HASH);
  if (!m) return TL2.dkCardKey(href);
  let id = '';
  try { id = decodeURIComponent(m[1] || ''); } catch {}
  return TL_ID.test(id) ? `tool:${id}` : 'tools';
};
const tlHref = id => `#/tools/${encodeURIComponent(id)}`;
const tlNone = () => `<div class="dk-none">${TL.failed ? tt('读不到，稍后再试。', 'They could not be read; it is tried again shortly.') : tt('读取中……', 'Loading…')}</div>`;
DKC.tools = function () {
  const all = tlSort(TL.rows || []), few = all.filter(tlLast).slice(0, 7), day = all.filter(t => Date.now() / 1000 - tlLast(t) < 86400).length;
  return { title: tt('工具', 'Tools'), n: day ? tt(`一天内用过 ${day} 个`, `${day} used within a day`) : '', href: '#/tools', load: () => tlLoad(),
    sig: () => [TL.failed, few.map(t => [t.id, t.text, tlLast(t), dkSurfHas('tool:' + t.id)]), day, all.length, Math.floor(Date.now() / 60000), LANG],
    html: () => (!TL.rows ? tlNone() : `<div class="dk-sheet in">${TL.failed ? tlOld() : ''}${few.map(t => `<div class="dk-pull mt${dkSurfHas('tool:' + t.id) ? ' on' : ''}"><a class="dk-pullh" href="${tlHref(t.id)}"><b>${esc(tlLabel(t))}</b><span class="t">${esc(t.text)}</span><time>${tlLast(t) ? dkDur(Date.now() / 1000 - tlLast(t)) : ''}</time><span class="chev">${I.chev}</span></a></div>`).join('') || `<div class="dk-none">${tt('还没有用过的工具。', 'No tool was used yet.')}</div>`}
      <a class="dk-pullh more" href="#/tools" data-dk-full><b>${tt(`全部 ${TL.rows.length} 个`, `All ${TL.rows.length}`)}</b><span class="t">${tt('技能、插件和脚本', 'skills, plugins and scripts')}</span></a></div>`) };
};
DKC.tool = function (id) {
  const o = TL.one[id] || {}, { v, gone } = tlOf(id), key = x => `tl:${x}:${id}`, on = x => DK.th.has(key(x)), old = o.failed || (TL.failed && !o.v);  // (OLD: some of it was not read now)
  return { title: v ? tlLabel(v) : id.split(':').slice(1).join(':'), href: tlHref(id), load: () => { tlLoad(); tlOne(id); },
    sig: () => [v, gone, o.failed, old, !!o.v, ['who', 'keys', 'acts', 'how'].map(on), ((v || {}).who || []).map(w => { const k = tlSession(w.kept); return k ? kTitle(k) : TL.names[w.kept]; }), Math.floor(Date.now() / 60000), LANG],
    html: () => {
      if (!v) return gone ? `<div class="dk-none">${tt('没有这个工具了。', 'This tool is gone.')}</div>` : tlNone();
      const who = v.who || [], bad = !old && who.reduce((n, w) => n + w.bad, 0), head = (a, b, c = '') => `<b>${a}</b><span class="t">${b}</span>${c ? `<time>${c}</time>` : ''}`;
      const th = [
        v.uses.n ? dkThread(key('who'), head(tt('谁用过', 'Who used it'), tt(`${v.uses.sessions} 条会话，${v.uses.n} 次`, `${v.uses.sessions} session${v.uses.sessions > 1 ? 's' : ''}, ${v.uses.n}×`) + (bad ? ` · <em class="tls-bad">${tt('有报错', 'an error')}</em>` : ''), dkDur(Date.now() / 1000 - v.uses.last)), () => `<ul class="tls-who sm">${who.slice(0, 6).map(w => tlWhoHtml(w, true)).join('') || `<li>${o.failed ? tt('读不到，稍后再试。', 'It could not be read; it is tried again shortly.') : tt('读取中……', 'Loading…')}</li>`}</ul>`) : '',
        v.keys.length ? dkThread(key('keys'), head(tt('密钥', 'Keys'), esc(v.keys.map(k => k.name).join(tt('、', ', ')))), () => `<ul class="tls-ky">${v.keys.map(tlKeyHtml).join('')}</ul>`) : '',
        v.acts.length ? dkThread(key('acts'), head(tt('对外操作', 'Outside'), esc(v.acts.map(a => a.what).join(tt('、', ', ')))), () => `<ul class="tls-ac">${v.acts.map(tlActHtml).join('')}</ul>`) : '',
        v.kind === 'skill' ? dkThread(key('how'), head(tt('怎么用', 'How it is used'), tt('直接说要做的事', 'say what you want done')), () => tlHow(v)) : '',
      ].filter(Boolean).join('');
      return `${old ? tlPart() : ''}<p class="dk-auxt tls-say">${v.unread ? tlUnread() : esc(v.text)}</p>${th ? `<div class="dk-ths">${th}</div>` : ''}`;
    } };
};

// ---------- what is pressed ----------
DKPLUG.chips.push({ key: 'tools', href: '#/tools', zh: '工具', en: 'Tools', at: ['tools'], icon: TL_ICON, say: () => tt('工具：agent 能用的技能、插件和脚本', 'Skills, plugins and scripts the agents can use') });
// (which one is open, ID or none, and the address with it: the page stays where it is, it is not built anew)
function tlAt(id) {
  TL.at = id; TL.sought = 0;
  history.replaceState(null, '', id ? tlHref(id) : '#/tools'); routedAt = location.hash;
  route = parseRoute();
}
document.addEventListener('click', e => {
  const q = s => e.target.closest && e.target.closest(s);
  let el;
  if ((el = q('[data-tls]'))) {
    tlAt(TL.at === el.dataset.tls ? '' : el.dataset.tls);
    render();
  } else if ((el = q('[data-tls-group]'))) {
    // (folded over the one that is open, that is closed with it)
    const k = el.dataset.tlsGroup, g = TL_GROUPS.find(x => x[0] === k), t = (TL.rows || []).find(x => x.id === TL.at);
    if (!TL.open.delete(k)) TL.open.add(k); else if (g && t && g[3](t)) tlAt('');
    render();
  }
  else if ((el = q('[data-tls-doc]'))) { const k = el.dataset.tlsDoc; if (!TL.doc.delete(k)) TL.doc.add(k); render(); }
  else if ((el = q('[data-tls-all]'))) { const k = el.dataset.tlsAll; if (!TL.all.delete(k)) TL.all.add(k); render(); }
  else if ((el = q('[data-tls-own]'))) {
    const id = el.dataset.id, own = el.dataset.tlsOwn === '1';
    el.disabled = true;
    post('tools', { id, own }).then(j => {
      el.disabled = false;
      if (!j || !j.ok) return;
      const t = (TL.rows || []).find(x => x.id === id);
      TL.turn += 1; TL.tried = -1e9;
      if (t) { t.own = own; TL.rows = TL.rows.slice(); tlUnfold(t); }
      toast(own ? tt(`${id.slice(6)} 放到「你自己的」了`, `${id.slice(6)} is with your own now`) : tt(`${id.slice(6)} 放到「装来的技能」了`, `${id.slice(6)} is with the installed ones now`));
      render();  // (which reads it again, if it is still looked at)
    });
  }
});

// (opened at this page: the scripts before this one read the address as they know it)
if (TL_HASH.test(location.hash)) { route = parseRoute(); if (S) build(); }
dkPlugged();
if (S) render();
