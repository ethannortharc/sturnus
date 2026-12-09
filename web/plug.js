// Sturnus: built-in plugins on the page. A built-in plugin comes with the program and is a thing of its own beside the
// deck (crates/deck/src/builtins.rs): the person switches it on and off under 设置 → 插件, and while it is on the deck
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

const PLUG = { list: store.get('deck.plugins', []), loaded: new Set(), known: false };
if (!Array.isArray(PLUG.list)) PLUG.list = [];
// (only the deck's own files, by the path it gives them)
const plugFile = (p, f) => typeof f === 'string' && f.startsWith(`/plug/${p.id}/`) && /^\/plug\/[a-z0-9-]{1,32}\/[A-Za-z0-9][A-Za-z0-9._-]*$/.test(f);
function plugScript(src) {
  return new Promise(done => {
    const s = document.createElement('script');
    s.src = src; s.onload = s.onerror = () => done();
    document.body.appendChild(s);
  });
}
async function plugTake(list) {
  for (const p of list) {
    if (!p || !p.on || typeof p.id !== 'string' || PLUG.loaded.has(p.id)) continue;
    PLUG.loaded.add(p.id);
    for (const href of (p.styles || []).filter(f => plugFile(p, f))) {
      const l = document.createElement('link');
      l.rel = 'stylesheet'; l.href = href;
      document.head.appendChild(l);
    }
    for (const src of (p.scripts || []).filter(f => plugFile(p, f))) await plugScript(src);
  }
}
async function plugLoad() {
  let j = null;
  try { j = await dkGet('/api/plugins'); } catch {}
  if (!j || !j.ok || !Array.isArray(j.plugins)) return;
  PLUG.list = j.plugins; PLUG.known = true;
  store.set('deck.plugins', j.plugins.map(p => ({ id: p.id, on: !!p.on, name: p.name, about: p.about, styles: p.styles, scripts: p.scripts })));
  // (one this page has loaded and the deck no longer has on: the page without it is the page loaded anew)
  if ([...PLUG.loaded].some(id => !j.plugins.some(p => p.id === id && p.on))) {
    // (standing on one of its pages: that address means nothing any more; the desk is where it was reached from)
    if (DKPLUG.here.some(re => re.test(location.hash))) location.hash = '#/desk';
    return void location.reload();
  }
  await plugTake(j.plugins);
  if (S && $('#settings') && !$('#settings').hidden && pane === 'addons') drawSettings();
}
// (the built-in plugins where the add-ons are listed: a name, a line, a switch)
function plugPane() {
  if (!PLUG.list.length) return '';
  return `<p class="lead">${tt('内置的：随 Sturnus 一起来，各自独立，可以关掉。关掉后它的入口、页面和命令都不在了，再打开时回到原样。', 'Built in: they come with Sturnus, each a thing of its own, and can be switched off. Off, its way in, its pages and its commands are gone; on again, it is as it was.')}</p>
    ${PLUG.list.map(p => `<div class="mblock ad"><div class="opt"><div><h4>${esc(p.name)} <small class="hint">${tt('内置', 'built in')}</small></h4><p>${esc(p.about)}</p></div>
      <label class="switch"><input type="checkbox" data-plug-on="${esc(p.id)}" ${p.on ? 'checked' : ''} aria-label="${esc(p.name)}"></label></div></div>`).join('')}
    <p class="lead" style="margin-top:22px">${tt('自己装的：', 'Installed by you:')}</p>`;
}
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
plugTake(PLUG.list).then(plugLoad);
// (a deck that came back, or another window that switched one: seen when the page is looked at again)
document.addEventListener('visibilitychange', () => { if (!document.hidden) plugLoad(); });
