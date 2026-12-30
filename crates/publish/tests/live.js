// A person at publish's page while the deck is slow, answers get lost, sessions write the same version and another
// window of the person's changes it: publish.js whole (page_world.js), on a small page of its own (small_page.js), with
// the deck of the test behind it (live.rs): every act and every reading is done by the deck's own code, but when each
// reaches the deck and when its answer reaches the page is in this file's hands.
//
// stdin: a line {"web", "publish_js", "runs": how many random turns of each kind, "seed"}; then a line for each thing asked
// stdout: a line for each thing asked of the deck ({"act"}, {"get"}, {"session"}, {"row"}, … : live.rs),
//         and at the end {"done": what was gone through}
'use strict';

const fs = require('fs');
const { input, deck, tell } = require('../../deck/tests/by_lines.js');
const inWorld = require('./page_world.js');
const { Page } = require('./small_page.js');

const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
let story = [];  // (what was done so far: said when something is wrong)
const must = (is, what, ...more) => { if (!is) throw new Error(`${what} ${more.map(x => JSON.stringify(x)).join(' ')}\n  after: ${story.join('\n         ')}`); };

// ---- a page opened at an address
class Sat {
  constructor(hash) {
    const page = this.page = new Page(), me = this;
    this.wire = []; this.later = []; this.said = []; this.copied = []; this.drawn = []; this.stood = []; this.sent = [];
    page.drew = el => { if (el.id === 'pbBody') this.drawn.push(el.innerHTML); };
    const g = this.g = inWorld(input, 'Object.assign(__x, { PB, pbTyping, pbPlat, pbPName });', given => ({
      document: { addEventListener: (t, f) => page.listen(t, f), hidden: true, body: page.body, get activeElement() { return page.active; }, getElementById: id => page.body.querySelector('#' + id) },
      location: { hash }, navigator: { clipboard: { writeText: async t => { me.copied.push(t); } } },
      $: sel => page.body.querySelector(sel), setTimeout: f => { me.later.push(f); },
      toast: (m, ok) => me.said.push([m, ok]),
      api: (name, body) => new Promise((ok, no) => { const act = JSON.parse(JSON.stringify(body)); me.sent.push(act); me.wire.push({ act, ok, no, seen: me.stood.length }); }),
      dkGet: get => new Promise((ok, no) => me.wire.push({ get, ok, no })),
      build: () => given.window.build(), render: () => given.window.render(), parseRoute: () => given.window.parseRoute(), dkLoad() {}, __x: {},
    }));
    this.PB = g.__x.PB;
  }
  // (what is under way in the page itself runs to its end: its promises, then what it put off)
  async settle() { for (;;) { await new Promise(r => setImmediate(r)); const due = this.later.splice(0); if (!due.length) return void this.look(); for (const f of due) f(); } }
  // (what a person can read there then: the words, and what stands in the fields. What was drawn and did not stay, or was put
  // back as it was, nobody saw)
  look() {
    const el = this.at('#pbBody'); if (!el) return;
    const now = [el.textContent, ...el.querySelectorAll('input, textarea').map(x => x.value)].join('\n');
    if (now !== this.stood[this.stood.length - 1]) this.stood.push(now);
  }
  arrive(w) { if (!('came' in w)) w.came = deck(w.act ? { act: w.act } : { get: w.get }); return w.came; }
  async land(w) { this.arrive(w); this.wire.splice(this.wire.indexOf(w), 1); w.ok(w.came); await this.settle(); }
  async lose(w) { this.wire.splice(this.wire.indexOf(w), 1); w.no(new Error('lost')); await this.settle(); }
  async through() { await this.settle(); while (this.wire.length) await this.land(this.wire[0]); }
  acts() { return this.wire.filter(w => w.act); }
  async act(what) { const w = this.acts()[0]; must(w && (!what || w.act.do === what), 'not on its way:', what, this.acts().map(w => w.act)); await this.land(w); return w; }
  at(sel) { return this.page.body.querySelector(sel); }
  need(sel) { const el = this.at(sel); must(el, 'not on the page:', sel, this.drawn[this.drawn.length - 1]); return el; }
  field(f) { return this.need(`[data-pb-ver] [data-pb-f=${f}]`); }
  // (what the page shows of it: in its field while it is changed, else in the version as it will look)
  says(f) {
    const x = this.at(`[data-pb-ver] [data-pb-f=${f}]`);
    if (x) return x.value;
    const link = f === 'link' && this.page.body.querySelectorAll('[data-pb-ver] .pb-about dt').find(k => k.textContent === '这篇稿的链接');
    const el = f === 'link' ? link && link.nextElementSibling.querySelector('a') : this.at(`[data-pb-ver] .pb-look ${{ title: 'h3', text: '.tx' }[f]}`);
    return el ? el.textContent : '';
  }
  async type(sel, text) { this.page.type(typeof sel === 'string' ? this.need(sel) : sel, text); await this.settle(); }
  async press(sel) { const el = typeof sel === 'string' ? this.need(sel) : sel; must(this.page.press(el), 'cannot be pressed:', sel); await this.settle(); }
  async leave() { this.page.active.blur && this.page.active !== this.page.body && this.page.active.blur(); await this.settle(); }
  async go(hash) { await this.leave(); this.g.location.hash = hash; this.g.route = this.g.window.parseRoute(); this.g.build(); this.g.render(); await this.settle(); }
  async tick() { this.g.render(); await this.settle(); }
  // (the page's own reading, every few seconds)
  async reads() { this.PB.at = 0; this.g.document.hidden = false; await this.tick(); this.g.document.hidden = true; }
  // (the files with a tick, by name, in the order the page says they go out in; or where the version is shown as it will
  // look, those that are shown, which are those it gives to be downloaded once it is final)
  files() {
    const all = sel => this.page.body.querySelectorAll('[data-pb-ver] ' + sel);
    if (this.at('[data-pb-ver] .pb-look')) {
      const shown = all('[data-pb-shot]').map(x => x.dataset.pbName), to = all('a.dl').map(a => a.textContent.replace(/^\d+\. /, ''));
      must(this.at('[data-pb-way]') ? !to.length : same(to, shown), 'others are to be downloaded than are shown:', to, shown);
      return shown;
    }
    return this.ticked();
  }
  ticked() { return this.page.body.querySelectorAll('[data-pb-ver] .pb-file').filter(l => l.querySelector('input').checked).map(l => [+(l.querySelector('.i') || { textContent: 1 }).textContent, l.querySelector('span').textContent]).sort((a, b) => a[0] - b[0]).map(x => x[1]); }
  html() { return this.need('#pbBody').innerHTML; }
}
const row = id => deck({ row: id });
const done = ask => { const r = deck({ act: ask }); must(r.ok, 'the deck refused', ask, r); return r; };
// (a piece of the person's with a version for PLATFORM, and a page with that version open)
async function open(platform, fields, files) {
  const piece = done({ do: 'piece_add', matter: input.matter, title: 'A piece', say: 'Say', files: files || [] }).id;
  const vid = done({ do: 'version_add', id: piece, platform }).id;
  if (fields) done({ do: 'version_set', id: vid, ...fields });
  const p = new Sat('#/publish');
  await p.through();
  await p.press(`[data-pb-cell="${vid}"]`);
  await p.press('[data-pb-way=edit]');  // (one with words in it is shown as it will look first)
  return Object.assign(p, { piece, vid });
}
const gone = p => done({ do: 'piece_drop', id: p.piece });
// (done in another window of the person's, which shows the version as it is there now)
const shownThere = v => ({ at: v.at, seen: deck({ seen: v.id }) });
const elsewhere = (what, vid, more) => done({ do: what, id: vid, ...shownThere(row(vid)), ...more });
const fields = act => Object.keys(act).filter(k => !['do', 'id', 'at'].includes(k));

// ---------- one after the other, each as it was found ----------
const CASES = {
  async 'kept, and the reading after it lost: what is typed next is all that is sent'(){
    const p = await open('hn', { title: 'Old', text: 'Words' });
    await p.type(p.field('title'), 'New'); await p.press('[data-pb-save]'); await p.act('version_set');
    for (const w of [...p.wire]) await p.lose(w);
    must(p.field('title').value === 'New', 'not drawn as it was kept', p.html());
    await p.type(p.field('text'), 'More'); await p.press('[data-pb-save]');
    must(same(fields(p.acts()[0].act), ['text']), 'sent besides', p.acts()[0].act);
    await p.through();
    must(same([row(p.vid).title, row(p.vid).text], ['New', 'More']), 'kept', row(p.vid));
  },
  async 'typed on as it was being kept, and right after'() {
    const p = await open('hn', { title: 'Old' });
    await p.type(p.field('title'), 'One'); await p.press('[data-pb-save]');
    await p.type(p.field('title'), 'Two'); await p.act('version_set');
    must(p.field('title').value === 'Two' && row(p.vid).title === 'One', 'lost', p.html());
    await p.press('[data-pb-save]'); must((await p.act('version_set')).came.ok, 'its own saving taken for another’s');
    await p.type(p.field('title'), 'Three'); await p.press('[data-pb-save]');
    must((await p.act('version_set')).came.ok && !p.at('.pb-clash'), 'its own saving taken for another’s');
    await p.through(); must(row(p.vid).title === 'Three' && same(p.PB.edit, {}), 'kept', row(p.vid), p.PB.edit);
  },
  async 'another field changed by another: both are kept, nothing to choose'() {
    const p = await open('hn', { title: 'Old', text: 'Words' });
    await p.type(p.field('title'), 'Mine');
    done({ do: 'version_set', id: p.vid, text: 'Theirs' });
    await p.press('[data-pb-save]'); must(!(await p.act('version_set')).came.ok, 'went over what was not seen');
    await p.through(); must(!p.at('.pb-clash') && p.field('text').value === 'Theirs' && p.field('title').value === 'Mine', 'drawn', p.html());
    await p.press('[data-pb-save]'); await p.through();
    must(same([row(p.vid).title, row(p.vid).text], ['Mine', 'Theirs']), 'kept', row(p.vid));
  },
  async 'one field changed by both: the person chooses, and only of that one'() {
    for (const mine of [true, false]) {
      const p = await open('hn', null);
      deck({ session: ['bot', 'version', { piece: p.piece, to: 'hn', title: 'Bot one', text: 'Bot text' }] });
      p.g.render(); p.PB.at = 0; await p.go('#/publish'); await p.through();
      await p.type(p.field('title'), 'Mine'); await p.type(p.field('text'), 'My text');
      const r = deck({ session: ['bot', 'version', { piece: p.piece, to: 'hn', title: 'Bot two', text: 'Bot text' }] });
      must(r[0] === 0, 'the session could not write', r);
      await p.press('[data-pb-save]'); await p.through();
      const box = p.need('.pb-clash');
      must(box.textContent.includes('Bot two') && !box.textContent.includes('Bot text') && box.textContent.includes('会话 bot 写的') && p.field('title').value === 'Mine', 'drawn', p.html());
      must(!p.sent.some(a => a.do === 'version_set' && !fields(a).length), 'sent', p.sent);
      await p.press(mine ? '[data-pb-mine]' : '[data-pb-theirs]');
      must(!p.at('.pb-clash') && p.field('title').value === (mine ? 'Mine' : 'Bot two') && p.field('text').value === 'My text', 'chosen', p.html());
      await p.press('[data-pb-save]'); await p.through();
      must(same([row(p.vid).title, row(p.vid).text], [mine ? 'Mine' : 'Bot two', 'My text']), 'kept', row(p.vid));
      gone(p);
    }
  },
  async 'pictures picked by both: the names of both are shown'() {
    const [a, b] = [deck({ file: ['f-00000071', 'one.png'] }), deck({ file: ['f-00000072', 'two.png'] })];
    const p = await open('xiaohongshu', { title: 'T', files: [a] }, [a, b]);
    const box = id => p.need(`[data-pb-file="${id}"]`);
    p.page.tick(box(b)); await p.settle();
    done({ do: 'version_set', id: p.vid, files: [] });
    await p.press('[data-pb-save]'); await p.through();
    const said = p.need('.pb-clash').textContent;
    must(said.includes('（没有选）') && said.includes('你选的：one.png、two.png'), 'said', said);
    await p.press('[data-pb-mine]'); await p.press('[data-pb-save]'); await p.through();
    must(same(row(p.vid).files, [a, b]), 'kept', row(p.vid));
  },
  async 'dropped elsewhere meanwhile: what was typed is shown until it is let go of'() {
    const p = await open('hn', { title: 'Old' });
    await p.type(p.field('title'), 'Not <kept> yet');
    elsewhere('version_drop', p.vid);
    await p.press('[data-pb-save]'); await p.through();
    const box = p.need('.pb-clash');
    must(box.textContent.includes('Not <kept> yet') && box.textContent.includes('「Hacker News」那一版不在了'), 'shown', box.textContent);
    await p.press('.pb-clash [data-pb-copy]'); must(same(p.copied, ['Not <kept> yet']), 'copied', p.copied);
    await p.press('[data-pb-forget]'); must(!p.at('.pb-clash') && same(p.PB.edit, {}), 'still there', p.html());
  },
  async 'dropped by the person’s own press: nothing is kept of it'() {
    const p = await open('hn', { title: 'Old' });
    await p.type(p.field('title'), 'Typed'); await p.press('[data-pb-drop]'); await p.through();
    must(!p.at('.pb-clash') && same(p.PB.edit, {}) && row(p.vid) === null, 'left', p.html());
  },
  async 'made final: with what was typed, once, and its fields wait meanwhile'() {
    const p = await open('hn', { title: 'Old', text: 'Words' });
    await p.type(p.field('title'), 'Final words');
    const button = p.need('[data-pb-ready]');
    await p.press(button); p.page.press(button); await p.settle();
    must(p.field('title').readOnly && p.need('[data-pb-ready]').disabled && p.need('[data-pb-save]').disabled, 'open meanwhile', p.html());
    await p.tick(); await p.through();
    must(same(p.sent.map(a => a.do), ['version_set', 'version_ready']) && !p.said.length, 'sent', p.sent, p.said);
    must(row(p.vid).state === 'ready' && row(p.vid).title === 'Final words' && p.at('[data-pb-fill]'), 'final', row(p.vid));
    must(p.page.active.dataset.pbV === p.vid, 'the keyboard is lost', p.page.active.tagName);
  },
  async 'a press that leaves the keyboard in the field: it takes no more words, and those typed before go with the press'() {
    for (const [press, state] of [['[data-pb-ready]', 'ready'], ['[data-pb-drop]', undefined]]) {
      const p = await open('hn', { title: 'Old', text: 'Words' });
      await p.type(p.field('title'), 'Typed'); p.page.fire('click', p.need(press)); await p.settle();
      must(p.field('title').readOnly && p.field('text').readOnly && p.page.active === p.page.body, 'it still takes words', p.html());
      await p.through();
      const v = row(p.vid);
      must((v ? v.state : undefined) === state && (!v || v.title === 'Typed') && same(p.PB.edit, {}), 'came to', v, p.html());
    }
  },
  async 'made final elsewhere while it was typed into: the words are shown beside it, and are in their field again with the draft'() {
    const p = await open('hn', { title: 'Old', text: 'Words' });
    await p.type(p.field('text'), 'Late words'); elsewhere('version_ready', p.vid);
    await p.press('[data-pb-save]'); await p.through();
    must(row(p.vid).state === 'ready' && p.says('text') === 'Words' && p.need('.pb-clash').textContent.includes('Late words'), 'lost', p.html());
    await p.press('[data-pb-back]'); await p.through();
    must(!p.at('.pb-clash') && p.field('text').value === 'Late words', 'not in its field again', p.html());
  },
  async 'nothing typed, nothing sent: the model’s draft stays the model’s'() {
    const p = await open('hn', null);
    deck({ session: ['bot', 'version', { piece: p.piece, to: 'hn', title: 'Bot one' }] }); await p.reads(); await p.through();
    const was = row(p.vid); must(was.by === 'bot', 'written by', was);
    await p.press('[data-pb-save]'); await p.through();
    must(!p.sent.length && same(row(p.vid), was) && p.said.length === 1, 'sent', p.sent, row(p.vid));
    // (typed, and put back as it was)
    await p.type(p.field('title'), 'Other'); await p.type(p.field('title'), 'Bot one'); await p.press('[data-pb-save]'); await p.through();
    must(same(row(p.vid), was) && same(p.PB.edit, {}), 'the person’s now', row(p.vid));
  },
  async 'kept as the deck writes it, the answer lost: nobody chooses between their own words'() {
    for (const [platform, f, typed, kept] of [['reddit', 'where', ' r/rust ', 'rust'], ['x', 'tags', '#猫，狗', '猫, 狗'], ['hn', 'title', ' Two  words ', 'Two words']]) {
      const p = await open(platform, { title: 'T', text: 'Words' });
      await p.type(p.field(f), typed); await p.press('[data-pb-save]');
      p.arrive(p.acts()[0]); await p.lose(p.acts()[0]); await p.through();
      must(!p.at('.pb-clash') && same(p.PB.edit, {}) && p.field(f).value === kept, 'to choose', f, p.html());
      // (typed the same in two windows, and kept by the other)
      await p.type(p.field(f), typed.replace(/rust|猫|Two/, '$&x')); done({ do: 'version_set', id: p.vid, [f]: typed.replace(/rust|猫|Two/, '$&x') });
      await p.press('[data-pb-save]'); await p.through();
      must(!p.at('.pb-clash') && same(p.PB.edit, {}) && p.field(f).value === kept.replace(/rust|猫|Two/, '$&x'), 'to choose', f, p.html());
    }
  },
  async 'a file taken off the piece is the version’s until it is taken off there: shown, said, and in the order it goes out in'() {
    const [a, b] = [deck({ file: ['f-00000081', 'one.png'] }), deck({ file: ['f-00000082', 'two.png'] })];
    const p = await open('xiaohongshu', { title: 'T', text: 'Words', files: [a, b] }, [a, b]);
    const box = id => p.need(`[data-pb-file="${id}"]`), tick = async id => { must(!box(id).disabled, 'cannot be ticked', p.html()); p.page.tick(box(id)); await p.settle(); };
    const save = async () => { await p.press('[data-pb-save]'); await p.through(); return row(p.vid).files; };
    must(same(p.files(), ['one.png', 'two.png']), 'shown', p.html());
    done({ do: 'piece_set', id: p.piece, files: [b] }); await p.reads(); await p.through();
    must(same(p.files(), ['one.png', 'two.png']) && box(a).closest('label').textContent.includes('这篇稿里已经拿掉了') && !box(b).closest('label').textContent.includes('拿掉'), 'shown', p.html());
    // (unticked and ticked again it goes last, and that is what is kept)
    await tick(a); must(same(p.files(), ['two.png']) && !box(a).disabled, 'shown', p.html());
    await tick(a); must(same(p.files(), ['two.png', 'one.png']) && p.page.active === box(a), 'shown', p.html(), p.page.active.dataset);
    must(same(await save(), [b, a]) && same(p.files(), ['two.png', 'one.png']), 'kept', row(p.vid));
    await tick(a); must(same(await save(), [b]) && !p.at(`[data-pb-file="${a}"]`), 'kept', row(p.vid), p.html());
    // (gone from 「页面和文件」: said, and to be taken off, never to be put on again)
    await p.press('[data-pb-ready]'); await p.through(); deck({ unfile: b });
    // (refused, for it is not what was shown; shown anew, and pressed again: refused, for it is not there)
    await p.press('[data-pb-fill]'); await p.through();
    must(row(p.vid).state === 'ready' && p.said.length === 1 && p.said[0][0].includes('changed since you looked') && p.need('.pb-look .pics').textContent === '不在了', 'handed over', p.said, p.html());
    p.said.length = 0; await p.press('[data-pb-fill]'); await p.through();
    must(row(p.vid).state === 'ready' && p.said.length === 1 && p.said[0][0].includes('there no more') && same(p.files(), []) && p.need('.pb-look').textContent.includes('有 1 个已经不在「页面和文件」里了'), 'handed over', p.said, p.html());
    await p.press('[data-pb-back]'); await p.through(); await tick(b);
    must(box(b).disabled && !box(b).checked && same(await save(), []), 'kept', row(p.vid), p.html());
  },
  async 'handed to a session with what is said beside the button, or not at all'() {
    const ours = more => deck({ own: ['ours', JSON.stringify({ ...JSON.parse(fs.readFileSync(input.publish_js.replace('web/publish.js', 'platforms/hn.json'), 'utf8')), id: 'ours', name: 'Ours', name_zh: 'Ours', ...more })] });
    ours({ fill: 'First steps. Do not press the button.' });
    const p = await open('ours', { title: 'T', text: 'Words' }), before = deck({ started: 1 }), who = () => p.need('.pb-fillwhat').textContent, link = 'https://example.invalid/other';
    await p.press('[data-pb-ready]'); await p.through();
    must(who().includes('由 Claude Code 来填') && who().includes('账号没有写') && who().includes('First steps'), 'said', who());
    for (const [change, shown] of [
      [() => done({ do: 'piece_set', id: p.piece, link }), () => p.says('link') === link],
      [() => done({ do: 'account_set', platform: 'ours', account: '@theirs' }), () => who().includes('账号是 @theirs')],
      [() => done({ do: 'fill_set', agent: 'claude', model: 'opus', effort: 'high' }), () => who().includes('由 Claude Code（opus，high）来填')],
      [() => done({ do: 'fill_set', agent: 'codex' }), () => who().includes('由 Codex 来填')],
      [() => ours({ fill: 'Second steps. Do not press the button.' }), () => who().includes('Second steps') && !who().includes('First steps')],
      [() => ours({ fill: 'Second steps. Do not press the button.', compose: 'https://news.example.invalid/submit' }), () => who().includes('news.example.invalid')],
    ]) {
      change(); p.said.length = 0; await p.press('[data-pb-fill]'); await p.through();
      must(deck({ started: 1 }) === before && row(p.vid).state === 'ready' && p.said.length === 1 && !p.said[0][1], 'handed over unseen', String(change), p.said);
      must(shown(), 'not shown anew', String(change), who());
    }
    await p.press('[data-pb-fill]'); await p.through();
    const h = deck({ handed: 1 });
    must(deck({ started: 1 }) === before + 1 && h.agent === 'codex' && [link, '@theirs', 'Second steps', 'https://news.example.invalid/submit'].every(x => h.prompt.includes(x)), 'handed over', h);
  },
  async 'made final with the link that is shown, or not at all'() {
    const p = await open('hn', { title: 'T', text: 'Words' }), link = 'https://example.invalid/other';
    done({ do: 'piece_set', id: p.piece, link }); await p.press('[data-pb-ready]'); await p.through();
    must(row(p.vid).state === 'draft' && p.said.length === 1 && p.field('link').value === link, 'final unseen', p.said, p.html());
    await p.press('[data-pb-ready]'); await p.through(); must(row(p.vid).state === 'ready', 'not final', p.said);
    await p.press('[data-pb-copy=link]'); must(same(p.copied, [link]), 'copied', p.copied);
  },
  async 'taken back, dropped, or said not to be posted as it was drawn: another window’s newer one is left alone'() {
    const url = 'https://news.ycombinator.com/item?id=', p = await open('hn', { title: 'Approved', text: 'Words' });
    await p.press('[data-pb-ready]'); await p.through();
    elsewhere('version_back', p.vid); done({ do: 'version_set', id: p.vid, title: 'Other' }); elsewhere('version_ready', p.vid);
    await p.press('[data-pb-back]'); p.need('[data-pb-urlform] [name=url]').focus(); await p.through();
    must(row(p.vid).state === 'ready' && p.says('title') === 'Approved', 'taken back', row(p.vid), p.html());
    // (nothing is drawn anew while the keyboard is in a field: what is copied is what is shown)
    p.page.fire('click', p.need('[data-pb-copy=title]')); await p.settle(); must(same(p.copied, ['Approved']), 'copied', p.copied);
    await p.leave(); must(p.says('title') === 'Other', 'not drawn anew', p.html());
    await p.press('[data-pb-back]'); await p.through(); must(row(p.vid).state === 'draft', 'not taken back', row(p.vid));
    done({ do: 'version_set', id: p.vid, title: 'New final' }); elsewhere('version_ready', p.vid);
    await p.press('[data-pb-drop]'); await p.through();
    must(row(p.vid) && row(p.vid).state === 'ready' && p.says('title') === 'New final', 'dropped', row(p.vid), p.html());
    elsewhere('posted', p.vid, { url: url + 1 }); await p.reads(); await p.through();
    elsewhere('unposted', p.vid); elsewhere('posted', p.vid, { url: url + 2 });
    await p.press('[data-pb-unpost]'); await p.through();
    must(row(p.vid).state === 'posted' && p.need('.pb-post a').getAttribute('href') === url + 2, 'its record is gone', row(p.vid), p.html());
    await p.press('[data-pb-unpost]'); await p.through(); must(row(p.vid).state !== 'posted', 'still posted', row(p.vid));
  },
  async 'pressed while what was read since waits to be drawn: it is done to what was drawn, or not at all'() {
    const url = 'https://news.ycombinator.com/item?id=', set = p => done({ do: 'version_set', id: p.vid, title: 'Newer' });
    const again = p => { elsewhere('version_back', p.vid); set(p); elsewhere('version_ready', p.vid); };
    for (const [button, change, before] of [
      ['drop', set], ['ready', set], ['ready', p => done({ do: 'piece_set', id: p.piece, link: 'https://example.invalid/Newer' })],
      ['back', again, ['version_ready']], ['fill', again, ['version_ready']], ['fill', () => done({ do: 'account_set', platform: 'hn', account: '@Newer' }), ['version_ready']],
      ['unpost', p => { elsewhere('unposted', p.vid); elsewhere('posted', p.vid, { url: url + 2 }); }, ['version_ready', 'posted']],
    ]) {
      const p = await open('hn', { title: 'Old', text: 'Words' }); done({ do: 'account_set', platform: 'hn', account: '' });
      for (const what of before || []) elsewhere(what, p.vid, { url: url + 1 });
      await p.reads(); await p.through();
      (p.at('[data-pb-f=title]') || p.at('[data-pb-urlform] [name=url]') || p.need('[data-pb-handform] [name=value]')).focus(); change(p); await p.reads(); await p.through();
      must(p.PB.redraw && !/Newer|id=2/.test(p.html()), 'drawn over the field it stands in', button, p.html());
      const was = row(p.vid), started = deck({ started: 1 });
      await p.press(`[data-pb-${button}]`); await p.through();
      must(same(row(p.vid), was) && deck({ started: 1 }) === started && p.said.length === 1 && !p.said[0][1], 'done to what was not shown', button, was, row(p.vid), p.said);
      must(/Newer|id=2/.test(p.html()), 'not drawn anew', button, p.html());
    }
  },
  async 'while it is being handed over its address waits too'() {
    const p = await open('hn', { title: 'T', text: 'Words' }), url = '[data-pb-urlform] [name=url]';
    await p.press('[data-pb-ready]'); await p.through(); await p.press('[data-pb-fill]');
    await p.type(url, 'https://news.ycombinator.com/item?id=5');
    must(p.need('[data-pb-urlform] button').disabled, 'can be sent', p.html());
    p.page.enter(p.page.active); await p.settle(); must(p.acts().length === 1, 'sent', p.sent);
    await p.through(); must(row(p.vid).state === 'filling' && p.need(url).value.endsWith('id=5'), 'gone', p.html());
    p.need(url).focus(); await p.leave(); await p.type(url, 'https://news.ycombinator.com/item?id=5'); await p.leave();
    await p.press('[data-pb-urlform] button'); await p.through(); must(row(p.vid).state === 'posted', 'not posted', row(p.vid));
  },
  async 'a form for each piece: another opened, folded, or refused, each keeps what was typed until it is saved or let go of'() {
    const p = await open('hn', { title: 'T' }), form = id => `[data-pb-form="${id}"] `, mine = form(p.piece);
    await p.press(`[data-pb-open="${p.piece}"]`); await p.press(`[data-pb-editp="${p.piece}"]`); await p.through();
    must(!p.at('.pb-ph .pb-flag'), 'said to be changed', p.html());
    await p.type(mine + '[name=say]', 'Changed <here>'); await p.leave();
    await p.press('[data-pb-new]'); await p.type(form('') + '[name=title]', 'Another'); await p.type(form('') + '[name=say]', 'Its words');
    p.page.enter(p.need(form('') + '[name=title]')); await p.settle();  // (no project chosen: it is refused)
    await p.press(`[data-pb-open="${p.piece}"]`); await p.press(`[data-pb-open="${p.piece}"]`);  // (folded and unfolded meanwhile)
    await p.through();
    must(p.need(form('') + '[name=title]').value === 'Another' && p.need(form('') + '[name=say]').value === 'Its words' && !p.need('#pbErr').hidden, 'the new one is gone', p.html());
    must(p.need(mine + '[name=say]').value === 'Changed <here>' && p.at('.pb-ph .pb-flag'), 'the other is gone', p.html());
    await p.press(mine + '[type=submit]'); await p.through();
    must(!p.at(mine) && deck({ piece: p.piece }).say === 'Changed <here>' && p.need(form('') + '[name=title]').value === 'Another', 'kept', deck({ piece: p.piece }), p.html());
    must(same(fields(p.sent.find(a => a.do === 'piece_set')), ['say']), 'sent besides', p.sent);
    // (let go of; and saved as it was, nothing is sent)
    await p.press(form('') + '[data-pb-cancel]'); must(!p.at('#pbForm') && same(p.PB.forms, {}), 'still there', p.html());
    const n = p.sent.length; await p.press(`[data-pb-editp="${p.piece}"]`); await p.through(); await p.press(mine + '[type=submit]'); await p.through();
    must(p.sent.length === n && !p.at(mine), 'sent', p.sent);
  },
  async 'a piece changed elsewhere while its form is open: neither is lost, and only what was typed is sent'() {
    const p = await open('hn', { title: 'T' }), mine = `[data-pb-form="${p.piece}"] `;
    await p.press(`[data-pb-open="${p.piece}"]`); await p.press(`[data-pb-editp="${p.piece}"]`); await p.through();
    await p.type(mine + '[name=say]', 'Mine');
    done({ do: 'piece_set', id: p.piece, title: 'Their title', say: 'Theirs' });
    await p.press(mine + '[type=submit]'); await p.through();
    must(deck({ piece: p.piece }).say === 'Theirs' && p.need(mine + '[name=say]').value === 'Mine' && !p.need(mine + '.pb-err').hidden, 'gone over unseen', deck({ piece: p.piece }), p.html());
    must(p.need(mine + '.pb-kept').textContent.includes('Theirs') && p.need(mine + '[name=title]').value === 'Their title', 'not shown', p.html());
    await p.press(mine + '[type=submit]'); await p.through();
    must(same([deck({ piece: p.piece }).title, deck({ piece: p.piece }).say], ['Their title', 'Mine']) && !p.at(mine), 'kept', deck({ piece: p.piece }));
    // (changed to the same by both: nothing to say)
    await p.press(`[data-pb-editp="${p.piece}"]`); await p.through(); await p.type(mine + '[name=say]', 'Alike');
    done({ do: 'piece_set', id: p.piece, say: 'Alike' }); await p.leave(); await p.reads(); await p.through();
    must(!p.at(mine + '.pb-kept') && !p.at('.pb-ph .pb-flag') && p.need(mine + '[name=say]').value === 'Alike', 'said', p.html());
  },
  async 'a project’s files: chosen, they are there at once; not read, that is said, and they can be asked for again'() {
    deck({ file: ['f-00000091', 'four.png'] });
    const p = new Sat('#/publish'); await p.through(); await p.press('[data-pb-new]');
    const files = () => p.wire.find(w => w.get && w.get.includes('files=')), choose = async mid => { p.page.choose(p.need('#pbForm [name=matter]'), mid); await p.settle(); };
    await choose(input.matter); must(p.need('#pbForm').textContent.includes('读取中') && files(), 'not asked for', p.html());
    await p.lose(files());
    must(p.need('#pbForm').textContent.includes('没能读到这件事的文件') && !p.need('#pbForm').textContent.includes('还没有文件'), 'said', p.html());
    must(p.page.active.name === 'matter', 'the keyboard is lost', p.page.active.name);
    await p.press('#pbForm [data-pb-files]'); await p.land(files());
    must(p.need('#pbForm').textContent.includes('four.png') && !p.at('#pbForm [data-pb-files]'), 'not read again', p.html());
    // (read anew when the form is opened again, those read before shown meanwhile, and still there when that is lost)
    await p.press('[data-pb-cancel]'); await p.press('[data-pb-new]'); await choose(input.matter);
    must(p.need('#pbForm').textContent.includes('four.png') && files(), 'not shown', p.html());
    await p.lose(files()); must(p.need('#pbForm').textContent.includes('four.png') && p.at('#pbForm [data-pb-files]'), 'gone', p.html());
  },
  async 'a new piece refused while the keyboard is elsewhere: it stays there'() {
    const p = new Sat('#/publish'); await p.through(); p.page.body.insertAdjacentHTML('beforeend', '<input name="outside">');
    await p.press('[data-pb-new]'); await p.type('#pbForm [name=title]', 'Mine'); p.page.enter(p.page.active); await p.settle();
    await p.type('[name=outside]', 'other words'); await p.through();
    must(p.page.active.name === 'outside' && !p.need('#pbErr').hidden && p.need('#pbForm [name=title]').value === 'Mine', 'the keyboard was taken away', p.page.active.name, p.html());
  },
  async 'the keyboard stays with its platform, though another asks for a key of the same name'() {
    deck({ own: ['youtube2', JSON.stringify({ ...JSON.parse(fs.readFileSync(input.publish_js.replace('web/publish.js', 'platforms/youtube.json'), 'utf8')), id: 'youtube2', name: 'YouTube 2', name_zh: 'YouTube 2' })] });
    const p = new Sat('#/publish/platforms'), at = id => `[data-pb-row=${id}] [data-pb-secretform] button`; await p.through();
    for (const id of ['youtube', 'youtube2']) await p.press(`[data-pb-plat=${id}]`);
    for (const id of ['youtube2', 'youtube']) {
      p.need(at(id)).focus(); p.PB.sig = ''; await p.tick();
      must(p.page.active === p.need(at(id)), 'the keyboard went to', p.page.active.closest('[data-pb-row]') && p.page.active.closest('[data-pb-row]').dataset.pbRow, id);
    }
  },
  async 'drafted over one’s own words: over those asked about, as they were then'() {
    const p = await open('hn', { title: 'Mine' }), draft = `[data-pb-draft="${p.piece}"]`; await p.press(`[data-pb-open="${p.piece}"]`);
    const pick = async () => { p.page.tick(p.need('[data-pb-pick=hn]')); await p.settle(); };
    await pick(); await p.press(draft); must(!p.sent.length && p.need(draft).textContent.includes('Hacker News'), 'not asked', p.sent, p.html());
    const at = row(p.vid).at; done({ do: 'version_set', id: p.vid, title: 'Mine, newer' }); await p.reads(); await p.through();
    await p.press(draft); await p.through();
    must(same(p.sent[0].sure, { hn: at }) && same(p.said, [['你改过的那些没动', true]]) && row(p.vid).title === 'Mine, newer', 'went over it', p.sent, p.said);
    // (one they only chose the pictures of is theirs too)
    const pic = deck({ file: ['f-000000d4', 'one.png'] }), n = await open('xiaohongshu', {}, [pic]), ask = `[data-pb-draft="${n.piece}"]`; await n.press(`[data-pb-open="${n.piece}"]`);
    done({ do: 'version_set', id: n.vid, files: [] }); await n.reads(); await n.through();
    n.page.tick(n.need('[data-pb-pick=xiaohongshu]')); await n.settle(); await n.press(ask);
    must(!n.sent.length && n.need(ask).textContent.includes('小红书'), 'not asked', n.sent, n.html());
  },
  async 'a platform’s file that cannot be read says nothing of what goes out: all of a version is shown, and given to be copied'() {
    const long = 'Word '.repeat(40).trim(), p = await open('x', { text: long }); await p.press('[data-pb-way=look]'); await p.press('[data-pb-ready]'); await p.through();
    deck({ spoil: 'x' }); await p.reads(); await p.through();
    must(p.says('text') === long && !p.need('.pb-look').textContent.includes('不收') && p.need('[data-pb-ver]').textContent.includes('这个平台的文件现在用不了'), 'drawn', p.html());
    await p.press('[data-pb-copy=text]'); must(same(p.copied, [long]), 'copied', p.copied);
    deck({ unspoil: 'x' });
  },
  async 'downloaded is the version of a file that is shown, or none; that it is another now is said'() {
    const pic = deck({ file: ['f-000000d5', 'one.png'] }), p = await open('xiaohongshu', { title: 'T', text: 'Words', files: [pic] }, [pic]);
    await p.press('[data-pb-ready]'); await p.through(); p.said.length = 0;
    const link = () => p.need('[data-pb-ver] a.dl'), href = link().getAttribute('href'); must(href.endsWith(`&v=${pic}-1&is=${pic}-1`), 'asked for', href);
    await p.press(link()); await p.through(); must(!p.said.length, 'said', p.said);
    deck({ again: pic }); await p.press(link()); await p.through();
    must(p.said.length === 1 && p.said[0][0].startsWith('这个文件刚换过') && link().getAttribute('href').endsWith(`&is=${pic}-1%2B`), 'not said', p.said, p.html());
  },
  async 'copied is what is shown, not what a reading has brought since'() {
    const p = await open('hn', { title: 'Shown', text: 'Words' });
    await p.press('[data-pb-ready]'); await p.through();
    await p.type('[data-pb-urlform] [name=url]', 'https://');  // (nothing is drawn over what is being typed)
    elsewhere('version_back', p.vid); done({ do: 'version_set', id: p.vid, title: 'Newer' }); elsewhere('version_ready', p.vid);
    await p.reads(); await p.through();
    p.page.fire('click', p.need('[data-pb-copy=title]')); await p.settle();
    must(same(p.copied, ['Shown']), 'copied', p.copied, p.html());
  },
  async 'copied is a thread’s post as it is shown, whatever its platform’s file says by then'() {
    const x = JSON.parse(fs.readFileSync(input.publish_js.replace('web/publish.js', 'platforms/x.json'), 'utf8')); delete x.takes.tags.mark;
    const p = await open('x', { text: 'One\n---\nTwo', tags: 'cat' }); await p.press('[data-pb-ready]'); await p.through();
    await p.type('[data-pb-urlform] [name=url]', 'https://'); deck({ own: ['x', JSON.stringify(x)] }); await p.reads(); await p.through();
    p.page.fire('click', p.need('[data-pb-copy=text][data-pb-n="0"]')); await p.settle(); deck({ unspoil: 'x' });
    must(same(p.copied, ['One\n\n#cat']) && p.need('.pb-thread .tx').textContent === 'One\n\n#cat', 'copied', p.copied, p.html());
  },
  async 'a video that is gone takes no picture’s place'() {
    const [film, cover] = [['f-000000d6', 'film.mp4'], ['f-000000d7', 'cover.png']].map(f => deck({ file: f }));
    const p = await open('youtube', { title: 'T', text: 'Words', files: [film, cover] }, [film, cover]); await p.press('[data-pb-way=look]');
    deck({ unfile: film }); await p.reads(); await p.through();
    must(p.need('.pb-card').querySelector('[data-pb-shot]').dataset.pbName === 'cover.png' && p.need('.pb-look').textContent.includes('有 1 个已经不在'), 'drawn', p.html());
  },
  async 'handed to a session: once, however often it is pressed; an answer lost lets go of it'() {
    const p = await open('hn', { title: 'T', text: 'Words' });
    await p.press('[data-pb-ready]'); await p.through();
    const before = deck({ started: 1 });
    await p.press('[data-pb-fill]'); await p.tick();
    must(p.need('[data-pb-fill]').disabled && p.need('[data-pb-back]').disabled, 'can be pressed again', p.html());
    p.page.fire('click', p.need('[data-pb-fill]')); await p.settle();
    must(p.acts().length === 1, 'sent', p.sent);
    p.arrive(p.acts()[0]); await p.lose(p.acts()[0]);
    must(p.said.length === 1 && !p.said[0][1] && same(p.PB.going, {}), 'waits for ever', p.said);
    await p.through();
    must(row(p.vid).state === 'filling' && deck({ started: 1 }) === before + 1 && p.at('[data-pb-back]') && !p.at('[data-pb-fill]'), 'handed over', row(p.vid), p.html());
  },
  async 'an account put back while it was being kept: the last one typed is the one kept, before a post is handed over'() {
    const p = await open('hn', { title: 'T', text: 'Words' });
    await p.press('[data-pb-ready]'); await p.through();
    await p.go('#/publish/platforms'); await p.through();
    const acct = '[data-pb-acctform=hn] [name=account]', save = '[data-pb-acctform=hn] button';
    await p.type(acct, '@other'); must(!p.need(save).hidden, 'no way to keep it'); await p.leave();
    await p.type(acct, ''); await p.leave();
    await p.go('#/publish');
    await p.press('[data-pb-fill]');
    await p.type('[data-pb-urlform] [name=url]', 'https://n');  // (a field gone to meanwhile keeps the keyboard)
    must(same(p.acts().map(w => [w.act.do, w.act.account]), [['account_set', '@other']]), 'more than one at a time', p.sent);
    await p.act('account_set'); must(p.acts()[0].act.account === '', 'not in order', p.sent);
    await p.act('account_set'); must(p.acts()[0].act.do === 'version_fill' && deck({ account: 'hn' }) === '', 'handed over with', deck({ account: 'hn' }));
    await p.through();
    must(p.page.active.name === 'url' && row(p.vid).state === 'filling', 'the keyboard was taken away', p.page.active.name);
    await p.leave(); elsewhere('version_back', p.vid);
  },
  async 'an account refused: nothing is handed over'() {
    const p = await open('hn', { title: 'T', text: 'Words' });
    await p.press('[data-pb-ready]'); await p.through();
    p.PB.acct = { hn: 'x'.repeat(2000) };
    await p.press('[data-pb-fill]'); await p.through();
    must(!p.sent.some(a => a.do === 'version_fill') && row(p.vid).state === 'ready' && !p.need('[data-pb-fill]').disabled, 'handed over', p.sent);
  },
  async 'which agent fills, and on what: the last one chosen, whatever is on its way'() {
    const p = new Sat('#/publish/platforms'); await p.through();
    const agent = () => p.need('#pbFillForm [name=agent]'), model = () => p.need('#pbFillForm [name=model]'), fill = () => deck({ fill: 1 });
    p.page.choose(agent(), 'codex'); await p.settle();
    must(model().hidden && same(p.acts()[0].act, { do: 'fill_set', agent: 'codex' }), 'sent', p.sent);
    p.page.choose(agent(), 'claude'); await p.settle(); await p.type(model(), 'sonnet'); await p.leave();
    await p.act('fill_set'); must(agent().value === 'claude' && model().value === 'sonnet', 'what was chosen since is lost', p.html());
    await p.through(); must(same([fill().agent, fill().model], ['claude', 'sonnet']), 'kept', fill());
    // (one kept, the reading after it lost: the next is not put together from the older one)
    p.page.choose(agent(), 'codex'); await p.settle(); await p.through();
    p.page.choose(agent(), 'claude'); await p.settle(); await p.act('fill_set'); for (const w of [...p.wire]) await p.lose(w);
    await p.type(model(), 'opus'); await p.leave(); await p.through();
    must(same([fill().agent, fill().model], ['claude', 'opus']), 'kept', fill());
    // (a model given while another is being kept, then Codex: it is there as Claude Code is chosen again)
    await p.type(model(), 'haiku'); await p.leave(); await p.type(model(), 'sonnet'); p.page.enter(model()); await p.settle();
    p.page.choose(agent(), 'codex'); await p.settle(); await p.through(); must(same([fill().agent, fill().model], ['codex', 'sonnet']), 'kept', fill());
    p.page.choose(agent(), 'claude'); await p.settle(); must(model().value === 'sonnet' && !model().hidden, 'drawn', p.html()); await p.through();
    // (one the deck does not know: said, still there to be mended, and no hindrance to Codex)
    await p.type(model(), '--no model'); await p.leave(); await p.through();
    must(p.said.length === 1 && !p.said[0][1] && model().value === '--no model' && fill().model === 'sonnet', 'refused', p.said, p.html());
    p.page.choose(agent(), 'codex'); await p.settle(); await p.through();
    must(p.said.length === 1 && p.PB.fill === null && same([fill().agent, fill().model], ['codex', 'sonnet']), 'kept', fill(), p.said, p.PB.fill);
    p.page.choose(agent(), 'claude'); await p.settle(); await p.through(); must(model().value === 'sonnet', 'drawn', p.html());
  },
  async 'chosen from a list, the keyboard stays on it; gone elsewhere meanwhile, it is left there'() {
    const p = new Sat('#/publish/platforms'), agent = () => p.need('#pbFillForm [name=agent]'); await p.through();
    p.page.body.insertAdjacentHTML('beforeend', '<input name="outside">');
    p.page.choose(agent(), agent().value === 'codex' ? 'claude' : 'codex'); await p.settle(); await p.act('fill_set'); await p.through();
    must(p.page.active === agent(), 'the keyboard is lost', p.page.active.name);
    p.page.choose(agent(), agent().value === 'codex' ? 'claude' : 'codex'); await p.settle(); await p.act('fill_set');
    p.need('[name=outside]').focus(); await p.through();
    must(p.page.active.name === 'outside', 'the keyboard was taken away', p.page.active.name);
  },
  async 'a new piece by Enter: its form goes once it is made; refused, the words, the reason and the keyboard stay'() {
    const p = new Sat('#/publish'); await p.through();
    await p.press('[data-pb-new]');
    must(p.page.active.name === 'title', 'the keyboard is not in the title');
    p.page.choose(p.need('#pbForm [name=matter]'), input.matter); await p.settle(); await p.through();
    await p.type('#pbForm [name=say]', 'What to say'); p.need('#pbForm [name=title]').focus(); await p.settle();
    p.page.enter(p.page.active); await p.settle();
    must(p.need('#pbForm').getAttribute('inert') !== null, 'takes words that are not sent', p.html());
    await p.through();
    must(p.need('#pbForm [name=say]').value === 'What to say' && !p.need('#pbErr').hidden && p.need('#pbErr').textContent && p.page.active.name === 'title', 'refused', p.html());
    await p.leave(); await p.tick(); must(!p.need('#pbErr').hidden, 'the reason is gone', p.html());
    await p.type('#pbForm [name=title]', 'By Enter'); must(p.need('#pbErr').hidden, 'the reason stays');
    p.page.enter(p.page.active); await p.settle(); await p.through();
    must(!p.at('#pbForm') && p.html().includes('By Enter'), 'the form stays', p.html());
  },
  async 'the keyboard stays with its platform; a key pasted and not sent is still there in a frame built anew'() {
    const p = new Sat('#/publish/platforms'); await p.through();
    await p.type('[data-pb-acctform=reddit] [name=account]', '@me'); await p.press('[data-pb-acctform=reddit] button'); await p.through();
    must(p.page.active.dataset.pbPlat === 'reddit' && deck({ account: 'reddit' }) === '@me', 'the keyboard went to', p.page.active.dataset);
    await p.press('[data-pb-plat=youtube]');
    await p.type('[data-pb-secretform] [name=value]', 'made-up-key'); await p.leave();
    p.g.build(); p.g.render(); await p.settle();
    must(p.need('[data-pb-secretform] [name=value]').value === 'made-up-key', 'gone', p.html());
    await p.go('#/publish'); await p.go('#/publish/platforms');
    must(p.need('[data-pb-secretform] [name=value]').value === '' && !p.PB.keys, 'held on to');
  },
  async 'handed over, or its link pasted, as it was drawn: one changed since is refused and drawn anew, the link still typed'() {
    const p = await open('hn', { title: 'Seen', text: 'Words' }), url = '[data-pb-urlform] [name=url]', link = 'https://news.ycombinator.com/item?id=1';
    const changed = title => { elsewhere('version_back', p.vid); done({ do: 'version_set', id: p.vid, title }); elsewhere('version_ready', p.vid); };
    await p.press('[data-pb-ready]'); await p.through();
    const before = deck({ started: 1 });
    changed('Not seen'); await p.press('[data-pb-fill]'); await p.through();
    must(deck({ started: 1 }) === before && row(p.vid).state === 'ready' && p.says('title') === 'Not seen', 'handed over unseen', row(p.vid), p.html());
    changed('Nor this'); await p.type(url, link); p.page.enter(p.page.active); await p.settle(); await p.through();
    must(row(p.vid).state === 'ready' && p.says('title') === 'Nor this' && p.need(url).value === link, 'posted unseen', row(p.vid), p.html());
    p.need(url).focus(); p.page.enter(p.page.active); await p.settle(); await p.through();
    must(row(p.vid).state === 'posted' && same(p.PB.url, {}) && !p.at(url), 'not posted', row(p.vid), p.html());
  },
  async 'platforms of one name are told apart, one without a name goes by its id; a box ticked is no typing'() {
    const p = await open('xiaohongshu', { title: 'T' }, [deck({ file: ['f-00000073', 'three.png'] })]), { pbPlat, pbPName, pbTyping } = p.g.__x;
    p.page.tick(p.need('[data-pb-file]')); must(!pbTyping(), 'a box is typed into');
    p.field('title').focus(); must(pbTyping(), 'a field is not');
    p.need('[data-pb-addsel]').focus(); must(pbTyping(), 'a list is not'); await p.leave();
    p.PB.j.platforms.push({ ...pbPlat('hn'), id: 'hn2' }, { id: 'nameless' });
    const names = ['hn', 'hn2', 'nameless', 'x'].map(id => pbPName(pbPlat(id), id));
    must(same(names, ['Hacker News (hn)', 'Hacker News (hn2)', 'nameless', 'X（推特）']), 'called', names);
  },
  // ---- a version as it will look
  async 'one with words in it is shown as it will look; what is typed shows there too, and is in its field as one goes back'() {
    const piece = done({ do: 'piece_add', matter: input.matter, title: 'A piece', say: 'Say', files: [] }).id, add = platform => done({ do: 'version_add', id: piece, platform }).id;
    const full = add('hn'), empty = add('x'), way = k => p.press(`[data-pb-way=${k}]`), cell = id => p.press(`[data-pb-cell="${id}"]`);
    done({ do: 'version_set', id: full, title: 'Old', text: 'See https://example.invalid/a_(b), then (https://example.invalid/c).' });
    const p = new Sat('#/publish'); await p.through();
    await cell(full); must(!p.at('[data-pb-f]') && !p.at('[data-pb-save]') && p.says('title') === 'Old' && same(p.need('.pb-look .tx').querySelectorAll('a').map(a => a.getAttribute('href')), ['https://example.invalid/a_(b)', 'https://example.invalid/c']), 'drawn', p.html());
    await cell(empty); must(p.at('[data-pb-f=text]') && !p.at('.pb-look'), 'nothing to look at yet, and nowhere to write', p.html());
    await cell(full); await way('edit'); await p.type(p.field('title'), 'New <b>'); await way('look');
    must(p.says('title') === 'New <b>' && p.at('[data-pb-save]') && row(full).title === 'Old', 'what is typed is not shown', p.html());
    await way('edit'); must(p.field('title').value === 'New <b>', 'lost on the way', p.html());
    // (a press that leaves the keyboard in the field, as on a phone, shows it all the same)
    await p.type(p.field('title'), 'Newer'); p.page.fire('click', p.need('[data-pb-way=look]')); await p.settle();
    must(p.says('title') === 'Newer' && !p.at('[data-pb-f]') && p.page.active.tagName !== 'INPUT', 'the press did nothing', p.html());
    await p.press('[data-pb-save]'); await p.through();
    must(row(full).title === 'Newer' && p.says('title') === 'Newer' && !p.at('[data-pb-save]'), 'kept', row(full), p.html());
    // (closed and opened again it is as it will look; made final there is no other way; taken back it is to be changed)
    await way('edit'); await cell(full); await cell(full); must(p.at('.pb-look'), 'drawn', p.html());
    await p.press('[data-pb-ready]'); await p.through(); must(p.at('.pb-look') && !p.at('[data-pb-way]') && !p.at('[data-pb-f]'), 'drawn', p.html());
    await p.press('[data-pb-back]'); await p.through(); must(p.field('title').value === 'Newer' && !p.at('.pb-look'), 'drawn', p.html());
  },
  async 'a picture stays the one it was as the page is drawn anew, and a film goes on; the file given again is read again'() {
    const [a, b, film] = [['f-000000c1', 'one.png'], ['f-000000c2', 'a, <b>.png'], ['f-000000c3', 'film.mov']].map(f => deck({ file: f }));
    const p = await open('x', { text: 'Words', files: [a, b] }, [a, b, film]), all = sel => p.page.body.querySelectorAll('[data-pb-ver] ' + sel);
    const change = async more => { done({ do: 'version_set', id: p.vid, ...more }); await p.reads(); await p.through(); };
    await p.press('[data-pb-way=look]');
    const were = all('[data-pb-shot] img'), src = were.map(x => x.getAttribute('src')), mid = encodeURIComponent(input.matter);
    must(same(src, [`/api/file?id=${mid}&item=${a}&v=${a}-1`, `/api/file?id=${mid}&item=${b}&v=${b}-1`]), 'read from', src);
    await change({ text: 'Newer' });
    must(p.says('text') === 'Newer' && all('[data-pb-shot] img').length === 2 && all('[data-pb-shot] img').every((x, i) => x === were[i]), 'other pictures now', p.html());
    deck({ again: a }); await p.reads(); await p.through();
    const now = all('[data-pb-shot] img'); must(now[0] !== were[0] && now[0].getAttribute('src').endsWith('-1%2B') && now[1] === were[1], 'the older one is still shown', p.html());
    // (pressed, it is opened large, by a path of its kind, whatever it is called)
    await p.press(all('[data-pb-shot]')[1]);
    must(same(p.g.__opened, [{ from: `file:${mid}:${b}:${b}-1`, path: './file.png', name: 'a, <b>.png' }]), 'opened', p.g.__opened);
    // (a film: one element, playing on where it was)
    await change({ files: [film] });
    const show = p.need('.pb-film'), playing = p.page.make('video'); let on = 0;
    must(show.dataset.from === `file:${mid}:${film}:${film}-1` && show.dataset.src === './file.mov', 'read from', show.dataset);
    playing.paused = false; playing.play = async () => { on++; }; show.appendChild(playing);
    await change({ text: 'Newest' }); must(p.says('text') === 'Newest' && p.need('.pb-film') === show && on === 1, 'the film began anew', p.html());
    playing.paused = true; await change({ text: 'Last' }); must(p.need('.pb-film') === show && on === 1, 'played by itself', on);
  },
  async 'an article: the cover apart, each picture where a line names it, and those that no line names said to have no place'() {
    const files = ['cover', 'two', 'three', 'four'].map((n, i) => deck({ file: [`f-000000d${i}`, n + '.png'] }));
    const text = ['Words one.', '（图 2：the second）', 'Words two.', '```', '(Picture 3: in code)', '```', '(picture 9: none)', 'Here (Picture 4) is said.', '（图2）'].join('\n');
    const p = await open('wechat-mp', { title: 'T', text, summary: 'In short', files }, files); await p.press('[data-pb-way=look]');
    const names = sel => p.need(sel).querySelectorAll('[data-pb-shot]').map(x => x.dataset.pbName), art = p.need('.pb-art');
    must(same(names('.pb-card'), ['cover.png']) && p.need('.pb-card').textContent.includes('In short'), 'the card', p.need('.pb-card').innerHTML, p.html());
    const flow = [...art.inside()].filter(x => /^(P|FIGURE|CODE)$/.test(x.tagName) && !x.closest('.pb-loose')).map(x => (x.tagName === 'FIGURE' ? x.querySelector('[data-pb-shot]').dataset.pbName : x.textContent.trim()));
    must(same(flow, ['Words one.', 'two.png', 'Words two.', '(Picture 3: in code)', '(picture 9: none) 这里还没有第 9 张图', 'Here (Picture 4) is said.', 'two.png']), 'the article', flow, p.html());
    must(same(p.need('.pb-loose').querySelectorAll('figure').map(x => x.textContent), ['3', '4']) && same(names('.pb-loose'), ['three.png', 'four.png']), 'those without a place', p.html());
    // (the same picture twice is two of the page: each is in its place again as it is drawn anew)
    const were = art.querySelectorAll('img'); done({ do: 'version_set', id: p.vid, title: 'Other' }); await p.reads(); await p.through();
    const now = p.need('.pb-art').querySelectorAll('img');
    must(p.says('title') === 'Other' && were.length === 4 && now.length === 4 && now.every((x, i) => x === were[i]), 'the pictures', p.html());
  },
  async 'an article: one block of code within another, or in a list, is code to its end; a picture named three times is there three times'() {
    const files = ['cover', 'two'].map((n, i) => deck({ file: [`f-000000d${i}`, n + '.png'] })), mark = '（图 2：of it）';
    const text = ['````', '```', mark, '```', mark, '````', mark, '', '- one', '', '  ```', `  ${mark}`, '  ```', '', mark, '', mark].join('\n');
    const p = await open('wechat-mp', { title: 'T', text, files }, files); await p.press('[data-pb-way=look]');
    const art = () => p.need('.pb-art'), coded = () => art().querySelectorAll('pre').map(x => x.textContent.split('of it').length - 1);
    must(same(coded(), [2, 1]) && art().querySelectorAll('img').length === 3, 'drawn', p.html());
    const were = art().querySelectorAll('img'); done({ do: 'version_set', id: p.vid, title: 'Other' }); await p.reads(); await p.through();
    const now = art().querySelectorAll('img'); must(p.says('title') === 'Other' && now.length === 3 && now.every((x, i) => x === were[i]), 'each in its place', p.html());
  },
  async 'a picture that is gone keeps its place and its number, and the others theirs'() {
    const files = ['cover', 'two', 'three'].map((n, i) => deck({ file: [`f-000000d${i}`, n + '.png'] }));
    const p = await open('wechat-mp', { title: 'T', text: 'One.\n\n（图 2：the second）\n\nTwo.\n\n（图 3：the third）', summary: 'S', files }, files); await p.press('[data-pb-way=look]');
    const figures = () => p.need('.pb-art').querySelectorAll('figure').map(x => { const b = x.querySelector('[data-pb-shot]'); return b ? b.dataset.pbName : x.textContent; });
    must(same(figures(), ['two.png', 'three.png']), 'drawn', p.html());
    deck({ unfile: files[1] }); await p.reads(); await p.through();
    must(same(figures(), ['不在了', 'three.png']) && p.need('.pb-card').querySelector('[data-pb-shot]').dataset.pbName === 'cover.png', 'drawn', p.html());
    deck({ unfile: files[0] }); await p.reads(); await p.through();
    must(same(figures(), ['不在了', 'three.png']) && !p.need('.pb-card').querySelector('[data-pb-shot]') && p.need('.pb-card').textContent.includes('不在了') && p.need('.pb-look').textContent.includes('有 2 个已经不在「页面和文件」里了'), 'drawn', p.html());
  },
  async 'made final with the pictures that are shown, or not at all: a file given again is another picture'() {
    const pic = deck({ file: ['f-000000d1', 'one.png'] }), p = await open('xiaohongshu', { title: 'T', text: 'Words', files: [pic] }, [pic]);
    for (const [act, before, after] of [['ready', 'draft', 'ready'], ['fill', 'ready', 'filling']]) {
      deck({ again: pic }); p.said.length = 0; const src = () => p.need('[data-pb-ver] img').getAttribute('src'), was = src();
      await p.press(`[data-pb-${act}]`); await p.through();
      must(row(p.vid).state === before && p.said.length === 1 && !p.said[0][1] && src() !== was, 'done unseen', act, p.said, p.html());
      await p.press(`[data-pb-${act}]`); await p.through(); must(row(p.vid).state === after, 'not done', act, p.said);
    }
  },
  async 'tags as the platform has them: in a thread’s first post, counted there; after a note; in a field of their own'() {
    const x = await open('x', { text: 'One\n---\nTwo', tags: 'cat, dog' }), tx = p => p.page.body.querySelectorAll('.pb-look .tx').map(e => e.textContent), counts = p => p.need('[data-pb-cnt=text]').textContent;
    must(counts(x).includes('最长一条 14'), 'counted', counts(x));
    await x.type(x.field('tags'), 'cat'); must(counts(x).includes('最长一条 9'), 'counted', counts(x));
    await x.press('[data-pb-way=look]'); must(same(tx(x), ['One\n\n#cat', 'Two']) && !x.at('.pb-tags') && x.need('.pb-thread').textContent.includes('9 / 280'), 'drawn', x.html());
    await x.press('[data-pb-ready]'); await x.through();
    await x.press('[data-pb-copy=text][data-pb-n="0"]'); must(same(x.copied, ['One\n\n#cat']) && !x.at('[data-pb-copy=tags]'), 'copied', x.copied);
    const film = deck({ file: ['f-000000d2', 'film.mp4'] });
    for (const [platform, shown, copied] of [['xiaohongshu', '#a b #c', '#a b #c'], ['youtube', '标签：a b, c', 'a b, c']]) {
      const p = await open(platform, { title: 'T', text: 'Words', tags: 'a b, c', files: [film] }, [film]);
      await p.type(p.field('tags'), '#a b, c'); await p.press('[data-pb-way=look]'); must(p.need('.pb-tags').textContent === shown, 'drawn', p.html());
      await p.press('[data-pb-ready]'); await p.through(); await p.press('[data-pb-copy=tags]'); must(same(p.copied, [copied]), 'copied', p.copied, p.said);
    }
  },
  async 'what a platform does not take is not shown as if it went out: it is said'() {
    const p = await open('x', { text: 'Words', title: 'A title', summary: 'In short' }); await p.press('[data-pb-way=look]');
    const look = p.need('.pb-look'); must(!look.querySelector('h3') && look.textContent.includes('这个平台不收，不会发出去：标题「A title」、摘要「In short」'), 'drawn', p.html());
    const m = await open('wechat-mp', { title: 'T', text: 'Words', summary: 'Line one\nline two' }); await m.press('[data-pb-way=look]');
    must(m.need('.pb-card .sm').textContent === 'Line one\nline two' && !m.need('.pb-look').textContent.includes('不收'), 'drawn', m.html());
  },
  async 'what is still to mend is said of what is kept, not of what was typed since'() {
    const p = await open('hn', { title: 'T'.repeat(90), text: 'Words' }), line = () => p.need('.pb-check').textContent;
    must(line().startsWith('定稿前要改：'), 'said', line());
    await p.type(p.field('title'), 'Short'); await p.press('[data-pb-way=look]'); must(p.says('title') === 'Short' && line().startsWith('照已经保存的内容，定稿前要改：'), 'said', line());
    await p.press('[data-pb-save]'); await p.through(); must(!p.at('.pb-check'), 'said', p.html());
  },
  async 'which of two it is to be, pressed with the keyboard still in the field, is shown at once'() {
    for (const [sel, title] of [['[data-pb-mine]', 'Mine'], ['[data-pb-theirs]', 'Theirs']]) {
      const p = await open('hn', { title: 'Old' });
      await p.type(p.field('title'), 'Mine'); done({ do: 'version_set', id: p.vid, title: 'Theirs' });
      await p.press('[data-pb-save]'); await p.through(); p.field('title').focus();
      p.page.fire('click', p.need(sel)); await p.settle();
      must(!p.at('.pb-clash') && p.field('title').value === title, 'the press did nothing', p.html());
    }
  },
  async 'a piece’s form has its files as they are now, though it was opened before'() {
    const [a, b] = [deck({ file: ['f-000000d1', 'one.png'] }), deck({ file: ['f-000000d2', 'two.png'] })], p = await open('hn', { title: 'T' }, [a, b]);
    await p.press(`[data-pb-open="${p.piece}"]`); await p.press('[data-pb-editp]'); await p.through();
    const box = id => p.need(`[data-pb-ffile="${id}"]`).closest('label'), was = box(a).querySelector('img').getAttribute('src');
    deck({ again: a }); deck({ unfile: b }); await p.reads(); await p.through();
    must(box(a).querySelector('img').getAttribute('src') !== was && !box(b).querySelector('img') && box(b).textContent.includes('不在了'), 'the older ones are shown', p.html());
  },
  async 'in 跟踪, each 「记数」 is its own post’s as the page is drawn anew'() {
    const ps = []; for (const [i, platform] of ['hn', 'hn'].entries()) { const p = await open(platform, { title: `T${i}`, text: "Words" }); elsewhere('version_ready', p.vid); elsewhere('posted', p.vid, { url: `https://news.ycombinator.com/item?id=${i + 1}` }); ps.push(p); }
    const p = new Sat('#/publish/track'); await p.through();
    const rows = () => p.page.body.querySelectorAll('.pb-prow').map(r => [r.querySelector('.pc').textContent, r.querySelector('[data-pb-goto]').dataset.pbGoto]), were = rows();
    const post = r => r.querySelectorAll('a').map(a => (a.getAttribute('href') || '').match(/item\?id=(\d+)$/)).filter(Boolean).map(m => ps[m[1] - 1].vid)[0];
    must(were.length === 2 && p.page.body.querySelectorAll('.pb-prow').every((r, i) => post(r) && post(r) === were[i][1]), 'a button is another post’s', were, p.html());
    done({ do: 'stat_hand', id: ps[0].vid, name: 'views', value: 5 }); p.PB.sig = ''; await p.reads(); await p.through();
    must(same(rows(), were), 'a button is another post’s', were, rows());
  },
  async 'copied to be pasted: an article with its headings and lists, a post of a thread by itself'() {
    const pic = deck({ file: ['f-000000e1', 'cover.png'] }), text = '## Part <one>\n\nWords **here**, [a link](https://example.invalid/a).\n\n（图 2：of it）\n\n- one\n- two\n\n![x](https://example.invalid/x.png)';
    const p = await open('wechat-mp', { title: 'T', text, files: [pic] }, [pic]);
    await p.press('[data-pb-ready]'); await p.through(); must(row(p.vid).state === 'ready', 'not final', p.said);
    // (a browser that takes words alone gets the text as it was written)
    await p.press('[data-pb-copy=text]'); must(same(p.copied, [text]), 'copied', p.copied);
    const got = []; p.g.window.ClipboardItem = class { constructor(of) { this.of = of; } }; p.g.navigator.clipboard.write = async list => { for (const x of list) got.push(Object.fromEntries(await Promise.all(Object.entries(x.of).map(async ([k, b]) => [k, b.type === k && await b.text()])))); };
    await p.press('[data-pb-copy=text]'); await p.settle();
    const html = got.length === 1 && got[0]['text/html']; must(html && got[0]['text/plain'] === text && p.copied.length === 1, 'copied', got);
    must(/<h2 style="[^"]*font-weight:bold">Part &lt;one&gt;<\/h2>/.test(html) && html.includes('<b>here</b>') && /<ul>.*one.*two.*<\/ul>/s.test(html) && html.includes('<a href="https://example.invalid/a"') && html.includes('（图 2：of it）</p>'), 'its headings and lists', html);
    must(!/<img|x-show|<one|\ue210/.test(html), 'what is not to go with it', html);
    await p.press('[data-pb-copy=title]'); must(p.copied[1] === 'T', 'copied', p.copied);
    const x = await open('x', { text: 'One\n---\nTwo https://example.invalid/b' });
    await x.press('[data-pb-ready]'); await x.through();
    must(x.page.body.querySelectorAll('.pb-thread .pb-paper').length === 2, 'drawn', x.html());
    await x.press('[data-pb-copy=text][data-pb-n="1"]'); must(same(x.copied, ['Two https://example.invalid/b']), 'copied', x.copied);
  },
  async 'a platform whose file has a fault since sends nobody anywhere'() {
    const p = await open('mine', { title: 'T' });
    await p.press('[data-pb-ready]'); await p.through(); must(p.at('[data-pb-fill]'), 'cannot be handed over', p.html());
    deck({ spoil: 'mine' }); await p.go('#/publish'); await p.through();
    must(!p.at('[data-pb-fill]') && !p.at('.pb-fillwhat') && p.at('[data-pb-back]') && p.need('[data-pb-ver]').textContent.includes('这个平台的文件现在用不了'), 'drawn', p.html());
  },
};

// ---------- in any order ----------
// Turns taken at random, the same for the same seed: the person types, ticks files, leaves a field, presses what can be
// pressed; a request reaches the deck, its answer the page, or either is lost; a session or another window changes the
// version, its piece, the account or the agent that fills. After each: what was typed is kept, or still in the page, or was
// let go of by the person's own press; nobody's words are written over before the page showed them; what is made final,
// taken back, dropped or handed over is what stood on the page as that was pressed: the words, the link, the files in
// their order, and beside 「让会话去填」 the agent and the account.
function dice(seed) { let a = seed >>> 0; const n = () => { a = (a + 0x6d2b79f5) | 0; let t = Math.imul(a ^ (a >>> 15), 1 | a); t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t; return ((t ^ (t >>> 14)) >>> 0) / 4294967296; }; return { n, of: list => list[Math.floor(n() * list.length)] }; }
let words = 0;
const word = who => `${who}${++words}.`;
async function anyOrder(seed) {
  const d = dice(seed), tally = {};
  story = [`seed ${seed}`];
  // (one with a link, or one with files; `typed`: what was typed, until it is kept, or let go of by the person; `kept`: what
  // of it was kept, its answer lost, so that the page may still have it as not saved; `others`: what others wrote)
  const platform = d.of(['hn', 'xiaohongshu']), files = platform === 'hn' ? [] : ['one', 'two', 'three'].map((n, i) => deck({ file: [`f-000000a${i}`, n + '.png'] })), some = () => files.filter(() => d.n() < .6);
  const p = await open(platform, { ...(d.n() < .5 ? { title: word('first'), text: word('first') } : {}), files: some() }, files), typed = {}, kept = {}, others = new Set();
  const write = (who, f) => { const text = word(who); others.add(text); return { [f]: text }; };
  const count = k => { tally[k] = (tally[k] || 0) + 1; };
  const reads = () => p.reads();
  // (which version of each picture is drawn: the address it is read from says it; and the one opened large, and the one to be
  // downloaded, are the same)
  const read = at => { const q = new URLSearchParams(at.split('?')[1]); return [q.get('item'), q.get('v')]; };
  const which = () => {
    const all = sel => p.page.body.querySelectorAll('[data-pb-ver] ' + sel);
    if (!p.at('[data-pb-ver] .pb-look')) return all('.pb-file').filter(l => l.querySelector('input').checked).map(l => read(l.querySelector('img').getAttribute('src'))).sort();
    const drawn = all('[data-pb-shot] img').map(x => read(x.getAttribute('src'))).sort(), large = all('[data-pb-shot]').map(x => x.dataset.pbShot.split(':').map(decodeURIComponent).slice(2)).sort(), to = all('a.dl').map(a => a.getAttribute('href'));
    must(same(drawn, large) && (!to.length || same(to.map(read).sort(), drawn)) && to.every(h => new URLSearchParams(h.split('?')[1]).get('is') === read(h)[1]), 'another is opened, or downloaded, than is shown:', drawn, large, to);
    return drawn;
  };
  const as_now = v => v.files.map(id => [id, deck({ which: id })]).sort();
  // (what stands on the page now: what is about to be acted on)
  const stands = () => ({ title: p.says('title'), text: p.says('text'), link: p.says('link'), files: p.files(), which: which(), who: (p.at('.pb-fillwhat .who') || { textContent: '' }).textContent });
  const named = v => v.files.map(id => files.indexOf(id)).map(i => ['one.png', 'two.png', 'three.png'][i]);
  const says = v => ({ title: v.title, text: v.text, files: named(v) });
  const see = () => {
    const ed = p.PB.edit[p.vid] || {};
    // (files ticked as another had ticked them by then: no change of the person's any more)
    if (typed.files && !ed.files && same(p.files(), named(typed))) delete typed.files;
    for (const [f, x] of Object.entries(typed)) must(same(ed[f], x), `typed into ${f} and gone:`, x, ed, row(p.vid));
    if (p.PB.going[p.vid]) must(p.page.body.querySelectorAll('[data-pb-ver] [data-pb-f]').every(x => x.readOnly) && p.page.body.querySelectorAll('[data-pb-file]').every(x => x.disabled), 'it takes words while it waits', p.html());
  };
  const reach = w => {
    if ('came' in w) return;
    const was = row(p.vid), r = p.arrive(w), now = row(p.vid);
    story.push(`the deck gets ${JSON.stringify(w.act || w.get)}: ${w.act ? JSON.stringify([r.ok, r.msg, r.at]) : 'read'}`);
    if (!w.act || !r.ok) return;
    if (w.act.do === 'version_set') for (const f of fields(w.act)) {
      if (same(typed[f], w.act[f])) delete typed[f];
      if (others.has(was[f]) && was[f] !== w.act[f]) must(p.stood.slice(0, w.seen).some(h => h.includes(was[f])), `${f} written over before it was shown:`, was[f], w.act);
    }
    const s = w.shown || {}, shown = { title: s.title, text: s.text, files: s.files };
    if (w.act.do === 'version_ready') { count('final'); must(same(shown, says(now)) && s.link === (platform === 'hn' ? deck({ piece: p.piece }).link : ''), 'made final is not what was shown:', s, now, deck({ piece: p.piece })); must(same(s.which, as_now(now)), 'made final with other pictures than were shown:', s.which, as_now(now)); }
    if (w.act.do === 'version_back') { count('taken back'); must(same(shown, says(was)), 'taken back is not what was shown:', s, was); }
    if (w.act.do === 'version_drop') {
      count('dropped');
      for (const f of ['title', 'text', 'files']) if (!(f in typed)) must(same(shown[f], says(was)[f]), `dropped is not what was shown (${f}):`, s, was);
      for (const f of Object.keys(typed)) delete typed[f];
    }
    if (w.act.do === 'version_fill') {
      count('handed over'); must(same(s.which, as_now(now)), 'handed over with other pictures than were shown:', s.which, as_now(now));
      const h = deck({ handed: 1 }), told = `[post begins`, at = h.prompt.indexOf(told), said = (h.prompt.match(/posts there as: (.*?)\. If the page/) || [])[1] || '';
      for (const x of [s.title, s.text, s.link]) if (x) must(h.prompt.indexOf(x, at) > 0, 'handed over without', x, h.prompt);
      must(same((h.prompt.match(/^- \w+\.png/gm) || []).map(x => x.slice(2)), s.files), 'handed over with other files', s.files, h.prompt);
      must(said ? s.who.includes(`账号是 ${said}；`) : s.who.includes('账号没有写'), 'handed over for another account', said, s.who);
      must(s.who.startsWith(h.agent === 'codex' ? '由 Codex 来填' : h.how.model ? `由 Claude Code（${h.how.model}）来填` : '由 Claude Code 来填'), 'handed to another agent', h.agent, h.how, s.who);
    }
  };
  const land = w => p.land(w);
  let shown = null;
  const mark = () => { for (const w of p.acts()) if (w.act.do !== 'version_set' && !w.shown) w.shown = shown; };
  for (let i = 0; i < 40; i++) {
    const n = d.n(), open = [...p.page.body.querySelectorAll('[data-pb-ver] [data-pb-f]')].filter(x => !x.readOnly && x.dataset.pbF in { title: 1, text: 1 });
    if (n < .3 && open.length) {
      const el = d.of(open), text = word('typed'); story.push(`types ${text} into ${el.dataset.pbF}`);
      typed[el.dataset.pbF] = text; await p.type(el, text); count('typed');
    } else if (n < .33) { story.push('leaves the field'); await p.leave(); }
    else if (n < .4) {
      const boxes = p.page.body.querySelectorAll('[data-pb-file]').filter(x => !x.disabled); if (!boxes.length) continue;
      // (what it is to be: without it, or with it last, whatever the page makes of it)
      const el = d.of(boxes), name = ['one.png', 'two.png', 'three.png'][files.indexOf(el.dataset.pbFile)], want = [...p.files().filter(x => x !== name), ...(el.checked ? [] : [name])];
      story.push(`${el.checked ? 'unticks' : 'ticks'} ${name}`); count('ticked'); p.page.tick(el); await p.settle();
      typed.files = want.map(x => files[['one.png', 'two.png', 'three.png'].indexOf(x)]);
      // (made final or dropped elsewhere, and drawn so with this very tick: it is said beside what is final, or in its place)
      const beside = !p.at('[data-pb-save]') && same((p.PB.edit[p.vid] || {}).files, typed.files) && p.need('.pb-clash').textContent;
      must(beside ? want.every(x => beside.includes(x)) : same(p.files(), want), 'the files are shown in another order', p.files(), want, p.html());
      // (put back as the version was: no change of the person's)
      if (!(p.PB.edit[p.vid] || {}).files) { must(same(typed.files, p.PB.drawn[p.vid].files), 'let go of', typed.files, p.PB.drawn[p.vid]); delete typed.files; }
    }
    else if (n < .56) {
      const all = p.page.body.querySelectorAll('[data-pb-save], [data-pb-ready], [data-pb-back], [data-pb-mine], [data-pb-theirs], [data-pb-forget], [data-pb-fill], [data-pb-drop], [data-pb-copy], [data-pb-way]:not(.on)').filter(x => !x.disabled && !('pbDrop' in x.dataset && d.n() < .8) && !('pbWay' in x.dataset && x.dataset.pbWay === 'look' && d.n() < .8));
      if (!all.length) continue;
      // (oftener what is seldom there to be pressed)
      const el = d.of(all.flatMap(x => Array(['pbFill', 'pbForget', 'pbBack'].some(k => k in x.dataset) ? 5 : 1).fill(x))), what = Object.keys(el.dataset).find(k => k !== 'pbV'); story.push(`presses ${what}`); count(what);
      if (/^pb(Ready|Back|Drop|Fill)$/.test(what) && !p.PB.going[p.vid]) shown = stands();
      const copied = what === 'pbCopy' && ('pbTyped' in el.dataset ? p.PB.edit[p.vid][el.dataset.pbCopy] : p.says(el.dataset.pbCopy)), before = what === 'pbWay' && [stands(), JSON.stringify(p.PB.drawn[p.vid])];
      // (these choose nothing while it is being made final or handed over)
      if (what === 'pbTheirs' && !p.PB.going[p.vid]) for (const f of el.dataset.pbTheirs.split(' ')) delete typed[f];
      if (what === 'pbForget' && !p.PB.going[p.vid]) for (const f of Object.keys(typed)) delete typed[f];
      // (now and then the press leaves the keyboard in the field, as a phone's browser may)
      if (d.n() < .15) { p.page.fire('click', el); await p.settle(); } else await p.press(el);
      if (what === 'pbCopy') must(p.copied[p.copied.length - 1] === copied, 'copied', p.copied, copied);
      // (as it will look, and as it is changed: the same words and the same files, what is typed and not kept too; but where
      // what was read meanwhile is drawn with this very press)
      if (before && p.at('.pb-way') && JSON.stringify(p.PB.drawn[p.vid]) === before[1]) must(p.need('.pb-way .on').dataset.pbWay === el.dataset.pbWay && same(stands(), before[0]), 'shown the other way with other words', before[0], stands());
    } else if (n < .86) {
      if (!p.wire.length) continue;
      const w = d.of(p.wire), lost = d.n() < .08; reach(w);
      if (lost) { story.push('its answer is lost'); count('lost'); if (w.act && w.act.do === 'version_set' && w.came.ok) for (const f of fields(w.act)) kept[f] = w.act[f]; await p.lose(w); }
      else if (d.n() < .8) { story.push(`the page gets the answer to ${w.act ? w.act.do : 'its reading'}`); await land(w); }
    } else if (n < .95) {
      const v = row(p.vid), k = d.n(); if (!v) continue;
      if (files.length && d.n() < .2) { const id = d.of(files); deck({ again: id }); story.push(`elsewhere: ${id} is given again`); count('given again'); continue; }
      const ask = k < .3 ? { session: ['bot', 'version', { piece: p.piece, to: platform, title: v.title || 'x', text: v.text, ...write('bot', d.of(['title', 'text'])) }] }
        : { act: k < .6 ? { do: 'version_set', id: p.vid, ...write('else', d.of(['title', 'text'])) } : k < .66 ? { do: 'version_set', id: p.vid, files: some().reverse() }
          : k < .72 ? { do: 'piece_set', id: p.piece, files: some() } : k < .78 ? { do: 'piece_set', id: p.piece, link: `https://example.invalid/${word('else')}` }
          : k < .82 ? { do: 'account_set', platform, account: d.of(['', word('@')]) } : k < .86 ? { do: 'fill_set', agent: d.of(['claude', 'codex']), model: d.of(['', 'opus']) }
          : { do: k < .93 ? 'version_ready' : k < .98 ? 'version_back' : 'version_drop', id: p.vid, ...shownThere(v) } };
      const r = deck(ask); story.push(`elsewhere: ${JSON.stringify(ask)}: ${JSON.stringify(r.ok ?? r)}`); if (r.ok || r[0] === 0) count('elsewhere');
    } else { story.push('the page reads again'); await reads(); }
    mark(); see();
  }
  // then quiet: everything arrives, nothing is left waiting, and the page shows what the deck has
  story.push('then quiet');
  const all = async () => { while (p.wire.length) { mark(); const w = p.wire[0]; reach(w); await land(w); } };
  const calm = async () => { await p.leave(); await all(); await reads(); await all(); see(); };
  await calm();
  must(same([p.PB.turn, p.PB.going, p.PB.busy, p.PB.kept], [{}, {}, false, {}]), 'something is left waiting', p.PB.turn, p.PB.going, p.PB.busy, p.PB.kept);
  const inField = text => p.page.body.querySelectorAll('[data-pb-ver] [data-pb-f]').some(x => x.value === text);
  for (const [f, x] of Object.entries(typed)) must(f === 'files' ? same(p.files(), named({ files: x })) || x.every(id => p.need('.pb-clash').textContent.includes(named({ files: [id] })[0])) : p.html().includes(x) || inField(x), 'typed, and not to be seen:', f, x, p.html());
  let v = row(p.vid);
  if (v && v.state === 'draft') {
    if (!p.at('[data-pb-ver]')) await p.press(`[data-pb-cell="${p.vid}"]`);
    const { title, text, files: ticked } = stands(), want = { title, text, files: ticked }, is = { ...says(v), ...typed, ...(typed.files ? { files: named(typed) } : {}) };
    for (const f of ['title', 'text', 'files']) must(same(want[f], is[f]) || (!(f in typed) && same(want[f], f === 'files' && kept.files ? named(kept) : kept[f])), `${f} is not drawn as it is`, want[f], v, typed, kept);
    if (p.at('[data-pb-mine]')) await p.press('[data-pb-mine]');
    const save = p.at('[data-pb-save]'); must(save || same(p.PB.edit, {}), 'cannot be saved', p.PB.edit, p.html());
    if (save) await p.press(save); await calm();
    v = row(p.vid);
    must(same(says(v), want) && same(p.PB.edit, {}), 'could not be saved', want, v, p.PB.edit, p.said);
  }
  gone(p);
  return tally;
}
// (a title typed to and fro between a few words, so that what is typed is at times what it said before, while the one
// between is on its way and another writes the text beside it: what the deck ends with is what was typed last, and what is
// made final is what the field said)
async function toAndFro(seed) {
  const d = dice(seed), save = '[data-pb-save]', title = '[data-pb-ver] [data-pb-f=title]';
  story = [`to and fro, seed ${seed}`];
  const p = await open('hn', { title: 'one', text: 'text' });
  const reads = async () => { p.PB.at = 0; p.g.document.hidden = false; await p.tick(); p.g.document.hidden = true; };
  let want = 'one', shown = '';
  for (let i = 0; i < 36; i++) {
    const n = d.n(), can = sel => p.at(sel) && !p.at(sel).disabled;
    if (n < .27) { if (!p.at(title) || p.need(title).readOnly) continue; want = d.of(['one', 'two', 'three']); story.push(`types ${want}`); await p.type(title, want); }
    else if (n < .36) { story.push('leaves'); await p.leave(); }
    else if (n < .48) { if (!can(save)) continue; story.push('saves'); await p.press(save); }
    else if (n < .54) { if (!can('[data-pb-ready]')) continue; story.push('makes it final'); shown = p.says('title'); await p.press('[data-pb-ready]'); }
    else if (n < .58) { if (!can('[data-pb-back]')) continue; story.push('takes it back'); await p.press('[data-pb-back]'); }
    else if (n < .65) { story.push('elsewhere, the text'); done({ do: 'version_set', id: p.vid, text: word('else') }); }
    else if (n < .72) { story.push('the page reads again'); await reads(); }
    else if (p.wire.length) {
      const w = d.of(p.wire), due = !('came' in w) && w.act && w.act.do === 'version_ready'; p.arrive(w); story.push(`the deck gets ${JSON.stringify(w.act || w.get)}`);
      if (due && w.came.ok) must(row(p.vid).title === shown, 'made final is not what the field said', row(p.vid), shown);
      if (d.n() < .75) { story.push('and the page its answer'); await p.land(w); }
    }
    must(p.says('title') === want, 'the page says another', p.says('title'), want);
  }
  await p.leave(); await p.through(); await reads(); await p.through();
  if (p.at('[data-pb-back]')) { await p.press('[data-pb-back]'); await p.through(); }
  must(p.need(title).value === want, 'not what was typed last', p.need(title).value, want, row(p.vid));
  await p.press(save); await p.through(); await reads(); await p.through();
  must(row(p.vid).title === want && same([p.PB.edit, p.PB.kept, p.PB.turn], [{}, {}, {}]), 'kept is not what was typed last', row(p.vid), want, p.PB.edit, p.PB.kept, p.said);
  gone(p);
}
// (a piece's form and a new one's: typed into, folded, sent, let go of, while the piece is changed elsewhere and answers are
// lost. What was typed is in its field, or kept, until the person lets go of it; nobody's words are written over before
// they were shown; and only what was typed is sent)
async function formsInAnyOrder(seed) {
  const d = dice(seed), others = new Set();
  story = [`forms, seed ${seed}`];
  const p = await open('hn', { title: 'T' }), head = `[data-pb-open="${p.piece}"]`, piece = () => deck({ piece: p.piece });
  // (of each form: what was typed and is not kept yet, and every field typed into since it was opened)
  const typed = { [p.piece]: {}, '': {} }, ever = { [p.piece]: new Set(), '': new Set() }, form = id => p.at(`[data-pb-form="${id}"]`);
  const let_go = id => { typed[id] = {}; ever[id] = new Set(); };
  const open_form = async id => { await p.press(id ? `[data-pb-editp="${id}"]` : '[data-pb-new]'); if (!id && d.n() < .7) { p.page.choose(p.need('#pbForm [name=matter]'), input.matter); await p.settle(); } };
  const reach = w => {
    if ('came' in w) return;
    const was = piece(), r = p.arrive(w);
    story.push(`the deck gets ${JSON.stringify(w.act || w.get)}: ${w.act ? JSON.stringify([r.ok, r.msg]) : 'read'}`);
    if (!w.act || !r.ok) return;
    const id = w.act.do === 'piece_set' ? p.piece : '';
    if (id) for (const f of fields(w.act)) {
      must(ever[id].has(f), 'sent, and not typed:', f, w.act);
      if (others.has(was[f]) && was[f] !== w.act[f]) must(p.stood.slice(0, w.seen).some(h => h.includes(was[f])), `${f} written over before it was shown:`, was[f], w.act);
    }
    for (const f of Object.keys(typed[id])) { must(w.act[f] === typed[id][f], 'sent without', f, typed[id][f], w.act); delete typed[id][f]; }
  };
  const land = async w => { const id = w.act && w.came.ok ? (w.act.do === 'piece_set' ? p.piece : '') : null; await p.land(w); if (id !== null) { must(!p.PB.forms[id], 'the form stays', p.html()); let_go(id); } };
  const see = () => { for (const [id, t] of Object.entries(typed)) for (const [f, x] of Object.entries(t)) must((p.PB.forms[id] || {})[f] === x && (!form(id) || form(id).querySelector(`[name=${f}]`).value === x), `typed into ${f} and gone:`, id, x, p.PB.forms, p.html()); };
  await p.press(head);
  for (let i = 0; i < 40; i++) {
    const n = d.n(), forms = [p.piece, ''].filter(id => form(id) && form(id).getAttribute('inert') === null), id = forms.length ? d.of(forms) : null;
    if (n < .24) { if (id === null) continue; const f = d.of(['title', 'say']), x = word('typed'); story.push(`types ${x} into ${f} of ${id || 'a new one'}`); typed[id][f] = x; ever[id].add(f); await p.type(form(id).querySelector(`[name=${f}]`), x); }
    else if (n < .28) { story.push('leaves'); await p.leave(); }
    else if (n < .33) { story.push('folds, or unfolds'); await p.press(head); }
    else if (n < .42) { const can = [p.piece, ''].filter(id => { const b = p.at(id ? `[data-pb-editp="${id}"]` : '[data-pb-new]'); return b && !b.disabled; }); if (!can.length) continue; const one = d.of(can); story.push(`opens the form of ${one || 'a new one'}`); await open_form(one); }
    else if (n < .52) { if (id === null) continue; story.push(`sends ${id || 'the new one'}`); if (d.n() < .5) await p.press(form(id).querySelector('[type=submit]')); else { const f = form(id).querySelector('[name=title]'); f.focus(); p.page.enter(f); await p.settle(); } if (!p.PB.forms[id]) let_go(id); }
    else if (n < .55) { if (id === null) continue; story.push(`lets go of ${id || 'the new one'}`); await p.press(form(id).querySelector('[data-pb-cancel]')); let_go(id); }
    else if (n < .8) { if (!p.wire.length) continue; const w = d.of(p.wire); reach(w); const k = d.n(); if (k < .1) { story.push('its answer is lost'); await p.lose(w); } else if (k < .8) { story.push('the page gets its answer'); await land(w); } }
    else if (n < .92) { const f = d.of(['title', 'say']), x = word('else'); others.add(x); story.push(`elsewhere, ${f}: ${x}`); done({ do: 'piece_set', id: p.piece, [f]: x }); }
    else { story.push('the page reads again'); await p.reads(); }
    see();
  }
  story.push('then quiet');
  const all = async () => { while (p.wire.length) { const w = p.wire[0]; reach(w); await land(w); } };
  // (a form that was refused has the keyboard again, and nothing is drawn over a field that is typed into)
  await p.leave(); await all(); await p.leave(); await p.reads(); await all(); see();
  if (!Object.keys(typed[p.piece]).length) return;
  if (!form(p.piece)) await p.press(head);
  // (what is kept is what its fields say. They may say more than was typed and not kept: what was kept once, its answer
  // lost, and changed by another since, is still there, with the other's under it)
  const says = f => form(p.piece).querySelector(`[name=${f}]`).value, want = { title: says('title'), say: says('say') };
  await p.press(form(p.piece).querySelector('[type=submit]')); await all();
  must(same([piece().title, piece().say], [want.title, want.say]) && !form(p.piece), 'could not be saved', piece(), want, p.html());
}
// (the same for an account and for which agent fills: what the deck ends with is what was typed last)
async function settingsInAnyOrder(seed) {
  const d = dice(seed);
  story = [`settings, seed ${seed}`];
  const p = new Sat('#/publish/platforms'); await p.through();
  const want = { account: deck({ account: 'x' }), ...deck({ fill: 1 }) }, acct = '[data-pb-acctform=x] [name=account]', form = '#pbFillForm ';
  for (let i = 0; i < 30; i++) {
    const n = d.n();
    if (n < .2) { want.account = d.of(['', '@one', '@two', word('@')]); story.push(`account ${want.account}`); await p.type(acct, want.account); }
    else if (n < .28 && p.page.active.name) { story.push('enter'); p.page.enter(p.page.active); await p.settle(); }
    else if (n < .36) { story.push('leaves'); await p.leave(); }
    else if (n < .48) { want.agent = d.of(['claude', 'codex']); if (p.need(form + '[name=agent]').value === want.agent) continue; story.push(`agent ${want.agent}`); p.page.choose(p.need(form + '[name=agent]'), want.agent); await p.settle(); }
    else if (n < .58 && !p.need(form + '[name=model]').hidden) { want.model = d.of(['opus', 'sonnet', 'haiku']); story.push(`model ${want.model}`); await p.type(form + '[name=model]', want.model); }
    else if (n < .62) { story.push('goes to and fro'); await p.go('#/publish'); await p.go('#/publish/platforms'); }
    else if (p.wire.length) { const w = d.of(p.wire); p.arrive(w); story.push(`the deck gets ${JSON.stringify(w.act || w.get)}`); if (d.n() < .75) { story.push('and the page its answer'); await p.land(w); } }
  }
  await p.leave(); await p.through(); await p.go('#/publish/platforms'); await p.through();
  const has = { account: deck({ account: 'x' }), ...deck({ fill: 1 }) };
  must(has.account === want.account && has.agent === want.agent && (has.model || '') === (want.model || ''), 'kept is not what was typed last', has, want, p.sent);
  must(p.need(acct).value === has.account && p.need(form + '[name=agent]').value === has.agent && p.need(form + '[name=model]').value === (has.model || ''), 'drawn is not what is kept', has, p.html());
}

(async () => {
  const went = [];
  // (a deck of its own for each: one that goes wrong goes wrong alone too, by its name or its seed)
  for (const [name, run] of Object.entries(CASES)) { deck({ fresh: 1 }); story = [name]; await run(); went.push(name); }
  const tally = {};
  for (let i = 0; i < input.runs; i++) {
    deck({ fresh: 1 });
    for (const [k, n] of Object.entries(await anyOrder(input.seed + i))) tally[k] = (tally[k] || 0) + n;
    await toAndFro(input.seed + i);
    await formsInAnyOrder(input.seed + i);
    await settingsInAnyOrder(input.seed + i);
  }
  tell({ done: went, tally });
})().catch(e => { process.stderr.write((e && e.stack) || String(e)); process.exit(1); });
