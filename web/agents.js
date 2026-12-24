// Sturnus: the agents of this machine (brief 61). One page for what goes together when a maker brings out a new model:
// each agent's program (its version, an update from here), what new sessions are given (a model, an effort, some words;
// for everything, or for one project), and the sessions there are, brought over to another model one at a time. The
// same choice stands in two more places, next to what it is of: the form for a new session, and a session's head.
//
// Loaded before kept.js, which draws its first page as it is read (`#/agents` may be that page) and has the rest of
// what is used here by the time any of it is called. What it asks the deck is GET /api/agents (`agAsk`), read only
// while one of these places is in sight. Every word the deck sends is escaped before it is written into the page.

'use strict';

const AG = { j: null, at: 0, busy: false, gen: 0, given: null, scope: '', words: null, target: {}, pick: new Map(), rest: false, day: false, more: false, want: {}, saving: Promise.resolve() };
const AGK = ['claude', 'codex'];
const AG_EFFORTS = ['low', 'medium', 'high', 'xhigh', 'max'];
const agE = encodeURIComponent;
const agHref = id => `#/agents${id ? '/' + agE(id) : ''}`;

// ---------- reading ----------
// (an answer asked for before the person changed something says what was: it is not shown, and the page asks again)
async function agAsk(force) {
  if (AG.busy) return AG.run;  // (one under way: its end is waited for)
  if (!force && (document.hidden || Date.now() - AG.at < 8000)) return;
  let done;
  AG.run = new Promise(r => { done = r; });
  AG.busy = AG.bad = true;  // (bad: the last asking brought no answer)
  const gen = AG.gen, stop = new AbortController(), late = setTimeout(() => stop.abort(), 20000);
  try {
    const r = await fetch('/api/agents', { cache: 'no-store', headers: { 'X-Lang': LANG }, signal: stop.signal });
    if (r.status === 401) location.reload();
    const j = r.ok ? await r.json() : null;
    if (j && j.ok && gen === AG.gen) { AG.j = j; AG.bad = false; }
  } catch {}
  clearTimeout(late);
  AG.busy = false; AG.at = gen === AG.gen ? Date.now() : 0;
  done();
  if (S) render();
}
async function agDo(what, body) {
  AG.gen++; AG.at = 0;
  const j = await api(what, body).catch(e => ({ ok: false, msg: e.message }));
  if (j.msg && !j.ask) toast(j.msg, !!j.ok);
  await load();
  AG.busy = false;
  await agAsk(true);
  return j;
}
// (an update under way is looked at every other second, so that its end is seen)
setInterval(() => { if (AG.j && !document.hidden && AG.j.agents.some(a => a.update && a.update.running)) agAsk(true); }, 2000);

// ---------- what is known ----------
const agOf = kind => ((AG.j || {}).agents || []).find(a => a.kind === kind) || null;
const agModels = kind => (agOf(kind) || {}).models || [];
// (a choice made here and not yet kept counts already: the next one builds on it)
const agPrefs = (kind, project) => { const w = AG.want[`${project || ''}:${kind}`]; if (w) return w; const p = (AG.j || {}).prefs || {}; return ((project ? (p.projects || {})[project] : p.all) || {})[kind] || {}; };
// (the project a way in names: one made one with another is that one; one that is gone is none)
function agScope(id) {
  const j = AG.j || {}, at = ((j.into || {})[id]) || id || '';
  return (j.projects || []).some(p => p.id === at) ? at : '';
}
const agWords = project => { const p = (AG.j || {}).prefs || {}; return String(((project ? (p.projects || {})[project] : p.all) || {}).words || ''); };
// (a model in the words its maker uses: `opus` and `claude-opus-5-6` are Opus and Opus 5.6)
// (what M wants of the agent's program, where the one here is older: `opus` is an older Opus until it is updated)
const agLate = (kind, m) => { const ver = (agOf(kind) || {}).version; return m && m.needs && ver && verNewer(m.needs, ver) ? m.needs : ''; };
// (whether `opus` is on the program here what its maker's list says: not on an older one, and not said of one unknown)
const agSure = (kind, m) => !m.needs || (!!(agOf(kind) || {}).version && !agLate(kind, m));
const agName = (kind, id) => { const m = agModels(kind).find(x => x.id === id); return m ? (agSure(kind, m) && m.now_name) || m.name : kModelName(id) || id; };
// (a model in full, for a choice that lasts: one that follows its family's newest says so, and which that is now)
function agFull(kind, id) {
  const m = agModels(kind).find(x => x.id === id);
  if (!m || !m.alias) return agName(kind, id);
  const now = String(m.now_name || '').replace(m.name, '').trim();
  const late = now && agLate(kind, m);
  return late ? tt(`${m.name} 最新版（更新到 ${late} 后是 ${now}）`, `newest ${m.name} (${now} once updated to ${late})`) : now && !agSure(kind, m) ? tt(`${m.name} 最新版（${m.needs} 起是 ${now}）`, `newest ${m.name} (${now} from ${m.needs} on)`) : now ? tt(`${m.name} 最新版（${now}）`, `newest ${m.name} (${now})`) : tt(`${m.name} 最新版`, `newest ${m.name}`);
}
const agSay = (kind, p) => [p.model && agName(kind, p.model), p.effort].filter(Boolean).join(' · ');
const agFam = id => (String(id || '').match(/^(?:claude-)?(fable|opus|sonnet|haiku)/) || [])[1] || '';
const agVer = id => (String(id || '').match(/^claude-[a-z]+-(\d+)(?:-(\d{1,2}))?(?!\d)/) || []).slice(1).map(x => +x || 0);
// (the newest of one of Claude Code's families: what its own list says the family's name stands for now; without one,
// the highest number any session here answered with)
function agNewest(fam) {
  const m = agModels('claude').find(x => x.id === fam) || {}, now = agVer(m.now);
  if (now.length && agSure('claude', m)) return now;
  let top = null;
  for (const k of S.kept || []) { const id = (k.model || {}).model; if (agFam(id) !== fam) continue; const v = agVer(id); if (v.length && (!top || v[0] > top[0] || (v[0] === top[0] && v[1] > top[1]))) top = v; }
  return top;
}
// (the newest of the family of ID, as `[5, 6]`, where ID is an older one of it)
function agNewer(id) {
  const top = agNewest(agFam(id)), v = agVer(id);
  return top && v.length && (v[0] < top[0] || (v[0] === top[0] && v[1] < top[1])) ? top : null;
}
// whether K would change if it were brought over to TO (what a tick by itself goes by)
// (one given another model already, and not yet answered with it, counts as on that)
function agDiffers(k, to) {
  const was = k.model || {}, nx = k.next || {}, m = { model: nx.model || was.model, effort: nx.effort || was.effort }, old = ((AG.j || {}).old || []).includes(k.id);
  if (to.effort && m.effort && m.effort !== to.effort) return true;
  if (!to.model) return old;  // (the same model, on the program now installed)
  if (k.kind !== 'claude') return !!m.model && m.model !== to.model;
  const fam = agFam(to.model);
  if (!fam || fam !== agFam(m.model)) return !!m.model;
  if (old) return true;
  if (/^claude-/.test(to.model)) return m.model !== to.model;
  return !!agNewer(m.model);
}
// (what a kind's sessions are brought over to unless the person says otherwise: what is set for everything, else what
// the agent's own settings say)
function agTo(kind) {
  const p = agPrefs(kind), own = (agOf(kind) || {}).own || {}, t = AG.target[kind] || {};
  const model = t.model != null ? t.model : p.model || own.model || '';  // (nothing set anywhere: the same model, so only one on an older program is ticked)
  return { model, effort: t.effort != null ? t.effort : p.effort || '' };
}

// ---------- a choice of a model and of an effort ----------
// (FIRST: what stands for "nothing chosen", in words that say what is then taken. A value not in the list — set by
// hand, or a model that is gone — stays in it as it is)
const agOpts = (list, v, first) => `<option value=""${v ? '' : ' selected'}>${esc(first)}</option>${list.map(([x, l]) => `<option value="${esc(x)}"${x === v ? ' selected' : ''}>${esc(l)}</option>`).join('')}${v && !list.some(([x]) => x === v) ? `<option value="${esc(v)}" selected>${esc(v)}</option>` : ''}`;
// (the models of an agent to choose from: where some names follow the newest version, those first, then each version by
// itself. One that wants a newer program says so; one no longer to be had is only there where it is what is set)
function agModelOpts(kind, v, first) {
  const all = agModels(kind), list = all.filter(m => !m.gone || m.id === v);
  const opt = m => { const needs = !m.alias && agLate(kind, m); return `<option value="${esc(m.id)}"${m.id === v ? ' selected' : needs ? ' disabled' : ''}>${esc(agFull(kind, m.id))}${needs ? esc(tt(`（要先更新到 ${needs}）`, ` (needs ${needs})`)) : ''}${m.gone ? tt('（已停用）', ' (retired)') : ''}</option>`; };
  const part = (label, xs) => (xs.length ? `<optgroup label="${esc(label)}">${xs.map(opt).join('')}</optgroup>` : '');
  return `${first == null ? '' : `<option value=""${v ? '' : ' selected'}>${esc(first)}</option>`}${v && !all.some(m => m.id === v) ? `<option value="${esc(v)}" selected>${esc(v)}</option>` : ''}${list.some(m => m.alias)
    ? part(tt('总用最新版（括号里是现在的）', 'Always the newest (now, in brackets)'), list.filter(m => m.alias)) + part(tt('固定在一个版本', 'One version, kept'), list.filter(m => !m.alias)) : list.map(opt).join('')}`;
}
function agSelects(kind, p, names, attr) {
  const models = agModels(kind), m = agModels(kind).find(x => x.id === (p.model || names.of)), eff = (m && m.efforts && m.efforts.length ? m.efforts : AG_EFFORTS).map(x => [x, x]);
  const model = models.length ? `<select class="ag-sel" ${attr}="${kind}:model" aria-label="${esc(FULL[kind] + ' · ' + tt('模型', 'model'))}">${agModelOpts(kind, p.model || '', names.model)}</select>`
    : `<input class="field ag-sel" ${attr}="${kind}:model" value="${esc(p.model || '')}" maxlength="80" spellcheck="false" autocomplete="off" placeholder="${esc(names.model)}" aria-label="${esc(FULL[kind] + ' · ' + tt('模型', 'model'))}">`;
  return `${model}<select class="ag-sel eff" ${attr}="${kind}:effort" aria-label="${esc(FULL[kind] + ' · ' + tt('思考强度', 'effort'))}">${agOpts(eff, p.effort || '', names.effort)}</select>`;
}

// ---------- the agents' programs: their version, and an update from here ----------
// (the line under an agent's name in its card, kAgentsHtml; RUNS: how many of its sessions run, in words)
function agUpHtml(g, runs = '') {
  const a = agOf(g.kind), can = ['claude', 'codex'].includes(g.kind);
  if (!a || !g.here || !can) return '';
  const u = a.update, newer = a.newest && g.version && verNewer(a.newest, g.version), old = (S.kept || []).filter(k => k.kind === g.kind && (AG.j.old || []).includes(k.id)).length;
  const tell = (cls, words, out) => (out ? `<details class="ag-out"><summary class="${cls}">${esc(words)}</summary><pre>${esc(out)}</pre></details>` : `<span class="${cls}">${esc(words)}</span>`);
  const said = u && u.running ? `<span class="ag-run"><i class="kspin"></i>${tt('正在更新', 'Updating')}</span>`
    : u ? tell(...(!u.ok ? ['bad', tt('没更新成，看它说了什么', 'Not updated: what it said'), u.out || tt('它什么也没说', 'It said nothing')]
      : u.to && u.from && u.to !== u.from ? ['ok', tt(`已从 ${u.from} 更新到 ${u.to}`, `Updated from ${u.from} to ${u.to}`), u.out]
        : u.to && u.to === u.from ? ['', tt('已经是最新的', 'It is the newest already'), u.out] : ['', tt('更新命令跑完了，看它说了什么', 'The update has run: what it said'), u.out]))
          : newer ? `<span>${esc(tt(`有新版 ${a.newest}`, `${a.newest} is out`))}</span>` : '';
  return `<div class="ag-up"><div class="t">${runs ? `<span>${esc(runs)}</span>` : ''}${said}${old ? `<button type="button" class="lnk" data-ag-tosessions>${tt(`${old} 条会话还在用旧版`, `${old} session${old > 1 ? 's' : ''} still on the older one`)}</button>` : ''}</div>
    ${u && u.running ? '' : `<button type="button" class="btn sm" data-ag-update="${g.kind}">${newer ? tt('更新', 'Update') : tt('检查并更新', 'Check and update')}</button>`}</div>`;
}

// ---------- what new sessions are given ----------
function agPrefsHtml() {
  const j = AG.j, id = agScope(AG.scope), proj = (j.projects || []).find(p => p.id === id), set = Object.keys((j.prefs || {}).projects || {}).filter(x => (j.projects || []).some(p => p.id === x));
  const chip = (x, name, title = '') => `<button type="button" data-ag-scope="${esc(x)}" aria-pressed="${x === id}" class="${x === id ? 'on' : ''}"${title ? ` title="${esc(title)}"` : ''}>${esc(name)}</button>`;
  const shown = id && !set.includes(id) ? [...set, id] : set, others = (j.projects || []).filter(p => !shown.includes(p.id));
  const rows = AGK.filter(k => (agOf(k) || {}).here).map(kind => {
    const p = agPrefs(kind, id), all = agPrefs(kind), own = (agOf(kind) || {}).own || {};
    const own_ = x => own[x] ? tt(`它自己的：${x === 'model' ? agFull(kind, own.model) : own.effort}`, `Its own: ${x === 'model' ? agFull(kind, own.model) : own.effort}`) : tt('它自己的', 'Its own');
    const first = x => !id ? own_(x) : all[x] ? tt(`跟全局：${x === 'model' ? agFull(kind, all.model) : all.effort}`, `Everywhere: ${x === 'model' ? agFull(kind, all.model) : all.effort}`) : tt('跟全局', 'As everywhere');
    return `<div class="ag-pr"><span class="who">${mark(kind, '', 'xs')}<b>${esc(FULL[kind])}</b></span>${agSelects(kind, p, { model: first('model'), effort: first('effort'), of: (id && all.model) || own.model }, 'data-ag-set')}</div>`;
  }).join('');
  const words = AG.words && AG.words.id === AG.scope ? AG.words.text : agWords(id), most = j.words_most || 2000, dirty = words.trim() !== agWords(id).trim();
  return `<div class="ag-scope"><div class="ag-chips" role="group" aria-label="${tt('对哪里生效', 'What it is for')}">${chip('', tt('全局', 'Everywhere'))}${shown.map(x => { const p = j.projects.find(q => q.id === x); return chip(x, p.title, p.show); }).join('')}</div>
      ${others.length ? `<select class="ag-sel add" data-ag-scopeto aria-label="${tt('给一个项目单独设', 'Set it for one project')}"><option value="">${tt('给一个项目单独设…', 'Set it for one project…')}</option>${others.map(p => `<option value="${esc(p.id)}">${esc(p.title)}</option>`).join('')}</select>` : ''}</div>
    <p class="ag-lead">${proj ? tt(`在 <b>${esc(proj.title)}</b> 里开的新会话用它；没单独设的跟全局。`, `New sessions in <b>${esc(proj.title)}</b> are given this; what is not set here is as everywhere.`) : tt('从这里开的新会话用它。也写进 agent 自己的设置，你在终端里手动开的也一样；只有 Claude Code 的强度写不进去，手动开时它用自己的。', 'New sessions started from here are given this. It is written into the agent’s own settings too, for those you open by hand in a terminal; only Claude Code’s effort cannot be, and there it uses its own.')}</p>
    <div class="ag-prs"><div class="ag-pr hd"><span></span><span>${tt('模型', 'Model')}</span><span>${tt('思考强度', 'Effort')}</span></div>${rows}</div>
    ${proj && !proj.path ? `<p class="ag-note">${tt('这个项目没有自己的文件夹，给它的话没法送到它的会话里：写在全局里。', 'This project has no folder of its own, so words for it would not reach its sessions: write them for everywhere.')}</p>` : `<label class="ag-w"><span>${proj ? tt('给这个项目里所有 agent 的话', 'Words for every agent on this project') : tt('给所有 agent 的话', 'Words for every agent')}</span>
      <textarea class="area" id="agWords" rows="4" maxlength="${most * 2}" placeholder="${tt('例如：先跑测试再说做完；提交说明用英文；界面文案不用比喻', 'e.g. Run the tests before you call it done. Commit messages in English.')}">${esc(words)}</textarea></label>
    <div class="ag-wf"><span class="hint">${tt('每条新会话开始时会读到，哪种 agent 都一样。当场说的话比它优先。', 'Every new session reads it as it begins, whichever agent it is. What you say in the session goes before it.')}</span><span class="n" id="agWordsN">${[...words].length > most * .8 ? `${[...words].length} / ${most}` : ''}</span><button type="button" class="btn primary" data-ag-words ${dirty ? '' : 'disabled'}>${tt('保存', 'Save')}</button></div>`}`;
}

// ---------- sessions that sessions start ----------
// (the person's switch over it, what came of it in the last day, a line to pull open, and the most there may be)
const AGHOW = { own: ['交给它自己做', 'its own work now'], pass: ['转给它的项目', 'passed on to its project'], answer: ['做完回答启动它的会话', 'answers the one that started it'] };
function agStartsHtml() {
  const x = (AG.j || {}).starts || { day: [] }, by = new Map(), n = x.day.length;
  const link = (id, name) => { const k = id && kOf(id); return k ? `<a href="${kHref(k)}" title="${esc(kTitle(k))}">${esc(kTitle(k))}</a>` : esc(name); };
  for (const d of x.day) { const at = d.by_kept || `~${d.by}`, k = d.by_kept && kOf(d.by_kept), was = by.get(at) || { name: k ? kTitle(k) : d.by, n: 0 }; was.n++; by.set(at, was); }
  const who = [...by.values()].sort((a, b) => b.n - a.n), few = who.slice(0, 3).map(w => (who.length > 1 ? tt(`${w.name} ${w.n} 个`, `${w.name} ${w.n}`) : w.name)).join(tt('，', ', ')) + (who.length > 3 ? tt(' 等', ' and more') : '');
  return `<div class="agp-h"><h3>${tt('会话自己开会话', 'Sessions that start sessions')}</h3><label class="switch"><input type="checkbox" data-ag-starts ${x.on ? 'checked' : ''} aria-label="${tt('会话可以自己开新会话', 'A session may start another one by itself')}"></label></div>
    <p class="ag-lead">${x.on ? tt('要另一个 agent 复查，或者有一块能单独往下做的活时，会话可以自己开一条新会话：什么时候开、开在哪、用哪个 agent 和模型，都由它判断，开完告诉你一声。新会话列在它的项目下面，写明是谁开的，你随时可以接过去或停掉。', 'When its work wants another agent’s look, or a piece of it can go on by itself, a session may start a new one: when, where, with which agent and model is its own judgment, and it tells you afterwards. The new one is listed under its project and says who started it; you can take it over or stop it.')
      : tt('已关掉：会话不能自己开新会话，也不能组队，或为了把活转给别的项目而开新会话。给开着的会话发消息照常。', 'Off: no session starts another one, a team, or one on another project to pass work on to it. Messages to open sessions go as before.')}</p>
    ${x.on && x.held ? `<p class="ag-note">${tt('总览里的「项目档案」关着：它关着的时候，会话也开不了新会话。', '“Packages” is off on the overview: while it is, sessions cannot start sessions either.')}</p>` : ''}
    ${n ? `<details class="ag-day"${AG.day ? ' open' : ''}><summary data-ag-day><span>${esc(tt(`最近 24 小时开了 ${n} 条：${few}`, `${n} in the last 24 hours, by ${few}`))}</span>${chev(false)}</summary><ul>${x.day.map(d => `<li data-ag-one="${esc(d.kept)}"><b>${link(d.kept, d.name)}</b><time>${esc(agoT(d.at))}</time><small>${esc(tt('启动它的：', 'Started by '))}${link(d.by_kept, d.by)} · ${esc(tt(...AGHOW[d.how] || AGHOW.answer))}</small></li>`).join('')}</ul></details>`
      : `<p class="ag-day">${tt('最近 24 小时没有会话开过新会话。', 'No session started one in the last 24 hours.')}</p>`}
    ${x.on ? `<p class="ag-note">${tt(`一条会话一天最多开 ${x.one} 条，全部一天最多 ${x.all} 条；同时在做的，一个项目最多 ${x.project} 条，全部最多 ${x.once} 条。`, `At most ${x.one} a day from one session and ${x.all} from all; at once ${x.project} on a project and ${x.once} in all.`)}</p>` : ''}`;
}

// ---------- the sessions there are, brought over ----------
const agRuns = k => !!k.live;
const agCan = k => !(((AG.j || {}).cannot || {})[k.id]);
const agMoving = k => (k.moving && k.moving.stage !== 'up' ? k.moving : null);
function agList() {
  const rows = (S.kept || []).filter(k => !k.archived && ['claude', 'codex'].includes(k.kind) && !((kLive(k) || {}).parent_id));
  const by = (a, b) => (b.moving ? 1 : 0) - (a.moving ? 1 : 0) || kAt(b) - kAt(a), ago30 = Date.now() / 1000 - 30 * 86400;
  return { on: rows.filter(agRuns).sort(by), off: rows.filter(k => !agRuns(k) && kAt(k) > ago30 && agCan(k)).sort(by) };
}
// (ticked: as the person left it, else a session that runs and would change)
const agTicked = k => agCan(k) && !agMoving(k) && (AG.pick.has(k.id) ? AG.pick.get(k.id) : agRuns(k) && agDiffers(k, agTo(k.kind)));
function agMoveWords(m) {
  const to = m.stage === 'failed' ? '' : m.stage === 'wait' ? (m.why || tt('排着', 'queued')) : m.stage === 'ending' ? tt('正在结束旧的', 'ending the old one') : m.stage === 'starting' ? tt('正在接着开', 'starting it again') : '';
  return m.stage === 'failed' ? m.why || tt('没换成', 'Not changed') : to;
}
function agRow(k) {
  const m = k.model || {}, mv = k.moving, why = ((AG.j || {}).cannot || {})[k.id], old = ((AG.j || {}).old || []).includes(k.id), tick = agTicked(k), sp = kSpace(k.space);
  const st = !mv ? (why ? `<span class="why">${esc(why)}</span>` : `<span>${esc(kStand(k)[1])}</span>`)
    : mv.stage === 'up' ? `<span class="ok">${tt('已换好', 'Changed')}</span>`
      : `<span class="${mv.stage === 'failed' ? 'bad' : ''}">${mv.stage === 'failed' ? '' : '<i class="kspin"></i>'}${esc(agMoveWords(mv))}</span>`;
  const to = agMoving(k) || (k.next && agDiffers({ ...k, next: null }, k.next) ? k.next : null);
  const can = mv && mv.stage === 'wait' && !mv.now, of = mv ? ` data-ag-asked="${+mv.asked || 0}"` : '', acts = mv && ['wait', 'failed'].includes(mv.stage) ? `<span class="a">${can ? `<button type="button" class="lnk" data-ag-now="${esc(k.id)}"${of} title="${tt('不等这一轮和后台命令，直接结束它再接着开：做到一半的停在那里，排着队的消息要重发；没发出的字还是会等', 'Neither its turn nor what runs in the background is waited for: what is half done stops there, and messages in its queue are to be sent again. Words not sent still are waited for')}">${tt('现在就换', 'Change it now')}</button>` : ''}<button type="button" class="lnk" data-ag-drop="${esc(k.id)}"${of}>${mv.stage === 'wait' ? tt('不换了', 'Leave it') : tt('知道了', 'All right')}</button></span>` : '';
  return `<div class="ag-r${why ? ' no' : ''}${mv ? ' mv' : ''}"><label><input type="checkbox" data-ag-pick="${esc(k.id)}" ${tick ? 'checked' : ''} ${why || agMoving(k) ? 'disabled' : ''} aria-label="${esc(kTitle(k))}"></label>${mark(k.kind, '', 'xs')}
    <a class="t" href="${kHref(k)}" title="${esc(kTitle(k))}"><b>${esc(kTitle(k))}</b><small>${esc([k.matter ? k.matter.title : '', sp ? sp.name : ''].filter((x, i, a) => x && a.indexOf(x) === i).join(' · '))}</small></a>
    <span class="m">${m.model ? esc(agName(k.kind, m.model)) : tt('还没答过', 'no answer yet')}${m.effort ? `<em>${esc(m.effort)}</em>` : ''}${old ? `<em class="old" title="${tt('它开着的时候程序更新过：现在跑的还是旧版，换一次就用上新版', 'The program was updated while it ran: it is on the older version until it is brought over')}">${tt('旧版程序', 'older program')}</em>` : ''}${to && agSay(k.kind, to) ? `<i class="to"${agMoving(k) ? '' : ` title="${tt('下次回答时用它', 'What it answers with next')}"`}>${chev(false)}${esc(agSay(k.kind, to))}</i>` : ''}</span>
    <span class="s">${st}${acts}</span></div>`;
}
function agMovesHtml() {
  const { on, off } = agList(), kinds = ['claude', 'codex'].filter(x => (agOf(x) || {}).here && [...on, ...off].some(k => k.kind === x)), n = [...on, ...(AG.rest ? off : off.filter(k => AG.pick.get(k.id)))].filter(agTicked).length;
  if (!kinds.length) return `<p class="ag-note">${tt('还没有会话。', 'No sessions yet.')}</p>`;
  const to = kinds.map(x => { const t = agTo(x); return `<div class="ag-to"><span class="who">${mark(x, '', 'xs')}<b>${tt('换到', 'To')}</b></span>${agSelects(x, t, { model: tt('模型不变', 'Same model'), effort: tt('强度不变', 'Same effort'), of: t.model }, 'data-ag-target')}</div>`; }).join('');
  return `<div class="ag-tos"><div class="k">${to}</div><button type="button" class="btn primary" data-ag-go ${n ? '' : 'disabled'}>${n ? tt(`换 ${n} 条`, `Change ${n}`) : tt('没有勾选', 'None ticked')}</button></div>
    <div class="ag-rows">${on.map(agRow).join('') || `<p class="ag-note">${tt('现在没有会话在跑。', 'No session runs now.')}</p>`}</div>
    ${off.length ? `<button type="button" class="ks-more ag-rest" data-ag-rest aria-expanded="${AG.rest}">${chev(AG.rest)}${tt(`没在跑的 ${off.length} 条（最近 30 天）：勾上的，下次继续时用新的`, `${off.length} not running (last 30 days): a ticked one takes it up when it is gone on with`)}</button>
      ${AG.rest ? `<div class="ag-rows">${off.slice(0, 200).map(agRow).join('')}</div>` : ''}` : ''}`;
}

// ---------- the page ----------
function kBuildAgents() {
  AG.at = 0;
  $('#view').innerHTML = `<div class="page agp"><div class="h-title"><h2>Agent</h2><span class="sub">${tt('更新程序，设新会话用什么，把已有会话换到新模型', 'Update the programs, set what new sessions use, bring sessions over to a new model')}</span></div>
    <div class="ag-list" id="agList"></div>
    <div class="agp-2"><div class="agp-l"><section class="agp-s"><h3>${tt('新会话用什么', 'What new sessions use')}</h3><div id="agPrefs"></div></section>
    <section class="agp-s" id="agStarts"></section></div>
    <section class="agp-s" id="agMoves"><h3>${tt('已有会话换模型', 'Change the model of the sessions there are')}</h3><p class="ag-lead">${tt('一条一条来：等它这一轮做完，在原来的窗格里结束再接着原来的对话开。输入框里有没发出的字、停在提示上的，会等着；Claude Code 在后台还有命令没跑完的也等。', 'One at a time: once its turn is over, each is ended and goes on with its own conversation in the pane it had. One with words not sent or at a prompt is waited for; so is a Claude Code session with a command still running in the background.')}</p><div id="agMvs"></div></section></div></div>`;
}
const agPageSig = () => [AG.j, AG.scope, AG.target, [...AG.pick], AG.rest, LANG, agList().on.concat(AG.rest ? agList().off : []).map(k => [k.id, kTitle(k), kStand(k)[1], k.model, k.moving, k.next, k.matter && k.matter.title, k.space]), agList().off.length];
function kDrawAgents() {
  const held = () => document.activeElement;
  agAsk();
  if (AG.scope !== (route.project || '') && route.name === 'agents') { AG.scope = route.project || ''; AG.words = null; }
  draw('agents', [kAgentsSig(), AG.j && [AG.j.agents.map(a => [a.update, a.newest]), AG.j.old]], () => { $('#agList').innerHTML = kAgentsHtml(true); });
  if (!AG.j) { draw('agprefs', ['none', LANG], () => { $('#agPrefs').innerHTML = $('#agMvs').innerHTML = $('#agStarts').innerHTML = `<p class="ag-note">${tt('正在读…', 'Reading…')}</p>`; }); return; }
  draw('agstarts', [AG.j.starts, AG.day, ((AG.j.starts || {}).day || []).map(d => [d.kept, d.by_kept].map(x => { const k = x && kOf(x); return k && kTitle(k); })), Math.floor(Date.now() / 60000), LANG], () => {
    // (what has the keyboard keeps it: the switch, the list's own line, or the same link in the same row of it)
    const act = held() && $('#agStarts').contains(held()) ? held() : null, at = act && ['[data-ag-starts]', '[data-ag-day]'].find(x => act.closest(x));
    const row = act && act.closest('[data-ag-one]'), one = row && row.dataset.agOne, to = row && act.getAttribute('href');
    $('#agStarts').innerHTML = agStartsHtml();
    // (the same link by where it leads: one whose session was deleted is a link no more, and the row has one less)
    const el = at ? $('#agStarts').querySelector(at) : row ? [...$('#agStarts').querySelectorAll('[data-ag-one] a')].find(x => x.closest('[data-ag-one]').dataset.agOne === one && x.getAttribute('href') === to) : null;
    if (el) el.focus({ preventScroll: true });
  });
  // (a list opened, or words being written, are not taken from under the hand: drawn again once it is left)
  const inside = x => held() && $(x) && $(x).contains(held()) && /^(SELECT|INPUT|TEXTAREA)$/.test(held().tagName) && held().type !== 'checkbox';
  if (!inside('#agPrefs')) draw('agprefs', [AG.j.prefs, AG.j.projects, AG.j.into, AG.j.agents.map(a => [a.kind, a.here, a.own, a.models]), AG.scope, AG.words && AG.words.id, LANG], () => { $('#agPrefs').innerHTML = agPrefsHtml(); });
  if (!inside('#agMvs')) draw('agmoves', agPageSig(), () => {
    const at = held() && $('#agMvs').contains(held()) && held().dataset.agPick;  // (the box just ticked keeps the keyboard)
    $('#agMvs').innerHTML = agMovesHtml();
    if (at) { const el = [...document.querySelectorAll('[data-ag-pick]')].find(x => x.dataset.agPick === at); if (el) el.focus({ preventScroll: true }); }
  });
}

// ---------- a session's head: the menu of its model, and the line while it is being brought over ----------
// (Claude Code at its prompt, on the program now installed, takes a command typed into its terminal and changes at
// once. Every other session is ended and goes on with its conversation, given the new model: said in the menu)
function kModelMenu(k, s, md) {
  agAsk();
  const why = ((AG.j || {}).cannot || {})[k.id], old = ((AG.j || {}).old || []).includes(k.id), typed = !!s && !s.starting && k.kind === 'claude' && !old && sayHow(s) === 'type';
  const list = agModels(k.kind), fam = agFam(md.model), main = list.some(m => m.alias) ? list.filter(m => m.alias || (m.id === md.model && !list.some(x => x.now === m.id))) : list,
    rest = list.filter(m => !main.includes(m) && !m.gone && !main.some(x => x.now === m.id) && !agLate(k.kind, m)), eff = (list.find(m => m.id === md.model) || list[0] || {}).efforts || AG_EFFORTS, fast = kFast(md);
  if (!AG.j) return `<div class="ks-menu kmodel-menu" role="menu"><p class="kmodel-note">${tt('正在读…', 'Reading…')}</p></div>`;
  const opt = (what, v, label, on, can = !why) => `<button role="menuitemradio" aria-checked="${!!on}" data-kmset="${what}:${esc(v)}" ${can && !(on && !old) ? '' : 'disabled'} class="${on ? 'on' : ''}">${on ? I.check : '<span class="no"></span>'}${esc(label)}</button>`;
  const say = why ? tt(`从这里换不了：${why}`, `Cannot be changed from here. ${why}.`) : (typed ? tt('会在它的终端里输入 /model、/effort 或 /fast，马上换。Claude Code 会把这样设的模型和强度存成你的默认设置。', 'This types /model, /effort or /fast into its terminal: changed at once. Claude Code keeps a model and an effort set this way as your default.')
    : s ? tt(`${old ? '它跑的是旧版程序。' : ''}会等它这一轮做完，在原来的窗格里结束，再接着原来的对话开，用新的${old ? '程序和' : ''}模型。`, `${old ? 'It runs the older program. ' : ''}Once its turn is over it is ended and goes on with its conversation in the pane it has, on the new ${old ? 'program and ' : ''}model.`)
      : tt('它没有在跑：选好之后，下次点「继续」时用新的。', 'It is not running: it takes the new one up when you go on with it.'));
  return `<div class="ks-menu kmodel-menu" role="menu" aria-label="${tt('模型、思考强度、速度', 'Model, effort, speed')}">
    ${list.length ? `<div class="ks-mh">${tt('模型', 'Model')}</div>${main.map(m => { const up = m.alias && fam === m.id ? agNewer(md.model) : null; return opt('model', m.id, up && !m.now_name ? `${m.name} ${up.join('.')}` : agName(k.kind, m.id), m.alias ? fam === m.id && !up : md.model === m.id); }).join('')}
      ${rest.length ? `<details class="kmodel-old"><summary>${tt('别的版本', 'Other versions')}</summary>${rest.map(m => opt('model', m.id, m.name, md.model === m.id)).join('')}</details>` : ''}` : ''}
    <div class="ks-mh">${tt('思考强度', 'Effort')}</div><div class="kmodel-row">${eff.map(v => opt('effort', v, v, md.effort === v)).join('')}</div>
    ${k.kind === 'claude' ? `<div class="ks-mh">${tt('速度', 'Speed')}</div>${opt('fast', 'off', tt('标准', 'Standard'), !fast, typed)}${opt('fast', 'on', tt('快速（不在订阅额度里，按用量另外计费）', 'Fast (outside the plan: billed from usage credits)'), fast, typed)}` : ''}
    <p class="kmodel-note">${esc(say)}</p><a class="ks-mlink" href="${agHref()}">${tt('一次换多条，或改新会话的默认', 'Change several, or what new sessions use')}</a></div>`;
}
function agHeadLine(k) {
  const m = agMoving(k);
  if (!m) return '';
  const to = agSay(k.kind, m), bad = m.stage === 'failed', of = `data-ag-asked="${+m.asked || 0}"`;  // (which asking is meant: a click on a page that is behind reaches no other)
  return `<div class="kh-stop kh-move${bad ? ' error' : ''}" role="status"><span>${bad ? '' : '<i class="kspin"></i>'}${esc(bad ? tt('没换成：', 'Not changed: ') + (m.why || '') : tt(`正在换到 ${to}：`, `Changing to ${to}: `) + agMoveWords(m))}</span>
    ${m.stage === 'wait' && !m.now ? `<button type="button" class="kh-stop-no" data-ag-now="${esc(k.id)}" ${of}>${tt('现在就换', 'Change it now')}</button>` : ''}${['wait', 'failed'].includes(m.stage) ? `<button type="button" class="kh-stop-no" data-ag-drop="${esc(k.id)}" ${of}>${bad ? tt('知道了', 'All right') : tt('不换了', 'Leave it')}</button>` : ''}</div>`;
}
// (whether a click in the menu is a command to type — kept.js does that — or a session to bring over)
const agTyped = (k, s) => !!s && !s.starting && k.kind === 'claude' && !((AG.j || {}).old || []).includes(k.id) && sayHow(s) === 'type';

// ---------- the form for a new session ----------
// (what this one is given: what is set for its project, else everywhere, said in the first choice; another picked here
// is for this one session)
function agNewHtml(kind, cwd, matter = '') {
  agAsk();
  if (!AG.j || !AGK.includes(kind)) return '';
  const g = agGiven(kind, String(cwd || ''), matter), by = (g || {}).by || {}, use = KN.use && KN.use.kind === kind ? KN.use : {};
  const first = x => { const v = (g || {})[x] || '', n = x === 'model' && v ? agFull(kind, v) : v;
    return !g ? tt('默认', 'Default') : { set: tt(`按你设的：${n}`, `As you set it: ${n}`), launch: tt(`启动命令里写的：${n}`, `In the start command: ${n}`), own: tt(`它自己的设置：${n}`, `Its own setting: ${n}`) }[by[x]] || tt('它自己的默认', 'Its own default'); };
  return `<span class="l">${tt('模型', 'Model')}</span><div class="kn-ch ag-use">${agSelects(kind, use, { model: first('model'), effort: first('effort'), of: (g || {}).model }, 'data-ag-use')}<a class="lnk" href="${agHref((g || {}).project || '')}">${tt('改默认', 'Change the default')}</a></div>`;
}
// (what a session of KIND begun at CWD, for the project MATTER, would run on: the deck says it, by the words it would start it with. Asked again
// once the folder's name rests, the preferences changed or some seconds passed; null until it has answered)
function agGiven(kind, cwd, matter) {
  const of = `${AG.gen}\n${kind}\n${cwd}\n${matter}`, had = AG.given || {};
  if (had.of !== of || Date.now() - had.at > 8000) {
    const same = had.of === of, g = AG.given = { of, at: Date.now(), j: same ? had.j : null };
    clearTimeout(AG.givenT);
    AG.givenT = setTimeout(async () => {
      const j = await fetch(`/api/agents?kind=${agE(kind)}&cwd=${agE(cwd)}${matter ? `&matter=${agE(matter)}` : ''}`, { cache: 'no-store', headers: { 'X-Lang': LANG } }).then(r => r.json()).catch(() => null);
      if (AG.given === g && j && j.ok) { g.j = j; render(); }
    }, same ? 0 : 200);
  }
  return AG.given.j;
}

// ---------- what the person does ----------
document.addEventListener('change', e => {
  const el = e.target, d = el.dataset || {};
  if (d.agSet) {
    const [kind, what] = d.agSet.split(':'), project = agScope(AG.scope), at = `${project}:${kind}`, p = { ...agPrefs(kind, project), [what]: el.value.trim() };
    el.blur();
    AG.want[at] = p;
    // (one after another: the last choice is the one kept)
    AG.saving = AG.saving.then(() => agDo('agents', { do: 'set', kind, project, model: p.model || '', effort: p.effort || '' })).then(j => { if (AG.want[at] === p) delete AG.want[at]; render(); if (j.ok && !j.msg) toast(tt('已保存，新会话开始用它', 'Saved: new sessions use it'), true); });
  } else if (d.agTarget) {
    const [kind, what] = d.agTarget.split(':');
    AG.target[kind] = { ...AG.target[kind], [what]: el.value.trim() };
    el.blur(); render();
  } else if (d.agUse) {
    const [kind, what] = d.agUse.split(':');
    KN.use = { ...(KN.use && KN.use.kind === kind ? KN.use : { kind }), [what]: el.value.trim() };
    el.blur(); render();
  } else if (d.agPick) { AG.pick.set(d.agPick, el.checked); render(); }
  else if ('agStarts' in d) {
    const on = el.checked;
    agDo('agents', { do: 'starts', on }).then(j => { if (!j.ok) el.checked = !on; else toast(on ? tt('会话可以自己开新会话了', 'Sessions may start sessions') : tt('会话不再自己开新会话', 'Sessions no longer start sessions'), true); });
  }
  else if ('agScopeto' in d && el.value) { const to = el.value; el.blur(); location.hash = agHref(to); }
});
document.addEventListener('input', e => {
  if (e.target.id !== 'agWords') return;
  const most = (AG.j || {}).words_most || 2000, n = [...e.target.value].length, b = document.querySelector('[data-ag-words]');
  AG.words = { id: AG.scope, text: e.target.value };
  $('#agWordsN').textContent = n > most * .8 ? `${n} / ${most}` : '';
  $('#agWordsN').classList.toggle('bad', n > most);
  if (b) b.disabled = n > most || e.target.value.trim() === agWords(agScope(AG.scope)).trim();
});
document.addEventListener('click', async e => {
  const q = x => e.target.closest && e.target.closest(x);
  let el;
  if ((el = q('[data-ag-update]'))) {
    const kind = el.dataset.agUpdate;
    let j = await agDo('agents', { do: 'update', kind });
    if (j.ask && confirm(`${j.msg}\n${tt('现在就更新？', 'Update now?')}`)) await agDo('agents', { do: 'update', kind, anyway: true });
  } else if (q('[data-ag-tosessions]')) { $('#agMoves').scrollIntoView({ block: 'start', behavior: 'smooth' }); }
  else if ((el = q('[data-ag-scope]'))) location.hash = agHref(el.dataset.agScope);
  else if (q('[data-ag-words]')) {
    const j = await agDo('agents', { do: 'words', project: agScope(AG.scope), text: $('#agWords').value });
    if (j.ok) { AG.words = null; delete sig.agprefs; render(); toast(tt('已保存，新会话开始时会读到', 'Saved: new sessions read it as they begin'), true); }
  } else if (q('[data-ag-rest]')) { AG.rest = !AG.rest; render(); }
  else if ((el = q('[data-ag-day]'))) AG.day = !el.closest('details').open;  // (the browser opens and closes it itself: kept for the next time it is drawn)
  else if (q('[data-ag-go]')) {
    const { on, off } = agList(), ids = [...on, ...off].filter(agTicked);
    e.target.closest('button').disabled = true;
    for (const kind of ['claude', 'codex']) {
      const mine = ids.filter(k => k.kind === kind).map(k => k.id), t = agTo(kind);
      if (mine.length) await agDo('move', { do: 'start', ids: mine, model: t.model, effort: t.effort });
    }
    AG.pick.clear(); render();
  } else if ((el = q('[data-ag-now]'))) await agDo('move', { do: 'now', id: el.dataset.agNow, asked: +el.dataset.agAsked });
  else if ((el = q('[data-ag-drop]'))) await agDo('move', { do: 'drop', id: el.dataset.agDrop, asked: +el.dataset.agAsked });
});
