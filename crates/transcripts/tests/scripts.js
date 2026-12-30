// Runs the scripts it is given ({scripts: [...]}) as Codex runs them, in each of a few surroundings, and says which
// commands each of them called: one line a script, a list a surrounding.
const Script = Object.getPrototypeOf(async () => {}).constructor
process.on('unhandledRejection', () => {})
const names = ['tools', 'text', 'exit', 'id', 'o', 'x', 'y', 'l']
async function once(run, k) {
  const made = []
  const tools = {
    exec_command: async (a) => { made.push(a.cmd); return { exit_code: 0, output: '' } },
    write_stdin: async () => ({ exit_code: 0, output: '' }),
  }
  const exit = () => { throw Symbol('exit') }
  const o = k & 1 ? null : { go: (a) => a, a: 1 }
  try {
    await run(tools, () => {}, exit, (...a) => a[0], o, !!(k & 1), !!(k & 2), k & 4 ? [] : [1, 2])
  } catch (e) {
    if (e instanceof ReferenceError || e instanceof SyntaxError || e instanceof TypeError) throw e
  }
  // (what was not waited for)
  await new Promise((r) => setImmediate(r))
  return made
}
async function main() {
  let text = ''
  for await (const part of process.stdin) text += part
  for (const script of JSON.parse(text).scripts) {
    try {
      const run = new Script(...names, script), all = []
      for (let k = 0; k < 8; k++) all.push(await once(run, k))
      console.log(JSON.stringify({ made: all }))
    } catch (e) {
      console.log(JSON.stringify({ bad: String(e) }))
    }
  }
}
main()
