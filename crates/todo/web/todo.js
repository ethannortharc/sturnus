// Sturnus: the person's own tasks (the built-in plugin `todo`, crates/todo; docs/design/briefs/73-person-tasks.md).
//
// One piece, a line to write in with the tasks under it, stands in several places, each by a key of its own
// (`data-td`): `page` is 「任务」 (`#/tasks`); `over` the top of 总览, today's; `m:ID` a project's page, what is to be done
// there; `s:ID` a session's side panel, what it was given; `card` the desk's card. What the agents noted of their own
// work is the page as it was, at `#/tasks/agents`, thinner (`TASKX`, app.js).
//
// Drawn from GET /api/todo, asked for every two seconds while something of it is in sight, and answered with a word
// when nothing changed (`?rev=`). What the person does goes as the action `todo`, and the list comes back with the
// answer. How a session given a task stands is what the page knows of it already. Every word the deck sends is escaped
// before it is drawn, and only what has the shape the deck gives is drawn at all.
//
// Carried in the program and given to the page only while the plugin is on (plug.js loads it after the page's own
// scripts); switched off, 「任务」 is the agents' page alone.

'use strict';

// (`v`: the list, the newest the deck has given; `whole`: when it was last read without asking whether it had changed;
// `turn`: goes up as something was asked of the deck and no list came back, and `behind`: none was read since that knows
// what became of it; `me`: this page's own mark, `n`: the number of what it asked last, and `asking`: by task, what is being
// asked about it; `skew`: how far this clock is behind the deck's; `box`: by place, what is written there; `hot`: the place whose line is being written in; `open`:
// the row opened, with its words as they were then; `typed`: by task, what was written in its row and is not kept yet,
// `keeping`: those of them being sent, and `may`: what was sent of it with no answer, and may have got there; `unsent`:
// put down here and not on the deck yet, by the id given here; `undoing`: ticks being taken back under 做完的; `giving`:
// its sessions are shown to choose from; `drafts`: by task, what the person made of its words in the form of a new session
// and did not send; `dated`: by task, its day being changed here, and `dayE`: the
// field with a day just chosen that is not sent yet, and its task; `naming`: a new list is being named, in a box or in the
// opened row; `ticks`: ticked just now, and shown where they were; `next`: the row that has the keys when the one that had them is gone;
// `hand`: when the pointer last moved over a list; `ime`: an input method is composing; `picking`: a choice or a date is
// open)
// (the drafts stand with all words begun, app.js's WORDS, by `j:` and the task: a reload brings them back as it does those)
const TD_DRAFTS = {
  get(id) { const w = WORDS.get(`j:${id}`); return w && { text: w.text, tail: tdS(tdO(w.of).tail) }; },
  set(id, d) { WORDS.set(`j:${id}`, { text: d.text, back: [], of: { tail: d.tail } }); },
  delete(id) { WORDS.delete(`j:${id}`); },
};
const TD = { v: null, tried: -1e9, whole: -1e9, busy: false, turn: 0, behind: false, me: '', n: 0, asking: new Map(), skew: 0, failed: false, lang: '', by: store.get('deck.todoBy', 'when') === 'place' ? 'place' : 'when', fold: { ...store.get('deck.todoFold', {}) },
  box: new Map(), hot: '', open: null, typed: new Map(), keeping: new Map(), may: new Map(), unsent: new Map(), undoing: new Map(), drafts: TD_DRAFTS, dated: new Map(), keepT: 0, giving: false, naming: '', dayT: 0, dayE: null, ticks: new Map(), tickT: 0, fresh: '', all: new Set(), next: '', hand: 0, ime: false, picking: null };
const TD2 = { parseRoute: window.parseRoute, render: window.render, dkCardKey: window.dkCardKey, brief: DKX.brief, hold: DKX.hold };
const TD_ID = /^d-[0-9a-f]{10}$/, TD_DAY = /^\d{4}-\d{2}-\d{2}$/;
const TD_AT = { today: ['今天', 'Today'], week: ['这周', 'This week'], later: ['以后', 'Later'], again: ['会重复的', 'Repeating'] };
const TD_TO = ['today', 'week', 'later'], TD_RULES = ['day', 'weekday', 'week', 'month'];
const TD_EVERY = 2000, TD_WHOLE = 60000, TD_LONG = 15, TD_TICKED = 6000;  // (how often it is asked for; and whole; for how many seconds an answer is waited for; how long a ticked row stays)
const TD_MANY = 40, TD_FEW = 8;  // (rows shown at first: in a folded list of the page; in the other places)
const TD_WEEKDAYS = ['一', '二', '三', '四', '五', '六', '日'], TD_WEEKEN = ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun'];
const TD_TICK = '<svg viewBox="0 0 20 20" aria-hidden="true"><circle cx="10" cy="10" r="8"/><path d="m6.300 10.300 2.600 2.600 4.900-5.400"/></svg>';
const TD_ENTER = '<svg viewBox="0 0 16 16" aria-hidden="true"><path d="M13 3.500v3.500a2.500 2.500 0 0 1-2.500 2.500H3.500M6.300 6.700 3.500 9.500l2.800 2.800"/></svg>';
const TD_NOTE = '<svg class="nt" viewBox="0 0 16 16" aria-hidden="true"><path d="M3.500 5h9M3.500 8h9M3.500 11h5"/></svg>';

// ---------- what came, brought into shape as it is taken ----------
const tdS = v => (typeof v === 'string' ? v : ''), tdN = v => (typeof v === 'number' && isFinite(v) && v > 0 ? v : 0), tdO = v => (v && typeof v === 'object' && !Array.isArray(v) ? v : {}), tdL = v => (Array.isArray(v) ? v : []);
function tdRow(x) {
  x = tdO(x);
  if (!TD_ID.test(tdS(x.id)) || !tdS(x.title)) return null;
  const day = TD_DAY.test(tdS(x.day)) ? x.day : '';
  return { id: x.id, title: x.title, note: tdS(x.note), day, span: day ? (x.span === 'week' ? 'week' : 'day') : '', every: TD_RULES.includes(x.every) ? x.every : '', on: tdN(x.on), matter: tdS(x.matter), list: tdS(x.list), where: tdS(x.where),
    by: tdS(x.by), src: tdS(x.src), kept: tdS(x.kept), given: tdN(x.given), ready: tdS(x.ready), readyAt: tdN(x.ready_at), made: tdN(x.made), at: Object.prototype.hasOwnProperty.call(TD_AT, tdS(x.at)) ? x.at : 'later', left: x.left === true };
}
const tdDone = x => { x = tdO(x); return TD_ID.test(tdS(x.id)) && tdS(x.title) && TD_DAY.test(tdS(x.day)) ? { id: x.id, title: x.title, matter: tdS(x.matter), list: tdS(x.list), where: tdS(x.where), done: tdN(x.done), day: x.day, was: tdS(x.was), by: tdS(x.done_by), tick: tdS(x.tick), of: tdS(x.of) } : null; };
// (the list here is what the deck has. TURN: `turn` as it was asked for. One ticked just now that is not done in it was
// taken back elsewhere; and it knows what became of what was asked before it)
function tdKnown(turn) {
  for (const g of TD.ticks.values()) if (!g.going && !tdDid(g)) TD.ticks.delete(g.id);
  if (turn === TD.turn) TD.behind = false;
}
// (the deck's clock by an answer that says it, NOW, to what was asked at ASKED: one that came soon. What was asked before
// this machine slept says nothing of it)
function tdClock(now, asked) { const here = Date.now() / 1000; if (tdN(now) && here >= asked && here - asked < 10) TD.skew = now - (asked + here) / 2; }
// (a list the deck gives, taken unless the one here is newer: by the changes its `rev` counts, since the deck started.
// Whether it is one)
function tdTake(j, turn) {
  j = tdO(j);
  if (j.ok !== true || !TD_DAY.test(tdS(j.today)) || !Array.isArray(j.rows)) return false;
  const [born, n] = tdS(j.rev).split('.'), [had, m] = TD.v ? TD.v.rev.split('.') : [];
  if (born !== had || !(+n < +m)) TD.v = { rev: tdS(j.rev), today: tdNum(j.today), until: tdN(j.until), rows: j.rows.map(tdRow).filter(Boolean), done: tdL(j.done).map(tdDone).filter(Boolean), doneToday: tdN(j.done_today), doneWeek: tdN(j.done_week), doneAll: tdN(j.done_shown_of),
    places: tdL(j.places).map(tdO).filter(p => tdS(p.matter) && tdS(p.name)).map(p => ({ matter: p.matter, name: p.name })), lists: tdL(j.lists).filter(l => typeof l === 'string' && l) };
  tdKnown(turn);
  // (put down, and no answer came: it is there)
  for (const [id, u] of TD.unsent) if (!u.going && tdThere(id)) tdOut(id);
  return true;
}

// ---------- reading, and what the person does ----------
async function tdLoad(force) {
  const now = performance.now();
  if (TD.busy || document.hidden || (!force && now - TD.tried < (TD.failed ? 5000 : TD_EVERY) && TD.lang === LANG)) return;
  const turn = TD.turn, whole = !TD.v || TD.lang !== LANG || now - TD.whole > TD_WHOLE, asked = Date.now() / 1000;
  TD.tried = now; TD.busy = true; TD.lang = LANG;
  let j = null;
  try { j = await dkGet('/api/todo' + (whole ? '' : `?rev=${encodeURIComponent(TD.v.rev)}`), TD_LONG); } catch {}
  TD.busy = false;
  if (j && j.ok === true) tdClock(j.now, asked);
  const same = !whole && !!j && j.ok === true && j.same === true, was = TD.failed || TD.behind;
  TD.failed = !same && !tdTake(j, turn);
  if (same) tdKnown(turn);
  if (turn !== TD.turn) TD.tried = -1e9;  // (something was asked meanwhile, with no answer: it is read again)
  if (TD.failed) { if (typeof plugLoad === 'function') plugLoad(); }  // (perhaps another window switched the plugin off)
  else if (whole) TD.whole = now;
  if (S && (!same || was)) render();
}
// (something asked of the deck: with what was done, or refused, comes the list as it is then. Where none came, it is read.
// What is asked of one task goes one after the other, each with a number of this page's that goes up. Sent again as it
// is, the same BODY, it is the same act, and done once however often it gets there; one that gets there after a later one
// is not done any more: routes.rs)
function tdDo(body, quiet) {
  const id = tdS(body.id), p = (TD.asking.get(id) || Promise.resolve()).catch(() => {}).then(() => tdAsk(body, quiet)), over = () => { if (TD.asking.get(id) === p) TD.asking.delete(id); };
  TD.asking.set(id, p);
  p.then(over, over);
  return p;
}
async function tdAsk(body, quiet) {
  const turn = TD.turn, asked = Date.now() / 1000;
  body.from = TD.me; body.n = body.n || ++TD.n;
  // (words for a session take their time to get there)
  const j = tdO(await api('todo', body, body.do === 'give' ? 60 : TD_LONG).catch(e => ({ ok: false, lost: true, msg: tt(`没连上 sturnus 服务：${e.message}`, `The sturnus service did not answer: ${e.message}`) })));
  if (j.login) j.lost = true;  // (signed out: what was asked goes once the person is in again)
  tdClock(tdO(j.view).now, asked);
  if (!tdTake(j.view, turn)) { TD.turn++; TD.behind = true; TD.tried = -1e9; tdLoad(); }
  // (it got there after a later one, as when the page was left meanwhile and is there again: it was not done, and the person
  // thinks it was. Of words the later ones are those that count)
  if (j.ok && j.old && !quiet && !('title' in body || 'note' in body)) Object.assign(j, { ok: false, msg: tt('刚才那一步没有生效：这件任务后来又勾过或改过，现在是什么样就以什么为准', 'That step was not carried out: the task was ticked or changed after it, and stands as it is now') });
  if (!j.ok && !quiet) tdNo(j);
  if (S) render();
  return j;
}
const tdNo = j => toast(tdS(j.msg) || tt('没做成，再试一次', 'That did not work: try again'), false), tdPause = ms => new Promise(f => setTimeout(f, ms));
// (until a list is here that knows what became of all that was asked)
async function tdSure() { while (TD.behind) { await tdLoad(); if (TD.behind) await tdPause(TD.failed ? 5000 : 500); } }
const tdOf = id => ((TD.v || {}).rows || []).find(x => x.id === id) || null;
const tdThere = id => !!TD.v && (!!tdOf(id) || tdDones(id).length > 0);
const tdIn = (j, id) => tdRow(tdL(tdO(j.view).rows).find(x => tdO(x).id === id));  // (the same, as the answer J has it)
// (ONE went elsewhere: where it is now is said when it is not to be seen in the place it was put down or moved in)
function tdSay({ id, key, say }) {
  const x = tdOf(id), at = document.querySelector(`[data-td="${CSS.escape(key)}"]`);
  if (x && at && !at.querySelector(`[data-td-row="${id}"]`)) toast(say(...TD_AT[x.at]));
}

// ---------- days: a number each, so that they can be counted ----------
const tdNum = s => Math.round(Date.UTC(+s.slice(0, 4), +s.slice(5, 7) - 1, +s.slice(8, 10)) / 864e5), tdIso = n => new Date(n * 864e5).toISOString().slice(0, 10);
const tdWd = n => (((n + 3) % 7) + 7) % 7, tdMon = n => n - tdWd(n), tdYmd = n => { const d = new Date(n * 864e5); return [d.getUTCFullYear(), d.getUTCMonth() + 1, d.getUTCDate()]; };
const tdOn = (y, m, d) => { const n = Math.round(Date.UTC(y, m - 1, d) / 864e5), [a, b, c] = tdYmd(n); return a === y && b === m && c === d ? n : null; };  // (null: there is no such day)
const tdEnd = (y, m) => Math.round(Date.UTC(y, m, 0) / 864e5);  // (the last day of a month; m may run past 12)
// (today as the deck has it, until its day is over, and counted on from there while it does not answer; by its clock, as
// far as this one knows it. A day begins at four; by this machine's calendar, where its days begin with the deck's: one is
// an hour longer or shorter when the clocks are changed)
const tdNow = () => Date.now() / 1000 + TD.skew;
function tdToday() {
  const v = TD.v, now = tdNow(), day = t => tdNum(dkDay(t));
  if (!v) return day(now);
  if (!v.until || now < v.until) return v.today;
  return v.today + (day(v.until) === v.today + 1 && day(v.until - 1) === v.today ? Math.max(1, day(now) - v.today) : 1 + Math.floor((now - v.until) / 86400));
}
const tdMd = n => { const [y, m, d] = tdYmd(n), t = tdToday(), far = y !== tdYmd(t)[0] && (n < t - 180 || n > t + 300); return tt(`${far ? `${y}年` : ''}${m}月${d}日`, `${['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'][m - 1]} ${d}${far ? `, ${y}` : ''}`); };
const tdWdName = n => tt('周' + TD_WEEKDAYS[tdWd(n)], TD_WEEKEN[tdWd(n)]);
function tdDayWord(n) {  // (a day by the word one would say)
  const t = tdToday(), d = n - t;
  if (d === 0) return tt('今天', 'today');
  if (d === 1) return tt('明天', 'tomorrow');
  if (d === -1) return tt('昨天', 'yesterday');
  if (d < 0) return d > -7 ? tdWdName(n) : tdMd(n);
  const w = (tdMon(n) - tdMon(t)) / 7;
  return w === 0 ? tdWdName(n) : w === 1 ? tt(`下${tdWdName(n)}`, `next ${tdWdName(n)}`) : tdMd(n);
}
function tdWeekWord(n) {
  const w = (n - tdMon(tdToday())) / 7;
  return w === 0 ? tt('这周', 'this week') : w === 1 ? tt('下周', 'next week') : w === -1 ? tt('上周', 'last week') : tt(`${tdMd(n)}那周`, `week of ${tdMd(n)}`);
}
const tdMonthDay = on => (on >= 31 ? tt('每月底', 'end of every month') : tt(`每月${on}号`, `monthly on the ${on}${{ 1: 'st', 2: 'nd', 3: 'rd', 21: 'st', 22: 'nd', 23: 'rd' }[on] || 'th'}`));
function tdRule(x) {  // (how often: X has `every`, `on`, and `day` as the deck writes it)
  if (!x.every) return '';
  if (x.every === 'day') return tt('每天', 'every day');
  if (x.every === 'weekday') return tt('每个工作日', 'every weekday');
  if (x.every === 'month') return tdMonthDay(x.on || (x.day ? tdYmd(tdNum(x.day))[2] : 1));
  return x.day && x.span !== 'week' ? tt(`每${tdWdName(tdNum(x.day))}`, `every ${tdWdName(tdNum(x.day))}`) : tt('每周', 'every week');
}

// ---------- words of a day in what is written ----------
// At the beginning, or at the end after a space or a mark. Each: what it looks like (from the beginning of what is looked
// at), and what it says of the day T: `day`, `week` (its Monday), `every` with `on`. `keep`: it says more than the day
// (今晚), and stays in the words. `tight`: read only where nothing follows on it directly (5号楼 is no day). `wide`: a week
// or a month, of which what follows may name a part (下个月第二个周五); `part`: the end of one, a weekend, of which it may
// too (月底最后一个工作日), `last`: and its last day is the day itself. Where that part, or anything else beside it that says
// a time, is not understood, nothing is read: the words stay as they are, and the day is chosen by hand.
const TD_W = '(?:周|星期|礼拜)', TD_NUMS = { 一: 1, 两: 2, 二: 2, 三: 3, 四: 4, 五: 5, 六: 6, 七: 7, 八: 8, 九: 9, 十: 10, a: 1, an: 1, one: 1, two: 2, three: 3, four: 4, five: 5, six: 6, seven: 7, ten: 10 };
const TD_NUM = '(\\d{1,3}|[一二三四五六七八九]?十[一二三四五六七八九]?|[一两二三四五六七八九])', TD_N2 = TD_NUM.replace('1,3', '1,2').replace('两', '');
const tdCount = s => { const m = s.match(/^(.?)十(.?)$/); return m ? (TD_NUMS[m[1]] || 1) * 10 + (TD_NUMS[m[2]] || 0) : /^\d+$/.test(s) ? +s : TD_NUMS[s.toLowerCase()] || 0; }, tdCn = c => (c === '天' ? 6 : TD_WEEKDAYS.indexOf(c));
const TD_EN = '(mon(?:day)?|tue(?:s(?:day)?)?|wed(?:nesday)?|thu(?:r(?:s(?:day)?)?)?|fri(?:day)?|sat(?:urday)?|sun(?:day)?)', TD_MONTHS = '(jan(?:uary)?|feb(?:ruary)?|mar(?:ch)?|apr(?:il)?|may|june?|july?|aug(?:ust)?|sept?(?:ember)?|oct(?:ober)?|nov(?:ember)?|dec(?:ember)?)';
const tdEnWd = s => TD_WEEKEN.findIndex(d => s.toLowerCase().startsWith(d.toLowerCase())), tdEnMonth = s => ['jan', 'feb', 'mar', 'apr', 'may', 'jun', 'jul', 'aug', 'sep', 'oct', 'nov', 'dec'].indexOf(s.toLowerCase().slice(0, 3)) + 1;
const tdComing = (wd, t) => tdMon(t) + wd + (tdMon(t) + wd < t ? 7 : 0);  // (the next such weekday, today itself among them)
const tdDate = (m, d, t) => { const y = tdYmd(t)[0]; for (let k = 0; k < 9; k++) { const n = tdOn(y + k, m, d); if (n !== null && n >= t) return n; } return null; };  // (the next such date: 2月29日 may be years ahead)
const tdNth = (d, t) => { const [y, m] = tdYmd(t); for (let k = 0; k < 3; k++) { const n = tdOn(...tdYmd(tdEnd(y, m + k)).slice(0, 2), d); if (n !== null && n >= t) return n; } return null; };  // (a month may have no such day)
const tdDayOf = n => (n === null ? null : { day: n }), tdAhead = (n, t) => (n === null || n < t ? null : { day: n });
const tdMonthEnd = (t, k = 0) => { const [y, m] = tdYmd(t); return tdEnd(y, m + k); };  // (the last day of this month, or of the one K months on)
const tdNextMonth = (d, t) => tdDayOf(tdOn(...tdYmd(tdMonthEnd(t) + 1).slice(0, 2), d));  // (its day D, if it has one)
const tdMonths = (n, t) => Math.min(tdMonthEnd(t, n - 1) + tdYmd(t)[2], tdMonthEnd(t, n));  // (the same day N months on, or that month's last)
const tdYear = (w, t) => tdYmd(t)[0] + (w === '明年' ? 1 : w === '后年' ? 2 : 0);
const tdThat = (p, wd, t) => { const n = tdMon(t) + wd; return p.startsWith('下') ? { day: n + (p.startsWith('下下') ? 14 : 7) } : p ? (n < t ? null : { day: n }) : { day: tdComing(wd, t) }; };  // (a weekday of this week, the next, the one after; or the next such day)
// (where the browser parts Chinese words, a day ends where a word does: 下周|一起, 下周|天津, 周三|门诊. The word that begins
// after the first N letters of S; null within one. 周二十点 is no 二十, nor 周一周会 a 一周, nor 月底盘点 a 底盘)
const TD_SEG = typeof Intl === 'object' && Intl.Segmenter ? new Intl.Segmenter('zh', { granularity: 'word' }) : null;
function tdWordAt(s, n) {
  if (!TD_SEG || n >= s.length || /^(?:[一二两三四五六七八九十]{1,3}[点时]|周[会报例]|盘[点库货]|下单)/.test(s.slice(n))) return s.slice(n, n + 1);
  const g = TD_SEG.segment(s).containing(n);
  return g.index === n ? g.segment : null;
}
// (a weekday by its number, and not so many of something: 周三次, 周三场面试, 周三小时. Nor 六一, 三八, 三亚, 二审, 二维码)
const TD_DIGIT = '([一二三四五六])(?![次个件遍]|天(?![气津文])|回(?=$|[\\s,，、。;；])|日(?![程常报志语本文用])|小时|分钟|公里|周年|年级|批货|星级|审(?:开庭|判)|维码|八节|一(?:儿童|节)|亚(?!洲))';
const TD_OF = new Set([...'场篇份位条套堂趟层号期版岁本轮楼稿键级模亚维']);
const TD_SUN = '(天(?![气文津使])|日(?!历|程[安表]|[志报]整|语[课文言]|本[出旅]))';  // (周日, not 周日历)
// (a week, and no day of it: not 下周三, 下周周三, nor 下周3, where 每周3次 is so many times a week)
const TD_NODAY = `(?!的?${TD_W}?[一二三四五六日天末]|\\s+[一二三四五六日天](?=\\s|$|[早上中下晚])|[1-7](?![\\d个次件天份场章页篇本条遍顿节组课小公分千米步杯]))`;
// (nor 每周两次, which is not once a week)
const TD_TIMES = '(?!(?:[\\d一两二三四五六七八九十几][到至-]?)+[次回遍趟天])';
// (5号 of a month, not its line 5 of the underground, nor a building or a room of that number)
const TD_HAO = '(?:日|号(?!线(?![上下])|楼|院|馆|厅|会议室|出口|仓|桌|机(?![场票])|房间|车间|车厢))';
// (what one does on a day, said right after it: 5号交房租, not what has a number: 5号楼, 1号会议室)
const TD_DOES = '[交还去见到回买送搬签续约和跟给把晚早领截飞寄付缴办修听请做写要]|[上中下]午|出(?![口版])|发(?![票动])|取(?!件码)|换(?!乘)|看(?!台)|结(?=[束账算婚])|开(?=[会始学庭])|体检|考试|面试|生日|放假|值班|[上下][班课]';
// (今日, 明日, 每日 begin names too: 今日说法, 明日方舟, 每日优鲜. A day only where they stand apart, or where it is said what is done)
const TD_RI = `日(?=[\\s,，:：、。;；]|$|[之以]?[前内](?![端台部容测存网外心言沿置期])|(?!要闻|看点|走势|画报|拍卖|游戏)(?:${TD_DOES}|[跑背打吃喝练读学记刷浇喂遛洗拖扫测量擦泡站走骑游唱弹画拍录剪抄查盯催补]|复[习盘查诊]|锻炼|健身|运动|冥想|拉伸|阅读|更新|整理|检查|完成|提交|汇报|备份|清理|总结))`;
// (REST goes on with more days after SAID, a weekday: 周一三五, 每周二、四, 周六周日. Not a number of something, as in
// 周一三点 and 周五六个人, nor a word that begins with one: 周三一起. And 每周一两次 is no Monday)
function tdMany(said, rest) {
  const a = said.match(new RegExp(`${TD_W}([一二三四五六])$`)), b = a && rest.match(/^([、,，/和跟与]?)([一二三四五六日天]+)(.?)/);
  if (a && (new RegExp(`^${TD_W}[一二三四五六日天]`).test(rest) || TD_OF.has(tdWordAt(said + rest, said.length)) && !/^轮[到班值岗休流换]/.test(rest) || (said[0] === '每' && /^[两几][次回遍个天]/.test(rest)))) return true;
  if (!b || tdCn(b[2][0]) <= tdCn(a[1])) return false;
  if (/[,，]/.test(b[1])) return /[、,，/和]/.test(b[3]);
  return !(said[0] === '每' ? /[点时]/ : /[点时个位人件次场杯瓶本张条只块元千万百十月号里亚川道手气津]/).test(b[3]);
}
const TD_READ = [
  [/^每(?:个|周的?)?工作日/, () => ({ every: 'weekday' })],
  [/^每天/, () => ({ every: 'day' })], [new RegExp(`^每${TD_RI}`), () => ({ every: 'day' })], [/^每[早晚]/, () => ({ every: 'day', keep: true })],
  [new RegExp(`^每个?${TD_W}(?:${TD_DIGIT}|${TD_SUN})`), (m, t) => ({ every: 'week', day: tdComing(tdCn(m[1] || m[2]), t) })],
  [new RegExp(`^每个?${TD_W}末`), (m, t) => ({ every: 'week', day: tdComing(5, t), part: true })],
  [new RegExp(`^每个?${TD_W}${TD_NODAY}${TD_TIMES}`), (m, t) => ({ every: 'week', day: t, wide: true })],
  [/^每个?月的?(?:月?[底末]|最后一天)/, (m, t) => ({ every: 'month', on: 31, day: tdMonthEnd(t), part: true, last: true })],
  [new RegExp(`^每个?月的?\\s*${TD_N2}${TD_HAO}`), m => { const on = tdCount(m[1]); return on >= 1 && on <= 31 ? { every: 'month', on } : null; }],
  [/^每个?月的?月?初(?![一二三四五六七八九十])/, () => ({ every: 'month', on: 1, part: true })],
  [new RegExp(`^每个?月(?!\\s*[\\d底末初])${TD_TIMES}`), (m, t) => ({ every: 'month', on: tdYmd(t)[2], day: t, wide: true })],
  [new RegExp(`^今(?:天|${TD_RI})`), (m, t) => ({ day: t })], [/^今[早晚]/, (m, t) => ({ day: t, keep: true })],
  [new RegExp(`^明(?:天(?!出版社)|${TD_RI})`), (m, t) => ({ day: t + 1 })], [/^明[早晚]/, (m, t) => ({ day: t + 1, keep: true })],
  [/^大后天/, (m, t) => ({ day: t + 3 })], [/^后天/, (m, t) => ({ day: t + 2 })],
  [new RegExp(`^(这个?|本|下下个?|下个?)?${TD_W}(?:${TD_DIGIT}|${TD_SUN})`), (m, t) => tdThat(m[1] || '', tdCn(m[2] || m[3]), t)],
  [new RegExp(`^(这个?|本|下下个?|下个?)${TD_W}的?${TD_W}(?:${TD_DIGIT}|${TD_SUN})`), (m, t) => tdThat(m[1], tdCn(m[2] || m[3]), t)],
  [new RegExp(`^(?:(这个?|本|下个?)(?:${TD_W}的?)?)?${TD_W}末`), (m, t) => { const n = (m[1] || '').startsWith('下') ? tdMon(t) + 12 : Math.max(t, tdMon(t) + 5); return { day: n, due: tdWd(n) === 5 ? Math.max(t, n - 1) : n, part: true }; }],
  [new RegExp(`^(这个?|本|下下个?|下个?)${TD_W}${TD_NODAY}`), (m, t) => { const w = tdMon(t) + (m[1].startsWith('下下') ? 14 : m[1].startsWith('下') ? 7 : 0); return { week: w, due: w > t ? w - 1 : undefined, wide: true }; }],
  [/^下个?月的?(?:月?[底末]|最后一天)/, (m, t) => ({ day: tdMonthEnd(t, 1), part: true, last: true })],
  [/^(?:(?:这个?|本)月的?(?:月?[底末]|最后一天)|月[底末])/, (m, t) => ({ day: tdMonthEnd(t), part: true, last: true })],
  [/^(?:这个?|本)月(?:之内|以内|内(?![部容测存网外心]))/, (m, t) => ({ day: tdMonthEnd(t) })], [/^今?年(?:之内|以内|内(?![部容测存网外心]))/, (m, t) => ({ day: tdOn(tdYmd(t)[0], 12, 31) })],
  [new RegExp(`^(?:这个?|本)月\\s*${TD_N2}${TD_HAO}`), (m, t) => { const n = tdOn(...tdYmd(t).slice(0, 2), tdCount(m[1])); return tdAhead(n, t); }],
  [new RegExp(`^下个?月\\s*${TD_N2}${TD_HAO}`), (m, t) => tdNextMonth(tdCount(m[1]), t)],
  [/^下个?月的?月?初(?![一二三四五六七八九十])/, (m, t) => ({ day: tdMonthEnd(t) + 1, part: true })],
  [new RegExp(`^下个?月(?!的?月?[初底末]|\\s*\\d|${TD_N2}[号日])`), (m, t) => ({ day: tdMonthEnd(t) + 1, due: tdMonthEnd(t), within: tdMonthEnd(t, 1), wide: true })],
  [/^(?:(今年|明年|后年)年?[底末]|年[底末])/, (m, t) => ({ day: tdOn(tdYear(m[1], t), 12, 31), part: true, last: true })], [/^(明年|后年)年?初(?![一二三四五六七八九十])/, (m, t) => ({ day: tdOn(tdYear(m[1], t), 1, 1), part: true })],
  [/^(\d{4})年年?[底末]/, (m, t) => { const w = tdAhead(tdOn(+m[1], 12, 31), t); return w && { ...w, part: true, last: true }; }],
  [new RegExp(`^${TD_NUM}([天日]|个?${TD_W})(?:之后|以后|后|之内|以内|内)`), (m, t) => ({ day: t + tdCount(m[1]) * (/[天日]/.test(m[2]) ? 1 : 7) })],
  [new RegExp(`^${TD_NUM}(个月|年)(?:之后|以后|后|之内|以内|内)`), (m, t) => ({ day: tdMonths(tdCount(m[1]) * (m[2] === '年' ? 12 : 1), t) })],
  [/^半(个月|年)(?:之后|以后|后|之内|以内|内)/, (m, t) => ({ day: m[1] === '年' ? tdMonths(6, t) : t + 15 })],
  [new RegExp(`^(\\d{4})年(\\d{1,2})月(\\d{1,2})(?:${TD_HAO}|(?![\\d日号]))`), (m, t) => tdAhead(tdOn(+m[1], +m[2], +m[3]), t)],
  [/^(\d{4})[-/.](\d{1,2})[-/.](\d{1,2})(?![\d-])/, (m, t) => tdAhead(tdOn(+m[1], +m[2], +m[3]), t)],
  [new RegExp(`^(今年|明年|后年)?(?:(\\d{1,2})月(\\d{1,2})(?:${TD_HAO}|(?![\\d日号]))|${TD_N2}月${TD_N2}${TD_HAO})`), (m, t) => { const mo = tdCount(m[2] || m[4]), d = tdCount(m[3] || m[5]), n = m[1] ? tdOn(tdYear(m[1], t), mo, d) : tdDate(mo, d, t); return tdAhead(n, t); }],
  [new RegExp(`^(今年|明年|后年)?${TD_N2}月月?(初(?![一二三四五六七八九十])|底|末)`), (m, t) => { const mo = tdCount(m[2]), of = y => (m[3] === '初' ? tdOn(y, mo, 1) : tdEnd(y, mo)), n = of(tdYear(m[1], t)), end = { part: true, last: m[3] !== '初' }; return mo < 1 || mo > 12 ? null : n >= t ? { day: n, ...end } : m[1] ? null : { day: of(tdYear('明年', t)), ...end }; }],
  // (12-28, 12/28, 1/15, in the half year ahead: 3/4 is a part of something, 10-12 个人 so many people, and 7-11 a shop)
  [/^(?![79][-/]11(?!\d))(\d{1,2})[-/](\d{1,2})(?![\d\-/%.]|\s*[个人天次件页章点分小年岁斤元块条遍位月号日周倍度层楼级届期集回])/, (m, t) => { const n = +m[1] >= 1 && +m[1] <= 12 && m[0].length > 3 ? tdDate(+m[1], +m[2], t) : null; return n === null || n > t + 180 ? null : { day: n }; }, true],
  [new RegExp(`^${TD_N2}[号日](?=${TD_DOES})`), (m, t) => tdDayOf(tdCount(m[1]) >= 1 ? tdNth(tdCount(m[1]), t) : null)],
  [new RegExp(`^${TD_N2}[号日]`), (m, t) => tdDayOf(tdCount(m[1]) >= 1 ? tdNth(tdCount(m[1]), t) : null), true],
];
const TD_READ_EN = [
  ['every\\s+(?:weekday|work ?day)s?|(?:on\\s+)?weekdays', () => ({ every: 'weekday' })],
  ['every\\s+day', () => ({ every: 'day' })], ['everyday', () => ({ every: 'day', bare: 'everyday' })], ['daily', () => ({ every: 'day', bare: 'daily' })],
  [`every\\s+${TD_EN}s?`, (m, t) => ({ every: 'week', day: tdComing(tdEnWd(m[1]), t) })],
  [`(?:every\\s+week|weekly)\\s+(?:on\\s+)?${TD_EN}s?`, (m, t) => ({ every: 'week', day: tdComing(tdEnWd(m[1]), t) })],
  ['every\\s+week', (m, t) => ({ every: 'week', day: t, wide: true })], ['weekly', (m, t) => ({ every: 'week', day: t, bare: 'weekly' })],
  ['(?:every\\s+month|monthly)\\s+on\\s+the\\s+(\\d{1,2})(?:st|nd|rd|th)?', (m, t) => (+m[1] >= 1 && +m[1] <= 31 ? { every: 'month', on: +m[1] } : null)],
  ['(?:the\\s+)?(\\d{1,2})(?:st|nd|rd|th)\\s+of\\s+(?:every|each)\\s+month', (m, t) => (+m[1] >= 1 && +m[1] <= 31 ? { every: 'month', on: +m[1] } : null)],
  ['(?:the\\s+)?(?:end|last\\s+day)\\s+of\\s+(?:every|each)\\s+month', (m, t) => ({ every: 'month', on: 31, day: tdMonthEnd(t), part: true })],
  ['every\\s+month', (m, t) => ({ every: 'month', on: tdYmd(t)[2], day: t, wide: true })], ['monthly', (m, t) => ({ every: 'month', on: tdYmd(t)[2], day: t, bare: 'monthly' })],
  ['(?:the\\s+)?day\\s+after\\s+tomorrow', (m, t) => ({ day: t + 2 })],
  ['today', (m, t) => ({ day: t })], ['tonight', (m, t) => ({ day: t, keep: true })], ['tomorrow|tmrw|tmr', (m, t) => ({ day: t + 1 })],
  [`this\\s+${TD_EN}`, (m, t) => tdThat('这', tdEnWd(m[1]), t)],
  [`this\\s+week\\s+(?:on\\s+)?${TD_EN}`, (m, t) => tdThat('这', tdEnWd(m[1]), t)], [`${TD_EN}\\s+(?:of\\s+)?this\\s+week`, (m, t) => tdThat('这', tdEnWd(m[1]), t)],
  [`next\\s+${TD_EN}`, (m, t) => tdThat('下', tdEnWd(m[1]), t)],
  [`next\\s+week\\s+(?:on\\s+)?${TD_EN}`, (m, t) => tdThat('下', tdEnWd(m[1]), t)], [`${TD_EN}\\s+(?:of\\s+)?next\\s+week`, (m, t) => tdThat('下', tdEnWd(m[1]), t)],
  ['(?:this|the)\\s+weekend', (m, t) => { const n = Math.max(t, tdMon(t) + 5); return { day: n, due: tdWd(n) === 5 ? Math.max(t, n - 1) : n, bare: /^the/i.test(m[0]) ? 'the weekend' : '' }; }], ['next\\s+weekend', (m, t) => ({ day: tdMon(t) + 12, due: tdMon(t) + 11 })],
  ['this\\s+week', (m, t) => ({ week: tdMon(t), wide: true })], ['next\\s+week', (m, t) => ({ week: tdMon(t) + 7, due: tdMon(t) + 6, wide: true })],
  ['(?:the\\s+)?(?:end|last\\s+day)\\s+of\\s+next\\s+month', (m, t) => ({ day: tdMonthEnd(t, 1) })],
  ['(?:the\\s+)?(?:end|last\\s+day)\\s+of\\s+(?:the\\s+|this\\s+)?month|month[- ]end', (m, t) => ({ day: tdMonthEnd(t), part: true })],
  ['(?:the\\s+)?(?:end|last\\s+day)\\s+of\\s+(?:the\\s+|this\\s+)?year', (m, t) => ({ day: tdOn(tdYmd(t)[0], 12, 31) })],
  ['next\\s+month\\s+on\\s+the\\s+(\\d{1,2})(?:st|nd|rd|th)?', (m, t) => tdNextMonth(+m[1], t)], ['(?:the\\s+)?(\\d{1,2})(?:st|nd|rd|th)\\s+of\\s+next\\s+month', (m, t) => tdNextMonth(+m[1], t)],
  ['next\\s+month', (m, t) => ({ day: tdMonthEnd(t) + 1, due: tdMonthEnd(t), wide: true })],
  ['(?:with)?in\\s+(\\d{1,3}|an?|one|two|three|four|five|six|seven|ten)\\s+(day|week)s?(?!\\s+(?:from|after|before|of|time)\\b)', (m, t) => ({ day: t + tdCount(m[1]) * (/^w/i.test(m[2]) ? 7 : 1) })],
  [`${TD_MONTHS}\\.?\\s+(\\d{1,2})(?:st|nd|rd|th)?(?:,?\\s+(\\d{4}))?`, (m, t) => tdAhead(m[3] ? tdOn(+m[3], tdEnMonth(m[1]), +m[2]) : tdDate(tdEnMonth(m[1]), +m[2], t), t)],
  [`(?:the\\s+)?(\\d{1,2})(?:st|nd|rd|th)?\\s+(?:of\\s+)?${TD_MONTHS}\\b(?:,?\\s+(\\d{4}))?`, (m, t) => tdAhead(m[3] ? tdOn(+m[3], tdEnMonth(m[2]), +m[1]) : tdDate(tdEnMonth(m[2]), +m[1], t), t)],
  ['(\\d{4})[-/](\\d{1,2})[-/](\\d{1,2})', (m, t) => tdAhead(tdOn(+m[1], +m[2], +m[3]), t)],
  ['(\\d{1,2})/(\\d{1,2})(?![/%.])', (m, t) => (/^(?:by|before|due|on|until)\s/i.test(m[0]) ? tdDayOf(tdDate(+m[1], +m[2], t)) : null)],
  ['the\\s+(\\d{1,2})(?:st|nd|rd|th)', (m, t) => { const n = +m[1] >= 1 ? tdNth(+m[1], t) : null; return n === null ? null : { day: n, bare: 'the nth' }; }],
  [TD_EN, (m, t) => ({ day: tdComing(tdEnWd(m[1]), t), bare: m[1].toLowerCase() })],
].map(([re, say]) => [new RegExp(`^(?:(by|before|due|on|until|for|at)\\s+)?(?:(?:later|early|late|mid|some\\s?time|any\\s?time|any\\s+day|first\\s+thing|eod|cob|(?:the\\s+)?end\\s+of\\s+(?:the\\s+)?(?:day|business))\\s+(?:on\\s+|in\\s+)?)?(?:${re})(?![A-Za-z0-9'’])`, 'i'), say]);
// (周五前, 月底之前, 这周内; not 周五前端评审, nor 今天内部分享)
const TD_BY = /^(?:之前|以前|前后|左右|前(?![端台后面期置言沿提往夕夜])|之内|以内|内(?![部容测存网外心]))/;
// (before next week, next month, the weekend: the day before it begins; 下个月内: that month's last)
const tdBy = (w, more) => (/前$|^before$/i.test(more) && w.due !== undefined ? { ...w, week: undefined, day: w.due } : /内$/.test(more) && w.within ? { ...w, day: w.within } : w);
// (what S begins with, when that is a day: how many letters of it, and what they say. The longest one counts)
function tdBegin(s, t) {
  let got = null;
  for (const [re, say, tight] of TD_READ) {
    const m = s.match(re), w = m && !tdMany(m[0], s.slice(m[0].length)) && say(m, t);
    if (!w) continue;
    const l = m[0].length + (/\d$/.test(m[0]) ? s.slice(m[0].length).match(/^\s*/)[0].length : 0), more = (s.slice(l).match(TD_BY) || [''])[0], at = l + more.length;
    const by = more && (s[at] === '去' || tdWordAt(s, at) !== null) ? more : '', n = by ? at : m[0].length;
    if ((by || tdWordAt(s, n) !== null) && (!got || n > got.n)) got = { n, tight: tight && !by, by: !!by, ...tdBy(w, by), wide: w.wide && !by };
  }
  for (const [re, say] of TD_READ_EN) {
    const m = s.match(re), w = m && say([m[0], ...m.slice(2)], t);  // (its first group is the word before: by, on)
    if (w && (!got || m[0].length > got.n)) got = { n: m[0].length, latin: true, by: /^(?:by|before|due|until)$/i.test(m[1] || ''), ...tdBy(w, m[1] || ''), bare: w.bare && !m[1] ? w.bare : '' };
  }
  return got;
}
// (the same day said twice is one: 12月28日周一, 周一（12-28）, 明天周六, friday jan 1. A weekday by itself goes by the date beside it)
const TD_MERE = new RegExp(`^(?:${TD_W}[一二三四五六日天]|(?:on\\s+)?${TD_EN})$`, 'i');
function tdHead(s, t) {
  const a = tdBegin(s, t), twice = a && a.last && !a.by ? s.slice(a.n).match(/^的?最后一天/) : null;
  if (twice) a.n += twice[0].length;
  const gap = a && !a.every && a.day !== undefined ? s.slice(a.n).match(/^\s*[,，(（]?\s*/)[0] : null;
  if (gap === null) return a;
  const at = a.n + gap.length, c = tdBegin(s.slice(at), t);
  if (!c || c.every || c.day === undefined) return a;
  const day = a.day === c.day ? a.day : tdWd(a.day) !== tdWd(c.day) ? null : TD_MERE.test(s.slice(0, a.n)) ? c.day : TD_MERE.test(s.slice(at, at + c.n)) ? a.day : null;
  if (day === null) return a;
  const shut = /[(（]/.test(gap) ? (s.slice(at + c.n).match(/^\s*[)）]/) || [''])[0].length : 0;
  return { ...c, day, n: at + c.n + shut, bare: '', keep: a.keep || c.keep, tight: c.tight && !shut };
}
// (B, followed by REST, is a day by itself and not a part of a word or of a name)
function tdFits(b, rest) {
  const next = rest[0] || '', apart = !next || /[\s,，:：、。;；]/.test(next);
  return b.bare ? /^\s*[:：,，]/.test(rest) : b.tight ? apart : b.latin ? apart || /[^\x00-\x7f]/.test(next) : !/^(?:[的是有没]|之后|以后|后(?![端台院续勤])|前[夕夜]|起(?![草床飞诉来跑身航])|为止)/.test(rest);
}
const TD_CLOCK = `(?:${TD_NUM}\\s*点(?:钟|半|[一二三]刻|${TD_NUM}分?)?|\\d{1,2}[:：]\\d{2})`, TD_PM = '(?:凌晨|清?早上?|早晨|上午|中午|下午|傍晚|晚上?|morning|noon|afternoon|evening|night)';
// (周三到周五, 周三和周五, 周一至五, 周三下午和周五上午: no day of its own)
const TD_AND = '(?:到|至|以?及|和|跟|与|或者?|还是|、|/|~|～|—|–|-|and\\b|to\\b|or\\b)\\s*', TD_ANY = `(?:每|这|本|下{1,2})?个?(?:${TD_W}[一二三四五六日天末]?|[明今][天早晚日]|大?后天|\\d|[一二三四五六七八九十]{1,3}[号日月]|月底|${TD_EN}\\b|today|tomorrow|tonight|next\\s|every\\s|${TD_MONTHS}\\s+\\d)`;
const TD_SPAN = new RegExp(`^\\s*(?:${TD_AND}${TD_ANY}|(?:到|至|~|～|—|–|-)\\s*(?:[一二三四五六日天]|[两几][次回遍个天]))`, 'i'), TD_SPANS = new RegExp(`^\\s*(?:${TD_PM}\\s*(?:${TD_CLOCK})?|${TD_CLOCK})\\s*${TD_AND}${TD_ANY.replace('|\\d|', '|\\d{1,2}[月号日]|')}`, 'i');
const TD_HOUR = new RegExp(`^(?:(?:凌晨|清?早上?|早晨|上午|中午|下午|傍晚|晚上?)\\s*(?:${TD_CLOCK})?|${TD_CLOCK})(?:\\s*(?:到|至|-|~)\\s*${TD_CLOCK})?[前后]?$|^at\\s+\\d{1,2}(?::\\d{2})?\\s*(?:am|pm)?$|^\\d{1,2}(?::\\d{2}\\s*(?:am|pm)?|\\s*(?:am|pm))$|^(?:morning|afternoon|evening|night|(?:at\\s+)?(?:noon|midnight)|(?:by\\s+)?(?:eod|cob|end\\s+of\\s+(?:the\\s+)?day))$`, 'i');
// (what follows on a week or a month, or on 周五前, and means another day than those alone: 第二个周五, 中旬, on the first friday; 月底前一天)
const TD_PART = /^\s*的?(?:第[\d一二三四五六七八九十]|倒数|[1-7]{2,7}(?![\d\s点:：时个公人次元分小千米天块条%度A-Za-z])|[一二三四五六七八九]?十[一二三四五六七八九]?(?![一二三四五六七八九点个])|[上中下]旬|月?中(?![秋午])|最后|[头前后][\d一两二三四五]|工作日)/;
// (and on the end of a month, a weekend: 倒数第二天, 第一周, not 最后冲刺, 十点)
const TD_PARTED = /^\s*的?(?:第[\d一二三四五六七八九十]|倒数|[上中下]旬|最后(?:一个?|[两几三\d]个?|的)?(?:天|日|周|星期|礼拜|工作日|交易日)|[头前后][\d一两二三四五]|工作日|[这那](?:[几两三]天|周|个?星期|个?礼拜)|\d+\s*[号日])/;
const TD_ORDER = 'first|second|third|fourth|fifth|last|final', TD_PARTEN = new RegExp(`^\\s*(?:(?:on|in|by|before|after|from|until|around)\\s+(?:the\\s+)?(?:${TD_ORDER}|\\d)|(?:the\\s+)?(?:${TD_ORDER})\\s+(?:day|week|work|business|${TD_EN}))`, 'i');
const TD_SOMUCH = /^(?:\d+|[一两二三四五六七八九十半几]+)个?(?:天|日|晚|夜|周|星期|礼拜|工作日|月|小时|分钟|年)/;
const TD_EXCEPT = new RegExp(`除(?:了|外|去|周|星期|礼拜|节|假|\\d)|不含|不包括|\\b(?:except|excluding|apart\\s+from|unless|but\\s+(?:not|on|for|weekends?|${TD_EN}))\\b`, 'i');
// ---- what is said beside a rule. That it begins later, ends, is left out now and then, is for some of the days only, or
// that there is another one: 从下周开始, 吃三天, 周末除外, 隔周, 周四交纪要. It is not that rule alone then, and nothing is read
const TD_CN = '(?:\\d+|[一两二三四五六七八九十百几]+)', TD_UNIT = '(天|日|晚|夜|周|星期|礼拜|月|季度|年)', TD_DAYS = { 周: 7, 星期: 7, 礼拜: 7, 月: 31, 季度: 92, 年: 365, week: 7, month: 31, year: 365 };
// (a day by its name; one said from today on, or from the day itself on, as in 每周五写下周计划; a time of the year)
const TD_BYNAME = `(?:${TD_W}[一二三四五六日天末]|双休|工作日|${TD_CN}\\s*(?:月(?![饼亮球经子])(?:\\s*${TD_CN}[号日]?)?|${TD_HAO}(?![游元常均本语记报用]))|月[初中底末](?![秋午])|年[初底末]|[上中下]旬)`;
const TD_FROMNOW = `(?:[今明][天日]|大?后天|(?:这|本|下{1,2})个?(?:${TD_W}[一二三四五六日天末]?|月[初底末]?|季度|学期)|[明后]年|[年节]后)`, TD_TIME = '(?:春节|元旦|国庆|中秋|五一|过年|放假|开学|考试|期末|[寒暑]假|寒暑假|假期|节假日|节日|学期|[春夏秋冬][天季]|[雨旺淡]季)';
const TD_WHOSE = `(?!(?:${TD_PM})?的)`, TD_LINK = '(?:但是?|不过|其中|只有?|每?逢|如?遇|如果|除了?|到|从|等|另外|然后|再|直(?=到)|和|及|以及|或者?|改|换|那|就|要不|不然|还是|最[晚迟])*';
// (开始 at the end of what is said, and not 9点开始, nor 从头开始; 下周开始, 2月起, not 起床)
const TD_ENDS = new RegExp(`(?:^|[^点分半刻钟的头零新\\d午上])开始(?=$|[\\s,，。;；!！?？)）])|(?:[天日号月年周期初底末旬]|${TD_W}[一二三四五六日天末]|开学)[以之]?后?[就再才]?(?:开始|起(?![床草飞点立来身伏诉航名]))(?!的)|为止|截[止至]到|直到(?!\\s*(?:${TD_PM})?\\s*${TD_CLOCK})|[就再才]停|暂停|不用了|就不用|期间|(?:结束|毕业|到期|出院|完工)[以之]?前|(?:从|自|打|到|至|等|过了|跳过)\\s*(?:${TD_BYNAME}|${TD_FROMNOW}|${TD_TIME})${TD_WHOSE}|${TD_FROMNOW}(?:再|才|停|截止|结束)`);
const TD_GAPS = new RegExp(`隔\\s*(?:${TD_CN}个?)?(?:天|日|周|星期|礼拜|月|年|次)|大小周|轮流|轮着|交替|[单双](?:周|日|数|月)(?![元语据字])|(?:^|[\\s,，。;；])[单双]号|(?:一?共|总共|共计|满|凑够?)\\s*${TD_CN}\\s*[次回遍期节堂]|(?:连续?|坚持|持续|一?共|总共|共计|满|为期|最多)[^\\d\\s,，一两二三四五六七八九十百几半]{0,4}(?:${TD_CN}个?半?|半个?)${TD_UNIT}(?![前后内的级])`);
const TD_WDEN = '(?:(?:mon|tues|wednes|thurs|fri|satur|sun)days?|weekends?|weekdays?)', TD_DAYEN = `(?:${TD_WDEN}|${TD_EN}|${TD_MONTHS}|today|tonight|tomorrow|(?:next|this)\\s+\\w+|\\d{1,2}(?:st|nd|rd|th)|\\d{4}-\\d|(?:end|start|beginning|middle)\\s+of|new\\s+year|christmas|easter|spring|summer|autumn|fall|winter|school|holidays?)`;
const TD_ENDSEN = new RegExp(`\\b(?:start(?:s|ing)?|begin(?:s|ning)?|from|since|as\\s+of|until|till?|through|thru|ends?|ending|stop(?:s|ping)?|skip(?:s|ping)?|paus(?:e|ing))\\s+(?:(?:on|in|at|with|the|early|late|mid)[\\s-]+)*${TD_DAYEN}\\b(?!['’]s)|(?:[,;(&/]|\\b(?:and|or|but|not|no|on|also|plus|then))\\s*(?:(?:on|not|no|the|also|only|then)\\s+)*(?:${TD_WDEN}\\b(?!['’]s)|${TD_EN}(?=\\s*(?:$|[,;)&/]|off\\b|only\\b)))|\\bevery\\s+(?:other|second|third|\\d+\\w*)\\b|\\b(?:alternat(?:e|ing)|odd|even)\\s+(?:day|week|month|${TD_EN})s?\\b|\\b(?:bi-?(?:weekly|monthly)|fortnight(?:ly)?)\\b|\\bfor\\s+\\d+\\s+times\\b|\\b\\d+\\s+times\\s+(?:in\\s+)?total\\b|[,;]\\s*(?:and\\s+|then\\s+)?(?:every|each)\\s+(?:day|week|month|${TD_EN})|\\b(?:until|till)\\s+(?!\\d{1,2}(?::\\d{2})?\\s*(?:am|pm)?\\b|noon|midnight|late)`, 'i');
const TD_FOR = /\bfor\s+(?:(?:the|only|just|about|another|next|first|last|rest|of)\s+)*(\d+|an?|one|two|three|four|five|six|seven|eight|nine|ten|twelve|few|couple\s+of)\s+(day|night|week|month|year)s?\b/ig;
// (so many days that they are more than one time of the rule: 每天吃药，吃三天; 吃三天后复查; 跑完一个月奖励自己. Not 每周五回家住两天,
// nor 每天准备第二天, 每周日看7天的数据)
const TD_SOLONG = new RegExp(`(^|[^下上这本每前后第近去来隔\\d一两二三四五六七八九十百几半])(?:(${TD_CN})个?(半?)|(半)个?)${TD_UNIT}(?=$|停|休|再|就|即|左右|以上|[以之]?后(?![的端台])|一(?:轮|个?疗程))`), TD_FULL = new RegExp(`([完满够足]了?)(?:(${TD_CN})个?(半?)|(半)个?)${TD_UNIT}(?!的)`), TD_TWICE = new RegExp(`${TD_CN}[次回遍]$`), TD_NOMORE = new RegExp(`(?:取消|作废|停办|停开|不[开办去做上用来搞弄]了?)(?:[一两]次)?$|(?:^|[^第\\d一二三四五六七八九十])${TD_CN}期$`);
const TD_AGAIN = `每隔?(?:${TD_CN})?个?(?:天|周|星期|礼拜|月|年|季|工作日|[早晚])`, TD_HEADED = new RegExp(`^${TD_LINK}(?:${TD_BYNAME}|${TD_FROMNOW}|${TD_TIME}|${TD_AGAIN}|(?:${TD_CN}个?半?|半个?)${TD_UNIT}[以之]?后)${TD_WHOSE}`), TD_DATED = new RegExp(`${TD_CN}\\s*(?:月(?![饼亮球经子])|${TD_HAO}(?![游元常均本语记报用]))|月[初中底末](?![秋午])|年[初底末]|[上中下]旬`, 'g');
const TD_WEEKED = new RegExp(`(^|[^下上这本每个第一两二三四五六七八九十几\\d])(${TD_W}[一二三四五六日天末]|双休日?|工作日)`, 'g'), TD_SECOND = new RegExp(`每(?:个?${TD_W}[一二三四五六日天末]|个?月(?:[底初末]|\\s*${TD_CN}[号日])|(?:天|个?(?:${TD_W}|月|年))(?!的|计划|总结|小结|例会|报|会|数据|任务|安排|目标|复盘|菜|账|汇总|开销|支出|进度|人))`);
// (TEXT, beside a rule that comes back EVERY so often, says that. In parts, from mark to mark: one that begins with a day
// is about when; a day further on in one may be what it is about, as in 每周五写下周计划)
function tdLimits(text, every) {
  const period = TD_DAYS[every] || 1;
  if ([TD_EXCEPT, TD_ENDS, TD_GAPS, TD_ENDSEN, TD_SECOND].some(re => re.test(text)) || [...text.matchAll(TD_FOR)].some(m => (tdCount(m[1]) || 3) * (TD_DAYS[m[2].toLowerCase()] || 1) > period)) return true;
  return text.replace(/^[\s,，:：、。;；(（]+/, '').split(/[\s,，、。;；:：!！?？()（）]+/).some((c, k) => {
    const long = c.match(TD_SOLONG) || c.match(TD_FULL), n = long && (long[4] ? .5 : (tdCount(long[2]) || 3) + (long[3] ? .5 : 0)) * (TD_DAYS[long[5]] || 1);
    if ((long && n > period) || TD_NOMORE.test(c) || (k && (TD_HEADED.test(c) || (period > 1 && TD_TWICE.test(c))))) return true;
    const after = m => c.slice(m.index + m[0].length), whose = m => (k ? /^\S{0,2}的/ : /^\S{0,4}的/).test(after(m));  // (周五的会, 周一例会的纪要: which one)
    if ([...c.matchAll(TD_DATED)].some(m => !whose(m))) return true;
    // (每周日准备周一早餐, 每周五做周末计划: what it is about, too; 每天写日报周五写周报 is not)
    return [...c.matchAll(TD_WEEKED)].some(m => !whose(m) && (period === 1 || /[和及跟与或到至从除改换]/.test(m[1]) || /^[再也才不停休]/.test(after(m))));
  });
}
// ---- another day beside a day: 明天不用去了，后天再去, 今天太晚了，明天打电话. Which is meant is not known here. (TD_NOT: not, no more)
const TD_NOT = /不(?!忘|要忘|锈|动产|同|断|过)|没(?!有?忘)|别(?!忘|[墅人的针])|取消|作废|算了|来不及|赶不上|推[迟后]|延[期后迟]|顺延|挪|改[期天到为成至]|换[到成]|暂?停(?![车放留])|\bnot\b(?!\s+forget)|n['’]t\b(?!\s+forget)|\bno\b|cancel|instead|rather|\bskip|postpon|resched|\bmoved?\b|\boff\b/i;
const TD_NOTTHEN = new RegExp(`(?:改|换|挪|移|调|等|就|则|或者?|还是|要不|不然|不如)\\s*(?:${TD_BYNAME}|${TD_FROMNOW})${TD_WHOSE}|(?:${TD_BYNAME}|${TD_FROMNOW})[先再才就也]|(?:${TD_NOT.source})[^,，。;；]*?(?:${TD_BYNAME}${TD_WHOSE}|${TD_FROMNOW}${TD_WHOSE}|\\b${TD_WDEN}\\b(?!['’]s)|\\b(?:today|tomorrow)\\b(?!['’]s))`, 'i');
const TD_AGAINST = new RegExp(`^(?:${TD_AGAIN}${TD_WHOSE}|(?:every|each)\\s|(?:daily|weekly|monthly|yearly)\\s*(?:$|[,;.)]))`, 'i'), TD_SOOFTEN = new RegExp(`${TD_AGAIN}\\s*${TD_CN}\\s*[次回遍]`);
const TD_LINKED = new RegExp(`^${TD_LINK}(?:(?:and|then|or|but|so|else|maybe|rather|instead)\\s+)*`, 'i'), TD_ITSOWN = new RegExp(`^(?:${TD_PM})?\\s*(?:的|['’]s)`), TD_COUNTED = new RegExp(`^(?:${TD_CN}|半)(?:天|周|年|个?(?:星期|礼拜)|个半?月)|^${TD_CN}日[以之]?[后内]|^(?:with)?in\\s`, 'i');
// (after the day A one heads a part of the REST, or stands after a 不, a 改. Before a day, though, is before it: 周五前订餐厅，
// 周日聚餐. And 三天后 goes on from A)
function tdAnother(rest, a, t, isOff) {
  if (TD_NOTTHEN.test(rest) || TD_SOOFTEN.test(rest)) return true;
  for (const m of rest.matchAll(/[,，。;；!！?？（(]\s*|[^\x00-\x7f]\s+|\s+[-–—]\s+/g)) {
    const at = m.index + m[0].length, link = rest.slice(at).match(TD_LINKED)[0], c = rest.slice(at + link.length), b = tdBegin(c, t);
    if (TD_AGAINST.test(c)) return true;
    if (!b || b.tight || /^(?:mon|tues?|wed|thu(?:rs?)?|fri|sat|sun)$/.test(b.bare || '') || isOff(c.slice(0, b.n)) || TD_ITSOWN.test(c.slice(b.n)) || (!b.every && b.day === a.day && b.week === a.week)) continue;
    if (link || !(a.by || TD_COUNTED.test(c)) || TD_NOT.test(rest.slice(0, at))) return true;
  }
  return false;
}
// (a day of it named further on: 每周和小王开会，周三, every month pay rent on the 5th)
const TD_NAMED = new RegExp(`${TD_W}[一二三四五六日天末]|\\d\\s*[号日]|[一二三四五六七八九十][号日]|月[初中底末]|[上中下]旬|工作日|\\b(?:${TD_EN}|\\d{1,2}(?:st|nd|rd|th)|weekends?)\\b`, 'i');
// (from that day on, again and again: 明天开始每天跑步)
const TD_FROM = /^\s*开始\s*每|^\s*每(?!个?人)|^\s*(?:start(?:ing)?\s+)?(?:every|each)\b/i;
// (what is to be put on another day: the one it begins with is that of the thing, not of the task. 周三会议改到周四)
const TD_MOVED = new RegExp(`(?:改[到为至成]|[挪移延调换]到|提前到)(?=\\s*(?:$|${TD_BYNAME}|${TD_FROMNOW}|${TD_TIME}|${TD_PM}|${TD_CLOCK}))|推迟|延期|延后|\\b(?:reschedul|postpon|mov(?:e|ed|ing)\\b.*\\bto\\b)`, 'i');
// (before a day at the end: it is one of several, or the words mean another day: this monday, gone by; from friday on; Black Friday)
const TD_ELSE = new RegExp(`(?:[到至和或从自每第隔、~～—–-]|[改换变调]成|改为?|除了?|\\b(?:to|and|or|this|next|past|every|each|other|of|the|before|after|since|from|than|not|no|a|an|at|except|but|excluding|black|good|cyber|easter|palm|ash|super|fat|usa|${TD_ORDER}))$`, 'i');
// (before 12-28, that make it a number of theirs: room 12-28, 进度 10/12)
const TD_ITS = /(?:\b(?:pr|issues?|rooms?|pages?|chapters?|items?|versions?|parts?|sections?|steps?|scores?|ratio|tickets?|build|seats?|row|flight|unit|no|[a-z])\.?|进度|比分|比例|版本|房间|编号|单号|页码|章节|完成度?|看完|读完|第)$/i;
// (words that come back by a rule not known here, or not of the day beside them: every two weeks, 每两周, 每年)
const TD_RULED = new RegExp(`每[^\\s的]{0,4}?(?:天|周|星期|礼拜|月|年|季)(?!的)|\\b(?:every|each)\\s+(?:\\w+\\s+){0,2}(?:day|week|weekday|month|quarter|year|${TD_EN})s?\\b`, 'i');
// (it begins, or ends, with a rule that is none of those known here: 每周一三五健身, 每两天浇花, 例会 隔周三, review every other day)
const TD_UNKNOWN = new RegExp(`^(?:${TD_AGAIN}|隔[天日周月]|(?:every|each)\\s+(?:(?:other|second|third|last|\\d+\\w*|two|three|four|six)\\s+)?(?:day|week|month|quarter|year|${TD_EN})s?\\b)(?![一二三四五六日天末]?的)|[\\s,，](?:${TD_AGAIN}|隔[天日周月])[一二三四五六日天、和]{0,6}$|\\s(?:every|each)\\s+(?:\\w+\\s+)?(?:day|week|month|quarter|year|${TD_EN})s?$`, 'i');
// (SAID, words of a day that begin at I in S, is a name by its capitals: China Daily, The Day After Tomorrow)
const tdIsName = (s, i, said) => /[a-z]/.test(s) && (said.match(/[A-Za-z]+/g) || []).some((w, k) => /^[A-Z][a-z]/.test(w) && (i > 0 || k > 0) && !new RegExp(`^(?:${TD_EN}|${TD_MONTHS})$`, 'i').test(w));
const tdStart = (s, i) => i === 0 || (/[\s,，、。;；:：(（]/.test(s[i - 1]) && !/\s/.test(s[i]));
const tdEndsInDay = (s, t) => { for (let i = Math.max(0, s.length - 40); i < s.length; i++) { const b = tdStart(s, i) ? tdBegin(s.slice(i), t) : null; if (b && b.n === s.length - i && !/^s(?:at|un)$/.test(b.bare || '')) return true; } return false; };
// What is written: { title, said, day, span, every, on }. `said` is the words read as a day, '' when there are none;
// OFF are words that are no day, as the person said, nor a part of them. A day is read only when something besides it is left to do.
// `dim`: a day is said, and not which one, as far as is understood here.
function tdRead(text, t, off) {
  const s = String(text || '').trim(), none = { title: s, said: '', day: '', span: '', every: '', on: 0 }, isOff = said => tdL(off).some(o => o.includes(said) || said.includes(o)), dim = () => ({ ...none, dim: !tdL(off).length });
  const of = (w, said, rest) => {
    const title = w.keep ? s : TD_HOUR.test(rest.trim()) ? '' : rest.replace(/^[\s,，:：、。;；]*(?:[-–—]+(?:\s+|(?=[^\x00-\x7f])))?|[\s,，:：、。;；(（]+$/g, '');
    if (!title || isOff(said)) return null;
    const open = (title.match(/([(（])[^()（）]*$/) || [])[1], shut = open === '(' ? ')' : '）';  // (a day taken out of brackets that hold more: they are shut again)
    const day = w.week !== undefined ? w.week : w.day;
    return { title: open && s.includes(shut) ? title + shut : title, said, day: day === undefined ? '' : tdIso(day), span: w.week !== undefined ? 'week' : day === undefined ? '' : 'day', every: w.every || '', on: w.on || 0 };
  };
  const a = tdHead(s, t);
  if (a) {
    const said = s.slice(0, a.n), rest = s.slice(a.n), more = rest.replace(/^[\s,，:：、(（]+/, ''), b = tdBegin(more, t);
    // (it is said on, and that means another day, or some of them only: nothing is read)
    if ((a.wide && (TD_PART.test(more) || TD_PARTEN.test(more) || (a.every ? TD_NAMED.test(rest) : tdEndsInDay(rest, t)))) || (a.part && (TD_PARTED.test(more) || TD_PARTEN.test(more))) || (a.by && TD_SOMUCH.test(rest)) || (a.every ? tdLimits(rest, a.every) : TD_FROM.test(rest) || tdAnother(rest, a, t, isOff)) || TD_MOVED.test(rest) || (b && !isOff(more.slice(0, b.n)) && (tdFits(b, more.slice(b.n)) || (a.wide && b.bare)))) return a.bare || !tdFits(a, rest) ? none : dim();
    const some = TD_SPAN.test(rest) || TD_SPANS.test(rest), got = tdFits(a, rest) && !some && !tdIsName(s, 0, said) ? of(a, said, rest) : null;
    if (got || some) return got || dim();
  }
  // (at the end: the longest tail that is a day whole, or a day and its hour, which stays in the words: 看牙 明天上午10点)
  const end = s.replace(/[\s。.!！)）]+$/, '');
  for (let i = Math.max(1, end.length - 40); i < end.length; i++) {
    if (!tdStart(end, i)) continue;
    const b = tdHead(end.slice(i), t), before = end.slice(0, i).replace(/[\s(（]+$/, ''), hour = b ? end.slice(i + b.n).trim() : '';
    if (!b || (hour && !TD_HOUR.test(hour)) || b.bare === 'sat' || b.bare === 'sun' || (b.tight && /^\d+[-/]/.test(end.slice(i)) && TD_ITS.test(before))) continue;
    const said = end.slice(i, i + b.n), to = before.replace(/[\s,，]+$/, '');
    // (the day before friday, two days before the end of the month)
    if (TD_ELSE.test(to) || (/^before\s/i.test(said) && /\b(?:day|night|morning|evening|week|month|hour)s?$/i.test(to)) || tdIsName(end, i, said)) return none;
    if ((!b.every && TD_RULED.test(to)) || (b.every && tdLimits(to, b.every)) || to.split(/[,，。;；]/).some(c => tdEndsInDay(c, t))) return dim();
    const got = of(/^[早晚]$|^(?:at\s+(?:noon|midnight)|\D*[a-z])$/i.test(hour) ? { ...b, keep: true } : b, said, hour ? `${before.replace(/[\s,，、;；:：]+$/, '')} ${hour}` : before);
    if (got) return got;
  }
  return TD_UNKNOWN.test(end) ? dim() : none;
}
// (the day a rule begins on that says none: today, or its first day after)
function tdFirst(r, t) {
  if (r.every === 'weekday') return t + [0, 0, 0, 0, 0, 2, 1][tdWd(t)];
  if (r.every !== 'month' || !r.on) return t;
  const at = k => Math.min(tdMonthEnd(t, k - 1) + r.on, tdMonthEnd(t, k));
  return at(0) >= t ? at(0) : at(1);
}
const tdWords = r => [r.every ? tdRule(r) : r.span === 'week' ? tdWeekWord(tdNum(r.day)) : tdDayWord(tdNum(r.day)), !r.every && r.span === 'day' && Math.abs(tdNum(r.day) - tdToday()) > 0 && tdMd(tdNum(r.day)) !== tdDayWord(tdNum(r.day)) ? tdMd(tdNum(r.day)) : ''].filter(Boolean).join(' ');

// ---------- projects and lists ----------
const tdKind = key => (key.startsWith('m:') ? 'project' : key.startsWith('s:') ? 'session' : key.startsWith('w:') ? 'space' : key);
// (the projects of a workspace, as its own page has them: the one that moved last first)
const tdSpace = id => { const sp = kSpace(id); return sp ? plProjs(sp).filter(x => x.id) : []; };
const tdWhere = p => (p.matter ? 'm:' + p.matter : p.list ? 'l:' + p.list : ''), tdSamePlace = (a, b) => tdWhere(a) === tdWhere(b);
const tdPlaceOf = v => (v.startsWith('m:') ? { matter: v.slice(2), list: '' } : v.startsWith('l:') ? { matter: '', list: v.slice(2) } : { matter: '', list: '' });
function tdPlaceName(p) {
  if (!p.matter) return p.list || '';
  const at = ((TD.v || {}).places || []).find(x => x.matter === p.matter), row = at ? null : ((TD.v || {}).rows || []).find(x => x.matter === p.matter && x.where), m = at || row ? null : dkMatter(p.matter);
  return at ? at.name : row ? row.where : m ? m.title : tt('一个项目', 'A project');
}
// (those with something on them first, then by name)
function tdPlaces() {
  const v = TD.v || { places: [], lists: [], rows: [] }, n = new Map();
  for (const x of v.rows) if (x.matter) n.set(x.matter, (n.get(x.matter) || 0) + 1);
  return v.places.slice().sort((a, b) => (n.has(b.matter) ? 1 : 0) - (n.has(a.matter) ? 1 : 0) || a.name.localeCompare(b.name));
}
function tdPlaceSel(attr, p, say) {
  const now = tdWhere(p), at = tdPlaces(), lists = ((TD.v || {}).lists || []), opt = (v, name) => `<option value="${esc(v)}"${v === now ? ' selected' : ''}>${esc(name)}</option>`;
  const known = !now || at.some(x => 'm:' + x.matter === now) || lists.some(l => 'l:' + l === now);
  return `<select class="td-sel" ${attr} aria-label="${tt('放在哪个项目或清单', 'Which project or list')}">${opt('', say)}${known ? '' : opt(now, tdPlaceName(p))}
    ${at.length ? `<optgroup label="${tt('项目', 'Projects')}">${at.map(x => opt('m:' + x.matter, x.name)).join('')}</optgroup>` : ''}${lists.length ? `<optgroup label="${tt('自己的清单', 'Your own lists')}">${lists.map(l => opt('l:' + l, l)).join('')}</optgroup>` : ''}
    <option value="+">${tt('新清单…', 'New list…')}</option></select>`;
}
const tdNaming = attr => `<input type="text" class="td-new" ${attr} maxlength="40" placeholder="${tt('清单的名字，比如：生活', 'Its name, such as: Home')}" aria-label="${tt('新清单的名字', 'The new list’s name')}">`;

// ---------- the line to write in ----------
// (`to`: where one goes that says nothing of a day; `place`: chosen under the line, and kept for the next; `tag`: by #,
// for this one; `off`: words of it that are no day, as the person said; `src`: the session it came to mind in, when it was
// taken back from there; `sel`: which of the names offered; `up`: it was called for, where it is not there from the start)
function tdBox(key) {
  if (!TD.box.has(key)) TD.box.set(key, { text: '', to: 'today', place: null, tag: null, off: [], src: '', sel: 0, up: false, shut: false });
  return TD.box.get(key);
}
// (what one put down there is of, when nothing else is said)
function tdHome(key) {
  if (key.startsWith('m:')) return { matter: key.slice(2), list: '' };
  if (key.startsWith('w:')) return { matter: (tdSpace(key.slice(2))[0] || {}).id || '', list: '' };
  const k = key.startsWith('s:') ? kOf(key.slice(2)) : null;
  return { matter: (k && k.matter && k.matter.id) || '', list: '' };
}
// (what is up for it changes with what goes on; while the person is at the line, or has words in it, it is what they were shown when they began)
function tdBoxPlace(key, b = tdBox(key)) { if (!b.text && TD.hot !== key) b.home = null; return b.tag || b.place || (b.home = b.home || tdHome(key)); }
// (the name begun with # at the caret: where it begins, where it ends, its letters. #12 is a number, C# is a language)
function tdTag(text, at) {
  const m = text.slice(0, at).match(/(^|[^A-Za-z0-9&/#])#([^\s#]{0,40})$/);
  if (!m || /^\d+$/.test(m[2])) return null;
  const from = at - m[2].length - 1, more = text.slice(at).match(/^[^\s#]*/)[0];
  return { from, to: at + more.length, q: m[2] + more };
}
function tdChoices(q) {
  const low = q.toLowerCase(), all = [...tdPlaces().map(p => ({ matter: p.matter, list: '', name: p.name })), ...((TD.v || {}).lists || []).map(l => ({ matter: '', list: l, name: l }))];
  const hit = all.map(p => [p, p.name.toLowerCase().indexOf(low)]).filter(x => x[1] >= 0).sort((a, b) => (a[1] ? 1 : 0) - (b[1] ? 1 : 0)).map(x => x[0]).slice(0, 7);
  return q && !all.some(p => p.name.toLowerCase() === low) ? [...hit, { matter: '', list: q.slice(0, 40), name: q.slice(0, 40), fresh: true }] : hit;
}
// (what is written in B: a name begun with # at its end that is one there is, whole, is that one, and need not be picked;
// `text`, the rest, is read)
function tdLine(b) {
  const tag = b.tag ? null : tdTag(b.text, b.text.length), whole = tag && tdChoices(tag.q).find(p => !p.fresh && p.name.toLowerCase() === tag.q.toLowerCase());
  const text = whole ? b.text.slice(0, tag.from) + b.text.slice(tag.to) : b.text;
  return { whole, text, r: tdRead(text, tdToday(), b.off) };
}
function tdMenu(key) {
  const b = tdBox(key), el = document.getElementById(`tdIn-${key}`);
  if (TD.hot !== key || b.shut || !el || el !== document.activeElement) return null;
  const tag = tdTag(b.text, el.selectionStart === null ? b.text.length : el.selectionStart), list = tag ? tdChoices(tag.q) : [];
  return list.length ? { tag, list, on: Math.max(0, Math.min(b.sel, list.length - 1)) } : null;
}
const tdMenuHtml = m => (m ? m.list.map((p, i) => `<button type="button" role="option" tabindex="-1" aria-selected="${i === m.on}" class="${i === m.on ? 'on' : ''}" data-td-pick="${i}"><span>${esc(p.name)}</span><small>${p.fresh ? tt('新清单', 'New list') : p.matter ? tt('项目', 'Project') : tt('清单', 'List')}</small></button>`).join('') : '');
function tdUnder(key) {
  const b = tdBox(key), kind = tdKind(key), { r } = tdLine(b), to = r.said ? '' : b.to, p = tdBoxPlace(key, b);
  if ((kind !== 'page' || phone()) && !b.text && TD.hot !== key && TD.naming !== 'b:' + key) return '';
  const place = TD.naming === 'b:' + key ? tdNaming('data-td-listname') : b.tag ? `<button type="button" class="td-said" data-td-untag title="${tt('不放在这里', 'Not there')}"><span>${esc(b.tag.name || tdPlaceName(b.tag))}</span><i aria-hidden="true">×</i></button>`
    : kind === 'project' && !b.place ? '' : tdPlaceSel('data-td-place', p, tt('项目或清单', 'Project or list'));
  return `<span class="td-when" role="group" aria-label="${tt('放在哪天', 'When')}">${r.said ? `<button type="button" class="td-said" data-td-off title="${esc(tt(`把「${r.said}」当成日期了：点一下改回文字`, `“${r.said}” is read as a day: press to leave it in the words`))}"><span>${esc(tdWords(r))}</span><i aria-hidden="true">×</i></button>` : ''}
    ${TD_TO.map(w => `<button type="button" data-td-to="${w}" aria-pressed="${to === w}" class="${to === w ? 'on' : ''}">${tt(...TD_AT[w])}</button>`).join('')}</span>${place}${r.dim ? `<span class="td-hint dim">${tt('没看懂是哪天，按选中的放', 'Day not understood: it goes where chosen here')}</span>` : `<span class="td-hint">${tt('回车记下', 'Enter adds it')}</span>`}`;
}
function tdBoxHtml(key) {
  const b = tdBox(key), id = `tdIn-${key}`, kind = tdKind(key);
  const say = kind === 'project' ? tt('这个项目要做的一件事', 'Something to do on this project') : kind === 'session' ? tt('记一件事，记着是在这条会话里想到的', 'Note one down, as thought of in this session') : kind === 'space' ? tt('给这里的项目加一件事，写 #名字 换一个项目', 'Something to do on a project here; #name picks another') : tt('加一件事，比如：周五前把合同寄出去 #生活', 'Add a task, such as: send the contract by friday #home');
  return `<div class="td-b"${kind === 'session' && !b.up ? ' hidden' : ''}><div class="td-in"><i class="p" aria-hidden="true">${I.plus}</i><input type="text" id="${esc(id)}" data-td-in maxlength="2000" value="${esc(b.text)}" placeholder="${esc(say)}" aria-label="${esc(say)}" autocomplete="off" enterkeyhint="done">${micBtn(id)}<button type="button" class="td-go" data-td-add aria-label="${tt('记下', 'Add it')}" title="${tt('记下（回车）', 'Add it (Enter)')}">${TD_ENTER}</button></div>
    <div class="td-menu" role="listbox" aria-label="${tt('项目和清单', 'Projects and lists')}" hidden></div><div class="td-u"></div></div>`;
}
// What is put down here has its id from here: sent once more, when no answer came, it is on the list once. Until the deck
// has it, it stays in this browser too, and goes when the deck answers again, whatever became of the page meanwhile. Only
// one that was refused is the person's again, to put right or to leave (it stands under the line until they take it back
// into it, and nothing else does): of another nobody knows yet whether it is there.
// (Of each: `key`, the line it was written in; `was`: the words there, less the name begun with #, and what was chosen
// under them; `at`: the project or list it is for; `what` it is, as it is sent; `no`: why it was refused; `lost`: no answer came)
const TD_OUT = 'deck.todoOut.';
const tdNewId = () => `d-${[...crypto.getRandomValues(new Uint8Array(5))].map(x => x.toString(16).padStart(2, '0')).join('')}`;
TD.me = tdNewId().slice(2);
function tdOut(id, u) {
  if (u) TD.unsent.set(id, u); else TD.unsent.delete(id);
  try { if (u) localStorage.setItem(TD_OUT + id, JSON.stringify({ key: u.key, what: u.what, was: u.was, at: u.at, no: u.no })); else localStorage.removeItem(TD_OUT + id); } catch {}
}
function tdOutRead() {
  let all = [];
  try { all = Object.keys(localStorage).filter(k => k.startsWith(TD_OUT)); } catch {}
  for (const k of all) try {
    const id = k.slice(TD_OUT.length), u = tdO(JSON.parse(localStorage.getItem(k))), no = tdS(u.no);
    if (TD_ID.test(id) && tdS(tdO(u.what).title) && tdS(u.key)) TD.unsent.set(id, { key: u.key, what: u.what, was: tdO(u.was), at: tdO(u.at), no, lost: !no });
  } catch {}
  if (TD.unsent.size) tdSoon(1500);
}
// (another window of this browser sent it, or took it back: it is not this one's to send any more. Refused there, it is refused)
window.addEventListener('storage', e => {
  const id = tdS(e.key).startsWith(TD_OUT) ? e.key.slice(TD_OUT.length) : '', u = TD.unsent.get(id);
  if (!u) return;
  if (tdS(e.newValue)) { try { u.no = tdS(tdO(JSON.parse(e.newValue)).no) || u.no; } catch {} if (u.no) u.lost = false; } else TD.unsent.delete(id);
  if (S) render();
});
async function tdSend(id) {
  const u = TD.unsent.get(id);
  if (!u || u.going || u.no) return;
  u.going = true;
  const slow = setTimeout(() => { u.slow = true; render(); }, 900), j = await tdDo(u.body || (u.body = { do: 'add', id, ...u.what }), true);
  clearTimeout(slow);
  u.going = u.slow = false;
  if (TD.unsent.get(id) !== u) { render(); return; }  // (another window had to do with it meanwhile)
  if (j.lost) { if (!u.lost) tdNo(j); u.lost = true; tdSoon(5000); render(); return; }
  if (!j.ok) {
    u.lost = false; u.no = tdS(j.msg) || tt('没记下', 'Not put down');
    tdOut(id, u); toast(u.no, false); render();
    return;
  }
  tdOut(id);
  TD.fresh = id;
  setTimeout(() => { if (TD.fresh === id) { TD.fresh = ''; render(); } }, 1600);
  render();
  tdSay({ id, key: u.key, say: (zh, en) => tt(`记下了，在「${zh}」里`, `Added, under ${en}`) });
}
// (one that was refused, back in the line KEY, before what is being written there: for the project or the list it was for, and
// of the session it came to mind in, whichever line that is)
function tdUnsent(key, id) {
  const u = TD.unsent.get(id), b = tdBox(key), el = document.getElementById(`tdIn-${key}`);
  if (!u || !u.no) return;
  tdOut(id);
  const text = tdS(u.was.text) || u.what.title, at = { matter: tdS(u.at.matter), list: tdS(u.at.list), name: tdS(u.at.name) };
  if (b.text) b.text = `${text} ${b.text}`; else Object.assign(b, { text, to: TD_TO.includes(u.was.to) ? u.was.to : b.to, off: tdL(u.was.off), tag: null, sel: 0 });
  if (!b.tag && !tdSamePlace(at, tdBoxPlace(key, b))) { if (tdWhere(at)) b.tag = at; else b.place = at; }
  b.src = tdS(u.what.src); b.up = true;
  if (el) el.value = b.text;
  render();
}
const tdLater = () => tt('还没存上，连上后自动再存', 'Not kept yet: it goes when the deck answers');
const tdUnsentHtml = key => {
  const l = [...TD.unsent].filter(([id, u]) => (u.key === key || key === 'page') && (u.lost || u.no || u.slow) && !tdThere(id));
  return l.length ? `<ul class="td-ul td-wait">${l.map(([id, u]) => `<li class="td-r wait"><i class="td-t" aria-hidden="true">${TD_TICK}</i><span class="td-n"><span>${esc(u.what.title)}</span></span>${u.no ? `<span class="td-acts on"><span><button type="button" data-td-unsent="${id}">${tt('拿回来', 'Take it back')}</button></span></span>` : ''}<span class="td-m"><span class="s off">${esc(u.no || (u.lost ? tdLater() : tt('正在存……', 'Being kept…')))}</span></span></li>`).join('')}</ul>` : '';
};
function tdAdd(key) {
  const b = tdBox(key), el = document.getElementById(`tdIn-${key}`), { whole, text, r } = tdLine(b), p = whole || tdBoxPlace(key, b), t = tdToday();
  if (!r.title) { if (el) el.focus(); return; }
  // (a rule that names no day begins on its first from today, the day it was written on, whenever it gets to the deck)
  const day = r.day || (r.every ? tdIso(tdFirst(r, t)) : ''), src = b.src || (key.startsWith('s:') ? key.slice(2) : ''), id = tdNewId();
  const when = r.said ? { day, span: r.span || 'day', ...(r.every ? { every: r.every } : {}), ...(r.on ? { on: r.on } : {}) } : b.to === 'today' ? { day: tdIso(t), span: 'day' } : b.to === 'week' ? { day: tdIso(tdMon(t)), span: 'week' } : { day: '', span: '' };
  const u = { key, was: { text: text.trim(), to: b.to, off: b.off }, at: { matter: p.matter || '', list: p.list || '', name: p.name || tdPlaceName(p) }, what: { title: r.title, ...when, ...(p.matter ? { matter: p.matter } : p.list ? { list: p.list } : {}), ...(src ? { src } : {}) } };
  Object.assign(b, { text: '', tag: null, off: [], src: '', sel: 0 });
  if (el) el.value = '';
  tdOut(id, u);
  render();
  tdSend(id);
}
function tdPick(key, i) {
  const b = tdBox(key), m = tdMenu(key), p = m && m.list[i], el = document.getElementById(`tdIn-${key}`);
  if (!p) return;
  const a = b.text.slice(0, m.tag.from).replace(/\s+$/, ''), z = b.text.slice(m.tag.to).replace(/^\s+/, ''), at = a.length + (a && z ? 1 : 0);
  Object.assign(b, { text: a + (a && z ? ' ' : '') + z, tag: { matter: p.matter, list: p.list, name: p.name }, sel: 0 });
  if (el) { el.value = b.text; el.focus(); el.setSelectionRange(at, at); }
  render();
}

// ---------- a row ----------
const TD_AGENTS = { claude: 'Claude', codex: 'Codex' };
// (how the session a task was given to stands: from what the page knows of it, no word of the agent needed; and what the
// agent said when it had something to show, once it is not at work any more)
function tdStand(x) {
  if (!x.kept) return null;
  const k = kOf(x.kept), name = k ? TD_AGENTS[k.kind] || FULL[k.kind] || k.kind : '', st = k ? kStand(k)[0] : 'gone';
  const say = (cls, zh, en, tip) => ({ cls, say: tt(zh, en), tip: tip || (k ? kTitle(k) : ''), kind: k ? k.kind : '', st });
  if (st === 'working') return say('go', `${name} 在干活`, `${name} is on it`);
  if (st === 'waiting') return say('you', `${name} 在等你回答`, `${name} asks you something`);
  if (x.readyAt) return say('ready', '做好了，等你看', 'Ready for you to look', x.ready);
  if (k && tdNow() - x.given < 40) return say('go', `交给 ${name} 了`, `Given to ${name}`);
  return st === 'idle' ? say('off', `${name} 停下来了`, `${name} has stopped`) : k ? say('off', '会话没在运行', 'Its session is not running') : say('off', '会话已经不在了', 'Its session is gone');
}
// (when, in the words the list it is shown in still leaves to say)
function tdWhen(x, how) {
  if (!x.day) return '';
  const n = tdNum(x.day), week = x.span === 'week';
  if (how.by === 'today') return x.left ? tdDayWord(n) : '';
  if (how.by === 'week') return week ? (x.left ? tdWeekWord(n) : '') : tdWdName(n);
  return week ? tdWeekWord(n) : tdDayWord(n);
}
// (the longest names of the places of ROWS: each row's column holds them unseen, and so is as wide as the widest of all)
const tdWide = rows => [...new Set(rows.map(x => x.where).filter(Boolean))].map(w => [[...w].reduce((n, c) => n + (c > '\u2e7f' ? 2 : 1.1), 0), w]).sort((a, b) => b[0] - a[0]).slice(0, 3).map(w => w[1]).join('\n');
// (the day X is shown for, when it comes back: what is pressed in its row is for that time of it. '': it does not)
const tdTime = x => (x.every ? x.day : '');
const tdOpened = (key, id) => !!TD.open && TD.open.key === key && TD.open.id === id;
function tdRowHtml(x, how) {
  const g = x.ghost, id = g ? 'g:' + x.id : x.id;
  if (!g && tdOpened(how.key, x.id)) return tdOpenHtml(x, how);
  const st = g ? null : tdStand(x), say = esc(x.title), cap = w => (LANG === 'en' && w ? w[0].toUpperCase() + w.slice(1) : w);
  const meta = [st ? `<span class="s ${st.cls}" title="${esc(st.tip)}">${esc(st.say)}</span>` : g && g.lost ? `<span class="s off">${tdLater()}</span>` : '', x.every ? `<span class="e">${esc(cap(tdRule(x)))}</span>` : '', tdWhen(x, how) ? `<span class="d">${esc(cap(tdWhen(x, how)))}</span>` : '', how.place ? `<span class="w" data-w="${esc(how.wide || '')}" title="${esc(x.where)}">${esc(x.where)}</span>` : ''].join('');  // (the place is a column of its own, also where a row has none)
  const acts = g ? (g.want ? `<button type="button" data-td-tick="${id}">${tt('撤销', 'Undo')}</button>` : '') : x.every ? (x.at === 'today' || x.at === 'week' ? `<button type="button" data-td-skip="${x.id}">${tt('跳过这次', 'Skip this one')}</button>` : '')
    : TD_TO.filter(w => w !== x.at).map(w => `<button type="button" data-td-move="${w}">${tt(...TD_AT[w])}</button>`).join('');
  return `<li class="td-r${st ? ` st-${st.cls}` : ''}${g && g.want ? ` done${Date.now() - g.from < 450 ? ' now' : ''}` : ''}${TD.fresh === x.id && !g ? ' fresh' : ''}" data-td-row="${id}"${g ? '' : ` data-day="${esc(tdTime(x))}"`}><button type="button" class="td-t" role="checkbox" aria-checked="${!!g && g.want}" data-td-tick="${id}" aria-label="${g && g.want ? esc(tt(`取消勾选「${x.title}」`, `Take back the tick of ${x.title}`)) : esc(tt(`勾掉「${x.title}」`, `Tick off ${x.title}`))}">${TD_TICK}</button>
    ${g ? `<span class="td-n"><span>${say}</span></span>` : `<button type="button" class="td-n" data-td-open="${id}" aria-expanded="false"><span>${say}</span>${x.note ? TD_NOTE : ''}</button>`}${acts ? `<span class="td-acts"><span>${acts}</span></span>` : ''}<span class="td-m">${meta}</span></li>`;
}

// ---------- a row opened in place ----------
// (what the choices of how often are called for one on the day N, or in its week)
const tdOften = (n, week, on) => ({ '': tt('不重复', 'Does not repeat'), day: tt('每天', 'Every day'), weekday: tt('每个工作日', 'Every weekday'), week: week ? tt('每周', 'Every week') : tt(`每${tdWdName(n)}`, `Every ${tdWdName(n)}`), month: tdMonthDay(on).replace(/^[a-z]/, c => c.toUpperCase()) });
const tdLinks = s => [...new Set((String(s).match(/https?:\/\/[^\s<>"'`\\，。；、）)]+/gi) || []))].slice(0, 6);
function tdOpenHtml(x, how) {
  const o = TD.open, n = x.day ? tdNum(x.day) : 0, k = x.kept ? kOf(x.kept) : null, st = tdStand(x), t = tdToday(), on = x.every === 'month' ? x.on : tdYmd(x.span === 'week' ? Math.max(n, t) : n || t)[2];
  const line = (zh, en, body) => `<div class="td-f"><span class="l">${tt(zh, en)}</span><div class="c">${body}</div></div>`;
  const when = `${x.every ? '' : `<span class="td-when" role="group" aria-label="${tt('放在哪天', 'When')}">${TD_TO.map(w => { const is = x.at === w && (w === 'later' ? !x.day : w === 'week' ? x.span === 'week' : true); return `<button type="button" data-td-move="${w}" aria-pressed="${is}" class="${is ? 'on' : ''}">${tt(...TD_AT[w])}</button>`; }).join('')}</span>`}
    <input type="date" class="td-date" data-td-day value="${x.span === 'week' ? '' : esc(x.day)}" min="2020-01-01" max="2199-12-31" aria-label="${x.every ? tt('下一次在哪天', 'Next time') : tt('选一天', 'Pick a day')}">
    <select class="td-sel" data-td-every="${on}" aria-label="${tt('多久一次', 'How often')}">${Object.entries(tdOften(n && x.span !== 'week' ? n : t, x.span === 'week', on)).map(([v, name]) => `<option value="${v}"${x.every === v ? ' selected' : ''}>${esc(name)}</option>`).join('')}</select>${x.every ? `<button type="button" class="td-lnk" data-td-skip="${x.id}">${tt('跳过这次', 'Skip this one')}</button>` : ''}`;
  const place = TD.naming === 'r:' + x.id ? tdNaming('data-td-listname') : tdPlaceSel('data-td-place', x, tt('不归项目', 'No project'));
  // (what stands in the terminal of one that is only starting is no agent yet)
  const run = !x.kept && x.matter ? kOnRows(x.matter).filter(s => { const l = kLive(s); return l && !l.starting; }).slice(0, 6) : [];
  const agent = x.kept ? `${k ? `<a class="td-ses" href="${dkK(k.id)}">${mark(k.kind, st.st, 'xs')}<b>${esc(kTitle(k))}</b></a>` : ''}<span class="s ${st.cls}">${esc(st.say)}</span>${x.ready && st.cls === 'ready' ? `<p class="said">${mdInline(x.ready)}</p>` : ''}<button type="button" class="td-lnk" data-td-back="${esc(x.kept)}">${tt('收回来', 'Take it back')}</button>`
    : !TD.giving ? `<button type="button" class="td-btn" data-td-give>${I.spark}${tt('交给 agent', 'Give it to an agent')}</button>`
      : `<div class="td-give" data-matter="${esc(x.matter)}"><button type="button" class="td-btn" data-td-newses>${I.plus}${tt('开一条新会话来做', 'In a new session')}</button>${run.map(s => { const [q, label] = kStand(s); return `<button type="button" class="ses" data-td-to-ses="${esc(s.id)}">${mark(s.kind, q, 'xs')}<b>${esc(kTitle(s))}</b><small>${esc(label)}</small></button>`; }).join('')}
        <small class="h">${run.length ? tt('点一条正在跑的，话就发给它；做好了它会在这里说一声，由你来勾', 'Press one that runs and it is sent the words; it says here when there is something to look at, and you tick it off') : x.matter ? tt('这个项目现在没有正在跑的会话', 'No session of this project runs now') : tt('先选上面的项目，就能交给它正在跑的会话', 'Pick a project above to give it to a session that runs there')}</small></div>`;
  const src = x.src.startsWith('t-') ? `<button type="button" class="td-lnk" data-td-noted="${esc(x.src)}">${tt('从 agent 记的里拿来的', 'Taken from what agents noted')}</button>` : x.src && kOf(x.src) ? `<span>${tt('在', 'From ')}<a href="${dkK(x.src)}">${esc(kTitle(kOf(x.src)))}</a>${tt('里想到的', '')}</span>` : '';
  const from = [x.by ? `<span>${esc(tt(`会话 ${x.by} 替你记的`, `Put down for you by ${x.by}`))}</span>` : '', src, x.made ? `<span>${esc(tt(`${dkDate(x.made)}记下`, `added ${dkDate(x.made)}`))}</span>` : ''].join('');
  const links = tdLinks(x.note);
  return `<li class="td-r open${Date.now() - o.from < 260 ? ' now' : ''}${st ? ` st-${st.cls}` : ''}" data-td-row="${x.id}" data-day="${esc(tdTime(x))}"><button type="button" class="td-t" role="checkbox" aria-checked="false" data-td-tick="${x.id}" aria-label="${esc(tt(`勾掉「${x.title}」`, `Tick off ${x.title}`))}">${TD_TICK}</button>
    <div class="td-e"><div class="td-eh"><textarea rows="1" data-td-title maxlength="300" aria-label="${tt('要做的事', 'What is to be done')}">${esc(o.title)}</textarea><button type="button" class="td-shut" data-td-shut aria-label="${tt('收起', 'Close it')}" title="${tt('收起（Esc）', 'Close it (Esc)')}">${I.chev}</button></div>
      <textarea rows="1" data-td-note maxlength="8000" placeholder="${tt('备注', 'Notes')}" aria-label="${tt('备注', 'Notes')}">${esc(o.note)}</textarea>
      ${links.length ? `<p class="td-links">${links.map(u => `<a href="${esc(u)}" target="_blank" rel="noopener noreferrer">${esc(u.replace(/^https?:\/\/(www\.)?/, '').slice(0, 60))}</a>`).join('')}</p>` : ''}
      ${line('时间', 'When', when)}${line('项目', 'Project', place)}${line('谁来做', 'Who', agent)}
      <div class="td-foot">${from}<button type="button" class="td-lnk del" data-td-del>${tt('删除', 'Delete')}</button></div></div></li>`;
}
// (what is written in the opened row is kept as it is written: a little after the last letter, and as it is left. Until it
// is, the row shows it, opened or not)
function tdTyped(field, value) {
  if (!TD.open) return;
  TD.open.wrote = true;
  TD.typed.set(TD.open.id, { ...TD.typed.get(TD.open.id), lost: false, [field]: value });
  tdSoon(700);
}
const tdSoon = ms => { clearTimeout(TD.keepT); TD.keepT = setTimeout(tdKept, ms); };
function tdKept() {
  clearTimeout(TD.keepT);
  for (const id of [...TD.unsent.keys()]) tdSend(id);
  // (a word that is being composed is not sent half; it goes as that is done, and everything else now)
  const a = TD.ime ? document.activeElement : null, half = a && a.dataset && ('tdTitle' in a.dataset || 'tdNote' in a.dataset) ? tdIdOf(a) : '';
  if (half && TD.typed.has(half)) tdSoon(1500);
  return Promise.all([...TD.typed.keys()].filter(id => id !== half).map(tdKeep1));
}
// (of W, what the task X does not have, or may not have: something else of it was sent, and no answer came. A title
// left empty is no title, and is not sent. One ticked off or deleted elsewhere meanwhile is not on the list, and keeps
// its words all the same)
function tdNews(w, x) {
  const m = (x && TD.may.get(x.id)) || {}, is = f => w[f] !== undefined && (!x || w[f] !== x[f] || tdL(m[f]).some(v => v !== w[f]));
  return { ...(is('title') && w.title.trim() ? { title: w.title } : {}), ...(is('note') ? { note: w.note } : {}) };
}
function tdKeep1(id) {
  const on = TD.keeping.get(id);
  if (on) return on;  // (one after the other, so that the last written is the last to arrive: what is written meanwhile goes next)
  const p = (async () => {
    for (;;) {
      const w = TD.typed.get(id), x = tdOf(id), news = w ? tdNews(w, x) : {};
      if (!w) return;
      if (Object.keys(news).length) {
        const m = TD.may.get(id) || {};
        for (const f of Object.keys(news)) m[f] = [...tdL(m[f]), news[f]];
        TD.may.set(id, m);
        const j = await tdDo({ do: 'set', id, ...news }, w.lost);
        if (!j.lost) TD.may.delete(id);  // (what was sent before it counts no more)
        // (what did not get there is tried again, and said once; what was refused stays in its field)
        if (j.lost) { (TD.typed.get(id) || w).lost = true; tdSoon(5000); return; }
        if (!j.ok && TD.typed.get(id) === w) { if (!x) TD.typed.delete(id); return; }
      }
      if (TD.typed.get(id) !== w) continue;
      if (!x || w.title === undefined || w.title.trim() || !TD.open || TD.open.id !== id) TD.typed.delete(id);
      return;
    }
  })().finally(() => TD.keeping.delete(id));
  TD.keeping.set(id, p);
  return p;
}
function tdOpen(key, id) {
  TD.open = null;
  tdKept();
  const x = tdOf(id);
  TD.open = x ? { key, id, title: x.title, note: x.note, from: Date.now() } : null; TD.giving = false; TD.naming = '';
  render();
  const el = x && document.querySelector(`[data-td="${CSS.escape(key)}"] [data-td-row="${id}"]`);
  if (!el) return;
  const f = el.querySelector('[data-td-title]');
  if (f && !phone()) { f.focus({ preventScroll: true }); f.setSelectionRange(f.value.length, f.value.length); }
  // (it opened below the edge of what is in sight: what was asked for is brought there, no further)
  if (el.getBoundingClientRect().bottom > innerHeight - 12) el.scrollIntoView({ block: 'nearest' });
}
function tdShut(focus) {
  const o = TD.open;
  if (!o) return;
  TD.open = null; TD.giving = false;
  tdKept();
  if (TD.naming.startsWith('r:')) TD.naming = '';
  render();
  const b = focus && document.querySelector(`[data-td="${CSS.escape(o.key)}"] [data-td-open="${o.id}"]`);
  if (b) b.focus({ preventScroll: true });
}

// ---------- ticked: struck through where it stands, so that a slip is taken back in the same place ----------
// (of each: its row as it was, the rows before it; `want`: ticked, as the person has it, and `is`: as the deck has it, null
// while nobody knows; `marks`: what its ticks were asked for by, the last the one that counts, and `off`: that one was asked
// to be taken back; `other`: what another window's tick did, which was there first; `had`: what of it was done before;
// `dated`: its day is just being changed; `going`: the deck is being asked, and `lost`: how often no answer came;
// `say`: it is taken back under 做完的, not where it stands)
const tdDones = id => (TD.v ? TD.v.done : []).filter(d => (d.of || d.id) === id), tdSameDone = (a, b) => a.id === b.id && Math.abs(a.done - b.done) < .001;
const tdIsOf = (g, d) => (g.other ? tdSameDone(d, g.other) : !!d.tick && g.marks.includes(d.tick)), tdDid = g => tdDones(g.id).find(d => tdIsOf(g, d) && (g.other || d.tick === g.marks[g.marks.length - 1])) || null;
const tdTheirs = g => tdDones(g.id).find(d => !g.had.has(d.id) && !tdIsOf(g, d) && (!d.of || d.was === g.row.day)) || null;
async function tdTick(id, day) {
  const on = id.startsWith('g:') && TD.ticks.get(id.slice(2));
  if (on) { on.want = !on.want; on.say = false; return tdTicked(on); }
  tdDayNow();
  const x = tdOf(id), w = TD.typed.get(id), all = tdRows(), last = TD.ticks.get(id), dated = TD.dated.get(id) || null;
  if (!x || (last && last.going)) return;
  // (what was pressed stood for another day than it does now, or for none: another window was there first, and its next day is not ticked for it)
  if (!dated && day !== tdTime(x)) { toast(day && x.every ? tt('这一次刚在别的地方勾掉或跳过了，现在是下一次的', 'That time was just ticked off or skipped elsewhere: this is the next one') : tt('它的日子刚在别的地方改过：看一眼再勾', 'Its day was changed elsewhere just now: look at it, then tick it'), false); render(); return; }
  TD.ticks.delete(id);  // (one that repeats, ticked a moment ago: this is its next day)
  if (TD.open && TD.open.id === id) TD.open = null;
  const g = { id, row: w ? { ...x, ...tdNews(w, x) } : x, before: new Set(all.slice(0, Math.max(0, all.findIndex(r => r.id === id && !r.ghost))).map(r => r.id)), from: Date.now(), until: Date.now() + TD_TICKED, want: true, is: false, marks: [], off: false, other: null, had: new Set(tdDones(id).map(d => d.id)), dated, going: false, lost: 0, say: false };
  TD.ticks.set(id, g);
  tdSweeper();
  return tdTicked(g);
}
// (what is asked so that the deck has it as the person does. A tick is asked for by a mark of its own, the same until it was
// asked to be taken back, and says which ones before it it stands for. What becomes of a mark is final (routes.rs), so the
// last word counts, in whichever order they get there, as soon as an answer to it is here)
function tdTickBody(g) {
  g.is = null;
  if (!g.want && g.other) return { do: 'undone', id: g.other.id, done: g.other.done };
  if (!g.want) { g.off = true; return { do: 'undone', id: g.id, ticks: g.marks.slice(-50) }; }
  if (g.off || !g.marks.length) { g.marks.push(`${TD.me}-${++TD.n}`); g.off = false; }
  g.other = null;
  // (the page is left while its day is being changed: it is ticked for whichever that is)
  return { do: 'done', id: g.id, ...(g.dated ? {} : { day: tdTime(g.row) }), tick: g.marks[g.marks.length - 1], instead: g.marks.slice(-51, -1) };
}
// (until the deck has it as the person does, who may think better of it while any answer is waited for. No answer: the list
// may say what became of it; else it is asked again)
async function tdTicked(g) {
  if (g.going) return render();
  g.going = true;
  render();
  const again = async j => {
    if (!g.lost++ && j.msg) tdNo(j);
    render();
    if (g.lost > 1) await tdPause(5000);
    TD.behind = true;
    await tdSure();
    if (g.is === null && (g.other ? !tdDid(g) : g.want && !g.off && tdDid(g))) g.is = !g.other;
  };
  while (g.want !== g.is) {
    const to = g.want;
    if (to) {  // (what was written in it goes first, and the day that was chosen for it)
      if (TD.typed.has(g.id)) await tdKeep1(g.id);
      if (g.dated) {
        const x = (await g.dated)[1];
        g.dated = null;
        if (x) g.row = { ...g.row, day: x.day, span: x.span, every: x.every, on: x.on }; else if (tdTime(g.row)) g.want = false;  // (it did not get there, which was said: what it would be ticked for is not what stands there)
      }
      if (!g.want) continue;
      if ((TD.typed.get(g.id) || {}).lost) { await again({}); continue; }
    }
    const j = await tdDo(tdTickBody(g), true);
    if (j.lost || j.old) { await again(j.lost ? j : {}); continue; }  // (old: a later one was there before it, as when the page was left and is there again)
    g.lost = 0;
    g.is = to && j.ok && !j.off;
    if (g.is || to !== g.want) continue;
    if (!to) { if (j.ok) tdBackOf(g, j); else tdNo(j); continue; }
    // (taken back elsewhere meanwhile; or refused, where another window's tick was there first: then it stands ticked by that one)
    g.other = j.ok ? null : tdTheirs(g);
    if (g.other) { g.is = true; continue; }
    if (!j.ok) tdNo(j);
    g.want = false;
  }
  g.going = false; g.lost = 0;
  if (!g.is) TD.ticks.delete(g.id);  // (refused, or taken back: as the list has it)
  render();
}
// (one taken back further down, under 做完的: that tick of it, and no later one. Ticked a moment ago on this page, it is the
// same as taking it back where it stood. Else it is sent until an answer comes, or the list says that it is so. What was done
// of one that repeats may be of a day that is over: then only that record goes)
const tdOwn = d => [...TD.ticks.values()].find(g => tdIsOf(g, d));
async function tdUndone(id) {
  const d = TD.v.done.find(x => x.id === id), own = d && tdOwn(d);
  if (!d || TD.undoing.has(id)) return;
  if (own) { own.want = false; own.say = true; return tdTicked(own); }
  const u = { done: d.done, lost: false }, body = { do: 'undone', id, done: d.done }, there = () => TD.v.done.some(x => tdSameDone(x, d));
  let back = true;
  TD.undoing.set(id, u); render();
  while (there()) {
    const j = await tdDo(body, true);
    if (j.ok) { back = !j.old; break; }
    if (j.lost) { if (!u.lost) tdNo(j); u.lost = TD.behind = true; }
    await tdSure();
    if (!there()) break;
    if (!j.lost) { tdNo(j); back = false; break; }
    render(); await tdPause(5000);
  }
  TD.undoing.delete(id); render();
  if (back) tdBackTo(tdOf(id) || tdOf(d.of), d.was, true);
}
// (a tick of the day WAS taken back: X is there again for its day, which may be a later one, or where it was put since. SAY:
// also when it is just back in its place)
function tdBackTo(x, was, say) {
  if (!x || (x.day === was && !say)) return;
  toast(x.day === was ? tt(`放回「${TD_AT[x.at][0]}」了`, `Back under ${TD_AT[x.at][1]}`) : x.every ? tt('那一次的勾撤掉了，它还按后面的日子来', 'That tick is taken back; the task goes on from its next day') : tt(`那一次的勾撤掉了，它现在在「${TD_AT[x.at][0]}」里`, `That tick is taken back; the task stands under ${TD_AT[x.at][1]}`));
}
// (the same of G, by the answer J. None of its ticks was there, and another window's is for that day: that one stands)
function tdBackOf(g, j) { if (!(j.none && tdTheirs(g)) && (g.row.every || g.say)) tdBackTo(tdIn(j, tdS(j.id)), g.row.day, g.say); }
// (the rows as they are shown: those ticked just now stand where they stood)
function tdRows() {
  const rows = (TD.v ? TD.v.rows : []).filter(x => { const g = TD.ticks.get(x.id); return !g || !g.going; }).map(x => { const w = TD.typed.get(x.id); return w && !(TD.open && TD.open.id === x.id) ? { ...x, ...tdNews(w, x) } : x; });
  for (const g of TD.ticks.values()) {
    let at = 0;
    rows.forEach((r, i) => { if (g.before.has(r.id)) at = i + 1; });
    rows.splice(at, 0, { ...g.row, ghost: g });
  }
  return rows;
}
// (they go after some seconds, once the list was read that knows of it; and not under the pointer: what is about to be
// pressed does not move away)
function tdSweeper() {
  clearTimeout(TD.tickT);
  if (!TD.ticks.size) return;
  TD.tickT = setTimeout(() => {
    const now = Date.now(), gone = now - TD.hand < 1500 || underPress() ? [] : [...TD.ticks.values()].filter(g => !g.going && now >= g.until);
    if (gone.length) {
      const still = dkStill();
      let left = 0;
      const end = () => { if (--left > 0) return; for (const g of gone) TD.ticks.delete(g.id); render(); tdSweeper(); };
      const els = still ? [] : gone.flatMap(g => [...document.querySelectorAll(`[data-td-row="g:${g.id}"]`)]).filter(el => el.animate && el.offsetHeight);
      left = Math.max(1, els.length);
      if (!els.length) return end();
      for (const el of els) { el.style.overflow = 'hidden'; const a = el.animate([{ height: `${el.offsetHeight}px`, opacity: 1 }, { height: '0px', opacity: 0, paddingTop: 0, paddingBottom: 0 }], { duration: 190, easing: 'ease-out', fill: 'forwards' }); a.onfinish = a.oncancel = end; }
      return;
    }
    tdSweeper();
  }, 700);
}

// ---------- the lists ----------
const tdMore = (key, id, all, few) => (all.length > few && !TD.all.has(`${key}|${id}`) ? `<button type="button" class="td-lnk more" data-td-all="${esc(id)}">${tt(`还有 ${all.length - few} 件`, `${all.length - few} more`)}</button>` : '');
const tdUl = (rows, how, few = Infinity, id = '') => { const some = few < Infinity && !TD.all.has(`${how.key}|${id}`) ? rows.slice(0, few) : rows; return some.length ? `<ul class="td-ul">${some.map(x => tdRowHtml(x, how)).join('')}</ul>${few < Infinity ? tdMore(how.key, id, rows, few) : ''}` : ''; };
const tdN1 = rows => rows.filter(x => !x.ghost).length;
function tdGroup(id, name, sub, n, body, o = {}) {  // (O.fold: it can be folded, and is when `shut`; `cls`: the kind of group it is, where ID holds a name)
  const head = `<span>${esc(name)}</span>${n ? `<i>${n}</i>` : ''}${sub ? `<small>${esc(sub)}</small>` : ''}`;
  return `<section class="td-g g-${o.cls || id}"><h3>${o.fold ? `<button type="button" data-td-fold="${esc(id)}" aria-expanded="${!o.shut}">${chev(!o.shut)}${head}</button>` : o.href ? `<a href="${o.href}">${head}</a>` : head}${o.end || ''}</h3>${o.fold && o.shut ? '' : body}</section>`;
}
// (columns stand side by side as there is room for them, and then what is for later has it: it is not folded unless the
// person folds it)
const tdRoom = () => { const el = document.querySelector('.td-pg .td-wrap'), w = el ? el.clientWidth : 0; return w >= 1720 ? 3 : w >= 1060 ? 2 : 1; };
const tdCol = (n, cols) => `<div class="td-cols">${cols.slice(0, n).map((c, i) => `<div class="td-col c${i + 1}">${c}</div>`).join('')}</div>`;
const tdFolded = (id, shut) => (typeof TD.fold[id] === 'boolean' ? TD.fold[id] : shut);
function tdDoneHtml(key) {
  const v = TD.v, days = new Map();
  for (const x of v.done) { if (!days.has(x.day)) days.set(x.day, []); days.get(x.day).push(x); }
  const cap = w => (LANG === 'en' ? w[0].toUpperCase() + w.slice(1) : w);
  return [...days].map(([d, l]) => `<div class="td-day"><h4>${esc(cap(tdDayWord(tdNum(d))))}</h4><ul class="td-ul">${l.map(x => { const g = tdOwn(x), u = TD.undoing.get(x.id) || (g && !g.want ? g : null); return `<li class="td-r old${u ? '' : ' done'}"><button type="button" class="td-t" role="checkbox" aria-checked="${!u}" data-td-undone="${x.id}" title="${tt('取消勾选，放回清单', 'Take the tick back')}" aria-label="${esc(tt(`取消勾选「${x.title}」`, `Take back the tick of ${x.title}`))}">${TD_TICK}</button><span class="td-n"><span>${esc(x.title)}</span></span><span class="td-m">${u && u.lost ? `<span class="s off">${tdLater()}</span>` : ''}${x.by ? `<span class="s off">${esc(tt(`${x.by} 替你勾的`, `ticked for you by ${x.by}`))}</span>` : ''}${x.where ? `<span class="w">${esc(x.where)}</span>` : ''}</span></li>`; }).join('')}</ul></div>`).join('')
    + (v.doneAll > v.done.length ? `<p class="td-none">${tt(`最近两周做完 ${v.doneAll} 件，这里是最近的 ${v.done.length} 件。`, `${v.doneAll} done in the last two weeks; these are the latest ${v.done.length}.`)}</p>` : `<p class="td-none">${tt('这里是最近两周的。', 'The last two weeks.')}</p>`);
}
// (TOP: what is to be read first, right under the line)
function tdPageHtml(top) {
  const v = TD.v, rows = tdRows(), key = 'page', at = w => rows.filter(x => x.at === w), room = tdRoom();
  const doneSay = v.doneToday ? tt(`今天 ${v.doneToday} 件`, `${v.doneToday} today`) : v.doneWeek ? tt(`这周 ${v.doneWeek} 件`, `${v.doneWeek} this week`) : '', shutDone = tdFolded('done', true);
  const done = v.done.length ? tdGroup('done', tt('做完的', 'Done'), doneSay, 0, shutDone ? '' : tdDoneHtml(key), { fold: true, shut: shutDone }) : '';
  if (!rows.length && !v.done.length) return `<div class="td-cols">${top}<div class="td-first"><b>${tt('这里是你自己的清单', 'This is your own list')}</b><p>${tt('想到什么就写一行，回车记下，不一定和代码有关。写上「周五前」「每周一」会放到那天；写上「#名字」会归到那个项目或清单。能让 agent 做的，点开它就能交出去，做好了你来勾。', 'Write a line for whatever comes to mind and press Enter; it need not be about code. “By friday” or “every monday” puts it on that day; “#name” puts it with that project or list. What an agent can do is given to one from the opened row, and you tick it off.')}</p></div></div>`;
  if (TD.by === 'place') {
    const by = new Map();
    for (const x of rows) { const k = tdWhere(x); if (!by.has(k)) by.set(k, []); by.get(k).push(x); }
    const monday = tdMon(tdToday()), fin = p => v.done.filter(x => tdWhere(x) === p && tdNum(x.day) >= monday).length, rank = { today: 0, week: 1, later: 2, again: 3 };
    const gs = [...by].sort(([a, x], [b, y]) => (a ? 0 : 1) - (b ? 0 : 1) || rank[x[0].at] - rank[y[0].at] || tdPlaceName(x[0]).localeCompare(tdPlaceName(y[0])));
    const n = Math.min(room, gs.length + (done ? 1 : 0)), cols = Array(n).fill(''), full = Array(n).fill(0);
    // (each under the shortest column so far, by its rows: they stand in their order, and no column runs on alone)
    gs.forEach(([k, l]) => {
      const f = fin(k), i = full.indexOf(Math.min(...full));
      full[i] += Math.min(l.length, 12) + 2;
      cols[i] += tdGroup('p:' + k, k ? tdPlaceName(l[0]) : tt('没归项目的', 'On no project'), f ? tt(`这周做完 ${f} 件`, `${f} done this week`) : '', tdN1(l), tdUl(l, { key, by: '', place: false }, 12, 'p:' + k), { href: l[0].matter ? dkHref(l[0].matter) : '', cls: 'place' });
    });
    cols[n - 1] += done;
    cols[0] = top + cols[0];
    return tdCol(n, cols);
  }
  const today = at('today'), week = at('week'), later = at('later'), again = at('again'), old = today.filter(x => x.left && !x.ghost && !x.every);
  const t = tdToday(), left = old.length > 3 ? `<p class="td-old"><span>${tt(`有 ${old.length} 件是前几天留下的。`, `${old.length} are left from earlier days.`)}</span><button type="button" class="td-lnk" data-td-later>${tt('都放到以后', 'Put them all under Later')}</button></p>` : '';
  const beside = later.length || again.length || done, n = !beside ? (week.length ? Math.min(room, 2) : 1) : week.length ? room : Math.min(room, 2);
  const shutLater = tdFolded('later', n < 2), shutAgain = tdFolded('again', true), near = tdWide([...today, ...week]), far = tdWide([...(shutLater ? [] : later), ...(shutAgain ? [] : again)]);
  const gToday = tdGroup('today', tt('今天', 'Today'), `${tdMd(t)} ${tdWdName(t)}`, tdN1(today), `<div class="td-lay">${tdUl(today, { key, by: 'today', place: true, wide: near }) || `<p class="td-none">${tt('今天没有要做的了。', 'Nothing left for today.')}</p>`}${left}</div>`);
  const gWeek = week.length ? tdGroup('week', tt('这周', 'This week'), '', tdN1(week), tdUl(week, { key, by: 'week', place: true, wide: near })) : '';
  const gLater = (later.length ? tdGroup('later', tt('以后', 'Later'), '', tdN1(later), shutLater ? '' : tdUl(later, { key, by: 'later', place: true, wide: far }, TD_MANY, 'later'), { fold: true, shut: shutLater }) : '')
    + (again.length ? tdGroup('again', tt('会重复的', 'Repeating'), '', tdN1(again), shutAgain ? '' : tdUl(again, { key, by: 'again', place: true, wide: far }, TD_MANY, 'again'), { fold: true, shut: shutAgain }) : '') + done;
  const g1 = top + gToday;
  return tdCol(n, n === 3 ? [g1, gWeek, gLater] : n === 2 ? (beside ? [g1 + gWeek, gLater] : [g1, gWeek]) : [g1 + gWeek + gLater]);
}
function tdListHtml(key) {
  const v = TD.v, kind = tdKind(key);
  if (!v) return `<p class="td-none">${TD.failed ? tt('没读到你的清单，过一会儿再试。', 'Your list could not be read: it is tried again in a moment.') : tt('读取中……', 'Loading…')}</p>${tdUnsentHtml(key)}`;
  const old = TD.failed ? `<p class="td-none">${tt('刚才没读到，下面是上次读到的。', 'It could not be read just now: this was read before.')}</p>` : '';
  if (kind === 'page') { const top = old + tdUnsentHtml(key); return tdPageHtml(top ? `<div class="td-g g-top">${top}</div>` : ''); }
  const rows = tdRows(), all = `<a class="td-lnk more" href="#/tasks">${tt('全部任务', 'All tasks')}</a>`;
  if (kind === 'project') {
    const l = rows.filter(x => x.matter === key.slice(2)), rank = { today: 0, week: 1, later: 2, again: 3 };
    return old + tdUnsentHtml(key) + tdUl(l.slice().sort((a, b) => rank[a.at] - rank[b.at]), { key, by: '', place: false }, TD_FEW, 'l');
  }
  if (kind === 'session') {
    const l = rows.filter(x => x.kept === key.slice(2)), b = tdBox(key);
    return old + tdUnsentHtml(key) + tdUl(l, { key, by: '', place: false }) + (b.up ? '' : `<button type="button" class="td-lnk up" data-td-up>${I.plus}${tt('记一件事', 'Note something down')}</button>`);
  }
  if (kind === 'space') {
    // (each project's under its name, the project that moved last first; then what was noted in a session on no project)
    const id = key.slice(2), at = new Map(tdSpace(id).map((x, i) => [x.id, i])), by = new Map(), rank = { today: 0, week: 1, later: 2, again: 3 };
    for (const x of rows) if (x.matter ? at.has(x.matter) : !x.list && x.kept && (kOf(x.kept) || {}).space === id) { const k = tdWhere(x); if (!by.has(k)) by.set(k, []); by.get(k).push(x); }
    if (!by.size) return old + tdUnsentHtml(key) + `<p class="td-none">${tt('这里的项目还没有你记的事。写一行就记在下面选的那个项目上；在项目自己的「任务」里、在「任务」页里记的，也都会出现在这里。', 'You have noted nothing for the projects here. A line written here goes to the project chosen under it; what is noted on a project’s own page, or on the Tasks page, shows here too.')}</p>`;
    const w = ($('#spBody') || {}).clientWidth || 0, n = Math.min(by.size, w >= 1500 ? 3 : w >= 900 ? 2 : 1), cols = Array(n).fill(''), full = Array(n).fill(0);
    for (const [k, l] of [...by].sort(([, a], [, b]) => (at.get(a[0].matter) ?? 1e9) - (at.get(b[0].matter) ?? 1e9))) {
      const i = full.indexOf(Math.min(...full)), m = l[0].matter;
      full[i] += Math.min(l.length, 12) + 2;
      cols[i] += tdGroup('p:' + k, m ? tdPlaceName(l[0]) : tt('没归项目的', 'On no project'), '', tdN1(l), tdUl(l.slice().sort((a, b) => rank[a.at] - rank[b.at]), { key, by: '', place: false }, 12, 'p:' + k), { href: m ? `${dkHref(m)}/tasks` : '', cls: 'place' });
    }
    return old + tdUnsentHtml(key) + tdCol(n, cols);
  }
  const l = rows.filter(x => x.at === 'today'), week = rows.filter(x => x.at === 'week' && !x.ghost).length;
  const few = kind === 'over' ? TD_FEW : Infinity;
  return old + tdUnsentHtml(key) + tdUl(l, { key, by: 'today', place: true, wide: tdWide(l) }, few, 'l') + (kind === 'card' ? `${l.length ? '' : `<p class="td-none">${tt('今天没有要做的。', 'Nothing for today.')}</p>`}<p class="td-end">${week ? `<span>${tt(`这周还有 ${week} 件`, `${week} more this week`)}</span>` : ''}${all}</p>` : l.length || week ? `<p class="td-end">${week ? `<span>${tt(`这周还有 ${week} 件`, `${week} more this week`)}</span>` : ''}${all}</p>` : '');
}

// ---------- drawing ----------
// (a place as it is first put into a page: its line, and room for the rows, which are drawn right after)
function tdPlace(key) {
  const kind = tdKind(key), head = kind === 'over' ? tt('今天要做的', 'To do today') : kind === 'project' ? tt('要做的', 'To do') : kind === 'session' ? tt('任务', 'Tasks') : '';
  return `<section class="td td-${kind}" data-td="${esc(key)}"${kind === 'page' || kind === 'card' ? '' : ` aria-label="${esc(head || tt('任务', 'Tasks'))}"`}>${head && kind !== 'over' ? `<h3 class="td-h">${esc(head)}</h3>` : ''}${tdBoxHtml(key)}<div class="td-l"></div></section>`;
}
// (the row ID in EL, as the keys come to it: its name, by which it opens; one ticked just now has only its box)
const tdName = (el, id) => { const r = el.querySelector(`[data-td-row="${CSS.escape(id)}"]`); return r ? r.querySelector('[data-td-open]') || r.querySelector('[data-td-tick]') : null; };
// (EL drawn anew by FN: the control that had the keys has them after, with the caret where it was; when it is gone, the row beside it)
function tdKeep(el, fn) {
  const act = document.activeElement, in_ = !!act && el.contains(act), on = in_ ? dkCtrl(act) : '', field = in_ && /^(INPUT|TEXTAREA)$/.test(act.tagName);
  const nth = in_ ? [...el.querySelectorAll(DK_CTRL)].filter(x => dkCtrl(x) === on).indexOf(act) : -1, was = field ? [act.value, act.selectionStart, act.selectionEnd, act.scrollTop] : null;
  const row = in_ ? tdIdOf(act) : '', twin = row.startsWith('g:') ? row.slice(2) : 'g:' + row, of = id => { return id ? tdName(el, id) : null; };
  fn();
  if (!in_) return;
  const same = [...el.querySelectorAll(DK_CTRL)].filter(x => dkCtrl(x) === on), again = same[nth] || same[0], beside = again ? null : of(TD.next) || (row ? of(twin) : null);
  TD.next = '';
  if (again || beside) (again || beside).focus({ preventScroll: true });
  if (again && was) { again.value = was[0]; tdGrow(again); again.scrollTop = was[3]; try { if (was[1] !== null) again.setSelectionRange(was[1], was[2]); } catch {} }
}
function tdGrow(ta) { if (ta.tagName === 'TEXTAREA') { ta.style.height = 'auto'; ta.style.height = `${ta.scrollHeight}px`; } }
function tdPut(el, html) {
  if (!el || el._td === html || (el._td !== undefined && underPress())) return false;
  if (TD.picking && el.contains(TD.picking) && TD.picking === document.activeElement) return false;  // (a choice is open there: it is not shut under the person's hand)
  stayPut(el, () => tdKeep(el, () => { el.innerHTML = html; }));
  el._td = html;
  return true;
}
function tdDraw() {
  const all = document.querySelectorAll('[data-td]');
  if (!all.length) return;
  tdLoad();
  if (TD.ime) return;
  // (what was opened is gone, ticked in another window or deleted there: nothing is open, and what was written in it is kept)
  if (TD.open && TD.v && !tdOf(TD.open.id)) {
    const { wrote } = TD.open;
    TD.open = null; tdKept();
    if (wrote) toast(tt('这件在别的地方勾掉或删掉了，你写的字都留在它上面', 'That one was ticked off or deleted elsewhere; what you wrote is kept on it'), false);
  }
  for (const el of all) {
    // (over the lists of 总览: what grows there by itself does not push them away under the person's eyes)
    if (el.dataset.td === 'over' && $('#ov') && Date.now() - OV.plugged >= 2000 && tdStale(el)) ovStay($('#ov'), () => tdDraw1(el)); else tdDraw1(el);
  }
}
const tdStale = el => el.querySelector('.td-l')._td !== tdListHtml(el.dataset.td) || el.querySelector('.td-u')._td !== tdUnder(el.dataset.td);
function tdDraw1(el) {
  const key = el.dataset.td, b = tdBox(key), box = el.querySelector('.td-b'), l = el.querySelector('.td-l'), m = tdMenu(key), menu = el.querySelector('.td-menu');
  if (box) { box.classList.toggle('hot', TD.hot === key); box.classList.toggle('says', !!b.text.trim()); if (tdKind(key) === 'session') box.hidden = !b.up; }
  tdPut(el.querySelector('.td-u'), tdUnder(key));
  if (menu) { tdPut(menu, tdMenuHtml(m)); menu.hidden = !m; }
  if (tdPut(l, tdListHtml(key))) { for (const ta of l.querySelectorAll('textarea')) tdGrow(ta); el.dataset.n = l.querySelectorAll('.td-col').length || 1; }
  const x = TD.open && TD.open.key === key ? tdOf(TD.open.id) : null, w = (x && TD.typed.get(x.id)) || {};
  if (x) for (const [f, v] of [['title', w.title ?? x.title], ['note', w.note ?? x.note]]) { const ta = l.querySelector(`[data-td-${f}]`); if (ta && ta !== document.activeElement && ta.value !== v) { ta.value = v; tdGrow(ta); } }
}
// (EL is a choice whose word was refused, or never got there: it shows again what is so)
function tdAsIs(el) { const l = el.closest('.td-l'); if (l) l._td = null; if (S) render(); }
window.render = function () {
  TD2.render.apply(this, arguments);
  try { if (S) tdDraw(); } catch (e) { console.error(e); }
};

// ---------- the pages ----------
window.parseRoute = function () {
  const h = location.hash.replace(/^#/, '');
  return h === '/tasks' ? { name: 'tasks', mine: true } : h === '/tasks/agents' ? { name: 'tasks' } : TD2.parseRoute();
};
const tdTabs = () => `<span class="ag-tabs td-tabs"><a href="#/tasks" class="${route.mine ? 'on' : ''}">${tt('我的', 'Mine')}</a><a href="#/tasks/agents" class="${route.mine ? '' : 'on'}">${tt('agent 记的', 'Noted by agents')}</a></span>`;
function tdBuild() {
  if (!route.mine) {  // (what the agents noted: the page as it was, thinner)
    OLD.build();
    const h = $('#view .h-title');
    if (h) { h.classList.add('td-top'); h.querySelector('h2').insertAdjacentHTML('afterend', tdTabs()); }
    return;
  }
  $('#crumbs').innerHTML = `${I.chev}<b>${tt('任务', 'Tasks')}</b>`;
  $('#view').innerHTML = `<div class="page td-pg"><div class="td-wrap"><div class="h-title td-top"><h2>${tt('任务', 'Tasks')}</h2>${tdTabs()}<span class="right" id="tdBy"></span></div>${tdPlace('page')}</div></div>`;
  TD.tried = -1e9;
  // (what is to be done comes to mind while the page opens: the line has the keys at once, as far as nothing else has them)
  if (!phone()) setTimeout(() => { const el = document.getElementById('tdIn-page'), a = document.activeElement; if (el && (!a || a === document.body || a.closest('#ks'))) el.focus({ preventScroll: true }); }, 40);
}
function tdPageDraw(anew) {
  // (built before this part was there, as on a phone that opens on it: built now as it is)
  if (anew !== true && (!$('#view .td-top') || !$('#view .td-pg') !== !route.mine)) { build(); return tdPageDraw(true); }
  if (!route.mine) { tdLoad(); return renderTasks(); }
  draw('td-by', [TD.by, LANG], () => { const el = $('#tdBy'); if (el) el.innerHTML = `<span class="seg" role="group" aria-label="${tt('怎么排', 'Arranged by')}">${[['when', '按时间', 'By day'], ['place', '按项目', 'By project']].map(([k, zh, en]) => `<button type="button" data-td-by="${k}" aria-pressed="${TD.by === k}" class="${TD.by === k ? 'on' : ''}">${tt(zh, en)}</button>`).join('')}</span>`; });
}
DKPLUG.pages.tasks = { zh: '任务', en: 'Tasks', build: tdBuild, draw: () => tdPageDraw() };
// (what the agents noted, thinner: open, ended, archive, and the search; nothing there says that it waits on the person,
// which is the session's own prompt's to say. Each can be taken into the person's list)
Object.assign(TASKX, { thin: true, name: () => tt('agent 记的', 'Noted by agents'), acts: x => {
  const has = ((TD.v || {}).rows || []).some(r => r.src === x.id);
  return x.archived || !taskOpen(x) ? '' : has ? `<span class="task-do on">${tt('在你的清单里', 'On your list')}</span>` : `<button type="button" class="task-do" data-td-take="${esc(x.id)}">${tt('放进我的清单', 'Put on my list')}</button>`;
}, sig: () => ((TD.v || {}).rows || []).filter(r => r.src.startsWith('t-')).map(r => r.src), session: k => tdPlace('s:' + k.id), fill: box => { for (const el of box.querySelectorAll('[data-td]')) tdDraw1(el); },
  // (the person's list of one project, and how many of it are open)
  place: id => tdPlace('m:' + id), space: id => (tdSpace(id).length ? tdPlace('w:' + id) : ''), count: id => { tdLoad(); return id ? ((TD.v || {}).rows || []).filter(r => r.matter === id).length : 0; } });

// ---------- on the other pages ----------
DKPLUG.parts.push({ view: 'top', key: 'todo', sig: () => 0, html: () => tdPlace('over') });  // (first of all on 总览)
// (a project's page: over its material. While something is written in it the rest beside it is not drawn anew)
Object.assign(DKX, { brief: (id, repo) => (pjOn() ? '' : tdPlace('m:' + id)) + TD2.brief(id, repo), hold: () => TD2.hold() || TD.ime || !!(document.activeElement && document.activeElement.closest && document.activeElement.closest('#dkBrief [data-td]')) });
DKPLUG.cards.push(/^todo$/);
DKPLUG.unsent.push(() => TD.unsent.size > 0);  // (written down, and not at the deck yet)
DKPLUG.docks.push({ key: 'todo', href: '#/tasks', zh: '任务', en: 'Tasks' });
DKC.todo = () => ({ title: tt('任务', 'Tasks'), n: TD.v ? TD.v.rows.filter(x => x.at === 'today').length : 0, href: '#/tasks', load: () => tdLoad(), sig: () => 0, html: () => tdPlace('card') });
window.dkCardKey = href => (/^#?\/tasks$/.test(String(href || '').replace(/^[^#]*/, '')) ? 'todo' : TD2.dkCardKey(href));

// ---------- what is pressed ----------
// (an act here that says when the task ID is, or how often, pressed at EL: what is pressed in its row before the answer is
// there is for what it is then. With the answer, and the row in it when it was done)
function tdWhenSet(el, id, body) {
  const p = tdDo({ do: 'set', id, ...body }).then(j => {
    const x = j.ok ? tdIn(j, id) : null, li = x && el.closest('[data-td-row]');
    if (li) li.dataset.day = tdTime(x);  // (the row may not be drawn anew while a field in it has the keys)
    if (TD.dated.get(id) === p) TD.dated.delete(id);
    return [j, x];
  });
  TD.dated.set(id, p);
  return p;
}
// (the day the row EL is in stands for; null: another one was chosen there, and did not get to the deck, which was said)
async function tdStands(el, id) {
  tdDayNow();
  const on = TD.dated.get(id);
  if (!on) return tdDrawnDay(el);
  const x = (await on)[1];
  return x ? tdTime(x) : null;
}
const tdKeyOf = el => { const p = el.closest('[data-td]'); return p ? p.dataset.td : ''; }, tdIdOf = el => { const r = el.closest('[data-td-row]'); return r ? r.dataset.tdRow : ''; }, tdDrawnDay = el => { const r = el.closest('[data-td-row]'); return (r && r.dataset.day) || ''; };
// (the row after ID in the place EL is in, or the one before it: where the keys go when that one leaves)
function tdBeside(el, id) {
  const rows = [...(el.closest('[data-td]') || document).querySelectorAll('[data-td-row]')].map(r => r.dataset.tdRow), i = rows.indexOf(id);
  return rows[i + 1] || rows[i - 1] || '';
}
async function tdMove(el, id, to) {
  const key = tdKeyOf(el) || 'page', next = TD.next = tdBeside(el, id);
  if (!(await tdWhenSet(el, id, { to }))[0].ok) return;
  // (it is in another list now, perhaps on the same page: the keys stay where it was, on the next one)
  const a = document.activeElement, box = document.querySelector(`[data-td="${CSS.escape(key)}"]`), b = next && a && tdIdOf(a) === id && !tdOpened(key, id) && box ? tdName(box, next) : null;
  if (b) b.focus({ preventScroll: true });
  tdSay({ id, key, say: (zh, en) => tt(`放到「${zh}」了`, `Moved to ${en}`) });
}
// (what a session is given is what the person sees here: words that did not get to the deck yet are waited for)
async function tdSame(id) {
  await tdKept();
  const w = TD.typed.get(id), ok = !w || !Object.keys(tdNews(w, tdOf(id))).length;
  if (!ok) toast(tt('刚写的字还没存上，先没有交出去', 'What you wrote is not kept yet, so it was not given on'), false);
  return ok;
}
// (the form of a new session, with the task's words in it. What was asked meanwhile, another one or another page, stays: an
// answer that comes late opens nothing over it. The form keeps whose words it was opened with (`of`, kept.js and app.js), and
// gives that back as its session starts. DAY: the one it is for, or what will say it)
async function tdNewSession(x, day) {
  const n = ++nsAsked, at = location.hash, gone = () => n !== nsAsked || location.hash !== at || !!($('#newSess') && !$('#newSess').hidden);
  let j = null;
  day = await day;
  if (day === null || !(await tdSame(x.id)) || gone()) return;
  await TD.asking.get(x.id);  // (its project may just be on the way)
  try { j = await dkGet(`/api/todo?brief=${encodeURIComponent(x.id)}`, TD_LONG); } catch {}
  if (gone()) return;
  if (!j || j.ok !== true || !tdS(j.brief)) return toast((j && tdS(j.msg)) || tt('没读到这件任务，再试一次', 'The task could not be read: try again'), false);
  if (tdS(j.day) !== day) return toast(tt('它的日子刚在别的地方改过：看一眼再交', 'Its day was changed elsewhere just now: look at it before you give it away'), false);
  const m = tdS(j.matter), line = j.brief.slice(j.brief.lastIndexOf('\n\n') + 2), of = { todo: true, id: x.id, day, tail: line.slice(0, line.indexOf(x.id) + x.id.length) };
  if (phone()) return m ? kNewPhone(m, { prompt: j.brief, of }) : openNew('', { prompt: j.brief, of });
  if (typeof kWordsFor === 'function') kWordsFor(m);  // (the words of the form this one opens at: each project has its own)
  const was = tdO(KV.of), now = tdS(KV.words);
  // (words of a task put there before, for another one or for this. Left as they were, they make room. Written on, whatever
  // is left of them, they are kept for that task, and stand there again when its form is opened next: what is for two
  // sessions does not go to one. `words`: what stood there before them, which stays)
  if (was.todo) {
    const own = now.startsWith(was.words + '\n') ? was.words : '';
    if (now !== was.whole) {
      TD.drafts.set(was.id, { tail: was.tail, text: own ? now.slice(own.length + 1) : now });
      const it = was.id !== x.id && tdOf(was.id);
      if (it) toast(tt(`你给「${it.title.slice(0, 30)}」改过的话先收着，再给它开新会话时还在`, `What you wrote for ${it.title.slice(0, 30)} is kept, and is there when you open a new session for it again`));
    }
    KV.words = own;
  }
  const had = TD.drafts.get(x.id), words = tdS(KV.words);
  TD.drafts.delete(x.id);
  KV.seed = had ? had.text : j.brief;
  KV.of = { ...of, ...(had ? { tail: had.tail } : {}), words, whole: had ? '' : [words, j.brief].filter(Boolean).join('\n') };
  location.hash = m ? kNewHref(m) : '#/';
}
document.addEventListener('click', async e => {
  const q = s => (e.target.closest ? e.target.closest(s) : null);
  let el;
  if ((el = q('[data-td-by]'))) { TD.by = el.dataset.tdBy === 'place' ? 'place' : 'when'; store.set('deck.todoBy', TD.by); render(); return; }
  if ((el = q('[data-td-take]'))) {
    e.preventDefault(); e.stopPropagation();
    const id = tdNewId(), j = await tdDo({ do: 'add', id, src: el.dataset.tdTake, to: 'week' }), x = j.ok && tdIn(j, j.id);
    if (j.ok && j.id === id) kUndo(tt('放进你的清单了，在「这周」里', 'On your list, under This week'), () => tdDo({ do: 'delete', id }));
    else if (x) toast(tt(`已经在你的清单里了，在「${TD_AT[x.at][0]}」里`, `It is on your list already, under ${TD_AT[x.at][1]}`));
    return;
  }
  if (!q('[data-td]')) return;
  const key = tdKeyOf(e.target), b = tdBox(key), id = tdIdOf(e.target), field = () => { const f = document.getElementById(`tdIn-${key}`); if (f) f.focus({ preventScroll: true }); };
  if (q('[data-td-add]')) { tdAdd(key); field(); return; }
  if ((el = q('[data-td-unsent]'))) { tdUnsent(key, el.dataset.tdUnsent); field(); return; }
  if ((el = q('[data-td-pick]'))) { tdPick(key, +el.dataset.tdPick); return; }
  if ((el = q('[data-td-to]'))) { for (let r; (r = tdLine(b).r).said; ) b.off = [...b.off, r.said]; b.to = el.dataset.tdTo; render(); field(); return; }  // (by hand: no word of it says otherwise)
  if (q('[data-td-off]')) { b.off = [...b.off, tdLine(b).r.said]; render(); field(); return; }
  if (q('[data-td-untag]')) { b.tag = null; render(); field(); return; }
  if (q('[data-td-up]')) { b.up = true; render(); field(); return; }
  if ((el = q('[data-td-fold]'))) { const f = el.dataset.tdFold; TD.fold[f] = el.getAttribute('aria-expanded') === 'true'; store.set('deck.todoFold', TD.fold); render(); return; }
  if ((el = q('[data-td-all]'))) { TD.all.add(`${key}|${el.dataset.tdAll}`); render(); return; }
  if ((el = q('[data-td-tick]'))) { tdTick(el.dataset.tdTick, tdDrawnDay(el)); return; }
  if ((el = q('[data-td-undone]'))) { tdUndone(el.dataset.tdUndone); return; }
  if ((el = q('[data-td-open]'))) { tdOpen(key, el.dataset.tdOpen); return; }
  if (q('[data-td-shut]')) { tdShut(true); return; }
  if ((el = q('[data-td-move]'))) { tdMove(el, id, el.dataset.tdMove); return; }
  if ((el = q('[data-td-skip]'))) { TD.next = tdBeside(el, id); const day = await tdStands(el, id); if (day === null) return; const j = await tdDo({ do: 'skip', id, day }), x = j.ok && tdIn(j, id); if (x && x.day) toast(tt(`跳过了，下一次在${tdMd(tdNum(x.day))}`, `Skipped: the next one is on ${tdMd(tdNum(x.day))}`)); return; }
  if (q('[data-td-later]')) {
    const ids = TD.v.rows.filter(x => x.at === 'today' && x.left && !x.every).map(x => x.id), j = await tdDo({ do: 'later', ids }), was = tdL(j.was);
    if (j.ok && was.length) kUndo(tt(`${was.length} 件放到以后了`, `${was.length} put under Later`), () => tdDo({ do: 'back', was }));
    return;
  }
  if ((el = q('[data-td-noted]'))) { openTask(el.dataset.tdNoted); return; }
  if (id && !id.startsWith('g:') && !tdOpened(key, id) && !q('a, button, input, select, textarea') && q('.td-r') && !String(getSelection())) { tdOpen(key, id); return; }
  const x = TD.open && TD.open.id === id ? tdOf(id) : null;
  if (!x) return;
  if (q('[data-td-give]')) { TD.giving = true; render(); return; }
  if (q('[data-td-newses]')) { tdNewSession(x, tdStands(e.target, id)); return; }
  if ((el = q('[data-td-to-ses]'))) {
    // (it is given what stands here, as it was offered: these words, for this project and this day)
    const k = kOf(el.dataset.tdToSes), row = el.closest('[data-td-row]'), title = row.querySelector('[data-td-title]').value;
    const as = { matter: el.closest('.td-give').dataset.matter, title: title.trim() ? title : x.title, note: row.querySelector('[data-td-note]').value };
    for (const o of document.querySelectorAll('.td-give button')) o.disabled = true;
    const day = await tdStands(el, id), j = day !== null && (await tdSame(id)) ? await tdDo({ do: 'give', id, kept: el.dataset.tdToSes, tell: true, day, ...as }) : {};
    if (j.ok) { TD.giving = false; toast(k ? tt(`发给「${kTitle(k)}」了`, `Sent to ${kTitle(k)}`) : tt('发给它了', 'Sent')); }
    render();
    for (const o of document.querySelectorAll('.td-give button')) o.disabled = false;
    return;
  }
  if ((el = q('[data-td-back]'))) { const day = await tdStands(el, id); if (day === null) return; const j = await tdDo({ do: 'take', id, day, had: el.dataset.tdBack }); if (j.ok) toast(tt('收回来了。那条会话没有收到通知，要它停下得在它那里说', 'Taken back. That session was not told: to have it stop, say so there')); return; }
  if (q('[data-td-del]')) {
    TD.next = tdBeside(e.target, id);
    const day = await tdStands(e.target, id);
    if (day === null) return;
    await tdKept();
    TD.open = null;
    const j = await tdDo({ do: 'delete', id, day });
    if (j.ok) kUndo(tt(`删掉了「${x.title.slice(0, 40)}」`, `Deleted ${x.title.slice(0, 40)}`), () => tdDo({ do: 'restore', id }));
  }
});
document.addEventListener('change', async e => {
  const el = e.target, d = el.dataset || {};
  if (!el.closest || !el.closest('[data-td]')) return;
  const key = tdKeyOf(el), id = tdIdOf(el);
  if ('tdDay' in d) { tdDaySaid(el); clearTimeout(TD.dayT); TD.dayE = [el, id]; TD.dayT = setTimeout(tdDayNow, 700); return; }
  if (TD.picking === el) TD.picking = null;
  if ('tdPlace' in d) {
    if (el.value === '+') { TD.naming = id ? 'r:' + id : 'b:' + key; render(); const f = document.querySelector(`[data-td="${CSS.escape(key)}"] [data-td-listname]`); if (f) f.focus(); return; }
    const p = tdPlaceOf(el.value);
    if (id) { if (!(await tdDo({ do: 'set', id, matter: p.matter, list: p.list })).ok) tdAsIs(el); } else { tdBox(key).place = el.value ? p : null; if (!el.value && tdKind(key) !== 'page') tdBox(key).place = p; render(); }
  } else if ('tdEvery' in d) {
    tdDayNow();  // (the day chosen a moment ago goes first)
    if (!(await tdWhenSet(el, id, { every: el.value, ...(el.value === 'month' ? { on: +d.tdEvery } : {}) }))[0].ok) tdAsIs(el);
  } else if ('tdTitle' in d || 'tdNote' in d) tdKept();
});
const tdDayGood = el => el.validity.valid && (!el.value || TD_DAY.test(el.value));
// (a day just chosen: how often it can come back is said by it at once, and not by the one before)
function tdDaySaid(el) {
  const sel = el.closest('[data-td-row]').querySelector('[data-td-every]');
  if (!sel || !tdDayGood(el)) return;
  const n = el.value ? tdNum(el.value) : tdToday(), on = tdYmd(n)[2], names = tdOften(n, false, on);
  for (const o of sel.querySelectorAll('option')) o.textContent = names[o.value];
  sel.dataset.tdEvery = on;
}
// (a day typed goes through others on its way: it is sent once the hand rests, or as it leaves the field. Changed back, it
// is sent again: the one before may still be on its way)
const tdDayNew = (el, id) => (tdOf(id) && tdDayGood(el) && el.value !== (el._sent ?? el.getAttribute('value') ?? '') ? { day: el.value, span: el.value ? 'day' : '' } : null);
function tdDayNow() { if (TD.dayT) tdDaySet(...TD.dayE); }
async function tdDaySet(el, id) {
  const to = tdDayNew(el, id);
  clearTimeout(TD.dayT); TD.dayT = 0;
  if (TD.picking === el) TD.picking = null;
  if (!to) return;
  el._sent = el.value;
  if (!(await tdWhenSet(el, id, to))[0].ok) { el._sent = null; tdAsIs(el); }
}
// (the name of a new list, given: it is there once something is on it)
async function tdNamed(el, take) {
  const n = TD.naming, name = el.value.trim();
  if (!n) return;
  TD.naming = '';
  if (take && name) { if (n.startsWith('r:')) await tdDo({ do: 'set', id: n.slice(2), matter: '', list: name }); else tdBox(n.slice(2)).place = { matter: '', list: name }; }
  render();
  const f = n.startsWith('b:') && document.getElementById(`tdIn-${n.slice(2)}`);
  if (f) f.focus({ preventScroll: true });
}
document.addEventListener('input', e => {
  const el = e.target, d = el.dataset || {};
  if (!el.closest || !el.closest('[data-td]')) return;
  if ('tdIn' in d) {
    const b = tdBox(tdKeyOf(el));
    b.text = el.value; b.sel = 0; b.shut = false;
    if (!b.text) { b.off = []; b.src = ''; }
    // (#name and a space: a name that is one there is, whole, is that one)
    const at = el.selectionStart, m = !TD.ime && !e.isComposing && at ? b.text.slice(0, at).match(/(^|[^A-Za-z0-9&/#])#([^\s#]{1,40})\s$/) : null, p = m && !/^\d+$/.test(m[2]) && tdChoices(m[2]).find(c => !c.fresh && c.name.toLowerCase() === m[2].toLowerCase());
    if (p) { const a = b.text.slice(0, at - m[2].length - 2); Object.assign(b, { text: a + b.text.slice(at), tag: { matter: p.matter, list: p.list, name: p.name } }); el.value = b.text; el.setSelectionRange(a.length, a.length); }
    if (!TD.ime) tdDraw();
  } else if ('tdTitle' in d || 'tdNote' in d) {
    if ('tdTitle' in d && el.value.includes('\n')) { const at = el.value.slice(0, el.selectionStart).replace(/\s*\n\s*/g, ' ').length; el.value = el.value.replace(/\s*\n\s*/g, ' '); el.setSelectionRange(at, at); }
    tdTyped('tdTitle' in d ? 'title' : 'note', el.value); tdGrow(el);
  }
});
document.addEventListener('compositionstart', e => { if (e.target.closest && e.target.closest('[data-td]')) TD.ime = true; });
document.addEventListener('compositionend', e => { if (!TD.ime) return; TD.ime = false; const b = e.target.dataset && 'tdIn' in e.target.dataset && tdBox(tdKeyOf(e.target)); if (b) b.text = e.target.value; if (TD.typed.size || TD.unsent.size) tdSoon(700); tdDraw(); });
document.addEventListener('focusin', e => {
  const el = e.target, box = el.closest && el.closest('.td-b'), hot = box ? tdKeyOf(el) : '';
  if (TD.ime) TD.ime = false;
  if (el.matches && el.matches('[data-td] select, [data-td] input[type="date"]')) TD.picking = el;
  if (hot !== TD.hot) { TD.hot = hot; if (document.querySelector('[data-td]')) tdDraw(); }
});
document.addEventListener('focusout', e => {
  const el = e.target, d = el.dataset || {};
  if (TD.picking === el) TD.picking = null;
  if ('tdDay' in d) tdDayNow(); else if ('tdTitle' in d || 'tdNote' in d) tdKept(); else if ('tdListname' in d && document.contains(el)) tdNamed(el, true);
});
// (a press outside the line shuts what is under it, when nothing is written there)
document.addEventListener('pointerdown', e => { if (TD.hot && e.target.closest && !e.target.closest('.td-b')) { TD.hot = ''; setTimeout(() => { if (document.querySelector('[data-td]')) tdDraw(); }, 0); } }, true);
// (a name offered is pressed: the line keeps the keys, and the caret its place)
document.addEventListener('mousedown', e => { if (e.target.closest && e.target.closest('.td-menu')) e.preventDefault(); });
document.addEventListener('pointermove', e => { if (TD.ticks.size && e.target.closest && e.target.closest('.td-l')) TD.hand = Date.now(); }, { passive: true });
document.addEventListener('selectionchange', () => { const el = document.activeElement; if (el && el.dataset && 'tdIn' in el.dataset && tdBox(tdKeyOf(el)).text.includes('#') && !TD.ime) tdDraw(); });
// (the page is left, or its tab: what is written goes at once, and so do a day just chosen, and a tick or one taken back that
// the deck may not have yet, as the person had it last. They get there though the page is gone; nobody asks again)
window.addEventListener('pagehide', () => {
  const go = body => fetch('/api/todo', { method: 'POST', keepalive: true, headers: { 'Content-Type': 'application/json', 'X-Deck': '1', 'X-Lang': LANG }, body: JSON.stringify({ ...body, from: TD.me, n: ++TD.n }) }).catch(() => {});
  for (const [id, w] of TD.typed) { const news = tdNews(w, tdOf(id)); if (Object.keys(news).length) go({ do: 'set', id, ...news }); }
  const day = TD.dayT && tdDayNew(...TD.dayE);
  if (day) go({ do: 'set', id: TD.dayE[1], ...day });
  for (const g of TD.ticks.values()) if (g.want !== g.is) go(tdTickBody(g));
  for (const [id, u] of TD.undoing) go({ do: 'undone', id, done: u.done });
});
document.addEventListener('visibilitychange', () => { if (document.hidden) { tdDayNow(); tdKept(); } });
let tdSized = 0;
window.addEventListener('resize', () => { cancelAnimationFrame(tdSized); tdSized = requestAnimationFrame(() => { if (S && document.querySelector('.td-pg')) tdDraw(); }); });

// ---------- by the keys ----------
const tdComposing = e => e.isComposing || e.keyCode === 229;
window.addEventListener('keydown', e => {
  const el = document.activeElement, d = (el && el.dataset) || {}, stop = () => { e.preventDefault(); e.stopImmediatePropagation(); };
  if (!el || tdComposing(e)) return;
  if ('tdIn' in d) {
    const key = tdKeyOf(el), b = tdBox(key), m = tdMenu(key);
    if (e.metaKey || e.ctrlKey || e.altKey) return;
    if (m && (e.key === 'ArrowDown' || e.key === 'ArrowUp')) { stop(); b.sel = (m.on + (e.key === 'ArrowDown' ? 1 : -1) + m.list.length) % m.list.length; tdDraw(); return; }
    // (a name that is one there is, written out whole: Enter puts the task down with it)
    if (m && (e.key === 'Tab' || (e.key === 'Enter' && (m.list[m.on].name.toLowerCase() !== m.tag.q.toLowerCase() || m.list[m.on].fresh)))) { if (!m.tag.q && e.key === 'Tab') return; stop(); tdPick(key, m.on); return; }
    if (e.key === 'Enter') { stop(); tdAdd(key); return; }
    if (e.key === 'Escape') { stop(); if (m) { b.shut = true; tdDraw(); } else { if (!b.text && tdKind(key) === 'session') b.up = false; el.blur(); render(); } return; }
    if (e.key === 'ArrowDown') { const r = document.querySelector(`[data-td="${CSS.escape(key)}"] [data-td-open]`); if (r) { stop(); r.focus(); } }
    return;
  }
  if ('tdListname' in d) { if (e.key === 'Enter' || e.key === 'Escape') { stop(); tdNamed(el, e.key === 'Enter'); } return; }
  if ('tdTitle' in d || 'tdNote' in d) {
    if (e.key === 'Escape' || (e.key === 'Enter' && ('tdTitle' in d ? !e.shiftKey : e.metaKey || e.ctrlKey))) { stop(); tdShut(true); }
    return;
  }
  if (e.metaKey || e.ctrlKey || e.altKey || /^(INPUT|TEXTAREA|SELECT)$/.test(el.tagName) || el.isContentEditable || ['#palette', '#settings', '#newSess', '#taskPanel', '#phoneMenu'].some(i => $(i) && !$(i).hidden)) return;
  const page = route.name === 'tasks' && route.mine, row = el.closest('[data-td-row]'), key = row ? tdKeyOf(row) : page ? 'page' : '', id = row ? row.dataset.tdRow : '';
  if (page && e.key.toLowerCase() === 'n') { stop(); const f = document.getElementById('tdIn-page'); if (f) f.focus(); return; }
  if (!key) return;
  if (e.key === 'Escape' && TD.open) { stop(); tdShut(true); return; }
  if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
    const rows = [...document.querySelectorAll(`[data-td="${CSS.escape(key)}"] [data-td-row] [data-td-open]`)], i = row ? rows.findIndex(r => r.closest('[data-td-row]') === row) : -1, up = e.key === 'ArrowUp', to = up ? (i > 0 ? rows[i - 1] : i < 0 ? null : document.getElementById(`tdIn-${key}`)) : rows[i + 1];
    if (to) { stop(); to.focus(); }
    return;
  }
  if (!row || row.classList.contains('open')) return;
  if (e.key === ' ') { stop(); TD.next = tdBeside(row, id); tdTick(id, tdDrawnDay(row)); return; }
  const to = { 1: 'today', 2: 'week', 3: 'later' }[e.key];
  if (to && !id.startsWith('g:')) { stop(); const x = tdOf(id); if (x && x.every) toast(tt('会重复的按它自己的日子来：可以跳过这次', 'One that repeats goes by its own days: it can be skipped'), false); else if (x) tdMove(row, id, to); }
}, true);
// (a space let go on a row's name would press it too, in some browsers)
window.addEventListener('keyup', e => { const el = document.activeElement; if (e.key === ' ' && el && el.dataset && 'tdOpen' in el.dataset) e.preventDefault(); }, true);

// ---------- given to a new session ----------
// (the session that was started has the task its form was opened for, whatever form was opened since, as long as the line that
// the agent is to run is still among its words. Words that only speak of a task, or quote that command, give nothing)
document.addEventListener('kstarted', async e => {
  const x = tdO(e.detail), kept = tdS(x.kept), text = tdS(x.text), of = tdO(x.of), had = TD.drafts.get(of.id);
  if (!of.todo || !kept) return;
  if (had && text.includes(had.text.trim())) TD.drafts.delete(of.id);  // (put by while it was on its way: it was sent)
  if (!text.includes(of.tail)) return;
  const body = { do: 'give', id: of.id, kept, day: of.day };
  let j;
  for (let n = 0; n < 6; n++) { if (n) await tdPause(5000); j = await tdDo(body, true); if (!j.lost) break; }
  if (!j.ok && (tdOf(of.id) || {}).kept !== kept) toast(tt(`会话开了，但没记上它在做这件任务：${j.msg}`, `The session is up, but that it does this task could not be noted: ${j.msg}`), false);
});

tdOutRead();
if (/^#\/tasks(\/|$)/.test(location.hash)) { route = parseRoute(); if (S) build(); }
dkPlugged();
if (S) render();
