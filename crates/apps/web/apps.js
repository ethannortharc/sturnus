// Sturnus: apps (the built-in plugin `apps`, crates/apps). Small programs of this machine that the deck starts, keeps
// running, deploys and shows: the list (#/apps), an app's own page with the page it serves in use beside its log
// (#/app/ID), and an app as a card on the desk (app:ID). What the deck answers: GET /api/apps (the list), ?id= (one,
// with its events), ?log=ID[&which=deploy] (the end of what it printed), ?found=1 (what listens here and is no app: `found`, the programs that answer with a page and can be made apps,
// and `others`, those that listen and show no page, which are only named);
// what it does: POST /api/apps { do: add | set | drop | start | stop | restart | deploy | test | seen }.
//
// This file is carried in the program and given to the page only while the plugin is on (plug.js loads it after the
// page's own scripts). It adds itself as they do: it wraps parseRoute, build, render and dkCrumb, and says through
// DKPLUG (desk.js) what only the frame can give: the way in on the top bar, its addresses, its kind of card.

'use strict';

// (`j`: the list as last answered; `one`: each app's own answer by id; `logs`: what each printed, by id and which;
// `form`: the form that is open (adding, or changing one), with what is typed; `found`: what listens here and is no
// app, read when its line is pulled open; `drop`: the app whose removal was asked once and waits for the second word)
const AP = { j: null, at: 0, busy: false, again: false, one: {}, logs: {}, form: null, formSig: '', found: null, others: null, othersOpen: false, foundOpen: false, foundAt: 0, drop: '', dropAt: 0, tab: store.get('deck.apps.tab', 'log'), seen: {}, sig: '', mounted: {},
  // (the tools of an app: the one opened, what was typed as its arguments, the second word asked for, the path edited)
  tool: '', targs: {}, sure: '', sureAt: 0, terr: null, keyNew: '', keyNewAt: 0, path: null, callsAll: false, mineAsk: 0, listAsk: 0, listSince: 0 };
const AP2 = { parseRoute: window.parseRoute, build: window.build, render: window.render, crumb: window.dkCrumb };
const AP_HASH = /^#\/apps?(\/|$)/, AP_ID = /^a-[0-9a-f]{10}$/;
DKP.push('apps', 'app');
DKPLUG.here.push(AP_HASH);
DKPLUG.cards.push(/^app:a-[0-9a-f]{10}$/);
DKPLUG.tabs.push({ key: 'apps', href: '#/apps', zh: '应用', en: 'Apps', at: ['apps', 'app'],
  more: () => (AP.j && AP.j.alerts > 0 ? `<i class="dk-due ap-alert" title="${tt(`${AP.j.alerts} 条告警还没看`, `${AP.j.alerts} alerts not looked at`)}"></i>` : '') });

const AP_I = {
  back: '<svg viewBox="0 0 20 20" aria-hidden="true"><path d="M11.5 5 6.5 10l5 5"/></svg>',
  play: '<svg viewBox="0 0 20 20" aria-hidden="true"><path d="M7 5.2v9.600l8-4.800z"/></svg>',
  stop: '<svg viewBox="0 0 20 20" aria-hidden="true"><rect x="6" y="6" width="8" height="8" rx="1.5"/></svg>',
  ship: '<svg viewBox="0 0 20 20" aria-hidden="true"><path d="M10 14V4.500M6.500 8 10 4.500 13.500 8M4.500 15.500h11"/></svg>',
  desk: '<svg viewBox="0 0 20 20" aria-hidden="true"><rect x="3.5" y="5" width="9" height="10" rx="1.8"/><path d="M14.500 7.500h1a1 1 0 0 1 1 1v6a1 1 0 0 1-1 1h-5"/></svg>',
  plus: '<svg viewBox="0 0 20 20" aria-hidden="true"><path d="M10 5v10M5 10h10"/></svg>',
};
// (how an app stands, in the person's words: [Chinese, English, the dot's kind])
const AP_ST = {
  up: ['在运行', 'running', 'up'], starting: ['启动中', 'starting', 'busy'], stopping: ['停止中', 'stopping', 'busy'],
  down: ['停了，正在重启', 'ended, being started again', 'bad'], failing: ['反复失败，不再自己重启', 'keeps failing, no longer started again', 'bad'], off: ['没在运行', 'not running', 'off'],
};
const AP_ST_ADDR = { up: ['连得上', 'answers', 'up'], down: ['连不上', 'does not answer', 'bad'], starting: ['在看', 'being looked at', 'busy'], closed: ['等你打开', 'waiting for you to open it', 'off'] };
// (the app as the page showed it: sent back with what the person says yes to, which holds only while it is so)
const apSeen = id => ((((AP.one[id] || {}).v || {}).app || apApp(id) || {}).seen || '');
const AP_BUSY = { build: ['构建中', 'building'], test: ['检查中', 'testing'], restart: ['重启中', 'restarting'] };
const apSt = a => (a.kind === 'address' ? AP_ST_ADDR : AP_ST)[a.state] || AP_ST.off;
const apAlive = a => a.kind === 'run' && ['up', 'starting', 'stopping'].includes(a.state);
const apHome = p => home(p);
const apApp = id => ((AP.j && AP.j.apps) || []).find(a => a.id === id) || ((AP.one[id] || {}).v || {}).app || null;
const apHref = id => `#/app/${encodeURIComponent(id)}`;
const apWhen = ts => (ts > 0 ? agoT(ts) : '');

// ---------- addresses ----------
window.parseRoute = function () {
  const h = location.hash.replace(/^#/, '');
  if (h === '/apps') return { name: 'apps' };
  const m = h.match(/^\/app\/([^/]+)$/);
  if (m) { let id = ''; try { id = decodeURIComponent(m[1]); } catch {} return AP_ID.test(id) ? { name: 'app', id } : { name: 'apps' }; }
  return AP2.parseRoute();
};
window.dkCrumb = function () {
  if (route.name === 'app') { const a = apApp(route.id); return a ? a.name : ''; }
  return route.name === 'apps' ? '' : AP2.crumb();
};

// ---------- reading ----------
const apOnDesk = () => route.name === 'desk' && DK.surf.piles.some(p => p.some(k => k.startsWith('app:')));
const apNear = () => route.name === 'apps' || route.name === 'app' || apOnDesk();
async function apLoad(force) {
  if (AP.busy) { if (force) AP.again = true; return; }
  if (!force && (document.hidden || Date.now() - AP.at < (apNear() ? 2500 : 30000))) return;
  AP.busy = true; AP.again = false;
  let j = null;
  try { j = await dkGet('/api/apps'); } catch {}
  AP.busy = false; AP.at = Date.now();
  if (j && j.ok) AP.j = j;
  // (no answer where there was one: the plugin may have been switched off elsewhere. plug.js asks, and loads the page
  // anew when it was)
  else if (AP.j && window.plugLoad) plugLoad();
  if (AP.again) return apLoad(true);
  if (S && dkOn()) render();
}
async function apLoadOne(id, force) {
  const c = AP.one[id] || (AP.one[id] = { v: null, at: 0, busy: false, none: false });
  if (c.busy || (!force && (document.hidden || Date.now() - c.at < 2500))) return;
  c.busy = true;
  try {
    const r = await fetch('/api/apps?id=' + encodeURIComponent(id), { cache: 'no-store', headers: { 'X-Lang': LANG } });
    if (r.status === 401) return void location.reload();
    if (r.ok) { c.v = await r.json(); c.none = false; } else if (r.status === 404) { c.none = true; c.v = null; }
  } catch {}
  c.busy = false; c.at = Date.now();
  if (S && route.name === 'app' && route.id === id) render();
}
async function apLoadLog(id, which) {
  const k = id + ':' + which, c = AP.logs[k] || (AP.logs[k] = { text: null, size: 0, at: 0, busy: false });
  if (c.busy || document.hidden || Date.now() - c.at < 2000) return;
  c.busy = true;
  try { const j = await dkGet(`/api/apps?log=${encodeURIComponent(id)}${which === 'deploy' ? '&which=deploy' : ''}`); if (j && j.ok) { c.text = j.text || ''; c.size = j.size || 0; } } catch {}
  c.busy = false; c.at = Date.now();
  apDrawLog(id);
}
async function apLoadFound(force) {
  if (!force && Date.now() - AP.foundAt < 15000) return;
  AP.foundAt = Date.now();
  try { const j = await dkGet('/api/apps?found=1'); if (j && j.ok) { AP.found = j.found || []; AP.others = j.others || []; } } catch {}
  if (S && route.name === 'apps') render();
}
// (an action, and what the deck says to it; the lists are read again at once)
async function apDo(body) {
  let j = null;
  try { j = await api('apps', body); } catch { toast(tt('没连上 sturnus 服务', 'The sturnus service did not answer'), false); return null; }
  if (j.msg) toast(j.msg, j.ok);
  apLoad(true);
  if (body.id) apLoadOne(body.id, true);
  return j;
}

// ---------- the pieces ----------
const apDot = a => { const k = a.busy ? 'busy' : apSt(a)[2]; return `<i class="ap-dot ${k}" aria-hidden="true"></i>`; };
const apStWords = a => (a.busy && AP_BUSY[a.busy] ? tt(...AP_BUSY[a.busy]) : tt(...apSt(a)));
function apSays(a) {
  if (!a.say) return '';
  return `<span class="ap-says lv-${esc(a.level || 'info')}" title="${esc(a.say)}"><i aria-hidden="true"></i><span>${esc(a.say)}</span><time>${esc(apWhen(a.said_at))}</time></span>`;
}
// (where its code stands: the folder, the commit it runs at, and whether the folder has moved on since)
function apCode(a) {
  if (a.kind !== 'run') return '';
  const moved = apAlive(a) && a.rev && a.rev_now && a.rev !== a.rev_now, rev = apAlive(a) ? a.rev : a.rev_now;
  return `<span class="ap-code" title="${esc(a.folder)}"><span class="f"><bdi>${esc(apHome(a.folder))}</bdi></span>${rev ? `<code>${esc(rev)}</code>` : ''}${moved ? `<em>${tt('代码变了，还没部署', 'code changed, not deployed')}</em>` : a.stale ? `<em>${tt('设置改了，重启后生效', 'settings changed: takes hold at the next start')}</em>` : ''}</span>`;
}
function apActs(a, big) {
  const dis = a.busy ? ' disabled' : '', b = (act, cls, icon, zh, en) => `<button type="button" class="dk-btn${cls}" data-ap-do="${act}" data-ap-id="${esc(a.id)}"${dis} title="${tt(zh, en)}">${icon}<span>${tt(zh, en).split('：')[0].split(':')[0]}</span></button>`;
  if (a.kind !== 'run') return '';
  // (a build or a test under way: the one thing to do with it is to give it up)
  if (a.busy === 'build' || a.busy === 'test') return `<button type="button" class="dk-btn" data-ap-do="cancel" data-ap-id="${esc(a.id)}" title="${tt('取消：结束正在跑的构建或检查，运行中的那个不动', 'Cancel: end the build or test under way; what runs is left as it is')}">${AP_I.stop}<span>${tt('取消', 'Cancel')}</span></button>`;
  const run = apAlive(a) ? b('stop', '', AP_I.stop, '停止', 'Stop') : b('start', big ? ' key' : '', AP_I.play, '启动', 'Start');
  const ship = b('deploy', '', AP_I.ship, '部署：构建、检查通过后重启', 'Deploy: build, test, then start anew');
  return (apAlive(a) ? ship + run : run + ship) + (big && a.test ? b('test', '', '', '检查：只跑检查命令', 'Test: run the test command alone') : '');
}
// (the steps of a deploy, the one under way marked; after it, how the last one went)
function apTrack(a) {
  const steps = [a.build ? ['build', tt('构建', 'Build')] : null, a.test ? ['test', tt('检查', 'Test')] : null, ['restart', tt('重启', 'Start anew')]].filter(Boolean);
  const at = steps.findIndex(s => s[0] === a.busy);
  const last = a.dep ? `<p class="ap-dep ${a.dep.ok ? 'ok' : 'bad'}"><b>${a.dep.ok ? tt('上次部署成功', 'Last deploy went through') : tt('上次部署没成', 'Last deploy failed')}</b><time>${esc(apWhen(a.dep.at))}</time><span>${esc(a.dep.what || '')}</span></p>` : '';
  if (at < 0) return last;
  return `<ol class="ap-track">${steps.map((s, i) => `<li class="${i < at ? 'done' : i === at ? 'now' : ''}">${i === at ? '<i class="dk-ping" aria-hidden="true"></i>' : ''}${esc(s[1])}</li>`).join('')}</ol>`;
}

// ---------- the form: an app added, or one changed ----------
function apFormOpen(a, pre) {
  AP.form = a ? { id: a.id, seen: a.seen || '', mode: a.kind === 'run' ? 'run' : 'url', name: a.name, folder: apHome(a.folder), run: a.run, port: String(a.port), build: a.build, test: a.test, path: a.path, url: a.kind === 'run' ? '' : a.url, tell: a.tell, more: !!(a.build || a.test || a.tell || (a.path && a.path !== '/')) }
    : { id: '', mode: 'run', name: '', folder: '', run: '', port: '', build: '', test: '', path: '/', url: '', tell: '', more: false, ...(pre || {}) };
  AP.formSig = '';
}
function apFormHtml() {
  const f = AP.form, run = f.mode === 'run', names = ((S && S.sessions) || []).map(s => s.name).filter((n, i, all) => n && all.indexOf(n) === i);
  const row = (k, zh, en, ph, hint = '', more = '') => `<label class="ap-f${more}"><span>${tt(zh, en)}</span><input class="ap-in" name="${k}" value="${esc(f[k] || '')}" placeholder="${esc(ph)}" autocomplete="off" spellcheck="false">${hint ? `<small>${hint}</small>` : ''}</label>`;
  return `<form class="ap-form" id="apForm" autocomplete="off">
    <div class="ap-fh"><b>${f.id ? tt('应用的设置', 'The app’s settings') : tt('添加应用', 'Add an app')}</b>
      ${f.id ? '' : `<span class="ap-seg" role="group"><button type="button" data-ap-mode="run" class="${run ? 'on' : ''}" aria-pressed="${run}">${tt('由 Sturnus 运行', 'Run by Sturnus')}</button><button type="button" data-ap-mode="url" class="${run ? '' : 'on'}" aria-pressed="${!run}">${tt('只是一个地址', 'Only an address')}</button></span>`}</div>
    <p class="ap-q">${run ? tt('给出代码所在的目录和启动命令。Sturnus 在那个目录里启动它、给它一个端口（环境变量 PORT）、它结束了就再启动；代码改了，点「部署」。', 'Give the folder of the code and the command that starts it. Sturnus starts it there, gives it a port (the variable PORT), and starts it again when it ends; when the code has changed, press Deploy.')
      : tt('一个在别处启动、或只有这台机器能访问的页面。Sturnus 不启动它，只看着它通不通，并在这里打开它。', 'A page started elsewhere, or one only this machine reaches. Sturnus does not start it: it sees whether it answers, and opens it here.')}</p>
    <div class="ap-fg">
      ${row('name', '名字', 'Name', tt('例如：机房监控', 'e.g. Rack monitor'))}
      ${run ? row('folder', '目录', 'Folder', '~/code/monitor') + row('run', '启动命令', 'Command', 'python3 -m http.server $PORT', tt('一行。端口用 $PORT。', 'One line. Its port is $PORT.'), ' wide')
        + row('port', '端口', 'Port', tt('留空：自动挑一个', 'empty: one is picked'), tt('没有页面的程序填 0。', 'For a program with no page: 0.'))
        : row('url', '地址', 'Address', 'http://127.0.0.1:9000/', '', ' wide')}
    </div>
    <button type="button" class="ap-more" data-ap-more aria-expanded="${f.more}">${f.more ? tt('收起', 'Less') : tt('更多：构建和检查命令、告警发给谁', 'More: build and test commands, who is told of alerts')}</button>
    ${f.more ? `<div class="ap-fg">
      ${run ? row('build', '构建命令', 'Build', 'npm run build', tt('部署的第一步，可以没有。', 'The first step of a deploy; may be none.'), ' wide') + row('test', '检查命令', 'Test', 'npm test', tt('没通过就不重启，正在跑的不动。', 'When it fails nothing is started anew: what runs is left.'), ' wide') + row('path', '打开的路径', 'Path opened', '/') : ''}
      <label class="ap-f"><span>${tt('告警发给哪条会话', 'Alerts go to the session')}</span><select class="ap-in" name="tell"><option value="">${tt('不发', 'none')}</option>${[...new Set([f.tell, ...names].filter(Boolean))].map(n => `<option value="${esc(n)}"${n === f.tell ? ' selected' : ''}>${esc(n)}</option>`).join('')}</select><small>${tt('应用说 alert 时，叫醒这条会话去处理。', 'When the app raises an alert, this session is woken to see to it.')}</small></label>
    </div>` : ''}
    <div class="ap-fb">${f.id ? `<button type="submit" class="dk-btn key">${tt('保存', 'Save')}</button>` : run ? `<button type="submit" class="dk-btn key" data-ap-start="1">${tt('添加并启动', 'Add and start')}</button><button type="submit" class="dk-btn">${tt('只添加', 'Add only')}</button>` : `<button type="submit" class="dk-btn key">${tt('添加', 'Add')}</button>`}
      <button type="button" class="dk-btn" data-ap-cancel>${tt('取消', 'Cancel')}</button>
      ${f.id ? `<span class="sp"></span><button type="button" class="dk-btn danger" data-ap-drop="${esc(f.id)}">${AP.drop === f.id ? tt('再点一次：移除，程序会停下', 'Once more: removed, and its program stopped') : tt('移除这个应用', 'Remove this app')}</button>` : ''}</div>
    <p class="ap-err" id="apErr" role="alert" hidden></p></form>`;
}
// (drawn when it is opened or its shape changes, never while the person types in it)
function apDrawForm(el) {
  if (!el) return;
  const f = AP.form, k = f ? JSON.stringify([f.id, f.mode, f.more, AP.drop === f.id, LANG]) : '';
  if (AP.formSig === k && (!f || el.firstElementChild)) return;
  AP.formSig = k;
  el.innerHTML = f ? apFormHtml() : '';
  el.hidden = !f;
}
async function apFormSend(start) {
  const f = AP.form, run = f.mode === 'run', err = $('#apErr');
  // (a change is of the app as the form showed it: one moved meanwhile by the session that added it is refused)
  const body = { do: f.id ? 'set' : 'add', id: f.id, name: f.name, tell: f.tell, ...(f.id ? { seen: f.seen } : {}) };
  if (run) Object.assign(body, { folder: f.folder, run: f.run, port: f.port.trim() || (f.id ? '' : 'auto'), build: f.build, test: f.test, path: f.path || '/', url: '' });
  else Object.assign(body, { url: f.url, run: '' });
  if (run && body.port === '') delete body.port;
  if (start && !f.id) body.start = true;
  let j = null;
  try { j = await api('apps', body); } catch {}
  if (!j || !j.ok) { if (err) { err.textContent = (j && j.msg) || tt('没连上 sturnus 服务', 'The sturnus service did not answer'); err.hidden = false; } return; }
  if (j.why) toast(j.why, false);
  const added = !f.id;
  AP.form = null; AP.formSig = '';
  await apLoad(true);
  if (j.id) apLoadOne(j.id, true);
  if (added && j.id) location.hash = apHref(j.id); else render();
}

// ---------- the list ----------
function apRow(a) {
  const words = apStWords(a);
  return `<div class="ap-row st-${esc(apSt(a)[2])}${a.unseen > 0 ? ' alert' : ''}">
    <a class="ap-n" href="${apHref(a.id)}">${apDot(a)}<b>${esc(a.name)}</b><span class="st">${esc(words)}</span>${a.unseen > 0 ? `<span class="un">${tt(`${a.unseen} 条告警`, `${a.unseen} alerts`)}</span>` : ''}</a>
    <div class="ap-s">${apSays(a) || (a.why ? `<span class="ap-why" title="${esc(a.why)}">${esc(a.why)}</span>` : '')}</div>
    <div class="ap-a">${a.url ? `<a href="${apHref(a.id)}" title="${esc(a.url)}">${esc(a.url.replace(/^https?:\/\//, '').replace(/\/$/, ''))}</a>` : `<span class="none">${tt('没有页面', 'no page')}</span>`}${a.tools > 0 ? `<span class="tl" title="${tt('它给智能体用的工具', 'The tools it offers to agents')}">${tt(`${a.tools} 个工具`, a.tools === 1 ? '1 tool' : `${a.tools} tools`)}</span>` : ''}</div>
    <div class="ap-c">${apCode(a)}</div>
    <div class="ap-x">${apActs(a, false)}${dkWide() ? `<button type="button" class="dk-ib" data-ap-desk="${esc(a.id)}" title="${tt('放到桌面上', 'Put it on the desk')}" aria-label="${tt('放到桌面上', 'Put it on the desk')}">${AP_I.desk}</button>` : ''}<a class="dk-btn${apAlive(a) || a.kind !== 'run' ? ' key' : ''}" href="${apHref(a.id)}">${tt('打开', 'Open')}</a></div></div>`;
}
// (a command as it is shown in a row: its program by its name, without the folders that lead to it, so that what it
// was started with is in sight; the whole of it is the row's title)
const apCmd = cmd => String(cmd || '').replace(/^\S*\//, '');
// (the programs that listen and show no page: a tool's, a debugger's or an agent's own port. Named when asked for,
// and not offered as apps)
function apOthersHtml() {
  const more = AP.others || [], n = more.length;
  if (!n) return '';
  return `<button type="button" class="ap-pull sub" data-ap-others aria-expanded="${AP.othersOpen}">${I.chev || ''}<span>${tt(`另有 ${n} 个程序在监听端口，但没有网页，不能收为应用`, `${n} more ${n === 1 ? 'program listens' : 'programs listen'} on a port and ${n === 1 ? 'shows' : 'show'} no page: not to be made ${n === 1 ? 'an app' : 'apps'}`)}</span></button>
    ${AP.othersOpen ? `<div class="ap-fl quiet">${more.map(x => `<div class="ap-frow"><code title="${esc(x.cmd)}">${esc(apCmd(x.cmd))}</code><span class="f" title="${esc(x.folder)}"><bdi>${esc(apHome(x.folder))}</bdi></span><span class="p">${x.ports.map(p => ':' + esc(p)).join(' ')}</span></div>`).join('')}</div>
      <p class="ap-q">${tt('这些是工具、调试器或 agent 自己用的端口。哪个其实有页面（比如只走 https），点「添加应用」自己填它的地址。', 'These are ports of tools, debuggers and agents for their own use. If one of them does have a page (one that speaks only https, say), add it by its address with “Add an app”.')}</p>` : ''}`;
}
function apFoundHtml() {
  const list = AP.found;
  return `<section class="ap-found"><button type="button" class="ap-pull" data-ap-found aria-expanded="${AP.foundOpen}">${I.chev || ''}<b>${tt('这台机器上在跑、还没收进来的', 'Running on this machine and not an app yet')}</b>${list && AP.foundOpen ? `<i>${list.length}</i>` : ''}</button>
    ${AP.foundOpen ? (list == null ? `<div class="dk-wait">${tt('在看这台机器上谁在监听端口……', 'Seeing what listens on this machine…')}</div>`
      : list.length ? `<div class="ap-fl">${list.map((x, i) => `<div class="ap-frow"><code title="${esc(x.cmd)}">${esc(apCmd(x.cmd))}</code><span class="f" title="${esc(x.folder)}"><bdi>${esc(apHome(x.folder))}</bdi></span><a href="${esc(x.url)}" target="_blank" rel="noopener noreferrer">:${esc(x.port)}</a><button type="button" class="dk-btn" data-ap-take="${i}">${tt('收为应用', 'Make it an app')}</button></div>`).join('')}</div>
        <p class="ap-q">${tt('收进来有两种：只记下它的地址（它还是在外面启动的）；或者把目录和命令交给 Sturnus，以后由 Sturnus 启动——先把外面那个停掉。', 'Two ways to take one in: keep only its address (it is still started outside); or hand its folder and command to Sturnus, which starts it from then on: stop the one outside first.')}</p>`
        : `<div class="dk-none">${tt('没有：在你的目录下运行、又有网页的程序，都已经是应用了。', 'None: every program that runs from a folder of yours and shows a page is an app already.')}</div>`) : ''}
    ${AP.foundOpen && list != null ? apOthersHtml() : ''}</section>`;
}
function apBuildList() {
  AP.sig = '';
  if (AP.form && AP.form.id) AP.form = null;
  AP.formSig = '';
  $('#view').innerHTML = dkFrame(`<div class="ap-page"><div class="dk-panel ap-root" id="ap"><div class="dk-wait">${tt('读取中……', 'Loading…')}</div></div></div>`);
  apLoad(true);
}
function apDrawList() {
  dkLoad();
  const el = $('#ap'), j = AP.j;
  if (!el) return;
  apLoad();
  if (!j) return;
  if (AP.foundOpen) apLoadFound();
  if (AP.drop && Date.now() - AP.dropAt > 5000) AP.drop = '';
  const sig = JSON.stringify([j.apps, AP.found, AP.others, AP.foundOpen, AP.othersOpen, !!AP.form, LANG, phone(), dkWide(), Math.floor(Date.now() / 60000)]);
  if ((sig !== AP.sig && !underPress()) || !el.querySelector('.ap-head')) {
    AP.sig = sig;
    const up = j.apps.filter(a => a.state === 'up').length, bad = j.apps.filter(a => apSt(a)[2] === 'bad').length;
    if (!el.querySelector('.ap-head')) el.innerHTML = '<header class="ap-head"></header><div id="apFormAt" hidden></div><div id="apList"></div><div id="apFound"></div><p class="ap-q" id="apHow"></p>';
    el.querySelector('.ap-head').innerHTML = `<h1>${tt('应用', 'Apps')}</h1><p class="say">${j.apps.length ? tt(`${j.apps.length} 个，${up} 个在运行${bad ? `，${bad} 个有问题` : ''}`, `${j.apps.length}, ${up} running${bad ? `, ${bad} in trouble` : ''}`) : ''}</p><span class="sp"></span>
      <button type="button" class="dk-btn${j.apps.length ? '' : ' key'}" data-ap-add${AP.form && !AP.form.id ? ' disabled' : ''}>${AP_I.plus}<span>${tt('添加应用', 'Add an app')}</span></button>`;
    $('#apList').innerHTML = j.apps.length ? `<div class="ap-list"><div class="ap-cols" aria-hidden="true"><span>${tt('应用', 'App')}</span><span>${tt('它说', 'It says')}</span><span>${tt('地址', 'Address')}</span><span>${tt('代码', 'Code')}</span><span></span></div>${j.apps.map(apRow).join('')}</div>`
      : `<div class="ap-empty"><b>${tt('还没有应用', 'No apps yet')}</b><p>${tt('应用是这台机器上你想一直开着的小程序：一个监控页、一个内部工具的控制台、让 AI 写的一个小网页。交给 Sturnus 之后，它负责启动、看着、挂了重启；你在这里打开它、看日志，改了代码点一下「部署」。', 'An app is a small program of this machine you want kept running: a monitor, the console of an internal tool, a small page an AI wrote. Handed to Sturnus, it is started, watched and started again when it ends; you open it here, read its log, and press Deploy when the code has changed.')}</p></div>`;
    $('#apFound').innerHTML = apFoundHtml();
    $('#apHow').innerHTML = tt('会话也能做这些事：在程序的目录里说 <code>amail app add --name 名字 --run "命令"</code>，改完代码 <code>amail app deploy 名字</code>；程序自己用 <code>amail app tell --level warn "一句话"</code> 报告状态，说 alert 时会叫醒你指定的会话。', 'Sessions can do the same: in the program’s folder <code>amail app add --name NAME --run "COMMAND"</code>, after a change <code>amail app deploy NAME</code>; a program says how it is with <code>amail app tell --level warn "words"</code>, and an alert wakes the session you named.');
  }
  apDrawForm($('#apFormAt'));
}

// ---------- one app ----------
function apBuildOne() {
  AP.sig = ''; AP.mounted = {}; AP.form = null; AP.formSig = ''; AP.fresh = true;
  AP.tool = ''; AP.targs = {}; AP.sure = ''; AP.terr = null; AP.keyNew = ''; AP.path = null; AP.callsAll = false;
  // (each app's page begins at the tab the person last chose; what one app's page was moved to is not kept)
  AP.tab = store.get('deck.apps.tab', 'log');
  if (AP.tab === 'set') AP.tab = 'log';
  $('#view').innerHTML = dkFrame(`<div class="ap-page"><div class="dk-panel ap-root one" id="ap"><div class="dk-wait">${tt('读取中……', 'Loading…')}</div></div></div>`);
  apLoadOne(route.id, true); apLoad();
}
// (what stands where the app's page would: why there is none to show now, and what can be done about it)
// (`bare`: in a card on the desk, whose own head already says the name and how it stands)
function apWaitHtml(a, bare) {
  const st = apSt(a);
  const say = a.kind === 'run' && !a.port && apAlive(a) ? tt('这个程序没有页面，它在后台运行。它说的话和打印的内容在日志里。', 'This program has no page: it runs in the background. What it says and prints is in its log.')
    : a.busy ? tt('部署进行中，完成后这里显示它的页面。', 'A deploy is under way: its page is shown here when it is through.')
      : a.state === 'starting' ? tt('已经启动，在等它的端口应答……', 'Started; waiting for its port to answer…')
        : a.state === 'failing' ? tt('它连着几次一启动就结束，Sturnus 不再自己重启它。日志里有原因，改好后点「部署」或「启动」。', 'It ended soon after each of several starts, and Sturnus no longer starts it by itself. Its log says why; when it is mended, press Deploy or Start.')
          : a.state === 'down' ? (a.kind === 'run' ? tt('它结束了，马上会再启动。', 'It ended and is about to be started again.') : tt('这个地址现在连不上。连上了这里自己会显示。', 'Nothing answers at this address now. It is shown here once something does.'))
            : a.state === 'closed' ? tt(`它不在这台电脑上（${apHost(a)}），是一条会话加的。你打开之前，Sturnus 不去看它，也不向它发任何请求。`, `It is not on this machine (${apHost(a)}), and a session added it. Until you open it, Sturnus neither looks at it nor sends it anything.`)
            : tt('它现在没在运行。', 'It is not running now.');
  return `<div class="ap-wait st-${st[2]}">${bare ? '' : `${apDot(a)}<b>${esc(apStWords(a))}</b>`}<p>${esc(say)}</p>${a.why ? `<p class="why">${esc(a.why)}</p>` : ''}${a.kind === 'run' && !apAlive(a) && !a.busy ? `<div class="r">${apActs(a, true)}</div>` : ''}${a.state === 'closed' ? `<div class="r"><button type="button" class="dk-btn key" data-ap-away="1" data-ap-at="${esc(a.id)}" data-seen="${esc(a.seen || '')}">${tt('打开', 'Open it')}</button></div>` : ''}</div>`;
}
function apDrawLog(id) {
  const box = $('#apLog');
  if (!box || route.name !== 'app' || route.id !== id || !['log', 'deploy'].includes(AP.tab)) return;
  const c = AP.logs[id + ':' + AP.tab];
  if (!c || c.text == null) return;
  const k = AP.tab + ':' + c.size + ':' + c.text.length;
  if (box._sig === k) return;
  // (read at its end, it stays at its end as more comes; scrolled back to read, it stays where it was put)
  const stuck = box._sig == null || box._tab !== AP.tab || box.scrollHeight - box.scrollTop - box.clientHeight < 24;
  box._sig = k; box._tab = AP.tab;
  box.textContent = c.text || (AP.tab === 'deploy' ? tt('还没有部署过。', 'No deploy yet.') : tt('它还没有打印过什么。', 'It has printed nothing yet.'));
  box.classList.toggle('none', !c.text);
  if (stuck) box.scrollTop = box.scrollHeight;
}
function apSideTopHtml(a) {
  const kv = [[tt('地址', 'Address'), a.url ? `<a href="${esc(dkWebOut(a.url) || a.url)}" target="_blank" rel="noopener noreferrer">${esc(a.url)}</a>` : ''],
    [tt('目录', 'Folder'), a.kind === 'run' ? `<span title="${esc(a.folder)}">${esc(apHome(a.folder))}</span>` : ''],
    [tt('运行的提交', 'Commit it runs'), apAlive(a) && a.rev ? `<code>${esc(a.rev)}</code>${a.rev_now && a.rev_now !== a.rev ? ` <em>${tt(`目录里已经是 ${a.rev_now}`, `the folder is at ${a.rev_now}`)}</em>` : ''}` : ''],
    [tt('启动于', 'Started'), apAlive(a) && a.started ? `${esc(apWhen(a.started))} · pid ${esc(a.pid)}` : ''],
    [tt('添加者', 'Added by'), a.by ? esc(a.by) : ''], [tt('告警发给', 'Alerts go to'), a.tell ? esc(a.tell) : '']].filter(r => r[1]);
  return `${a.say ? `<section class="ap-card word lv-${esc(a.level || 'info')}"><h2>${tt('它说', 'It says')}<time>${esc(apWhen(a.said_at))}</time></h2><p>${esc(a.say)}</p></section>` : ''}
    ${apTrack(a) ? `<section class="ap-card">${apTrack(a)}</section>` : ''}
    ${kv.length ? `<section class="ap-card"><dl class="ap-kv">${kv.map(([k, v]) => `<dt>${k}</dt><dd>${v}</dd>`).join('')}</dl></section>` : ''}`;
}
function apTabsOf(a, tools) {
  return [['log', tt('日志', 'Log')], ...(a.kind === 'run' ? [['deploy', tt('部署记录', 'Deploys')]] : []), ['events', tt('事件', 'Events') + (a.unseen > 0 ? ` <i>${a.unseen}</i>` : '')], ['tools', tt('工具', 'Tools') + (tools > 0 ? ` <em>${tools}</em>` : '')], ['set', tt('设置', 'Settings')]];
}

// ---------- the tools an app offers to agents, and what the person decides of them ----------
// (a tool's kind, in the person's words: [Chinese, English, the mark's kind])
const AP_KIND = { reads: ['读', 'reads', 'r'], changes: ['改', 'changes', 'c'], 'cannot be undone': ['不可恢复', 'cannot be undone', 'u'] };
const apKind = k => { const w = AP_KIND[k] || AP_KIND['cannot be undone']; return `<span class="ap-kind k-${w[2]}">${tt(w[0], w[1])}</span>`; };
const AP_TYPE = { string: ['文字', 'text'], integer: ['整数', 'whole number'], number: ['数字', 'number'], boolean: ['是或否', 'true or false'], array: ['列表', 'list'], object: ['对象', 'object'] };
const apHost = a => String(a.url || '').replace(/^https?:\/\//, '').replace(/[/?#].*$/, '');
// (what a tool takes, from what it declared: each argument with its type and its sentence, those it needs marked)
function apArgsOf(schema) {
  const p = schema && typeof schema === 'object' && schema.properties && typeof schema.properties === 'object' ? schema.properties : {};
  const need = Array.isArray(schema && schema.required) ? schema.required : [];
  return Object.keys(p).map(k => { const d = p[k] && typeof p[k] === 'object' ? p[k] : {}, t = typeof d.type === 'string' && Object.hasOwn(AP_TYPE, d.type) ? AP_TYPE[d.type] : null; return { name: k, type: t ? tt(...t) : '', need: need.includes(k), about: typeof d.description === 'string' ? d.description : '' }; });
}
// (the arguments the person begins from: those the tool needs, empty)
function apArgsBlank(schema) {
  const p = (schema && typeof schema === 'object' && schema.properties) || {}, o = {};
  for (const k of (Array.isArray(schema && schema.required) ? schema.required : [])) { const t = p[k] && p[k].type; o[k] = t === 'integer' || t === 'number' ? 0 : t === 'boolean' ? false : t === 'array' ? [] : t === 'object' ? {} : ''; }
  return JSON.stringify(o);
}
const apSw = (on, attrs, label, hint) => `<div class="ap-swrow"><button type="button" class="dk-sw${on ? ' on' : ''}" role="switch" aria-checked="${!!on}" aria-label="${esc(label)}" ${attrs}><i></i></button><div><b>${esc(label)}</b><small>${esc(hint)}</small></div></div>`;
// (what came of the person's own call of a tool)
function apMineHtml(m) {
  if (!m.done) return `<div class="ap-res go"><i class="dk-ping" aria-hidden="true"></i><span>${tt('运行中……', 'Running…')}</span></div>`;
  const head = m.code === 0 ? tt('它的回答', 'Its answer') : m.code === 1 ? tt('工具说它失败了', 'The tool said it failed') : m.code === 2 ? tt('没有运行', 'It did not run') : tt('应用没有给出回答', 'The app gave no answer');
  const body = m.code >= 2 ? m.why : m.text;
  return `<div class="ap-res ${m.code === 0 ? 'ok' : 'bad'}"><h4>${head}</h4><pre tabindex="0">${esc(body || tt('（什么也没说）', '(it said nothing)'))}</pre>${m.cut ? `<small>${tt(`还有 ${m.cut} 字节没有显示`, `${m.cut} more bytes are not shown`)}</small>` : ''}</div>`;
}
function apToolHtml(a, t, mine) {
  const open = AP.tool === t.name, undo = t.held === 'cannot be undone';
  const head = `<button type="button" class="ap-th" data-ap-tool="${esc(t.name)}" aria-expanded="${open}"><code>${esc(t.name)}</code>${apKind(t.held)}${undo && t.open ? `<span class="ap-kind k-o">${tt('会话可用', 'open to sessions')}</span>` : ''}<span class="s">${esc(t.sentence || tt('（它没有说自己做什么）', '(it does not say what it does)'))}</span></button>`;
  if (!open) return `<li class="ap-tool">${head}</li>`;
  const args = apArgsOf(t.args), sure = AP.sure === t.name, m = mine && mine.tool === t.name ? mine : null, going = !!(mine && !mine.done);
  const typed = AP.targs[t.name] != null ? AP.targs[t.name] : apArgsBlank(t.args);
  return `<li class="ap-tool open">${head}<div class="ap-tb">
    ${args.length ? `<ul class="ap-args">${args.map(x => `<li><code>${esc(x.name)}</code>${x.type ? ` ${esc(x.type)}` : ''}${x.need ? ` <em>${tt('必填', 'needed')}</em>` : ''}${x.about ? `<span>${esc(x.about)}</span>` : ''}</li>`).join('')}</ul>` : ''}
    ${t.said !== t.held ? `<div class="ap-note"><p>${tt(`它现在说自己是「${(AP_KIND[t.said] || [])[0] || t.said}」，以前说过「${(AP_KIND[t.held] || [])[0] || t.held}」。仍然按「${(AP_KIND[t.held] || [])[0] || t.held}」对待。`, `It now says it ${esc(t.said)}; it said before that it ${esc(t.held)}, and is still held to that.`)}</p><button type="button" class="dk-btn" data-ap-kind="${esc(t.name)}" data-seen="${esc(a.seen || '')}">${tt('按现在的说法', 'Take what it says now')}</button></div>` : ''}
    ${undo ? apSw(t.open, `data-ap-open="${esc(t.name)}" data-on="${t.open ? 0 : 1}" data-seen="${esc(a.seen || '')}"`, tt('允许会话用这个工具', 'Sessions may use this tool'), tt('它做的事不可恢复。不打开的话，只有你能在这里用它。', 'What it does cannot be undone. While this is off, only you use it, here.')) : ''}
    ${args.length ? `<label class="ap-f"><span>${tt('参数（JSON）', 'Arguments (JSON)')}</span><textarea class="ap-ta" data-ap-targs="${esc(t.name)}" rows="2" spellcheck="false" autocomplete="off">${esc(typed)}</textarea></label>` : ''}
    <div class="ap-tr"><button type="button" class="dk-btn${sure ? ' danger' : ' key'}" data-ap-run="${esc(t.name)}" data-seen="${esc(a.seen || '')}"${going ? ' disabled' : ''}>${sure ? tt('再点一次：运行，不可恢复', 'Once more: run it; it cannot be undone') : tt('运行', 'Run')}</button>${AP.terr && AP.terr[0] === t.name ? `<small role="alert">${esc(AP.terr[1])}</small>` : ''}</div>
    ${m ? apMineHtml(m) : ''}</div></li>`;
}
function apToolsTopHtml(a, v) {
  const host = esc(apHost(a));
  const away = !a.away ? '' : a.away_open
    ? `<div class="ap-note"><p>${tt(`已经打开：Sturnus 会带着它的钥匙向 ${host} 发请求。`, `Opened: Sturnus sends its requests, with the app's key, to ${host}.`)}</p><button type="button" class="dk-btn" data-ap-away="0" data-seen="${esc(a.seen || '')}">${tt('关上', 'Close it')}</button></div>`
    : `<div class="ap-note you"><p>${tt(`这个应用不在这台电脑上（${host}）。你打开之前，Sturnus 不向它发任何请求。`, `This app is not on this machine (${host}). Sturnus sends it nothing until you open it.`)}</p><button type="button" class="dk-btn key" data-ap-away="1" data-seen="${esc(a.seen || '')}">${tt('打开', 'Open it')}</button></div>`;
  const nokey = a.key || !(a.agent || (v.tools || []).length) ? '' : `<div class="ap-note"><p>${a.kind === 'run' ? tt('它还没有钥匙：下次启动时 Sturnus 会给它一把。', 'It has no key yet: Sturnus gives it one at its next start.')
    : `${tt('它还没有钥匙，所以谁也用不了它的工具。让加它的会话运行这条命令，把钥匙写进一个文件给它读：', 'It has no key, so nobody can use its tools. Have the session that added it run this, which writes a key to a file for the app to read:')}<code>amail app key "${esc(a.name)}" --write ${tt('路径', 'PATH')}</code>`}</p></div>`;
  const why = a.tools_why && a.key && !(a.away && !a.away_open) ? `<div class="ap-note"><p>${tt('上次没有读到它的工具：', 'Its tools could not be read: ')}${esc(a.tools_why)}</p></div>` : '';
  return away + nokey + why;
}
function apToolsFootHtml(a) {
  const edit = AP.path != null;
  const key = a.key ? `${tt('有', 'it has one')}${a.kind === 'run' ? ` <button type="button" class="ap-lk" data-ap-keynew="${esc(a.id)}">${AP.keyNew === a.id ? tt('再点一次：换钥匙，程序会重启', 'Once more: a new key, and the program is started anew') : tt('换一把', 'A new one')}</button>` : ''}` : tt('没有', 'none');
  const path = edit ? `<input class="ap-in" id="apPathIn" value="${esc(AP.path)}" placeholder="/mcp" autocomplete="off" spellcheck="false" aria-label="${tt('工具的路径', 'The path of its tools')}"><button type="button" class="dk-btn key" data-ap-pathsave>${tt('保存', 'Save')}</button><button type="button" class="dk-btn" data-ap-pathedit="0">${tt('取消', 'Cancel')}</button><small>${tt('留空：它没有工具，Sturnus 不再去问。', 'Empty: it has no tools, and Sturnus no longer asks.')}</small>`
    : `${a.agent ? `<code>${esc(a.agent)}</code>` : tt('没有', 'none')} <button type="button" class="ap-lk" data-ap-pathedit="1">${tt('改', 'Change')}</button>`;
  return `<dl class="ap-kv ap-tkv"><dt>${tt('钥匙', 'Key')}</dt><dd>${key}</dd><dt>${tt('工具的路径', 'Path of its tools')}</dt><dd>${path}</dd>${a.tools_busy ? `<dt>${tt('工具', 'Tools')}</dt><dd>${tt('正在读取…', 'Reading them…')}</dd>` : a.tools_at > 0 ? `<dt>${tt('上次读取', 'Last read')}</dt><dd>${esc(apWhen(a.tools_at))}</dd>` : ''}</dl>`;
}
function apCallsHtml(calls) {
  if (!calls.length) return `<div class="dk-none">${tt('还没有人用过它的工具。', 'Nobody has used its tools yet.')}</div>`;
  const shown = AP.callsAll ? calls : calls.slice(0, 8);
  return `<ol class="ap-calls">${shown.map(k => `<li class="${k.ran ? (k.failed ? 'bad' : 'ok') : 'no'}"><span class="w"><b>${k.by ? esc(k.by) : tt('你', 'You')}</b><code>${esc(k.tool)}</code>${apKind(k.kind)}</span><time>${esc(apWhen(k.at))}</time>
    <span class="r">${k.ran ? (k.failed ? tt('运行了，工具说它失败了', 'ran; the tool said it failed') : tt(`运行了，${k.ms} 毫秒`, `ran, ${k.ms} ms`)) : esc(k.why)}</span>${k.args && k.args !== '{}' ? `<code class="a">${esc(k.args)}</code>` : ''}</li>`).join('')}</ol>
    ${calls.length > shown.length ? `<button type="button" class="ap-lk" data-ap-callsall>${tt(`再看 ${calls.length - shown.length} 条`, `${calls.length - shown.length} more`)}</button>` : ''}`;
}
function apDrawTools(a, v) {
  const box = $('#apTools');
  if (!box) return;
  const tools = (v.tools || []).filter(t => t.listed), calls = v.calls || [], mine = v.mine || null, minute = Math.floor(Date.now() / 60000);
  if (AP.sure && Date.now() - AP.sureAt > 6000) AP.sure = '';
  if (AP.keyNew && Date.now() - AP.keyNewAt > 6000) AP.keyNew = '';
  if (!box.firstElementChild) {
    box.innerHTML = '<div id="apToolsTop"></div><div id="apToolsSw"></div><div id="apToolsList"></div><div id="apToolsFoot"></div><h3 id="apCallsH"></h3><div id="apCalls"></div>';
    for (const k of ['ap-ttop', 'ap-tsw', 'ap-tlist', 'ap-tfoot', 'ap-tcalls']) delete sig[k];
  }
  draw('ap-ttop', [a.away, a.away_open, a.key, a.tools_why, a.kind, a.name, a.url, a.agent, a.seen, tools.length, LANG], () => { $('#apToolsTop').innerHTML = apToolsTopHtml(a, v); });
  draw('ap-tsw', [a.only_read, tools.some(t => t.held !== 'reads'), a.seen, LANG], () => {
    $('#apToolsSw').innerHTML = tools.some(t => t.held !== 'reads') ? apSw(a.only_read, `data-ap-only="${a.only_read ? 0 : 1}" data-seen="${esc(a.seen || '')}"`, tt('会话只读', 'Sessions only read'), tt('打开后，会话只能用标着「读」的工具。你在这里不受影响。', 'While this is on, sessions use only the tools marked “reads”. It does not hold you, here.')) : '';
  });
  // (the list is drawn anew when something of it changes, not while the person types: what they typed, and where
  // they were in it, is put back)
  draw('ap-tlist', [tools, AP.tool, AP.sure, AP.terr, mine, a.agent, a.seen, LANG], () => {
    const el = $('#apToolsList'), at = document.activeElement, was = at && at.dataset && at.dataset.apTargs ? [at.dataset.apTargs, at.selectionStart, at.selectionEnd] : null;
    el.innerHTML = tools.length ? `<ul class="ap-tl">${tools.map(t => apToolHtml(a, t, mine)).join('')}</ul>`
      : `<div class="ap-tnone"><b>${a.agent ? tt('还没有读到工具', 'No tools read yet') : tt('这个应用没有给智能体用的工具', 'This app offers no tools to agents')}</b><p>${tt('工具让会话能查它的数据、让它做事，不用打开页面。想加的话，让一条会话运行 amail app guide，照着给它加上。', 'Tools let a session read its data and have it do things, without its page. To add some, have a session run amail app guide and follow it.')}</p></div>`;
    if (was) { const ta = [...el.querySelectorAll('[data-ap-targs]')].find(x => x.dataset.apTargs === was[0]); if (ta) { ta.focus(); try { ta.setSelectionRange(was[1], was[2]); } catch {} } }
  });
  draw('ap-tfoot', [a.key, a.agent, a.kind, AP.path != null, AP.keyNew, LANG, AP.path != null ? 0 : [a.tools_at, a.tools_busy, minute]], () => { $('#apToolsFoot').innerHTML = apToolsFootHtml(a); });
  draw('ap-tcalls', [calls, AP.callsAll, LANG, minute], () => { $('#apCallsH').textContent = tt('调用记录', 'Calls'); $('#apCalls').innerHTML = apCallsHtml(calls); });
  // (a call of the person's under way: how it went is asked for soon, not at the page's usual pace)
  if (mine && !mine.done && !AP.mineAsk) AP.mineAsk = setTimeout(() => { AP.mineAsk = 0; apLoadOne(a.id, true); }, 500);
  // (so are its tools while a list of them is on its way: quickly at first, then at an easy pace for an app that
  // does not answer)
  if (!a.tools_busy) AP.listSince = 0;
  else if (!AP.listAsk) {
    AP.listSince = AP.listSince || Date.now();
    AP.listAsk = setTimeout(() => { AP.listAsk = 0; if (route.name === 'app' && route.id === a.id && AP.tab === 'tools') apLoadOne(a.id, true); }, Date.now() - AP.listSince < 10000 ? 700 : 3000);
  }
}
function apEventsHtml(events) {
  return events.length ? `<ol class="ap-ev">${events.map(e => `<li class="lv-${esc(e.level)}"><i aria-hidden="true"></i><span>${esc(e.text)}</span><time>${esc(apWhen(e.at))}${e.by ? ' · ' + esc(e.by) : ''}</time></li>`).join('')}</ol>` : `<div class="dk-none">${tt('还没有事件。', 'No events yet.')}</div>`;
}
function apDrawOne() {
  dkLoad();
  const el = $('#ap'), id = route.id, c = AP.one[id] || {};
  if (!el) return;
  apLoadOne(id); apLoad();
  if (c.none) { if (AP.sig !== 'none') { AP.sig = 'none'; el.innerHTML = `<div class="ap-empty"><b>${tt('没有这个应用了', 'This app is gone')}</b><p><a class="dk-btn" href="#/apps">${tt('回到应用', 'Back to apps')}</a></p></div>`; } return; }
  if (!c.v) return;
  const a = c.v.app, events = c.v.events || [];
  // (opened on the deploys of an app that has had none: an empty box, where what it printed says why it stands so)
  if (AP.fresh) { AP.fresh = false; if (AP.tab === 'deploy' && !a.dep && !a.busy) AP.tab = 'log'; }
  if (AP.drop && Date.now() - AP.dropAt > 5000) AP.drop = '';
  if (AP.tab === 'set' && (!AP.form || AP.form.id !== id)) apFormOpen(a);
  if (AP.tab !== 'set' && AP.form) { AP.form = null; AP.formSig = ''; }
  // (its alerts are looked at by its page being open on them)
  if (a.unseen > 0 && AP.tab === 'events' && !document.hidden && AP.seen[id] !== a.unseen) { AP.seen[id] = a.unseen; api('apps', { do: 'seen', id }).then(() => { apLoadOne(id, true); apLoad(true); }).catch(() => {}); }
  const shown = !!a.url && a.state === 'up' && !a.busy;
  if (!el.querySelector('.ap-top')) {
    el.innerHTML = '<header class="ap-top"></header><div class="ap-main"><div class="ap-view" id="apView"></div><aside class="ap-side"><div class="ap-sidetop" id="apSideTop"></div><section class="ap-card grow"><div class="ap-tabs" id="apTabs" role="tablist"></div><div class="ap-tabbody" id="apTabBody"></div></section></aside></div>';
    for (const k of ['ap-top', 'ap-sidetop', 'ap-tabs', 'ap-tabbody']) delete sig[k];
  }
  draw('ap-top', [a.name, a.state, a.busy, a.say, a.level, a.kind, a.test, !!a.url, a.unseen, LANG, dkWide(), Math.floor(Date.now() / 60000)], () => {
    el.querySelector('.ap-top').innerHTML = `<a class="dk-ib" href="#/apps" title="${tt('回到应用', 'Back to apps')}" aria-label="${tt('回到应用', 'Back to apps')}">${AP_I.back}</a>${apDot(a)}<h1>${esc(a.name)}</h1><span class="st st-${apSt(a)[2]}">${esc(apStWords(a))}</span>
      <span class="sp"></span><div class="ap-x">${apActs(a, true)}${a.kind === 'run' && apAlive(a) ? `<button type="button" class="dk-btn" data-ap-do="restart" data-ap-id="${esc(a.id)}"${a.busy ? ' disabled' : ''}>${tt('重启', 'Restart')}</button>` : ''}
      ${dkWide() ? `<button type="button" class="dk-ib" data-ap-desk="${esc(a.id)}" title="${tt('放到桌面上', 'Put it on the desk')}" aria-label="${tt('放到桌面上', 'Put it on the desk')}">${AP_I.desk}</button>` : ''}</div>`;
  });
  // (the page it serves, in use: mounted while it answers, and anew when the program was started anew)
  const view = $('#apView'), was = AP.mounted[id];
  el.querySelector('.ap-main').classList.toggle('nopage', !a.url);
  if (shown) {
    if (view._wait) { view._wait = ''; view._sig = ''; view.innerHTML = ''; }
    dkWebMount(view, a.url);
    if (was != null && was !== a.started) { const f = view.querySelector('iframe'); if (f) f.src = f.getAttribute('src'); }
    AP.mounted[id] = a.started;
  } else {
    const k = JSON.stringify([a.state, a.busy, a.why, a.kind, a.port, a.url, a.seen, LANG]);
    if (view._wait !== k) { view._wait = k; view._sig = ''; view.innerHTML = apWaitHtml(a); }
  }
  const tabs = apTabsOf(a, (c.v.tools || []).filter(t => t.listed).length), minute = Math.floor(Date.now() / 60000);
  if (!tabs.some(t => t[0] === AP.tab)) AP.tab = 'log';
  // (its tools take the whole column: a list, each opened to be used, and the calls under it)
  el.querySelector('.ap-side').classList.toggle('deep', AP.tab === 'tools');
  draw('ap-sidetop', [a.say, a.level, a.said_at, a.busy, a.dep, a.build, a.test, a.url, a.folder, a.rev, a.rev_now, a.started, a.pid, a.state, a.by, a.tell, LANG, minute], () => { $('#apSideTop').innerHTML = apSideTopHtml(a); });
  draw('ap-tabs', [tabs, AP.tab], () => { $('#apTabs').innerHTML = tabs.map(([k, l]) => `<button type="button" role="tab" data-ap-tab="${k}" class="${k === AP.tab ? 'on' : ''}" aria-selected="${k === AP.tab}">${l}</button>`).join(''); });
  // (what is under the tabs. A log is one element while a log is shown, so that it stays where it was read; the form
  // is one element while the settings are, so that what is typed stays)
  const body = $('#apTabBody'), kind = AP.tab === 'events' ? 'events' : AP.tab === 'set' ? 'set' : AP.tab === 'tools' ? 'tools' : 'log';
  // (kept on the element itself, not as an attribute: the page's own scripts act on a click in anything marked
  // `data-kind`)
  if (body._kind !== kind) {
    body._kind = kind; delete sig['ap-ev']; AP.formSig = '';
    body.innerHTML = kind === 'log' ? '<pre class="ap-log" id="apLog" tabindex="0"></pre>' : kind === 'set' ? '<div id="apFormAt"></div>' : kind === 'tools' ? '<div class="ap-tools" id="apTools"></div>' : '<div id="apEv"></div>';
  }
  if (kind === 'tools') apDrawTools(a, c.v);
  if (kind === 'events') draw('ap-ev', [events, LANG, minute], () => { $('#apEv').innerHTML = apEventsHtml(events); });
  if (kind === 'set') apDrawForm($('#apFormAt'));
  if (AP.tab === 'log' || AP.tab === 'deploy') { apLoadLog(id, AP.tab); apDrawLog(id); }
}

// ---------- an app as a card on the desk ----------
DKC.app = function (id) {
  const a = apApp(id), shown = !!(a && a.url && a.state === 'up' && !a.busy && dkWebOk(a.url) && !dkProdBar(a.url));
  return { title: a ? a.name : tt('应用', 'An app'), dot: !a ? '' : a.busy || a.state === 'starting' ? 'go' : a.state === 'up' ? 'done' : apSt(a)[2] === 'bad' ? 'you' : 'idle', n: a ? apStWords(a) : '', href: apHref(id), wide: shown, full: shown, load: () => apLoad(),
    mount: body => {
      if (a && a.url && a.state === 'up' && !a.busy) {
        if (body._wait) { body._wait = ''; body._sig = ''; body.innerHTML = ''; }
        const key = 'card:' + id, was = AP.mounted[key];
        dkWebMount(body, a.url, `<a class="dk-ib" href="${apHref(id)}" title="${tt('日志、部署和设置', 'Log, deploys and settings')}" aria-label="${tt('日志、部署和设置', 'Log, deploys and settings')}">${DI.gear}</a>`);
        if (was != null && was !== a.started) { const f = body.querySelector('iframe'); if (f) f.src = f.getAttribute('src'); }
        AP.mounted[key] = a.started;
        return;
      }
      const k = JSON.stringify(a ? [a.state, a.busy, a.why, a.say, a.level, a.kind, a.port, a.url, a.seen, LANG] : [!!AP.j, LANG]);
      if (body._wait === k) return;
      body._wait = k; body._sig = '';
      body.innerHTML = !a ? `<div class="dk-wait">${AP.j ? tt('没有这个应用了。', 'This app is gone.') : tt('读取中……', 'Loading…')}</div>` : `<div class="ap-cardin">${apWaitHtml(a, true)}${apSays(a)}<a class="dk-btn" href="${apHref(id)}">${tt('日志和设置', 'Log and settings')}</a></div>`;
    } };
};

// ---------- what the person does ----------
document.addEventListener('click', async e => {
  const q = sel => e.target.closest && e.target.closest(sel);
  let el;
  if ((el = q('[data-ap-do]'))) {
    if (el.disabled) return;
    el.disabled = true;
    await apDo({ do: el.dataset.apDo, id: el.dataset.apId });
    return;
  }
  if ((el = q('[data-ap-add]'))) { apFormOpen(null); render(); const n = $('#apForm [name=name]'); if (n) n.focus(); return; }
  if ((el = q('[data-ap-cancel]'))) { if (route.name === 'app') { AP.tab = 'log'; store.set('deck.apps.tab', 'log'); } AP.form = null; AP.formSig = ''; AP.sig = ''; return void render(); }
  if ((el = q('[data-ap-mode]'))) { if (AP.form) { AP.form.mode = el.dataset.apMode; render(); } return; }
  if ((el = q('[data-ap-more]'))) { if (AP.form) { AP.form.more = !AP.form.more; render(); } return; }
  if ((el = q('[data-ap-tab]'))) { AP.tab = el.dataset.apTab; store.set('deck.apps.tab', AP.tab === 'set' ? 'log' : AP.tab); AP.sig = ''; return void render(); }
  if ((el = q('[data-ap-found]'))) { AP.foundOpen = !AP.foundOpen; if (AP.foundOpen) apLoadFound(true); return void render(); }
  if ((el = q('[data-ap-others]'))) { AP.othersOpen = !AP.othersOpen; return void render(); }
  if ((el = q('[data-ap-take]'))) {
    const x = (AP.found || [])[+el.dataset.apTake];
    if (!x) return;
    apFormOpen(null, { mode: 'url', name: x.folder.split('/').filter(Boolean).pop() || '', url: x.url, folder: apHome(x.folder), run: x.cmd, port: String(x.port) });
    render();
    const f = $('#apForm'); if (f) { f.scrollIntoView({ block: 'nearest' }); const n = f.querySelector('[name=name]'); if (n) n.focus(); }
    return;
  }
  if ((el = q('[data-ap-desk]'))) { dkPush('app:' + el.dataset.apDesk, '', el.getBoundingClientRect()); location.hash = '#/desk'; return; }
  // ---------- its tools ----------
  const id = route.name === 'app' ? route.id : '';
  if (id && (el = q('[data-ap-tool]'))) { AP.tool = AP.tool === el.dataset.apTool ? '' : el.dataset.apTool; AP.sure = ''; AP.terr = null; return void render(); }
  if (id && (el = q('[data-ap-only]'))) { el.disabled = true; await apDo({ do: 'only_read', id, on: el.dataset.apOnly === '1', seen: el.dataset.seen ?? apSeen(id) }); return; }
  if (id && (el = q('[data-ap-open]'))) { el.disabled = true; await apDo({ do: 'tool_open', id, tool: el.dataset.apOpen, on: el.dataset.on === '1', seen: el.dataset.seen ?? apSeen(id) }); return; }
  // (also from a card on the desk, where the button names its app)
  if ((el = q('[data-ap-away]')) && (id || el.dataset.apAt)) { const aid = el.dataset.apAt || id; el.disabled = true; await apDo({ do: 'away_open', id: aid, on: el.dataset.apAway === '1', seen: el.dataset.seen ?? apSeen(aid) }); return; }
  if (id && (el = q('[data-ap-kind]'))) { el.disabled = true; await apDo({ do: 'kind_taken', id, tool: el.dataset.apKind, seen: el.dataset.seen ?? apSeen(id) }); return; }
  if (id && (el = q('[data-ap-callsall]'))) { AP.callsAll = true; return void render(); }
  if (id && (el = q('[data-ap-pathedit]'))) { const a = apApp(id); AP.path = el.dataset.apPathedit === '1' ? (a && a.agent) || '' : null; render(); const i = $('#apPathIn'); if (i) i.focus(); return; }
  if (id && (el = q('[data-ap-pathsave]'))) { const i = $('#apPathIn'), j = await apDo({ do: 'agent', id, path: i ? i.value.trim() : '' }); if (j && j.ok) { AP.path = null; render(); } return; }
  if ((el = q('[data-ap-keynew]'))) {
    const k = el.dataset.apKeynew;
    if (AP.keyNew !== k) { AP.keyNew = k; AP.keyNewAt = Date.now(); return void render(); }
    AP.keyNew = '';
    await apDo({ do: 'key_new', id: k });
    return;
  }
  if (id && (el = q('[data-ap-run]'))) {
    if (el.disabled) return;
    const name = el.dataset.apRun, v = (AP.one[id] || {}).v || {}, t = (v.tools || []).find(x => x.name === name);
    if (!t) return;
    const ta = [...document.querySelectorAll('[data-ap-targs]')].find(x => x.dataset.apTargs === name);
    let args = {};
    if (ta) {
      try { args = JSON.parse(ta.value.trim() || '{}'); } catch { args = null; }
      if (!args || typeof args !== 'object' || Array.isArray(args)) { AP.terr = [name, tt('参数要是一个 JSON 对象，例如 {"only": "nas"}', 'The arguments are one JSON object, such as {"only": "nas"}')]; return void render(); }
    }
    AP.terr = null;
    // (what cannot be undone asks once more)
    const undo = t.held === 'cannot be undone';
    if (undo && AP.sure !== name) { AP.sure = name; AP.sureAt = Date.now(); return void render(); }
    AP.sure = '';
    el.disabled = true;
    let j = null;
    try { j = await api('apps', { do: 'call', id, tool: name, args, sure: undo, seen: el.dataset.seen ?? apSeen(id) }); } catch {}
    if (!j || !j.ok) AP.terr = [name, (j && j.msg) || tt('没连上 sturnus 服务', 'The sturnus service did not answer')];
    await apLoadOne(id, true);
    render();
    return;
  }
  if ((el = q('[data-ap-drop]'))) {
    const id = el.dataset.apDrop;
    if (AP.drop !== id) { AP.drop = id; AP.dropAt = Date.now(); return void render(); }
    AP.drop = '';
    const j = await apDo({ do: 'drop', id });
    if (j && j.ok) { AP.form = null; AP.formSig = ''; delete AP.one[id]; location.hash = '#/apps'; }
    return;
  }
});
// (the path of its tools: Enter saves it, Escape leaves it as it was)
document.addEventListener('keydown', e => {
  if (!e.target || e.target.id !== 'apPathIn' || e.isComposing) return;
  if (e.key === 'Enter') { e.preventDefault(); const b = document.querySelector('[data-ap-pathsave]'); if (b) b.click(); }
  else if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); AP.path = null; render(); }
});
document.addEventListener('input', e => {
  const ta = e.target.dataset && e.target.dataset.apTargs;
  if (ta) { AP.targs[ta] = e.target.value; return; }
  const f = e.target.closest && e.target.closest('#apForm');
  if (f && AP.form && e.target.name in AP.form) { AP.form[e.target.name] = e.target.value; const err = $('#apErr'); if (err) err.hidden = true; }
});
document.addEventListener('submit', e => {
  if (!e.target || e.target.id !== 'apForm' || !AP.form) return;
  e.preventDefault();
  apFormSend(!!(e.submitter && e.submitter.dataset.apStart));
});

// ---------- in the frame ----------
window.build = function () {
  AP2.build();
  if (route.name === 'apps') apBuildList();
  if (route.name === 'app') apBuildOne();
};
window.render = function () {
  AP2.render();
  if (!S) return;
  if (route.name === 'apps') apDrawList();
  else if (route.name === 'app') apDrawOne();
  else if (dkOn()) apLoad();  // (the top bar's mark of alerts not looked at; a card on the desk)
};
// (opened at one of these pages: the scripts before this one read the address as they know it, so it is read again;
// and the desk is read again with this plugin's kind of card)
if (AP_HASH.test(location.hash)) { route = parseRoute(); if (S) { build(); render(); } }
dkPlugged();
apLoad(true);
