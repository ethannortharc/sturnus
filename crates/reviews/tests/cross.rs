//! The reports across the two programs. The Python's `Reviews` and the Rust's, each on its own copy of one record the
//! Python made, are given the same stand-in models (their answers from one table: reports, failures, answers that are
//! no JSON or broken JSON, a search plan and its finds), the same tasks and the same clock, and taken through the same
//! steps: what is due and written unasked, what the person asks for, a running day that falls behind, retries and
//! giving up, the week's look outside, a restart, tasks that break the writing. Everything asked of the models, every
//! page and command-line text and every state between the steps is compared as the JSON the Python writes of it, and
//! the rows left in the record byte for byte. Then the pieces (spans, the cutting of texts, a model's answer read and
//! tidied, JSON refused, the look's subjects and finds) over many inputs, against the Python's own.
//!
//! It runs `python3` on reference/kept.py and review.py, in a temporary folder, with HOME and the record pointed into
//! it.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex, MutexGuard};

use rusqlite::Connection;
use serde_json::{Map, Value, json};
use sturnus_reviews::py::{Row, dict, dumps, getuser, loads, mktime, shown};
use sturnus_reviews::*;
use sturnus_store::Book;

const SCRIPT: &str = r##"
import importlib.machinery, importlib.util, json, os, re, sys
from datetime import datetime


def load(name, path):
    loader = importlib.machinery.SourceFileLoader(name, path)
    module = importlib.util.module_from_spec(importlib.util.spec_from_loader(loader.name, loader))
    loader.exec_module(module)
    return module


K = load('kept', os.environ['KEPT'])
R = load('review', os.environ['REVIEW'])
mode = sys.argv[2]
PLAN_HEAD = '一位开发者想在每周的回顾里'


def T(y, m, d, h=12, mi=0, s=0):
    return datetime(y, m, d, h, mi, s).timestamp()


def shown(e):
    return f'{type(e).__name__}: {e}'


def fix(v):
    if isinstance(v, bool) or v is None:
        return v
    if isinstance(v, float) and (v != v or v in (float('inf'), float('-inf'))):
        return None
    if isinstance(v, int) and not (-2 ** 63 <= v < 2 ** 64):
        return float(v)
    if isinstance(v, str):
        return re.sub('[\ud800-\udfff]', '\ufffd', v)
    if isinstance(v, list):
        return [fix(x) for x in v]
    if isinstance(v, dict):
        return {fix(k): fix(x) for k, x in v.items()}
    return v


def tried(rv):
    return [[a, b, n, t] for (a, b), (n, t) in rv.tried.items()]


def errors(rv):
    return sorted([a, b, e] for (a, b), e in rv.errors.items())


def state(rv):
    return {'asked': [list(x) for x in rv.asked], 'wrote': sorted([list(k), sorted(list(x) for x in v)] for k, v in rv.wrote.items()),
            'busy': list(rv.busy) if rv.busy else None, 'errors': errors(rv), 'tried': tried(rv), 'left': rv.left, 'next': float(rv.next),
            'done': sorted([a, b, r] for (a, b), r in rv.done.items())}


def make(db):
    b = K.Book(db)
    w1 = b.space_add('garden 园', ['/r/garden'], at=1000)
    w2 = b.space_add('Orchard', ['/r/orchard'], at=1001)
    k1 = b.add('发布 0.9', '/r/garden/app', 'claude', w1, at=1100)
    k2 = b.add('', '/r/else/deep/x', 'codex', at=1101)
    k3 = b.add('Tidy the notes', '/r/orchard/notes/', 'cursor', w2, at=1102)
    k4 = b.add('', '/r/garden/pi', 'pi', at=1103)
    k5 = b.add('Gone 不在', '/', 'claude', at=1104)
    n = {}

    def say(kid, who, text, when, seg=1):
        n[(kid, seg)] = n.get((kid, seg), 0) + 1
        b.say(kid, seg, f'/t/{kid}-{seg}.jsonl', n[(kid, seg)], [{'who': who, 'text': text, 'at': when}])
    for i in range(70):  # (a day longer than a model is given: told shorter, then in fewer turns)
        say(k2, 'user', f'{i} ' + '词' * 900, T(2026, 11, 23, 9) + 120 * i)
        say(k2, 'assistant', f'答 {i} ' + '长' * 2000, T(2026, 11, 23, 9) + 120 * i + 60)
    say(k1, 'user', '发 0.9', T(2026, 11, 24, 10))
    say(k1, 'tool', 'Bash(ls)', T(2026, 11, 24, 10, 1))
    say(k1, 'assistant', '我先看看', T(2026, 11, 24, 10, 2))
    say(k1, 'assistant', '0.9 已发布。' + '细节' * 1500, T(2026, 11, 24, 10, 5))
    say(k1, 'user', '<task-notification>done</task-notification>', T(2026, 11, 24, 10, 6))
    say(k1, 'user', '[amail] mail for you', T(2026, 11, 24, 10, 7))
    say(k1, 'user', 'look\x1b[31m here\u2028now\x7f and\ttabs', T(2026, 11, 24, 11))
    say(k2, 'assistant', '昨晚的活做完了', T(2026, 11, 25, 2, 30))
    for i in range(8):
        say(k2, 'user', f'第 {i} 句', T(2026, 11, 26, 9, i))
    say(k2, 'assistant', 'ok', T(2026, 11, 26, 9, 30))
    say(k3, 'user', '<command-name>/clear</command-name>', T(2026, 11, 27, 9))
    say(k3, 'tool', 'Read(x)', T(2026, 11, 27, 10))
    say(k3, 'user', '整理笔记', T(2026, 11, 28, 9), seg=2)
    say(k4, 'user', 'pi 的事', T(2026, 11, 28, 9, 30))
    say(k4, 'assistant', 'done', T(2026, 11, 28, 9, 31))
    say(k1, 'user', '看看日志', T(2026, 11, 30, 9))
    say(k1, 'user', '今天的事', T(2026, 12, 1, 9))
    say(k3, 'assistant', '明天的事', T(2026, 12, 2, 9))
    say(k5, 'user', '去年的事', T(2025, 12, 30, 9))
    say(k5, 'user', '十月的事', T(2026, 10, 5, 9))
    say(k2, 'user', '十二月三号', T(2026, 12, 3, 5))


def run(db, table):
    b = K.Book(db)
    ids = [k['id'] for k in sorted(b.all(), key=lambda k: k['made'])]
    clock = [T(2026, 12, 1, 12)]
    asked, searched, count, tasks = [], [], {}, [table['tasks']]

    def answer_for(p, kind):
        k = 'found' if kind == 'search' else 'plan' if p.startswith(PLAN_HEAD) else p.split('（')[1].split('）')[0]
        n = count.get(k, 0)
        count[k] = n + 1
        got = table['answers'].get(k)
        x = got[min(n, len(got) - 1)] if got else None
        if x is None:
            return json.dumps(table['default'], ensure_ascii=False).replace('@label', k)
        if 'raise' in x:
            raise RuntimeError(x['raise'])
        if 'text' in x:
            return x['text']
        return json.dumps(x['json'], ensure_ascii=False)

    def ask(p):
        asked.append(p)
        return answer_for(p, 'ask')

    def search(p):
        searched.append(p)
        return answer_for(p, 'search')
    flows, own = R.flows_of(table['cfg'], 'zh'), table['own']
    rv = R.Reviews(b, ask, search, lambda a, b_: tasks[0], lambda: clock[0])
    obs = {}

    def mark(name):
        obs[name] = {'state': state(rv), 'asked': len(asked), 'searched': len(searched)}

    def text_of(v, lang):
        try:
            return R.text_of(v, lang)
        except Exception as e:
            return {'raised': shown(e)}

    def views(name):
        got = []
        for span, key in table['views']:
            try:
                v = rv.view(span, key)
                got.append({'view': v, 'zh': text_of(v, 'zh'), 'en': text_of(v, 'en')})
            except Exception as e:
                got.append({'raised': shown(e)})
        obs[name] = got
        obs[name + '_brief'] = [rv.brief(), rv.brief(False)]

    def loop(name, on=True, per_day=60):
        log = []
        for _ in range(80):
            if on:
                rv.next = 0
            ok = rv.step(on, True, flows, own, per_day)
            log.append([ok, len(asked), len(searched), errors(rv), rv.left, float(rv.next)])
            if not ok:
                break
        obs[name] = log
        mark(name + '_state')

    obs['flows'] = [dict(f) for f in flows]
    obs['active'] = sorted(rv.active())
    obs['has'] = [[s, k, rv.has(s, k)] for s, k in table['spans']]
    obs['need0'] = [[s, k, rv.need(s, k)] for s, k in table['spans'] if s != 'day']
    obs['due0'] = rv.due()
    mark('init')
    loop('loop1')
    views('views1')
    clock[0] += 601
    # (two unasked steps at once: the second waits for its turn)
    obs['paced'] = [rv.step(True, True, flows, own, 60), float(rv.next), rv.step(True, True, flows, own, 60), len(asked)]
    loop('loop2')
    clock[0] += 3 * 3600
    loop('loop3')
    rv.want('week', '2026-W49')
    loop('ask1', on=False)
    b.say(ids[0], 9, '/t/more.jsonl', 1, [{'who': 'user', 'text': '又说了一句', 'at': clock[0] - 5}, {'who': 'assistant', 'text': '好', 'at': clock[0] - 4}])
    clock[0] += 60
    rv.open('week', '2026-W49')
    mark('open1')
    clock[0] += R.AGAIN
    rv.open('week', '2026-W49')
    mark('open2')
    loop('ask2', on=False)
    views('views2')
    clock[0] += 8 * 86400
    loop('loop4')
    rv.want('week', '2026-W48', 'look')
    rv.want('week', '2026-W48', 'anew')
    rv.want('month', '2026-11', 'anew')
    rv.want('day', '2026-11-26', '')
    loop('ask3', on=False)
    views('views3')
    # (a later week, with something said in it: its look is told the subjects already given)
    b.say(ids[1], 9, '/t/w50.jsonl', 1, [{'who': 'user', 'text': '第五十周', 'at': T(2026, 12, 8, 10)}])
    clock[0] += 61
    rv.want('week', '2026-W50', 'look')
    loop('ask4', on=False)
    views('views3b')
    rv.search = None
    obs['no_search'] = [rv.outside('2026-W49', flows, own), errors(rv), rv.due()]
    again = R.Reviews(b, ask, None, lambda a, b_: tasks[0], lambda: clock[0])
    obs['again'] = [state(again), again.due()]
    for i, bad in enumerate(table['bad_tasks']):
        tasks[0] = bad
        obs[f'bad_tasks{i}'] = [rv.write('day', '2026-11-24', anew=True), errors(rv)]
    tasks[0] = table['tasks']
    clock[0] += 30 * 86400
    loop('loop5', per_day=3)
    views('views4')
    obs['prompts'] = asked
    obs['searches'] = searched
    return obs


def answer(s):
    """fixed in 0.45.1: the answer is the first whole object with a key that begins at one of the first 64 braces of
    the stretch (the Python's own raw_decode there), what follows it let go. A brace no key follows belongs to the
    words; an empty object is passed over, and is the answer when there is nothing else; an object a key follows that
    cannot be read is the answer, broken, and is refused with its own error. What has no stretch, the Python refuses
    in its own words."""
    m = re.search(r'\{.*\}', s, re.S)
    if not m:
        return R.answer(s)
    doc, dec, kept, at = m.group(0), json.JSONDecoder(), None, 0
    for _ in range(64):
        i = doc.find('{', at)
        if i < 0:
            break
        part = doc[i:]
        try:
            v, end = dec.raw_decode(part)
        except json.JSONDecodeError as e:
            if part[1:].lstrip(' \t\n\r').startswith('"'):
                raise
            if kept is None:
                kept = (False, e)
            at = i + 1
            continue
        if isinstance(v, dict) and v:
            return v
        if kept is None or not kept[0]:
            kept = (True, v)
        at = i + max(end, 1)
    if kept[0]:
        return kept[1]
    raise kept[1]


def tidy(r, tags):
    """fixed in 0.45.1: a work entry's state that is a list or a dict is read as none (the Python's own tidy, given none)."""
    if isinstance(r, dict) and isinstance(r.get('work'), list):
        r = {**r, 'work': [{**x, 'state': None} if isinstance(x, dict) and isinstance(x.get('state'), (list, dict)) else x for x in r['work']]}
    return R.tidy(r, tags)


def tidy_finds(r, n):
    """fixed in 0.45.1: a find numbered in digits int() cannot read is passed over (the Python's own tidy_finds, without it)."""
    def unreadable(x):
        t = str(x.get('n')).strip()
        if not t.isdigit():
            return False
        try:
            int(t)
            return False
        except ValueError:
            return True
    if isinstance(r, dict) and isinstance(r.get('finds'), list):
        r = {**r, 'finds': [x for x in r['finds'] if not (isinstance(x, dict) and unreadable(x))]}
    return R.tidy_finds(r, n)


def pieces(c):
    out = {}

    def tryit(f):
        try:
            return ['ok', fix(f())]
        except Exception as e:
            return ['err', shown(e)]
    out['days'] = [tryit(lambda: [d.isoformat() for d in R.days(s, k)] if R.days(s, k) else None) for s, k in c['keys']]
    out['bounds'] = [tryit(lambda: list(R.bounds(s, k))) for s, k in c['keys']]
    out['label'] = [tryit(lambda: R.label(s, k)) for s, k in c['keys']]
    out['step'] = [tryit(lambda: [R.step(s, k, -1), R.step(s, k, 1)]) for s, k in c['keys']]
    out['parts'] = [tryit(lambda: [list(x) for x in R.parts(s, k)]) for s, k in c['keys']]
    out['key_at'] = [[R.key_at(s, t) for s in R.SPANS] for t in c['times']]
    out['one'] = [R.one(x, n) for x, n in c['one']]
    out['ends'] = [R.ends(x, n) for x, n in c['ends']]
    out['turns'] = [R.turns(rows) for rows in c['turns']]
    out['tell'] = [[R.tell([(t, s) for t, s in ss], a, b_, cap) for a, b_, cap in c['tell_args']] for ss in c['sessions']]
    out['fit'] = [[R.fit([(t, s) for t, s in ss], room) for room in c['rooms']] for ss in c['sessions']]
    out['answer'] = []
    for s in c['answers']:
        got = tryit(lambda: answer(s))
        if got[0] == 'ok':
            got.append(tryit(lambda: tidy(answer(s), c['tags'])))
        out['answer'].append(got)
    out['loads'] = [tryit(lambda: json.loads(s)) for s in c['loads']]
    out['tidy'] = [tryit(lambda: tidy(r, c['tags'])) for r in c['tidy']]
    out['tell_body'] = [[tryit(lambda: R.tell_body(b, n=n)) for n in (240, 80, 1)] for b in c['bodies']]
    out['text_of'] = [[tryit(lambda: R.text_of(v, lang)) for lang in ('zh', 'en')] for v in c['views']]
    out['flows_of'] = [[R.flows_of(cfg, lang) for lang in ('zh', 'en')] for cfg in c['cfgs']]
    out['own_words'] = [R.own_words(names) for names in c['names']]
    out['named'] = [R.named(t, own) for t, own in c['named']]
    out['tidy_topics'] = [R.tidy_topics(r, flows, own, cap) for r, flows, own, cap in c['topics']]
    out['tidy_finds'] = [tryit(lambda: sorted(tidy_finds(r, n).items())) for r, n in c['finds']]
    tb = K.Book(os.path.join(os.path.dirname(sys.argv[-1]), 'tried-py.db'))

    def tried_of(saved):
        tb.meta('review_tried', saved)
        return tried(R.Reviews(tb, None, clock=lambda: c['tried_now']))
    out['tried'] = [tryit(lambda: tried_of(saved)) for saved in c['tried']]
    out['templates'] = [R.DAY, R.PARTS, R.LOOK_PLAN, R.LOOK_RUN, R.FLOWS, sorted(R.PLAIN), list(R.HARNESS), R.STATE, R.TASK, R.WHAT, R.LISTS, R.SPANS, R.KEY]
    return out


if mode == 'make':
    make(sys.argv[3])
    obs = {}
elif mode == 'run':
    with open(sys.argv[4], encoding='utf-8') as f:
        obs = run(sys.argv[3], json.load(f))
else:
    with open(sys.argv[3], encoding='utf-8') as f:
        obs = pieces(json.load(f))
with open(sys.argv[-1], 'w', encoding='utf-8') as f:
    f.write(json.dumps(obs, ensure_ascii=False))
"##;

/// A file of the Python program: under `reference/` at this tree's top.
fn reference(name: &str) -> PathBuf {
    std::fs::canonicalize(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../reference")
            .join(name),
    )
    .unwrap()
}

/// The Python: `make DB`, `run DB TABLE` or `pieces CASES`; what it wrote, as JSON text.
fn python(dir: &Path, args: &[&Path], mode: &str) -> String {
    let script = dir.join("cross.py");
    std::fs::write(&script, SCRIPT).unwrap();
    let out = dir.join(format!("{mode}.out.json"));
    let home = dir.join("home");
    std::fs::create_dir_all(&home).unwrap();
    let mut cmd = Command::new("python3");
    cmd.args([
        "-I",
        "-c",
        "import sys; p = sys.argv[1]; exec(compile(open(p, encoding='utf-8').read(), p, 'exec'))",
    ])
    .arg(&script)
    .arg(mode)
    .args(args)
    .arg(&out)
    .env_clear()
    .env("PATH", std::env::var_os("PATH").unwrap_or_default())
    .env("HOME", &home)
    .env("LOGNAME", getuser().unwrap())
    .env("STURNUS_TASKS", home.join("tasks.db"))
    .env("STURNUS_SESSIONS", home.join("sessions.db"))
    .env("STURNUS_CONF", home.join("config.json"))
    .env("STURNUS_CACHE", home.join("cache"))
    .env("AMAIL_HOME", home.join("amail"))
    .env("KEPT", reference("kept.py"))
    .env("REVIEW", reference("review.py"));
    if let Some(tz) = std::env::var_os("TZ") {
        cmd.env("TZ", tz);
    }
    // (under a heavy load macOS now and then ends a program as it is started: the kernel's log says "killed, exiting
    // with signal 9" of it, and it has written nothing. That is the machine, not the measure: it is started again)
    let mut tries = 0;
    let got = loop {
        let got = cmd
            .output()
            .expect("python3 is needed: the Python program is the measure");
        use std::os::unix::process::ExitStatusExt;
        let ended_at_start =
            got.status.signal() == Some(9) && got.stdout.is_empty() && got.stderr.is_empty();
        if !ended_at_start || tries == 2 {
            break got;
        }
        tries += 1;
        eprintln!(
            "python3 was ended by the system as it started (signal 9, mode {mode}): started again"
        );
    };
    assert!(
        got.status.success(),
        "python3 failed ({:?}, mode {mode}):\n{}\n{}",
        got.status,
        String::from_utf8_lossy(&got.stderr),
        String::from_utf8_lossy(&got.stdout)
    );
    std::fs::read_to_string(out).unwrap()
}

fn tmp() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::Builder::new()
        .prefix("sturnus-review-cross-")
        .tempdir()
        .unwrap();
    let real = std::fs::canonicalize(dir.path()).unwrap();
    (dir, real)
}

fn lk<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap()
}

fn t(y: i32, m: i32, d: i32, h: i32, mi: i32) -> f64 {
    mktime(y, m, d, h, mi, 0).unwrap()
}

/// Where the two first differ, said plainly.
#[track_caller]
fn same(what: &str, rust: &Value, python: &Value) {
    let (r, p) = (dumps(rust, false), dumps(python, false));
    if r == p {
        return;
    }
    fn walk(path: String, r: &Value, p: &Value) -> Option<(String, String, String)> {
        match (r, p) {
            (Value::Object(a), Value::Object(b)) => {
                for (k, v) in a {
                    match b.get(k) {
                        Some(w) => {
                            if let Some(d) = walk(format!("{path}.{k}"), v, w) {
                                return Some(d);
                            }
                        }
                        None => {
                            return Some((format!("{path}.{k}"), dumps(v, false), "(none)".into()));
                        }
                    }
                }
                if a.len() != b.len() || a.keys().ne(b.keys()) {
                    let ka: Vec<_> = a.keys().collect();
                    let kb: Vec<_> = b.keys().collect();
                    return Some((path, format!("{ka:?}"), format!("{kb:?}")));
                }
                None
            }
            (Value::Array(a), Value::Array(b)) => {
                for (i, (v, w)) in a.iter().zip(b).enumerate() {
                    if let Some(d) = walk(format!("{path}[{i}]"), v, w) {
                        return Some(d);
                    }
                }
                (a.len() != b.len()).then(|| {
                    (
                        path,
                        format!("{} items", a.len()),
                        format!("{} items", b.len()),
                    )
                })
            }
            _ => (dumps(r, false) != dumps(p, false))
                .then(|| (path, dumps(r, false), dumps(p, false))),
        }
    }
    let (at, a, b) = walk(what.to_string(), rust, python).unwrap_or((what.to_string(), r, p));
    let cut = |s: &str| s.chars().take(1500).collect::<String>();
    panic!("differs at {at}:\n  rust: {}\npython: {}", cut(&a), cut(&b));
}

// ---------- the record, the models' answers, the steps ----------

/// The table both sides answer from: reports by the span they are for (in turn; the last stands), the plan, the finds.
fn table() -> Value {
    let plan = json!({"topics": [
        {"flow": "tools", "topic": "管理多个 AI 编码会话的面板", "why": "对照同类做法", "queries": ["multi agent session dashboard 2026", "zorvex dashboard", "", 7]},
        {"flow": "tools", "topic": "Zorvex 的竞品", "why": "x", "queries": ["dashboards"]},
        {"flow": " fixes ", "topic": "TestFlight 自动上传", "why": "省手工", "queries": ["app release automation", "~/zorvex/app upload", "松鸦 上传"]},
        {"flow": "tools", "topic": "第三个", "why": "多了", "queries": ["third"]},
        {"flow": "f3", "topic": "第四类的题目", "why": "看看", "queries": ["fourth kind", "orchard tips"]},
        {"flow": "off", "topic": "关掉的一类", "why": "x", "queries": ["q"]}, {"flow": "nope", "topic": "t", "queries": ["q"]}, "text",
        {"flow": "fixes", "topic": "没有搜索词", "queries": []}]});
    json!({
        "default": {"headline": "@label：发布了 0.9", "shape": "形状 @label", "junk": 1,
                    "work": [{"thing": "发布", "project": "app", "did": ["发了 0.9", "", "写了\n说明"], "state": "done", "s": ["S1", "【S2】", "s3", "S9"]},
                             {"thing": "整理 @label", "did": "一件", "state": "flying", "s": "S2"}, "text item", {"thing": "", "did": ["no name"]}],
                    "open": [{"what": "手机没验", "next": "装上试", "who": "me", "s": ["S1"]}, {"what": "等 agent", "who": "x"}],
                    "problems": [{"what": "报错", "cause": "", "fixed": true, "s": ["S2"]}, {"what": "又报错", "cause": "原因", "fixed": "yes"}],
                    "lessons": ["先在副本上试", {"what": "再试", "s": "S1"}],
                    "ideas": [{"what": "加用量页", "by": "user", "s": ["S9"]}, {"what": "agent 的想法"}],
                    "projects": [{"name": "工具 @label", "why": "反复手工做", "s": ["S3"]}],
                    "dig": [{"what": "值得挖", "why": "为什么", "s": []}]},
        "answers": {
            "2026-11-24 周二": [{"raise": "exit 1"}, null],
            "2026-11-26 周四": [{"text": "Sorry: {\"headline\": \"x\", \"work\": [}"}],
            "2026-11-28 周六": [{"text": "I could not do that."}, null],
            "2026-10-05 周一": [{"json": {"headline": "", "work": []}}],
            // (fixed in 0.45.1: an answer whose work entry has a state that is a list, refused by the Python with
            // TypeError, is written now; taken out: `fixed_in_0451` in test_review.rs holds it)
            "2025-12-30 周二": [null],
            "2026 年 11 月": [{"json": {"headline": "月", "work": [], "lessons": ["a", 5, {"what": "b", "s": ["S1", "S2"]}]}}, null],
            "plan": [{"json": plan}, {"text": "plan: {\"topics\": []}"}, {"json": plan}],
            "found": [{"json": {"finds": [{"n": 1, "title": "A panel", "url": "https://example.com/a", "when": "2026-11", "what": "w", "use": "u"},
                                          {"n": "1", "title": "Again", "url": "https://example.com/b"}, {"n": 1, "title": "Third", "url": "https://example.com/c"},
                                          {"n": 1, "title": "Fourth", "url": "https://example.com/d"},
                                          {"n": 1, "title": "Bad link", "url": "javascript:alert(1)"}, {"n": 2, "title": "T", "url": "http://example.org/t"},
                                          {"n": 9, "title": "No such subject", "url": "https://example.com/x"}, {"n": 2, "title": "", "url": "https://example.com/y"},
                                          {"n": 3, "title": "Short", "url": "http://a.b"}, {"n": 3, "title": "Space", "url": "https://exa mple.com"}]}},
                      {"text": "nothing found"}]
        },
        "tasks": [
            {"status": "done", "closed": t(2026, 11, 24, 15, 0), "at": t(2026, 11, 24, 15, 0), "scope_name": "garden", "title": "发布 0.9", "now": "发了"},
            {"status": "done", "closed": null, "at": t(2026, 11, 24, 16, 0), "title": "没有关上的时间"},
            {"status": "doing", "at": t(2026, 11, 24, 17, 0), "scope_name": "garden 园 的一个很长很长很长很长很长很长很长的名字", "title": "在做", "now": "现在\n这样", "next": ""},
            {"status": "waiting", "at": t(2026, 11, 28, 10, 0), "title": "等他", "next": "定"},
            {"status": "backlog", "at": t(2026, 11, 28, 11, 0), "title": "放着"},
            {"status": "todo", "at": 0, "title": "没有时间"},
            {"status": "other", "at": t(2026, 11, 24, 12, 0), "title": "别的"},
            {"status": "done", "closed": t(2026, 12, 2, 10, 0), "title": "下个月"}
        ],
        "bad_tasks": [
            // (fixed in 0.45.1: a task whose status is a list, TypeError in the Python, is read as one of no status;
            // taken out: `fixed_in_0451` in test_review.rs holds it)
            [{"status": "done", "closed": "昨天"}],
            [{"status": "doing", "at": [1]}]
        ],
        "cfg": {"review": {"flows": [{"id": "tools", "name": "新动向", "ask": "新工具", "on": true}, {"id": "fixes", "name": "解法", "ask": "现成解法"},
                                     {"id": "off", "name": "关掉的", "ask": "x", "on": false}, {"name": "无编号", "ask": "第四类"}]}},
        "own": ["Zorvex", "garden 园", "松鸦", "software", "orchard", "app"],
        "spans": [["day", "2026-11-23"], ["day", "2026-11-25"], ["day", "2026-12-02"], ["week", "2026-W48"], ["week", "2026-W49"],
                  ["week", "2026-W01"], ["month", "2026-11"], ["month", "2025-12"], ["year", "2026"], ["year", "2025"]],
        "views": [["day", "2026-11-22"], ["day", "2026-11-23"], ["day", "2026-11-24"], ["day", "2026-11-25"], ["day", "2026-11-26"], ["day", "2026-11-27"],
                  ["day", "2026-11-28"], ["day", "2026-11-29"], ["day", "2026-11-30"], ["day", "2026-12-01"], ["day", "2026-12-02"], ["day", "2026-12-03"],
                  ["day", "2025-12-30"], ["day", "2026-10-05"], ["week", "2026-W47"], ["week", "2026-W48"], ["week", "2026-W49"], ["week", "2026-W50"],
                  ["week", "2026-W01"], ["week", "2025-W53"], ["month", "2025-12"], ["month", "2026-10"], ["month", "2026-11"], ["month", "2026-12"],
                  ["year", "2025"], ["year", "2026"], ["hour", "2026"]]
    })
}

fn tasks_of(v: &Value) -> Vec<Row> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_object().unwrap().clone())
        .collect()
}

/// The Rust's side of `run`: the same steps, the same observations.
fn run(db: &Path, table: &Value) -> Value {
    let book = Arc::new(Book::new(Some(db)).unwrap());
    let mut all = book.all().unwrap();
    all.sort_by(|a, b| a["made"].as_f64().partial_cmp(&b["made"].as_f64()).unwrap());
    let ids: Vec<String> = all
        .iter()
        .map(|k| k["id"].as_str().unwrap().to_string())
        .collect();
    let clock = Arc::new(Mutex::new(t(2026, 12, 1, 12, 0)));
    let asked = Arc::new(Mutex::new(Vec::<String>::new()));
    let searched = Arc::new(Mutex::new(Vec::<String>::new()));
    let count = Arc::new(Mutex::new(HashMap::<String, usize>::new()));
    let tasks = Arc::new(Mutex::new(tasks_of(&table["tasks"])));
    let answer_for = {
        let (table, count) = (table.clone(), count.clone());
        Arc::new(move |p: &str, kind: &str| -> anyhow::Result<String> {
            let k = if kind == "search" {
                "found".to_string()
            } else if p.starts_with("一位开发者想在每周的回顾里") {
                "plan".to_string()
            } else {
                p.split('（')
                    .nth(1)
                    .unwrap()
                    .split('）')
                    .next()
                    .unwrap()
                    .to_string()
            };
            let n = {
                let mut c = lk(&count);
                let n = *c.get(&k).unwrap_or(&0);
                c.insert(k.clone(), n + 1);
                n
            };
            let x = match table["answers"].get(&k).and_then(Value::as_array) {
                Some(got) => got[n.min(got.len() - 1)].clone(),
                None => Value::Null,
            };
            if x.is_null() {
                return Ok(dumps(&table["default"], false).replace("@label", &k));
            }
            if let Some(e) = x.get("raise") {
                return Err(sturnus_reviews::py::raise(
                    "RuntimeError",
                    e.as_str().unwrap(),
                ));
            }
            if let Some(s) = x.get("text") {
                return Ok(s.as_str().unwrap().to_string());
            }
            Ok(dumps(&x["json"], false))
        })
    };
    let ask: Model = {
        let (asked, answer_for) = (asked.clone(), answer_for.clone());
        Arc::new(move |p: &str| {
            lk(&asked).push(p.to_string());
            answer_for(p, "ask")
        })
    };
    let search: Model = {
        let (searched, answer_for) = (searched.clone(), answer_for.clone());
        Arc::new(move |p: &str| {
            lk(&searched).push(p.to_string());
            answer_for(p, "search")
        })
    };
    let make = |search: Option<Model>| {
        let (tasks, clock) = (tasks.clone(), clock.clone());
        Reviews::new(
            book.clone(),
            ask.clone(),
            search,
            Some(Box::new(move |_, _| Ok(lk(&tasks).clone()))),
            Some(Box::new(move || *lk(&clock))),
        )
        .unwrap()
    };
    let flows = flows_of(&table["cfg"], "zh");
    let own: Vec<String> = table["own"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_str().unwrap().to_string())
        .collect();
    let rv = make(Some(search));
    let mut obs = Map::new();
    let errors = |rv: &Reviews| {
        let mut e: Vec<Value> = lk(&rv.errors)
            .iter()
            .map(|((a, b), e)| json!([a, b, e]))
            .collect();
        e.sort_by_key(|x| {
            (
                x[0].as_str().unwrap().to_string(),
                x[1].as_str().unwrap().to_string(),
            )
        });
        Value::Array(e)
    };
    let state = |rv: &Reviews| {
        let mut wrote: Vec<(Asked, Vec<What>)> = lk(&rv.wrote)
            .iter()
            .map(|(k, v)| {
                let mut v: Vec<What> = v.iter().cloned().collect();
                v.sort();
                (k.clone(), v)
            })
            .collect();
        wrote.sort();
        let mut done: Vec<(What, Row)> = lk(&rv.done)
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        done.sort_by(|a, b| a.0.cmp(&b.0));
        json!({"asked": lk(&rv.asked).iter().map(|x| json!([x.0, x.1, x.2])).collect::<Vec<_>>(),
               "wrote": wrote.iter().map(|(k, v)| json!([[k.0, k.1, k.2], v.iter().map(|x| json!([x.0, x.1])).collect::<Vec<_>>()])).collect::<Vec<_>>(),
               "busy": lk(&rv.busy).clone().map(|b| json!([b.0, b.1])), "errors": errors(rv),
               "tried": lk(&rv.tried).0.iter().map(|((a, b), (n, t))| json!([a, b, n, t])).collect::<Vec<_>>(),
               "left": *lk(&rv.left), "next": *lk(&rv.next),
               "done": done.iter().map(|((a, b), r)| json!([a, b, r])).collect::<Vec<_>>()})
    };
    let mark = |obs: &mut Map<String, Value>, name: &str, rv: &Reviews| {
        obs.insert(
            name.into(),
            json!({"state": state(rv), "asked": lk(&asked).len(), "searched": lk(&searched).len()}),
        );
    };
    let text_of_ = |v: &Value, lang: &str| match text_of(v, lang) {
        Ok(s) => json!(s),
        Err(e) => json!({"raised": shown(&e)}),
    };
    let views = |obs: &mut Map<String, Value>, name: &str, rv: &Reviews| {
        let got: Vec<Value> = table["views"]
            .as_array()
            .unwrap()
            .iter()
            .map(
                |sk| match rv.view(sk[0].as_str().unwrap(), sk[1].as_str().unwrap()) {
                    Ok(v) => json!({"view": v, "zh": text_of_(&v, "zh"), "en": text_of_(&v, "en")}),
                    Err(e) => json!({"raised": shown(&e)}),
                },
            )
            .collect();
        obs.insert(name.into(), Value::Array(got));
        obs.insert(
            format!("{name}_brief"),
            json!([rv.brief(true), rv.brief(false)]),
        );
    };
    let lp = |obs: &mut Map<String, Value>, name: &str, rv: &Reviews, on: bool, per_day: i64| {
        let mut log = Vec::new();
        for _ in 0..80 {
            if on {
                *lk(&rv.next) = 0.0;
            }
            let ok = rv.step(on, true, &flows, &own, per_day).unwrap();
            log.push(json!([
                ok,
                lk(&asked).len(),
                lk(&searched).len(),
                errors(rv),
                *lk(&rv.left),
                *lk(&rv.next)
            ]));
            if !ok {
                break;
            }
        }
        obs.insert(name.into(), Value::Array(log));
        mark(obs, &format!("{name}_state"), rv);
    };
    let spans: Vec<(String, String)> = table["spans"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| {
            (
                x[0].as_str().unwrap().to_string(),
                x[1].as_str().unwrap().to_string(),
            )
        })
        .collect();
    let w = |x: Option<What>| x.map_or(Value::Null, |(a, b)| json!([a, b]));
    let ac = rv.active().unwrap();
    let mut act: Vec<&String> = ac.iter().collect();
    act.sort();

    obs.insert("flows".into(), serde_json::to_value(&flows).unwrap());
    obs.insert("active".into(), json!(act));
    obs.insert(
        "has".into(),
        json!(
            spans
                .iter()
                .map(|(s, k)| json!([s, k, rv.has(s, k).unwrap()]))
                .collect::<Vec<_>>()
        ),
    );
    obs.insert(
        "need0".into(),
        json!(
            spans
                .iter()
                .filter(|(s, _)| s != "day")
                .map(|(s, k)| json!([s, k, w(rv.need(s, k, &HashSet::new()).unwrap())]))
                .collect::<Vec<_>>()
        ),
    );
    obs.insert("due0".into(), w(rv.due(true).unwrap()));
    mark(&mut obs, "init", &rv);
    lp(&mut obs, "loop1", &rv, true, 60);
    views(&mut obs, "views1", &rv);
    *lk(&clock) += 601.0;
    let first = rv.step(true, true, &flows, &own, 60).unwrap();
    let next = *lk(&rv.next);
    let second = rv.step(true, true, &flows, &own, 60).unwrap();
    obs.insert(
        "paced".into(),
        json!([first, next, second, lk(&asked).len()]),
    );
    lp(&mut obs, "loop2", &rv, true, 60);
    *lk(&clock) += 3.0 * 3600.0;
    lp(&mut obs, "loop3", &rv, true, 60);
    rv.want("week", "2026-W49", "");
    lp(&mut obs, "ask1", &rv, false, 60);
    let now = *lk(&clock);
    book.say(
        &ids[0],
        9,
        "/t/more.jsonl",
        1,
        &[
            json!({"who": "user", "text": "又说了一句", "at": now - 5.0}),
            json!({"who": "assistant", "text": "好", "at": now - 4.0}),
        ],
        0,
        false,
    )
    .unwrap();
    *lk(&clock) += 60.0;
    rv.open("week", "2026-W49").unwrap();
    mark(&mut obs, "open1", &rv);
    *lk(&clock) += AGAIN;
    rv.open("week", "2026-W49").unwrap();
    mark(&mut obs, "open2", &rv);
    lp(&mut obs, "ask2", &rv, false, 60);
    views(&mut obs, "views2", &rv);
    *lk(&clock) += 8.0 * 86400.0;
    lp(&mut obs, "loop4", &rv, true, 60);
    rv.want("week", "2026-W48", "look");
    rv.want("week", "2026-W48", "anew");
    rv.want("month", "2026-11", "anew");
    rv.want("day", "2026-11-26", "");
    lp(&mut obs, "ask3", &rv, false, 60);
    views(&mut obs, "views3", &rv);
    book.say(
        &ids[1],
        9,
        "/t/w50.jsonl",
        1,
        &[json!({"who": "user", "text": "第五十周", "at": t(2026, 12, 8, 10, 0)})],
        0,
        false,
    )
    .unwrap();
    *lk(&clock) += 61.0;
    rv.want("week", "2026-W50", "look");
    lp(&mut obs, "ask4", &rv, false, 60);
    views(&mut obs, "views3b", &rv);
    *lk(&rv.search) = None;
    let looked = rv.outside("2026-W49", &flows, &own, 6);
    obs.insert(
        "no_search".into(),
        json!([looked, errors(&rv), w(rv.due(true).unwrap())]),
    );
    let again = make(None);
    let due = w(again.due(true).unwrap());
    obs.insert("again".into(), json!([state(&again), due]));
    for (i, bad) in table["bad_tasks"].as_array().unwrap().iter().enumerate() {
        *lk(&tasks) = tasks_of(bad);
        let ok = rv.write("day", "2026-11-24", true);
        obs.insert(format!("bad_tasks{i}"), json!([ok, errors(&rv)]));
    }
    *lk(&tasks) = tasks_of(&table["tasks"]);
    *lk(&clock) += 30.0 * 86400.0;
    lp(&mut obs, "loop5", &rv, true, 3);
    views(&mut obs, "views4", &rv);
    obs.insert("prompts".into(), json!(*lk(&asked)));
    obs.insert("searches".into(), json!(*lk(&searched)));
    Value::Object(obs)
}

/// The rows of the reports and the record's notes, as written, in the order written.
fn rows_of(db: &Path) -> Value {
    let c = Connection::open(db).unwrap();
    let mut out = Map::new();
    for table in ["reviews", "meta"] {
        let mut st = c
            .prepare(&format!("SELECT * FROM {table} ORDER BY rowid"))
            .unwrap();
        let rows: Vec<Value> = st
            .query_map([], |r| dict(r).map(Value::Object))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        out.insert(table.into(), Value::Array(rows));
    }
    Value::Object(out)
}

#[test]
fn the_same_record_and_answers_give_the_same_reports_texts_and_rows() {
    let (_t, dir) = tmp();
    let made = dir.join("made").join("sessions.db");
    std::fs::create_dir_all(made.parent().unwrap()).unwrap();
    python(&dir, &[&made], "make");
    let (py_db, rs_db) = (
        dir.join("py").join("sessions.db"),
        dir.join("rs").join("sessions.db"),
    );
    for d in [&py_db, &rs_db] {
        std::fs::create_dir_all(d.parent().unwrap()).unwrap();
        std::fs::copy(&made, d).unwrap();
    }
    let table = table();
    let tf = dir.join("table.json");
    std::fs::write(&tf, dumps(&table, false)).unwrap();
    let py = loads(&python(&dir, &[&py_db, &tf], "run")).unwrap();
    let rs = run(&rs_db, &table);
    // (the steps in their order, so that the first difference is the one reported)
    for (k, v) in py.as_object().unwrap() {
        same(k, rs.get(k).unwrap_or(&Value::Null), v);
    }
    same("observations", &rs, &py);
    same("rows", &rows_of(&rs_db), &rows_of(&py_db));
    // (and the scenario went where it was meant to: reports written, failures met, the look made)
    let rows = rows_of(&rs_db);
    let written = rows["reviews"].as_array().unwrap();
    assert!(written.len() > 15, "{}", written.len());
    assert!(written.iter().any(|r| {
        r["look"]
            .as_str()
            .is_some_and(|l| l.contains("example.com/a"))
    }));
    let prompts = rs["prompts"].as_array().unwrap();
    assert!(prompts.iter().any(|p| {
        p.as_str()
            .unwrap()
            .contains("已经给过他的题目：\n- 管理多个 AI 编码会话的面板")
    }));
    assert_eq!(rs["searches"].as_array().unwrap().len(), 2);
    let all = dumps(&rs, false);
    assert!(all.contains("\"look_error\": \"ValueError: not JSON: nothing found\""));
    for e in [
        "RuntimeError: exit 1",
        "JSONDecodeError: Expecting value",
        "ValueError: not JSON",
        "ValueError: an empty report",
        // (fixed in 0.45.1: "TypeError: unhashable type: 'list'" is met no more, a state or status that is a list
        // being read as none)
        "TypeError: '<=' not supported between instances of 'float' and 'str'",
        "ValueError: no web search with this model",
        "TypeError: cannot unpack non-iterable NoneType object",
    ] {
        assert!(all.contains(e), "{e} not met");
    }
}

// ---------- the pieces ----------

/// The inputs both sides are given.
fn cases() -> Value {
    let mut keys: Vec<Value> = Vec::new();
    for (span, key) in [
        ("day", "2026-11-28"),
        ("day", "2026-02-29"),
        ("day", "2028-02-29"),
        ("day", "2026-13-01"),
        ("day", "2026-11"),
        ("day", "../etc"),
        ("day", "9999-12-31"),
        ("day", "0001-01-01"),
        ("day", "٢٠٢٦-11-28"),
        ("day", "2026-11-2８"),
        ("day", "2000-01-01"),
        ("day", "2999-12-31"),
        ("day", "1999-12-31"),
        ("week", "2026-W48"),
        ("week", "2026-W60"),
        ("week", "2026-W00"),
        ("week", "٢٠٢٦-W٤٨"),
        ("week", "２０２６-W01"),
        ("week", "3000-W01"),
        ("week", "2026-w48"),
        ("month", "2026-02"),
        ("month", "2026-00"),
        ("month", "2026-13"),
        ("month", "1969-12"),
        ("month", "２０２６-1２"),
        ("month", "2999-12"),
        ("year", "2026"),
        ("year", "26"),
        ("year", "9999"),
        ("year", "𝟚𝟘𝟚𝟞"),
        ("year", "2000"),
        ("hour", "2026"),
        ("day", ""),
        ("day", "2026-11-28\n"),
        ("week", "2026-W48 "),
    ] {
        keys.push(json!([span, key]));
    }
    for y in (2000..=2999)
        .step_by(7)
        .chain([2004, 2009, 2015, 2020, 2026, 2032, 2037])
    {
        for wk in [1, 52, 53] {
            keys.push(json!(["week", format!("{y}-W{wk:02}")]));
        }
        keys.push(json!(["month", format!("{y}-02")]));
        keys.push(json!(["year", y.to_string()]));
        keys.push(json!(["day", format!("{y}-12-31")]));
    }
    let mut times: Vec<Value> = Vec::new();
    let start = t(2025, 12, 20, 0, 0);
    let mut x = start;
    while x < t(2027, 1, 10, 0, 0) {
        times.push(json!(x));
        x += 3.0 * 3600.0 + 1234.5;
    }
    for (y, m, d, h, mi) in [
        (2026, 3, 8, 1, 59),
        (2026, 3, 8, 3, 0),
        (2026, 3, 8, 3, 59),
        (2026, 11, 1, 1, 30),
        (2026, 11, 1, 3, 59),
        (2026, 11, 1, 4, 0),
    ] {
        times.push(json!(t(y, m, d, h, mi)));
        times.push(json!(t(y, m, d, h, mi) - 0.0000004));
        times.push(json!(t(y, m, d, h, mi) - 0.0000006));
    }
    let long = "长".repeat(3000);
    let ones = vec![
        json!(["a\x1b[31mb\x07\u{2028}c\n d", 40]),
        json!([
            "  一  二\n三\u{3000}四\u{a0}五\u{1c}六\u{85}七\u{2029}八 ",
            40
        ]),
        json!([long, 40]),
        json!(["abc", 3]),
        json!(["abcd", 3]),
        json!(["abcd", 1]),
        json!(["", 5]),
        json!([null, 5]),
        json!([7, 5]),
        json!([["a"], 5]),
        json!(["\u{7f}\u{80}\u{9f}\u{a0}x", 10]),
    ];
    let ends = vec![
        json!(["abcdefghij".repeat(10), 20]),
        json!([long, 1800]),
        json!(["短", 5]),
        json!(["abcdef", 1]),
        json!(["一二三四五六七八九十", 9]),
    ];
    let rows = |items: &[(&str, &str, Value)]| -> Value {
        Value::Array(
            items
                .iter()
                .map(|(w, t, a)| json!({"kept": "k", "who": w, "text": t, "at": a}))
                .collect(),
        )
    };
    let turns = vec![
        rows(&[
            ("assistant", "昨晚的活做完了", json!(1)),
            ("user", "发 0.9", json!(2)),
            ("user", "再推到远端", json!(3)),
            ("assistant", "我先看看", json!(4)),
            ("assistant", "0.9 已发布", json!(5)),
            (
                "user",
                "<task-notification>done</task-notification>",
                json!(6),
            ),
            ("user", "[amail] mail for you", json!(7)),
            ("user", "下一步呢", json!(8)),
        ]),
        rows(&[
            ("user", "1", json!(1.5)),
            ("user", "2", json!(2)),
            ("user", "3", json!(3)),
            ("user", "4", json!(4)),
            ("user", "5", json!(5)),
            ("user", "6", json!(6)),
            ("user", "7", json!(7)),
            ("user", "  \n ", json!(8)),
            ("tool", "Bash", json!(9)),
            ("user", "[Request interrupted by user]", json!(10)),
            ("user", "This session is being continued", json!(11)),
            ("user", "Caveat: x", json!(12)),
            ("assistant", "a\n\nb  c", Value::Null),
            ("user", " <b>", json!(14)),
        ]),
        rows(&[]),
    ];
    let session = |title: &str, n: usize, ask: usize, reply: usize| {
        json!({"id": "i", "title": title, "kind": "Codex", "where": "w · x/y",
               "turns": (0..n).map(|i| json!({"at": i, "ask": if i % 5 == 0 { vec![] } else { vec![format!("{i} {}", "问".repeat(ask)), "又".into()] }, "reply": if i % 3 == 0 { String::new() } else { "答".repeat(reply) }})).collect::<Vec<_>>(),
               "at": 0})
    };
    let sessions = vec![
        json!([
            ["S1", session("t", 400, 1200, 5000)],
            ["S2", session("短", 3, 10, 10)]
        ]),
        json!([["S1", session("一", 1, 1, 1)]]),
        json!([
            ["S1", session("多", 41, 50, 3000)],
            ["S2", session("少", 7, 300, 300)]
        ]),
        json!([]),
    ];
    // (a model's answers: some JSON in some text, and everything a broken one may be)
    let seeds = [
        r#"{"headline": "发布 \"0.9\" \\ done\n", "work": [{"thing": "a\u00e9\ud83d\ude00", "did": ["x", 1, 2.5e3, -0.0, true, false, null], "s": ["S1"]}], "n": -12, "f": 1.5E-3, "e": {}, "l": [], "u": "\u20ac\/\b\f\r\t"}"#,
        "Here is the JSON:\n{\"topics\": [{\"flow\": \"tools\", \"queries\": [\"a\", \"b\"]}]}\nThanks {not}",
        r#"{"a": [[[]]], "b": {"c": {"d": "e"}}, "big": 123456789012345678901234567890, "nan": NaN, "inf": -Infinity, "pinf": Infinity, "h": "\ud800x\udc00\ud800\u0041"}"#,
        r#"{"k": "v", "k": "w", "work": [{"thing": "t", "state": "stuck", "s": "【S2】"}]}"#,
        "  {\"x\" : 1 , \"y\":[1 ,2 ] , \"z\" :{ } }  ",
    ];
    let subs = [
        '"', '{', '}', '[', ']', ',', ':', '\\', 'x', ' ', '\u{1}', '1', '-', 'e', '.', 'u', '\n',
        'n', '0',
    ];
    let mut answers: Vec<Value> = Vec::new();
    for seed in seeds {
        let c: Vec<char> = seed.chars().collect();
        for i in 0..=c.len() {
            answers.push(json!(c[..i].iter().collect::<String>()));
            if i < c.len() {
                answers.push(json!(c[..i].iter().chain(&c[i + 1..]).collect::<String>()));
                for x in subs {
                    if c[i] != x {
                        let mut d = c.clone();
                        d[i] = x;
                        answers.push(json!(d.iter().collect::<String>()));
                    }
                }
            }
        }
    }
    for x in [
        "",
        "{}",
        "}{",
        "no json",
        "{\u{feff}}",
        "{\"a\": 01}",
        "{\"a\": 1e5, \"b\": 1E+2, \"c\": -0.5e-3}",
        "{\"a\": \"\\u12\"}",
        "{\"a\": \"\\ud800\\u12\"}",
        "{\"a\": \"\t\"}",
        "{\"a\": [1,]}",
        "{\"a\" 1}",
        "{\"a\":1,}",
        "{,}",
        "{\"a\": tru}",
        "{\"a\": nul}",
        "{\"a\": -}",
        "{\"a\": -Infinity, \"b\": -Inf}",
        "{\"a\":\"x\"}  trailing } more",
        &format!("{{\"deep\": {}{}}}", "[".repeat(50), "]".repeat(50)),
        &"x".repeat(200),
    ] {
        answers.push(json!(x));
    }
    let tidy = vec![
        json!({"headline": "h".repeat(900), "work": [{"thing": "x", "did": "one thing", "state": "flying", "s": ["s1", "S7", "【S1】", 5]}, {"did": ["no name"]}, "text"],
               "open": "not a list", "lessons": ["a lesson", {"what": "another", "s": "S1"}], "ideas": [{"what": "i", "by": "him"}], "problems": [{"what": "p", "fixed": "yes"}],
               "projects": [{"name": "n".repeat(200), "why": null}], "dig": null}),
        json!("nothing"),
        json!([1, 2]),
        json!({"work": (0..20).map(|i| json!({"thing": format!("t{i}"), "did": (0..9).map(|j| format!("d{j}")).collect::<Vec<_>>(), "state": "done", "s": ["S1", "S1", "S2", " [S3] ", "S4", "S5", "S6", "S7", "S8", "S9", "s10"]})).collect::<Vec<_>>()}),
        json!({"work": [{"thing": "x", "state": {"a": 1}}]}),
        json!({"work": [{"thing": "", "state": ["x"]}], "open": [{"what": "w", "who": "me"}, {"what": "", "next": "n"}], "ideas": [{"what": "u", "by": "user"}], "problems": [{"what": "p", "fixed": true}, {"what": "q", "fixed": 1}]}),
        json!({"headline": "\u{1b}[2J clear", "shape": ["no"], "lessons": "one"}),
        json!({"work": [{"thing": "ß straße", "s": ["sß", "ﬁ"]}]}),
    ];
    let body = |b: Value| b;
    let bodies = vec![
        body(
            json!({"headline": "h", "shape": "形", "work": [{"thing": "t", "project": "", "did": ["a", "b"], "state": "done", "s": ["k1"]}],
                    "open": [{"what": "o", "next": "", "who": "me", "s": []}, {"what": "o2", "next": "n", "who": "agent", "s": ["k2"]}],
                    "problems": [{"what": "p", "cause": "", "fixed": false, "s": []}], "lessons": [{"what": "l", "s": []}],
                    "ideas": [{"what": "i", "by": "user", "s": []}, {"what": "i2", "by": "agent", "s": []}], "projects": [{"name": "n", "why": "y", "s": []}],
                    "dig": [{"what": "d", "why": "w", "s": []}]}),
        ),
        body(
            json!({"headline": "", "work": [{"thing": "t", "project": "p", "did": [], "state": "flying", "s": []}]}),
        ),
        body(
            json!({"headline": "h", "work": [{"project": "p", "did": [], "state": "done", "s": []}]}),
        ),
        body(
            json!({"headline": "h", "work": [{"thing": "t", "project": "p", "did": "abc", "state": "going", "s": []}]}),
        ),
        body(
            json!({"headline": "h", "work": [{"thing": 5, "project": 0, "did": [1], "state": "done", "s": []}]}),
        ),
        body(json!({"headline": 7, "work": []})),
        body(json!({"headline": "h", "work": {"a": 1}})),
        body(json!({"headline": "h", "lessons": [{"what": "l"}]})),
        body(json!({"headline": "h", "work": "abc"})),
        body(
            json!({"headline": "h", "work": [{"thing": "t", "project": "p", "did": 5, "state": "done", "s": []}]}),
        ),
        body(
            json!({"headline": "h", "work": [{"thing": "t", "project": "p", "did": ["x"], "state": ["done"], "s": []}]}),
        ),
        body(json!({"headline": "h", "open": [7]})),
        body(json!({"headline": "h", "open": [null]})),
        body(json!({"headline": "h", "open": [[1]]})),
        body(json!({"headline": "h", "work": 3})),
        body(
            json!({"headline": "长".repeat(300), "dig": [{"what": "长".repeat(300), "why": "y", "s": []}]}),
        ),
    ];
    let view = |body: Value, look: Value| json!({"span": "week", "key": "2026-W48", "whole": false, "has": true, "body": body, "look": look});
    let views = vec![
        view(bodies[0].clone(), Value::Null),
        json!({"span": "day", "key": "2026-11-28", "whole": true, "has": true, "body": {"headline": "h", "stats": {"sessions": 2, "asks": null, "steps": 1.5, "done": 0}}}),
        json!({"span": "day", "key": "2026-11-28", "has": true, "body": null}),
        json!({"span": "day", "key": "2026-11-28", "has": false}),
        view(
            bodies[0].clone(),
            json!({"topics": [{"name": "新动向", "topic": "面板", "finds": [{"title": "A", "url": "https://example.com/a", "what": "w", "use": "u"}]}, {"name": "n", "topic": "t", "finds": []}]}),
        ),
        view(
            bodies[0].clone(),
            json!({"topics": [{"name": "n", "finds": []}]}),
        ),
        view(
            bodies[0].clone(),
            json!({"topics": [{"name": "n", "topic": "t"}]}),
        ),
        json!({"span": "week", "key": "2026-W60", "has": true, "body": {"headline": "h"}}),
        json!({"key": "2026-W48", "has": true, "body": {"headline": "h"}}),
    ];
    let cfgs = vec![
        json!({}),
        json!({"review": {"flows": [{"id": "a", "name": "n", "ask": "找论文", "on": false}, {"name": "no ask"}, "x", {"ask": "y".repeat(900)}]}}),
        json!({"review": {"flows": []}}),
        json!({"review": null}),
        json!({"review": {"flows": "no"}}),
        json!({"review": {"flows": [{"id": 5, "name": ["n"], "ask": " 两个 \n 字 ", "on": 0}, {"id": "", "ask": "x"}, {"id": null, "ask": "y", "on": null}, {"id": "长".repeat(40), "ask": "z"}]}}),
        json!({"review": {"flows": (0..15).map(|i| json!({"ask": format!("a{i}")})).collect::<Vec<_>>()}}),
    ];
    let names = vec![
        json!([
            "Zorvex",
            "sturnus-ios",
            "松鸦",
            "软件",
            "software",
            "nas",
            "2026",
            ".claude",
            "Projects",
            "Garden",
            null,
            7
        ]),
        json!([
            " GARDENS ",
            "gardens",
            "apps",
            "Apple",
            "Ǆungle",
            "İstanbul",
            "x",
            "αβ",
            "ΣΑΣ",
            "²³",
            "١٢٣٤",
            "Tools",
            "zorvexes",
            "  "
        ]),
        json!([]),
        json!([
            "Plumrose",
            "brindlewort",
            "quibblet",
            "fennelwick",
            "lab",
            "worktrees",
            "未归入"
        ]),
    ];
    let own: Vec<String> = ["garden", "zorvex", "a+b", "", "松鸦"]
        .map(String::from)
        .to_vec();
    let named: Vec<Value> = [
        "the Garden dashboard",
        "gardening tools",
        "看看 garden 的做法",
        "garden1",
        "my-garden-x",
        "ZORVEX",
        "zorvexes",
        "1a+b2",
        "x a+b y",
        "松鸦上传",
        "",
        "İgarden",
        "gardengarden garden",
    ]
    .iter()
    .flat_map(|t| {
        [
            json!([t, own]),
            json!([t, ["garden"]]),
            json!([t, [""]]),
            json!([t, []]),
        ]
    })
    .collect();
    let flows = json!([{"id": "tools", "name": "新动向", "ask": "新工具", "on": true}, {"id": "fixes", "name": "解法", "ask": "现成解法", "on": true},
                       {"id": "tools", "name": "后一个", "ask": "同编号", "on": true}, {"id": "None", "name": "空", "ask": "x", "on": true},
                       {"id": "5", "name": "五", "ask": "x", "on": true}]);
    let plan = json!({"topics": [{"flow": "tools", "topic": "管理多个 AI 编码会话的面板", "why": "对照同类做法", "queries": ["multi agent session dashboard 2026", "zorvex dashboard"]},
                                 {"flow": "tools", "topic": "Zorvex 的竞品", "why": "x", "queries": ["dashboards"]},
                                 {"flow": "fixes", "topic": "TestFlight 自动上传", "why": "省手工", "queries": ["app release automation", "~/zorvex/app upload", "松鸦 上传", "q4", "q5"]},
                                 {"flow": "tools", "topic": "第三个", "why": "多了", "queries": ["third"]},
                                 {"flow": null, "topic": "无", "why": "", "queries": ["n"]}, {"flow": 5, "topic": "五", "why": "", "queries": ["five"]},
                                 {"flow": "fixes", "topic": "长".repeat(300), "why": "为什么".repeat(100), "queries": ["长".repeat(200)]},
                                 {"flow": "fixes", "topic": "t", "queries": "notalist"}, {"flow": "nope", "topic": "t", "queries": ["q"]}, "text"]});
    let topics = vec![
        json!([plan, flows, ["zorvex", "松鸦"], 6]),
        json!([plan, flows, [], 2]),
        json!([plan, [], [], 6]),
        json!([{"topics": "no"}, flows, [], 6]),
        json!([[1], flows, [], 6]),
    ];
    let found = json!({"finds": [{"n": 1, "title": "A panel", "url": "https://example.com/a", "when": "2026-11", "what": "w", "use": "u"},
                                 {"n": 1, "title": "Bad link", "url": "javascript:alert(1)"}, {"n": 2, "title": "T", "url": "http://example.org/t"},
                                 {"n": 9, "title": "No such subject", "url": "https://example.com/x"}, {"n": 2, "title": "", "url": "https://example.com/y"},
                                 {"n": " 2 ", "title": "Spaced", "url": "https://example.com/z"}, {"n": "٢", "title": "Arabic", "url": "https://example.com/ar"},
                                 {"n": 2.0, "title": "Float", "url": "https://example.com/f"}, {"n": true, "title": "Bool", "url": "https://example.com/b"},
                                 {"n": 0, "title": "Zero", "url": "https://example.com/0"}, {"n": "01", "title": "Lead", "url": "https://example.com/l"},
                                 {"n": 1, "title": "Short", "url": "http://abc"}, {"n": 1, "title": "Four", "url": "http://abcd"},
                                 {"n": 1, "title": "Quote", "url": "https://example.com/'"}, {"n": 3, "title": "Sep", "url": "https://example.com/\u{1c}"},
                                 {"n": 3, "title": "Nbsp", "url": "https://example.com/\u{a0}x"}, {"n": 3, "title": "Long", "url": format!("https://{}", "a".repeat(601))},
                                 {"n": 3, "title": "Upper", "url": "HTTPS://example.com"}, {"n": 3, "title": "OK", "url": format!("https://{}", "a".repeat(600))},
                                 "text", {"n": null, "title": "None", "url": "https://example.com/n"}]});
    let finds = vec![
        json!([found, 3]),
        json!([found, 1]),
        json!([{"finds": [{"n": "²", "title": "Superscript", "url": "https://example.com/s"}]}, 3]),
        json!([{"finds": "no"}, 3]),
        json!([[], 3]),
    ];
    let loads: Vec<Value> = [
        "",
        "  ",
        "\u{feff}{}",
        "\u{feff}",
        " \u{feff}1",
        "1",
        " 1 ",
        "-0",
        "1.0",
        "1e400",
        "-1e400",
        "[1]",
        "\"x\"",
        "null",
        "true",
        "nul",
        "1 2",
        "[] x",
        "\n\n  {\"a\":\n x}",
        "\t[\r\n]",
        "\u{a0}1",
        "NaN",
        "[-Infinity, Infinity]",
        "18446744073709551615",
        "18446744073709551616",
        "-9223372036854775808",
        "-9223372036854775809",
        "0.1",
        "5e-324",
        "1.7976931348623157e308",
        "2.2250738585072014e-308",
        "[\"\\u00e9\\u0000\"]",
    ]
    .iter()
    .map(|x| json!(x))
    .collect();
    // (what failed, as a record may hold it: written by the program, or by hand, or broken)
    let now = 1_800_000_000.0_f64;
    let (fresh, old) = (now - 100.0, now - 8.0 * 86400.0);
    let tried: Vec<Value> = [
        String::new(),
        "[]".into(),
        "null".into(),
        "{}".into(),
        "\"abcd\"".into(),
        "not json".into(),
        format!("[[\"day\", \"2026-11-30\", 1, {fresh}], [\"look\", \"2026-W48\", 3, {fresh}]]"),
        format!("[[\"day\", \"x\", 1, {old}], [\"day\", \"y\", 2, {fresh}]]"),
        format!("[[\"day\", \"x\", \"2\", {fresh}]]"),
        format!("[[\"day\", \"x\", \" 2_0 \", {fresh}]]"),
        format!("[[\"day\", \"x\", \"2.5\", {fresh}], [\"day\", \"y\", 2, {fresh}]]"),
        format!("[[\"day\", \"x\", 2.7, {fresh}]]"),
        format!("[[\"day\", \"x\", true, {fresh}]]"),
        format!("[[\"day\", \"x\", null, {fresh}]]"),
        format!("[[\"day\", \"x\", 1, \"{fresh}\"]]"),
        "[[\"day\", \"x\", 1, null]]".into(),
        "[[\"day\", \"x\", 1, true]]".into(),
        "[[\"day\", \"x\", 1]]".into(),
        format!("[[\"day\", \"x\", 1, {fresh}, 5]]"),
        format!(
            "[[\"a\", \"b\", 1, {fresh}], [\"c\", \"d\", 2, {fresh}], [\"a\", \"b\", 5, {}]]",
            fresh + 1.0
        ),
        format!("[[[\"l\"], \"b\", 1, {fresh}]]"),
        format!("[[\"a\", {{}}, 1, {fresh}]]"),
        format!("[[\"a\", \"b\", 1, {fresh}], \"abcd\"]"),
        format!("[[\"a\", \"b\", 1, {fresh}], {{\"w\": 1, \"x\": 2, \"y\": 3, \"z\": 4}}]"),
        format!("[[\"a\", \"b\", 1, {old}], [\"c\", \"d\", null, {old}]]"),
    ]
    .iter()
    .map(|x| json!(x))
    .collect();
    json!({"tried": tried, "tried_now": now, "loads": loads, "keys": keys, "times": times, "one": ones, "ends": ends, "turns": turns, "sessions": sessions,
           "tell_args": [[900, 1800, 0], [200, 200, 6], [200, 200, 2], [10, 10, 1]], "rooms": [60000, 20000, 500, 10],
           "answers": answers, "tags": {"S1": "k1", "S2": "k2", "S3": "k3", "SS": "k-ss", "FI": "k-fi"}, "tidy": tidy, "bodies": bodies,
           "views": views, "cfgs": cfgs, "names": names, "named": named, "topics": topics, "finds": finds})
}

fn tried<T: serde::Serialize>(f: impl FnOnce() -> anyhow::Result<T>) -> Value {
    match f() {
        Ok(v) => json!(["ok", v]),
        Err(e) => json!(["err", shown(&e)]),
    }
}

fn session_of(v: &Value) -> Session {
    Session {
        id: v["id"].as_str().unwrap().into(),
        title: v["title"].as_str().unwrap().into(),
        kind: v["kind"].as_str().unwrap().into(),
        r#where: v["where"].as_str().unwrap().into(),
        turns: v["turns"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| Turn {
                at: t["at"].clone(),
                ask: t["ask"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|x| x.as_str().unwrap().to_string())
                    .collect(),
                reply: t["reply"].as_str().unwrap().into(),
            })
            .collect(),
        at: 0.0,
    }
}

fn flows_from(v: &Value) -> Vec<Flow> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|f| Flow {
            id: f["id"].as_str().unwrap().into(),
            name: f["name"].as_str().unwrap().into(),
            ask: f["ask"].as_str().unwrap().into(),
            on: f["on"].as_bool().unwrap(),
        })
        .collect()
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_str().unwrap().to_string())
        .collect()
}

/// The Rust's side of `pieces`.
fn pieces(c: &Value, dir: &Path) -> Value {
    let mut out = Map::new();
    let tb = Arc::new(Book::new(Some(&dir.join("tried-rs.db"))).unwrap());
    let now = c["tried_now"].as_f64().unwrap();
    out.insert(
        "tried".into(),
        c["tried"]
            .as_array()
            .unwrap()
            .iter()
            .map(|saved| {
                tried(|| {
                    tb.meta("review_tried", Some(saved.as_str().unwrap()))?;
                    let rv = Reviews::new(
                        tb.clone(),
                        Arc::new(|_| Ok(String::new())),
                        None,
                        None,
                        Some(Box::new(move || now)),
                    )?;
                    let got = lk(&rv.tried)
                        .0
                        .iter()
                        .map(|((a, b), (n, t))| json!([a, b, n, t]))
                        .collect::<Vec<_>>();
                    Ok(got)
                })
            })
            .collect(),
    );
    let keys: Vec<(&str, &str)> = c["keys"]
        .as_array()
        .unwrap()
        .iter()
        .map(|k| (k[0].as_str().unwrap(), k[1].as_str().unwrap()))
        .collect();
    out.insert(
        "days".into(),
        keys.iter()
            .map(|(s, k)| tried(|| Ok(days(s, k).map(|(a, b)| [iso(a), iso(b)]))))
            .collect(),
    );
    out.insert(
        "bounds".into(),
        keys.iter()
            .map(|(s, k)| tried(|| bounds(s, k).map(|(a, b)| [a, b])))
            .collect(),
    );
    out.insert(
        "label".into(),
        keys.iter().map(|(s, k)| tried(|| label(s, k))).collect(),
    );
    out.insert(
        "step".into(),
        keys.iter()
            .map(|(s, k)| tried(|| Ok([step(s, k, -1)?, step(s, k, 1)?])))
            .collect(),
    );
    out.insert(
        "parts".into(),
        keys.iter().map(|(s, k)| tried(|| parts(s, k))).collect(),
    );
    out.insert(
        "key_at".into(),
        c["times"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| json!(SPANS.map(|s| key_at(s, t.as_f64().unwrap()))))
            .collect(),
    );
    out.insert(
        "one".into(),
        c["one"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| json!(one(&x[0], x[1].as_u64().unwrap() as usize)))
            .collect(),
    );
    out.insert(
        "ends".into(),
        c["ends"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| {
                json!(ends(
                    x[0].as_str().unwrap(),
                    x[1].as_u64().unwrap() as usize
                ))
            })
            .collect(),
    );
    out.insert(
        "turns".into(),
        c["turns"]
            .as_array()
            .unwrap()
            .iter()
            .map(|rows| {
                let rows: Vec<Row> = rows
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|r| r.as_object().unwrap().clone())
                    .collect();
                json!(
                    turns(&rows)
                        .iter()
                        .map(|t| json!({"at": t.at, "ask": t.ask, "reply": t.reply}))
                        .collect::<Vec<_>>()
                )
            })
            .collect(),
    );
    let sessions: Vec<Vec<(String, Session)>> = c["sessions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|ss| {
            ss.as_array()
                .unwrap()
                .iter()
                .map(|x| (x[0].as_str().unwrap().to_string(), session_of(&x[1])))
                .collect()
        })
        .collect();
    out.insert(
        "tell".into(),
        sessions
            .iter()
            .map(|ss| {
                json!(
                    c["tell_args"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|a| {
                            let n = |i: usize| a[i].as_u64().unwrap() as usize;
                            tell(ss, n(0), n(1), n(2))
                        })
                        .collect::<Vec<_>>()
                )
            })
            .collect(),
    );
    out.insert(
        "fit".into(),
        sessions
            .iter()
            .map(|ss| {
                json!(
                    c["rooms"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|r| fit(ss, r.as_u64().unwrap() as usize))
                        .collect::<Vec<_>>()
                )
            })
            .collect(),
    );
    let tags: HashMap<String, String> = c["tags"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(k, v)| (k.clone(), v.as_str().unwrap().to_string()))
        .collect();
    out.insert(
        "answer".into(),
        c["answers"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| {
                let s = s.as_str().unwrap();
                let mut got = tried(|| answer(s));
                if got[0] == "ok" {
                    let tidied = tried(|| tidy(&answer(s)?, &tags));
                    got.as_array_mut().unwrap().push(tidied);
                }
                got
            })
            .collect(),
    );
    out.insert(
        "loads".into(),
        c["loads"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| tried(|| loads(s.as_str().unwrap())))
            .collect(),
    );
    out.insert(
        "tidy".into(),
        c["tidy"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| tried(|| tidy(r, &tags)))
            .collect(),
    );
    out.insert(
        "tell_body".into(),
        c["bodies"]
            .as_array()
            .unwrap()
            .iter()
            .map(|b| json!([240, 80, 1].map(|n| tried(|| tell_body(b, None, n)))))
            .collect(),
    );
    out.insert(
        "text_of".into(),
        c["views"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| json!(["zh", "en"].map(|lang| tried(|| text_of(v, lang)))))
            .collect(),
    );
    out.insert(
        "flows_of".into(),
        c["cfgs"]
            .as_array()
            .unwrap()
            .iter()
            .map(|cfg| {
                json!(["zh", "en"].map(|lang| serde_json::to_value(flows_of(cfg, lang)).unwrap()))
            })
            .collect(),
    );
    out.insert(
        "own_words".into(),
        c["names"]
            .as_array()
            .unwrap()
            .iter()
            .map(|n| json!(own_words(n.as_array().unwrap())))
            .collect(),
    );
    out.insert(
        "named".into(),
        c["named"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| json!(named(x[0].as_str().unwrap(), &strings(&x[1]))))
            .collect(),
    );
    out.insert(
        "tidy_topics".into(),
        c["topics"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| {
                json!(tidy_topics(
                    &x[0],
                    &flows_from(&x[1]),
                    &strings(&x[2]),
                    x[3].as_u64().unwrap() as usize
                ))
            })
            .collect(),
    );
    out.insert(
        "tidy_finds".into(),
        c["finds"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| {
                tried(|| {
                    let got = tidy_finds(&x[0], x[1].as_u64().unwrap() as usize)?;
                    let mut got: Vec<(usize, Vec<Value>)> = got.into_iter().collect();
                    got.sort_by_key(|(i, _)| *i);
                    Ok(got)
                })
            })
            .collect(),
    );
    out.insert(
        "templates".into(),
        json!([
            *DAY,
            *PARTS,
            LOOK_PLAN,
            LOOK_RUN,
            FLOWS,
            PLAIN.to_vec(),
            HARNESS,
            STATE
                .map(|(k, v)| (k, v))
                .iter()
                .cloned()
                .collect::<HashMap<_, _>>(),
            TASK.iter().cloned().collect::<HashMap<_, _>>(),
            WHAT.map(|(k, (a, b))| (k, [a, b]))
                .iter()
                .cloned()
                .collect::<HashMap<_, _>>(),
            LISTS,
            SPANS,
            KEY.iter().cloned().collect::<HashMap<_, _>>()
        ]),
    );
    Value::Object(out)
}

#[test]
fn the_pieces_give_what_the_python_gives() {
    let (_t, dir) = tmp();
    let c = cases();
    let cf = dir.join("cases.json");
    std::fs::write(&cf, dumps(&c, false)).unwrap();
    // (read with the Python's reading of JSON: serde_json's own may miss a float's last digit)
    let py = loads(&python(&dir, &[&cf], "pieces")).unwrap();
    let rs = pieces(&c, &dir);
    for (k, v) in py.as_object().unwrap() {
        if k == "templates" {
            continue;
        }
        same(k, rs.get(k).unwrap_or(&Value::Null), v);
    }
    // (the templates and tables: dicts the Python writes in their order, here compared by their items)
    let (pt, rt) = (&py["templates"], &rs["templates"]);
    for i in 0..pt.as_array().unwrap().len() {
        let norm = |v: &Value| -> Value {
            match v {
                Value::Object(o) => {
                    let mut items: Vec<(String, String)> = o
                        .iter()
                        .map(|(k, v)| (k.clone(), dumps(v, false)))
                        .collect();
                    items.sort();
                    json!(items)
                }
                other => other.clone(),
            }
        };
        same(&format!("templates[{i}]"), &norm(&rt[i]), &norm(&pt[i]));
    }
    // (and the cases met what they were meant to: errors of every kind the reading of JSON has)
    let all = dumps(&rs["answer"], false);
    for e in [
        "Expecting value",
        "Expecting ',' delimiter",
        "Expecting ':' delimiter",
        "Expecting property name enclosed in double quotes",
        "Unterminated string starting at",
        "Invalid control character at",
        "Invalid \\\\escape",
        "Invalid \\\\uXXXX escape",
        "not JSON",
    ] {
        assert!(all.contains(e), "{e} not met");
    }
    // (fixed in 0.45.1: an answer is no longer refused for what follows its first whole value; "Extra data" is met
    // where JSON is read whole, and the answers that would have met it were met)
    assert!(dumps(&rs["loads"], false).contains("Extra data"));
    let mut followed = 0;
    for (s, got) in c["answers"]
        .as_array()
        .unwrap()
        .iter()
        .zip(rs["answer"].as_array().unwrap())
    {
        let s = s.as_str().unwrap();
        let (Some(i), Some(j)) = (s.find('{'), s.rfind('}')) else {
            continue;
        };
        if j > i
            && loads(&s[i..=j]).is_err_and(|e| shown(&e).starts_with("JSONDecodeError: Extra data"))
        {
            followed += 1;
            assert_eq!(got[0], "ok", "{s}");
        }
    }
    assert!(
        followed > 100,
        "{followed} answers with more after their JSON"
    );
    assert!(dumps(&rs["loads"], false).contains("Unexpected UTF-8 BOM (decode using utf-8-sig)"));
}
