// The access check: how this visit stands, and what in it may let the content out (docs/design/briefs/83-access-check.md).
//
// The deck knows its side (GET /api/check: crates/deck/src/web/check.rs); what only the browser knows of itself is looked at
// here. What neither may see is on the computer one sits at: there a command looks (web/there.sh), and shows what it found
// there alone. What could not be looked at is `unknown`, and never counted as in order.
'use strict';
const CK = { j: null, lang: '', at: 0, busy: null, failed: false, bad: false, open: new Set() };
const CK_LV = ['bad', 'warn', 'unknown', 'info', 'ok'];
const ckItem = (id, level, name, short, say = '', act = '') => ({ id, level, name, short, say, act });

// ---------- what the browser knows ----------
function ckBrowser(ua = navigator.userAgent) {
  const hit = (re, name) => { const m = re.exec(ua); return m && `${name} ${m[1]}`; };
  return hit(/Edg(?:A|iOS)?\/(\d+)/, 'Edge') || hit(/OPR\/(\d+)/, 'Opera') || hit(/(?:Firefox|FxiOS)\/(\d+)/, 'Firefox') || hit(/(?:Chrome|CriOS)\/(\d+)/, 'Chrome')
    || (/Safari\//.test(ua) && hit(/Version\/(\d+)/, 'Safari')) || tt('浏览器', 'a browser');
}
const ckSystem = (ua = navigator.userAgent) => (/iPhone|iPod/.test(ua) ? 'iPhone' : /iPad/.test(ua) || (/Macintosh/.test(ua) && navigator.maxTouchPoints > 1) ? 'iPad' : /Android/.test(ua) ? 'Android' : /Windows/.test(ua) ? 'Windows' : /Macintosh/.test(ua) ? 'macOS' : /Linux/.test(ua) ? 'Linux' : '');
// (what is on the page and was not put there by it: an extension's own elements and files, its marks on the page's root, and a
// translation. The page has one element with a dash in its name; every other is somebody's. An extension that only reads
// leaves nothing to be seen, and that is said)
const CK_OWN = new Set(['lang', 'class', 'style', 'spellcheck', 'translate', 'dir', 'data-theme', 'data-skin', 'data-look', 'data-ws-color', 'data-brief', 'data-as', 'data-forget', 'inert']);
const CK_KNOWN = [[/grammarly|\bgr[-_]ext|gr-c-s-|gramm\b/, 'Grammarly'], [/immersive[-_]?translate/, 'Immersive Translate'], [/dark-?reader/, 'Dark Reader'], [/languagetool|^lt-|data-lt-/, 'LanguageTool'], [/cz-shortcut/, 'ColorZilla'], [/deepl/, 'DeepL'],
  [/1password|onepassword|com-1password/, '1Password'], [/bitwarden/, 'Bitwarden'], [/lastpass/, 'LastPass'], [/dashlane/, 'Dashlane'], [/monica/, 'Monica'], [/\bsider/, 'Sider'], [/loom/, 'Loom'], [/honey/, 'Honey'], [/merlin/, 'Merlin'], [/evernote/, 'Evernote'], [/mst(ex)?thash/, 'Edge Translate']];
const ckNamed = mark => (CK_KNOWN.find(([re]) => re.test(mark.toLowerCase())) || [0, mark])[1];
function ckForeign(doc = document, own = CK_OWN) {
  const marks = [], root = doc.documentElement, body = doc.body;
  for (const el of doc.querySelectorAll('*')) {
    const n = el.localName;
    if (n.includes('-') && n !== 'x-show' && el.namespaceURI === 'http://www.w3.org/1999/xhtml') marks.push(n);
    const from = el.getAttribute('src') || (n === 'link' && el.getAttribute('href')) || '';  // (a link in what a session said is not one of these)
    if (/^[a-z-]+-extension:\/\//.test(from)) marks.push(from.split('/').slice(0, 3).join('/'));
  }
  for (const el of root.children) if (el !== doc.head && el !== body) marks.push(el.id || el.className || el.localName);
  for (const el of [root, body]) for (const a of el.attributes) if (!own.has(a.name) && !a.name.startsWith('aria-')) marks.push(a.name);
  if (body) for (const el of body.children) if (CK_KNOWN.some(([re]) => re.test(`${el.id} ${typeof el.className === 'string' ? el.className : ''}`.toLowerCase()))) marks.push(`${el.id} ${el.className}`.trim());
  return [...new Set(marks.map(m => ckNamed(String(m)).slice(0, 60)))];
}
const ckTranslated = (root = document.documentElement) => /\btranslated-(ltr|rtl)\b/.test(root.className) || !!root.querySelector('[_msttexthash]');
// (a function of the browser's own says so when it is written out; one put in its place shows its text. The page puts its
// own around `fetch` (app.js): so what stood there before any script of the page, and that the page's own still stands there)
const CK_FETCH = window.fetch;
function ckSwapped() {
  const say = f => { try { return Function.prototype.toString.call(f); } catch { return ''; } };
  return [['fetch', window.fetch === CK_FETCH ? FETCH_FIRST : null], ['XMLHttpRequest', XMLHttpRequest.prototype.open], ['XMLHttpRequest', XMLHttpRequest.prototype.send], ['WebSocket', WebSocket], ['addEventListener', EventTarget.prototype.addEventListener], ['Function.toString', Function.prototype.toString]]
    .filter(([, f]) => !/\{\s*\[native code\]\s*\}\s*$/.test(say(f))).map(([n]) => n).filter((n, i, a) => a.indexOf(n) === i);
}
// (one thing this browser cannot be asked is not known, and leaves the others as they are)
const ckTry = f => { try { return f(); } catch { return null; } };
function ckHere(j) {
  const out = [];
  const box = tt('它存的是界面的设置和没发出去的草稿，会话内容不存。', 'It keeps settings of the page and drafts not sent, not what sessions said.');
  if (BRIEF) out.push(ckItem('stay', 'ok', tt('这个浏览器', 'This browser'), tt('只登录这一次，不留内容', 'Signed in for this time, keeps nothing'),
    tt('关掉浏览器、半小时没开着页面，或满 12 小时就退出。浏览历史里仍会有网址，用完再清一下；更好的是用无痕窗口。', 'Signed out once the browser is closed, the page was not open for half an hour, or after 12 hours. The address stays in the history: clear it after, or better, use a private window.')));
  else if (j.brief) out.push(ckItem('stay', 'warn', tt('这个浏览器', 'This browser'), tt('已经改成只登录这一次，这一页还没跟上', 'Signed in for this time only by now, and this page is behind'),
    tt('这一页有没发出的内容，还照原来的样子存着。发出或删掉以后，它会自己重新载入。', 'Something on this page is not sent yet, and is kept here as before. Once it is sent or deleted, the page loads anew by itself.')));
  else out.push(ckItem('stay', 'info', tt('这个浏览器', 'This browser'), tt('会一直登录着，30 天内不用再登录', 'Stays signed in for 30 days'),
    `${box}${tt('', ' ')}${tt('这台电脑不是你一个人用的，就改成只登录这一次：现在存下的会清掉，关掉浏览器就退出。开着的标签页会重新载入，没发出的内容不留。', 'If you are not the only one at this computer, make it this time only: what it kept is cleared, and closing the browser signs out. Its open tabs load anew, and what was not sent is gone.')}`,
    `<button type="button" class="btn" data-ck-brief>${tt('改成只登录这一次', 'Make it this time only')}</button>`));
  if (!BRIEF && ckTry(() => Notification.permission) === 'granted' && store.get('deck.kNotify', false)) out.push(ckItem('notify', 'info', tt('系统通知', 'Notifications'), tt('开着：会话名和一句进展会留在这台电脑的通知中心', 'On: a session’s name and a line of it stay in this computer’s notifications'),
    tt('不想留，就在「设置 → 通知」里关掉这个浏览器的通知。', 'To leave none, turn them off for this browser in Settings → Notifications.')));
  if (j.way !== 'here') {
    const how = ckTry(() => performance.getEntriesByType('navigation')[0].nextHopProtocol) || '';
    if (j.way === 'https' && !how) out.push(ckItem('carried', 'unknown', tt('连接的样子', 'How it is carried'), tt('这个浏览器没说是怎么连上的', 'This browser does not say how it was reached'),
      tt('平时从这里看得出中间有没有代理转了一手，这次看不出。重新载入页面再查一次，或者用下面的命令查证书和代理。', 'It usually shows whether a proxy stands in between; not this time. Reload the page and look again, or let the command below look at the certificate and the proxy.')));
    if (j.way === 'https' && how === 'http/1.1') out.push(ckItem('hop', 'warn', tt('连接的样子', 'How it is carried'), tt('不像是直接连到这台机器的', 'Not as a straight line to this machine looks'),
      tt('直接连上时浏览器用的是 HTTP/2，这次是 HTTP/1.1。常见的原因是那台电脑上的代理或安全软件转了一手。用下面的命令查证书和代理。', 'A straight line is HTTP/2; this one is HTTP/1.1. Most often a proxy or security software on that computer stands in between: the command below looks at the certificate and the proxy.')));
  }
  const translated = ckTry(ckTranslated), foreign = ckTry(ckForeign), swapped = ckTry(ckSwapped), dark = [translated, foreign, swapped].includes(null);
  if (translated) out.push(ckItem('translated', 'warn', tt('网页翻译', 'Translation'), tt('正开着：页面上的字会发给翻译服务', 'On: the words of the page go to a translation service'),
    tt('在浏览器的翻译按钮里选「显示原文」，再选「一律不翻译此网站」。', 'Choose “Show original” in the browser’s translate button, then “Never translate this site”.')));
  if (swapped && swapped.length) out.push(ckItem('swapped', 'warn', tt('浏览器的功能被改过', 'The browser’s own functions'), tt('有扩展换掉了收发数据的函数', 'An extension put its own in place of those that send and receive'),
    `${tt('被换掉的：', 'Changed: ')}${swapped.join(tt('、', ', '))}${tt('。换掉它们的程序看得到页面收发的全部内容。用下面的命令看是哪个扩展，或者换成没有扩展的无痕窗口。', '. Whatever did it sees all that the page sends and receives. The command below shows which extensions there are; or use a private window without them.')}`));
  if (foreign && foreign.length) out.push(ckItem('foreign', 'warn', tt('扩展', 'Extensions'), tt('有扩展在这个页面上加了东西', 'An extension put something on this page'),
    `${tt('留下的痕迹：', 'What it left: ')}${foreign.join(tt('、', ', '))}${tt('。能往页面上加东西的，也读得到页面。不放心的在扩展里停用，或者用没有扩展的无痕窗口。', '. What can add to the page can read it. Turn off those you do not trust, or use a private window without extensions.')}`));
  if (dark) out.push(ckItem('page', 'unknown', tt('这个页面', 'This page'), tt('这个浏览器不让页面看全自己', 'This browser does not let the page see all of itself'),
    tt('有没有扩展或翻译改过它，没有查全。用下面的命令查，或者换一个新一点的浏览器。', 'Whether an extension or a translation changed it is not fully known: use the command below, or a newer browser.')));
  else if (!foreign.length && !swapped.length && !translated) out.push(ckItem('page', 'ok', tt('这个页面', 'This page'), tt('没看到扩展或翻译留下的痕迹', 'No trace of an extension or a translation'),
    tt('只读不改的扩展，页面自己看不出来，要用下面的命令查。', 'An extension that only reads leaves nothing to be seen from here: the command below finds it.')));
  if (navigator.webdriver) out.push(ckItem('driven', 'warn', tt('浏览器', 'Browser'), tt('正由程序操控', 'Driven by a program'), tt('有自动化程序在控制这个浏览器窗口，它看得到页面。', 'A program steers this browser window, and sees the page.')));
  return out;
}

// ---------- asking ----------
async function ckAsk() {
  const stop = new AbortController(), timer = setTimeout(() => stop.abort(), 20000);
  try {
    const r = await fetch('/api/check', { cache: 'no-store', headers: { 'X-Lang': LANG }, signal: stop.signal }), j = await r.json();
    if (!j.ok) throw new Error('no');
    return j;
  } finally { clearTimeout(timer); }
}
// (one at a time; whoever asks meanwhile gets the same. FRESH: not what was found within the last minute)
async function ckLook(fresh) {
  if (CK.busy) return CK.busy;
  if (!fresh && ckOf() && Date.now() - CK.at < 60000) return CK.j;
  const lang = LANG;
  CK.busy = Promise.resolve().then(ckAsk).then(j => { CK.j = j; CK.lang = lang; CK.failed = false; }, () => { CK.failed = true; }).then(() => {
    CK.busy = null; CK.at = Date.now();
    const was = CK.bad;
    // (not reached now: what was bad when it last was is so until it is known to be over)
    if (!CK.failed) CK.bad = ckAll(CK.j).some(i => i.level === 'bad');
    if (CK.bad !== was) render();
    // (the page went over to another language meanwhile)
    return CK.failed || CK.lang === LANG ? CK.j : ckLook(true);
  });
  ckDraw();
  const j = await CK.busy;
  ckDraw();
  return j;
}
// (what was found, while it is still to be shown: in the language of the page, and with the deck in reach)
const ckOf = () => (CK.failed || CK.lang !== LANG ? null : CK.j);
const ckAll = (j = ckOf()) => {
  if (!j) return [];
  const here = ckHere(j), cut = here.some(i => i.id === 'hop');  // (then nothing of the line is said to be in order)
  const mine = [...j.items.filter(i => !(cut && i.id === 'line' && i.level === 'ok')).map(i => ({ ...i, act: i.drop.length ? `<button type="button" class="btn" data-ck-drop ${CK.busy ? 'disabled' : ''}>${tt(`移出这 ${i.drop.length} 个`, `Take out ${i.drop.length}`)}</button>` : '' })), ...here];
  return mine.sort((a, b) => CK_LV.indexOf(a.level) - CK_LV.indexOf(b.level));
};
// (the mark beside "Live", and a line on the desk: something serious, and nothing less, or it would always be there)
const ckLive = (off, small) => `<button type="button" data-ck-open class="ks-conn${off ? ' off' : CK.bad ? ' risk' : ''}" title="${CK.bad ? tt('这次访问可能在泄露内容，点开看', 'This visit may be letting content out: open to see') : tt('点开看这次访问安不安全', 'Open to see how safe this visit is')}${small ? ` · Sturnus ${esc(S.version || '')}` : ''}"><i></i>${small ? '' : off ? tt('连接中断，重试中', 'Reconnecting') : CK.bad ? tt('访问有风险', 'At risk') : tt('实时', 'Live')}</button>`;
const ckPill = () => (CK.bad ? `<button type="button" class="dk-pill ck-risk" data-ck-open title="${tt('这次访问可能在泄露内容，点开看', 'This visit may be letting content out: open to see')}">${tt('访问有风险', 'At risk')}</button>` : '');

// ---------- showing ----------
const ckRow = i => `<details class="ck-i" data-lv="${i.level}" data-ck-id="${i.id}" ${CK.open.has(i.id) || (i.level === 'bad' && !CK.open.has(`-${i.id}`)) ? 'open' : ''}><summary><i></i><b>${esc(i.name)}</b><span>${esc(i.short)}</span></summary>${i.say || i.act ? `<div>${i.say ? `<p>${esc(i.say)}</p>` : ''}${i.act || ''}</div>` : ''}</details>`;
function ckHead(all) {
  const n = lv => all.filter(i => i.level === lv).length, look = n('bad') + n('warn'), dark = n('unknown');
  if (CK.busy && !ckOf()) return ['wait', tt('正在查这次访问…', 'Looking at this visit…')];
  if (!ckOf()) return ['unknown', tt('没查成：没连上 Sturnus，或者它没及时回答', 'Could not look: Sturnus was not reached, or did not answer in time')];
  if (n('bad')) return ['bad', tt(`内容可能正在漏出去：${look} 件事要处理`, `Content may be getting out: ${look} to see to`)];
  if (look) return ['warn', tt(`${look} 件事要看一下`, `${look} to look at`) + (dark ? tt(`，${dark} 件没查到`, `, ${dark} not known`) : '')];
  if (dark) return ['unknown', tt(`没发现问题，但有 ${dark} 件没查到`, `Nothing found, but ${dark} not known`)];
  return ['ok', tt('这边能查的都没发现问题', 'Nothing found in what can be seen from here')];
}
function ckWay(j, all) {
  const from = j.from || {}, here = j.way === 'here', cut = ['middle', 'hop'].map(id => all.find(i => i.id === id)).find(Boolean), name = here ? tt('这台机器', 'This machine') : from.name || tt('这台设备', 'This device');
  const line = here ? tt('不经过网络', 'Over no network') : j.way === 'plain' ? tt('Tailscale 加密，没有 https', 'Tailscale’s encryption, no https') : `https ${tt('＋', '+')} Tailscale`;
  const how = cut ? (cut.level === 'bad' ? tt('中间有别的程序', 'something in between') : tt('可能经过别的程序', 'perhaps by way of something else')) : here ? '' : from.direct ? tt('两台设备直连', 'device to device') : from.relay ? tt(`经中转站 ${from.relay}`, `by relay ${from.relay}`) : '';
  return `<div class="ck-way" data-way="${cut ? cut.level : esc(j.way)}"><div><b>${esc(name)}</b><span>${esc(ckBrowser())}${ckSystem() ? ` · ${esc(ckSystem())}` : ''}</span></div>
    <div class="ck-line"><span>${esc(line)}</span><i></i><span>${esc(how)}</span></div>
    <div><b>Sturnus</b><span>${esc(here ? '127.0.0.1' : j.machine)}</span></div></div>`;
}
// (a space before it, and no file for the history: most shells then write it down nowhere)
const ckCmd = j => `${j.way === 'here' ? '' : ' unset HISTFILE; '}curl -fsS '${j.there}/there.sh${LANG === 'en' ? '?en' : ''}' | sh`;
function ckThere(j) {
  const sys = ckSystem(), mac = sys === 'macOS', here = j.way === 'here';
  const own = [
    tt('地址栏里点开证书：签发者应该是 Let’s Encrypt。写着公司或安全软件的名字，就是中间有东西拆开了 https。', 'The certificate, from the address bar: it should be issued by Let’s Encrypt. A company’s or a security program’s name there means something opens https in between.'),
    tt('扩展：chrome://extensions（Edge 是 edge://extensions）里，权限写着「读取和更改您在所有网站上的数据」的都读得到这个页面。', 'Extensions: at chrome://extensions (edge://extensions), each that may “read and change all your data on all websites” can read this page.'),
    tt('密钥记录：chrome://version 的「命令行」里不该有 ssl-key-log-file，系统的环境变量里不该有 SSLKEYLOGFILE。', 'Key log: the command line at chrome://version should not have ssl-key-log-file, nor the system’s environment SSLKEYLOGFILE.'),
    tt('公司的电脑：管理软件看得到屏幕和文件，网页这边做什么都拦不住。', 'A company’s computer: its management software can see the screen and files, whatever a page does.'),
    tt('用完以后：无痕窗口关掉就行；普通窗口，在「清除浏览数据」里清掉这个网站。', 'After use: close the private window; for an ordinary one, clear this site under “Clear browsing data”.'),
  ];
  const list = `<ul>${own.map(x => `<li>${x}</li>`).join('')}</ul>`;
  if (!mac || !j.there) return `<h4>${tt('这台设备上的事，要自己看', 'What is on this device is yours to look at')}</h4><p class="hint">${tt('装了哪些扩展、有没有别的程序在看，浏览器不让网页知道。', 'Which extensions there are, and whether another program watches, a browser does not tell a page.')}</p>${list}`;
  return `<h4>${here ? tt('这台电脑上的事，网页看不到', 'What a page cannot see of this computer') : tt('你面前这台电脑上的事，网页看不到', 'What a page cannot see of the computer before you')}</h4>
    <p class="hint">${tt('装了哪些扩展、有没有在记密钥、有没有代理或远程控制、浏览器里留下了什么。在它的「终端」里运行这一条：只读，不改东西，结果只显示在那里，几秒钟。', 'Which extensions there are, whether keys are logged, a proxy or remote control runs, what the browser kept. Run this in its Terminal: it only reads, changes nothing, shows what it found there alone, and takes a few seconds.')}</p>
    <div class="ck-cmd"><code>${esc(ckCmd(j))}</code><button type="button" class="btn" data-ck-copy>${tt('复制', 'Copy')}</button></div>
    <details class="ck-own" data-ck-id="own" ${CK.open.has('own') ? 'open' : ''}><summary>${tt('不想运行命令，自己看这几样', 'Or look at these yourself')}</summary>${list}${here ? '' : `<p class="hint">${tt('开头的空格和 unset HISTFILE，是不让这一行进终端的历史记录。少数终端的设置仍会记下它，里面只有这个地址；命令的结果里会说历史里有没有。', 'The space before it and unset HISTFILE keep this line out of the terminal’s history. A few terminals are set to write it down all the same; it has nothing but this address in it, and the result says whether the history has it.')}</p>`}</details>`;
}
function ckHtml() {
  const all = ckAll(), [lv, say] = ckHead(all), fine = all.filter(i => i.level === 'ok'), rest = all.filter(i => i.level !== 'ok'), j = ckOf();
  return `<div class="ck-top" data-lv="${lv}"><i></i><b>${say}</b><button type="button" class="btn" data-ck-again ${CK.busy ? 'disabled' : ''}>${CK.busy ? tt('在查…', 'Looking…') : tt('再查一次', 'Look again')}</button></div>
    ${j ? `${ckWay(j, all)}<div class="ck-rows">${rest.map(ckRow).join('')}
      ${fine.length ? `<details class="ck-fine" data-ck-id="fine" ${CK.open.has('fine') ? 'open' : ''}><summary>${tt(`${fine.length} 件正常`, `${fine.length} in order`)}<span>${fine.map(i => esc(i.name)).join(tt('、', ', '))}</span></summary>${fine.map(ckRow).join('')}</details>` : ''}</div>
      <div class="ck-there">${ckThere(j)}</div>` : ''}`;
}
function ckDraw() {
  const box = $('#ckBox');
  if (!box) return;
  box.innerHTML = ckHtml();
  ckUses();
}
// (the lists of who is signed in: which device it is, and whether its page is open now)
const ckUse = key => ((ckOf() || {}).uses || []).find(u => u.key === key);
function ckUses() {
  for (const el of document.querySelectorAll('#accessBody [data-ck-use]')) {
    const u = ckUse(el.dataset.ckUse) || {}, name = el.closest('.acc-row').querySelector('[data-ck-dev]');
    for (const x of [el, name]) if (x && x.dataset.was === undefined) x.dataset.was = x.textContent;  // (as the list itself has it)
    el.textContent = u.open ? tt(' · 正开着', ' · open now') : u.seen ? ` · ${t('最近用过 {t}', { t: ago(u.seen) })}` : el.dataset.was;
    if (name) name.textContent = u.device || name.dataset.was;
  }
}
function ckOpen() { pane = 'access'; openSettings(); }

document.addEventListener('toggle', e => {
  const id = e.target.dataset && e.target.dataset.ckId;
  if (!id) return;
  CK.open.delete(id); CK.open.delete(`-${id}`); CK.open.add(e.target.open ? id : `-${id}`);
}, true);
document.addEventListener('click', async e => {
  const el = e.target.closest && e.target.closest('[data-ck-again], [data-ck-copy], [data-ck-brief], [data-ck-drop], [data-ck-open]');
  if (!el) return;
  if (el.matches('[data-ck-open]')) return ckOpen();
  if (el.matches('[data-ck-again]')) return void ckLook(true);
  if (el.matches('[data-ck-copy]')) {
    const ok = await toClipboard(ckCmd(CK.j));
    return void toast(ok ? tt('复制好了，粘贴到那台电脑的终端里', 'Copied: paste it into that computer’s Terminal') : tt('没复制成，选中它自己复制', 'Not copied: select it and copy it'), !!ok);
  }
  if (el.disabled) return;
  if (el.matches('[data-ck-brief]')) {
    // (nothing is written meanwhile: it would be gone with the page, unsaid. What was sent just now comes back into its field
    // if it did not get there, so that is waited for; and what came back was not asked about yet)
    const going = posting > 0, free = () => { el.disabled = false; document.body.inert = false; };
    el.disabled = true; document.body.inert = true;
    for (let n = 0; posting && n < 100; n++) await new Promise(ok => setTimeout(ok, 100));
    if (posting) { free(); return void toast(tt('还有东西正在发出，没有改。等它发完再点一次', 'Something is still being sent, and nothing was changed: press again once it is through'), false); }
    if (unsent() && (going || el.dataset.sure !== '1')) { free(); el.dataset.sure = '1'; el.textContent = tt('还有写了没发出的内容，会一起清掉。再点一次', 'What you wrote and did not send is cleared too: press again'); return; }
    const typed = typedAt, j = await api('access', { do: 'brief', as: signedAs }, 10).catch(() => null);
    if (!j || !j.ok) { free(); return void toast((j && j.msg) || tt('没得到回答，不知道改成了没有。真改成了，这一页几秒后会自己重新载入', 'No answer: whether it was changed is not known. If it was, this page loads anew by itself in a few seconds'), false); }
    // (cleared here and not by the answer alone: over plain http a browser does not follow that. The other tabs of this browser
    // are of the same sign-in, and would go on keeping things)
    tabsTell({ anew: true, as: signedAs });
    // (a browser that cannot hold a page still let them write meanwhile: nobody was asked about that)
    if (typedAt !== typed && unsent()) { free(); return void ckAnew(); }
    WORDS.clear(); heldOnce = null; forgetHere();
    return location.reload();
  }
  const keys = (ckAll().find(i => i.id === 'in') || {}).drop || [];
  if (el.disabled || !keys.length) return;
  el.disabled = true;
  // (the deck looks once more: one that came back since stays)
  const j = await api('access', { do: 'drop_idle', keys }).catch(() => null);
  if (!j || !j.ok) { el.disabled = false; return void toast((j && j.msg) || tt('没移出，再试一次', 'Not taken out: try again'), false); }
  const back = keys.length - j.gone;
  toast(tt(`移出了 ${j.gone} 个登录`, `Took out ${j.gone}`) + (back > 0 ? tt(`，${back} 个刚又用过或已经不在，没有动`, `; ${back} came back since or were gone, and were left`) : ''));
  drawAccess();
});
// (this sign-in is "this time only" by now, and that was pressed in another tab: nothing is kept in this browser any more, and
// the page comes anew once nothing written here would go with it, nor what is on its way and may come back. True when it goes;
// else it is asked again with the next state)
let ckHeard = false, ckTold = false;
function ckAnew() {
  if (!ckHeard) { ckHeard = true; forgetHere(true); }
  if (posting) return false;
  if (!unsent()) { location.reload(); return true; }
  if (!ckTold) toast(tt('这个浏览器已经改成只登录这一次。这一页还有没发出的内容：发出或删掉以后，它会自己重新载入', 'This browser is signed in for this time only by now. Something here is not sent yet: once you send or delete it, the page loads anew by itself'), false);
  ckTold = true;
  return false;
}
if (TABS) TABS.addEventListener('message', e => { if (e.data && e.data.anew && e.data.as === signedAs) ckAnew(); });
// (seen to now and then by itself, for the mark beside "Live": once the page stands, and every hour while it is looked at)
const ckSoon = () => { if (!document.hidden && Date.now() - CK.at > 3600000) ckLook(true); };
setTimeout(() => { ckSoon(); setInterval(ckSoon, 600000); }, 20000);
