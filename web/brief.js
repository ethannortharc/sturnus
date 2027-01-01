// Signed in for this time only: the computer is somebody else's, and nothing of what is seen here stays on it.
//
// The deck says so on the page itself (`<html data-brief>`: crates/deck/src/web/answer.rs, `page_told`), and this file
// is the first of the page's scripts: what comes after it, the plugins' scripts too, writes what it remembers through the two
// names below, which lead to this window's memory. The deck ends such a sign-in by itself (access.rs, `over`); a browser's
// history and its own copy of the page's text are not the page's to clear (docs/operations.md says what is).
'use strict';
// (as it is before any script of the page touched it: check.js looks whether it is still the browser's own)
const FETCH_FIRST = window.fetch;
const BRIEF = document.documentElement.dataset.brief === '1';
// (a signal that S seconds are over; a browser that makes none by itself is given one)
function within(s) {
  if (typeof AbortSignal.timeout === 'function') return AbortSignal.timeout(s * 1000);
  const end = new AbortController();
  setTimeout(() => end.abort(), s * 1000);
  return end.signal;
}
const BRIEF_IDLE = 3600e3;  // (nobody's hand on the page for an hour: it leaves by itself)
// (a store as a browser's own, with ALL in it, that is gone with the page: its words by their names too, for whoever goes
// through them)
const briefStore = all => {
  const m = new Map(all), way = {
    getItem: k => m.get(String(k)) ?? null, setItem: (k, v) => { m.set(String(k), String(v)); }, removeItem: k => { m.delete(String(k)); },
    clear: () => m.clear(), key: i => [...m.keys()][i] ?? null, get length() { return m.size; },
  };
  return new Proxy(way, {
    get: (_, k) => (k in way ? way[k] : m.get(k)), has: (_, k) => k in way || m.has(k), set: (_, k, v) => (m.set(k, String(v)), true), deleteProperty: (_, k) => (m.delete(k), true),
    ownKeys: () => [...m.keys()], getOwnPropertyDescriptor: (_, k) => (m.has(k) ? { value: m.get(k), configurable: true, enumerable: true, writable: true } : undefined),
  });
};
// (what lasts in this browser of the deck: gone, in both of its stores, and nothing this page writes from now on gets into
// them, however late: an answer still on its way, or the page being left. STILL: the page goes on with what it kept)
function forgetHere(still) {
  for (const name of ['localStorage', 'sessionStorage']) {
    let all = [];
    try { const s = window[name]; if (still) all = Object.keys(s).map(k => [k, s.getItem(k)]); s.clear(); } catch {}
    try { Object.defineProperty(window, name, { value: briefStore(all), configurable: true }); } catch {}
  }
}
// (what the tabs of this browser tell one another. `out`: signed out in one, so in all of that sign-in, `as`: one that was
// left standing from an earlier one has no say in the next. The rest is told below)
const TABS = typeof BroadcastChannel === 'function' ? new BroadcastChannel('sturnus') : null;
const tabsTell = m => { if (TABS) TABS.postMessage(m); };
if (TABS) TABS.addEventListener('message', e => { if (e.data && e.data.out && e.data.as === signedAs) signedOut(true); });
// (what stands in a field and was neither sent nor saved, or is a plugin's and still on its way: `DKPLUG.unsent`)
const unsent = () => WORDS.size > 0 || (typeof DKPLUG === 'object' && DKPLUG.unsent.some(f => f())) || [...document.querySelectorAll('textarea, #dkSay, [data-td-in], .m-reply input')].some(el => el.value.trim() && (el.tagName === 'INPUT' || el.value !== el.defaultValue) && !el.readOnly && !el.closest('.xterm'));
// (a file the page reads in order to save it: asked about before it is read. WHICH: what tells it from another)
let briefSaves = () => true;
if (BRIEF) (() => {
  forgetHere();
  // (a system notification is kept by the system, with its words)
  delete window.Notification;
  // (no spelling or translating service is handed the words)
  const root = document.documentElement;
  root.spellcheck = false; root.translate = false; root.classList.add('notranslate');
  // (a browser writes what stands in a field to its file of open tabs, unless the field is a form's that says no: every
  // field that is in none is given to this one, and every form with a field says no)
  const none = Object.assign(document.createElement('form'), { id: 'noForm', autocomplete: 'off', hidden: true });
  none.addEventListener('submit', e => e.preventDefault());
  document.body.appendChild(none);
  const FIELDS = 'textarea, input, select', give = el => { if (el.form) el.form.autocomplete = 'off'; else el.setAttribute('form', 'noForm'); };
  new MutationObserver(l => { for (const m of l) for (const n of m.addedNodes) if (n.nodeType === 1) { if (n.matches(FIELDS)) give(n); n.querySelectorAll(FIELDS).forEach(give); } }).observe(document.body, { childList: true, subtree: true });
  document.querySelectorAll(FIELDS).forEach(give);
  // (what does stay when it is done: said first, and done when it is asked for a second time. A file the page put together
  // for a download has another address each time, and goes by its name)
  let asked = '', at = 0;
  const twice = (what, say) => {
    if (asked === what && Date.now() - at < 8000) { asked = ''; return true; }
    asked = what; at = Date.now(); toast(say, false);
    return false;
  };
  // (a file of the deck by its address, one this page made, and what the deck passes on, which has an address of its own)
  const own = href => {
    try { const u = new URL(href, location.href); return u.protocol === 'blob:' || (u.origin === location.origin ? u.pathname.startsWith('/api/') : u.hostname === location.hostname) ? u.href : ''; } catch { return ''; }
  };
  const SAVE = () => tt('下载的文件会留在这台电脑上。确定要下载，再点一次', 'A downloaded file stays on this computer. To download it, press again');
  briefSaves = which => twice(`file ${which}`, SAVE());
  const OPEN = href => (new URL(href).host === location.host ? tt('在新窗口打开，这台电脑的浏览记录里会留下它的地址。确定要打开，再点一次', 'Opened in a window of its own, its address stays in this computer’s history. To open it, press again')
    : tt('这个页面的地址会留在浏览记录里，它自己存的东西也清不掉。确定要打开，再点一次', 'This page’s address stays in the history, and what it keeps here by itself cannot be cleared. To open it, press again'));
  const held = e => {
    const a = e.target.closest && e.target.closest('a[href]');
    if (!a || e.button > 1 || a.dataset.asked) return;
    const apart = e.button === 1 || e.metaKey || e.ctrlKey || e.shiftKey, saves = a.hasAttribute('download');
    if (!saves && !(own(a.href) && (apart || (a.target === '_blank' && !a.matches('[data-pic]'))))) return;
    if (!twice(saves ? `save ${a.href.startsWith('blob:') ? a.download : a.href}` : own(a.href), saves ? SAVE() : OPEN(own(a.href)))) { e.preventDefault(); e.stopImmediatePropagation(); }
  };
  for (const what of ['click', 'auxclick']) window.addEventListener(what, held, true);
  const open = window.open.bind(window);
  window.open = (url, ...rest) => (own(url) && !twice(own(url), OPEN(own(url))) ? null : open(url, ...rest));
  // (shown again from the browser's memory after it was left: asked for anew, which is the sign-in page by then)
  window.addEventListener('pageshow', e => { if (e.persisted) location.reload(); });
  // (a hand on any page of this browser is a hand on all of them; before one of them leaves, it asks the others)
  let hand = Date.now(), told = 0, asks = false;
  const seen = () => { hand = Date.now(); if (hand - told > 20000) { told = hand; tabsTell({ hand }); } };
  for (const what of ['pointermove', 'pointerdown', 'wheel', 'keydown', 'touchstart']) window.addEventListener(what, seen, { capture: true, passive: true });
  if (TABS) TABS.addEventListener('message', e => {
    const m = e.data || {};
    if (m.anyone) tabsTell({ hand }); else if (m.hand > hand) hand = Math.min(m.hand, Date.now());
  });
  const idle = () => Date.now() - hand > BRIEF_IDLE;
  setInterval(() => {
    if (asks || !idle()) return;
    asks = true; tabsTell({ anyone: true });
    setTimeout(() => { asks = false; if (idle()) signedOut(); }, 1500);
  }, 15000);
  window.addEventListener('click', e => {
    const el = e.target.closest && e.target.closest('[data-leave], [data-framed]');
    if (!el) return;
    e.preventDefault(); e.stopImmediatePropagation();
    if (el.matches('[data-framed]')) { FRAMED.add(el.dataset.framed); return void render(); }
    if (unsent() && !twice('leave', tt('还有写了没发出的内容。再点一次，连它一起清掉', 'Something you wrote is not sent yet. Press again to clear it too'))) return;
    signedOut();
  }, true);
})();
window.addEventListener('load', () => { const bar = document.querySelector('.bar-right'); if (BRIEF && bar) bar.insertAdjacentHTML('afterbegin', briefHtml()); });
const BRIEF_SAY = () => tt('临时登录：这台电脑上不留内容。点这里退出并清除', 'Signed in for this time: nothing is kept on this computer. Press to sign out and clear');
const briefHtml = (cls = '') => (BRIEF ? `<button type="button" class="brief-x ${cls}" data-leave title="${BRIEF_SAY()}">${tt('离开并清除', 'Leave and clear')}</button>` : '');
const briefIcon = () => (BRIEF ? `<button type="button" class="kr-b" data-leave title="${BRIEF_SAY()}" aria-label="${tt('离开并清除', 'Leave and clear')}"><svg viewBox="0 0 20 20"><path d="M11.5 4H5.5v12h6M9 10h8M14 7l3 3-3 3"/></svg></button>` : '');
// (a page shown inside this one from an address of its own keeps in this browser what it likes, and nothing here can clear
// that: it is loaded once the person says so, for as long as this page is open)
const FRAMED = new Set();
const framedBy = url => { try { return new URL(url, location.href).origin; } catch { return ''; } };
const briefHolds = url => BRIEF && !!url && !FRAMED.has(framedBy(url));
const briefFrame = url => `<p>${tt('这个页面有自己的地址。它自己在这台电脑上存的东西，离开时清不掉。', 'This page has an address of its own. What it keeps on this computer by itself is not cleared when you leave.')}</p>
    <div class="r"><button type="button" class="dk-btn key" data-framed="${esc(framedBy(url))}">${tt('在这里打开', 'Open it here')}</button></div>`;
// (the screen first, whatever the line does: nothing of what stood here is shown again. Then the sign-in, until the deck has
// heard of it; a reload meanwhile asks for the same, by the address: table.rs, `?leave`)
let briefShutting = false;
function briefShut() {
  if (briefShutting) return;
  briefShutting = true;
  WORDS.clear(); heldOnce = null; forgetHere();
  render = load = conn = () => {};  // (an answer still on its way draws nothing here any more)
  try { micOff(); } catch {}
  try { closeTerm(); } catch {}
  for (let n = setTimeout(() => {}, 0); n > 0; n--) { clearTimeout(n); clearInterval(n); }
  window.stop();
  // (no key of the page's does anything now, nor does coming back to it ask for anything)
  for (const what of ['keydown', 'keyup', 'pointerdown', 'pointerup', 'click', 'visibilitychange', 'hashchange', 'resize', 'focus', 'online']) window.addEventListener(what, e => e.stopImmediatePropagation(), true);
  S = null;
  document.body.innerHTML = `<main class="brief-shut"><b>${tt('已经清掉', 'Cleared')}</b><p>${tt('正在退出登录。连不上 Sturnus 时会一直重试，也可以直接关掉整个浏览器。', 'Signing out. While Sturnus cannot be reached this is tried again; closing the whole browser does it too.')}</p></main>`;
  // (this sign-in and no other: by the time the deck hears of it, somebody may have signed in anew in this browser)
  const as = signedAs;
  history.replaceState(null, '', `/?leave=${as}`);
  const out = async () => {
    let r = null, j = null;
    try { r = await fetch('/api/access', { method: 'POST', headers: { 'Content-Type': 'application/json', 'X-Deck': '1' }, body: JSON.stringify({ do: 'drop', key: 'me', as }), keepalive: true, signal: within(10) }); j = await r.json(); } catch {}
    if (r && ([401, 421].includes(r.status) || (j && j.ok))) return location.replace('/');
    // (somebody signed in anew in this browser: that is theirs, and this page goes no further)
    if (j && j.other) return void (document.querySelector('.brief-shut p').textContent = tt('这次临时登录已经退出。这个浏览器里现在是另一次登录，没有动它。', 'This sign-in is over. Somebody signed in anew in this browser since, and that was left as it is.'));
    setTimeout(out, 15000);
  };
  out();
}
