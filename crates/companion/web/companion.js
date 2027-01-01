// Sturnus: the companion's window (crates/companion), a built-in plugin's page. A companion of the person's own
// in the bottom right corner of every page, to be pressed and talked to. Two things:
//
// - The window: a frame of the companion's own site, opened at the address and with the key GET /api/companion gives (to a
//   signed-in browser only). This page can type into terminals, so nothing of the companion runs in it: no script of its
//   is loaded, the frame is sandboxed (its scripts and its own origin: no pop-up, no moving this page elsewhere), it is
//   given no permission, no referrer, and told nothing. It has the keyboard only while the person talks to it (cmpKeys),
//   and is not there at all beside a terminal. It is heard for one thing, how much room it wants
//   ({ regulus: 'rest' | 'bubble' | 'talk', h: the height a bubble needs }), and only from that very frame while it
//   shows that very site. Its first word, said once it has reached its own server, is also how it is known to be there:
//   until then nothing is shown, and a frame that says nothing (the companion is off, a gateway's error page) is taken
//   away and tried again later. 'refused' says that the key holds no more: taken away, and not tried again on this page.
// - Under the plugin's row in 设置 → 程序和插件 (DKPLUG.rows): where the line its page gives is pasted, whose window it is,
//   whether it answered, and the way to take it away.
//
// At rest it is drawn at half its size, since it lies over the page; it comes to its own size when it speaks or is
// pressed, with its site's name beside it, so that nobody takes it for a part of Sturnus. It stands above the line where
// the page is written to, where that reaches into its corner (cmpLift). It can be tucked away to a tab at the edge (kept
// in this browser), where a dot says it said something. It is not shown on a phone or beside the open assistant
// (companion.css), nor where the deck is opened at the companion's own name: the ports of one host share their cookies.

'use strict';

const CMP = { home: '', key: '', other: '', known: false, off: false, asks: 0, fails: 0, again: 0, el: null, frame: null, alive: false, room: 'rest', high: 0, spoke: false, tucked: store.get('deck.companionTucked', false) === true, line: '', sent: null, edit: false, wait: 0, tries: 0, next: 0, refused: '',
  term: false, draw: 0, had: null, mine: false, want: 0, hold: 0, did: 0, used: 0, look: 0, near: 0, grabs: 0, grabbed: '', why: '', read: 0, readAt: 0, doubt: 0, here: false, asking: null, asked: 0, askEnd: 0, before: null };
// (what a frame may do unless it is told that it may not, some of it named by newer browsers only)
const CMP_MAY = ['picture-in-picture', 'storage-access', 'gamepad', 'focus-without-user-activation'].map(f => f + " 'none'").join('; ');
const CMP_ROOM = { rest: [204, 204], bubble: [360, 420], talk: [400, 600] };
// (how long its first word is waited for, and after how long a frame that said none is tried again: doubled each time;
// the same for the deck's own answer, which is given up on after CMP_LATE)
const CMP_WAIT = 15000, CMP_AGAIN = 60000, CMP_AGAIN_MOST = 900000, CMP_LATE = 10000, CMP_ASK = 5000, CMP_ASK_MOST = 300000;
// (where a page is written to at its foot: a session's, the desk's)
const CMP_FOOT = '#kpFoot > *, #dkLine';
const cmpStr = v => (typeof v === 'string' ? v : '');
const CMP_I = {
  tuck: '<svg viewBox="0 0 16 16" aria-hidden="true"><path d="m6.500 4 4 4-4 4"/></svg>',
  out: '<svg viewBox="0 0 16 16" aria-hidden="true"><path d="m9.500 4-4 4 4 4"/></svg>',
};

// ---------- where it lives ----------
// (HOME as an address its frame may be opened at: an origin by https, as this browser writes it)
function cmpHome(v) {
  try { const u = new URL(cmpStr(v)); return u.protocol === 'https:' && u.origin === v ? v : ''; } catch { return ''; }
}
// (whether HOME is at the name this page was opened at, whatever the port)
const cmpOwn = home => new URL(home).hostname === location.hostname.replace(/\.$/, '');
// (which companion this is, by which key)
const cmpWhich = () => (CMP.home ? CMP.home + ' ' + CMP.key : '');
// (the newest question's answer is the one that counts: one asked before something was changed here is passed over. One
// that fails is asked again, sooner first and then seldom, while the page is looked at)
async function cmpLoad() {
  clearTimeout(CMP.again); CMP.again = 0;
  const n = ++CMP.asks, stop = new AbortController(), late = setTimeout(() => stop.abort(), CMP_LATE);
  let j = null, status = 0;
  try {
    const r = await fetch('/api/companion', { cache: 'no-store', signal: stop.signal });
    status = r.status; j = r.ok ? await r.json() : null;
  } catch {} finally { clearTimeout(late); }
  if (n !== CMP.asks) return;
  if (status === 401) return void location.reload();
  if (j && j.ok) return cmpTake(j);
  CMP.off = status === 404;
  if (CMP.off) {  // (switched off in another window: nothing of it stays here either)
    CMP.home = CMP.key = CMP.other = ''; CMP.known = false; CMP.fails = 0;
  } else CMP.again = setTimeout(cmpSeen, Math.min(CMP_ASK * 2 ** CMP.fails++, CMP_ASK_MOST));
  cmpSync();
}
// (a page not looked at asks nothing: it does once it is)
function cmpSeen() { if (!document.hidden) cmpLoad(); }
// (what the deck says stands: from its answer, or from what was just done)
function cmpTake(j) {
  const home = cmpHome(j.home), key = cmpStr(j.key), own = !!home && cmpOwn(home), was = cmpWhich();
  CMP.known = true; CMP.off = false; CMP.fails = 0; CMP.other = own ? home : '';
  CMP.home = home && key && !own ? home : ''; CMP.key = CMP.home ? key : '';
  if (cmpWhich() !== was) { cmpAway(); CMP.tries = 0; CMP.next = 0; CMP.grabs = 0; CMP.spoke = false; }
  cmpSync();
}

// ---------- the window ----------
function cmpAway() {
  clearTimeout(CMP.wait); CMP.wait = 0;
  cmpAskOff(); cmpKeysBack();
  if (CMP.el) CMP.el.remove();
  clearTimeout(CMP.hold); clearInterval(CMP.look); clearTimeout(CMP.near); CMP.hold = CMP.look = CMP.want = 0;
  CMP.el = CMP.frame = null; CMP.alive = false; CMP.room = 'rest'; CMP.high = 0;
}
// (the window there where it is wanted, and nowhere else; one that said nothing is tried again when its time has come. A
// window made narrow only hides it, companion.css: what is being typed to it is in there. Beside a terminal there is
// none: what is typed there may be a password; nor on a computer that is to keep nothing, where it would keep its own)
function cmpSync() {
  const now = Date.now();
  if (BRIEF || !CMP.home || CMP.term || CMP.refused === cmpWhich() || CMP.grabbed === cmpWhich()) cmpAway();
  else if (!CMP.el && !phone()) {
    if (now < CMP.next) { clearTimeout(CMP.wait); CMP.wait = setTimeout(cmpSync, CMP.next - now); }
    else if (!document.hidden) cmpOpen();
  }
  cmpPlace(); cmpRowDraw();
}
function cmpOpen() {
  clearTimeout(CMP.wait);
  const el = document.createElement('div'), f = document.createElement('iframe');
  el.className = 'cmp';
  // (what holds the frame back is set before its address is)
  f.setAttribute('sandbox', 'allow-scripts allow-same-origin'); f.setAttribute('allow', CMP_MAY); f.setAttribute('tabindex', '-1'); f.setAttribute('referrerpolicy', 'no-referrer');
  f.src = CMP.home + '/s/window#key=' + encodeURIComponent(CMP.key);
  const box = document.createElement('div'); box.className = 'cmp-f'; box.appendChild(f);
  const b = (cls, icon) => { const x = document.createElement('button'); x.type = 'button'; x.className = cls; x.innerHTML = icon; return x; };
  const from = document.createElement('span'), name = document.createElement('bdi'); from.className = 'cmp-from'; name.textContent = new URL(CMP.home).host; from.appendChild(name);
  el.append(box, from, b('cmp-tuck', CMP_I.tuck), b('cmp-out', CMP_I.out));
  CMP.el = el; CMP.frame = f; CMP.alive = false;
  document.body.appendChild(el);
  CMP.look = setInterval(cmpKeys, 250);
  CMP.wait = setTimeout(() => {
    if (CMP.el !== el || CMP.alive) return;
    cmpAway();
    CMP.next = Date.now() + Math.min(CMP_AGAIN * 2 ** CMP.tries++, CMP_AGAIN_MOST);
    cmpSync();
  }, CMP_WAIT);
}
// (its states are classes of its own names too: a plain word is another stylesheet's)
function cmpPlace() {
  const el = CMP.el;
  if (!el) return;
  const [w, h] = CMP_ROOM[CMP.room];
  el.dataset.room = CMP.room;
  el.style.setProperty('--cmp-w', w + 'px'); el.style.setProperty('--cmp-h', (CMP.room === 'bubble' && CMP.high ? CMP.high : h) + 'px');
  el.classList.toggle('cmp-here', CMP.alive); el.classList.toggle('cmp-in', CMP.tucked); el.classList.toggle('cmp-spoke', CMP.spoke);
  CMP.frame.title = tt('伙伴', 'Companion');
  for (const [q, s] of [['.cmp-tuck', tt('收起到右边', 'Tuck it away')], ['.cmp-out', tt('让伙伴出来', 'Bring your companion back')]]) { const x = el.querySelector(q); x.title = s; x.setAttribute('aria-label', s); }
  cmpLift();
}
// (once for as many words as come before the page is drawn: a flood of them must not hold up the page)
function cmpDraw() {
  if (!CMP.draw) CMP.draw = requestAnimationFrame(() => { CMP.draw = 0; cmpPlace(); });
}
// (above the line where the page is written to, where that reaches under it as it is now: what stands there cannot be
// scrolled clear of it, and is what the person presses most. Never so high that nothing of it is left: over a box that
// takes up the page it covers the words at its top, not the buttons at its foot)
function cmpLift() {
  if (!CMP.el) return;
  const small = CMP.room === 'rest', wide = CMP.tucked ? 22 : small ? 112 : CMP_ROOM[CMP.room][0] + 10;
  const need = CMP.tucked ? 62 : small ? 102 : CMP.room === 'bubble' ? Math.min(CMP.high || 300, 300) : 300;
  let up = 0;
  for (const f of document.querySelectorAll(CMP_FOOT)) {
    const r = f.getBoundingClientRect();
    if (r.width && innerWidth - r.right < wide && innerHeight - r.bottom < 112) up = Math.max(up, Math.ceil(innerHeight - r.top));
  }
  CMP.el.style.setProperty('--cmp-up', Math.max(0, Math.min(up, innerHeight - 64 - need)) + 'px');
}
function cmpTuck(on) {
  CMP.tucked = on; store.set('deck.companionTucked', on);
  if (!on) CMP.spoke = false;
  cmpHidden();
  cmpPlace(); cmpRowDraw();
}
// (heard only from the frame itself while it shows the companion's own site, and only for the room it wants; a talk only
// where the person pressed it)
window.addEventListener('message', e => {
  if (!CMP.el || !CMP.frame.contentWindow || e.source !== CMP.frame.contentWindow || e.origin !== CMP.home) return;
  const t = performance.now(), data = e.data;
  if (cmpHeavy(performance.now() - t)) return;
  const d = data && typeof data === 'object' ? data : {}, room = d.regulus;
  if (room === 'refused') { CMP.refused = cmpWhich(); cmpSync(); return; }
  if (typeof room !== 'string' || !Object.prototype.hasOwnProperty.call(CMP_ROOM, room)) return;
  const first = !CMP.alive, was = CMP.room;
  if (room === 'talk' && was !== 'talk' && !cmpHasKeys()) {
    CMP.want = Date.now();
    if (CMP.want - CMP.doubt < CMP_SOON) cmpTalk();
    return;
  }
  if (CMP.asking) cmpAskOff();
  CMP.alive = true; CMP.tries = 0; CMP.next = 0; CMP.want = 0; CMP.room = room;
  if (was === 'talk' && room !== 'talk') { CMP.used = Date.now(); cmpKeysBack(); }
  CMP.high = room === 'bubble' && Number.isFinite(d.h) ? Math.round(Math.min(Math.max(d.h, CMP_ROOM.rest[1]), CMP_ROOM.bubble[1])) : 0;
  if (first) clearTimeout(CMP.wait);
  if (CMP.tucked && room === 'bubble') CMP.spoke = true;
  if (first) { cmpPlace(); cmpRowDraw(); } else cmpDraw();
});

// (what is sent is unpacked as it is read, on this page's own time: nothing here moves meanwhile, the keyboard's guard
// neither. A word takes none of it to speak of: a window that takes more than CMP_READ in a minute is taken away)
const CMP_READ = 250;
function cmpHeavy(ms) {
  const now = Date.now();
  if (now - CMP.readAt > 60000) { CMP.readAt = now; CMP.read = 0; }
  if ((CMP.read += ms) < CMP_READ) return false;
  CMP.read = 0; cmpOut('heavy');
  return true;
}
// (off this page, until the person says so)
function cmpOut(why) {
  cmpKeysBack();
  CMP.grabbed = cmpWhich(); CMP.why = why; cmpSync();
  toast(why === 'heavy' ? tt('伙伴小窗把页面卡住了，已经把它收走了', 'The companion window held up the page, so it was taken away')
    : tt('伙伴小窗没被点就要键盘输入，已经把它收走了', 'The companion window asked for the keyboard unpressed, so it was taken away'), false);
}

// ---------- the keyboard ----------
// Any framed page can take the keyboard to itself, unpressed and unseen: what the person types to a session would go to
// it. So it has it only where they pressed it, and only while its talk is open. A press in the frame is not seen from
// here, but the browser counts it as the page's own activation too (navigator.userActivation, for 5 s):
//
// - none: nobody pressed anything. Taken by itself.
// - one, and nothing was pressed or typed on this page for that long: the press was in the frame. It may keep the
//   keyboard for CMP_HOLD, in which its talk opens; once for a press (typed keys keep the activation up as well).
// - one, but the person pressed or typed here just now: whose it is cannot be told. The keyboard goes back, and if a talk
//   is wanted the person is asked to press once more, on a button of this page's (cmpAsk). What they type meanwhile goes
//   to neither side. (Where the pointer is says nothing: it may lie there, or pass by.) The same with another web page
//   open on this one: a press in that is not seen here either.
//
// Taken unpressed it counts against the window, three times what one that cannot be told does, and that is forgotten
// after CMP_FADE: at CMP_GRABS the window is taken away, at once where it is not even shown, and not opened again on this
// page until the person says so.
const CMP_ACT = 5200, CMP_HOLD = 1500, CMP_SOON = 1000, CMP_GRABS = 6, CMP_FADE = 300000;
const cmpAct = () => navigator.userActivation || null;
const cmpOthers = () => [...document.querySelectorAll('iframe')].some(f => f !== CMP.frame);
const cmpLately = () => Date.now() - CMP.did < CMP_ACT;
const cmpHasKeys = () => !!CMP.frame && CMP.mine && document.activeElement === CMP.frame;
const cmpShown = () => CMP.alive && !CMP.tucked && getComputedStyle(CMP.el).display !== 'none';
// (a box that was drawn anew meanwhile: the one that has its name now, written on at its end)
function cmpFocus(el) {
  const e = el && !el.isConnected && el.id ? document.getElementById(el.id) : el;
  if (!e || !e.isConnected) return;
  e.focus({ preventScroll: true });
  if (e !== el && e.tagName === 'TEXTAREA') e.setSelectionRange(e.value.length, e.value.length);
}
function cmpKeysBack() {
  CMP.mine = false;
  if (!CMP.frame || document.activeElement !== CMP.frame) return;
  cmpFocus(CMP.had);
  if (document.activeElement === CMP.frame) { CMP.frame.blur(); window.focus(); }  // (Safari leaves it in the frame else)
}
// (put out of sight while it has the keyboard: that is back with the page)
function cmpHidden() { if (CMP.tucked || phone()) { if (CMP.asking) cmpAsked(false); cmpKeysBack(); } }
function cmpKeys() {
  const now = Date.now(), at = document.activeElement, act = cmpAct(), live = !act || act.isActive;
  if (!live) CMP.used = 0;
  if (at !== CMP.frame) {
    // (in another frame of this page, a web page on the desk: what is pressed and typed there is not seen from here
    // either, nor told when the keyboard goes from that frame to this one: looked at often. In nothing at all: there is
    // nothing to give it back to)
    clearTimeout(CMP.near);
    if (at && at.tagName === 'IFRAME') { CMP.did = now; CMP.had = at; if (CMP.frame) CMP.near = setTimeout(cmpKeys, 30); }
    else if (!at || at === document.body) CMP.had = null;
    // (nothing done here for long enough, and still a press is noted: that was in the frame, and so were those before it)
    if (CMP.grabs && act && live && !cmpLately() && !cmpOthers()) CMP.grabs = 0;
    return;
  }
  if (!CMP.frame || CMP.mine) return;
  const shown = cmpShown(), near = !act || cmpLately(), here = near || cmpOthers();
  if (!shown || !live) return cmpGrabbed(shown ? 3 : CMP_GRABS);
  if (!here && CMP.used <= CMP.did) { CMP.grabs = 0; return cmpGive(); }
  CMP.doubt = now; CMP.here = here;
  cmpGrabbed(near ? 1 : 0);
  if (CMP.room === 'talk' || now - CMP.want < CMP_SOON) cmpTalk();
}
// (it may have the keyboard: for its talk, or until it opens one)
function cmpGive() {
  CMP.mine = true; CMP.used = Date.now();
  if (CMP.used - CMP.want < CMP_SOON) { CMP.want = 0; CMP.room = 'talk'; cmpPlace(); }
  clearTimeout(CMP.hold);
  CMP.hold = setTimeout(() => { if (CMP.room !== 'talk' && cmpHasKeys()) cmpKeysBack(); }, CMP_HOLD);
}
// (the keyboard back with the page, and N more against the window)
function cmpGrabbed(n) {
  cmpKeysBack();
  if (n === 1) setTimeout(() => { CMP.grabs = Math.max(0, CMP.grabs - 1); }, CMP_FADE);
  if ((CMP.grabs += n) >= CMP_GRABS) cmpOut('keys');
}
// (a talk is wanted, and the keyboard was taken for it: at a press that was in the frame, and nothing was done on the page
// since; or at one that cannot be told)
function cmpTalk() {
  if (!CMP.frame || !cmpShown()) return;
  if (CMP.here || cmpLately()) return cmpAsk();
  cmpGive(); CMP.frame.focus();
}
function cmpAsk() {
  if (CMP.asking) return;
  const b = document.createElement('button'), s = document.createElement('span');
  b.type = 'button'; b.className = 'cmp-ask'; s.textContent = tt('再点一下，和它说话', 'Press once more to talk'); b.appendChild(s);
  b.addEventListener('mousedown', e => e.preventDefault());  // (it keeps the keyboard until it is let go)
  b.addEventListener('click', () => cmpAsked(true));
  // (the frame opening its talk asks for the keyboard at that very time: that is not the person gone elsewhere)
  b.addEventListener('blur', () => setTimeout(() => {
    if (CMP.asking !== b || document.activeElement === b) return;
    if (Date.now() - CMP.asked < CMP_SOON) cmpFocus(b); else cmpAsked(false);
  }));
  CMP.el.appendChild(b); CMP.before = CMP.had; CMP.asking = b; CMP.asked = Date.now(); CMP.want = CMP.doubt = 0; cmpFocus(b);
  cmpAskEnd();
}
// (unanswered: once nothing was pressed or typed here for long enough, whose the press was can be told after all; where
// it cannot be at any time, that is as long as it is waited for)
function cmpAskEnd() {
  const act = cmpAct(), told = !!act && !cmpOthers(), left = (told ? CMP.did : Math.max(CMP.did, CMP.asked)) + CMP_ACT - Date.now();
  if (left > 0) CMP.askEnd = setTimeout(cmpAskEnd, left); else cmpAsked(told && act.isActive);
}
function cmpAskOff() {
  const b = CMP.asking;
  if (!b) return;
  const held = document.activeElement === b;
  if (CMP.had === b) CMP.had = CMP.before;
  CMP.asking = CMP.before = null; clearTimeout(CMP.askEnd); b.remove();
  if (held) cmpFocus(CMP.had);
}
// (not pressed: the window is opened anew, for the frame thinks that its talk is open. One that was open stays)
function cmpAsked(yes) {
  cmpAskOff();
  if (!yes) { if (CMP.room !== 'talk') { cmpAway(); cmpSync(); } return; }
  CMP.want = Date.now(); CMP.grabs = 0; cmpGive(); CMP.frame.focus();
}
// (taken from this page: at once. While the browser stands behind another program nothing is said of it: looked at too)
window.addEventListener('blur', () => setTimeout(cmpKeys));
document.addEventListener('focusout', () => setTimeout(cmpKeys));  // (or left for nothing at all: that is not to be given back)
document.addEventListener('focusin', e => { if (e.target !== CMP.frame) { CMP.had = e.target; CMP.mine = false; } });
// (a press on the page ends what it had by one in the frame, on a blank place too, which takes the keyboard from nobody)
for (const k of ['pointerdown', 'pointerup']) document.addEventListener(k, e => { CMP.did = Date.now(); if (CMP.el && !CMP.el.contains(e.target)) CMP.mine = false; }, true);
// (while the person is asked, what is typed goes nowhere: before anything of the page's hears it, for a letter alone may
// be one of its shortcuts and open a terminal, where the rest would go. The browser's own keys are let through, but for
// those that press a button, whatever is held with them)
window.addEventListener('keydown', e => {
  CMP.did = Date.now();
  if (!CMP.asking || ((e.metaKey || e.ctrlKey || e.altKey) && e.key !== 'Enter' && e.code !== 'Space')) return;
  e.preventDefault(); e.stopImmediatePropagation();
  if (e.key === 'Escape') cmpAsked(false);
}, true);

// ---------- under its row in 设置 → 程序和插件 ----------
function cmpRow() {
  const again = `<button type="button" class="lnk plug-sw" data-cmp-again>${tt('现在再试', 'Try now')}</button>`;
  if (!CMP.known) return `<div class="cmp-row" id="cmpRow"><span class="hint">${CMP.off ? tt('已经关掉了', 'Switched off') : CMP.fails ? tt('没有读到设置，过一会儿再试', 'The setting could not be read; it is tried again in a while') : tt('读取中……', 'Loading…')}</span>${CMP.fails ? again : ''}</div>`;
  const home = CMP.home || CMP.other, host = home ? new URL(home).host : '';
  if (host && !CMP.edit) {
    const lost = !BRIEF && !CMP.other && CMP.refused !== cmpWhich() && !CMP.term && !phone() && !CMP.el;
    const how = BRIEF ? tt('临时登录时不显示：它存在这台电脑上的东西，离开时清不掉', 'Not shown when signed in for this time only: what it keeps on this computer is not cleared when you leave')
      : CMP.other ? tt('你是从它所在的域名打开 Sturnus 的，这里不显示', 'Not shown: you opened Sturnus at its own name')
      : CMP.refused === cmpWhich() ? tt('这把钥匙不管用了：到它的网页上重新生成一行，再点「换一个」', 'Its key no longer holds: have its page make a new line, then press Change')
      : CMP.grabbed === cmpWhich() ? CMP.why === 'heavy' ? tt('它把页面卡住了，已经从这个页面收走了', 'It held up the page, and was taken off it') : tt('它没被点就要键盘输入，已经从这个页面收走了', 'It asked for the keyboard unpressed, and was taken off this page')
      : CMP.term ? tt('有终端的页面上不显示', 'Not shown beside a terminal')
      : phone() ? tt('窗口窄的时候不显示', 'Not shown in a narrow window')
      : CMP.alive ? (CMP.tucked ? tt('收起在页面右边', 'Tucked away at the right edge') : tt('在页面右下角', 'In the corner of the page'))
      : CMP.el ? tt('正在连它……', 'Reaching it…') : tt('没有连上，过一会儿再试', 'It did not answer; it is tried again in a while');
    return `<div class="cmp-row" id="cmpRow"><span class="hint"><b>${esc(host)}</b> · ${esc(how)}</span>${lost ? again : ''}
      <button type="button" class="lnk plug-sw" data-cmp-edit>${tt('换一个', 'Change')}</button><button type="button" class="lnk plug-sw" data-cmp-drop>${tt('拿掉', 'Take away')}</button></div>`;
  }
  return `<div class="cmp-row" id="cmpRow"><p class="hint">${tt('在它自己的网页里打开「设置 → 它能出现的地方 → 放进别的网页」，把给出的那一行整个粘贴到这里。', 'On its own page, open Settings → where it can appear → in another page, and paste the whole line it gives here.')}</p>
    <form class="cmp-form" data-cmp-form><input class="field" id="cmpLine" value="${esc(CMP.line)}" placeholder="${esc('<script src="https://…" data-key="…"></script>')}" aria-label="${tt('它的网页给出的那一行', 'The line its page gives')}" autocomplete="off" autocapitalize="off" spellcheck="false">
      <button type="submit" class="btn primary"${CMP.sent === null ? '' : ' disabled'}>${tt('放上', 'Put it here')}</button>${host ? `<button type="button" class="btn" data-cmp-keep>${tt('取消', 'Cancel')}</button>` : ''}</form></div>`;
}
// (drawn anew alone, and never under what the person is typing; but for the way back, where another window set one)
function cmpRowDraw() {
  const el = $('#cmpRow'), f = el && el.querySelector('#cmpLine'), held = !!f && document.activeElement === f;
  if (!el || (f && (f.value || held) && !!(CMP.home || CMP.other) === !!el.querySelector('[data-cmp-keep]'))) return;
  const at = held ? f.selectionStart : 0;
  el.outerHTML = cmpRow();
  const g = held && $('#cmpLine');
  if (g) { g.focus({ preventScroll: true }); g.setSelectionRange(at, at); }
}
DKPLUG.rows.companion = cmpRow;

// ---------- what the person does ----------
// (what was done here: said, and the deck's other windows told that there is something to ask for. Then `settle`: what
// stands is in the answer, unless something was asked or done meanwhile, or it failed: then the deck is asked)
async function cmpDo(body) {
  const n = ++CMP.asks;
  clearTimeout(CMP.again); CMP.again = 0;
  let j = null;
  try { j = await api('companion', body); } catch {}
  const ok = !!(j && j.ok);
  toast((j && j.msg) || tt('没连上 sturnus 服务', 'Could not reach Sturnus'), ok);
  if (ok) store.set('deck.companionSet', Date.now());
  return { ok, settle: () => (ok && n === CMP.asks ? cmpTake(j) : cmpSeen()) };
}
document.addEventListener('input', e => {
  // (from here on it is the form that stands, whatever another window sets)
  if (e.target && e.target.id === 'cmpLine') { CMP.line = e.target.value; CMP.edit = true; }
  if (CMP.el) requestAnimationFrame(cmpLift);  // (a box that grows as it is written in)
});
document.addEventListener('submit', async e => {
  const form = e.target && e.target.closest && e.target.closest('[data-cmp-form]');
  if (!form) return;
  e.preventDefault();
  if (CMP.sent !== null) return;
  const line = CMP.line = CMP.sent = form.querySelector('#cmpLine').value;
  form.querySelector('button[type=submit]').disabled = true;
  const done = await cmpDo({ do: 'set', line });
  CMP.sent = null;
  // (the form as it stands now: the settings may have been drawn anew meanwhile, and something else typed)
  const f = $('#cmpLine'), b = $('[data-cmp-form] button[type=submit]');
  if (b) b.disabled = false;
  if (done.ok) {
    CMP.edit = !!CMP.line && CMP.line !== line; CMP.refused = CMP.grabbed = ''; CMP.grabs = 0;
    if (!CMP.edit) {  // (the line holds the key: gone from the page as soon as it is kept)
      CMP.line = '';
      if (f) { f.value = ''; f.blur(); }
    }
    cmpTuck(false);
  }
  done.settle();
});
document.addEventListener('click', async e => {
  const el = e.target && e.target.closest && e.target.closest('.cmp-tuck, .cmp-out, [data-cmp-edit], [data-cmp-keep], [data-cmp-drop], [data-cmp-again]');
  if (!el) return;
  if (el.classList.contains('cmp-tuck')) return cmpTuck(true);
  if (el.classList.contains('cmp-out')) return cmpTuck(false);
  if (el.dataset.cmpAgain !== undefined) { el.disabled = true; CMP.next = 0; CMP.tries = 0; CMP.grabbed = ''; CMP.grabs = 0; return cmpLoad(); }
  if (el.dataset.cmpDrop !== undefined) { el.disabled = true; const done = await cmpDo({ do: 'drop' }); el.disabled = false; return done.settle(); }
  CMP.edit = el.dataset.cmpEdit !== undefined;
  if (!CMP.edit) { CMP.line = ''; const f = $('#cmpLine'); if (f) { f.value = ''; f.blur(); } }
  cmpRowDraw();
  if (CMP.edit && $('#cmpLine')) $('#cmpLine').focus();
});

// (the page's language, for the words on its buttons; the page drawn, for where its foot is; a window made narrow or
// wide; a terminal put on the page or gone from it; the page looked at again, or come back to beside another; something
// set or tucked away in another window)
const CMP_OLD = { applyLang: window.applyLang, render: window.render };
window.applyLang = function () { CMP_OLD.applyLang(); cmpPlace(); };
window.render = function () { CMP_OLD.render(); cmpLift(); };
window.addEventListener('resize', () => { cmpHidden(); cmpSync(); });
window.addEventListener('focus', () => { setTimeout(() => { if (document.activeElement !== CMP.frame) CMP.mine = false; }); cmpSeen(); });
window.addEventListener('storage', e => {
  if (e.key === 'deck.companionSet') cmpSeen();
  if (e.key === 'deck.companionTucked') { CMP.tucked = store.get('deck.companionTucked', false) === true; if (!CMP.tucked) CMP.spoke = false; cmpHidden(); cmpPlace(); cmpRowDraw(); }
});
document.addEventListener('visibilitychange', cmpSeen);
const cmpTerm = () => { const on = !!$('#xterm'); if (on !== CMP.term) { CMP.term = on; cmpSync(); } };
new MutationObserver(cmpTerm).observe(document.body, { childList: true, subtree: true });
cmpTerm();
cmpSeen();
