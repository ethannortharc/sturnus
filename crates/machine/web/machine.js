// Sturnus: this machine (the built-in plugin `machine`, crates/machine). Three places:
//
// - A group of 「统计」's figures (DKPLUG.figs, figures.js: the row on that page and on 总览, and the desk's card): memory,
//   the processor and the disk as they stand.
// - 「这台机器」, on that page, and pulled out on 总览: the same as they went over the last day, and which sessions and
//   programs hold the most of the machine.
// - On the desk, in the corner left of the bot's line: a watch of clear glass, with the same three figures as small dials
//   in it, which calls up the card. A small dial turns amber, as a dot in the row says, when memory or the disk runs short.
//   Where the cards leave it no room, and for one who switched the watch off under the plugin's row in the settings,
//   the three small dials stand there alone.
//
// Drawn from GET /api/machine, asked for only while the page is in sight: every 5 seconds where who uses the machine is
// in sight (which is looked at only then), every 10 where the figures are, once a minute elsewhere. Every name the deck sends is
// escaped before it is drawn, and only what has the shape the deck gives is drawn at all.
//
// Carried in the program and given to the page only while the plugin is on (plug.js loads it after the page's own
// scripts).

'use strict';

const MC = { j: null, tried: -1e9, failed: false, busy: false, who: null, whoAt: 0, line: null, lineAt: 0, more: new Set(), x: null, plots: {} };
const MC2 = { render: window.render };
const mcNum = v => (typeof v === 'number' && isFinite(v) && v > 0 ? v : 0);
const mcLv = v => (v === 1 || v === 2 ? v : 0);
// (what came, brought into shape as it is taken and not as it is drawn: a row or a point that is none is left out)
const mcObj = v => (v && typeof v === 'object' ? v : null), mcShare = v => (typeof v === 'number' && isFinite(v) ? v : null);
const mcRow = x => (mcObj(x) ? { id: typeof x.id === 'string' ? x.id : '', name: typeof x.name === 'string' ? x.name : '', mem: mcNum(x.mem), cpu: mcShare(x.cpu), n: mcNum(x.n) } : null);  // (a session of none, `n` 0: it is there only in a process it shares)
const mcWhoOf = w => { const rows = l => (Array.isArray(l) ? l.map(mcRow).filter(Boolean) : []); return { sessions: rows(w.sessions), others: rows(w.others).filter(x => x.n), self: mcRow(w.self), more: mcRow(w.more), shared: w.shared === true }; };
const mcPoint = p => (Array.isArray(p) && p.length >= 5 && mcNum(p[0]) ? [p[0], mcShare(p[1]), mcShare(p[2]), mcNum(p[3]), mcNum(p[4]), p[5] === 1] : null);  // (the sixth: nothing was read between the one before and this)

// ---------- reading ----------
const mcOnDesk = () => dkSurfOn() && !!$('#dkSurf');
// (what is before the person: who uses the machine, for which every process is gone through, and so only where that is in
// sight; the lines over the day; the figures alone)
const mcWhoOn = () => (fgShows('machine') && fgSeen($('#mcWho'))) || (fgPulled('who') && fgSeen($('#mcTop'), $('#dkSurf'))), mcLineOn = () => fgShows('machine') || fgCardOn();
const mcEvery = () => (mcWhoOn() ? 5000 : mcOnDesk() || fgRowOn() ? 10000 : 60000);
const mcNow = () => performance.now();  // (not the time of day, which can be set back: nothing would be asked for until it came round again)
async function mcLoad() {
  if (MC.busy || !S || document.hidden) return;
  const now = mcNow(), who = mcWhoOn(), line = mcLineOn() && (!MC.lineAt || now - MC.lineAt > 30000), ask = [who ? 'who=1' : '', line ? 'line=1' : ''].filter(Boolean).join('&');
  MC.busy = true; MC.tried = now;
  let j = null;
  try { j = await dkGet(`/api/machine${ask ? '?' + ask : ''}`); } catch {}
  MC.busy = false;
  if (!j || j.ok !== true || !mcObj(j.mem) || !mcObj(j.cpu) || !mcObj(j.disk)) {
    // (no answer: perhaps another window switched the plugin off. The page asks which are on, and is loaded anew without it)
    MC.failed = true;
    if (typeof plugLoad === 'function') plugLoad();
    if (fgRowOn() || fgCardOn()) render();
    return;
  }
  MC.failed = false;
  MC.j = { mem: { total: mcNum(j.mem.total), used: mcNum(j.mem.used), swap_used: mcNum(j.mem.swap_used), level: mcLv(j.mem.level) }, disk: { total: mcNum(j.disk.total), left: mcNum(j.disk.left), level: mcLv(j.disk.level) },
    cpu: { share: mcShare(j.cpu.share), cores: mcNum(j.cpu.cores), load: mcNum((Array.isArray(j.cpu.load) ? j.cpu.load : [])[0]) } };
  if (who) MC.whoAt = mcNow();  // (also when an answer lacks it: it is not asked for again before its time)
  if (line) MC.lineAt = mcNow();
  if (mcObj(j.who)) { MC.who = mcWhoOf(j.who); if (j.who.soon === true) MC.tried = mcNow() - mcEvery() + 1000; }  // (the first look: nothing is known of the processor by program until a second one a moment later)
  if (mcObj(j.line) && Array.isArray(j.line.points)) { MC.line = j.line.points.map(mcPoint).filter(Boolean); }
  render();
}
// (or something was opened that needs more than was asked for last: at once, unless the last try failed)
const mcLacks = () => !MC.failed && ((mcWhoOn() && (!MC.whoAt || mcNow() - MC.whoAt > 12000)) || (mcLineOn() && (!MC.lineAt || mcNow() - MC.lineAt > 45000)));
setInterval(() => { if (!document.hidden && (mcNow() - MC.tried >= mcEvery() || (mcNow() - MC.tried >= 900 && mcLacks()))) mcLoad(); }, 1000);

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

// ---------- 「这台机器」, in full ----------
window.render = function () { MC2.render(); if (S) mcDesk(); };
DKPLUG.parts.push({ view: 'figures', key: 'machine', tab: 'machine', at: 3, mount: el => { if (!$('#mcWho')) mcBuild(el); mcDraw(); } });
function mcBuild(el) {
  const box = (k, zh, en) => `<section class="mc-c" data-mc="${k}"><h3>${tt(zh, en)}</h3><div class="mc-now" id="mcNow-${k}"></div><div class="mc-plot" id="mcPlot-${k}" data-mc-plot="${k}" tabindex="0" role="img"></div></section>`;
  el.innerHTML = `<section class="mc" aria-label="${tt('这台机器', 'This machine')}"><h2>${tt('这台机器', 'This machine')}<small>${tt('现在的内存、处理器和磁盘，过去一天的变化，以及谁占得多', 'Memory, processor and disk now and over the last day, and who uses the most')}</small></h2>
    <div class="mc-3">${box('mem', '内存', 'Memory')}${box('cpu', '处理器', 'Processor')}${box('disk', '磁盘', 'Disk')}</div>
    <div class="mc-2" id="mcWho"></div><p class="mc-foot" id="mcFoot"></p></section>`;
  MC.plots = {}; MC.x = null;
  for (const k of Object.keys(sig)) if (k.startsWith('mc-')) delete sig[k];
  if (!MC.j || mcLacks()) mcLoad();
}
function mcDraw() {
  const j = MC.j;
  if (!j) { draw('mc-wait', [MC.failed, LANG], () => { $('#mcWho').innerHTML = `<p class="mc-foot">${MC.failed ? tt('读不到，稍后再试。', 'It could not be read; it is tried again shortly.') : tt('读取中……', 'Loading…')}</p>`; }); return; }
  const now = (k, lv, head, sub) => draw(`mc-now-${k}`, [lv, head, sub, LANG], () => stayPut($(`#mcNow-${k}`), () => {
    $(`#mcNow-${k}`).innerHTML = `<b>${esc(head)}</b>${MC_WORD[k] ? `<span class="mc-st lv${lv}">${lv ? `<i aria-hidden="true">!</i>` : ''}${tt(...MC_WORD[k][lv])}</span>` : ''}<small>${sub.map(esc).join('<br>')}</small>`;
  }));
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
  if (!fgShows('machine')) return;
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
const mcCpuOf = x => (x.cpu !== null ? (x.cpu < .05 ? '0' : x.cpu < 10 ? x.cpu.toFixed(1) : String(Math.round(x.cpu))) + '%' : '…');
// (each by the name it is known by here; a phone's pages know a session by its live id)
function mcNamed() {
  const w = MC.who;
  const ses = w.sessions.map(x => { const k = (S.kept || []).find(k => k.live === x.id), s = S.sessions.find(s => s.id === x.id); return { ...x, title: k ? kTitle(k) : s ? titleOf(s) : tt('一条会话', 'A session'), href: k && !phone() ? kHref(k) : k || s ? `#/s/${encodeURIComponent(x.id)}` : '', kind: (k || s || {}).kind || '' }; });
  const others = w.others.map(x => ({ ...x, title: x.name || tt('没有名字的程序', 'A program without a name') }));
  return { ses, others };
}
function mcWho(j) {
  const w = MC.who;
  if (!w) return void draw('mc-who', ['wait', LANG], () => { $('#mcWho').innerHTML = `<p class="mc-foot">${tt('正在数各个程序……', 'Counting the programs…')}</p>`; });
  const { ses, others } = mcNamed();
  const most = Math.max(1, ...ses.concat(others).map(x => mcNum(x.mem)));
  const cpu = mcCpuOf;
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
  draw('mc-who', [w, ses.map(x => [x.title, x.href]), [...MC.more], LANG], () => stayPut($('#mcWho'), () => {
    // (written anew every few seconds: who stands on something in it with the keyboard goes on standing there)
    const held = document.activeElement, on = held && held.closest && held.closest('#mcWho') ? { more: held.dataset.mcMore, href: held.getAttribute('href') } : null;
    $('#mcWho').innerHTML = table('ses', tt('会话', 'Sessions'), sum, ses, null, tt('现在没有会话在跑。', 'No session is running now.')) + table('oth', tt('别的程序', 'Other programs'), (n, m) => tt(`共 ${m} 内存`, `${m} of memory`), others, w.more, tt('没有读到别的程序。', 'No other program was read.'));
    if (on) { const all = [...document.querySelectorAll('#mcWho a, #mcWho button')], to = all.find(x => (on.more ? x.dataset.mcMore === on.more : x.getAttribute('href') === on.href)) || all[0]; if (to) to.focus({ preventScroll: true }); }
  }));
  const own = w.self || mcRow({});
  draw('mc-foot', [mcMem(own.mem), cpu(own), w.shared, LANG], () => {
    $('#mcFoot').textContent = tt(`一条会话算上它自己和它启动的所有程序。只数得到你自己的进程，系统占的不在里面，所以加起来会和上面的总数对不上。${w.shared ? '几条会话共用的后台服务分不出是谁用的，算在「别的程序」里；只在这种服务里跑的会话写着「共用」。' : ''}Sturnus 自己用了 ${mcMem(own.mem)} 内存、${cpu(own)} 处理器。`,
      `A session counts with every program it started. Only your own processes can be counted, not the system’s, so the sums differ from the totals above. ${w.shared ? 'A service several sessions have in common is among the other programs, as whose work it did cannot be told; a session that runs only in one says “shared”. ' : ''}Sturnus itself uses ${mcMem(own.mem)} of memory and ${cpu(own)} of the processor.`);
  });
}

// ---------- the desk: the watch in the corner ----------
// Beside the line, on the ground: a watch of clear glass that tells the time, with three small dials in it for memory,
// the processor and the disk. It is as large as the corner has room for between the cards, the dock and the line, and
// never lies over any of them: where a card comes too near it is drawn smaller, and with too little room (or switched
// off in the settings) the three small dials stand there alone. Either way it is one button, for the card 「统计」.
//
// Nothing in it moves by itself: the hands are set once a second by the clock that is there anyway, the small dials when
// a reading comes. So a desk with the watch on it is drawn no more often than one without.
const DIAL = { d: -1, box: '', sec: 0, min: -1, seen: null, on: [] };
const DIAL_MAX = 440, DIAL_MIN = 188, DIAL_AIR = 10, DIAL_X = 16, DIAL_FOOT = 12, DIAL_FROM = -132, DIAL_ARC = 264;  // (px; the small dials' scale begins at -132° from twelve and goes 264° round)
const mcDialWanted = () => store.get('deck.dial', true) !== false;
const mcR = n => Math.round(n * 100) / 100;
const mcAt = (r, a) => `${mcR(r * Math.sin(a * Math.PI / 180))} ${mcR(-r * Math.cos(a * Math.PI / 180))}`;  // (a: degrees from twelve, clockwise)
const mcTicks = (n, r0, r1, from = 0, arc = 360) => Array.from({ length: n }, (_, i) => { const a = from + arc * i / (arc === 360 ? n : n - 1); return `M${mcAt(r0, a)}L${mcAt(r1, a)}`; }).join('');
const mcTurn = v => mcR(DIAL_FROM + DIAL_ARC * Math.max(0, Math.min(1, v)));
// (one small dial about X, Y, R units large: PX px to a unit, so that its words are never smaller than can be read. ALONE:
// without the watch about it, its name stands below it, and there is no pointer, for which it is too small)
function mcSub(k, name, R, x, y, px, alone) {
  const v = alone ? Math.max(R * .68, 11.5) : Math.max(R * .37, 15 / px), n = alone ? 10.5 : Math.max(R * .17, 10 / px), up = v * (alone ? .35 : .24), w = alone ? 2.6 : 3, r = mcR(R - w * .86), arc = `M${mcAt(r, DIAL_FROM)}A${r} ${r} 0 1 1 ${mcAt(r, DIAL_FROM + DIAL_ARC)}`;
  return `<g class="mc-k k-${k}" transform="translate(${x} ${y})"><circle class="gl" r="${R}"/>${alone ? '' : `<path class="tk" d="${mcTicks(21, R - 6.5, R - 9.5, DIAL_FROM, DIAL_ARC)}"/><path class="tk m" d="${mcTicks(5, R - 6.5, R - 12, DIAL_FROM, DIAL_ARC)}"/>`}
    <path class="tr" d="${arc}" style="stroke-width:${w}"/><path class="va" pathLength="100" d="${arc}" style="stroke-width:${w}"/>${alone ? '' : `<path class="nd" d="M0 ${mcR(-(R - 13))}l${mcR(R * .053)} ${mcR(R * .14)}h${mcR(-R * .106)}z"/>`}
    <text class="v" y="${mcR(up)}" style="font-size:${mcR(v)}px"><tspan class="n"></tspan>${alone ? '' : `<tspan class="pc" style="font-size:${mcR(v * .54)}px">%</tspan>`}</text><text class="nm" y="${mcR(alone ? R + n * 1.1 : up + n * 1.5)}" style="font-size:${mcR(n)}px">${name}</text></g>`;
}
function mcWatchSvg(d, names, day) {
  const px = d / 400, at = [[-92, 0], [92, 0], [0, 92]];
  return `<svg viewBox="-200 -200 400 400" aria-hidden="true"><defs><linearGradient id="mcG" x1=".2" y1="0" x2=".8" y2="1"><stop class="g0"/><stop offset="1" class="g1"/></linearGradient><linearGradient id="mcE" x1=".2" y1="0" x2=".8" y2="1"><stop class="e0"/><stop offset="1" class="e1"/></linearGradient>
    <mask id="mcM" maskUnits="userSpaceOnUse" x="-200" y="-200" width="400" height="400"><rect x="-200" y="-200" width="400" height="400" fill="#fff"/><g fill="#383838">${at.map(([x, y]) => `<circle cx="${x}" cy="${y}" r="64"/>`).join('')}</g><circle r="9" fill="#fff"/></mask></defs>
    <circle class="glass" r="194"/><circle class="edge" r="194"/><circle class="ring" r="170"/><path class="t1" d="${mcTicks(240, 184, 187.5)}"/><path class="t2" d="${mcTicks(60, 180, 187.5)}"/><path class="t3" d="${mcTicks(12, 174, 187.5)}"/>
    ${names.map(([k, name], i) => mcSub(k, name, 64, ...at[i], px, false)).join('')}<text class="day" y="-88" style="font-size:${mcR(Math.max(12, 10 / px))}px">${day}</text>
    <g class="hands" mask="url(#mcM)"><path class="h" d="M0 18V-96"/><path class="m" d="M0 24V-158"/>${dkStill() ? '' : '<path class="s" d="M0 30V-172"/>'}<circle r="4.5"/><circle class="pin" r="1.6"/></g></svg>`;
}
// (the three alone, in a strip W wide)
function mcThreeSvg(w, names) {
  const step = Math.min(w / 3, 56), R = Math.min(21, step / 2 - 2), h = 2 * R + 14;
  return `<svg viewBox="0 0 ${mcR(step * 3)} ${mcR(h)}" style="width:${mcR(step * 3)}px;height:${mcR(h)}px" aria-hidden="true">${names.map(([k, name], i) => mcSub(k, name, mcR(R), mcR(step * (i + .5)), mcR(R), 1, true)).join('')}</svg>`;
}
// (how large the watch can be: the largest that keeps clear of everything on the desk; 0: no room for one)
function mcDialRoom(home) {
  if (!mcDialWanted()) return 0;
  // (on the desk: what stands at its top, the piles and the dock; about it: the bar, the line, and what opens over the line)
  const about = [...home.children].filter(e => e.id !== 'dkBody' && e.id !== 'mcDial'), on = [...document.querySelectorAll('.dk-sky, #dkSurf > .dk-pile:not(.drop), #dkDock')];
  const b = home.getBoundingClientRect(), x = b.left + DIAL_X, y = b.bottom - DIAL_FOOT, near = about.concat(on).map(e => e.getBoundingClientRect()).filter(r => r.width && r.height && r.left < x + DIAL_MAX + DIAL_AIR);
  const clear = d => { const r = d / 2, cx = x + r, cy = y - r; return near.every(o => Math.hypot(Math.max(o.left - cx, 0, cx - o.right), Math.max(o.top - cy, 0, cy - o.bottom)) >= r + DIAL_AIR); };
  // (it stays as it is while it fits and would not get much larger: a card a line longer does not set it breathing)
  let d = Math.min(DIAL_MAX, Math.max(DIAL_MIN + 24, Math.floor(b.height * .46)));
  while (d >= DIAL_MIN && !clear(d)) d -= 6;
  if (d < DIAL_MIN) return 0;
  return DIAL.d > 0 ? (d - DIAL.d < 24 && d >= DIAL.d ? DIAL.d : d) : DIAL.d === 0 && d < DIAL_MIN + 18 ? 0 : d;
}
function mcDesk() {
  const line = $('#dkLine');
  let el = $('#mcDial');
  if (!mcOnDesk() || !line || !MC.j) { if (el) el.remove(); if (DIAL.seen) DIAL.seen.disconnect(); DIAL.on = []; DIAL.d = -1; return; }
  const home = line.parentNode;
  if (!el) { el = document.createElement('button'); el.id = 'mcDial'; el.type = 'button'; el.dataset.dkCard = 'figures'; home.appendChild(el); DIAL.d = -1; delete sig['mc-dial']; delete sig['mc-dial-v']; }
  // (what makes room or takes it: a card that grows, a pile that comes or goes, the window; and the piles moved sideways, below)
  const on = [...document.querySelectorAll('#dkSurf, #dkSurf > .dk-pile, #dkDock')];
  if (window.ResizeObserver && (on.length !== DIAL.on.length || on.some((e, i) => e !== DIAL.on[i]))) {
    if (!DIAL.seen) DIAL.seen = new ResizeObserver(() => mcDialDraw());
    DIAL.seen.disconnect(); DIAL.on = on; for (const e of on) DIAL.seen.observe(e);
  }
  mcDialDraw(el);
}
function mcDialDraw(el = $('#mcDial')) {
  if (!el || !MC.j) return;
  const home = el.parentNode, now = new Date(), j = MC.j;
  const rows = [['mem', tt('内存', 'Memory'), mcMemShare(j), mcLv(j.mem.level)], ['cpu', tt('处理器', 'Processor'), mcCpuKnown(j) ? j.cpu.share : null, 0], ['disk', tt('磁盘', 'Disk'), mcDiskShare(j), mcLv(j.disk.level)]];
  if (!DK.drag || DIAL.d < 0) DIAL.d = mcDialRoom(home);  // (while a card is in the hand it stays as it is)
  const d = DIAL.d, w = d ? 0 : Math.round(Math.max(104, Math.min(168, (home.clientWidth - 776) / 2 - 44))), day = tt(`${now.getMonth() + 1} 月 ${now.getDate()} 日`, `${['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'][now.getMonth()]} ${now.getDate()}`);
  if (draw('mc-dial', [d, w, day, dkStill(), LANG], () => {
    el.className = `mc-dial${d ? ' whole' : ''}`; el.style.width = el.style.height = d ? `${d}px` : '';
    const names = rows.map(r => [r[0], r[0] === 'cpu' && LANG === 'en' ? 'CPU' : r[1]]);
    el.innerHTML = d ? mcWatchSvg(d, names, day) : mcThreeSvg(w, names);
    DIAL.min = -1; delete sig['mc-dial-v'];
  })) mcHands(true);
  draw('mc-dial-v', [rows.map(r => [r[2] === null ? null : mcPct(r[2]), r[2] === null ? 0 : Math.round(r[2] * 200), r[3]]), LANG, mcTight()], () => {
    const say = mcTight() || tt('这台机器现在的内存、处理器和磁盘，按一下看详细', 'This machine’s memory, processor and disk now; press for more');
    el.title = say; el.setAttribute('aria-label', `${rows.map(r => `${r[1]} ${r[2] === null ? tt('还没有读数', 'not known yet') : mcPct(r[2])}`).join(tt('，', ', '))}. ${say}`);
    for (const [k, , v, lv] of rows) {  // (the processor's share is not known at the first look)
      const g = el.querySelector('.k-' + k), nd = g.querySelector('.nd'), pc = g.querySelector('.pc');
      g.setAttribute('class', `mc-k k-${k}${lv ? ' hot' : ''}${v === null ? ' none' : ''}`);
      g.querySelector('.n').textContent = v === null ? '…' : String(Math.round(Math.max(0, Math.min(1, v)) * 100));
      g.querySelector('.va').style.strokeDasharray = `${mcR(100 * Math.max(.004, Math.min(1, v || 0)))} 200`;
      if (nd) nd.style.transform = `rotate(${mcTurn(v || 0)}deg)`;
      if (pc) pc.textContent = v === null ? '' : '%';
    }
  });
}
// (the hands, once a second. The second hand goes on by one, as a watch's does, where that is right within a third of a
// second: the clock that calls this does not come at the very second, and a little early or late must neither hold the
// hand nor have it leap. Else it is set. All three tell one time. No second hand for one who asked for less motion)
function mcHands(set) {
  const el = $('#mcDial');
  if (!el || DIAL.d <= 0) return;
  const t = Date.now() / 1000, off = t - DIAL.sec - 1, sec = !set && off > -.3 && off < 1.3 ? DIAL.sec + 1 : Math.floor(t), now = new Date(sec * 1000), hand = el.querySelector('.hands .s'), min = now.getHours() * 60 + now.getMinutes();
  DIAL.sec = sec;
  if (hand) hand.style.transform = `rotate(${(sec % 60) * 6}deg)`;
  if (min === DIAL.min) return;
  DIAL.min = min;
  el.querySelector('.hands .h').style.transform = `rotate(${min % 720 / 2}deg)`; el.querySelector('.hands .m').style.transform = `rotate(${min % 60 * 6}deg)`;
}
setInterval(() => { if (!document.hidden) mcHands(false); }, 1000);
document.addEventListener('scroll', e => { if (e.target && e.target.id === 'dkSurf') mcDialDraw(); }, { capture: true, passive: true });
matchMedia('(prefers-reduced-motion: reduce)').addEventListener('change', () => { if (S) render(); });

// ---------- the figures: in the row on 总览 and on 「统计」, and on the desk's card ----------
// (a day's line in little, for the card: of its own span, broken where nothing was read)
function mcSmall(v, lo, hi) {
  const P = mcPoints();
  if (P.length < 3) return '';
  const a = P[0][0], b = P[P.length - 1][0], x = p => ((p[0] - a) / (b - a || 1) * 100).toFixed(1), y = n => (23 - (n - lo) / (hi - lo || 1) * 22).toFixed(1);
  let d = '', cut = true;
  for (const p of P) { cut = cut || p[5]; const n = v(p); if (typeof n !== 'number') continue; d += `${cut ? 'M' : 'L'}${x(p)} ${y(n)}${cut ? 'h.01' : ''}`; cut = false; }
  return `<svg class="mc-l" viewBox="0 0 100 24" preserveAspectRatio="none" aria-hidden="true"><path d="${d}"/></svg>`;
}
function mcFigs() {
  const j = MC.j, left = mcPoints().map(p => p[4]), lo = left.length ? Math.min(...left) : 0, hi = left.length ? Math.max(...left) : 0, half = Math.max((hi - lo) * .65, 5e9), mid = (lo + hi) / 2;
  const fig = (k, zh, en, value, sub, lv, pic) => ({ k, name: tt(zh, en), value: `<b>${value}</b>`, sub, word: lv ? tt(...MC_WORD[k][lv]) : '', lv, pic });
  if (!j) return [['mem', '内存', 'Memory'], ['cpu', '处理器', 'Processor'], ['disk', '磁盘可用', 'Disk free']].map(([k, zh, en]) => fig(k, zh, en, '–', '', 0));
  return [fig('mem', '内存', 'Memory', mcPct(mcMemShare(j)), tt(`${mcMem(j.mem.used)}，共 ${mcMem(j.mem.total)}`, `${mcMem(j.mem.used)} of ${mcMem(j.mem.total)}`), mcLv(j.mem.level), () => mcSmall(p => p[3], 0, j.mem.total)),
    fig('cpu', '处理器', 'Processor', mcCpuKnown(j) ? mcPct(j.cpu.share) : '…', tt(`${mcNum(j.cpu.cores)} 核加在一起`, `over ${mcNum(j.cpu.cores)} cores`), 0, () => mcSmall(p => p[1], 0, 1)),
    fig('disk', '磁盘可用', 'Disk free', mcDisk(j.disk.left), tt(`共 ${mcDisk(j.disk.total)}，用了 ${mcPct(mcDiskShare(j))}`, `of ${mcDisk(j.disk.total)}, ${mcPct(mcDiskShare(j))} used`), mcLv(j.disk.level), () => mcSmall(p => p[4], Math.max(0, mid - half), mid + half))];
}
// (the card's thread: who holds the most memory, sessions and other programs in one list)
const MC_TOP = 8;
function mcTop() {
  if (!MC.who) return `<div id="mcTop"><p class="mc-foot">${tt('正在数各个程序……', 'Counting the programs…')}</p></div>`;
  const { ses, others } = mcNamed(), all = ses.filter(x => x.n).concat(others).sort((a, b) => b.mem - a.mem).slice(0, MC_TOP), most = Math.max(1, ...all.map(x => x.mem));
  return `<div class="mc-top" id="mcTop"><p class="h" aria-hidden="true"><span></span><i></i><b>${tt('内存', 'Memory')}</b><b>${tt('处理器', 'Processor')}</b></p>${all.map(x => `<p><span>${x.kind ? mark(x.kind, '', 'xs') : ''}${x.href ? `<a href="${esc(x.href)}">${esc(x.title)}</a>` : `<em title="${esc(x.title)}">${esc(x.title)}</em>`}</span><i aria-hidden="true"><i style="width:${Math.max(1, x.mem / most * 100).toFixed(1)}%"></i></i><b>${mcMem(x.mem)}</b><b>${mcCpuOf(x)}</b></p>`).join('')}</div>`;
}
DKPLUG.figs.push({ key: 'machine', at: 2, zh: '这台机器', en: 'This machine', part: 'machine', more: ['谁占得多', 'Who uses the most'],
  list: mcFigs, note: () => (MC.j ? (MC.failed ? tt('刚才没读到新的。', 'The newest could not be read.') : '') : MC.failed ? tt('读不到，稍后再试。', 'It could not be read; it is tried again shortly.') : tt('读取中……', 'Loading…')),
  say: mcTight, lv: mcWorst,
  threads: () => [{ key: 'who', head: `<b>${tt('谁占得多', 'Who uses the most')}</b><span class="t">${tt('会话和别的程序，按内存排', 'Sessions and other programs, by memory')}</span>`, body: mcTop }] });

// ---------- the settings ----------
DKPLUG.rows.machine = () => (phone() ? '' : `<div class="mc-set"><span>${tt('桌面左下角的表', 'The watch on the desk')}<small>${tt('指针走现在的时间，里面三个小表盘是内存、处理器和磁盘。关了只留三个小表盘', 'It tells the time; the small dials in it are memory, the processor and the disk. Off, only the three small dials stay')}</small></span><div class="seg">${[[true, tt('开', 'On')], [false, tt('关', 'Off')]].map(([k, l]) => `<button type="button" data-mc-dial="${k ? 1 : 0}" class="${mcDialWanted() === k ? 'on' : ''}" aria-pressed="${mcDialWanted() === k}">${l}</button>`).join('')}</div></div>`);
document.addEventListener('click', e => {
  const q = s => e.target.closest && e.target.closest(s);
  let el;
  if ((el = q('[data-mc-more]'))) { const k = el.dataset.mcMore; if (!MC.more.delete(k)) MC.more.add(k); render(); }
  else if ((el = q('[data-mc-dial]'))) { store.set('deck.dial', el.dataset.mcDial === '1'); drawSettings(); render(); }
});

if (S) render();
dkPlugged();
mcLoad();
