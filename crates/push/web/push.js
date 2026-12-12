// Sturnus: push to the phone (crates/push), a built-in plugin's page. Two things, both in the settings:
//
// - A section of 设置 → 通知, below the browser's own notifications: where pushes go (an address, its form, a token),
//   whether they name the session, the quiet hours, whether they carry a link (off until the person switches it on)
//   and the address the phone opens Sturnus at; save, a test, and what became of the last push. Drawn from
//   GET /api/push, saved by POST /api/push (do: set, token_drop, test). The token is typed and sent once and never
//   comes back: the field only says whether one is kept.
// - A line under the plugin's row in 设置 → 程序和插件 (DKPLUG.rows): where pushes go now, and the way to the section.
//
// What the person typed is kept across a redraw of the settings (PU.draft) until it is saved; and while a push is
// followed (asked each second), the fields are not drawn again while one has the focus or holds what differs from
// what was loaded: only the last push's line is (puTyping). Carried in the program and given to the page only while
// the plugin is on (plug.js loads it after the page's own scripts). Every word the deck sends is escaped before it is
// drawn.

'use strict';

const PU = { j: null, at: 0, busy: false, draft: null, wait: 0 };
const PU_FORMS = [['ntfy', 'ntfy'], ['json', 'JSON']];

// ---------- what the deck says ----------
// (FORCE: after the person saved or removed something, the fields drawn anew from what the deck keeps now)
async function puLoad(force) {
  if (PU.busy) return;
  PU.busy = true;
  let j = null;
  try { j = await dkGet('/api/push'); } catch {}
  PU.busy = false;
  if (j && j.ok) { PU.j = j; PU.at = Date.now(); }
  if (!($('#settings') && !$('#settings').hidden && pane === 'notify')) return;
  if (force || !puTyping()) puDraw(); else puStatus();
}
// (after a save or a test: asked again each second until what was being sent is done, for half a minute at most)
function puFollow() {
  clearTimeout(PU.wait);
  const until = Date.now() + 30000;
  const step = async () => {
    await puLoad();
    if (PU.j && PU.j.sending && Date.now() < until) PU.wait = setTimeout(step, 1000);
  };
  PU.wait = setTimeout(step, 600);
}

// ---------- the section ----------
const puStr = v => (typeof v === 'string' ? v : '');
const puHost = url => { const m = puStr(url).match(/^https?:\/\/([^/?#]+)/); return m ? m[1] : ''; };
const puWhen = at => new Date(at * 1000).toLocaleString(LANG === 'en' ? 'en-GB' : 'zh-CN', { month: 'numeric', day: 'numeric', hour: '2-digit', minute: '2-digit' });
// (what the deck keeps, as the fields show it)
function puLoaded() {
  const j = PU.j || {};
  return { url: puStr(j.url), form: j.form === 'json' ? 'json' : 'ntfy', token: '', names: j.names !== false, links: j.links === true, from: puStr(j.quiet_from), to: puStr(j.quiet_to), link: puStr(j.link) };
}
// (what is in the fields: what the person typed, else what the deck keeps)
function puVals() {
  return PU.draft || puLoaded();
}
function puRead() {
  const box = $('#puBox');
  if (!box || !box.querySelector('#puUrl')) return;
  const v = id => (box.querySelector('#' + id) || {}).value || '';
  const on = id => !!(box.querySelector('#' + id) || {}).checked;
  PU.draft = { url: v('puUrl').trim(), form: puVals().form, token: v('puToken'), names: on('puNames'), links: on('puLinks'), from: v('puFrom'), to: v('puTo'), link: v('puLink').trim() };
}
// (whether the person is at the fields: one of them has the focus, or holds what differs from what was loaded)
function puTyping() {
  const box = $('#puBox');
  if (!box || !box.querySelector('#puUrl')) return false;
  const a = typeof document !== 'undefined' ? document.activeElement : null;
  if (a && a.tagName === 'INPUT' && box.contains(a)) return true;
  const was = puLoaded(), f = id => box.querySelector('#' + id) || {};
  return [['puUrl', was.url], ['puToken', ''], ['puFrom', was.from], ['puTo', was.to], ['puLink', was.link]].some(([id, w]) => (f(id).value || '') !== w)
    || !!f('puNames').checked !== was.names || !!f('puLinks').checked !== was.links;
}
// (while the person is at the fields: only what became of the last push, and whether a test can be asked for)
function puStatus() {
  const box = $('#puBox');
  if (!box) return;
  const last = box.querySelector('#puLast'), test = box.querySelector('[data-pu-test]');
  if (last) last.innerHTML = puLast();
  if (test) test.disabled = !!(PU.j && PU.j.sending);
}
function puLast() {
  const j = PU.j;
  if (!j) return '';
  if (j.sending) return `<span class="hint">${tt('正在发…', 'Sending…')}</span>`;
  const l = j.last;
  if (!l || typeof l.at !== 'number') return `<span class="hint">${tt('还没有发过。', 'Nothing sent yet.')}</span>`;
  const what = l.test ? tt('测试', 'Test') : tt('上一条', 'Last push');
  return l.ok
    ? `<span class="pu-ok">${what} · ${esc(puWhen(l.at))} · ${tt('发出了', 'sent')}</span>`
    : `<span class="pu-bad">${what} · ${esc(puWhen(l.at))} · ${tt('没发出：', 'not sent: ')}${esc(puStr(l.why))}</span>`;
}
function puDraw() {
  const box = $('#puBox');
  if (!box) return;
  const j = PU.j || {}, v = puVals(), usual = puStr(j.link_usual);
  box.innerHTML = `<h3 class="kset-h">${tt('推送到手机', 'Push to the phone')}</h3>
    <p class="lead">${tt('有会话停下来等你回答、20 秒后还在等时，往你设的地址发一条很短的推送：会话的名字和它在等你（打开下面的「链接」时再带一个链接）。每个提示只推一次，一分钟最多一条。不设地址就什么都不发。', 'When a session has stopped for your answer and still waits 20 seconds later, one short push goes to the address you set: the session’s name and that it waits (and a link, when you switch Link on below). Once for a prompt, one a minute at most. With no address, nothing is sent.')}</p>
    <details class="pu-more"><summary>${tt('推送里有什么、没有什么', 'What a push carries, and what it does not')}</summary>
      <p>${tt('只有标题 Sturnus 和一行字，比如：「修登录页」在等你回答；几个一起时是：3 个会话在等你回答。会话的名字只留下字母、数字、空格和 - _，最多 40 个字。打开「链接」时再带一个链接。不带提示的内容：没有命令、文件名、问题、项目路径。这些会经过你选的服务（比如 ntfy 服务器）。令牌只存在这台机器上，不显示、不写进日志，地址换了就删掉。这些只能在登录了的浏览器里改，会话读不到也改不了。', 'Only the title Sturnus and one line, such as: “fix-login” is waiting for your answer; or, for several: 3 sessions are waiting for your answer. The session’s name keeps only letters, digits, spaces and - _, 40 at most. A link only when you switch Link on. Nothing of the prompt: no command, file name, question or project path. All of it passes the service you chose (an ntfy server, say). The token is kept on this machine only, never shown or logged, and removed when the address changes. Only a signed-in browser changes any of this; sessions can neither read nor change it.')}</p></details>
    <div class="f-row"><label for="puUrl">${tt('地址', 'Address')}</label><input class="field" id="puUrl" value="${esc(v.url)}" placeholder="https://ntfy.example.com/${tt('主题', 'topic')}" autocomplete="off" spellcheck="false"></div>
    <div class="f-row"><label>${tt('格式', 'Form')}</label><div class="pu-form"><div class="seg">${PU_FORMS.map(([k, l]) => `<button type="button" data-pu-form="${k}" class="${v.form === k ? 'on' : ''}">${l}</button>`).join('')}</div>
      <span class="hint">${v.form === 'json' ? tt('一个 JSON：title、text、link、count、at', 'A JSON object: title, text, link, count, at') : tt('ntfy 的格式：这一行做正文，标题和链接放在头里', 'As ntfy takes it: the line as the body, title and link in the headers')}</span></div></div>
    <div class="f-row"><label for="puToken">${tt('令牌', 'Token')}</label><div class="inline"><input class="field" id="puToken" type="password" value="${esc(v.token)}" autocomplete="new-password" placeholder="${j.token ? tt('已保存；要换才填', 'Saved; fill in to replace it') : tt('要的话填（作为 Bearer 发送）', 'If it wants one (sent as Bearer)')}">${j.token ? `<button type="button" class="btn" data-pu-drop>${tt('删除令牌', 'Remove')}</button>` : ''}</div></div>
    <div class="f-row"><label>${tt('名字', 'Name')}</label><label class="check"><input type="checkbox" id="puNames" ${v.names ? 'checked' : ''}> ${tt('写出会话的名字（不写就是「有一个会话在等你回答」）', 'Name the session (else “A session is waiting for your answer”)')}</label></div>
    <div class="f-row"><label>${tt('安静时段', 'Quiet hours')}</label><div class="pu-quiet"><input class="field" id="puFrom" type="time" value="${esc(v.from)}" aria-label="${tt('从', 'From')}"><span class="hint">${tt('到', 'to')}</span><input class="field" id="puTo" type="time" value="${esc(v.to)}" aria-label="${tt('到', 'To')}"><span class="hint">${tt('这段时间里到点的不发，之后也不补', 'Nothing that comes due then is sent, then or later')}</span></div></div>
    <div class="f-row top"><label for="puLinks">${tt('链接', 'Link')}</label><div><label class="check"><input type="checkbox" id="puLinks" ${v.links ? 'checked' : ''}> ${tt('推送里带一个链接，点开就是那个会话', 'Add a link that opens the session')}</label>
      <p class="hint pu-hint">${tt('链接里有这台机器在 Tailscale 上的名字（或下面填的地址），你选的推送服务能看到它。', 'The link holds this machine’s name on your tailnet (or the address below), and the push service you chose sees it.')}</p>
      <input class="field pu-wide pu-link" id="puLink" value="${esc(v.link)}" placeholder="${esc(usual || tt('手机打开 Sturnus 的地址', 'The address the phone opens Sturnus at'))}" autocomplete="off" spellcheck="false" aria-label="${tt('手机打开 Sturnus 的地址', 'The address the phone opens Sturnus at')}">
      <p class="hint pu-hint">${!j.links ? tt('手机打开 Sturnus 的地址。不填就用这台机器在 Tailscale 上的地址。', 'The address the phone opens Sturnus at. Left empty, this machine’s address on Tailscale.') : usual ? tt(`手机打开 Sturnus 的地址。不填就用 Tailscale 上的：${esc(usual)}`, `The address the phone opens Sturnus at. Left empty, Tailscale’s: ${esc(usual)}`) : tt('这台机器不在 Tailscale 上：不填的话，推送不带链接。', 'This machine is not on Tailscale: left empty, pushes carry no link.')}</p></div></div>
    <div class="f-row"><label></label><div class="inline pu-acts"><button type="button" class="btn primary" data-pu-save>${tt('保存', 'Save')}</button><button type="button" class="btn" data-pu-test ${j.sending ? 'disabled' : ''}>${tt('保存并发一条测试', 'Save and send a test')}</button></div></div>
    <div class="result pu-last" id="puLast">${puLast()}</div>`;
}

// (the settings: this section below the browser's notifications, kept as typed across a redraw)
const PU_OLD = { drawSettings: window.drawSettings };
window.drawSettings = function () {
  if (pane === 'notify') puRead();
  PU_OLD.drawSettings();
  if (pane !== 'notify' || !$('#settingsBody')) return;
  const box = document.createElement('div');
  box.id = 'puBox'; box.className = 'pu';
  $('#settingsBody').appendChild(box);
  puDraw();
  if (!PU.j || Date.now() - PU.at > 5000) puLoad();
};

// (under its row in 程序和插件: where pushes go now, and the way to the section)
DKPLUG.rows.push = () => {
  const j = PU.j, host = j && j.on ? puHost(j.url) : '';
  const say = !j ? '' : host ? tt(`发到 ${host}`, `Sent to ${host}`) : tt('还没有设地址：什么都不发', 'No address set: nothing is sent');
  return `<div class="pu-row">${say ? `<span class="hint">${esc(say)}</span>` : ''}<button type="button" class="lnk plug-sw" data-plug-pane="notify">${tt('设置 → 通知', 'Settings → Notifications')}</button></div>`;
};

// ---------- what the person does ----------
async function puSave() {
  puRead();
  const d = puVals();
  let j = null;
  try { j = await api('push', { do: 'set', url: d.url, form: d.form, names: d.names, links: d.links, link: d.link, quiet_from: d.from, quiet_to: d.to, token: d.token }); } catch {}
  if (!j) { toast(tt('没连上 sturnus 服务', 'Could not reach Sturnus'), false); return false; }
  toast(j.msg || '', !!j.ok);
  if (j.ok) PU.draft = null;
  await puLoad(true);
  return !!j.ok;
}
document.addEventListener('click', async e => {
  const el = e.target && e.target.closest && e.target.closest('[data-pu-form], [data-pu-save], [data-pu-test], [data-pu-drop]');
  if (!el || !$('#puBox') || !$('#puBox').contains(el)) return;
  if (el.dataset.puForm !== undefined) {
    if (!PU_FORMS.some(([k]) => k === el.dataset.puForm)) return;
    puRead(); PU.draft = { ...puVals(), form: el.dataset.puForm }; puDraw(); return;
  }
  el.disabled = true;
  if (el.dataset.puSave !== undefined) { await puSave(); el.disabled = false; return; }
  if (el.dataset.puDrop !== undefined) {
    puRead();
    let j = null;
    try { j = await api('push', { do: 'token_drop' }); } catch {}
    toast((j && j.msg) || tt('没有删掉', 'Not removed'), !!(j && j.ok));
    await puLoad(true); return;
  }
  if (el.dataset.puTest !== undefined) {
    if (!(await puSave())) { el.disabled = false; return; }
    let j = null;
    try { j = await api('push', { do: 'test' }); } catch {}
    toast((j && j.msg) || tt('没有发出去', 'Not sent'), !!(j && j.ok));
    if (j && j.ok) puFollow();
    await puLoad(true);
  }
});

puLoad();
