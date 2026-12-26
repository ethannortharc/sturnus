// The page's Markdown (web/app.js: `md`), run by node for tests/markdown.rs.
//
// stdin: {"root": the repository, "texts": [a text, …], "slow": {name: [a piece, how many times, what follows], …}}
// stdout: {"html": [what `md` makes of each text], "slow": {name: milliseconds}}

const fs = require('fs');
const input = JSON.parse(fs.readFileSync(0, 'utf8'));
const lines = fs.readFileSync(input.root + '/web/app.js', 'utf8').split('\n');
const at = begins => {
  const i = lines.findIndex(l => l.startsWith(begins));
  if (i < 0) throw new Error('not found in the page: ' + begins);
  return i;
};
// (from the words above it to `md` itself, with the page's own `esc`: nothing else is there for it)
const md = new Function(`'use strict';\n${lines[at('const esc = ')]}\n${lines.slice(at('// Markdown, as agents write it'), at('function md(') + 1).join('\n')}\nreturn md;`)();
const slow = {};
for (const [name, [piece, times, then]] of Object.entries(input.slow)) {
  const text = piece.repeat(times) + then, t0 = process.hrtime.bigint();
  md(text);
  slow[name] = Number(process.hrtime.bigint() - t0) / 1e6;
}
process.stdout.write(JSON.stringify({ html: input.texts.map(t => md(t)), slow }));
