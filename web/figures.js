// Sturnus: the figures, one set of them for both sides of the page (docs/design/briefs/84-one-set-of-figures.md). What they
// are and how they are read is the built-in plugins' (usage: how much the agents worked and what it cost; machine: how
// this machine stands); this script is where they are shown, each place in its own way, all from the same answer:
//
// - 「统计」 (`#/figures`), in the row over the sessions' list: a row of the figures looked at most, and under it everything
//   in full, in two tabs: the agents' (how much they worked, what it cost), which grows with the projects, and the
//   machine's (`#/figures/machine`; `#/machine`, as it was, leads there too).
// - 总览, on the desk's side: the same row over 「活动」 (over.js gives the place). What is shown in full is pulled out
//   under the row, one at a time.
// - A card on the desk, `figures`, which the watch in the corner and the dock call up: the same figures in a card's
//   width, and threads that are pulled for more.
//
// A plugin gives a group of figures, `DKPLUG.figs` ({ key, at: its place in the order, zh, en, part: what is shown in full
// and `more`: how that is called, load: asks for what it needs, list: its figures ({ k, name, value, sub, word, lv: 0 to 2,
// pic: draws a small picture, for the card }), day: what stands beside its name, note: a line that says what is missing, strip: a
// picture under the figures on the card, threads: the card's ({ key, head, body }) and, for the way in, say and lv }), and
// what is shown in full, a section of the view `figures` (`DKPLUG.parts`; its `tab`, when it is not the agents'). What a group gives is markup: the plugin
// escapes what came from outside. Whether something changed is told by the markup itself.
//
// Loaded after the scripts of the pages it adds to and before the plugins'.

'use strict';

const FG = { open: '', to: '' };
const FG_HASH = /^#\/(?:figures(?:\/machine)?|machine)$/, FG_ICON = '<svg viewBox="0 0 20 20"><path d="M3.5 16.5h13M5.5 13.5v-3M10 13.5v-9M14.5 13.5V7"/></svg>';
const FG2 = { parseRoute: window.parseRoute, dkCardKey: window.dkCardKey };
const fgGroups = () => DKPLUG.figs.slice().sort((a, b) => a.at - b.at);
const fgAny = () => DKPLUG.figs.length > 0;

// ---------- what is before the person: a plugin reads no more than that needs ----------
const fgRowOn = () => route.name === 'figures' || route.name === 'over';
const fgShows = part => (route.name === 'figures' && fgTabOf(part) === fgTab()) || (route.name === 'over' && FG.open === part);
const fgCardOn = () => dkSurfOn() && DK.surf.piles.some(p => p[p.length - 1] === 'figures');
const fgPulled = key => fgCardOn() && DK.th.has('fg:' + key);
// (whether something of EL is in sight, or half a window from it: what costs the machine something to find out is found
// out for nobody else. A window laid over the page, the settings or the search, hides it; and so does the edge of BOX,
// what EL is moved along in)
const FG_OVER = ['#settings', '#palette', '#newSess', '#taskPanel', '#phoneMenu'];
function fgSeen(el, box) {
  if (!el || FG_OVER.some(s => { const x = $(s); return x && !x.hidden; })) return false;
  const b = el.getBoundingClientRect(), near = innerHeight / 2, in_ = box ? box.getBoundingClientRect() : { left: 0, width: innerWidth };
  return b.top + b.height >= -near && b.top <= innerHeight + near && b.left + b.width >= Math.max(0, in_.left) && b.left <= Math.min(innerWidth, in_.left + in_.width);
}

// ---------- the row ----------
const fgFig = (f, card) => `<div class="fg-f lv${f.lv || 0}" data-fg-f="${f.k}"><dt>${f.name}</dt><dd>${f.value}${f.word ? `<em>${f.word}</em>` : ''}${f.sub ? `<span>${f.sub}</span>` : ''}${card && f.pic ? f.pic() : ''}</dd></div>`;
const fgName = g => `<span>${tt(g.zh, g.en)}${g.day && g.day() ? ` <i>${g.day()}</i>` : ''}</span>`;
const fgNote = g => { const n = g.note ? g.note() : ''; return n ? `<p class="fg-n">${n}</p>` : ''; };
// (`fold`: what is shown in full is pulled out under the row; else it stands on the same page, and is gone to)
function fgRowHtml(fold) {
  return `<div class="fg-row">${fgGroups().map(g => `<section class="ov-pan fg-g" aria-label="${tt(g.zh, g.en)}"><h3>${fgName(g)}<button type="button" class="ov-lnk" ${fold ? `data-fg-open="${g.part}" aria-expanded="${FG.open === g.part}"` : `data-fg-go="${g.part}"`}>${fold && FG.open === g.part ? tt('收起', 'Hide') : tt(...g.more)}</button></h3>
      <dl class="fg-l">${g.list().map(f => fgFig(f)).join('')}</dl>${fgNote(g)}</section>`).join('')}</div>`;
}
function fgRow(box, fold) {
  if (!box) return;
  for (const g of fgGroups()) if (g.load) g.load();
  const html = fgAny() ? fgRowHtml(fold) : '';
  draw(`fg-row${fold ? '-over' : ''}`, html, () => stayPut(box, () => dkKeepFocus(box, () => { box.innerHTML = html; })));
}

// ---------- the page 「统计」 ----------
const FG_TABS = [['agent', '#/figures', 'Agent', 'Agents'], ['machine', '#/figures/machine', '这台机器', 'This machine']];
const fgTabOf = part => (DKPLUG.parts.find(p => p.view === 'figures' && p.key === part) || {}).tab || 'agent';
// (the tabs with something in them; and the one shown: the address's, or, once it is known that nothing comes for it, the
// other)
const fgTabs = () => FG_TABS.filter(([k]) => DKPLUG.parts.some(p => p.view === 'figures' && (p.tab || 'agent') === k));
// (whether all that comes is in: the deck has said which plugins are on, or did not answer, and their scripts have run or did not come.
// plug.js is the last script, and may not have run itself)
const fgKnown = () => { try { return (PLUG.known || PLUG.missed) && PLUG.list.every(p => !p.on || PLUG.whole.has(p.id) || PLUG.failed.has(p.id)); } catch { return false; } };
const fgFailed = () => fgKnown() && (!PLUG.known || PLUG.list.some(p => p.on && ['usage', 'machine'].includes(p.id) && PLUG.failed.has(p.id)));
const fgTab = () => { const all = fgTabs(), at = route.tab || 'agent'; return !fgKnown() || !all.length || all.some(x => x[0] === at) ? at : all[0][0]; };
window.parseRoute = function () { return FG_HASH.test(location.hash) ? { name: 'figures', tab: /machine$/.test(location.hash) ? 'machine' : 'agent' } : FG2.parseRoute(); };
DKPLUG.pages.figures = { zh: '统计', en: 'Figures', build: fgBuild, draw: fgDraw };
function fgBuild() {
  const el = document.activeElement, tab = el && el.closest && el.closest('.fg-tabs, .fg [data-fg-go]');  // (who went on by a key stands on the tab they came to)
  $('#view').innerHTML = `<div class="page fg"><div class="h-title"><h2>${tt('统计', 'Figures')}</h2><span class="sub">${tt('agent 干了多久、花了多少，这台机器忙不忙。桌面的总览里是同一份数字', 'How much the agents worked and what it cost, and how busy this machine is. The desk’s overview has the same figures')}</span></div>
    <div class="fg-body"><div id="fgRow"></div><div id="fgTabs"></div><div id="fgNone"></div><div class="ov-plug" id="fgParts"></div></div></div>`;
  delete sig['fg-row']; delete sig['fg-tabs']; delete sig['fg-none'];
  if (tab) { fgTabRow(); const on = $('#fgTabs .on'); if (on) on.focus({ preventScroll: true }); }
}
function fgTabRow() {
  const all = fgTabs(), at = fgTab(), html = all.length > 1 ? `<nav class="tabs fg-tabs" aria-label="${tt('统计分成两页', 'The figures in two tabs')}">${all.map(([k, , zh, en]) => `<button type="button" data-fg-tab="${k}" class="${k === at ? 'on' : ''}"${k === at ? ' aria-current="page"' : ''}>${tt(zh, en)}</button>`).join('')}</nav>` : '';
  draw('fg-tabs', html, () => dkKeepFocus($('#fgTabs'), () => { $('#fgTabs').innerHTML = html; }));
}
function fgDraw() {
  const box = $('#fgParts');
  if (!box) return fgBuild(), fgDraw();
  fgRow($('#fgRow'), false);
  fgTabRow();
  const at = fgTab();
  for (const el of [...box.children]) if (el.dataset.plugPart && fgTabOf(el.dataset.plugPart) !== at) el.remove();
  dkPlugParts('figures', box, p => (p.tab || 'agent') === at);
  if (FG.to) { const to = FG.to; FG.to = ''; fgTo(to, true); }  // (at once: what is over it is still being filled in)
  const none = fgFailed() || ![...box.children].some(el => el.dataset.plugPart) ? `<p class="ov-q fg-none">${fgOff()}</p>` : '';
  draw('fg-none', none, () => { $('#fgNone').innerHTML = none; });
}
// (until the deck has said which plugins are on, theirs may be on the way)
const fgOff = () => (fgFailed() ? `${tt('有一部分没加载出来。', 'A part of this page did not load.')} <button type="button" class="ov-lnk" data-fg-again>${tt('重试', 'Try again')}</button>` : !fgKnown() ? tt('读取中……', 'Loading…') : tt('这里的数字来自「使用统计」和「本机统计」两个内置插件，现在都关着。在「设置 → 程序和插件」里打开。', 'These figures come from two built-in plugins, Usage statistics and This machine. Both are off: switch one on under Settings → Program & plugins.'));

// ---------- 总览: the row, and what is pulled out under it ----------
function fgOver(box) {
  if (!box) return;
  if (!$('#fgOverRow')) { box.innerHTML = '<div id="fgOverRow"></div><div class="ov-plug" id="fgFold"></div>'; delete sig['fg-row-over']; }
  fgRow($('#fgOverRow'), true);
  const fold = $('#fgFold');
  for (const el of [...fold.children]) if (el.dataset.plugPart !== FG.open) el.remove();
  if (FG.open) dkPlugParts('figures', fold, FG.open);
}
// (to what is shown in full: on 总览 it is pulled out first)
function fgTo(part, now) {
  if (route.name === 'over' && FG.open !== part) { FG.open = part; render(); }
  if (route.name === 'figures' && fgTabOf(part) !== fgTab()) { FG.to = part; location.hash = FG_TABS.find(x => x[0] === fgTabOf(part))[1]; return; }
  const el = document.querySelector(`#view [data-plug-part="${part}"]`);
  // (the first under the tabs stands there already, with the tabs still in sight)
  if (el && !(route.name === 'figures' && $('#fgParts').children[0] === el)) el.scrollIntoView({ block: 'start', behavior: now || dkStill() ? 'auto' : 'smooth' });
}

// ---------- the desk: a card ----------
window.dkCardKey = href => (FG_HASH.test(String(href || '').replace(/^[^#]*/, '')) ? 'figures' : FG2.dkCardKey(href));
DKPLUG.docks.push({ key: 'figures', href: '#/over', zh: '统计', en: 'Figures', if: fgAny });
DKC.figures = function () {
  const gs = fgGroups(), th = gs.flatMap(g => (g.threads ? g.threads() : [])).map(t => ({ ...t, key: 'fg:' + t.key }));
  const html = () => (!gs.length ? `<div class="dk-none">${fgOff()}</div>` : `${gs.map(g => `<section class="fg-c"><h3>${fgName(g)}</h3><dl class="fg-l">${g.list().map(f => fgFig(f, true)).join('')}</dl>${g.strip ? g.strip() : ''}${fgNote(g)}</section>`).join('')}${th.length ? `<div class="dk-ths">${th.map(t => dkThread(t.key, t.head, t.body)).join('')}</div>` : ''}`);
  return { title: tt('统计', 'Figures'), href: '#/over', load: () => { for (const g of gs) if (g.load) g.load(); }, sig: html, html };
};

// ---------- the way in, and what is pressed ----------
const fgLv = () => Math.max(0, ...DKPLUG.figs.map(g => (g.lv ? g.lv() : 0)));
DKPLUG.chips.push({ key: 'figures', href: '#/figures', zh: '统计', en: 'Figures', at: ['figures'], icon: FG_ICON, if: fgAny,
  say: () => fgGroups().map(g => (g.say ? g.say() : '')).filter(Boolean).join(tt('；', '; ')) || tt('统计：agent 今天干了多久、花了多少，这台机器忙不忙', 'How much the agents worked today and what it cost, and how busy this machine is'), dot: () => ['', 'warn', 'bad'][fgLv()] });
document.addEventListener('plugs', () => { if (S && route.name === 'figures') render(); });
document.addEventListener('click', e => {
  const q = s => e.target && e.target.closest && e.target.closest(s);
  let el;
  if ((el = q('[data-fg-open]'))) { FG.open = FG.open === el.dataset.fgOpen ? '' : el.dataset.fgOpen; render(); }
  else if ((el = q('[data-fg-go]'))) fgTo(el.dataset.fgGo);
  else if (q('[data-fg-again]')) plugLoad();
  else if ((el = q('[data-fg-tab]'))) location.hash = FG_TABS.find(x => x[0] === el.dataset.fgTab)[1];
});

// (opened at this page: the scripts before this one read the address as they know it)
if (FG_HASH.test(location.hash)) { route = parseRoute(); if (S) build(); }
