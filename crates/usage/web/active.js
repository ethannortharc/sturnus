// Sturnus: how much of the day the agents work (the built-in plugin `usage`, crates/usage): the panel 「活动」 on 总览 and
// on 「统计」 (through DKPLUG.parts, desk.js's dkPlugParts), and today's figures in the row over it and on the desk's card
// (DKPLUG.figs, figures.js), all drawn from GET /api/usage?active=1&by=&agent=&of=. The panel, by day or by week, of all
// agents together or of one:
//
// - the day chosen (today at first): a dial of its 24 hours (of a week: its seven days) shaded by how many sessions
//   were at work, the index in its middle (of the time that has passed, the per cent in which at least one was at
//   work), and beside it the hours at work, the hours in all, the longest stretch, the free time, the person's words
//   and the sessions. Under them the person beside the agents: their time and the agents', the one to the other, and
//   how much of the work went on with them there and how much without;
// - a row a day: its strip, on one axis with the others, and its figures in columns. Pressing a row chooses it. Under
//   them which hours are usually at work and which usually free (all agents together, by day);
// - where its hours went: by project, pulled open: its sessions; the person's time beside the agents', and what the
//   tokens used would cost by the API (an estimate at the list price: `spend`; the same figure by day and in all);
//
// The agents are blue, the person is one thin line in ink: around the dial, under a strip, under a project's bar.
//
// - which hours are usually free, with the way to 「定时」; and what will be left of the week's allowance at this pace.
//
// Asked for every minute while one of these is before the person (every ten seconds while the deck still reads the agents'
// files for the first time), not at all while the tab is hidden, and after a failure only after a pause (30 seconds,
// doubling, at most 10 minutes) or when the person presses something. What there was stays, paler, until what was
// asked for is there; if that cannot be read, figures of another agent, or of days for weeks, do not stand for it.
// What went on in a piece of a strip or of the dial is said under the pointer, at a touch, and by the arrow keys on the
// dial. Moments are shown as the deck gives them by the clock of its own machine, whose days these are. Every name the
// deck sends is escaped before it is drawn.

'use strict';

const AC = {
  // (what is asked for: by day or by week, all agents (``) or one, the row chosen (``: the newest))
  by: store.get('deck.active.by', 'day') === 'week' ? 'week' : 'day', agent: '', of: '',
  // (the answers by what was asked, a few of them; the one drawn last; how many there have been)
  got: new Map(), last: null, n: 0, busy: '',
  // (what could not be read, by what was asked: how often in a row, and when last)
  bad: new Map(),
  // (how often the counts were cleared since: what was asked for before is not drawn)
  gen: 0,
  // (what the person opened: the older rows, the further projects, projects with their sessions, how it is counted)
  all: false, more: false, open: new Set(), how: false,
  // (the piece of the dial the arrow keys are on; null: none yet)
  eye: null,
  // (what was drawn with its entrance last, so that it comes in once and not at every drawing)
  came: '', cameBy: '' };
const AC_EVERY = 60000, AC_BEHIND = 9000, AC_RETRY = 30000, AC_RETRY_MOST = 600000, AC_KEEP = 24, AC_PROJECTS = 6;
// (how many rows before the rest is pulled open: about as many as stand beside the day chosen; a phone has less room)
const acMost = () => (phone() ? 7 : 10);

// (what today's figures are drawn from, whatever the panel is set to; and whether the panel, or they, are shown)
const AC_TODAY = 'by=day&agent=&of=';
const acOn = () => route.name === 'over' || fgShows('active'), acSeen = () => fgRowOn() || fgCardOn();
const acAsk = () => `by=${AC.by}&agent=${encodeURIComponent(AC.agent)}&of=${encodeURIComponent(AC.of)}`;
const acPause = n => Math.min(AC_RETRY_MOST, AC_RETRY * 2 ** Math.min(10, n - 1));
const acBad = (ask = acAsk()) => AC.bad.has(ask) && AC.busy !== ask;
const acMeasure = ask => ask.slice(0, ask.indexOf('&of='));
const acFresh = (had, now) => !!had && Math.abs(now - had.at) < (had.j.read && had.j.read.behind ? AC_BEHIND : AC_EVERY);
// (the last asking failed, and what is drawn is no longer of now)
const acStale = (ask = acAsk()) => AC.bad.has(ask) && !acFresh(acHeld(ask), Date.now());
// (the days are the same for every asking by one measure, which differ in whose projects are listed: J, the newest, gives
// them to OLD, so that two places never have two todays. OLD keeps its projects while their day comes to what it came to
// then; else they are read again when they are shown)
const acSums = (j, key) => { const r = acList(j.rows).find(x => x.key === key); return r ? JSON.stringify([r.total, r.person, r.words, r.sessions, r.spent]) : ''; };
const acTake = (old, j) => ({ ...j, open: old.open && acSums(old, old.open.key) === acSums(j, old.open.key) ? old.open : null });
// (an answer by the same measure as ASK that is of now, or, when none is, any there is)
const acHeld = ask => { const all = [...AC.got].filter(([k]) => acMeasure(k) === acMeasure(ask)).map(x => x[1]); return all.find(had => acFresh(had, Date.now())) || AC.got.get(ask) || all[0] || null; };
async function acLoad(force, ask = acAsk()) {
  if (AC.busy || document.hidden) return;
  const now = Date.now(), gen = AC.gen, bad = AC.bad.get(ask);
  if (!force && (bad ? Math.abs(now - bad.at) < acPause(bad.n) : acFresh(AC.got.get(ask), now))) return;
  AC.busy = ask;
  let j = null;
  try { j = await dkGet(`/api/usage?active=1&${ask}`, 30); } catch {}
  if (gen !== AC.gen) return;
  AC.busy = '';
  if (j && j.ok && Array.isArray(j.rows)) {
    AC.got.delete(ask);
    AC.got.set(ask, { j, at: Date.now() });
    for (const k of [...AC.got.keys()].slice(0, -AC_KEEP)) AC.got.delete(k);
    for (const [k, had] of AC.got) if (k !== ask && acMeasure(k) === acMeasure(ask)) { had.j = acTake(had.j, j); if (!had.j.open) had.at = 0; }
    if (AC.last && AC.last.by === j.by && AC.last.agent === j.agent) AC.last = acTake(AC.last, j);
    AC.bad.delete(ask); AC.n += 1;
  } else AC.bad.set(ask, { n: ((bad || {}).n || 0) + 1, at: Date.now() });
  if (S && acSeen()) render();
  if (acOn() && acAsk() !== ask) acLoad();  // (the person went on meanwhile)
}
// (the person cleared the counts (usage.js): nothing from before is drawn again)
function acForget() {
  AC.gen += 1; AC.got.clear(); AC.last = null; AC.busy = ''; AC.bad.clear(); AC.of = ''; AC.eye = null; AC.open.clear();
  if (S && acSeen()) render();
  if (acOn()) acLoad(true);
}
// (what there is to draw: the answer to what is asked for; until it is there the one drawn last, said to be so)
function acNow() {
  const had = AC.got.get(acAsk());
  if (had) AC.last = had.j;
  return { j: AC.last, own: !!had };
}

// ---------- numbers, times and names ----------
const acN = v => (typeof v === 'number' && isFinite(v) && v > 0 ? v : 0);
const acList = v => (Array.isArray(v) ? v.filter(x => x && typeof x === 'object') : []);
const acText = v => (typeof v === 'string' ? v : '');
// (halves up, here and in what `amail usage active` prints; under three minutes are not nothing)
const acTenth = v => (Math.round(v * 10) / 10).toFixed(1);
const acH = s => (acN(s) && acN(s) < 180 ? '&lt;0.1' : acTenth(acN(s) / 3600));
// (a length: minutes under an hour, else hours to the tenth; a few seconds are not nothing)
function acDur(s, html) {
  const m = Math.round(acN(s) / 60), [n, u] = m < 60 ? [m || !acN(s) ? m : tt('不到 1', 'under 1'), tt('分钟', 'min')] : [acTenth(acN(s) / 3600).replace(/\.0$/, ''), tt('小时', 'h')];
  return html ? `<b>${n}</b><u>${u}</u>` : `${n} ${u}`;
}
const acPct = (a, b) => (acN(b) ? Math.min(100, Math.round(acN(a) * 100 / b)) : 0);
const acPassed = r => Math.max(0, acN(r.until) - acN(r.since));
// (how long a stretch is; of none, nothing)
const acLen = t => (t ? Math.max(0, acN(t.to) - acN(t.from)) : 0);
const acWd = i => tt('周' + '一二三四五六日'[i], ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun'][i]);
// (a day by its key, `2026-03-10`: only its date is meant, so no zone comes into it)
function acDate(key, plus = 0) {
  const m = /^(\d{4})-(\d\d)-(\d\d)/.exec(acText(key));
  return m ? new Date(+m[1], +m[2] - 1, +m[3] + plus, 12) : null;
}
const acDays = (a, b) => Math.round((a - b) / 86400000);
const acMd = d => tt(`${d.getMonth() + 1}月${d.getDate()}日`, d.toLocaleDateString('en', { month: 'short', day: 'numeric' }));
const acShort = d => `${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;
const acWeekday = d => acWd((d.getDay() + 6) % 7);
// (a moment by the deck's clock, `2026-03-10 07:49`, as one says it on the day of CLOCK)
function acWhen(text, clock) {
  const d = acDate(text), now = acDate(clock), hm = acText(text).slice(11, 16);
  if (!d || !now) return hm;
  const n = acDays(now, d);
  return n === 0 ? hm : n === 1 ? tt(`昨天 ${hm}`, `yesterday ${hm}`) : n === -1 ? tt(`明天 ${hm}`, `tomorrow ${hm}`) : `${n < 0 && n > -7 ? acWeekday(d) : acMd(d)} ${hm}`;
}
// (a stretch within the row it is told of: of a day the hours, `24:00` for its end; of a week with their days. One that
// is over within its minute is told by that minute)
function acFromTo(t, day) {
  if (!t) return '';
  const a = acText(t.begins), b = acText(t.ends), hm = x => x.slice(11, 16), wd = x => { const d = acDate(x); return d ? acWeekday(d) + ' ' : ''; };
  const end = b.slice(0, 10) !== a.slice(0, 10) && hm(b) === '00:00' ? '24:00' : hm(b);
  if (a === b) return `${day ? '' : wd(a)}${hm(a)}`;
  return day ? `${hm(a)}–${end}` : `${wd(a)}${hm(a)}–${b.slice(0, 10) !== a.slice(0, 10) ? wd(b) : ''}${hm(b)}`;
}
// (a row's name: today, yesterday, else its date; a week by how long ago it began)
function acName(j, r, long) {
  const d = acDate(r.key), now = acDate(j.clock);
  if (!d || !now) return ['', ''];
  if (j.by === 'week') {
    const n = Math.floor(acDays(now, d) / 7), to = acDate(r.key, 6), span = long ? `${acMd(d)} – ${acMd(to)}` : tt(`${acShort(d)} 起`, n < 2 ? acShort(d) : `from ${acShort(d)}`);
    return n === 0 ? [tt('这周', 'This week'), span] : n === 1 ? [tt('上周', 'Last week'), span] : [span, ''];
  }
  const n = acDays(now, d), wd = acWeekday(d);
  if (long) return n === 0 ? [tt('今天', 'Today'), `${acMd(d)} ${wd}`] : n === 1 ? [tt('昨天', 'Yesterday'), `${acMd(d)} ${wd}`] : [acMd(d), wd];
  return n === 0 ? [tt('今天', 'Today'), wd] : n === 1 ? [tt('昨天', 'Yesterday'), wd] : [acShort(d), wd];
}
const acAgent = a => (FULL[a] || acText(a));
// (what the tokens of a row, a project or a session would cost by the API: nothing used is a dash, a model without a
// price is said to have none and never drawn as $0.00, and a star says that a part of the figure is missing. From a
// thousand dollars on without cents, from ten on without them where there is little room)
const acSpent = x => (x && x.spent && typeof x.spent === 'object' && !Array.isArray(x.spent) ? x.spent : null);
const acUsd = (v, short) => (v > 0 && v < .01 ? '&lt;$0.01' : '$' + (v >= (short ? 10 : 1000) ? Math.round(v).toLocaleString('en') : v.toFixed(2)));
const acStar = s => (s.unpriced === true ? `<sup title="${tt('其中有的模型没有价格，没算进这个数', 'Part of it has no price and is not in this figure')}">*</sup>` : '');
function acCost(x, short) {
  const s = acSpent(x);
  if (!s) return '–';
  if (typeof s.cost !== 'number' || !isFinite(s.cost)) return `<span class="ac-un" title="${tt('这个模型没有价格', 'This model has no price')}">${tt('无价格', 'no price')}</span>`;
  return acUsd(Math.max(0, s.cost), short) + acStar(s);
}
// (tokens short: 950, 12k, 1.2M, 3.4B; and the share of what was sent that came from the cache)
const acTok = v => { const n = acN(v), at = (d, u) => (n / d < 10 ? (n / d).toFixed(1) : String(Math.round(n / d))) + u; return n < 1e3 ? String(Math.round(n)) : n < 1e6 ? at(1e3, 'k') : n < 1e9 ? at(1e6, 'M') : (n / 1e9).toFixed(1) + 'B'; };
const acHit = s => (typeof s.hit === 'number' && isFinite(s.hit) ? tt(`缓存命中 ${Math.round(s.hit * 100)}%`, `${Math.round(s.hit * 100)}% from the cache`) : '');
const acUsed = s => [`${acTok(s.tokens)} token`, acHit(s)].filter(Boolean).join(tt('，', ', '));
// (the agents' hours to one of the person's; of nobody there, or nobody at work, nothing)
function acRatio(x) {
  const you = acN(x.person), v = you ? acN(x.total) / you : 0;
  return !v ? '' : v < .05 ? '&lt;0.1' : v < 19.95 ? acTenth(v) : String(Math.round(v));
}

// ---------- a strip: the hours by how many sessions were at work ----------
// (one hue in four steps: one session, two or three, four or five, more; paler where work filled less than half of the
// piece; the track where nobody worked (or no more than a moment); nothing at all for what has not come yet or lies
// before the record)
const acShade = v => (typeof v !== 'number' ? 'transparent' : v < .02 ? 'var(--ac-0)' : v < .5 ? 'var(--ac-h)' : v < 1.5 ? 'var(--ac-1)' : v < 3.5 ? 'var(--ac-2)' : v < 5.5 ? 'var(--ac-3)' : 'var(--ac-4)');
// (the stops of a gradient over the whole of it, a straight one or one around: neighbours of one shade are one piece;
// the piece that is going on now ends at HAND, not at its end that has not come)
function acStops(cells, shade = acShade, hand = null) {
  const out = [], n = cells.length, last = hand !== null && hand < 1 && n && typeof cells[n - 1] === 'number', at = i => +(100 * (hand !== null && (i < n ? typeof cells[i] !== 'number' : last) ? Math.min(i / n, hand) : i / n)).toFixed(3);
  for (let i = 0, from = 0; i < n; i++) if (i + 1 === n || shade(cells[i + 1]) !== shade(cells[from])) { out.push(`${shade(cells[from])} ${at(from)}% ${at(i + 1)}%`); from = i + 1; }
  if (last) out.push(`transparent ${at(n)}% 100%`);
  return out.length ? out.join(', ') : 'transparent 0% 100%';
}
const acCells = r => (Array.isArray(r.cells) ? r.cells : []);
// (the person's line over the same pieces: paler where they were there for less than half of one)
const acInk = part => (part < .02 ? 'transparent' : part < .5 ? 'var(--ac-you-h)' : 'var(--ac-you)');
// (of what has passed of the piece, as the agents' shade is)
const acThere = (j, r) => { const passed = Array.isArray(r.passed) ? r.passed : []; return (Array.isArray(r.there) ? r.there : []).map((v, i) => (typeof v === 'number' ? acN(v) / (acN(passed[i]) || (j.by === 'week' ? 3600 : 900)) : null)); };
const acLine = (j, r, hand) => acStops(acThere(j, r), v => (typeof v === 'number' ? acInk(v) : 'transparent'), hand);
// (how far into the row the deck's clock is, 0 to 1; of a row that is over, none)
function acHand(j, r) {
  const d = acDate(r.key), now = acDate(j.clock), m = /(\d\d):(\d\d)$/.exec(acText(j.clock));
  if (!d || !now || !m) return null;
  const days = j.by === 'week' ? 7 : 1, n = acDays(now, d);
  return n < 0 || n >= days ? null : (n + (+m[1] * 60 + +m[2]) / 1440) / days;
}
// (what the piece at AT, 0 to 1, of a row says: when it is, how long somebody was at work in it, and how many; and how
// long the person was there)
function acSay(j, r, at) {
  const cells = acCells(r), i = Math.min(cells.length - 1, Math.max(0, Math.floor(at * cells.length))), v = cells[i], p = n => String(n).padStart(2, '0');
  if (i < 0) return null;
  const week = j.by === 'week', mins = week ? 60 : 15, m = week ? i % 24 * 60 : i * 15, hm = x => `${p(Math.floor(x / 60))}:${p(x % 60)}`;
  const when = `${week ? acWd(Math.floor(i / 24)) + ' ' : ''}${hm(m)}–${hm(m + mins)}`, hand = acHand(j, r);
  if (typeof v !== 'number') return [when, hand !== null && i >= Math.floor(hand * cells.length) ? tt('还没到', 'Not come yet') : tt('没有记录', 'Not recorded')];
  const worked = acN((Array.isArray(r.worked) ? r.worked : [])[i]), n = Math.round(worked / 60), many = +v.toFixed(1), you = acN((Array.isArray(r.there) ? r.there : [])[i]), there = !you ? '' : you < 30 ? tt('；你在，不到 1 分钟', '; you were there under a minute') : tt(`；你在 ${Math.round(you / 60)} 分钟`, `; you were there ${Math.round(you / 60)} min`);
  if (!worked) return [when, tt('没有 agent 在干活', 'No agent at work') + there];
  return [when, (n ? tt(`干活 ${n} 分钟`, `${n} min of work`) : tt('干活不到 1 分钟', 'under a minute of work')) + (many > 1 ? tt(`，平均 ${many} 个会话`, `, ${many} sessions on average`) : '') + there];
}
// (where the arrow keys begin on the dial: the piece that goes on now, of a row that is over its first)
const acEye = (j, r) => { const n = acCells(r).length, hand = acHand(j, r); return Math.max(0, Math.min(n - 1, AC.eye !== null ? AC.eye : hand === null ? 0 : Math.floor(hand * n))); };

// ---------- the day chosen: the dial and the figures ----------
const acPt = (at, r) => { const a = at * 2 * Math.PI; return [(110 + r * Math.sin(a)).toFixed(2), (110 - r * Math.cos(a)).toFixed(2)]; };
function acDial(j, r, usual) {
  const week = j.by === 'week', n = week ? 7 : 24, index = acPct(r.covered, acPassed(r)), hand = acHand(j, r);
  const line = (at, a, b, c) => { const [x, y] = acPt(at, a), [u, v] = acPt(at, b); return `<path class="${c}" d="M${x} ${y}L${u} ${v}"/>`; };
  const word = (at, d, t) => { const [x, y] = acPt(at, d); return `<text x="${x}" y="${y}">${t}</text>`; };
  const ticks = Array.from({ length: n }, (_, i) => line(i / n, 77, week || i % 6 === 0 ? 71 : 74, week || i % 6 === 0 ? 'm' : 't')).join('');
  const words = week ? Array.from({ length: 7 }, (_, i) => word((i + .5) / 7, 66, tt('一二三四五六日'[i], 'MTWTFSS'[i]))).join('') : [0, 6, 12, 18].map(h => word(h / 24, 62, h)).join('');
  const now = hand === null ? '' : line(hand, 79, 105, 'hand') + (([x, y]) => `<circle class="pin" cx="${x}" cy="${y}" r="3.4"/>`)(acPt(hand, 105));
  const cells = acCells(r).length, eye = acEye(j, r), at = cells ? (eye + .5) / cells : 0, [ex, ey] = acPt(at, 92), piece = cells ? acSay(j, r, at) : null;
  const say = tt(`活跃指数 ${index}：过去的 ${acDur(acPassed(r))}里，有 agent 在干活的时间是 ${acDur(r.covered)}`, `Activity index ${index}: at least one agent was at work for ${acDur(r.covered)} of the ${acDur(acPassed(r))} that have passed`);
  return `<div class="ac-dial${week ? ' week' : ''}" role="slider" tabindex="0" data-ac-dial aria-label="${esc(say)}" aria-valuemin="0" aria-valuemax="${Math.max(0, cells - 1)}" aria-valuenow="${eye}" aria-valuetext="${piece ? esc(piece.join(tt('，', ', '))) : ''}">
      <span class="ring" data-ac-cells="${esc(r.key)}" data-ac-round style="background:conic-gradient(${acStops(acCells(r), acShade, hand)})"></span>
      <span class="me" style="background:conic-gradient(${acLine(j, r, hand)})"></span>
      <svg viewBox="0 0 220 220" aria-hidden="true">${ticks}${words}${now}<circle class="eye" cx="${ex}" cy="${ey}" r="5"/></svg>
      <span class="mid" aria-hidden="true"><b>${index}</b><span>${tt('活跃指数', 'Activity index')}</span>${usual === null ? '' : `<i>${tt(`平时 ${usual}`, `usually ${usual}`)}</i>`}</span>
    </div>`;
}
// (what index is usual: the one of the row 「平时」 where there is one, so that the word means one figure on the page;
// else that of the whole rows on average, whichever is chosen; of too few, nothing)
const acUsualPct = u => acPct(u.covered, acN(u.covered) + acN(u.free));
function acUsual(j, rows) {
  if (j.by !== 'week' && j.usual && typeof j.usual === 'object') return acUsualPct(j.usual);
  const whole = rows.filter(x => acPassed(x) > 0 && acN(x.until) >= acN(x.to) && !x.begins);
  return whole.length < (j.by === 'week' ? 2 : 3) ? null : acPct(whole.reduce((n, x) => n + acN(x.covered), 0), whole.reduce((n, x) => n + acPassed(x), 0));
}
function acFigures(j, r, newest) {
  const week = j.by === 'week', passed = acPassed(r), covered = acN(r.covered), total = acN(r.total), words = acN(r.words), spent = acSpent(r), run = newest ? j.run : null;
  const over = acN(r.until) >= acN(r.to), fig = (name, value, note) => `<div><dt>${name}</dt><dd>${value}<span>${note}</span></dd></div>`;
  // (the stretch that goes on now: whole, when it began before this row does)
  const since = run && acN(run.from) < acN(r.from) ? tt(`从${acWhen(run.begins, j.clock)} 起没停过，共 ${acDur(acLen(run))}`, `without a stop since ${acWhen(run.begins, j.clock)}: ${acDur(acLen(run))}`) : '';
  return `<dl class="ac-figs">
      ${fig(tt('在干活', 'At work'), acDur(covered, true), week ? tt(`平均每天 ${acDur(passed ? covered * 86400 / passed : 0)}`, `${acDur(passed ? covered * 86400 / passed : 0)} a day on average`) : over ? tt(`一天 ${acDur(passed)}`, `of ${acDur(passed)}`) : tt(`今天过了 ${acDur(passed)}`, `of ${acDur(passed)} so far`))}
      ${fig(tt('累计工时', 'Hours in all'), acDur(total, true), covered ? tt(`平均同时 ${(total / covered).toFixed(1)} 个，最多 ${acN(r.most)} 个`, `${(total / covered).toFixed(1)} at once on average, ${acN(r.most)} at most`) : tt('没有会话在干活', 'No session at work'))}
      ${fig(tt('最长连续', 'Longest stretch'), acDur(acLen(r.longest), true), esc(since || acFromTo(r.longest, !week)))}
      ${j.read && j.read.behind ? fig(tt('空着', 'Free'), '<b>–</b>', tt('还没读完', 'Not all read yet')) : fig(tt('空着', 'Free'), acDur(passed - covered, true), r.free ? tt(`最长一段 ${esc(acFromTo(r.free, !week))}`, `longest ${esc(acFromTo(r.free, !week))}`) : passed ? tt('一直在干活', 'At work throughout') : tt('还没读到', 'Not read yet'))}
      ${fig(tt('你说的话', 'Your words'), `<b>${words}</b><u>${tt('句', '')}</u>`, words && total ? tt(`平均一句换来 ${acDur(total / words)}工时`, `${acDur(total / words)} of work to each`) : words ? '' : tt('没说过话', 'None said'))}
      ${fig(tt('会话', 'Sessions'), `<b>${acN(r.sessions)}</b><u>${tt('个', '')}</u>`, acN(r.subs) ? tt(`子 agent 另做了 ${acDur(r.subs)}`, `their sub-agents did ${acDur(r.subs)} more`) : tt('没用子 agent', 'No sub-agents'))}
      ${fig(tt('按 API 价格', 'At API prices'), `<b>${acCost(r)}</b>`, j.spend_behind ? (spent ? tt('用量还没读完，会再涨', 'Not all read yet: it will grow') : tt('用量还没读完', 'Not all read yet')) : !spent ? tt('没用 token', 'No tokens used') : typeof spent.cost === 'number' && total >= 360 ? tt(`平均每小时工时 ${acUsd(spent.cost * 3600 / total)}${acStar(spent)}`, `${acUsd(spent.cost * 3600 / total)}${acStar(spent)} an hour of work`) : tt('估算，不是账单', 'An estimate, no bill'))}
      ${fig(tt('用掉的 token', 'Tokens used'), `<b>${spent ? acTok(spent.tokens) : '–'}</b>`, spent ? acHit(spent) : '')}
    </dl>`;
}

// ---------- the person beside the agents ----------
// (their time and the agents' on one scale, the one to the other; and of the hours at work those they were there in. Of
// one agent: the time they gave to its sessions)
function acYou(j, r) {
  const you = acN(r.person), total = acN(r.total), words = acN(r.words), covered = acN(r.covered), both = Math.min(covered, acN(r.both)), alone = covered - both, most = Math.max(1, you, total), ratio = acRatio(r);
  if (!you && !total) return '';
  const one = j.agent ? esc(acAgent(j.agent)) : '', run = acLen(r.alone_longest) ? [acDur(acLen(r.alone_longest)), esc(acFromTo(r.alone_longest, j.by !== 'week'))] : null;
  const bar = (c, name, s, rough) => `<div class="${c}"><dt>${name}</dt><dd><span class="b" aria-hidden="true"><i style="width:${s ? Math.max(.6, s * 100 / most).toFixed(1) : 0}%"></i></span><b>${rough ? '<u>≈</u> ' : ''}${acDur(s)}</b></dd></div>`;
  const name = one ? tt(`你和 ${one} 的时间`, `Your time and ${one}’s`) : tt('你和 agent 的时间', 'Your time and the agents’');
  const note = ratio ? tt(`你花 1 小时，${one || 'agent'} 干 ${ratio} 小时`, `${ratio} h of ${one ? 'its' : 'theirs'} to 1 h of yours`)
    : you ? tt('没有会话在干活', 'No session at work') : words ? (one ? tt(`你跟它说了 ${words} 句`, `You said ${words} to it`) : tt(`你说了 ${words} 句`, `You said ${words}`)) : one ? tt('你没跟它说过话', 'You said nothing to it') : tt('你不在，agent 自己干的', 'They worked without you');
  const since = r.partly ? esc(acWhen(j.there_since, j.clock)) : '';
  return `<section class="ac-you" aria-label="${name}">
      <div class="r"><h4>${name}</h4><b>${ratio ? `1 : ${ratio}` : '–'}</b><span>${note}</span></div>
      <dl>${bar('me', tt('你', 'You'), you, acRough(r))}${bar('it', one || tt('agent', 'Agents'), total)}</dl>
      ${covered ? `<div class="c"><p>${tt(`在干活的 ${acDur(covered)}里`, `Of the ${acDur(covered)} at work`)}</p><span class="b" aria-hidden="true">${both ? `<i class="me" style="flex:${both}"></i>` : ''}${alone ? `<i class="it" style="flex:${alone}"></i>` : ''}</span>
        <p><span class="me">${one ? tt('你在管它', 'With you on it') : tt('你在', 'With you there')} <b>${acDur(both)}</b></span><span class="it">${one ? tt('它自己干', 'By itself') : tt('agent 自己干', 'By themselves')} <b>${acDur(alone)}</b>${tt(`，占 ${acPct(alone, covered)}%`, `, ${acPct(alone, covered)}%`)}${alone && run ? tt(`；最长一段 ${run[0]}，${run[1]}`, `; the longest stretch ${run[0]}, ${run[1]}`) : ''}</span></p></div>` : ''}
      ${since ? `<p class="q">${tt(`${since} 起才记你看页面的时间，之前只按你说的话推算，你的时间会偏少。`, `When you had the page before you is kept only since ${since}; before that your time is told from your words alone, and too low.`)}</p>` : ''}
    </section>`;
}

// ---------- a row a day ----------
function acRows(j, rows, r) {
  // (folded: the newest, and the one chosen wherever it is)
  const week = j.by === 'week', few = acMost(), shown = rows.filter((x, i) => AC.all || i < few || x === r), rest = AC.all ? rows.length - few : rows.length - shown.length;
  const axis = week ? Array.from({ length: 7 }, (_, i) => `<i class="d" style="left:${((i + .5) * 100 / 7).toFixed(2)}%">${acWd(i)}</i>`).join('') : [0, 6, 12, 18, 24].map(h => `<i${h % 24 ? '' : ` class="${h ? 'z' : 'a'}"`} style="left:${(h * 100 / 24).toFixed(2)}%">${h}</i>`).join('');
  const line = x => {
    const [name, wd] = acName(j, x), on = x === r, hand = acHand(j, x);
    return `<tr class="${on ? 'on' : ''}" data-ac-row="${esc(x.key)}">
        <th scope="row"><button type="button" data-ac-pick="${esc(x.key)}" aria-pressed="${on}"><b>${esc(name)}</b>${wd ? `<i>${esc(wd)}</i>` : ''}</button></th>
        <td class="s"><span class="ac-strip${week ? ' week' : ''}" data-ac-cells="${esc(x.key)}" style="background-image:linear-gradient(90deg, ${acStops(acCells(x), acShade, hand)})"><i class="me" style="background-image:linear-gradient(90deg, ${acLine(j, x, hand)})"></i>${hand === null ? '' : `<i class="now" style="left:${(hand * 100).toFixed(2)}%"></i>`}</span></td>
        <td class="n">${acPct(x.covered, acPassed(x))}</td><td>${acH(x.covered)}</td><td>${acH(x.total)}</td>${acPair(x)}<td>${acCost(x, true)}</td></tr>`;
  };
  const u = j.usual && Array.isArray(j.usual.hours) && j.usual.hours.length === 24 && !week ? j.usual : null;
  // (the usual day: how much of each hour somebody is at work, in grey, and a bracket under the hours usually free)
  const grey = v => `color-mix(in srgb, var(--dk-ink) ${Math.round(5 + 55 * Math.min(1, acN(v)))}%, transparent)`;
  const usual = u ? `<tr class="u"><th scope="row"><span><b>${tt('平时', 'Usually')}</b><i>${tt(`${acN(u.days)} 天平均`, `${acN(u.days)} days`)}</i></span></th>
        <td class="s"><span class="ac-strip u" data-ac-cells="usual" style="background-image:linear-gradient(90deg, ${acStops(u.hours, grey)})">${acRanges(u).map(([a, b]) => `<i class="free" style="left:${(a * 100 / 24).toFixed(2)}%;width:${((b - a) * 100 / 24).toFixed(2)}%"></i>`).join('')}</span></td>
        <td class="n">${acUsualPct(u)}</td><td>${acH(u.covered)}</td><td>${acH(u.total)}</td>${acPair(u)}<td>–</td></tr>` : '';
  const key = (c, t) => `<span><i class="${c}"></i>${t}</span>`;
  return `<div class="ov-pan ac-days"><h3>${week ? tt('每周', 'Week by week') : tt('每天', 'Day by day')}<span class="ac-unit">${tt('时长单位：小时；费用按 API 价格估算', 'Lengths in hours; cost estimated at API prices')}</span></h3>
      <table class="ac-tab${week ? ' wk' : ''}"><thead><tr><th scope="col"><span class="ac-hid">${week ? tt('周', 'Week') : tt('日期', 'Day')}</span></th><th scope="col" class="s"><span class="ac-axis" aria-hidden="true">${axis}</span><span class="ac-hid">${tt('哪些时候在干活', 'When at work')}</span></th>
        <th scope="col">${tt('指数', 'Index')}</th><th scope="col">${tt('在干活', 'At work')}</th><th scope="col">${tt('累计', 'In all')}</th><th scope="col">${tt('你', 'You')}</th><th scope="col">${tt('比例', 'Ratio')}</th><th scope="col">${tt('费用', 'Cost')}</th></tr></thead>
        <tbody>${shown.map(line).join('')}</tbody>${usual ? `<tfoot>${usual}</tfoot>` : ''}</table>
      <div class="ac-foot"><p class="ov-key ac-key">${tt('同时在干活的会话：', 'Sessions at work at once: ')}${key('c1', '1')}${key('c2', '2–3')}${key('c3', '4–5')}${key('c4', tt('6 个以上', '6 or more'))}${key('c0', tt('没有', 'none'))}${key('me', j.agent ? tt('你在管它', 'you on it') : tt('你在', 'you were there'))}${usual && acRanges(u).length ? key('fr', tt('平时空着', 'usually free')) : ''}${shown.some(acRough) || (u && acRough(u)) ? `<span>≈ ${tt('只按你说的话推算，偏少', 'told from your words alone, too low')}</span>` : ''}</p>
        ${rest > 0 ? `<button type="button" class="ov-lnk" data-ac-do="all" aria-expanded="${AC.all}">${AC.all ? tt(`只看最近 ${few} ${week ? '周' : '天'}`, `Only the last ${few}`) : tt(`再往前 ${rest} ${week ? '周' : '天'}`, `${rest} more ${week ? 'weeks' : 'days'}`)}</button>` : ''}</div></div>`;
}
// (the person's hours of a row, told from their words alone where a mark says so; and the agents' to one of them)
const acRough = x => !!x.partly;
const acPair = x => `<td>${acRough(x) ? '<u>≈</u>' : ''}${acH(x.person)}</td><td>${acRatio(x) ? `1:${acRatio(x)}` : '–'}</td>`;
// (the usually free hours as [from, to] within one day: one over midnight is two pieces)
function acRanges(u) {
  const h = v => (Number.isInteger(v) && v >= 0 && v <= 24 ? v : 0);
  return (Array.isArray(u && u.ranges) ? u.ranges : []).filter(x => Array.isArray(x) && x.length === 2).map(([a, b]) => [h(a), h(b)]).flatMap(([a, b]) => (a < b ? [[a, b]] : [[a, 24], [0, b]])).filter(([a, b]) => b > a);
}

// ---------- where the hours went ----------
// (the person's time on a project or a session: a moment is said to be one, and only none is a dash)
const acMine = x => (acN(x.person) ? acDur(x.person) : '–');
// (and the agents': one they spoke to may have done no work then)
const acTheirs = x => (acN(x.secs) ? acDur(x.secs) : '–');
// (each with whose it is, for who hears the page: the heads over the two columns are for the eye)
const acTwo = x => `<b><span class="ac-hid">${tt('agent', 'Agents')} </span>${acTheirs(x)}</b><b class="y"><span class="ac-hid">${tt('你', 'You')} </span>${acMine(x)}</b><b class="c"><span class="ac-hid">${tt('费用', 'Cost')} </span>${acCost(x)}</b>`;
function acWhere(j, r) {
  const o = j.open && j.open.key === r.key ? j.open : null, list = o ? acList(o.projects) : [], both = !j.agent && acList(j.agents).length > 1;
  // (one scale for both of a project's bars; the hours of the whole row, as its figures have them)
  const most = Math.max(1, ...list.map(p => Math.max(acN(p.secs), acN(p.person)))), sum = o ? acN(r.total) : 0;
  const shown = AC.more ? list : list.slice(0, AC_PROJECTS), rest = list.slice(AC_PROJECTS), left = o && o.rest ? acN(o.rest.projects) : 0, folded = acDur(rest.reduce((n, p) => n + acN(p.secs), 0) + (left ? acN(o.rest.secs) : 0));
  const session = x => {
    const name = esc(acText(x.name) || tt('没有名字的会话', 'A session without a name')), sub = [acN(x.words) ? tt(`你说了 ${acN(x.words)} 句`, `${acN(x.words)} of your words`) : '', acLen(x.longest) ? tt(`最长连续 ${acDur(acLen(x.longest))}`, `longest stretch ${acDur(acLen(x.longest))}`) : '', acN(x.subs) ? tt(`子 agent ${acDur(x.subs)}`, `sub-agents ${acDur(x.subs)}`) : '', acSpent(x) ? `${acTok(acSpent(x).tokens)} token` : ''].filter(Boolean).join(tt('，', ', '));
    return `<li>${both ? mark(x.agent, '', 'sm') : ''}<span class="t">${x.kept ? `<a href="${esc(dkK(x.kept))}">${name}</a>` : `<span>${name}</span>`}${sub ? `<i>${sub}</i>` : ''}</span>${acTwo(x)}</li>`;
  };
  const project = p => {
    const key = acText(p.key), on = AC.open.has(key), ss = acList(p.list), more = acN(p.sessions) - ss.length;
    return `<li class="${on ? 'on' : ''}"><button type="button" class="p" data-ac-open="${esc(key)}" aria-expanded="${on}"><span class="chev" aria-hidden="true">${I.chev}</span><span class="t">${esc(acText(p.name) || tt('没有项目', 'No project'))}</span><span class="b" aria-hidden="true"><i style="width:${acN(p.secs) ? Math.max(2, Math.round(acN(p.secs) * 100 / most)) : 0}%"></i>${acN(p.person) ? `<i class="me" style="width:${Math.max(1, acN(p.person) * 100 / most).toFixed(1)}%"></i>` : ''}</span>${acTwo(p)}</button>
        ${on ? `<div class="in"><ul>${ss.map(session).join('')}</ul>${more > 0 ? `<p>${tt(`另外还有 ${more} 个会话`, `${more} more sessions`)}</p>` : ''}${acSpent(p) || p.matter ? `<p class="u">${acSpent(p) ? `<span>${acUsed(acSpent(p))}</span>` : ''}${p.matter ? `<a href="${esc(dkHref(p.matter))}">${tt('打开这个项目', 'Open this project')}</a>` : ''}</p>` : ''}</div>` : ''}</li>`;
  };
  // (the projects past those the deck lists, as one; the time of theirs that went to no project)
  const over = left && (AC.more || !rest.length) ? `<li><div class="p r"><span></span><span class="t">${tt(`其余 ${left} 个项目`, `${left} more projects`)}</span><span class="b"></span>${acTwo(o.rest)}</div></li>` : '';
  const apart = o && acN(o.apart) ? `<p class="ac-apart">${tt(`${list.length ? '另有 ' : ''}${acDur(o.apart)}你在看页面、没说话，分不到哪个项目。`, `${acDur(o.apart)}${list.length ? ' more' : ''} you had the page before you and said nothing: no project’s.`)}</p>` : '';
  return `<div class="ov-pan ac-where"><h3>${tt('工时花在哪里', 'Where the hours went')}${sum || (o && acSpent(r)) ? `<span class="ac-unit">${tt(`共 ${acDur(sum)}，${acCost(r)}`, `${acDur(sum)} and ${acCost(r)} in all`)}</span>` : ''}</h3>
      ${!o ? `<p class="ov-q">${acBad() ? tt('这一段没读到。', 'This could not be read.') + ` <button type="button" class="ov-lnk" data-ac-do="again">${tt('再试', 'Try again')}</button>` : tt('读取中……', 'Loading…')}</p>`
        : list.length ? `<p class="ac-cols" aria-hidden="true"><b>${tt('agent', 'Agents')}</b><b>${tt('你', 'You')}</b><b>${tt('费用', 'Cost')}</b></p><ol class="ac-list">${shown.map(project).join('')}${over}</ol>${apart}${rest.length ? `<button type="button" class="ov-lnk ac-more" data-ac-do="more" aria-expanded="${AC.more}">${AC.more ? tt(`只看前 ${AC_PROJECTS} 个`, `Only the first ${AC_PROJECTS}`) : tt(`另外 ${rest.length + left} 个项目${left ? `（其中 ${left} 个只有合计）` : ''}，${folded}`, `${rest.length + left} more projects${left ? ` (${left} of them only as a sum)` : ''}, ${folded}`)}</button>` : ''}`
          : `<p class="ov-q">${tt('这段时间没有会话在干活。', 'No session was at work.')}</p>${apart}`}</div>`;
}

// ---------- the room there is: the free hours, the allowance ----------
function acNotes(j) {
  const u = j.usual, out = [];
  if (u) {
    const hours = (Array.isArray(u.ranges) ? u.ranges : []).filter(x => Array.isArray(x) && x.length === 2).map(([a, b]) => (acN(a) === 0 && acN(b) === 24 ? tt('整天', 'the whole day') : tt(`${acN(a)}–${acN(b)} 点`, `${acN(a)}:00–${acN(b)}:00`))).join(tt('和 ', ' and '));
    out.push(`<div class="free"><h4>${tt('空档', 'Free hours')}</h4><p>${hours ? tt(`平时 <b>${esc(hours)}</b> 基本没有 agent 在干活；`, `Usually hardly any agent works at <b>${esc(hours)}</b>; `) : tt('没有固定空着的钟点；', 'No hours are always free; ')}${tt(`最近 ${acN(u.days)} 天平均每天空着 <b>${acDur(u.free)}</b>。`, `over the last ${acN(u.days)} days <b>${acDur(u.free)}</b> a day were free.`)}</p>
        ${phone() ? '' : `<a class="ac-go" href="#/plans">${tt('安排定时任务', 'Plan something by the clock')}</a>`}</div>`);
  }
  for (const x of acList(j.limits)) {
    const pct = Math.min(100, Math.round(acN(x.pct))), left = typeof x.left === 'number' ? Math.max(0, Math.min(100 - pct, Math.round(x.left))) : null, anew = esc(acWhen(x.anew, j.clock));
    const say = x.out ? tt(`照现在的用法，<b>${esc(acWhen(x.ends, j.clock))}</b> 左右用完，比重置早。`, `At this pace it runs out around <b>${esc(acWhen(x.ends, j.clock))}</b>, before it starts anew.`)
      : left !== null ? tt(`照现在的用法，到时还剩约 <b>${left}%</b>${acN(x.left_secs) >= 3600 ? `，约合 <b>${Math.round(acN(x.left_secs) / 3600)} 小时</b>工时` : ''}。`, `At this pace about <b>${left}%</b> will be left${acN(x.left_secs) >= 3600 ? `, some <b>${Math.round(acN(x.left_secs) / 3600)} h</b> of work` : ''}.`)
        : x.why === 'reading' ? tt('对话文件读完再估到时能剩多少。', 'What will be left is said once the conversations are read.')
        : x.why === 'old' ? tt('这个数字有些旧了，估不准到时能剩多少。', 'This was heard of too long ago to say what will be left.')
        : tt('用得还少，估不准到时能剩多少。', 'Too little is used yet to say what will be left.');
    out.push(`<div class="left"><h4>${tt(`${esc(acAgent(x.agent))} 本周额度`, `${esc(acAgent(x.agent))}: this week’s allowance`)}</h4>
        <span class="used" role="img" aria-label="${esc(tt(`已用 ${pct}%`, `${pct}% used`))}"><i class="a" style="width:${pct}%"></i>${x.out ? `<i class="p" style="width:${100 - pct}%"></i>` : left !== null ? `<i class="p" style="width:${Math.max(0, 100 - pct - left)}%"></i>` : ''}</span>
        <p>${tt(`已用 <b>${pct}%</b>，${anew} 重置。`, `<b>${pct}%</b> used; it starts anew ${anew}. `)}${say}</p></div>`);
  }
  return out.length ? `<div class="ov-pan ac-notes">${out.join('')}</div>` : '';
}

// ---------- how it is counted ----------
const acPrices = () => { const at = acText(AC.last && AC.last.prices && AC.last.prices.as_of); return /^\d{4}-\d\d-\d\d$/.test(at) ? tt(`（${at} 的价格）`, ` (of ${at})`) : ''; };
const acHow = () => `<dl class="ac-how">${[
  [tt('在干活', 'At work'), tt('一个会话从收到你的话（或工具的结果）起，到这一轮答完为止；子 agent 算在它的会话里。答完以后，它留在后台的命令（检查、编译这类）还在跑、2 小时内自己跑完的，那段时间也算；手动停掉的和一直开着的服务不算。等你回答或批准的时间不算；中间超过 15 分钟没有动静的也不算（电脑睡眠、额度用完、停在授权提示上）。',
    'A session, from the moment your words (or a tool’s result) reach it until it has finished its turn, its sub-agents with it. After that it still counts while a command it left running (a check, a build) goes on and comes to its own end within 2 hours; one that is stopped, or a server left on, does not. The time it waits for your answer or approval does not count, nor a pause of more than 15 minutes in which nothing happened (the machine asleep, a limit reached, a permission prompt).')],
  [tt('活跃指数', 'Activity index'), tt('已经过去的时间里，至少有一个 agent 在干活的时间占百分之几。', 'Of the time that has passed, the per cent in which at least one agent was at work.')],
  [tt('累计工时', 'Hours in all'), tt('每个会话的工作时间加起来：三个会话同时干一小时，算三小时。', 'Each session’s hours added up: three sessions side by side for an hour are three.')],
  [tt('你的时间', 'Your time'), tt('你说一句话，连同它之前的 2 分钟（在写、在看回答）都算；你在操作 Sturnus 页面的时候也算。两次之间不超过 10 分钟，算你一直都在。你在别的程序里做的事看不到，所以这个数偏少。自动发给会话的（新消息提醒、定时任务）不算你说的。',
    'What you say counts with the 2 minutes before it (writing it, reading an answer); so does the time you are doing something on a page of Sturnus. No more than 10 minutes between two of these: you were there all along. What you do in other programs is not seen, so the figure is on the low side. What is sent to a session by itself (a notice of mail, a plan by the clock) is not yours.')],
  [tt('比例', 'The ratio'), tt('累计工时除以你的时间：1 : 12 就是你花 1 小时，agent 干 12 小时。按项目、按 agent 看，你的一段时间算给你接下来说话的那个会话，最后一句之后的算给最后那个。', 'The hours in all to your time: 1 : 12 is 12 hours of theirs to one of yours. By project and by agent, a stretch of yours goes to the session you spoke to next, after your last words to that one.')],
  [tt('agent 自己干', 'By themselves'), tt('在干活的时间里你不在的那部分。你一回来，这一段就断开。', 'Of the time at work, what went on while you were not there. When you come back, a stretch of it ends.')],
  [tt('费用', 'Cost'), tt(`这段时间用掉的 token（含子 agent）按各模型的 API 标价折成美元${acPrices()}。订阅账号不会真的照这个收钱，它说的是同样的活走 API 要花多少，也就能看出哪个项目最占额度。带 * 的，是其中有模型没有价格，没算进去。分模型、分会话的看<button type="button" class="ov-lnk" data-fg-go="spend">费用明细</button>。`,
    `The tokens used in that time (sub-agents’ too) in dollars at each model’s API list price${acPrices()}. A subscription is not billed this: it says what the same work would cost by the API, and so which project takes most of the allowance. A * says that a model in it has no price and is not in the figure. By model and by session: <button type="button" class="ov-lnk" data-fg-go="spend">Cost in detail</button>.`)],
  [tt('最长连续', 'Longest stretch'), tt('两轮之间停顿不超过 5 分钟，算没断；按天看时到半夜 12 点截断。', 'A pause of up to 5 minutes between turns does not break it; by day it is cut at midnight.')],
  [tt('额度的估算', 'The allowance'), tt('用这周到现在的平均速度往后推，只是个大概。', 'This week’s average pace carried on: a rough guess.')],
  [tt('数据从哪来', 'Where it is read'), tt('只在这台机器上，从 Claude Code 和 Codex 自己的对话文件里读时间，不记内容，不发到任何地方。Claude Code 会删掉 30 天前的对话文件，所以头一次最多补到大约 30 天前；之后保留 400 天。',
    'On this machine only, the times in the conversation files Claude Code and Codex keep themselves; no content is kept and nothing is sent anywhere. Claude Code deletes conversations after 30 days, so the first reading goes back about that far; from then on 400 days are kept.')],
].map(([a, b]) => `<div><dt>${a}</dt><dd>${b}</dd></div>`).join('')}</dl>`;

// ---------- the panel ----------
function acHtml() {
  const { j, own } = acNow(), agents = j ? acList(j.agents).filter(a => acText(a.agent)) : [];
  const seg = (name, list, at, what) => `<div class="ov-seg" role="group" aria-label="${name}">${list.map(([k, t]) => `<button type="button" data-ac-${what}="${esc(k)}" class="${at === k ? 'on' : ''}" aria-pressed="${at === k}">${esc(t)}</button>`).join('')}</div>`;
  const top = `<header class="ac-top"><h2>${tt('活动', 'Activity')}</h2>${seg(tt('按天还是按周', 'By day or by week'), [['day', tt('按天', 'By day')], ['week', tt('按周', 'By week')]], AC.by, 'by')}
      ${agents.length > 1 || AC.agent ? seg(tt('看哪个 agent', 'Which agent'), [['', tt('整体', 'All')], ...[...new Set([...agents.map(a => a.agent), ...(AC.agent ? [AC.agent] : [])])].map(a => [a, acAgent(a)])], AC.agent, 'agent') : ''}`;
  // (what was asked for could not be read, and what there is is of another agent, or of days for weeks: it is not shown)
  const fits = own || (!!j && j.by === AC.by && j.agent === AC.agent), rows = j && (fits || !acBad()) ? acList(j.rows).filter(r => acDate(r.key)) : [];
  if (!rows.length) return `<section class="ac" aria-label="${tt('活动', 'Activity')}">${top}</header><div class="ov-pan ac-none"><p class="ov-q">${acBad() ? `${tt('没读到活动统计。', 'The activity could not be read.')} <button type="button" class="ov-lnk" data-ac-do="again">${tt('再试', 'Try again')}</button>` : tt('读取中……', 'Loading…')}</p></div></section>`;
  const r = rows.find(x => x.key === AC.of) || rows[0], newest = r === rows[0], [name, more] = acName(j, r, true);
  // (the first time, and when something else was chosen, the dial and the strips come in; not at every drawing)
  const came = `${j.by}|${j.agent}|${r.key}`, cameBy = `${j.by}|${j.agent}`;
  const enter = fits && AC.came !== came ? (AC.cameBy !== cameBy ? ' in all' : ' in') : '';
  if (fits) { AC.came = came; AC.cameBy = cameBy; }
  const read = j.read && j.read.behind ? (acN(j.read.of) ? tt(`还在读对话文件：已读 ${acGb(j.read.bytes)} / ${acGb(j.read.of)}，数字会继续涨`, `Still reading the conversations: ${acGb(j.read.bytes)} of ${acGb(j.read.of)}; the figures will grow`) : tt('还在读对话文件，数字会继续涨', 'Still reading the conversations; the figures will grow'))
    : acStale() ? tt(`刚才没读到新的，这是 ${esc(acText(j.clock).slice(11, 16))} 的数字`, `The newest could not be read; these are the figures of ${esc(acText(j.clock).slice(11, 16))}`) : '';
  return `<section class="ac${enter}${fits ? '' : ' wait'}" aria-label="${tt('活动', 'Activity')}">${top}${read ? `<span class="ac-read">${read}</span>` : ''}</header>
    <div class="ac-grid">
      <div class="ov-pan ac-day"><h3><span>${esc(name)}${more ? ` <i>${esc(more)}</i>` : ''}</span>${newest ? '' : `<button type="button" class="ov-lnk" data-ac-pick="">${j.by === 'week' ? tt('回到这周', 'Back to this week') : tt('回到今天', 'Back to today')}</button>`}</h3>
        <div class="ac-face">${acDial(j, r, acUsual(j, rows))}${acFigures(j, r, newest)}</div>${acYou(j, r)}${r.begins ? `<p class="ov-q">${tt(`从 ${esc(acWhen(r.begins, j.clock))} 起才有记录。`, `Recorded only from ${esc(acWhen(r.begins, j.clock))}.`)}</p>` : ''}</div>
      ${acRows(j, rows, r)}${acWhere(j, r)}${acNotes(j)}
    </div>
    <p class="ac-end"><button type="button" class="ov-lnk" data-ac-do="how" aria-expanded="${AC.how}">${tt('怎么算的', 'How it is counted')}</button></p>${AC.how ? acHow() : ''}</section>`;
}
const acGb = b => (acN(b) >= 1e9 ? `${(acN(b) / 1e9).toFixed(1)} GB` : `${Math.round(acN(b) / 1e6)} MB`);
for (const view of ['over', 'figures']) DKPLUG.parts.push({ view, key: 'active', at: 1, load: () => acLoad(), html: acHtml,
  sig: () => [AC.n, acAsk(), acBad(), acStale(), AC.all, AC.more, AC.how, [...AC.open]] });

// ---------- today's figures: in the row on 总览 and on 「统计」, and on the desk's card ----------
const acDayOne = () => { const had = acHeld(AC_TODAY), j = had ? had.j : null, r = j ? acList(j.rows).find(x => acDate(x.key)) : null; return r ? { j, r } : null; };
function acTodayList() {
  const t = acDayOne(), r = t && t.r, ratio = r ? acRatio(r) : 0, spent = r ? acSpent(r) : null, none = '<b>–</b>';
  return [
    { k: 'work', name: tt('累计工时', 'Hours in all'), value: r ? acDur(r.total, true) : none, sub: r ? tt(`在干活 ${acDur(r.covered)}`, `at work ${acDur(r.covered)}`) : '' },
    { k: 'you', name: tt('你的时间', 'Your time'), value: r ? (acRough(r) ? '<u>≈</u> ' : '') + acDur(r.person, true) : none, sub: ratio ? tt(`你和 agent 1 : ${ratio}`, `you to the agents 1 : ${ratio}`) : '' },
    { k: 'cost', name: tt('按 API 价格', 'At API prices'), value: r ? `<b>${acCost(r)}</b>` : none, sub: spent ? `${acTok(spent.tokens)} token` : '' },
  ];
}
function acTodayNote() {
  const t = acDayOne(), again = ` <button type="button" class="ov-lnk" data-ac-today>${tt('再试', 'Try again')}</button>`;
  if (!t) return acBad(AC_TODAY) ? tt('没读到今天的数字。', 'Today’s figures could not be read.') + again : tt('读取中……', 'Loading…');
  if (acStale(AC_TODAY)) return tt(`刚才没读到新的，这是 ${esc(acText(t.j.clock).slice(11, 16))} 的数字。`, `The newest could not be read; these are the figures of ${esc(acText(t.j.clock).slice(11, 16))}.`) + again;
  if (t.j.read && t.j.read.behind) return tt('还在读对话文件，数字会继续涨。', 'Still reading the conversations; the figures will grow.');
  return t.j.spend_behind ? tt('用量还没读完，费用会再涨。', 'The tokens are not all read yet; the cost will grow.') : '';
}
// (a day's strip as the panel has it; `data-ac-cells` has what a piece stands for said under the pointer, `today` out of which answer)
const acStripOf = (j, r) => { const hand = acHand(j, r); return `<span class="ac-strip" data-ac-cells="${esc(r.key)}" data-ac-of="today" style="background-image:linear-gradient(90deg, ${acStops(acCells(r), acShade, hand)})"><i class="me" style="background-image:linear-gradient(90deg, ${acLine(j, r, hand)})"></i>${hand === null ? '' : `<i class="now" style="left:${(hand * 100).toFixed(2)}%"></i>`}</span>`; };
const acHours = () => `<span class="ac-axis" aria-hidden="true">${[0, 6, 12, 18, 24].map(h => `<i${h % 24 ? '' : ` class="${h ? 'z' : 'a'}"`} style="left:${(h * 100 / 24).toFixed(2)}%">${h}</i>`).join('')}</span>`;
const acTodayStrip = () => { const t = acDayOne(); return t ? `<div class="ac ac-one">${acHours()}${acStripOf(t.j, t.r)}</div>` : ''; };
// (the card's two threads: the last seven days; where today's hours went)
const AC_WEEK = 7;
function acWeekHtml() {
  const t = acDayOne(), rows = t ? acList(t.j.rows).filter(x => acDate(x.key)).slice(0, AC_WEEK) : [];
  return rows.length ? `<div class="ac ac-week"><p class="h" aria-hidden="true"><span></span>${acHours()}<b>${tt('工时', 'Hours')}</b><b>${tt('费用', 'Cost')}</b></p>${rows.map(x => `<p><span>${esc(acName(t.j, x)[0])}</span>${acStripOf(t.j, x)}<b><span class="ac-hid">${tt('工时', 'Hours')} </span>${acH(x.total)}</b><b><span class="ac-hid">${tt('费用', 'Cost')} </span>${acCost(x, true)}</b></p>`).join('')}</div>` : `<p class="ov-q">${acTodayNote()}</p>`;
}
function acWhereHtml() {
  const t = acDayOne(), today = (AC.got.get(AC_TODAY) || {}).j, o = t && today && today.open && today.open.key === t.r.key ? today.open : null, list = o ? acList(o.projects) : [], shown = list.slice(0, AC_PROJECTS), most = Math.max(1, ...list.map(p => acN(p.secs)));
  const rest = list.length - shown.length + (o && o.rest ? acN(o.rest.projects) : 0);
  if (!shown.length) return `<p class="ov-q">${acTodayNote() || (!o ? tt('读取中……', 'Loading…') : '') || tt('今天还没有会话干过活。', 'No session has been at work today.')}</p>`;
  return `<div class="ac ac-week w"><p class="h" aria-hidden="true"><span></span><i></i><b>${tt('工时', 'Hours')}</b><b>${tt('费用', 'Cost')}</b></p>${shown.map(p => `<p><span>${p.matter ? `<a href="${esc(dkHref(p.matter))}">${esc(acText(p.name))}</a>` : esc(acText(p.name) || tt('没有项目', 'No project'))}</span><span class="b" aria-hidden="true"><i style="width:${acN(p.secs) ? Math.max(2, Math.round(acN(p.secs) * 100 / most)) : 0}%"></i></span><b><span class="ac-hid">${tt('工时', 'Hours')} </span>${acH(p.secs)}</b><b><span class="ac-hid">${tt('费用', 'Cost')} </span>${acCost(p, true)}</b></p>`).join('')}</div>${rest > 0 ? `<p class="ov-q">${tt(`另外还有 ${rest} 个项目，在总览里`, `${rest} more projects, on the overview`)}</p>` : ''}`;
}
const acPanelHas = () => acOn() && acMeasure(acAsk()) === acMeasure(AC_TODAY) && !AC.bad.has(acAsk());
DKPLUG.figs.push({ key: 'today', at: 1, zh: '今天', en: 'Today', part: 'spend', more: ['费用明细', 'Cost in detail'],
  // (the panel's own answer has today too, whichever day it is of: nothing is asked for beside it. Whose projects they
  // are only today's own has, for the thread that lists them)
  load: () => { if (fgPulled('where') || !(acPanelHas() || acFresh(acHeld(AC_TODAY), Date.now()))) acLoad(false, AC_TODAY); }, list: acTodayList, note: acTodayNote, strip: acTodayStrip,
  day: () => { const t = acDayOne(), d = t && acDate(t.r.key); return d ? `${acMd(d)} ${acWeekday(d)}` : ''; },
  threads: () => [
    { key: 'week', head: `<b>${tt('最近 7 天', 'The last 7 days')}</b><span class="t">${tt('每天干活的时段、工时、费用', 'When at work, the hours, the cost')}</span>`, body: acWeekHtml },
    { key: 'where', head: `<b>${tt('今天花在哪些项目', 'Where today went')}</b><span class="t">${tt('按工时排', 'By hours')}</span>`, body: acWhereHtml },
  ] });
document.addEventListener('click', e => { if (e.target && e.target.closest && e.target.closest('[data-ac-today]')) acLoad(true, AC_TODAY); });

// ---------- what the person presses ----------
document.addEventListener('click', e => {
  const at = e.target && e.target.closest ? e.target.closest('[data-ac-by], [data-ac-agent], [data-ac-pick], [data-ac-row], [data-ac-open], [data-ac-do]') : null;
  if (!at || !acOn()) return;
  const d = at.dataset, go = () => {
    AC.eye = null;
    render();
    if (!acFresh(AC.got.get(acAsk()), Date.now())) acLoad(true);
    // (a button pressed by a key that is gone now, 「回到今天」: the row it led to has the focus)
    if (e.detail === 0 && document.activeElement === document.body) { const on = document.querySelector('[data-ac-pick][aria-pressed="true"]'); if (on) on.focus({ preventScroll: true }); }
  };
  if (d.acBy !== undefined) { if (AC.by === d.acBy) return; AC.by = d.acBy === 'week' ? 'week' : 'day'; AC.of = ''; store.set('deck.active.by', AC.by); return go(); }
  if (d.acAgent !== undefined) { if (AC.agent === d.acAgent) return; AC.agent = d.acAgent; return go(); }
  const pick = d.acPick !== undefined ? d.acPick : d.acRow;
  if (pick !== undefined) {
    // (the newest is asked for without its name: past midnight the panel is on the new day)
    const rows = AC.last ? acList(AC.last.rows) : [], of = rows[0] && rows[0].key === pick ? '' : pick;
    if (AC.of === of) return;
    AC.of = of; AC.more = false;
    return go();
  }
  if (d.acOpen !== undefined) { if (!AC.open.delete(d.acOpen)) AC.open.add(d.acOpen); return render(); }
  if (d.acDo === 'all') AC.all = !AC.all; else if (d.acDo === 'more') AC.more = !AC.more; else if (d.acDo === 'how') AC.how = !AC.how; else if (d.acDo === 'again') return acLoad(true);
  render();
});

// ---------- what a strip or the dial says under the pointer, at a touch, by the arrow keys ----------
let acTip = null;
const acHide = () => { if (acTip) acTip.hidden = true; };
// (SAY, when and what, at the place X of the window; over what is at TOP, or under what is at FOOT when there is no room)
function acShowTip(say, x, top, foot) {
  if (!acTip) { acTip = document.createElement('div'); acTip.className = 'ac-tip'; acTip.append(document.createElement('b'), document.createElement('span')); document.body.appendChild(acTip); }
  acTip.firstChild.textContent = say[1]; acTip.lastChild.textContent = say[0];
  acTip.hidden = false;
  const w = acTip.offsetWidth, h = acTip.offsetHeight, y = top - h - 10;
  acTip.style.transform = `translate(${Math.round(Math.min(innerWidth - w - 8, Math.max(8, x - w / 2)))}px, ${Math.round(y < 8 ? foot + 14 : y)}px)`;
}
function acPoint(e) {
  const el = e.target && e.target.closest ? e.target.closest('[data-ac-cells]') : null, one = el && el.dataset.acOf === 'today' ? acDayOne() : null, j = one ? one.j : AC.last;
  if (!el || !j) return acHide();
  const b = el.getBoundingClientRect(), key = el.dataset.acCells, round = el.dataset.acRound !== undefined;
  let at = (e.clientX - b.left) / Math.max(1, b.width);
  if (round) {
    const x = e.clientX - b.left - b.width / 2, y = e.clientY - b.top - b.height / 2, far = Math.hypot(x, y) / Math.max(1, b.width / 2);
    if (far < .74 || far > 1.02) return acHide();
    at = (Math.atan2(x, -y) / (2 * Math.PI) + 1) % 1;
  }
  let say = null;
  if (key === 'usual') {
    const h = Math.min(23, Math.max(0, Math.floor(at * 24))), v = j.usual && Array.isArray(j.usual.hours) ? j.usual.hours[h] : null;
    say = v === null ? null : [`${h}–${h + 1} ${tt('点', 'h')}`, tt(`平时 ${Math.round(acN(v) * 100)}% 的时间有 agent 在干活`, `An agent is at work ${Math.round(acN(v) * 100)}% of the time`)];
  } else { const r = acList(j.rows).find(x => x.key === key); say = r ? acSay(j, r, at) : null; }
  if (!say) return acHide();
  acShowTip(say, e.clientX, round ? e.clientY : b.top, round ? e.clientY : b.bottom);
}
// (the dial's pieces one by one: a quarter of an hour, by Page Up and Page Down an hour; of a week an hour, a day)
function acKey(e) {
  const el = e.target && e.target.closest ? e.target.closest('[data-ac-dial]') : null, j = AC.last, steps = { ArrowRight: 1, ArrowUp: 1, ArrowLeft: -1, ArrowDown: -1, PageUp: 4, PageDown: -4 };
  if (!el || !j || e.metaKey || e.ctrlKey || e.altKey) return;
  const ring = el.querySelector('[data-ac-cells]'), r = ring && acList(j.rows).find(x => x.key === ring.dataset.acCells), n = r ? acCells(r).length : 0;
  if (e.key === 'Escape') return acHide();
  if (!n || !(e.key in steps || e.key === 'Home' || e.key === 'End')) return;
  e.preventDefault();
  const step = (steps[e.key] || 0) * (j.by === 'week' && Math.abs(steps[e.key]) > 1 ? 6 : 1);
  AC.eye = e.key === 'Home' ? 0 : e.key === 'End' ? n - 1 : Math.max(0, Math.min(n - 1, acEye(j, r) + step));
  const at = (AC.eye + .5) / n, say = acSay(j, r, at), b = el.getBoundingClientRect(), [x, y] = acPt(at, 92).map(v => v / 220), eye = el.querySelector('.eye');
  el.setAttribute('aria-valuenow', AC.eye); el.setAttribute('aria-valuetext', say.join(tt('，', ', ')));
  if (eye) { eye.setAttribute('cx', (x * 220).toFixed(2)); eye.setAttribute('cy', (y * 220).toFixed(2)); }
  acShowTip(say, b.left + x * b.width, b.top + y * b.height, b.top + y * b.height);
}
document.addEventListener('keydown', acKey);
document.addEventListener('focusout', e => { if (e.target && e.target.closest && e.target.closest('[data-ac-dial]')) acHide(); }, { passive: true });
document.addEventListener('pointermove', e => { if (e.pointerType !== 'touch') acPoint(e); }, { passive: true });
document.addEventListener('pointerdown', e => { if (e.pointerType === 'touch') acPoint(e); }, { passive: true });
document.addEventListener('pointerleave', acHide, { passive: true });
document.addEventListener('scroll', acHide, { passive: true, capture: true });
window.addEventListener('hashchange', acHide, { passive: true });

// (this script comes after the desk's: its footer has the way to the card now)
dkPlugged();
