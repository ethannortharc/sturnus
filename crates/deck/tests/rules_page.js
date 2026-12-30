// The rules the person's agents work by, on their page (web/rules.js on the whole page), over what the deck's own code
// answers, for tests/kept.rs, `the_page_of_the_rules_sends_what_the_deck_takes`: what is set, for everywhere, for a
// workspace and for a project, and where each part of it comes from; what is written in the agents' files, what of it
// says otherwise, and those files changed; and no words of a file reaching the page as markup.
//
// stdin: what rules_frame.js says, and "space", "project": their places, "also": the project by the id of another made
//         one with it, "raw": what is only ever text
// stdout: "ok"
'use strict';

const assert = require('node:assert/strict');
const input = JSON.parse(require('fs').readFileSync(0, 'utf8'));
const { p, page, at, all, words, press, serve, go, step, steps, toasts, now } = require('./rules_frame.js')(input);

(async () => {
  const a = assert, row = key => `[data-rl-row="${key}"]`, say = key => words(`${row(key)} .say`);
  const choose = async (key, v) => { const el = at(`[data-rl-set="${key}"]`); a.ok(el, key); a.ok(el.querySelectorAll('option').some(o => o.attrs.value === v), `${v} is none of ${key}: ${el.textContent}`); page.choose(el, v); await new Promise(f => setImmediate(f)); };
  // (a piece in the list of what is written, by its title, and what stands under it when it is open)
  const piece = title => all('#rlList .rl-ph').find(x => x.querySelector('b').textContent === title), body = title => piece(title).up.querySelector('.rl-pb');

  p.run('build()'); p.state(); await serve();

  // nothing is set: each rule says so in its line; what the files say of reviews is told, and is one press from being the rule
  a.deepEqual(all('[data-rl-row]').map(x => x.dataset.rlRow), ['review', 'subs', 'model', 'words', 'starts', 'trust', 'told']);
  a.equal(say('trust'), '缺省信任');
  a.equal(say('review'), '没设；文件里写着Codex · gpt-6.2-sol · xhigh · 不开 Fast，最多 3 轮');
  a.equal(say('subs'), '没设；有 2 处写到它'); a.equal(say('words'), '没写'); a.equal(say('told'), '没有：上面都没设');
  a.equal(all('.rl-b').length, 0);
  press('[data-rl-open="review"]');
  a.ok(words('.rl-guess').includes('~/.claude/CLAUDE.md 的「Reviews」写着：'), words('.rl-guess'));
  a.deepEqual(all('[data-rl-when]').map(x => [x.dataset.rlWhen, x.getAttribute('aria-pressed')]), [['review:', 'true'], ['review:each', 'false'], ['review:big', 'false'], ['review:never', 'false']]);
  press('[data-rl-take]'); await p.quiet(); await step();
  a.equal(say('review'), '谁来Codex · gpt-6.2-sol · xhigh · 不开 Fast最多 3 轮'); a.equal(at('.rl-guess'), null); a.deepEqual(toasts(), [['已保存', true]]);
  // (two choices right after each other, and the page at another place before the first is answered: the second is sent
  // after it, on what it left)
  a.equal(all('[data-rl-set="review.rounds"] option').length, 1 + 9);
  press('[data-rl-when="review:each"]'); await choose('review.other.kind', 'claude'); a.equal(p.waiting('review'), 1);
  p.run(`location.hash = '#/rules/w/${input.space.slice(2)}'`); p.tell('hashchange', {}); await step(); await step(); await go('#/rules');
  a.equal(at('[data-rl-when="review:each"]').getAttribute('aria-pressed'), 'true');
  await choose('review.other.model', 'opus'); await step();
  a.equal(say('review'), '每次改动，合并前谁来Codex · gpt-6.2-sol · xhigh · 不开 Fast最多 3 轮跑不成时Claude Code · Opus 最新版（5.6）');
  // what says otherwise is marked where it stands: Codex's own setting; not the section that names the same one
  a.ok(words(row('review')).includes('1 处写的不一样'), words(row('review')));
  a.deepEqual(all(`${row('review')} .rl-ph`).map(x => [x.querySelector('b').textContent, !!x.querySelector('em.off')]), [['Codex 自带的 /review 用的模型', true], ['Reviews', false]]);
  press('[data-rl-open="review"]'); press('[data-rl-open="subs"]');
  await choose('subs.claude.model', 'opus'); await step();
  a.equal(say('subs'), 'Claude Code 的用Opus 最新版（5.6）');
  press('[data-rl-open="subs"]'); press('[data-rl-open="model"]');
  page.choose(at('[data-rl-new="claude:effort"]'), 'high'); await p.quiet(); await step();
  a.equal(say('model'), 'Claude Codehigh');
  press('[data-rl-open="model"]'); press('[data-rl-open="words"]');
  // (the button is there once something was typed; what is typed is not lost when the page is drawn anew)
  a.ok(at('[data-rl-wsave]').disabled);
  page.type(at('#rlWords'), input.raw[0]); a.ok(!at('[data-rl-wsave]').disabled);
  at('#rlWords').blur(); p.run('RL.n++; render()'); a.equal(at('#rlWords').value, input.raw[0]);
  press('[data-rl-wsave]'); await p.quiet(); await step();
  a.equal(say('words'), `1 条${input.raw[0]}`); a.ok(at('[data-rl-wsave]').disabled);
  // what the agents are told, whole
  press('[data-rl-open="words"]'); press('[data-rl-open="told"]');
  a.equal(words('.rl-pre'), now().pages[''].told.claude.replace(/\s+/g, ' ')); a.ok(words('.rl-pre').includes(input.raw[0]));
  press('[data-rl-told="codex"]'); a.equal(words('.rl-pre'), now().pages[''].told.codex.replace(/\s+/g, ' '));
  press('[data-rl-open="told"]');

  // a workspace: what holds there comes from everywhere until something else is said, and each choice says so
  a.deepEqual(all('.rl-nav a').map(x => x.dataset.rlTo), ['', input.space]); a.equal(all('.rl-nav a.on').length, 0); a.ok(at('.rl-s.top.on'));
  await go(`#/rules/w/${input.space.slice(2)}`);
  a.ok(words('#rlTop').startsWith('garden~/'), words('#rlTop')); a.equal(at('[data-rl-row="starts"]') || at('[data-rl-row="trust"]'), null);
  a.equal(words(`${row('review')} .tail`), '2 处写的不一样全局');
  press('[data-rl-open="subs"]');
  a.equal(at('[data-rl-set="subs.claude.model"]').querySelector('option').textContent, '跟全局：Opus 最新版（5.6）');
  press('[data-rl-when="subs:spare"]'); await p.quiet(); await step();
  a.equal(words(`${row('subs')} .tail small`), '这里设的、全局');
  press('[data-rl-open="words"]'); page.type(at('#rlWords'), 'Half a rule'); at('#rlWords').blur();
  // (its projects stand under it; one with nothing written or set is chosen from the list)
  a.ok(at(`.rl-nav a[data-rl-to="${input.project}"]`), words('.rl-nav'));

  // (what was begun at one place is there when the person comes back to it, and stands at no other)
  await go('#/rules'); a.equal(at('#rlWords').value, input.raw[0]);
  await go(`#/rules/w/${input.space.slice(2)}`); a.equal(at('#rlWords').value, 'Half a rule');

  // a project, by the id of one made one with it: the address says which it is; a note of the workspace that names it is its too
  await go(`#/rules/p/${input.also.slice(2)}/~review`);
  a.equal(p.world.location.hash, `#/rules/p/${input.project.slice(2)}`); a.ok(at(`.open${row('review')}`));
  a.equal(at('[data-rl-when="review:"]').textContent, '跟全局：每次改动，合并前');
  a.deepEqual([at('[data-rl-set="review.by.kind"]').querySelector('option').textContent, at('[data-rl-set="review.by.model"]')], ['跟全局：Codex · gpt-6.2-sol · xhigh · 不开 Fast', null]);
  await choose('review.rounds', '1'); await step();
  a.equal(words(`${row('review')} .tail`), '2 处写的不一样这里设的、全局'); a.ok(say('review').includes('最多 1 轮'));
  // (one taken over goes on from what is said of it there; then what it runs on is changed here alone)
  await choose('review.by.kind', 'codex'); await step();
  await choose('review.by.effort', 'high'); await step();
  a.equal(at('[data-rl-set="review.by.model"]').value, 'gpt-6.2-sol'); a.ok(say('review').includes('gpt-6.2-sol · high · 不开 Fast'));
  // (a heading with a line under it is no more said twice than one with its marks before it)
  press(piece('Tests')); await serve(); a.equal(body('Tests').querySelector('.rl-md').textContent.trim(), 'Run make check.');
  // (two of one name that say the same: what is typed over the second stays with it when the first is taken out, and when
  // that comes back)
  const later = () => all('#rlList .rl-ph').filter(x => x.querySelector('b').textContent === 'Later').map(x => x.up), typed = () => later().map(x => (x.querySelector('[data-rl-text]') || {}).value);
  const change = async (n, text) => { press(later()[n].querySelector('[data-rl-edit]')); page.type(at('[data-rl-text]'), text); at('[data-rl-text]').blur(); };
  press(later()[1].querySelector('.rl-ph')); await serve(); await change(1, steps[1].sent.text);
  press(later()[0].querySelector('.rl-ph')); await serve(); press(later()[0].querySelector('[data-rl-drop]')); await p.quiet(); await step();
  a.deepEqual(typed(), [steps[0].sent.text]);
  press(at('[data-rl-save]')); await p.quiet(); await serve(); await step(); a.deepEqual(typed(), [undefined]); a.ok(later()[0].textContent.includes('By May.'));
  press('[data-rl-undo]'); await p.quiet(); await step(); await change(0, 'Mine'); press('[data-rl-undo]'); await p.quiet(); await step();
  a.deepEqual(typed(), [undefined, 'Mine']);
  // (left and come back to, it is seen where it was: one over what is written for everywhere, among what holds here too)
  const here = p.world.location.hash; await go('#/rules'); a.equal(at('[data-rl-text]'), null); await go(here); a.deepEqual(typed(), [undefined, 'Mine']);
  press(at('[data-rl-cancel]')); a.equal(piece('Reviews'), undefined); press('[data-rl-open="up|"]'); press(piece('Reviews')); await serve(); press(body('Reviews').querySelector('[data-rl-edit]'));
  page.type(at('[data-rl-text]'), 'Wider'); at('[data-rl-text]').blur(); await go(`#/rules/w/${input.space.slice(2)}`); a.equal(at('[data-rl-text]'), null); await go(here); a.equal(body('Reviews').querySelector('[data-rl-text]').value, 'Wider');
  press(at('[data-rl-cancel]')); press('[data-rl-open="up|"]'); a.deepEqual(typed(), [undefined, undefined]); a.equal(at('.rl-undo'), null); toasts();
  // what says otherwise is given to a session of the project, in the words of the form: nothing is sent yet
  press('[data-rl-align="review"]');
  a.equal(p.world.location.hash, `#/new/${input.project.slice(2)}`);
  const seed = p.run('KV.seed'); a.ok(seed.includes('reviews.md「Reviews by another maker」，现在写的是 gpt-6.3-astra') && seed.includes('最多 1 轮') && seed.includes('config.toml'), seed);
  a.equal(p.waiting('new'), 0); p.run("KV.seed = ''");
  // (from a workspace, to one there)
  await go(`#/rules/w/${input.space.slice(2)}`); if (!at('[data-rl-align="review"]')) press('[data-rl-open="review"]'); press('[data-rl-align="review"]');
  a.equal(p.world.location.hash, `#/new/${input.space.slice(2)}`); p.run("KV.seed = ''");

  // what is written, everywhere: found by what it is about, by words, and by whether it says otherwise
  await go('#/rules');
  const titles = () => all('#rlList .rl-ph b').map(x => x.textContent);
  a.deepEqual(titles(), ['Sub-agents', 'Reviews', input.raw[0], 'reader', 'Codex 自带的 /review 用的模型', 'Codex 的模型']);
  press('[data-rl-about="off"]'); a.deepEqual(titles(), ['Sub-agents', 'reader', 'Codex 自带的 /review 用的模型']); a.equal(words('#rlList em.off'), '子 agent 写的不一样');
  press('[data-rl-about="off"]'); page.type(at('#rlQ'), 'PLAIN words'); a.deepEqual(titles(), [input.raw[0]]); page.type(at('#rlQ'), ''); a.equal(titles().length, 6);
  // one pulled open is read whole, its heading not twice; the same in a rule's own row stays shut
  press(piece('Reviews')); await serve();
  a.ok(body('Reviews').textContent.includes('All of them by Codex') && !body('Reviews').querySelector('.rl-md').textContent.includes('Reviews'));
  a.ok(body('Reviews').textContent.includes('Claude Code 每条会话开始时读'), body('Reviews').textContent);
  // changed: the box holds all of it. Escape shuts it where nothing was typed; else what was typed stays, in the middle of
  // a word by an input method and after. A trial deck changes nothing, and it stays then too
  const edit = async () => { press(body('Reviews').querySelector('[data-rl-edit]')); a.equal(page.active, at('[data-rl-text]')); return at('[data-rl-text]').value; };
  const text = await edit(); a.ok(text.startsWith('## Reviews\n\nAll of them'));
  const escape = more => p.tell('keydown', { key: 'Escape', target: at('[data-rl-text]'), preventDefault() {}, stopPropagation() {}, ...more });
  escape(); a.equal(at('[data-rl-text]'), null);
  await edit(); page.type(at('[data-rl-text]'), steps[0].sent.text); toasts();
  escape({ isComposing: true }); escape({ keyCode: 229 }); a.equal(page.active, at('[data-rl-text]'));
  escape(); a.equal(page.active, page.body); a.equal(at('[data-rl-text]').value, steps[0].sent.text);
  const save = async title => { press(body(title).querySelector('[data-rl-save]')); await p.quiet(); }, box = title => body(title).querySelector('[data-rl-text]');
  // (on its way it takes no more words, and is given up by nothing)
  await save('Reviews'); a.ok(body('Reviews').querySelector('[data-rl-cancel]').disabled); page.type(box('Reviews'), 'lost'); escape();
  a.ok(box('Reviews').readOnly); await step();
  a.deepEqual(toasts(), [['（试用）这里不会真的改文件', false]]); a.equal(box('Reviews').value, steps[0].sent.text); a.ok(!box('Reviews').readOnly && !body('Reviews').querySelector('[data-rl-cancel]').disabled);
  // (another piece of the same file changed at the same time: each has its own box, and the second is written over what
  // the first one left, though that made the file another)
  press(piece('Sub-agents')); await serve(); press(body('Sub-agents').querySelector('[data-rl-edit]')); a.equal(page.active, box('Sub-agents'));
  page.type(box('Sub-agents'), steps[1].sent.text);
  await save('Reviews'); await step();
  a.equal(box('Reviews'), null); a.ok(words('.rl-undo').includes('改了「Reviews」'), words('.rl-undo'));
  a.ok(body('Reviews').textContent.includes('By nobody.'), body('Reviews').textContent);
  a.equal(box('Sub-agents').value, steps[0].sent.text); await save('Sub-agents'); await serve(); await step();
  // (it has another title now, and is open under that)
  a.equal(at('[data-rl-text]'), null); a.equal(piece('Sub-agents'), undefined); a.ok(body('Helpers').textContent.includes('None at all.'));
  // … and both taken back, the last first; pressed twice, one is. (It is open under the name it had)
  press('[data-rl-undo]'); a.ok(!page.press(at('[data-rl-undo]'))); await p.quiet(); await step();
  a.ok(body('Sub-agents').textContent.includes('worker-sonnet') && body('Reviews').textContent.includes('By nobody.'));
  press('[data-rl-undo]'); await p.quiet(); await step();
  a.ok(body('Reviews').textContent.includes('All of them by Codex')); a.equal(at('.rl-undo'), null);
  press(piece('Reviews')); press(piece('Sub-agents'));
  // the definition of a sub-agent: what it runs on is chosen in its place, and it says otherwise no more. (Its model and
  // its effort right after each other: both are kept)
  press(piece('reader')); await serve();
  a.equal(at('[data-rl-def$=":model"]').value, 'claude-sonnet-5-5'); page.choose(at('[data-rl-def$=":model"]'), 'opus');
  page.choose(at('[data-rl-def$=":effort"]'), 'high'); await p.quiet(); await step(); await step();
  a.equal(piece('reader').querySelector('em.off'), null); a.deepEqual(['model', 'effort'].map(x => at(`[data-rl-def$=":${x}"]`).value), ['opus', 'high']);
  // a section taken out; a setting is only shown
  press(piece(input.raw[0])); await serve(); a.ok(body(input.raw[0]).textContent.includes(input.raw[1]));
  press(body(input.raw[0]).querySelector('[data-rl-drop]')); await p.quiet(); await step(); a.ok(!titles().includes(input.raw[0]));
  press(piece('Codex 的模型')); await serve(); a.equal(body('Codex 的模型').querySelector('button'), null); a.ok(body('Codex 的模型').textContent.includes('在它自己的设置文件里改'));

  // a place that is there no more says so, with the way to everywhere's
  await go('#/rules/p/m-gone'); a.ok(words('#rlRows').includes('没有这个工作区或项目了')); a.ok(at('#rlRows a[href="#/rules"]')); a.ok(at('#rlBox').hidden);

  // in English no word of the page's own is left in Chinese
  p.run("LANG = 'en'; for (const k of Object.keys(sig)) delete sig[k]"); await go('#/agents'); await go('#/rules');
  for (const key of ['review', 'subs', 'model', 'words', 'starts', 'trust', 'told']) if (!at(`.open${row(key)}`)) press(`[data-rl-open="${key}"]`);
  a.ok(all('.rl-b').length === 7); const han = page.body.textContent.match(/.{0,30}[\u4e00-\u9fff].{0,30}/); a.equal(han, null, han && han[0]);
  a.deepEqual(steps.map(s => s.sent), []);
  console.log(JSON.stringify('ok'));
})().catch(e => { console.error(e && e.stack || e); process.exit(1); });
