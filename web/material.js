// Sturnus: a project's material (docs/design/briefs/69-connectors.md): the documents kept elsewhere that its agents
// should know of, each a link and one line of the person's on what it is. A block on the project's own page, which
// every new session of the project is told of as it begins (the deck does that: crates/deck/src/material.rs); and an
// address that opens the page at the block, #/m/ID/material.
//
// Which of the agents has no way to a service these documents lie with is said under them, by the plugin that knows it
// (`DKX.reach`, crates/tools/web/tools.js).
//
// Loaded before files.js, so that the block stands under the pages and files and above the package. What it asks the
// deck is GET /api/material?id=ID; what the person does goes as the action `material`, which answers with the list as
// it is then. Every word is escaped before it is written into the page, and a link is drawn as one only when it is a
// whole http or https address.

'use strict';

// (`of`: each project's list as last read; `form`: the one open, for a new line or for the line `was`, which stood at
// `at` and said `had`, on the lists of the projects `on`, with what is typed; `shown`: that line as the form was last
// drawn over it, null when it was there no more; `apart`: it was there no more, and one of the projects it stood for is
// parted from this one; `part`: what was sent is kept and something was typed since; `gone`: the line taken away last,
// with all the deck says of where it was, until something else is done; `wide`: the projects whose whole list is shown;
// `ime`: an input method is composing in the form)
const MT = { of: {}, form: null, gone: null, wide: new Set(), going: false, ime: false, focus: '' };
// (whose a line is: projects made one are shown as one list)
const mtOn = x => (Array.isArray(x.on) ? x.on.map(String) : []);
const MT2 = { parseRoute: window.parseRoute, render: window.render, brief: DKX.brief, briefSig: DKX.briefSig };
const MT_ROWS = 5;  // (lines shown before 「还有 N 条」)
const MT_SIGN = {
  folder: '<svg viewBox="0 0 20 20"><path d="M3.500 6a1.500 1.500 0 0 1 1.500-1.500h3l1.700 2H15A1.500 1.500 0 0 1 16.500 8v6A1.500 1.500 0 0 1 15 15.500H5A1.500 1.500 0 0 1 3.500 14z"/></svg>',
  doc: '<svg viewBox="0 0 20 20"><path d="M6 3.5h5.5L15 7v9.5H6zM11.5 3.5V7H15M8.5 10.5h4M8.5 13h4"/></svg>',
  sheet: '<svg viewBox="0 0 20 20"><rect x="3.5" y="4.5" width="13" height="11" rx="1.5"/><path d="M3.5 8.5h13M3.5 12h13M8.5 4.5v11"/></svg>',
  slides: '<svg viewBox="0 0 20 20"><rect x="3.5" y="4" width="13" height="9" rx="1.5"/><path d="M10 13v3M7 16.5h6"/></svg>',
  notes: '<svg viewBox="0 0 20 20"><rect x="4.5" y="3.5" width="11" height="13" rx="1.500"/><path d="M7.500 3.500v13M10 7.500h3M10 10.500h3"/></svg>',
  talk: '<svg viewBox="0 0 20 20"><path d="M4 5.500h12v8H9l-3 2.500v-2.500H4z"/></svg>',
  web: '<svg viewBox="0 0 20 20"><circle cx="10" cy="10" r="6.500"/><path d="M3.500 10h13M10 3.500c4 4 4 9 0 13M10 3.500c-4 4-4 9 0 13"/></svg>',
};
const MT_KIND = { 'drive-folder': 'folder', gsheet: 'sheet', gslides: 'slides', onenote: 'notes', slack: 'talk', web: 'web', github: 'web' };
// (where a document lies, in a word: its sign says of what kind it is, and its title says it whole)
const MT_AT = { 'google drive': 'Drive', onenote: 'OneNote', 'microsoft 365': 'OneDrive', notion: 'Notion', slack: 'Slack', figma: 'Figma', linear: 'Linear', atlassian: 'Atlassian' };
const mtAtName = x => (Object.prototype.hasOwnProperty.call(MT_AT, x.of) ? MT_AT[x.of] : String(x.name || ''));
const mtSign = k => MT_SIGN[Object.prototype.hasOwnProperty.call(MT_KIND, k) ? MT_KIND[k] : 'doc'];
const mtHref = u => (/^https?:\/\/[^\s<>"'`\\]+$/i.test(String(u || '')) ? esc(u) : '');

// ---------- the address ----------
const mtAt = () => location.hash.match(/^#\/m\/([^/]+)\/material$/);
window.parseRoute = function () {
  const m = mtAt();
  return m ? { name: 'matter', id: pkDec(m[1]), tab: 'tree', sel: null, to: 'material' } : MT2.parseRoute();
};

// ---------- reading ----------
function mtState(id) { return MT.of[id] || (MT.of[id] = { v: null, at: 0, busy: false, gen: 0, lang: '', none: false }); }
// (what was read for ID, as long as it is ID's own: an answer of the time it was made one with another names that one)
const mtV = id => { const { v } = mtState(id); return v && v.id === plId(id) ? v : null; };
// (an answer asked for before the person changed something says what was: it is not shown, and the page asks again)
async function mtLoad(id, force) {
  if (!id) return;
  const c = mtState(id);
  if (c.busy || document.hidden || (!force && c.lang === LANG && Date.now() - c.at < (c.bad ? 5000 : c.v && !mtV(id) ? 2000 : 20000))) return;
  c.busy = true;
  const gen = c.gen, lang = LANG, stop = new AbortController(), late = setTimeout(() => stop.abort(), 20000);
  let got = false;
  try {
    const r = await fetch(`/api/material?id=${encodeURIComponent(id)}`, { cache: 'no-store', headers: { 'X-Lang': lang }, signal: stop.signal });
    if (r.status === 401) location.reload();
    const j = r.ok ? await r.json() : null;
    if (gen === c.gen) {
      if (j && j.ok) { c.v = j; c.none = false; got = true; }
      else if (r.status === 404) { c.v = null; c.none = got = true; }
    } else got = true;
  } catch {}
  clearTimeout(late);
  c.busy = false; c.bad = !got; c.lang = lang; c.at = gen === c.gen ? Date.now() : 0;
  if (dkOn()) render();
}
// (one at a time: a second press while the first is on its way does nothing)
async function mtDo(body) {
  if (MT.going) return { ok: false };
  const c = mtState(body.id);
  MT.going = true; c.gen++; render();
  const j = await api('material', body, 30).catch(e => ({ ok: false, msg: tt(`没连上 sturnus 服务：${e.message}`, `The sturnus service did not answer: ${e.message}`) }));
  MT.going = false; c.gen++;
  // (a refusal too comes with the list, where this page had another before it than there is)
  if (Array.isArray(j.list)) { c.v = j; c.at = Date.now(); c.lang = LANG; } else c.at = 0;
  return j;
}

// ---------- the block ----------
const mtList = id => { const v = mtV(id); return v && Array.isArray(v.list) ? v.list : []; };
const mtLine = (id, link) => (link ? mtList(id).find(x => x.link === link) : null) || null;
// What is to be said over what is typed: another page did something to the line X meanwhile, or took it away, or
// projects were made one or parted; or what was sent is kept, and this is not.
function mtNote(f, x) {
  if (f.apart) return tt('合在一起的项目刚分开，这里没有这一条了：要在这里加一条就加上，不要就取消', 'The projects made one were just parted, and this line is not here any more: add it to have one here, or cancel');
  if (f.was && !x) return tt('这一条刚在别处移除了：要留着就再加上，不要就取消', 'This line was just removed elsewhere: add it again to keep it, or cancel');
  if (x && String(x.what || '') !== f.had) return tt(`这一条刚在别处改成了「${x.what}」：保存会换成你写的`, `This line was just changed elsewhere to “${x.what}”: saving puts yours in its place`);
  if (x && mtOn(x).join(' ') !== f.on.join(' ')) return tt('合在一起的项目刚在别处变了：看一眼再保存', 'The projects made one with this were just changed elsewhere: look again before you save');
  return f.part ? tt('刚才那样已经存好了，后来改的还没存', 'As it was it is kept; what you changed since is not yet') : '';
}
function mtForm(id, x) {
  const f = MT.form, ids = (mtV(id) || {}).ids || [];
  f.shown = x ? { had: String(x.what || ''), on: mtOn(x) } : null;
  f.apart = !x && f.on.some(p => !ids.includes(p));
  const note = mtNote(f, x);
  return `<form class="mt-form" data-mt-form autocomplete="off"><input type="url" id="mtLink" name="link" maxlength="2000" value="${esc(f.link)}" placeholder="${tt('链接：Drive 文件夹、文档，或别的网址', 'Link: a Drive folder, a document, any page')}" aria-label="${tt('链接', 'Link')}">
    <input type="text" id="mtWhat" name="what" maxlength="200" value="${esc(f.what)}" placeholder="${tt('一句话：它是什么', 'One line: what it is')}" aria-label="${tt('它是什么', 'What it is')}">
    ${note ? `<p class="note" role="status">${esc(note)}</p>` : ''}${f.err ? `<p class="err" role="alert">${esc(f.err)}</p>` : ''}
    <div class="b"><button type="submit" class="dk-btn key"${MT.going ? ' disabled' : ''}>${x ? tt('保存', 'Save') : tt('加上', 'Add')}</button><button type="button" class="dk-btn" data-mt-close>${tt('取消', 'Cancel')}</button>${x ? '' : `<small>${tt('新会话一开始就知道，需要时自己去读', 'New sessions know of it as they begin, and read it when they need it')}</small>`}</div></form>`;
}
function mtRow(x, id) {
  const f = MT.form, href = mtHref(x.link), what = String(x.what || '');
  if (f && f.id === id && f.was === x.link) return `<li class="edit">${mtForm(id, x)}</li>`;
  const inner = `<i class="sg" aria-hidden="true">${mtSign(x.kind)}</i><span class="nm">${esc(what)}</span><small>${esc(mtAtName(x))}</small>`, tip = esc([what, x.name, x.link].filter(Boolean).join('\n'));
  return `<li>${href ? `<a href="${href}" target="_blank" rel="noopener noreferrer" title="${tip}">${inner}</a>` : `<span class="a" title="${tip}">${inner}</span>`}
    <span class="acts"><button type="button" data-mt-edit="${esc(x.link)}" aria-label="${esc(tt(`改「${what}」`, `Change ${what}`))}">${tt('改', 'Change')}</button><button type="button" data-mt-drop="${esc(x.link)}" data-had="${esc(what)}" data-on="${esc(mtOn(x).join(' '))}" aria-label="${esc(tt(`移除「${what}」`, `Remove ${what}`))}">${tt('移除', 'Remove')}</button></span></li>`;
}
// (of each service the documents lie with, what is to be said of the agents' way to it)
function mtReach(id) {
  const n = new Map();
  for (const x of mtList(id)) if (x.of) n.set(x.of, (n.get(x.of) || 0) + 1);
  return [...n].map(([of, k]) => DKX.reach(of, k)).filter(Boolean);
}
function mtBlock(id) {
  const v = mtV(id), f = MT.form && MT.form.id === id ? MT.form : null, g = MT.gone && MT.gone.id === id ? MT.gone : null;
  if (!v || !v.folder) return '';
  const all = mtList(id), wide = MT.wide.has(id) || all.length <= MT_ROWS + 1 || (f && f.was), rows = wide ? all : all.slice(0, MT_ROWS), most = v.most || 12;
  // (what is typed for a line that is there no more has a place of its own, as for a new one)
  const add = f && !mtLine(id, f.was);
  return `<section class="mt-brief" id="mtBox" data-mt="${esc(id)}"><h3><span>${tt('资料', 'Material')}</span>${all.length ? `<span class="n">${all.length}</span>` : ''}${!all.length || f ? '' : all.length < most ? `<button type="button" class="dk-lnk all" data-mt-add>${tt('加一条', 'Add one')}</button>` : `<small class="all" title="${esc(tt('先移除用不到的，才能再加', 'Remove what is not needed, then more can be added'))}">${tt(`最多 ${most} 条`, `${most} at most`)}</small>`}</h3>
    ${rows.length ? `<ul>${rows.map(x => mtRow(x, id)).join('')}</ul>` : ''}
    ${wide ? '' : `<button type="button" class="dk-lnk more" data-mt-wide>${tt(`还有 ${all.length - rows.length} 条`, `${all.length - rows.length} more`)}</button>`}
    ${mtReach(id).map(r => `<p class="lack${r.warn ? ' warn' : ''}" title="${esc(r.tip)}"><span>${esc(r.say)}</span> <a class="dk-lnk" href="${esc(r.href)}">${tt('怎么连', 'How to')}</a></p>`).join('')}
    ${g ? `<p class="gone" role="status"><span>${esc(tt(`移除了「${g.what}」`, `Removed ${g.what}`))}</span><button type="button" class="dk-lnk" data-mt-back="${g.n}"${MT.going ? ' disabled' : ''}>${tt('放回去', 'Put it back')}</button></p>` : ''}
    ${add ? mtForm(id) : all.length ? '' : `<p>${tt('写在别处的文档：贴一个 Drive 文件夹、文档或网页的链接，写一句它是什么。这个项目的新会话一开始就会知道，需要时自己去读。', 'Documents kept elsewhere: paste the link of a Drive folder, a document or a page, and say in a line what it is. New sessions of this project know of it as they begin, and read it when they need it.')}</p><div class="dk-acts"><button type="button" class="dk-btn" data-mt-add>${tt('加一条', 'Add one')}</button></div>`}</section>`;
}
function mtBlockSig(id) {
  mtLoad(id);
  const v = mtV(id), f = MT.form;
  return [v ? [v.folder, v.most, v.ids, mtList(id), mtReach(id)] : mtState(id).none, f && f.id === id ? [f.was, f.had, f.on, f.part, f.err] : 0, MT.gone && MT.gone.id === id ? MT.gone.n : 0, MT.wide.has(id), MT.going];
}
Object.assign(DKX, { brief: (id, repo) => mtBlock(id) + MT2.brief(id, repo), briefSig: id => [mtBlockSig(id), MT2.briefSig(id)], hold: () => MT.ime });

// ---------- acting ----------
// (what a press sends is what was drawn when it was pressed: `shown`, or what its button says. The list read since may
// say something else; the deck tells, and nothing is done unseen)
const mtOpen = f => { MT.form = { had: '', on: [], shown: null, err: '', ...f }; MT.gone = null; MT.focus = f.was ? '#mtWhat' : '#mtLink'; render(); };
// (whether something is typed there that is not kept)
const mtDraft = f => f.link.trim() !== f.was || f.what.trim() !== f.had;
function mtEdit(id, link) {
  const x = mtLine(id, link), f = MT.form;
  if (!x) return;
  if (f && f.id === id && mtDraft(f)) { f.err = tt('先保存或取消这一条，再改别的', 'Save or cancel this one first'); MT.focus = f.what.trim() !== f.had ? '#mtWhat' : '#mtLink'; render(); return; }
  mtOpen({ id, was: x.link, had: String(x.what || ''), on: mtOn(x), at: mtList(id).indexOf(x), link: x.link, what: String(x.what || '') });
}
const mtShut = to => { MT.form = null; MT.ime = false; MT.focus = to; render(); };
const mtEditOf = link => `[data-mt-edit="${CSS.escape(link)}"]`;
// (closed as it is: the keys go back to the line it was for, or to the way to a new one)
const mtLeave = () => { const f = MT.form; mtShut(f && mtLine(f.id, f.was) ? mtEditOf(f.was) : '[data-mt-add]'); };
async function mtSave(id) {
  const f = MT.form;
  if (!f || f.id !== id) return;
  if (!f.link.trim()) { MT.focus = '#mtLink'; f.err = tt('先贴上链接', 'Paste the link first'); render(); return; }
  if (!f.what.trim()) { MT.focus = '#mtWhat'; f.err = tt('写一句它是什么：会话靠这句话判断要不要去读', 'Say in a line what it is: sessions judge by it whether to read it'); render(); return; }
  const sent = { link: f.link, what: f.what }, old = f.shown;
  const j = await mtDo({ do: 'put', id, ...sent, ...(old ? { was: f.was, ...old } : f.was && !f.apart ? { at: f.at, on: f.on } : {}) });
  if (MT.form !== f) { render(); return; }  // (closed, or another opened, while it was on its way)
  if (j.ok && f.link === sent.link && f.what === sent.what) { mtShut('[data-mt-add]'); return; }
  if (j.ok) {  // (typed on while it was on its way: what was sent is a line now, and the rest a change of it)
    const x = mtLine(id, j.kept);
    Object.assign(f, { was: x ? x.link : '', had: x ? String(x.what || '') : '', on: x ? mtOn(x) : [], at: mtList(id).indexOf(x), part: true, err: '' });
  } else f.err = Array.isArray(j.list) ? '' : j.msg || tt('没存上，再试一次', 'Not kept: try again');  // (what became of the line is said over it)
  if (!mtOurs(document.activeElement)) MT.focus = '#mtWhat';  // (the button that was pressed is drawn anew: the keys are nowhere)
  render();
}
let mtGone = 0;
// (what an answer brings takes the keys only where the person does not write by then: a form may have been opened since)
const mtLater = to => { if (!/^(INPUT|TEXTAREA|SELECT|IFRAME)$/.test((document.activeElement || {}).tagName || '')) MT.focus = to; };
async function mtDrop(id, b) {
  const { mtDrop: link, had, on } = b.dataset;
  const j = await mtDo({ do: 'drop', id, link, had, on: on.split(' ') });
  if (j.ok && j.gone) { MT.gone = { id, n: ++mtGone, what: String(j.gone.what || ''), all: j.gone }; mtLater('[data-mt-back]'); } else if (j.msg) toast(j.msg, false);
  render();
}
async function mtBack(id, n) {
  const g = MT.gone;
  if (!g || g.id !== id || g.n !== n) return;
  const j = await mtDo({ ...g.all, do: 'put', back: true, id });
  if (j.ok) {
    if (MT.gone === g) MT.gone = null;
    mtLater(mtLine(id, j.kept) ? mtEditOf(j.kept) : '[data-mt-add]');
    // (parted from this one since: it is there, not here)
    const to = (Array.isArray(j.to) ? j.to : []).map(t => `「${t}」`).join('');
    if (to) toast(tt(`放回去了，在项目${to}的资料里：它们现在分开了`, `Put back, in the material of the project ${(j.to || []).join(', ')}: they are parted now`), true);
  } else if (j.msg) toast(j.msg, false);
  render();
}

document.addEventListener('click', e => {
  const box = e.target.closest && e.target.closest('[data-mt]');
  if (!box) return;
  const id = box.dataset.mt, q = s => e.target.closest(s);
  let b;
  if (q('[data-mt-add]')) mtOpen({ id, was: '', link: '', what: '' });
  else if ((b = q('[data-mt-edit]'))) mtEdit(id, b.dataset.mtEdit);
  else if (q('[data-mt-close]')) mtLeave();
  else if ((b = q('[data-mt-drop]'))) mtDrop(id, b);
  else if ((b = q('[data-mt-back]'))) mtBack(id, +b.dataset.mtBack);
  else if (q('[data-mt-wide]')) { MT.wide.add(id); render(); }
});
document.addEventListener('submit', e => {
  const box = e.target.dataset && e.target.dataset.mtForm !== undefined && e.target.closest('[data-mt]');
  if (!box) return;
  e.preventDefault();
  mtSave(box.dataset.mt);
});
// (what is typed is kept as it is typed: a drawing of the page meanwhile puts it back as it was)
document.addEventListener('input', e => {
  const t = e.target, f = MT.form;
  if (!f || !t.form || t.form.dataset.mtForm === undefined || (t.name !== 'link' && t.name !== 'what')) return;
  f[t.name] = t.value;
});
// (while an input method composes, the block is not written anew: that would break off the word)
const mtOurs = t => !!(t && t.form && t.form.dataset.mtForm !== undefined);
document.addEventListener('compositionstart', e => { if (mtOurs(e.target)) MT.ime = true; });
document.addEventListener('compositionend', e => { if (mtOurs(e.target)) MT.ime = false; });
document.addEventListener('focusout', e => { if (mtOurs(e.target)) MT.ime = false; });
document.addEventListener('keydown', e => {
  if (e.key !== 'Escape' || e.isComposing || !mtOurs(e.target)) return;
  e.preventDefault(); e.stopPropagation();
  mtLeave();
}, true);

// ---------- in the frame ----------
window.render = function () {
  MT2.render();
  if (!S || route.name !== 'matter') { if (MT.form && route.name !== 'matter') { MT.form = null; MT.ime = false; } MT.focus = ''; return; }
  if (MT.gone && MT.gone.id !== route.id) MT.gone = null;
  const box = $('#mtBox');
  if (!box) return;
  // (what the person just did leaves the keys where they go on, in a field at the end of what it holds, unless they
  // write somewhere else on the page by then; and the address that means this block brings it into sight)
  if (MT.focus) {
    const x = box.querySelector(MT.focus), on = document.activeElement;
    MT.focus = '';
    if (x && x !== on && !(on && !box.contains(on) && /^(INPUT|TEXTAREA|SELECT|IFRAME)$/.test(on.tagName))) {
      x.focus({ preventScroll: false });
      if (x.tagName === 'INPUT') x.setSelectionRange(x.value.length, x.value.length);
    }
  }
  if (route.to === 'material' && !route.left && Date.now() - (route.shown = route.shown || Date.now()) < 4000) { box.scrollIntoView({ block: 'nearest' }); box.classList.add('mt-lit'); }
};
// (what stands above it is still being read when the page comes up, and pushes it down as it comes: it is brought back
// until the person moves the page, or a few seconds are over)
for (const what of ['wheel', 'touchmove', 'pointerdown', 'keydown']) document.addEventListener(what, () => { if (route && route.to === 'material') route.left = true; }, { capture: true, passive: true });
// (opened at this page: the scripts before this one read the address as they know it, so it is read again)
if (mtAt()) { for (const k in sig) delete sig[k]; route = parseRoute(); build(); render(); }
