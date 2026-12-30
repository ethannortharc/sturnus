// The page's Markdown (web/md.js: `md`), run by node for tests/markdown.rs.
//
// stdin: {"root": the repository, "texts": [a text, …], "slow": {name: [a piece, how many times, what follows], …},
//         "lists": how many made-up texts of lists and code to read}
// stdout: {"html": [what `md` makes of each text], "slow": {name: milliseconds}, "lists": [those of which `mdCoded` has
//         another line in code than the blocks have, …]}

const fs = require('fs');
const input = JSON.parse(fs.readFileSync(0, 'utf8'));
const own = fs.readFileSync(input.root + '/web/app.js', 'utf8').split('\n').find(l => l.startsWith('const esc = '));
// (the whole of the file, with the page's own `esc` and the names of the directives a test gives: nothing else is there for it)
const { md, mdCoded } = new Function('dirs', `'use strict';\n${own}\nconst shKnows = (by, name) => by === 'dir' && dirs.includes(name);\n${fs.readFileSync(input.root + '/web/md.js', 'utf8')}\nreturn { md, mdCoded };`)(input.dirs || []);
const slow = {};
for (const [name, [piece, times, then]] of Object.entries(input.slow)) {
  const text = piece.repeat(times) + then, t0 = process.hrtime.bigint();
  for (const file of [false, true]) md(text, file);
  slow[name] = Number(process.hrtime.bigint() - t0) / 1e6;
}
// (lines of words, of items and of marks of code, far in and less far, some of them closed: each word is one of its own)
const lists = [];
let seed = 7;
const some = all => { seed = (seed * 1103515245 + 12345) & 0x7fffffff; return all[(seed >> 8) % all.length]; };
for (let k = 0; k < (input.lists || 0); k++) {
  const lines = Array.from({ length: some([3, 4, 5, 6, 7, 8, 9]) }, (_, i) => {
    const what = some('  wwwwwwiiiiccccb'), at = some(['', '', '', ' ', '  ', '  ', '    ']), item = some(['- ', '- ', '* ', '1. ', '12. ', '- [ ] ']), code = some(['```', '```sh', '```', '~~~', '````']);
    return what === ' ' ? '' : what === 'c' ? at + code : at + (what === 'w' ? '' : item) + (what === 'b' ? code : `w${i}w`);
  });
  const code = [...md(lines.join('\n')).matchAll(/<pre><code>([\s\S]*?)<\/code><\/pre>/g)].map(m => m[1]).join('\n'), coded = mdCoded(lines);
  if (lines.map((l, i) => [coded(i), (/w\dw/.exec(l) || [])[0]]).some(([is, word]) => word && is !== code.includes(word))) lists.push(lines.join('\n'));
}
process.stdout.write(JSON.stringify({ html: input.texts.map(t => md(t, input.file)), slow, lists }));
