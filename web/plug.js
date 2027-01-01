// Sturnus: built-in plugins on the page. A built-in plugin comes with the program and is a thing of its own beside the
// deck (crates/deck/src/builtins.rs): the person switches it on and off under 设置 → 程序和插件, and while it is on the deck
// gives the page its files (GET /api/plugins says which; GET /plug/ID/FILE). This script loads them: styles first,
// scripts in their order, each after the page's own. A plugin's script adds itself to the frame the way the page's own
// scripts do (it wraps parseRoute, build and render), and through DKPLUG (desk.js) for what only the frame can give:
// its way in on the top bar, its addresses, its kinds of cards.
//
// Which plugins were on is remembered in this browser, so that their files are asked for as the page starts and not
// one answer later: the way in is there with the first drawing. What the deck then says is what holds: one that came
// on is loaded; for one that went off the page is loaded anew, as a script once run cannot be taken back.
//
// Loaded last.

'use strict';

const PLUG = { list: store.get('deck.plugins', []), loaded: new Set(), files: new Set(), ahead: new Set(), whole: new Set(), failed: new Set(), known: false, missed: false, parts: [], version: '' };
if (!Array.isArray(PLUG.list)) PLUG.list = [];
// (only the deck's own files, by the path it gives them)
const plugFile = (p, f) => typeof f === 'string' && f.startsWith(`/plug/${p.id}/`) && /^\/plug\/[a-z0-9-]{1,32}\/[A-Za-z0-9][A-Za-z0-9._-]*$/.test(f);
function plugScript(src) {
  return new Promise(done => {
    const s = document.createElement('script');
    s.src = src; s.onload = () => done(true); s.onerror = () => done(false);
    document.body.appendChild(s);
  });
}
// (each file once; a script that did not come is asked for again the next time, and its plugin's later ones wait for it.
// Whether all of them are in)
// (all of them are fetched at once, and run one after another: from another computer each fetch is a way there and back)
async function plugTake(list) {
  let all = true;
  for (const p of list) if (p && p.on && typeof p.id === 'string') for (const src of (p.scripts || []).filter(f => plugFile(p, f) && !PLUG.files.has(f) && !PLUG.ahead.has(f))) {
    PLUG.ahead.add(src);
    const l = document.createElement('link');
    l.rel = 'preload'; l.as = 'script'; l.href = src;
    document.head.appendChild(l);
  }
  for (const p of list) {
    if (!p || !p.on || typeof p.id !== 'string' || PLUG.whole.has(p.id)) continue;
    PLUG.loaded.add(p.id); PLUG.failed.delete(p.id);
    let whole = true;
    for (const href of (p.styles || []).filter(f => plugFile(p, f) && !PLUG.files.has(f))) {
      PLUG.files.add(href);
      const l = document.createElement('link');
      l.rel = 'stylesheet'; l.href = href;
      document.head.appendChild(l);
    }
    for (const src of (p.scripts || []).filter(f => plugFile(p, f) && !PLUG.files.has(f))) {
      if (!await plugScript(src)) { all = whole = false; break; }
      PLUG.files.add(src);
    }
    (whole ? PLUG.whole : PLUG.failed).add(p.id);
  }
  return all;
}
// (said to the page's scripts when plugins' scripts have come, and with `true` once the deck has said which are on and
// all of theirs are in: until then an address may be a page's whose script is still on its way)
const plugSay = whole => document.dispatchEvent(new CustomEvent('plugs', { detail: whole }));
// (one after another: what is asked meanwhile waits for the scripts that are on their way)
let plugLine = Promise.resolve();
const plugLoad = () => (plugLine = plugLine.then(plugAsk).then(plugSay, () => plugSay(false)));
async function plugAsk() {
  let j = null;
  try { j = await dkGet('/api/plugins'); } catch {}
  PLUG.missed = !j || !j.ok || !Array.isArray(j.plugins);
  if (PLUG.missed) return false;
  PLUG.list = j.plugins; PLUG.known = true;
  // (what the program itself is made of, for the settings)
  PLUG.parts = Array.isArray(j.parts) ? j.parts : []; PLUG.version = typeof j.version === 'string' ? j.version : '';
  // (the old list taken away first: where the browser has no room for the new one, the old would bring a plugin that is
  // off back at the next start, and the page would be loaded anew for it again and again)
  try { localStorage.removeItem('deck.plugins'); } catch {}
  store.set('deck.plugins', j.plugins.map(p => ({ id: p.id, on: !!p.on, name: p.name, about: p.about, styles: p.styles, scripts: p.scripts })));
  // (one this page has loaded and the deck no longer has on: the page without it is the page loaded anew)
  const off = [...PLUG.loaded].filter(id => !j.plugins.some(p => p.id === id && p.on));
  if (off.length && BRIEF && unsent()) return false;  // (what is written there would be gone with this page: asked again later)
  if (off.length) {
    // (standing on one of its pages: that address means nothing any more; the desk is where it was reached from, and for
    // a page on the sessions' side, which goes by its plugin's name, their first page)
    if (DKPLUG.here.some(re => re.test(location.hash))) location.hash = '#/desk';
    else if (off.includes(route.name)) location.hash = '#/';
    location.reload();
    return false;
  }
  const all = await plugTake(j.plugins);
  if (S && $('#settings') && !$('#settings').hidden && pane === 'addons') drawSettings();
  return all;
}
// (the settings' 「程序和插件」: what this program is made of. Its parts, always on, each with a line, and where a switch
// of its own is when it has one; the built-in plugins, each with its line, its switch, and what it adds under its row
// while it is on (DKPLUG.rows, desk.js); then the add-ons, which app.js draws after this)
const plugText = v => (typeof v === 'string' ? v : '');
function plugWhere(p) {
  const to = plugText(p.switch), at = plugText(p.switch_at);
  if (/^#\/[a-z]{1,30}$/.test(to)) return `<a class="lnk plug-sw" href="${esc(to)}">${esc(at)}</a>`;
  const m = to.match(/^settings:([a-z]{1,30})$/);
  return m ? `<button type="button" class="lnk plug-sw" data-plug-pane="${esc(m[1])}">${esc(at)}</button>` : '';
}
function plugRow(p) {
  const more = p.on && PLUG.loaded.has(p.id) && Object.prototype.hasOwnProperty.call(DKPLUG.rows, p.id) && typeof DKPLUG.rows[p.id] === 'function' ? DKPLUG.rows[p.id] : null;
  let extra = '';
  try { extra = more ? more() : ''; } catch {}
  return `<div class="mblock ad"><div class="opt"><div><h4>${esc(p.name)} <small class="hint">${tt('内置', 'built in')}</small></h4><p>${esc(p.about)}</p></div>
      <label class="switch"><input type="checkbox" data-plug-on="${esc(p.id)}" ${p.on ? 'checked' : ''} aria-label="${esc(p.name)}"></label></div>${extra}</div>`;
}
function plugPane() {
  const parts = (Array.isArray(PLUG.parts) ? PLUG.parts : []).filter(p => p && typeof p === 'object');
  const prog = parts.length ? `<h4 class="plug-h">${tt('程序', 'The program')}${PLUG.version ? ` <small class="hint">${esc(PLUG.version)}</small>` : ''}</h4>
    <p class="lead">${tt('Sturnus 本身由这些部分组成，一直开着。有自己开关的，写着开关在哪。', 'Sturnus itself is made of these parts, always on. One that has a switch of its own says where it is.')}</p>
    <div class="plug-parts">${parts.map(p => `<div class="plug-part"><div class="plug-pn"><b>${esc(plugText(p.name))}</b><small>${tt('一直开着', 'Always on')}</small></div><p>${esc(plugText(p.about))}</p>${plugWhere(p)}</div>`).join('')}</div>` : '';
  const built = PLUG.list.length ? `<h4 class="plug-h">${tt('内置插件', 'Built-in plugins')}</h4><p class="lead">${tt('随 Sturnus 一起来，各自独立，可以关掉。关掉后它的入口、页面和命令都不在了，再打开时回到原样。', 'They come with Sturnus, each a thing of its own, and can be switched off. Off, its way in, its pages and its commands are gone; on again, it is as it was.')}</p>
    ${PLUG.list.map(plugRow).join('')}` : '';
  return `${prog}${built}<h4 class="plug-h">${tt('自己装的插件', 'Add-ons you installed')}</h4>`;
}
document.addEventListener('click', e => {
  const el = e.target && e.target.closest && e.target.closest('[data-plug-pane]');
  if (!el || !/^[a-z]{1,30}$/.test(el.dataset.plugPane)) return;
  pane = el.dataset.plugPane; drawSettings();
});
document.addEventListener('change', async e => {
  const el = e.target && e.target.closest && e.target.closest('[data-plug-on]');
  if (!el) return;
  el.disabled = true;
  let j = null;
  try { j = await api('plugin', { id: el.dataset.plugOn, on: el.checked }); } catch {}
  if (!j || !j.ok) { toast((j && j.msg) || tt('没有改成', 'It was not changed'), false); el.checked = !el.checked; el.disabled = false; return; }
  toast(j.msg);
  // (the deck loads or unloads it a moment after it answers)
  setTimeout(plugLoad, 400);
});
plugLine = plugTake(PLUG.list).then(() => plugSay(false));
plugLoad();
// (a deck that came back, or another window that switched one: seen when the page is looked at again)
document.addEventListener('visibilitychange', () => { if (!document.hidden) plugLoad(); });
