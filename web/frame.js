// A page an agent made, shown in the conversation: code nobody has read. It runs in a frame that reaches nothing: an origin
// of its own (no cookie, no storage, nothing of the deck's), rules by which it can ask the net for nothing but scripts,
// styles and fonts from the few places the two apps let such a page take them from, and nowhere to go.
//
// It is a frame within a frame. The rules stand in the outer one, whose `frame-src 'none'` is what keeps the page inside
// from going somewhere itself, with what it read in the address. The inner one takes the outer's rules over, as every
// `srcdoc` does. What the page may tell the deck is the list in `SHF_SAYS`; frame-in.js is what says it from inside, and
// the frame between them hands it on with the one thing the deck could not know: whether this very page was just pressed
// (a press counts for the pages round the one it was made in, and for no other).
'use strict';

const SHF_FROM = 'https://cdnjs.cloudflare.com https://cdn.jsdelivr.net https://esm.sh https://unpkg.com https://fonts.bunny.net https://fonts.googleapis.com https://fonts.gstatic.com https://persistent.oaistatic.com/plugins/visualize/';
const SHF_RULES = ["default-src 'none'", `script-src 'unsafe-inline' 'unsafe-eval' 'wasm-unsafe-eval' blob: data: ${SHF_FROM}`, `style-src 'unsafe-inline' blob: data: ${SHF_FROM}`, `img-src blob: data: ${SHF_FROM}`, `font-src blob: data: ${SHF_FROM}`, `media-src blob: data: ${SHF_FROM}`,
  'connect-src blob: data:', 'worker-src blob:', "frame-src 'none'", "object-src 'none'", "base-uri 'none'", "form-action 'none'"].join('; ');
const SHF = { all: new Set(), parts: null, at: 0 };
const SHF_TOKENS = ['--ink', '--ink-2', '--muted', '--faint', '--hair', '--hair-2', '--panel', '--panel-2', '--sunk', '--accent', '--accent-soft', '--accent-ink', '--ok', '--ok-ink', '--ok-soft', '--warn', '--warn-ink', '--warn-soft', '--bad', '--bad-soft', '--review', '--review-soft', '--font-ui', '--font-serif', '--font-mono',
  '--s1', '--s2', '--s3', '--s4', '--s5', '--s6', '--s7', '--s8'];
const shfGone = () => { for (const p of SHF.all) if (!p.el.isConnected) SHF.all.delete(p); };  // (a page that is no longer on the deck's is not held)
const shfDark = () => document.documentElement.dataset.theme === 'dark';
function shfTheme() {
  const at = getComputedStyle(document.documentElement);
  return { dark: shfDark(), css: SHF_TOKENS.map(k => [k, at.getPropertyValue(k).trim()]).filter(([, v]) => v).map(([k, v]) => `--d${k.slice(1)}:${v}`).join(';') };
}
// (what a page left to be remembered, in this browser: sixteen kilobytes each, the last sixty)
const SHF_KEEP = 16384;
const shfKept = key => (key && (store.get('sturnus.shown', {}) || {})[key]) || null;
function shfKeep(key, v) {
  if (!key) return;
  const all = store.get('sturnus.shown', {}) || {}, names = Object.keys(all).filter(k => k !== key);
  while (names.length >= 60) delete all[names.shift()];
  delete all[key]; if (v) all[key] = v;
  store.set('sturnus.shown', all);
}
// (what a browser fetches ahead of time it fetches past the rules: `prerender` sends a whole request out of a frame that may
// send none, `preconnect` gives away a name. It is taken out of a page's text here, and out of what its scripts make within:
// frame-in.js is handed this very function, which therefore uses nothing else of this file)
function shfPlain(html) {
  if (!/<link\b/i.test(html)) return html;
  const doc = new DOMParser().parseFromString(html, 'text/html'), links = at => [...at.querySelectorAll('link'), ...[...at.querySelectorAll('template')].flatMap(t => links(t.content))];
  const ahead = links(doc).filter(l => /(?:^|\s)(?:prerender|prefetch|preconnect|dns-prefetch)(?:\s|$)/i.test(l.rel));
  if (!ahead.length) return html;
  for (const l of ahead) l.remove();
  return /<(?:!doctype|html|head|body)\b/i.test(html) ? (doc.doctype ? '<!doctype html>' : '') + doc.documentElement.outerHTML : doc.head.innerHTML + doc.body.innerHTML;
}
const shfWhole = html => /^\s*(?:<!--[\s\S]*?-->\s*)*<(?:!doctype\s+html|html[\s>])/i.test(html);
const shfJson = v => JSON.stringify(v).replace(/</g, '\\u003c').replace(/[\u2028\u2029]/g, c => (c === '\u2028' ? '\\u2028' : '\\u2029'));
// (the page as it goes into the inner frame. WAY: whose names it counts on, `codex` or `claude`; a whole page of HTML, with a
// head of its own, gets nothing of ours but the few lines by which it says how high it is)
function shfPage(text, way, o) {
  const html = shfPlain(text), run = `<script>window.__shown=${shfJson({ way, state: o.state, dark: o.theme.dark, most: o.tall ? 0 : o.most })};window.__shown.plain=${shfPlain};${o.js}</script>`;
  if (shfWhole(html)) {
    const at = /<head(?:\s[^>]*)?>/i.exec(html) || /<html(?:\s[^>]*)?>/i.exec(html) || /<!doctype[^>]*>/i.exec(html), n = at ? at.index + at[0].length : 0;
    return html.slice(0, n) + run + html.slice(n);
  }
  const t = o.theme.dark ? 'dark' : 'light';
  return `<!doctype html><html lang="${LANG === 'en' ? 'en' : 'zh'}" data-theme="${t}" data-mode="${t}" class="${t}"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><style id="shown-theme">:root{${o.theme.css}}</style><style>${o.css}</style>${run}</head><body class="${way}${o.tall ? ' tall' : ''}">${html}</body></html>`;
}
// (NEED: how wide the page within asked to be. Where there is less, it is that wide all the same and drawn smaller, and what
// it says of its height is handed on as it is seen, anew when only its place has changed; under LEAST of its size it has the
// width there is, and is told that, as well as how much ROOM there is by now. LAID: the width it had when it said so)
const shfOuter = (page, dark, white, least) => `<!doctype html><meta charset="utf-8"><meta http-equiv="Content-Security-Policy" content="${SHF_RULES}"><style>html{color-scheme:${dark ? 'dark' : 'light'}}html,body{margin:0;height:100%;overflow:hidden;background:transparent}iframe{display:block;width:100%;height:100%;border:0${white ? ';background:#fff;color-scheme:light' : ''}}</style>
<script>let need=0,k=1,high=null,least=${least}
const seen=()=>{if(high)parent.postMessage({...high,high:high.high*k,wide:high.wide*k,laid:high.wide},'*')}
function fit(){const was=k,to=innerWidth/need;k=need&&to<1&&to>=least?to:1
document.querySelector('iframe').style.cssText=k<1?\`width:\${need}px;height:\${100/k}%;transform:scale(\${k});transform-origin:0 0\`:''
if(k!==was){parent.postMessage({shown:'fit',fit:k},'*');if(high&&Math.abs(high.wide*k-innerWidth)<=1)seen()}}
const has=()=>({shownFit:innerWidth/need<least?0:need,room:innerWidth})
addEventListener('resize',()=>{fit();if(need)frames[0].postMessage(has(),'*')})
addEventListener('message',e=>{const d=e.data,page=frames[0];if(!d||typeof d!=='object')return
if(e.source===parent){if(d.shownTheme)document.documentElement.style.colorScheme=d.shownTheme.dark?'dark':'light'
if(typeof d.shownFit==='number'){need=d.shownFit;least=d.least;fit()}
if(d.shownTheme||typeof d.shownFit==='number')page.postMessage(typeof d.shownFit==='number'?{...d,...has()}:d,'*')}
else if(e.source===page&&d.shown==='high'){if(Number.isFinite(d.high)&&Number.isFinite(d.wide)){high=d;seen()}}
else if(e.source===page&&typeof d.shown==='string'&&d.shown!=='fit')parent.postMessage({...d,pressed:!!(navigator.userActivation&&navigator.userActivation.isActive)},'*',d.bytes instanceof ArrayBuffer?[d.bytes]:[])})</script><iframe sandbox="allow-scripts allow-forms" srcdoc="${esc(page)}"></iframe>`;
const SHF_MOST = 10000;  // (as high as Codex lets one get)
// (as small as a page may be drawn to fit its place; on a phone as a browser there does it with one made for a desk)
const shfLeast = () => (phone() ? .3 : .5);
const shfParts = () => SHF.parts || (SHF.parts = Promise.all(['frame-in.js', 'frame-in.css'].map(async f => { const r = await shAsk(f); if (!r.ok) throw new Error(f); return shText(r.bytes); })).catch(e => { SHF.parts = null; throw e; }));

// Puts HTML into EL and is done once it stands there. O: way, title, key (by which its state is remembered), most (how high
// it may get; what is higher scrolls within), high (as high as this, always: in the panel), said(message) for a page's own
// words.
async function shPage(el, html, o) {
  const [js, css] = await shfParts();
  if (!el.isConnected) return;  // (closed meanwhile)
  const f = document.createElement('iframe'), whole = shfWhole(html), most = o.most || SHF_MOST;
  const self = { el: f, key: o.key || '', o, html, high: 0, ups: [], held: 0, fails: 0, eased: 0 };
  f.className = 'sh-f'; f.title = o.title || tt('会话里的页面', 'A page in the conversation'); f.setAttribute('sandbox', 'allow-scripts allow-forms'); f.setAttribute('referrerpolicy', 'no-referrer');
  f.style.colorScheme = shfDark() ? 'dark' : 'light';  // (the same as its page's within: a frame of the other kind gets a ground that is not seen through)
  f.style.height = o.high ? '100%' : `${o.least || (whole ? 480 : 40)}px`;
  f.srcdoc = shfOuter(shfPage(html, o.way, { state: shfKept(self.key), theme: shfTheme(), js, css, tall: !!o.high, most }), shfDark(), whole && !o.clear, shfLeast());
  const up = new Promise((ok, bad) => { self.up = ok; self.bad = bad; });
  shfGone();
  SHF.all.add(self);
  el.shPage = self;
  el.appendChild(f);
  const late = setTimeout(self.up, 9000);  // (a script it waits for that does not come: it is shown as far as it is)
  await up;
  clearTimeout(late);
  self.most = most;
}
const SHF_SAYS = {
  // (its height. One measured before the page had its full width is of no use: the right one follows, and if none does it is
  // taken as it is. Thirty steps up in four seconds are taken as they come, for what opens slowly, then the last of each half
  // second; one that has come to no end after six of those stays as high as it is. In another width it is another page)
  high(p, m) {
    const num = v => typeof v === 'number' && isFinite(v), has = p.el.clientWidth, right = num(m.wide) && has && Math.abs(m.wide - has) <= 1;
    if (right && num(m.need)) shfFit(p, Math.ceil(m.need), num(m.laid) ? m.laid : has, has, m.own);
    if (p.o.high) { p.up(); return; }
    if (!(num(m.high) && m.high > 0)) return;
    clearTimeout(p.soon);
    if (num(m.wide) && has && !right) { p.soon = setTimeout(() => SHF_SAYS.high(p, { high: m.high }), 300); return; }
    const now = Date.now(), to = Math.min(Math.max(Math.ceil(m.high - .01), 24), p.o.most || SHF_MOST);
    if (has !== p.has) { p.has = has; p.ups = []; p.held = 0; }
    p.want = to;
    if (to > p.high) {
      p.ups = p.ups.filter(x => now - x < 4000);
      if (!p.ups.length) p.held = 0;
      if (p.ups.length >= 30) { if (!p.hold && p.held < 6) p.hold = setTimeout(() => { p.hold = 0; if (p.want > p.high) { p.held++; p.ups.push(Date.now()); shfHigh(p, p.want); } }, 500); return; }
      p.ups.push(now);
    }
    shfHigh(p, to);
  },
  // (how much smaller it is drawn than it was made)
  fit(p, m) { const k = +m.fit; if (!(k > 0 && k <= 1) || k === p.k) return; p.k = k; if (p.o.high && SHOW.one && shvEl()) shvSize(); },
  // (one that stands in what the agent wrote is followed, as one in its words is; one the page put together may carry what
  // the page knows: it is shown, and followed when the person says so)
  link(p, m) {
    if (!m.pressed || typeof m.url !== 'string' || !/^https?:\/\//i.test(m.url)) return;
    let plain = m.url;
    try { plain = decodeURI(m.url); } catch (e) { /* as it is */ }
    if ([m.url, plain].flatMap(u => [u, u.replace(/\/$/, '')]).some(u => p.html.includes(u) || p.html.includes(esc(u)))) window.open(m.url, '_blank', 'noopener,noreferrer'); else shfGo(p, m.url);
  },
  copy(p, m) { if (m.pressed && typeof m.text === 'string' && m.text) shCopy(m.text.slice(0, 2e6)); },
  save(p, m) {
    if (!m.pressed || !(m.bytes instanceof ArrayBuffer)) return;
    shSave(String(m.name || '').replace(/[\x00-\x1f/\\:]+/g, '-').replace(/^[.\s-]+/, '').slice(0, 120), m.bytes);
  },
  note(p, m) { if (m.pressed && typeof m.text === 'string' && m.text.trim()) toast(tt(`${p.o.title || '这个页面'}：${m.text.trim().slice(0, 200)}`, `${p.o.title || 'This page'}: ${m.text.trim().slice(0, 200)}`)); },
  state(p, m) {
    if (typeof m.state !== 'string' || m.state.length > SHF_KEEP) return;
    p.state = m.state === 'null' ? null : JSON.parse(m.state);
    shfKeep(p.key, p.state);
    const box = p.el.closest('.sh-box'), v = p.state && p.state.modelContent;
    if (box) box.classList.toggle('sh-has', v != null && v !== '' && JSON.stringify(v) !== '{}' && (document.activeElement === p.el || box.classList.contains('sh-has')));  // (the person is in it: what it noted by itself as it began is not theirs)
  },
  // (words for the agent: they go into the reply field, for the person to send)
  ask(p, m) {
    if (!m.pressed || typeof m.text !== 'string' || !m.text.trim() || Date.now() - (p.put || 0) < 800) return;
    p.put = Date.now();
    shfPut(m.text.trim().slice(0, 8000));
  },
};
function shfHigh(p, to) {
  if (to !== p.high) { p.high = to; p.el.style.height = `${to}px`; }
  p.up();
}
// A page that NEEDs more width than it was LAID in, in a place that HAS so much. The place is made wider first, where it can
// be: in the conversation as one that was marked wide, in the panel as far as the conversation can spare it. What is missing
// then the page is drawn smaller by; and where that would leave nothing to be read, it keeps its size and has a bar to be
// moved by. One that stands in the middle of its place wants half of what it is given on top, and has enough after some
// steps; one as wide as its place and then some wants as much again each time, and is left at its size: for good, or, where it
// only got too small, until there is more room; the third time for good as well. (OWN: it had enough of that width before, so
// what it wants is something new)
function shfFit(p, need, laid, has, own) {
  const least = shfLeast(), set = fit => { if (fit === p.fit) return; p.fit = fit; p.el.contentWindow.postMessage({ shownFit: fit, least }, '*'); };
  if (need < 0) { if (p.fit && !p.kept) { p.eased = Date.now(); p.need = 0; set(0); } return; }  // (it would do with its place again. Where that is not so, it is not asked a second time)
  if (!(need > laid)) { p.again = p.more = 0; if (!p.fit) { p.need = p.eased = 0; if (p.fails < 3) p.gave = 0; } return; }
  if (!own && Date.now() - p.eased < 3000) p.kept = true;
  p.need = need;
  if (shfWider(p) && p.el.clientWidth > has) return;  // (it says anew what it needs, now that it has more)
  if (p.gave && has <= p.gave * 1.05 && least >= p.least) return;
  const tried = p.fit && Math.abs(laid - p.fit) <= 1, more = need - laid;
  p.again = tried && !own && more > p.more * .7 ? p.again + 1 : 0;  // (once may be something that came late)
  p.more = more;
  const fit = p.again < 2 && has / need >= least ? Math.min(need, 20000) : 0;
  if (!fit && tried) { p.gave = p.again > 1 || ++p.fails > 2 ? Infinity : has; p.least = least; }
  set(fit);
}
// (the panel, or a box in the conversation: that one as wide as one marked wide, where it is worth it)
function shfWider(p) {
  if (p.o.high) return !!shvEl() && shvEl().contains(p.el) && shvWider(p.need);
  const box = p.el.closest('.sh-box'), room = box ? parseFloat(getComputedStyle(box).getPropertyValue('--kc-room')) : 0;
  if (!box || box.classList.contains('wide') || !(Math.min(room, 1024) > p.el.clientWidth + 40)) return false;
  box.classList.add('wide');
  return true;
}
// (the conversation has more room than before: one that was drawn smaller for want of it gets some. And as small as one may be
// drawn is another on a phone, which a window is that has become narrow)
const shfRoom = () => { for (const p of SHF.all) if (p.need > p.el.clientWidth && !p.o.high) shfWider(p); };
if (typeof PHONE !== 'undefined') PHONE.addEventListener('change', () => { for (const p of SHF.all) if (p.fit && p.el.contentWindow) p.el.contentWindow.postMessage({ shownFit: p.fit, least: shfLeast() }, '*'); });
function shfGo(p, url) {
  if (p.go) p.go.remove();
  const bar = p.go = document.createElement('div');
  bar.className = 'sh-go'; bar.setAttribute('role', 'group');
  bar.innerHTML = `<span>${tt('这个页面要打开', 'This page wants to open')} <code>${esc(url.length > 400 ? `${url.slice(0, 400)}…` : url)}</code></span><button type="button" class="btn">${tt('打开', 'Open')}</button><button type="button" class="btn">${tt('不打开', 'Do not')}</button>`;
  bar.addEventListener('click', e => { const b = e.target.closest('button'); if (!b) return; if (b === bar.querySelector('button')) window.open(url, '_blank', 'noopener,noreferrer'); bar.remove(); p.go = null; });
  p.el.after(bar);
}
function shfPut(text) {
  // (the field for one that runs, for one at rest, a phone's: the one that is in sight)
  const el = ['rText', 'kText', 'phText'].map(i => document.getElementById(i)).find(x => x && x.dataset.words && x.offsetParent !== null), key = el && el.dataset.words;
  if (!key) { shCopy(text); return; }
  const was = wordsOf(key).trimEnd();
  wordsPut(key, was ? `${was}\n${text}` : text);
  if (SHOW.one && phone()) shShut();  // (there the panel covers the reply)
  el.focus(); el.selectionStart = el.selectionEnd = el.value.length;
  toast(tt('放进输入框了，发送以后它才会看到', 'Put into the reply; it is not sent until you send it'));
}
if (typeof window !== 'undefined' && window.addEventListener) {
  window.addEventListener('message', e => {
    const m = e.data;
    if (!m || typeof m !== 'object' || typeof m.shown !== 'string' || !Object.prototype.hasOwnProperty.call(SHF_SAYS, m.shown)) return;
    for (const p of SHF.all) if (e.source && p.el.contentWindow === e.source) { try { SHF_SAYS[m.shown](p, m); } catch (err) { /* what it said was no message of ours */ } return; }
  });
  // (a frame can take the keyboard without being pressed: it goes back to where it was)
  document.addEventListener('focusin', e => { if (e.target && e.target.tagName !== 'IFRAME') SHF.focus = e.target; });
  window.addEventListener('blur', () => setTimeout(() => {
    const at = document.activeElement;
    if (at && at.classList && at.classList.contains('sh-f') && navigator.userActivation && !navigator.userActivation.isActive && SHF.focus && SHF.focus.isConnected) SHF.focus.focus({ preventScroll: true });
  }, 0));
}
// (the page's own light or dark: what is shown follows)
if (typeof MutationObserver === 'function') {
  new MutationObserver(() => {
    const t = shfTheme(), now = JSON.stringify(t);
    if (now === SHF.theme) return;
    SHF.theme = now;
    shfGone();
    for (const p of SHF.all) {
      if (!p.el.contentWindow) continue;
      p.el.style.colorScheme = t.dark ? 'dark' : 'light';
      p.el.contentWindow.postMessage({ shownTheme: t }, '*');
    }
    for (const el of document.querySelectorAll('x-show[data-on]')) if (el.shRow && el.shRow.theme) shDraw(el);
    if (SHOW.one && SHOW.one.ext && (shRow('ext', SHOW.one.ext) || {}).theme) shvDraw();
  }).observe(document.documentElement, { attributes: true, attributeFilter: ['data-theme', 'data-skin'] });
}
