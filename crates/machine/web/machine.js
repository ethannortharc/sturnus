// Sturnus: this machine (the built-in plugin `machine`, crates/machine). Three places:
//
// - 「统计」 (`#/machine`), in the row over the sessions' list: memory, the processor and the disk as they stand and as they
//   went over the last day, and which sessions and programs hold the most of the machine.
// - On the desk, behind everything: water, drawn in the page's own ink. The window is the machine's memory, and the
//   water stands as high in it as memory is used; the busier the processor, the higher and quicker its waves. It takes
//   no click, holds still for one who asked their machine for less motion, and is switched off under the plugin's row
//   in the settings.
// - On the desk, left of the bot's line: the same three figures, small, and the way to 「统计」. They turn amber, as the
//   water does and as a dot in the row says, when memory or the disk runs short.
//
// Drawn from GET /api/machine, asked for only while the page is in sight: every 5 seconds on 「统计」 (with who uses the
// machine, which is looked at only then), every 10 on the desk, once a minute elsewhere. Every name the deck sends is
// escaped before it is drawn, and only what has the shape the deck gives is drawn at all.
//
// Carried in the program and given to the page only while the plugin is on (plug.js loads it after the page's own
// scripts).

'use strict';

const MC = { j: null, tried: -1e9, failed: false, busy: false, who: null, line: null, lineAt: 0, more: new Set(), x: null, plots: {} };
const MC_HASH = /^#\/machine$/, MC_ICON = '<svg viewBox="0 0 20 20"><path d="M3.5 16.5h13M5.5 13.5v-3M10 13.5v-9M14.5 13.5V7"/></svg>';
const MC2 = { parseRoute: window.parseRoute, render: window.render };
const mcNum = v => (typeof v === 'number' && isFinite(v) && v > 0 ? v : 0);
const mcLv = v => (v === 1 || v === 2 ? v : 0);
// (what came, brought into shape as it is taken and not as it is drawn: a row or a point that is none is left out)
const mcObj = v => (v && typeof v === 'object' ? v : null), mcShare = v => (typeof v === 'number' && isFinite(v) ? v : null);
const mcRow = x => (mcObj(x) ? { id: typeof x.id === 'string' ? x.id : '', name: typeof x.name === 'string' ? x.name : '', mem: mcNum(x.mem), cpu: mcShare(x.cpu), n: mcNum(x.n) } : null);  // (a session of none, `n` 0: it is there only in a process it shares)
const mcWhoOf = w => { const rows = l => (Array.isArray(l) ? l.map(mcRow).filter(Boolean) : []); return { sessions: rows(w.sessions), others: rows(w.others).filter(x => x.n), self: mcRow(w.self), more: mcRow(w.more), shared: w.shared === true }; };
const mcPoint = p => (Array.isArray(p) && p.length >= 5 && mcNum(p[0]) ? [p[0], mcShare(p[1]), mcShare(p[2]), mcNum(p[3]), mcNum(p[4]), p[5] === 1] : null);  // (the sixth: nothing was read between the one before and this)

// ---------- reading ----------
const mcSea = () => dkSurfOn() && !!$('#dkSurf');
const mcEvery = () => (route.name === 'machine' ? 5000 : mcSea() ? 10000 : 60000);
const mcNow = () => performance.now();  // (not the time of day, which can be set back: nothing would be asked for until it came round again)
async function mcLoad() {
  if (MC.busy || !S || document.hidden) return;
  const now = mcNow(), page = route.name === 'machine', line = page && (!MC.lineAt || now - MC.lineAt > 30000);
  MC.busy = true; MC.tried = now;
  let j = null;
  try { j = await dkGet(`/api/machine${page ? `?who=1${line ? '&line=1' : ''}` : ''}`); } catch {}
  MC.busy = false;
  if (!j || j.ok !== true || !mcObj(j.mem) || !mcObj(j.cpu) || !mcObj(j.disk)) {
    // (no answer: perhaps another window switched the plugin off. The page asks which are on, and is loaded anew without it)
    MC.failed = true;
    if (typeof plugLoad === 'function') plugLoad();
    if (page) render();
    return;
  }
  MC.failed = false;
  MC.j = { mem: { total: mcNum(j.mem.total), used: mcNum(j.mem.used), swap_used: mcNum(j.mem.swap_used), level: mcLv(j.mem.level) }, disk: { total: mcNum(j.disk.total), left: mcNum(j.disk.left), level: mcLv(j.disk.level) },
    cpu: { share: mcShare(j.cpu.share), cores: mcNum(j.cpu.cores), load: mcNum((Array.isArray(j.cpu.load) ? j.cpu.load : [])[0]) } };
  if (mcObj(j.who)) { MC.who = mcWhoOf(j.who); if (j.who.soon === true) MC.tried = mcNow() - mcEvery() + 3200; }  // (the first look: nothing is known of the processor by program until a second one a moment later)
  if (mcObj(j.line) && Array.isArray(j.line.points)) { MC.line = j.line.points.map(mcPoint).filter(Boolean); MC.lineAt = mcNow(); }
  render();
}
setInterval(() => { if (!document.hidden && mcNow() - MC.tried >= mcEvery()) mcLoad(); }, 1000);

// ---------- figures and words ----------
const mcGB = (b, unit) => { const g = b / unit; return g >= 1 ? `${g.toFixed(g >= 100 ? 0 : g >= 10 ? 1 : 2).replace(/\.0+$/, '')} GB` : `${Math.max(b > 0 ? 1 : 0, Math.round(g * (unit > 1e9 ? 1024 : 1000)))} MB`; };
const mcMem = b => mcGB(mcNum(b), 1073741824);       // (memory as the machine's own monitor counts it, 1024 to the step)
const mcDisk = b => mcGB(mcNum(b), 1e9);             // (the disk as Finder counts it, 1000 to the step)
const mcPct = x => `${Math.round(Math.max(0, Math.min(1, x)) * 100)}%`;
const mcMemShare = j => (mcNum(j.mem.total) ? mcNum(j.mem.used) / j.mem.total : 0);
const mcDiskShare = j => (mcNum(j.disk.total) ? 1 - mcNum(j.disk.left) / j.disk.total : 0);
const mcCpuKnown = j => typeof j.cpu.share === 'number' && isFinite(j.cpu.share);
const MC_WORD = { mem: [['够用', 'Enough'], ['偏紧', 'Tight'], ['很紧', 'Very tight']], disk: [['够用', 'Enough'], ['不多了', 'Little left'], ['快满了', 'Nearly full']] };
function mcTight() {  // (what runs short, in a line; '' when nothing does)
  const j = MC.j;
  if (!j) return '';
  return [mcLv(j.mem.level) ? tt(`内存${MC_WORD.mem[j.mem.level][0]}：用了 ${mcPct(mcMemShare(j))}`, `Memory ${MC_WORD.mem[j.mem.level][1].toLowerCase()}: ${mcPct(mcMemShare(j))} used`) : '',
    mcLv(j.disk.level) ? tt(`磁盘${MC_WORD.disk[j.disk.level][0]}：还剩 ${mcDisk(j.disk.left)}`, `Disk, ${MC_WORD.disk[j.disk.level][1].toLowerCase()}: ${mcDisk(j.disk.left)}`) : ''].filter(Boolean).join(tt('；', '; '));
}
const mcWorst = () => (MC.j ? Math.max(mcLv(MC.j.mem.level), mcLv(MC.j.disk.level)) : 0);

// ---------- the page 「统计」 ----------
window.parseRoute = function () { return MC_HASH.test(location.hash) ? { name: 'machine' } : MC2.parseRoute(); };
window.render = function () { MC2.render(); if (S) mcDesk(); };
DKPLUG.pages.machine = { zh: '统计', en: 'Machine', build: mcBuild, draw: mcDraw };
function mcBuild() {
  const box = (k, zh, en) => `<section class="mc-c" data-mc="${k}"><h3>${tt(zh, en)}</h3><div class="mc-now" id="mcNow-${k}"></div><div class="mc-plot" id="mcPlot-${k}" data-mc-plot="${k}" tabindex="0" role="img"></div></section>`;
  $('#view').innerHTML = `<div class="page mc"><div class="h-title"><h2>${tt('统计', 'Machine')}</h2><span class="sub">${tt('这台机器现在的内存、处理器和磁盘，过去一天的变化，以及谁占得多', 'This machine’s memory, processor and disk, the last day of them, and who uses the most')}</span></div>
    <div class="mc-3">${box('mem', '内存', 'Memory')}${box('cpu', '处理器', 'Processor')}${box('disk', '磁盘', 'Disk')}</div>
    <div class="mc-2" id="mcWho"></div><p class="mc-foot" id="mcFoot"></p></div>`;
  MC.plots = {}; MC.x = null; MC.lineAt = 0; MC.tried = -1e9;
  for (const k of Object.keys(sig)) if (k.startsWith('mc-')) delete sig[k];
  mcLoad();
}
function mcDraw() {
  if (!$('#mcWho')) build();  // (opened at this page: this script came before the deck's first word, and nothing was built)
  const j = MC.j;
  if (!j) { draw('mc-wait', [MC.failed, LANG], () => { $('#mcWho').innerHTML = `<p class="mc-foot">${MC.failed ? tt('读不到，稍后再试。', 'It could not be read; it is tried again shortly.') : tt('读取中……', 'Loading…')}</p>`; }); return; }
  const now = (k, lv, head, sub) => draw(`mc-now-${k}`, [lv, head, sub, LANG], () => {
    $(`#mcNow-${k}`).innerHTML = `<b>${esc(head)}</b>${MC_WORD[k] ? `<span class="mc-st lv${lv}">${lv ? `<i aria-hidden="true">!</i>` : ''}${tt(...MC_WORD[k][lv])}</span>` : ''}<small>${sub.map(esc).join('<br>')}</small>`;
  });
  const day = mcDayDisk(), load = j.cpu.load.toFixed(1);
  now('mem', mcLv(j.mem.level), mcPct(mcMemShare(j)), [tt(`用了 ${mcMem(j.mem.used)}，共 ${mcMem(j.mem.total)}`, `${mcMem(j.mem.used)} used of ${mcMem(j.mem.total)}`), mcNum(j.mem.swap_used) > 1048576 ? tt(`另有 ${mcMem(j.mem.swap_used)} 换到了磁盘上`, `${mcMem(j.mem.swap_used)} more swapped to the disk`) : tt('没有换到磁盘上的', 'Nothing swapped to the disk')]);
  now('cpu', 0, mcCpuKnown(j) ? mcPct(j.cpu.share) : '…', [tt(`${mcNum(j.cpu.cores)} 核加在一起`, `Over ${mcNum(j.cpu.cores)} cores together`), tt(`最近一分钟平均 ${load} 个任务在跑或在排队`, `${load} tasks running or waiting, the last minute’s mean`)]);
  now('disk', mcLv(j.disk.level), mcDisk(j.disk.left), [tt(`可用；共 ${mcDisk(j.disk.total)}，用了 ${mcPct(mcDiskShare(j))}`, `free of ${mcDisk(j.disk.total)}; ${mcPct(mcDiskShare(j))} used`), day]);
  mcPlots(j);
  mcWho(j);
}
function mcDayDisk() {  // (how the disk's room changed over the time the line goes back)
  const p = mcPoints();
  if (p.length < 2) return tt('从现在开始记变化', 'Its change is noted from now on');
  const h = (p[p.length - 1][0] - p[0][0]) / 3600, by = p[p.length - 1][4] - p[0][4], span = h >= 23 ? tt('过去一天', 'Over the last day') : h >= 1 ? tt(`过去 ${Math.round(h)} 小时`, `Over the last ${Math.round(h)} h`) : tt(`过去 ${Math.max(1, Math.round(h * 60))} 分钟`, `Over the last ${Math.max(1, Math.round(h * 60))} min`);
  return Math.abs(by) < 5e7 ? tt(`${span}没怎么变`, `${span}, about the same`) : by < 0 ? tt(`${span}多用了 ${mcDisk(-by)}`, `${span}, ${mcDisk(-by)} more used`) : tt(`${span}多出 ${mcDisk(by)}`, `${span}, ${mcDisk(by)} freed`);
}
const mcPoints = () => MC.line || [];

// ---------- the lines over the day: three small charts of one time, so that a moment is looked at in all three ----------
function mcPlots(j) {
  const P = mcPoints(), T = j.mem.total, day = x => { const d = new Date(x * 1000), p = n => String(n).padStart(2, '0'); return `${d.toDateString() === new Date().toDateString() ? '' : tt('昨天 ', 'yesterday ')}${p(d.getHours())}:${p(d.getMinutes())}`; };
  // (the disk's room moves by little of the whole: its own span is shown, never narrower than 10 GB, with its ends written)
  const left = P.map(p => p[4]), lo = Math.min(...left), hi = Math.max(...left), mid = (lo + hi) / 2, half = Math.max((hi - lo) * .65, 5e9);
  const of = {
    mem: { lo: 0, hi: T, v: p => p[3], ticks: [[0, '0'], [T / 2, mcMem(T / 2)], [T, mcMem(T)]], say: p => mcMem(p[3]), fill: true, name: tt('内存用量', 'Memory used') },
    cpu: { lo: 0, hi: 1, v: p => p[1], top: p => p[2], ticks: [[0, '0'], [.5, '50%'], [1, '100%']], say: p => (p[1] === null ? '–' : p[2] !== null && p[2] - p[1] > .02 ? tt(`${mcPct(p[1])}，最高 ${mcPct(p[2])}`, `${mcPct(p[1])}, at most ${mcPct(p[2])}`) : mcPct(p[1])), fill: true, name: tt('处理器占用', 'Processor in use') },
    disk: { lo: Math.max(0, mid - half), hi: mid + half, v: p => p[4], say: p => mcDisk(p[4]), name: tt('磁盘可用', 'Disk free') },
  };
  of.disk.ticks = [[of.disk.lo, mcDisk(of.disk.lo)], [of.disk.hi, mcDisk(of.disk.hi)]];
  for (const [k, c] of Object.entries(of)) {
    const el = $(`#mcPlot-${k}`), w = el.clientWidth;
    draw(`mc-plot-${k}`, [w, LANG, P.length, P[0], P[P.length - 1]], () => {
      if (P.length < 2 || w < 60) { el.innerHTML = `<p>${tt('从面板启动开始记，几分钟后这里有曲线。', 'Noted since the deck started: a line is here in a few minutes.')}</p>`; delete MC.plots[k]; return; }
      const H = 96, B = 18, R = 54, t0 = P[0][0], t1 = P[P.length - 1][0], x = t => (t - t0) / (t1 - t0 || 1) * (w - R - 5) + 1, y = v => 6 + (1 - (v - c.lo) / (c.hi - c.lo || 1)) * (H - 8);
      const runs = [];
      let cut = true;  // (the line is broken where nothing was read, the machine asleep, also where the first point after it has no figure)
      for (const p of P) { cut = cut || p[5]; if (typeof c.v(p) !== 'number') continue; if (cut) runs.push([p]); else runs[runs.length - 1].push(p); cut = false; }
      const at = v => p => `${x(p[0]).toFixed(1)} ${y(v(p)).toFixed(1)}`, path = (r, v) => 'M' + r.map(at(v)).join('L') + (r.length < 2 ? 'h.01' : '');  // (one alone: a dot)
      const area = (r, v) => `${path(r, v)}L${x(r[r.length - 1][0]).toFixed(1)} ${y(c.lo)}L${x(r[0][0]).toFixed(1)} ${y(c.lo)}Z`;
      const end = P[P.length - 1], ev = c.v(end);
      el.innerHTML = `<svg width="${w}" height="${H + B}" aria-hidden="true">${c.ticks.map(([v]) => `<line class="g" x1="0" x2="${w - R}" y1="${y(v).toFixed(1)}" y2="${y(v).toFixed(1)}"/>`).join('')}
        ${runs.map(r => `${c.top ? `<path class="t" d="${area(r, p => Math.max(c.top(p) ?? 0, c.v(p)))}"/>` : ''}${c.fill ? `<path class="a" d="${area(r, c.v)}"/>` : ''}<path class="l" d="${path(r, c.v)}"/>`).join('')}
        ${typeof ev === 'number' ? `<circle class="e" cx="${x(end[0]).toFixed(1)}" cy="${y(ev).toFixed(1)}" r="4"/>` : ''}
        ${c.ticks.map(([v, l]) => `<text x="${w - R + 9}" y="${(y(v) + 4).toFixed(1)}">${esc(l)}</text>`).join('')}<text x="0" y="${H + 14}">${esc(day(t0))}</text><text x="${w - R}" y="${H + 14}" text-anchor="end">${tt('现在', 'now')}</text></svg><i class="mc-x" hidden></i><span class="mc-tip" hidden></span>`;
      el.setAttribute('aria-label', `${c.name}: ${c.say(end)}`);
      MC.plots[k] = { P, x, y, c, w, R, day };
    });
  }
  mcHover();
}
// (the moment pointed at, in all three charts at once: when it was, and what each stood at)
function mcHover() {
  for (const [k, g] of Object.entries(MC.plots)) {
    const el = $(`#mcPlot-${k}`), line = el && el.querySelector('.mc-x'), tip = el && el.querySelector('.mc-tip');
    if (!line || !tip) continue;
    line.hidden = tip.hidden = MC.x === null;
    if (MC.x === null) continue;
    let p = g.P[0];
    for (const o of g.P) if (Math.abs(o[0] - MC.x) < Math.abs(p[0] - MC.x)) p = o;
    const at = g.x(p[0]);
    line.style.left = `${at}px`;
    tip.innerHTML = `<b></b><small></small>`;
    tip.firstChild.textContent = g.c.say(p); tip.lastChild.textContent = g.day(p[0]);
    tip.style.left = `${Math.max(0, Math.min(g.w - tip.offsetWidth, at - tip.offsetWidth / 2))}px`;
  }
}
const mcNoHover = () => { if (MC.x !== null) { MC.x = null; mcHover(); } };
document.addEventListener('pointermove', e => {
  if (route.name !== 'machine') return;
  const el = e.target.closest && e.target.closest('[data-mc-plot]'), g = el && MC.plots[el.dataset.mcPlot];
  if (!g) return void mcNoHover();
  const a = g.P[0][0], b = g.P[g.P.length - 1][0], f = (e.clientX - el.getBoundingClientRect().left) / (g.w - g.R);
  MC.x = a + Math.max(0, Math.min(1, f)) * (b - a);
  mcHover();
}, { passive: true });
document.addEventListener('pointerleave', mcNoHover);
document.addEventListener('focusout', e => { if (e.target.dataset && e.target.dataset.mcPlot) mcNoHover(); });
document.addEventListener('keydown', e => {
  const el = e.target.closest && e.target.closest('[data-mc-plot]'), g = el && MC.plots[el.dataset.mcPlot], by = { ArrowLeft: -1, ArrowRight: 1 }[e.key];
  if (!g || !by) return;
  e.preventDefault();
  let i = g.P.length - 1;
  if (MC.x !== null) for (let n = 0; n < g.P.length; n++) if (Math.abs(g.P[n][0] - MC.x) < Math.abs(g.P[i][0] - MC.x)) i = n;
  const step = Math.max(1, Math.round(g.P.length / 48));
  MC.x = g.P[Math.max(0, Math.min(g.P.length - 1, MC.x === null ? i : i + by * step))][0];
  mcHover();
});

// ---------- who uses the machine ----------
const MC_FEW = 8;
function mcWho(j) {
  const w = MC.who;
  if (!w) return void draw('mc-who', ['wait', LANG], () => { $('#mcWho').innerHTML = `<p class="mc-foot">${tt('正在数各个程序……', 'Counting the programs…')}</p>`; });
  // (a phone's pages know a session by its live id)
  const ses = w.sessions.map(x => { const k = (S.kept || []).find(k => k.live === x.id), s = S.sessions.find(s => s.id === x.id); return { ...x, title: k ? kTitle(k) : s ? titleOf(s) : tt('一条会话', 'A session'), href: k && !phone() ? kHref(k) : k || s ? `#/s/${encodeURIComponent(x.id)}` : '', kind: (k || s || {}).kind || '' }; });
  const others = w.others.map(x => ({ ...x, title: x.name || tt('没有名字的程序', 'A program without a name') }));
  const most = Math.max(1, ...ses.concat(others).map(x => mcNum(x.mem)));
  const cpu = x => (x.cpu !== null ? (x.cpu < .05 ? '0' : x.cpu < 10 ? x.cpu.toFixed(1) : String(Math.round(x.cpu))) + '%' : '…');
  // (a session that is there only in a service it shares with others: it runs, and what it uses cannot be told)
  const said = x => (x.id && !x.n ? `<td class="mc-m"><span class="mc-v mc-co">${tt('共用', 'shared')}</span></td><td class="mc-v">–</td><td class="mc-v mc-p">–</td>`
    : `<td class="mc-m"><span class="mc-bar" aria-hidden="true"><i style="width:${Math.max(1, mcNum(x.mem) / most * 100).toFixed(1)}%"></i></span><span class="mc-v">${mcMem(x.mem)}</span></td><td class="mc-v">${cpu(x)}</td><td class="mc-v mc-p">${mcNum(x.n)}</td>`);
  const row = x => { const in1 = `<span class="mc-n">${x.kind ? mark(x.kind, '', 'xs') : ''}<b>${esc(x.title)}</b></span>`; return `<tr><td>${x.href ? `<a href="${esc(x.href)}" title="${esc(x.title)}">${in1}</a>` : `<span title="${esc(x.title)}">${in1}</span>`}</td>${said(x)}</tr>`; };
  const table = (key, head, count, all, rest, none) => {
    const open = MC.more.has(key), shown = open ? all : all.slice(0, MC_FEW), sum = all.concat(rest ? [rest] : []).reduce((n, x) => n + mcNum(x.mem), 0);
    return `<section class="mc-w"><h3>${head}<small>${all.length ? count(all.length, mcMem(sum)) : ''}</small></h3>${all.length ? `<table><thead><tr><th scope="col">${tt('名字', 'Name')}</th><th scope="col" class="mc-m">${tt('内存', 'Memory')}</th><th scope="col" class="mc-v">${tt('处理器', 'Processor')}</th><th scope="col" class="mc-v mc-p">${tt('进程', 'Processes')}</th></tr></thead><tbody>${shown.map(row).join('')}${rest && mcNum(rest.n) && (open || all.length <= MC_FEW) ? row({ ...rest, title: tt('其余的程序', 'All the others') }) : ''}</tbody></table>
      ${all.length > MC_FEW ? `<button type="button" class="mc-more" data-mc-more="${key}" aria-expanded="${open}">${open ? tt('收起', 'Fewer') : tt(`还有 ${all.length - MC_FEW} 个`, `${all.length - MC_FEW} more`)}</button>` : ''}` : `<p class="mc-foot">${none}</p>`}</section>`;
  };
  // (what those with only a shared service use is not in the sum: it says so, or says no sum where there is none)
  const apart = ses.filter(x => x.n).length, sum = (n, m) => (!apart ? tt(`${n} 条`, `${n}`) : apart < n ? tt(`${n} 条，共 ${m} 内存，不算共用的`, `${n}, ${m} of memory without what is shared`) : tt(`${n} 条，共 ${m} 内存`, `${n}, ${m} of memory`));
  draw('mc-who', [w, ses.map(x => [x.title, x.href]), [...MC.more], LANG], () => {
    // (written anew every few seconds: who stands on something in it with the keyboard goes on standing there)
    const held = document.activeElement, on = held && held.closest && held.closest('#mcWho') ? { more: held.dataset.mcMore, href: held.getAttribute('href') } : null;
    $('#mcWho').innerHTML = table('ses', tt('会话', 'Sessions'), sum, ses, null, tt('现在没有会话在跑。', 'No session is running now.')) + table('oth', tt('别的程序', 'Other programs'), (n, m) => tt(`共 ${m} 内存`, `${m} of memory`), others, w.more, tt('没有读到别的程序。', 'No other program was read.'));
    if (on) { const all = [...document.querySelectorAll('#mcWho a, #mcWho button')], to = all.find(x => (on.more ? x.dataset.mcMore === on.more : x.getAttribute('href') === on.href)) || all[0]; if (to) to.focus({ preventScroll: true }); }
  });
  const own = w.self || mcRow({});
  draw('mc-foot', [mcMem(own.mem), cpu(own), w.shared, LANG], () => {
    $('#mcFoot').textContent = tt(`一条会话算上它自己和它启动的所有程序。只数得到你自己的进程，系统占的不在里面，所以加起来会和上面的总数对不上。${w.shared ? '几条会话共用的后台服务分不出是谁用的，算在「别的程序」里；只在这种服务里跑的会话写着「共用」。' : ''}Sturnus 自己用了 ${mcMem(own.mem)} 内存、${cpu(own)} 处理器。`,
      `A session counts with every program it started. Only your own processes can be counted, not the system’s, so the sums differ from the totals above. ${w.shared ? 'A service several sessions have in common is among the other programs, as whose work it did cannot be told; a session that runs only in one says “shared”. ' : ''}Sturnus itself uses ${mcMem(own.mem)} of memory and ${cpu(own)} of the processor.`);
  });
}

// ---------- the desk: the figures beside the line ----------
function mcDesk() {
  const at = mcSea(), line = $('#dkLine');
  let el = $('#mcTide');
  if (!at || !line || !MC.j) { if (el) el.remove(); if (!at) mcSeaOff(); return; }
  if (!el) { el = document.createElement('a'); el.id = 'mcTide'; el.href = '#/machine'; el.className = 'mc-tide'; line.parentNode.appendChild(el); delete sig['mc-tide']; }
  const j = MC.j, rows = [['mem', tt('内存', 'Memory'), mcMemShare(j), mcLv(j.mem.level)], ['cpu', tt('处理器', 'Processor'), mcCpuKnown(j) ? j.cpu.share : null, 0], ['disk', tt('磁盘', 'Disk'), mcDiskShare(j), mcLv(j.disk.level)]];
  const of = r => (r[2] === null ? '…' : mcPct(r[2]));  // (the processor's share is not known at the first look)
  draw('mc-tide', [rows.map(r => [of(r), r[3]]), LANG], () => {
    const say = mcTight() || tt('这台机器现在的内存、处理器和磁盘，点开看详细', 'This machine’s memory, processor and disk now; open for more');
    el.title = say; el.setAttribute('aria-label', `${rows.map(r => `${r[1]} ${r[2] === null ? tt('还没有读数', 'not known yet') : mcPct(r[2])}`).join(tt('，', ', '))}. ${say}`);
    if (el.children.length !== 3) el.innerHTML = rows.map(() => '<span><em></em><i><b></b></i><s></s></span>').join('');
    rows.forEach((r, n) => { const o = el.children[n]; o.className = r[3] ? 'hot' : ''; o.children[0].textContent = r[1]; o.children[1].firstChild.style.transform = `scaleX(${Math.max(.02, Math.min(1, r[2])).toFixed(3)})`; o.children[2].textContent = of(r); });
  });
  mcSeaOn();
}

// ---------- the desk: the water ----------
// Drawn as the flock is, in strokes of the page's ink: the surface, and under it stroke after stroke, each line fainter,
// flatter and more broken than the one above, as water is drawn in a print; and a wash of the ink that fades with depth.
// It lies behind the flock and the cards. Its level goes to where memory stands slowly, as a tide does.
//
// What it costs is kept down: its sheet is not the window but a strip as wide as the window and as deep as the water is
// drawn (`SEA_DEEP`), moved up and down with the level; a picture is taken every `SEA_MS`, not sixty or more a second;
// and none while the page is out of sight or another page is open.
const SEA = { run: 0, cv: null, cx: null, w: 0, h: 0, dpr: 0, top: null, level: 0, wave: .2, t: 0, last: 0, lookAt: 0, timer: 0, ink: '0, 0, 0', hot: '0, 0, 0', seen: '' };
const SEA_MS = 60, SEA_LINES = 12, SEA_STEP = 14, SEA_AIR = 64, SEA_DEEP = 440;  // (SEA_AIR: the strip's part over the level, for the waves)
const mcSeaWanted = () => store.get('deck.sea', true) !== false;
// (a picture already asked of the browser cannot be taken back by its clock: `run` tells it that its time is over)
function mcSeaOff() { clearTimeout(SEA.timer); SEA.run += 1; SEA.timer = 0; SEA.cv = null; SEA.cx = null; }
function mcSeaOn() {
  const cmd = document.querySelector('.dk-cmd');
  let cv = $('#mcSea');
  if (!cmd || !mcSeaWanted()) { if (cv) cv.remove(); return void mcSeaOff(); }
  if (!cv) { cv = document.createElement('canvas'); cv.id = 'mcSea'; cv.className = 'mc-sea'; cv.setAttribute('aria-hidden', 'true'); cmd.prepend(cv); }
  if (SEA.cv !== cv) { mcSeaOff(); SEA.cv = cv; SEA.cx = cv.getContext('2d'); SEA.w = 0; SEA.last = 0; SEA.seen = ''; }
  if (!SEA.cx) return void mcSeaOff();
  if (dkStill()) {  // (less motion asked for: one picture, taken anew when what it shows has changed)
    clearTimeout(SEA.timer); SEA.timer = 0; SEA.run += 1;
    SEA.level = mcMemShare(MC.j); SEA.wave = .25;
    const seen = [Math.round(SEA.level * 200), mcLv(MC.j.mem.level), innerWidth, innerHeight, getComputedStyle(cv).color].join();
    if (SEA.seen !== seen) { SEA.seen = seen; mcSeaFit(); mcSeaPaint(); }
  } else if (!SEA.timer) mcSeaTick(SEA.run);
}
function mcSeaFit() {
  const cv = SEA.cv, w = innerWidth, dpr = Math.min(1.5, window.devicePixelRatio || 1);  // (soft lines: the full density of a screen would cost and not be seen)
  if (w !== SEA.w || dpr !== SEA.dpr) {
    SEA.w = w; SEA.dpr = dpr;
    cv.width = Math.round(w * dpr); cv.height = Math.round((SEA_AIR + SEA_DEEP) * dpr);
    SEA.cx.setTransform(dpr, 0, 0, dpr, 0, 0);
  }
  SEA.h = innerHeight; SEA.top = null;
  const c = getComputedStyle(cv), rgb = v => ((v.match(/^rgba?\((\d+), (\d+), (\d+)/) || []).slice(1, 4).join(', ')) || '128, 128, 128';
  SEA.ink = rgb(c.color); SEA.hot = rgb(c.caretColor);
}
function mcSeaTick(run) {
  if (run !== SEA.run) return;
  SEA.timer = 0;
  const cv = SEA.cv;
  if (!cv || !cv.isConnected || !mcSea() || !MC.j) return void mcSeaOff();  // (off the desk: nothing runs. mcDesk starts it again)
  SEA.timer = setTimeout(() => requestAnimationFrame(() => mcSeaTick(run)), document.hidden ? 1000 : SEA_MS);
  if (document.hidden) return;
  const now = performance.now(), dt = SEA.last ? Math.min(200, now - SEA.last) : SEA_MS;
  if (!SEA.last || now - SEA.lookAt > 2000 || innerWidth !== SEA.w || innerHeight !== SEA.h) { SEA.lookAt = now; mcSeaFit(); }
  SEA.last = now;
  const cpu = mcCpuKnown(MC.j) ? Math.min(1, Math.max(0, MC.j.cpu.share)) : .1, ease = 1 - Math.exp(-dt / 900);
  SEA.level += (mcMemShare(MC.j) - SEA.level) * ease;
  SEA.wave += (cpu - SEA.wave) * ease * .5;
  SEA.t += dt * (.35 + 1.5 * SEA.wave);
  mcSeaPaint();
}
function mcSeaPaint() {
  const g = SEA.cx, { w, h, t } = SEA, H = SEA_AIR + SEA_DEEP;
  if (!w || !h) return;
  const lv = mcLv(MC.j.mem.level), top = Math.round(h * (1 - Math.max(.02, Math.min(.98, SEA.level))) * 2) / 2, high = 7 + 22 * SEA.wave, dark = lv ? 1.5 : 1, ink = lv ? SEA.hot : SEA.ink;
  if (top !== SEA.top) { SEA.top = top; SEA.cv.style.transform = `translateY(${top - SEA_AIR}px)`; }
  g.clearRect(0, 0, w, H);
  g.lineJoin = g.lineCap = 'round';
  // (a wave of three lengths that run at paces of their own; what lies deeper follows it later and less)
  const y = (x, d) => Math.sin(x * .0058 + t * .00055 - d * .5) * .55 + Math.sin(x * .0133 - t * .0008 + d * .8) * .3 + Math.sin(x * .031 + t * .0014 + d) * .15;
  const trace = (d, down, by) => { for (let x = 0, n = 0; x <= w + SEA_STEP; x += SEA_STEP, n++) { const v = SEA_AIR + down + y(x, d) * by; if (n) g.lineTo(x, v); else g.moveTo(x, v); } };
  // (its body: a swell behind and the water before it, both gone at the strip's end)
  const body = (d, down, by, a) => { const c = g.createLinearGradient(0, 0, 0, H); c.addColorStop(0, `rgba(${ink}, ${a})`); c.addColorStop(1, `rgba(${ink}, 0)`); g.fillStyle = c; g.beginPath(); trace(d, down, by); g.lineTo(w + SEA_STEP, H); g.lineTo(0, H); g.closePath(); g.fill(); };
  body(4, -high * .7, high * 1.15, .04 * dark); body(0, 0, high, .065 * dark);
  // (the surface in one stroke; under it strokes that break up more the deeper they lie, and drift)
  g.strokeStyle = `rgb(${ink})`;
  for (let i = 0; i < SEA_LINES; i++) {
    const down = 6 * i + 2.9 * i * i, k = 1 - i / SEA_LINES;
    if (top + down - high > h) break;
    g.globalAlpha = (i ? .24 : .34) * dark * k * k + .02; g.lineWidth = i ? 1.1 : 1.4;
    if (i) { g.setLineDash([150 * k + 24, 18 + 15 * i, 64 * k + 10, 34 + 24 * i]); g.lineDashOffset = -t * (.012 - .0008 * i) * (i % 2 ? 1 : -.7) + i * 137; }
    g.beginPath(); trace(i * .5, down, high * (.3 + .7 * k)); g.stroke();
  }
  g.setLineDash([]); g.globalAlpha = 1;
}

// ---------- the frame ----------
DKPLUG.chips.push({ key: 'machine', href: '#/machine', zh: '统计', en: 'Machine', at: ['machine'], icon: MC_ICON, say: () => mcTight() || tt('统计：这台机器的内存、处理器和磁盘', 'This machine’s memory, processor and disk'), dot: () => ['', 'warn', 'bad'][mcWorst()] });
DKPLUG.rows.machine = () => (phone() ? '' : `<div class="mc-set"><span>${tt('桌面背景的水面', 'The water behind the desk')}<small>${tt('水位是内存用了多少，浪是处理器有多忙', 'It stands as high as memory is used; its waves are the processor')}</small></span><div class="seg">${[[true, tt('开', 'On')], [false, tt('关', 'Off')]].map(([k, l]) => `<button type="button" data-mc-sea="${k ? 1 : 0}" class="${mcSeaWanted() === k ? 'on' : ''}" aria-pressed="${mcSeaWanted() === k}">${l}</button>`).join('')}</div></div>`);
document.addEventListener('click', e => {
  const q = s => e.target.closest && e.target.closest(s);
  let el;
  if ((el = q('[data-mc-more]'))) { const k = el.dataset.mcMore; if (!MC.more.delete(k)) MC.more.add(k); render(); }
  else if ((el = q('[data-mc-sea]'))) { store.set('deck.sea', el.dataset.mcSea === '1'); drawSettings(); render(); }
});

// (opened at this page: the scripts before this one read the address as they know it)
if (MC_HASH.test(location.hash)) { route = parseRoute(); if (S) build(); }
if (S) render();
dkPlugged();
mcLoad();
