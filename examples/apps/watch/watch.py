#!/usr/bin/env python3
"""watch.py: a small monitor, as an example of a Sturnus app.

It asks a few addresses whether they answer (targets.txt beside this file, one address a line), shows how they stand
on a page of its own, and says so to Sturnus when that changes: `ok` when all answer, `alert` when one stopped. Only
Python's own library is used.

Hand it to Sturnus from this folder:

    amail app add --name watch --run "python3 watch.py" --start

Sturnus gives it its port as PORT and its name as STURNUS_APP_NAME, starts it again when it ends, and shows its page
on the desk. After a change to this file: amail app deploy watch

Agents can use it too, by three tools at /mcp beside the page: `status` (reads: how each address answered at the last
look), `look_now` (changes: ask them again now, or only one) and `forget` (cannot be undone: drop what was recorded
of an address, since when it answers or not). For that the kit must lie beside this file: one more command in this
folder, `amail app kit`, puts sturnus_app.py here. Without it, the page alone, as before.
"""
import html, json, os, subprocess, sys, threading, time, urllib.request
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

try:
    from sturnus_app import Tools   # (the kit, beside this file once `amail app kit` put it there)
except ImportError:
    Tools = None
    os.environ.pop('STURNUS_APP_KEY', None)   # (no tools to guard: the key is not passed on to `amail` either)

HERE = os.path.dirname(os.path.abspath(__file__))
PORT = int(os.environ.get('PORT') or 8000)
EVERY = float(os.environ.get('WATCH_EVERY') or 15)
state, lock = {}, threading.Lock()   # address -> {up, ms, since, checked, why}


def targets():
    try:
        with open(os.path.join(HERE, 'targets.txt'), encoding='utf-8') as f:
            return [l.strip() for l in f if l.strip() and not l.lstrip().startswith('#')][:50]
    except OSError:
        return []


def ask(url):
    t0 = time.time()
    try:
        with urllib.request.urlopen(urllib.request.Request(url, headers={'User-Agent': 'watch'}), timeout=5) as r:
            r.read(1)
        return True, round((time.time() - t0) * 1000), ''
    except Exception as e:   # (whatever went wrong, it does not answer)
        return False, 0, str(getattr(e, 'reason', e))[:120]


def tell(level, text):
    """Say how things stand to Sturnus; a line on the terminal when this runs by itself."""
    print(f'[{level}] {text}', flush=True)
    if os.environ.get('STURNUS_APP_NAME'):
        try:
            subprocess.run(['amail', 'app', 'tell', '--level', level, text], timeout=10, check=False)
        except (OSError, subprocess.TimeoutExpired):
            pass


def look_at(urls):
    """Ask URLS once and note how each answered."""
    now = time.time()
    for url in urls:
        up, ms, why = ask(url)
        with lock:
            was = state.get(url)
            state[url] = {'up': up, 'ms': ms, 'why': why, 'checked': now,
                          'since': was['since'] if was and was['up'] == up else now}


def look():
    said = None
    while True:
        urls = targets()
        look_at(urls)
        with lock:
            for url in [u for u in state if u not in urls]:
                del state[url]
            down = [u for u in urls if u in state and not state[u]['up']]   # (forget() may have dropped one)
        now_said = ('alert', f'{len(down)} of {len(urls)} do not answer: ' + ', '.join(down)[:200]) if down \
            else ('ok', f'all {len(urls)} answer') if urls else ('info', 'nothing to watch: put addresses in targets.txt')
        if now_said != said:
            said = now_said
            tell(*said)
        time.sleep(EVERY)


PAGE = """<!doctype html><html lang="en"><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<title>watch</title><style>
:root { color-scheme: light dark; --ink: #17191e; --mut: #666c78; --hair: rgba(20, 24, 34, .1); --up: #3c9471; --down: #c8822c; --bg: #f3f4f6; --card: #fff; }
@media (prefers-color-scheme: dark) { :root { --ink: #eceef3; --mut: #9da3af; --hair: rgba(255, 255, 255, .1); --bg: #111318; --card: #1a1d24; } }
body { margin: 0; padding: 28px clamp(16px, 4vw, 44px); background: var(--bg); color: var(--ink); font: 14px/22px -apple-system, "Inter", "PingFang SC", sans-serif; }
h1 { margin: 0 0 2px; font-size: 20px; font-weight: 650; } p { margin: 0 0 18px; color: var(--mut); }
table { width: 100%; border-collapse: collapse; background: var(--card); border-radius: 14px; overflow: hidden; }
th, td { padding: 10px 16px; text-align: left; border-top: 1px solid var(--hair); overflow-wrap: anywhere; }
th { border-top: 0; font-size: 12px; font-weight: 500; color: var(--mut); } td.n { font-variant-numeric: tabular-nums; white-space: nowrap; }
i { display: inline-block; width: 9px; height: 9px; margin-right: 9px; border-radius: 50%; background: var(--up); } tr.down i { background: var(--down); } tr.down td:first-child { font-weight: 600; }
small { color: var(--mut); }
</style><h1>watch</h1><p>__SUM__</p><table><tr><th>Address</th><th>Answers in</th><th>For</th></tr>__ROWS__</table>
<script>setTimeout(() => location.reload(), 10000)</script></html>"""


def snapshot():
    with lock:
        return {u: dict(v) for u, v in state.items()}


# The tools an agent can use (with the kit beside this file). A call runs in a thread of the page's server, beside
# the loop above: what they share is under `lock`.

def status() -> dict:
    """How each address answered at the last look: whether it answers, in how many ms, since when, and why not."""
    return {'at': time.time(), 'targets': snapshot()}


def look_now(only: str = '') -> str:
    """Ask the addresses again now (ONLY: one of them, as written in targets.txt)."""
    urls = targets()
    if only:
        if only not in urls:
            raise ValueError(f'not in targets.txt: {only[:200]}')
        urls = [only]
    look_at(urls)
    with lock:
        down = [u for u in urls if not state.get(u, {}).get('up')]
    return f'{len(urls) - len(down)} of {len(urls)} answer' + (': no answer from ' + ', '.join(down) if down else '')


def forget(address: str) -> str:
    """Forget what was recorded of ADDRESS: whether it answered and since when. The next look starts it anew."""
    with lock:
        if state.pop(address, None) is None:
            raise ValueError(f'nothing is recorded of {address[:200]}')
    return f'forgot {address}'


tools = Tools('watch', version='2') if Tools else None
if tools:
    tools.reads(status)
    tools.changes(look_now)
    tools.cannot_be_undone(forget)


def ago(s):
    return f'{int(s)} s' if s < 90 else f'{int(s / 60)} min' if s < 5400 else f'{s / 3600:.1f} h'


class Page(BaseHTTPRequestHandler):
    timeout = 30   # (a client that says nothing does not hold a thread)

    def log_message(self, *a):   # (one line a request would fill the log: only what changes is printed)
        pass

    def do_POST(self):   # (only the tools' address takes more than GET)
        if not (tools and tools.handles(self)):
            self.send_error(404)

    do_PUT = do_PATCH = do_DELETE = do_OPTIONS = do_POST

    def do_GET(self):
        if tools and tools.handles(self):
            return
        snap = snapshot()
        if self.path.split('?')[0] == '/status.json':
            body, kind = json.dumps({'at': time.time(), 'targets': snap}).encode(), 'application/json'
        else:
            now, down = time.time(), [u for u, v in snap.items() if not v['up']]
            rows = ''.join(
                f'<tr class="{"" if v["up"] else "down"}"><td><i></i>{html.escape(u)}'
                f'{"" if v["up"] else "<br><small>" + html.escape(v["why"]) + "</small>"}</td>'
                f'<td class="n">{str(v["ms"]) + " ms" if v["up"] else "no answer"}</td><td class="n">{ago(now - v["since"])}</td></tr>'
                for u, v in sorted(snap.items(), key=lambda kv: (kv[1]['up'], kv[0])))
            summed = (f'{len(down)} of {len(snap)} do not answer' if down else f'All {len(snap)} answer') if snap \
                else 'Nothing to watch yet: put addresses in targets.txt, one a line.'
            body = PAGE.replace('__SUM__', html.escape(summed)).replace('__ROWS__', rows).encode()
            kind = 'text/html; charset=utf-8'
        self.send_response(200)
        self.send_header('Content-Type', kind)
        self.send_header('Content-Length', str(len(body)))
        self.send_header('Cache-Control', 'no-store')
        self.end_headers()
        self.wfile.write(body)


if __name__ == '__main__':
    threading.Thread(target=look, daemon=True).start()
    server = ThreadingHTTPServer(('127.0.0.1', PORT), Page)
    print(f'watch: http://127.0.0.1:{server.server_address[1]}/' + (' (tools at /mcp)' if tools else ''), flush=True)
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        sys.exit(0)
