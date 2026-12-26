// What is typed over a section on the page of the rules while its file changes (web/rules.js, `rlFollow`), over what the
// deck's own code answers, for tests/kept.rs, `what_is_typed_over_a_section_goes_with_it`: what is sent is the change of
// the very section it was begun on, and nothing is sent where nobody can tell which that is.
//
// stdin: as rules_frame.js says
// stdout: "ok"
'use strict';

const a = require('node:assert/strict');
const { p, page, at, all, press, serve, step, outside, behind, steps } = require('./rules_frame.js')(JSON.parse(require('fs').readFileSync(0, 'utf8')));

(async () => {
  p.run('build()'); p.state(); await serve();
  // (the rows of the sections called TITLE, in their order; what is typed over each)
  const rows = title => all('#rlList .rl-ph').filter(x => x.querySelector('b').textContent === title).map(x => x.up);
  const typed = title => rows(title).map(x => (x.querySelector('[data-rl-text]') || {}).value);
  const open = async (title, n) => { const x = rows(title)[n]; if (!x.querySelector('.rl-pb')) { press(x.querySelector('.rl-ph')); await serve(); } };
  const change = async (title, n, body = 'Mine.', to = title) => {
    await open(title, n); press(rows(title)[n].querySelector('[data-rl-edit]'));
    const box = rows(title)[n].querySelector('[data-rl-text]'), text = `## ${to}\n\n${body}\n`;
    a.equal(page.active, box); page.type(box, text); box.blur();
    return text;
  };
  const shut = () => { for (let x; (x = all('#rlList .rl-ph').find(x => x.up.querySelector('.rl-pb')));) press(x); };
  // (nor is one begun over a section while a change is on its way)
  const drop = async (title, n) => { await open(title, n); press(rows(title)[n].querySelector('[data-rl-drop]')); await p.quiet(); a.ok(all('[data-rl-edit]').every(x => x.disabled)); await step(); };
  // (while a change is on its way the page does not ask how the files are: the answer could be of before it or after it)
  const save = async () => {
    const n = all('[data-rl-text]').length; press(all('[data-rl-save]').find(x => !x.disabled)); await p.quiet();
    p.run('RL.at = 0; render()'); await p.quiet(); a.ok(!p.waiting('/api/rules')); await step(); a.equal(all('[data-rl-text]').length, n - 1);
  };
  const undo = async () => { press('[data-rl-undo]'); await p.quiet(); await step(); };
  const no = undefined, lone = () => at('.rl-p.lone'), kept = () => all('[data-rl-save]').map(x => !x.disabled);  // (`kept`: which of them can be saved)

  // three that say the same: the second is being changed, and the first is taken out
  let mine = await change('Same', 1); a.deepEqual(typed('Same'), [no, mine, no]);
  await drop('Same', 0); a.deepEqual(typed('Same'), [mine, no]);
  await save(); a.ok(rows('Same')[0].textContent.includes('Mine.')); await undo(); await undo();
  // the first is taken out, the one that is the first by then is being changed, and the other comes back
  await drop('Same', 0); await change('Same', 0); await undo(); a.deepEqual(typed('Same'), [no, mine, no]);
  await save(); await undo();
  // the first is taken out and comes back, the second is being changed, and the last is taken out: the file is then as it
  // was without the first, and the second is the second
  await drop('Same', 0); await undo(); await change('Same', 1); await drop('Same', 2); a.deepEqual(typed('Same'), [no, mine]);
  await save(); await undo();
  // the last is being changed, and a block of code is begun in the first that nobody ends: all after it is in that. The
  // one piece there is now is not the last one; that is there again when it is taken back
  await outside(); const end = await change('Tail', 0); await change('Same', 0, '```'); await save();
  a.deepEqual([rows('Tail'), typed('Same'), kept()], [[], [no], []]); a.equal(lone().querySelector('[data-rl-text]').value, end);
  await undo(); a.equal(lone(), null); a.deepEqual([typed('Tail'), kept()], [[end], [true]]); await save();
  // two of one name, the second is being changed: the first is made to say what that says, then goes by another name.
  // Nothing was done to the second: it can be saved, and stands open all along
  await outside(); await change('Same', 1); await change('Same', 0, 'TODO.'); await save();
  a.deepEqual([typed('Same'), kept()], [[no, mine], [true]]);
  await change('Same', 0, 'One.', 'Other'); await save(); a.deepEqual([typed('Same'), kept()], [[mine], [true]]);
  a.ok(rows('Other')[0].querySelector('.rl-pb')); await save();
  // three that begin alike: somebody else takes the first one out. (What stood open stays open, and nothing else)
  await outside(); await change('Same', 1); await open('Same', 2); await outside(); a.deepEqual(typed('Same'), [mine, no]);
  a.deepEqual(rows('Same').map(x => !!x.querySelector('.rl-pb')), [true, true]); await save();
  // the same with three that say the same: which one it was cannot be told. It is kept, with why it cannot be saved, until
  // the file is as it was
  await outside(); await change('Same', 1); await outside(); a.deepEqual(typed('Same').filter(Boolean), [mine]);
  a.ok(at('[data-rl-save]').disabled && at('.rl-pa .warn').textContent.includes('存不了')); a.ok(!page.press(at('[data-rl-save]')));
  p.run('render()'); a.ok(at('[data-rl-save]').disabled);
  await outside(); a.deepEqual(typed('Same'), [no, mine, no]); a.equal(at('.rl-pa .warn'), null); await save(); await undo();
  // the second of the three is being changed, and there are two, then one: which one is left cannot be told
  shut(); await change('Same', 1); await outside(); a.deepEqual([typed('Same'), kept()], [[no, mine], [false]]);
  await outside(); a.deepEqual([typed('Same'), kept()], [[no], []]); a.equal(lone().querySelector('[data-rl-text]').value, mine);
  await outside(); a.equal(lone(), null); a.deepEqual([typed('Same'), kept()], [[no, mine, no], [true]]); await save(); await undo();
  // two of the three are: each stands where it stood while there is such a place, then by itself. Once the file is as it
  // was both are where they were, and one saved leaves the other what it is
  await change('Same', 1); const other = await change('Same', 0, 'Other.');
  await outside(); a.deepEqual([typed('Same'), kept()], [[other, mine], [false, false]]);
  await outside(); a.deepEqual([typed('Same'), kept()], [[other], [false]]); a.equal(lone().querySelector('[data-rl-text]').value, mine);
  await outside(); a.equal(lone(), null); a.deepEqual([typed('Same'), kept()], [[other, mine, no], [true, true]]);
  await save(); a.deepEqual([typed('Same'), kept()], [[no, mine, no], [true]]); await save();
  // the very one that is being changed is taken out: what is typed stands by itself and can be typed on. One of that name
  // with other words comes: it is not that one. It is with its own again once that is back
  await outside(); mine = await change('Tail', 0); await outside(); a.deepEqual(rows('Tail'), []);
  a.ok(lone().textContent.includes('「Tail」不在文件里了')); a.equal(at('[data-rl-save]'), null);
  a.equal(lone().querySelector('[data-rl-text]').value, mine); mine += 'More.\n'; page.type(lone().querySelector('[data-rl-text]'), mine); at('[data-rl-text]').blur();
  await outside(); a.deepEqual(typed('Tail'), [no]); a.equal(lone().querySelector('[data-rl-text]').value, mine);
  await outside(); a.equal(lone(), null); a.deepEqual([typed('Tail'), kept()], [[mine], [true]]); press('[data-rl-cancel]'); a.equal(at('[data-rl-text]'), null);
  // it is changed by somebody else, and says again what it said beside another change: it alone says that
  await outside(); mine = await change('Same', 0); await outside(); a.deepEqual([typed('Same'), kept()], [[mine], [false]]);
  await outside(); a.deepEqual([typed('Same'), kept()], [[mine], [true]]); await save();
  // but not where that was written over another section from here
  await outside(); await change('Same', 0); await outside(); await change('Tail', 0, 'One.', 'Same'); await save();
  a.deepEqual([typed('Same'), kept()], [[mine, no], [false]]); await outside(); a.deepEqual([typed('Same'), kept()], [[mine], [true]]); press('[data-rl-cancel]');
  // a link that leads to another file, one that says the same: that one was not being changed
  await outside(); mine = await change('Tail', 0); await outside(); a.deepEqual([typed('Tail'), kept()], [[mine], [false]]);
  p.run('RL.at = 0; render()'); await serve(); a.deepEqual([typed('Tail'), kept()], [[mine], [false]]);
  await outside(); await save();
  // it leads to the other one, which the list does not say yet, and the section is opened: the list is read again, and
  // what is changed is the one that is shown
  shut(); await outside(); behind(); const tail = () => rows('Tail')[0].textContent; await open('Tail', 0);
  a.ok(tail().includes('rules/b.md') && !tail().includes('rules/a.md')); await change('Tail', 0); await save();
  a.deepEqual(steps.map(s => s.sent), []);
  console.log(JSON.stringify('ok'));
})().catch(e => { console.error(e && e.stack || e); process.exit(1); });
