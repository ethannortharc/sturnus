"""The Python's side of the cross tests of `pages` (crates/deck/tests/pages_cross.rs): reference/sturnus loaded as
its tests load it, with Tailscale, the sign-in and the lookup of names replaced by stand-ins, as test_app.py's Relay
does. Nothing real is reached: addresses are this machine's own, names are looked up in a table of the test's own.

    python3 pages_side.py <sturnus> table <cases.json> <out.json>     every pure function on a table of cases
    python3 pages_side.py <sturnus> probe <cases.json> <out.json>     web_probe on addresses the Rust test serves
    python3 pages_side.py <sturnus> through <to.json> <wait> <timeout> the Python's Through, in front of the test's far
                                                                      side: its port on the first line; until stdin ends
    python3 pages_side.py <sturnus> tlspage <dir>                     a page that speaks https with a certificate of
                                                                      its own making: its port; until stdin ends

Run with STURNUS_CONF, STURNUS_CACHE, AMAIL_HOME, STURNUS_TASKS and HOME in a temporary folder.
"""
import email.message
import http.client
import importlib.machinery
import importlib.util
import io
import ipaddress
import json
import os
import socket
import ssl
import subprocess
import sys
import threading
import time
import types

loader = importlib.machinery.SourceFileLoader('sturnus', sys.argv[1])
S = importlib.util.module_from_spec(importlib.util.spec_from_loader('sturnus', loader))
loader.exec_module(S)
MODE = sys.argv[2]
HOST, OWNER = 'box.example-net.ts.net', 'me@example.invalid'

# (the names of the test, and where each is: anything else is no name; nothing is asked of the network)
NAMES = {'nas.home.example': ['192.168.1.9'], 'both.example': ['192.168.1.9', '198.51.100.34'], 'public.example': ['198.51.100.34'],
         'six.home.example': ['fd00::9'], 'app.home.example': ['127.0.0.1'], 'mapped.example': ['::ffff:10.0.0.1'],
         'linklocal.example': ['169.254.3.3'], 'away.example': ['203.0.113.5']}


REAL = socket.getaddrinfo


def lookup(host, port, *a, **k):
    if host in NAMES:
        return [(socket.AF_INET6 if ':' in a_ else socket.AF_INET, socket.SOCK_STREAM, 6, '', (a_, port)) for a_ in NAMES[host]]
    try:
        ipaddress.ip_address(host)
        return REAL(host, port, *a, **k)  # (an address: nothing is looked up)
    except ValueError:
        pass
    if host == 'localhost':
        return REAL(host, port, *a, **k)  # (this machine's own name: from its hosts file)
    raise socket.gaierror(8, 'nodename nor servname provided, or not known')


S.socket.getaddrinfo = lookup
S.ACCESS_ = types.SimpleNamespace(check=lambda sid: sid == 'good')
S.tailnet_login = lambda ip: None


def raised(f):
    try:
        return f()
    except Exception as e:
        return 'raise:' + type(e).__name__


def message(pairs):
    m = email.message.Message()
    for k, v in pairs:
        m[k] = v
    return m


def deck(cfg, ts):
    """A deck as test_app.py's Relay makes one: its settings, and Tailscale's word as TS says it."""
    S.tailscale = (lambda: ['ts']) if ts.get('tailscale') else (lambda: None)
    S.tailnet_self = lambda: (ts.get('name'), ts.get('owner'))
    S._tailnet.clear()
    S._tailnet.update(at=time.time(), name=ts.get('name'), owner=ts.get('owner'), ips=list(ts.get('ips') or []))
    S.DRY = bool(ts.get('dry'))
    serve = ts.get('serve')
    S.run = lambda argv, timeout=10, **kw: subprocess.CompletedProcess(argv, 0, json.dumps(serve), '') if serve is not None else subprocess.CompletedProcess(argv, 1, '', 'no answer')
    S._serve.update(at=0, cfg=None)
    d = types.SimpleNamespace(cfg=cfg, relay_lock=threading.RLock(), throughs={})
    for name in ('web_way', 'origin_of', 'is_deck', 'is_near', 'ports_taken'):
        setattr(d, name, types.MethodType(getattr(S.Deck, name), d))
    return d


def table(cases):
    out = {}
    out['frame_source_ok'] = [raised(lambda: S.frame_source_ok(*c)) for c in cases['frame_source_ok']]
    out['frame_ok'] = [raised(lambda: S.frame_ok(message(c[0]), c[1], c[2])) for c in cases['frame_ok']]
    out['frame_passed'] = [raised(lambda: S.frame_passed(*c)) for c in cases['frame_passed']]

    def origins(c):
        S._tailnet.clear()
        S._tailnet.update(name=c[2], ips=c[3])
        return S.deck_origins(c[0], c[1])
    out['deck_origins'] = [origins(c) for c in cases['deck_origins']]
    S._near.clear()
    out['way_to'] = [raised(lambda: (lambda t: list(t) if t else t)(S.way_to(u))) for u in cases['way_to']]
    out['near_addrs'] = [[list(x) for x in S.near_addrs(h, p)] for h, p in cases['near_addrs']]
    S.RELAYS = os.path.join(os.environ['HOME'], 'relays.json')
    reads = []
    for text in cases['relays_read']:
        if text is None:
            if os.path.exists(S.RELAYS):
                os.remove(S.RELAYS)
        else:
            with open(S.RELAYS, 'w', encoding='utf-8') as f:
                f.write(text)
        reads.append([[k, {**v, 'to': list(v['to'])}] for k, v in S.relays_read().items()])
    out['relays_read'] = reads
    writes = []
    for d in cases['relays_write']:
        S.relays_write(d)
        with open(S.RELAYS, encoding='utf-8') as f:
            writes.append(f.read())
    out['relays_write'] = writes
    out['serve_ways'] = [(lambda w: [sorted([a, b] for a, b in w[0].items()), sorted(w[1])])(S.serve_ways(c)) for c in cases['serve_ways']]

    def head(raw):
        try:
            m = http.client.parse_headers(io.BytesIO(raw.encode('latin-1')))
        except http.client.LineTooLong as e:
            return 'raise:LineTooLong:' + str(e)
        except http.client.HTTPException as e:
            return 'raise:HTTPException:' + str(e)
        return [list(x) for x in m.items()]
    out['headers'] = [head(raw) for raw in cases['headers']]
    def reach(c):
        cfg, name, ips, code = c
        S.tailnet_self = lambda: (name, None)
        S._tailnet.clear()
        S._tailnet.update(at=time.time(), name=name, ips=list(ips))
        return [list(S.pair_link(cfg, code)), S.tailnet_urls(cfg)]
    out['reach'] = [reach(c) for c in cases['reach']]
    decks = []
    for c in cases['deck']:
        d = deck(c['cfg'], c['ts'])
        decks.append({'is_deck': [d.is_deck(u) for u in c['urls']], 'is_near': [d.is_near(u) for u in c['urls']],
                      'origin_of': [(lambda o: list(o) if o else o)(d.origin_of(o)) for o in c['origins']],
                      'web_way': [[d.web_way(u, o) for o in c['origins']] for u in c['urls']]})
    out['deck'] = decks
    return out


def probe(cases):
    out = []
    for c in cases:
        S.WEB_SECONDS = c.get('seconds', 5)
        r = S.web_probe(c['url'], c.get('origin', ''), verify=c.get('verify', True), owns=c.get('owns', ()))
        out.append(r)
    return out


def tlspage(folder):
    made = subprocess.run(['openssl', 'req', '-x509', '-newkey', 'rsa:2048', '-nodes', '-keyout', f'{folder}/k.pem', '-out', f'{folder}/c.pem',
                           '-days', '2', '-subj', '/CN=localhost'], capture_output=True)
    if made.returncode != 0:
        print('no', flush=True)
        return
    ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    ctx.load_cert_chain(f'{folder}/c.pem', f'{folder}/k.pem')
    srv = socket.socket()
    srv.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    srv.bind(('127.0.0.1', 0))
    srv.listen(16)

    def one(c):
        try:
            c = ctx.wrap_socket(c, server_side=True)
            f, lines = c.makefile('rb'), []
            while True:
                line = f.readline().decode('latin-1')
                if line in ('\r\n', '\n', ''):
                    break
                lines.append(line.rstrip('\r\n'))
            hs = {k.strip().lower(): v.strip() for k, _, v in (x.partition(':') for x in lines[1:])}
            body = f.read(int(hs['content-length'])) if hs.get('content-length') else b''
            path = lines[0].split(' ')[1] if lines else ''
            if path == '/away':
                c.sendall(f'HTTP/1.1 302 Found\r\nLocation: https://127.0.0.1:{srv.getsockname()[1]}/next?a=1\r\nContent-Length: 0\r\n\r\n'.encode())
            else:
                data = json.dumps({'line': lines[0] if lines else '', 'headers': hs, 'body': body.decode('latin-1')}).encode()
                c.sendall(b'HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: %d\r\n\r\n' % len(data) + data)
        except (OSError, ValueError):
            pass
        finally:
            c.close()

    def loop():
        while True:
            try:
                c, _ = srv.accept()
            except OSError:
                return
            threading.Thread(target=one, args=(c,), daemon=True).start()
    threading.Thread(target=loop, daemon=True).start()
    print(srv.getsockname()[1], flush=True)
    sys.stdin.read()


def through(to, wait, timeout):
    S.tailnet_self = lambda: (HOST, OWNER)
    S._tailnet.clear()
    S._tailnet.update(at=time.time(), name=HOST, owner=OWNER, ips=[])
    S.THROUGH_WAIT = wait
    t = {'at': 0}
    handler = type('ThroughTo', (S.Through,), {'to': tuple(to), 'slots': threading.BoundedSemaphore(S.THROUGH_AT_ONCE), 'live': set(), 'used': t,
                                               'deck': (7788, 7443), 'timeout': timeout})
    srv = S.ThroughServer(('127.0.0.1', 0), handler)
    threading.Thread(target=srv.serve_forever, daemon=True).start()
    print(srv.server_address[1], flush=True)
    sys.stdin.read()


if MODE == 'table':
    with open(sys.argv[3], encoding='utf-8') as f:
        result = table(json.load(f))
    with open(sys.argv[4], 'w', encoding='utf-8') as f:
        json.dump(result, f, ensure_ascii=False)
elif MODE == 'probe':
    with open(sys.argv[3], encoding='utf-8') as f:
        result = probe(json.load(f))
    with open(sys.argv[4], 'w', encoding='utf-8') as f:
        json.dump(result, f, ensure_ascii=False)
elif MODE == 'through':
    with open(sys.argv[3], encoding='utf-8') as f:
        to = json.load(f)
    through(to, float(sys.argv[4]), float(sys.argv[5]))
elif MODE == 'tlspage':
    tlspage(sys.argv[3])
