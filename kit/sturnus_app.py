'''sturnus_app.py: the kit that gives a small web app tools an agent can use (Sturnus app kit 1).

© 2026 Ethan H.B. Zhou

MIT License, as Sturnus. One file, Python's own library only, Python 3.8 or later. It lies beside the app
(`amail app kit` puts it there) and is imported from there: nothing is installed.

What it gives an app: one address beside its page, `/mcp`, where an agent finds the app's tools and uses them, in
the protocol agent programs speak (MCP, revision 2026-07-28, over HTTP: one POST, one JSON answer, no session).
Safe by default: closed until a key is set, the key on every request, no browser, arguments held against what the
tool declared, a body of 1 MB at most, a tool that fails says one line, 60 calls a minute.

    from sturnus_app import Tools

    tools = Tools("watch", version="1.2")

    @tools.reads
    def status() -> dict:
        """How each address answered at the last look."""
        return {"up": 11, "down": ["nas"]}

    @tools.changes
    def look_now(only: str = "") -> str:
        """Ask the addresses again now (ONLY: one of them)."""
        ...

    @tools.cannot_be_undone
    def forget(before: str) -> str:
        """Drop what was recorded before the day BEFORE (YYYY-MM-DD)."""
        ...

A tool is a plain function. Its name is the function's name. What an agent is told it does is the first paragraph
of its docstring (a tool without one is refused). Its arguments are its parameters, typed by their annotations
(str, int, float, bool, list, dict; none: str) and needed when they have no default. Its kind is the decorator:
`reads` (gives data, changes nothing), `changes` (something that can be changed back), `cannot_be_undone`. What it
returns: text as it is; a dict or a list as JSON (a dict also as structured content); None as "done". What it
raises makes a failed call: the agent gets the first line, the trace goes to stderr. A tool can be called from
several threads at once: guard what it shares.

Three ways to plug it in:

    tools.serve(page=my_page)       # a whole server: the tools at /mcp, my_page(handler) for every other path;
                                    # on 127.0.0.1, its port from $PORT
    if tools.handles(self): return  # the first line of each do_GET / do_POST / do_DELETE of an http.server
                                    # handler of your own; a request for another path is left untouched
    tools.answer(method, path, headers, body)
                                    # any other server: the (status, headers, body) to send, or None when the
                                    # path is not the tools'. Refuse a Content-Length over 1 MB before reading.

What it reads from the environment:

    STURNUS_APP_KEY        the key, 32 characters at least. Taken out of the environment when Tools() is made,
                           so that the programs the app starts do not inherit it.
    STURNUS_APP_KEY_FILE   else: a file holding the key, as a line STURNUS_APP_KEY=... or alone. Read again when
                           it changes, so a new key needs no restart. Taken out of the environment too.
    PORT                   the port, for serve() when it is given none.

With no key, every request to the tools is answered 503 and no tool runs. A client sends `Authorization: Bearer
KEY`. The contract in full, for an app in another language too: docs/apps-for-agents.md in Sturnus.
'''
import base64
import hmac
import inspect
import json
import os
import re
import socket
import sys
import threading
import time
import traceback
from collections import deque
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import urlsplit

KIT = "1"
__all__ = ["Tools", "KIT"]

PROTOCOL = "2026-07-28"
# (agent programs of before July 2026: answered as they speak, without the headers of the new revision)
LEGACY = ("2025-11-25", "2025-06-18", "2025-03-26")
MAX_BODY = 1024 * 1024
MIN_KEY = 32
READ_TIMEOUT = 30.0   # (seconds a client may stay silent before its connection is dropped)
HEAD_WAIT = 10.0      # (seconds a request's line and headers may take in all: a byte now and then does not hold it)
LINGER = 2.0          # (seconds a refused client is given to finish sending, so that it reads the refusal)
MAX_CLIENTS = 32      # (connections serve() holds at once: each has a thread until its request is said)
MAX_DIGITS = 40       # (a whole number in a request: Python takes seconds to read one of a million digits)

# The key (or where its file is) taken out of the environment by the first Tools(): a second Tools() in the same
# program finds it here.
_env_key = None
_env_key_file = None
_clock = time.monotonic
_TWICE = object()     # (a header given more than once: it fits nothing)

_TYPES = {str: "string", int: "integer", float: "number", bool: "boolean", list: "array", dict: "object"}
_BY_NAME = {t.__name__: t for t in _TYPES}
_WORDS = {str: "text", int: "a whole number", float: "a number", bool: "true or false", list: "a list",
          dict: "an object"}
_KINDS = {
    "reads": {"readOnlyHint": True},
    "changes": {"readOnlyHint": False, "destructiveHint": False},
    "cannot be undone": {"readOnlyHint": False, "destructiveHint": True},
}
_NAME = re.compile(r"[A-Za-z0-9_.-]{1,128}")
_LENGTH = re.compile(r"[0-9]{1,16}")


class Tools:
    """An app's tools and the one address they are offered at."""

    def __init__(self, name, version="0", path="/mcp", origins=(), limit=60):
        global _env_key, _env_key_file
        if not isinstance(path, str) or not path.startswith("/"):
            raise ValueError("the tools' path begins with /")
        if isinstance(limit, bool) or not isinstance(limit, int) or limit < 1:
            raise ValueError("limit is a number of calls a minute, 1 or more")
        self.name, self.version, self.path, self.limit = str(name), str(version), path, limit
        self.origins = frozenset([origins] if isinstance(origins, str) else origins)
        self._tools = {}
        self._lock = threading.Lock()
        self._calls = deque()
        self._file = (None, None)   # (what the key file was when read, the key it held)
        self._warned = set()
        # (the key leaves the environment at once, and so does where its file is: an app starts programs, and they
        # would inherit them)
        if "STURNUS_APP_KEY" in os.environ:
            _env_key = os.environ.pop("STURNUS_APP_KEY")
        if "STURNUS_APP_KEY_FILE" in os.environ:
            _env_key_file = os.environ.pop("STURNUS_APP_KEY_FILE")
        self._env_key = _env_key
        self._key_file = _env_key_file

    # -- declaring tools

    def reads(self, fn):
        """A tool that gives data and changes nothing."""
        return self._declare(fn, "reads")

    def changes(self, fn):
        """A tool that changes something that can be changed back."""
        return self._declare(fn, "changes")

    def cannot_be_undone(self, fn):
        """A tool whose doing cannot be undone."""
        return self._declare(fn, "cannot be undone")

    def _declare(self, fn, kind):
        name = getattr(fn, "__name__", "")
        if not callable(fn) or not _NAME.fullmatch(name):
            raise ValueError("a tool is a function whose name is letters, digits, _ . - (128 at most): %r" % (fn,))
        if name in self._tools:
            raise ValueError("two tools are named %s" % name)
        description = " ".join(re.split(r"\n\s*\n", inspect.getdoc(fn) or "", maxsplit=1)[0].split())
        if not description:
            raise ValueError("the tool %s has no docstring: its first paragraph is what an agent is told it does"
                             % name)
        params, props, required = {}, {}, []
        for p in inspect.signature(fn).parameters.values():
            if p.kind not in (p.POSITIONAL_OR_KEYWORD, p.KEYWORD_ONLY):
                raise ValueError("the tool %s: *args, **kwargs and positional-only arguments cannot be named by an "
                                 "agent (%s)" % (name, p.name))
            kind_of = _type_of(name, p)
            schema = {"type": _TYPES[kind_of]}
            nullable = p.default is None
            if p.default is p.empty:
                required.append(p.name)
            else:
                if nullable:
                    schema["type"] = [schema["type"], "null"]
                try:
                    schema["default"] = json.loads(json.dumps(p.default, allow_nan=False))
                except (TypeError, ValueError):
                    pass
            params[p.name] = (kind_of, p.default is p.empty, nullable)
            props[p.name] = schema
        schema = {"type": "object", "properties": props, "additionalProperties": False}
        if required:
            schema["required"] = required
        self._tools[name] = _Tool(fn, name, kind, description, params, schema)
        return fn

    # -- plugging in

    def answer(self, method, path, headers, body):
        """What to answer a request: (status, headers, body), or None when PATH is not the tools' address."""
        if not self._mine(path):
            return None
        h = _Headers(headers)
        refused = self._refusal(method, h)
        if refused:
            return refused
        body = bytes(body or b"")
        if len(body) > MAX_BODY:
            return _plain(413, "the body is over 1 MB")
        if len(body) != int(h.one("content-length")):
            return _plain(400, "the body is not as long as its Content-Length says")
        return self._protocol(h, body)

    def handles(self, handler):
        """For an http.server handler: answer when the request is for the tools' address, else False and nothing
        of the request read or written."""
        path = handler.path
        if not self._mine(path):
            return False
        try:
            handler.connection.settimeout(READ_TIMEOUT)
        except (AttributeError, OSError):
            pass
        refused = self._refusal(handler.command, _Headers(handler.headers))
        if refused:
            # (refused before the body: it is never read, and the connection cannot be used again)
            _send(handler, refused, close=True)
            _linger(handler)
            return True
        length, body = int(handler.headers.get("Content-Length")), bytearray()
        try:
            while len(body) < length:
                chunk = handler.rfile.read(length - len(body))
                if not chunk:
                    break
                body += chunk
        except OSError:
            pass
        if len(body) < length:
            # (the client stopped sending, or fell silent: there is no one to answer)
            handler.close_connection = True
            return True
        _send(handler, self.answer(handler.command, path, handler.headers, bytes(body)))
        return True

    def serve(self, port=None, page=None, host="127.0.0.1"):
        """A whole server: the tools at their address, PAGE(handler) for every other path. Runs until ended."""
        server = self._server(port, page, host)
        shown = "[%s]" % host if ":" in host else host
        sys.stderr.write("%s: http://%s:%d/ (tools at %s)\n" % (self.name, shown, server.server_address[1], self.path))
        sys.stderr.flush()
        try:
            server.serve_forever()
        except KeyboardInterrupt:
            pass
        finally:
            server.server_close()

    def _server(self, port, page, host):
        if port is None:
            if not os.environ.get("PORT"):
                raise ValueError("no port: give serve() one or set PORT")
            port = int(os.environ["PORT"])
        tools = self

        class Handler(BaseHTTPRequestHandler):
            timeout = READ_TIMEOUT   # (a client that says nothing does not hold a thread for ever)
            server_version, sys_version = "app", ""

            # (nor one that says a byte now and then: the line and the headers of each request within HEAD_WAIT, or
            # the connection is closed. Its body has a time of its own, and a tool's running is not cut)
            def handle_one_request(self):
                timer = threading.Timer(HEAD_WAIT, self._head_late)
                timer.daemon = True
                self._head_timer = timer
                timer.start()
                try:
                    super().handle_one_request()
                finally:
                    timer.cancel()

            def _head_late(self):
                try:
                    self.connection.shutdown(socket.SHUT_RDWR)
                except OSError:
                    pass

            def parse_request(self):
                done = super().parse_request()
                self._head_timer.cancel()
                return done

            # (one line a request: the method, the path up to its `?`, the status. Whoever reaches the port chooses
            # the words of a request, a page in the person's browser too, and an app's log is read by agents: so
            # nothing of the request goes into it but that path, cut, and only its plain characters)
            def log_request(self, code="-", size="-"):
                # (a request that could not be read has no method and no path: `log_error` has said it)
                if getattr(self, "command", None) and getattr(self, "path", None):
                    sys.stderr.write("%s %s %s\n" % (_shown(self.command, 10), _shown(self.path.split("?")[0], 120),
                                                     getattr(code, "value", code)))

            def log_error(self, format, *args):
                refused = int(args[0]) if args and isinstance(args[0], int) else "dropped"
                sys.stderr.write("a request that could not be read: %s\n" % refused)

            def _any(self):
                if tools.handles(self):
                    return
                if page is not None:
                    page(self)
                    return
                body = b"not found\n"
                self.send_response(404)
                self.send_header("Content-Type", "text/plain; charset=utf-8")
                self.send_header("Content-Length", str(len(body)))
                self.end_headers()
                if self.command != "HEAD":
                    self.wfile.write(body)

            do_GET = do_POST = do_PUT = do_PATCH = do_DELETE = do_OPTIONS = do_HEAD = _any

        class Server(ThreadingHTTPServer):
            address_family = socket.AF_INET6 if ":" in host else socket.AF_INET
            daemon_threads = True
            room = threading.BoundedSemaphore(MAX_CLIENTS)

            # (so many connections at once and no more: one past them is closed unanswered. Without this, whoever
            # opens connections and says nothing on them has a thread for each, before any key is asked for)
            def process_request(self, request, client_address):
                if not self.room.acquire(blocking=False):
                    self.shutdown_request(request)
                    return
                try:
                    super().process_request(request, client_address)
                except BaseException:
                    self.room.release()
                    raise

            def process_request_thread(self, request, client_address):
                try:
                    super().process_request_thread(request, client_address)
                finally:
                    self.room.release()

        return Server((host, port), Handler)

    # -- the rules, in their order

    def _mine(self, path):
        try:
            return isinstance(path, str) and urlsplit(path).path == self.path
        except ValueError:
            return False

    def _refusal(self, method, h):
        """What refuses a request before its body is read: the method, a browser, the key, the kind and the size
        of the body. Nothing of the app is said before the key is right."""
        if method != "POST":
            return _plain(405, "only POST", {"Allow": "POST"})
        origins = h.all("origin")
        if origins and (len(origins) > 1 or origins[0] not in self.origins):
            return _plain(403, "forbidden")
        key = self._key()
        if key is None:
            return _plain(503, "closed: no key is set")
        if not _key_fits(h.one("authorization"), key):
            return _plain(401, "unauthorized", {"WWW-Authenticate": "Bearer"})
        kind = h.one("content-type")
        if not isinstance(kind, str) or kind.split(";")[0].strip().lower() != "application/json":
            return _plain(415, "the body must be application/json")
        length = h.one("content-length")
        if h.all("transfer-encoding") or not isinstance(length, str) or not _LENGTH.fullmatch(length.strip()):
            return _plain(411, "the body needs a Content-Length")
        if int(length) > MAX_BODY:
            return _plain(413, "the body is over 1 MB")
        return None

    def _key(self):
        key = (self._env_key or "").strip()
        if key:
            if len(key) >= MIN_KEY:
                return key
            self._warn("short", "STURNUS_APP_KEY is shorter than %d characters: it counts as no key" % MIN_KEY)
        path = self._key_file
        if not path:
            return None
        try:
            st = os.stat(path)
        except OSError as e:
            self._warn("stat " + path, "the key file cannot be read (%s): the tools stay closed" % e.strerror)
            return None
        seen = (path, st.st_mtime_ns, st.st_size, st.st_ino, st.st_dev)
        with self._lock:
            if self._file[0] == seen:
                return self._file[1]
        try:
            with open(path, encoding="utf-8", errors="replace") as f:
                key = _key_in(f.read(65536))
        except OSError as e:
            self._warn("read " + path, "the key file cannot be read (%s): the tools stay closed" % e.strerror)
            return None
        if key and len(key) < MIN_KEY:
            self._warn("short " + path, "the key in the key file is shorter than %d characters: it counts as no key"
                       % MIN_KEY)
            key = None
        if key and st.st_mode & 0o077:
            self._warn("mode " + path, "the key file can be read by others than its owner: make it 0600")
        with self._lock:
            self._file = (seen, key)
        return key

    def _over_limit(self):
        """Seconds until the next call may be made, when this one is past the limit; else 0 (and it is counted)."""
        now = _clock()
        with self._lock:
            while self._calls and now - self._calls[0] >= 60:
                self._calls.popleft()
            if len(self._calls) >= self.limit:
                return int(60 - (now - self._calls[0])) + 1
            self._calls.append(now)
            return 0

    def _protocol(self, h, body):
        try:
            msg = json.loads(body.decode("utf-8"), object_pairs_hook=_once, parse_constant=_no_constant,
                             parse_int=_whole)
        except (ValueError, RecursionError):
            return _error(400, None, -32700, "Parse error: the body is not JSON")
        if not isinstance(msg, dict):
            return _error(400, None, -32600, "Invalid Request: one JSON-RPC request object, not a batch")
        has_id, rid = "id" in msg, msg.get("id")
        id_ok = isinstance(rid, str) or (isinstance(rid, int) and not isinstance(rid, bool))
        method, params = msg.get("method"), msg.get("params", {})
        if msg.get("jsonrpc") != "2.0" or not isinstance(method, str) or (has_id and not id_ok) \
                or not isinstance(params, dict) or "result" in msg or "error" in msg:
            return _error(400, rid if id_ok else None, -32600, "Invalid Request: not a JSON-RPC 2.0 request")
        if not has_id:
            if method.startswith("notifications/"):
                return _answer(202, b"")
            # (a call sent as a notification would run with no one told how it went: it is not taken)
            return _error(400, None, -32600, "Invalid Request: a request needs an id")
        if method == "tools/call":
            wait = self._over_limit()
            if wait:
                return _plain(429, "too many calls: %d a minute at most" % self.limit, {"Retry-After": str(wait)})
        if method == "initialize":
            asked = params.get("protocolVersion")
            return _result(rid, {"protocolVersion": asked if asked in LEGACY else LEGACY[0],
                                 "capabilities": {"tools": {}}, "serverInfo": self._info()})
        refused, modern = self._headers_hold(h, method, params, rid)
        if refused:
            return refused
        if method == "server/discover":
            return _result(rid, {"supportedVersions": [PROTOCOL], "capabilities": {"tools": {}},
                                 "_meta": self._meta(), "ttlMs": 0, "cacheScope": "private"})
        if method == "tools/list":
            return _result(rid, {"tools": [t.listed() for t in self._tools.values()], "ttlMs": 0,
                                 "cacheScope": "private", "_meta": self._meta()})
        if method == "tools/call":
            return self._call(rid, params)
        if method == "ping" and not modern:
            return _result(rid, {})
        return _error(404, rid, -32601, "Method not found: %s" % method[:100])

    def _headers_hold(self, h, method, params, rid):
        """The headers of the revision held against the body: (a refusal or None, whether the request is of the
        2026-07-28 revision). Requests of the earlier revisions come without Mcp-Method and Mcp-Name; what they do
        send must still agree with the body."""
        meta = params.get("_meta")
        if meta is not None and not isinstance(meta, dict):
            return _error(400, rid, -32602, "Invalid params: _meta must be an object"), False
        said = (meta or {}).get("io.modelcontextprotocol/protocolVersion")
        version = h.one("mcp-protocol-version")
        if version is _TWICE or (version is not None and not _printable(version)):
            return _mismatch(rid, "MCP-Protocol-Version is given twice or holds what a header cannot"), False
        if version is None and said is not None:
            return _mismatch(rid, "MCP-Protocol-Version header missing"), False
        if version is not None and version != PROTOCOL and version not in LEGACY:
            return _error(400, rid, -32022, "Unsupported protocol version",
                          {"supported": [PROTOCOL] + list(LEGACY), "requested": version[:100]}), False
        if said is not None and said != version:
            return _mismatch(rid, "MCP-Protocol-Version header value '%s' does not match body value '%s'"
                             % (version[:40], str(said)[:40])), False
        modern = version == PROTOCOL
        sent = h.one("mcp-method")
        if sent is None and modern:
            return _mismatch(rid, "Mcp-Method header missing"), modern
        if sent is not None and sent != method:
            return _mismatch(rid, "Mcp-Method header does not match body value '%s'" % method[:60]), modern
        if method == "tools/call":
            sent = h.one("mcp-name")
            if sent is None and modern:
                return _mismatch(rid, "Mcp-Name header missing"), modern
            if sent is not None and _decoded(sent) != params.get("name"):
                return _mismatch(rid, "Mcp-Name header does not match body value '%s'"
                                 % str(params.get("name"))[:60]), modern
        if modern:
            # (the revision's own rule: a request says its version and what its client can do, each time, since
            # no session remembers them; one that does not is malformed)
            for field, kind in (("protocolVersion", str), ("clientCapabilities", dict)):
                if not isinstance((meta or {}).get("io.modelcontextprotocol/" + field), kind):
                    return _error(400, rid, -32602, "Invalid params: _meta lacks io.modelcontextprotocol/%s"
                                  % field), modern
        return None, modern

    def _call(self, rid, params):
        name, args = params.get("name"), params.get("arguments")
        if not isinstance(name, str):
            return _error(400, rid, -32602, "Invalid params for tools/call: 'name' must be text")
        tool = self._tools.get(name)
        if tool is None:
            return _error(400, rid, -32602, "Unknown tool: %s" % name[:100])
        if args is None:
            args = {}
        if not isinstance(args, dict):
            return _error(400, rid, -32602, "Invalid params for tools/call: 'arguments' must be an object")
        # (arguments that do not fit are the tool's failure, not the protocol's: the agent reads it and corrects)
        given, wrong = tool.held(args)
        if wrong:
            return self._outcome(rid, "Invalid arguments for tool %s: %s" % (name, wrong), True)
        try:
            value = tool.fn(**given)
            if isinstance(value, str):
                return self._outcome(rid, value)
            if value is None:
                return self._outcome(rid, "done")
            if isinstance(value, (dict, list)):
                text = json.dumps(value, ensure_ascii=False, allow_nan=False, default=str)
                return self._outcome(rid, text, structured=json.loads(text) if isinstance(value, dict) else None)
            return self._outcome(rid, str(value))
        except Exception as e:
            sys.stderr.write("%s: the tool %s failed:\n" % (self.name, name))
            traceback.print_exc(file=sys.stderr)
            sys.stderr.flush()
            return self._outcome(rid, self._one_line(e), True)

    def _outcome(self, rid, text, failed=False, structured=None):
        result = {"content": [{"type": "text", "text": text}], "isError": failed, "_meta": self._meta()}
        if structured is not None:
            result["structuredContent"] = structured
        return _result(rid, result)

    def _one_line(self, e):
        """What went wrong, in one line an agent may read: no stack, no path of a file, no key."""
        said = e.strerror if isinstance(e, OSError) and e.strerror else str(e)
        lines = said.strip().splitlines()
        line = lines[0].strip() if lines else type(e).__name__
        key = self._key()
        if key:
            line = line.replace(key, "[the key]")
        return line[:300]

    def _info(self):
        return {"name": self.name, "version": self.version}

    def _meta(self):
        return {"io.modelcontextprotocol/serverInfo": self._info()}

    def _warn(self, what, text):
        with self._lock:
            if what in self._warned:
                return
            self._warned.add(what)
        sys.stderr.write("%s: %s\n" % (self.name, text))
        sys.stderr.flush()


class _Tool:
    def __init__(self, fn, name, kind, description, params, schema):
        self.fn, self.name, self.kind, self.description = fn, name, kind, description
        self.params, self.schema = params, schema

    def listed(self):
        return {"name": self.name, "description": self.description, "inputSchema": self.schema,
                "annotations": dict(_KINDS[self.kind])}

    def held(self, args):
        """The arguments held against what the tool declared: (what to call it with, or the one line of what does
        not fit)."""
        for name in args:
            if name not in self.params:
                return None, "there is no argument '%s'" % str(name)[:60]
        given = {}
        for name, (kind, needed, nullable) in self.params.items():
            if name not in args:
                if needed:
                    return None, "the argument '%s' is missing" % name
                continue
            value = args[name]
            if value is None and nullable:
                given[name] = None
                continue
            fits, value = _fits(kind, value)
            if not fits:
                return None, "'%s' must be %s, not %s" % (name, _WORDS[kind], _json_kind(args[name]))
            given[name] = value
        return given, None


class _Headers:
    """A request's headers, their names in any case, their values without the spaces around them (which HTTP does
    not count); a header given twice is kept as such."""

    def __init__(self, headers):
        self._all = {}
        for name, value in (headers.items() if hasattr(headers, "items") else headers or ()):
            self._all.setdefault(str(name).lower(), []).append(str(value).strip(" \t"))

    def all(self, name):
        return self._all.get(name, [])

    def one(self, name):
        values = self._all.get(name)
        return None if not values else values[0] if len(values) == 1 else _TWICE


def _type_of(tool, p):
    kind = p.annotation
    if kind is p.empty:
        return str
    if isinstance(kind, str):   # (annotations kept as text, as `from __future__ import annotations` does)
        kind = _BY_NAME.get(kind.strip(), kind)
    try:
        if kind in _TYPES:
            return kind
    except TypeError:
        pass
    raise ValueError("the tool %s: the argument %s is annotated %r; the kit knows str, int, float, bool, list and "
                     "dict" % (tool, p.name, kind))


def _fits(kind, value):
    if isinstance(value, bool):
        return kind is bool, value
    if kind is int:
        if isinstance(value, float) and value.is_integer():
            return True, int(value)
        return isinstance(value, int), value
    if kind is float:
        try:
            return isinstance(value, (int, float)), float(value) if isinstance(value, (int, float)) else value
        except OverflowError:
            return False, value
    return isinstance(value, kind), value


def _json_kind(value):
    if value is None:
        return "null"
    for kind, word in ((bool, "true or false"), (str, "text"), (int, "a number"), (float, "a number"),
                       (list, "a list"), (dict, "an object")):
        if isinstance(value, kind):
            return word
    return "something else"


def _key_fits(header, key):
    if not isinstance(header, str):
        return False
    parts = header.strip().split(None, 1)
    if len(parts) != 2 or parts[0].lower() != "bearer":
        return False
    return hmac.compare_digest(parts[1].strip().encode("utf-8", "surrogatepass"),
                               key.encode("utf-8", "surrogatepass"))


def _key_in(text):
    """The key a key file holds: the value of its line STURNUS_APP_KEY=..., else its one line."""
    lines = [line.strip() for line in text.splitlines() if line.strip() and not line.strip().startswith("#")]
    for line in lines:
        if line.startswith("export "):
            line = line[len("export "):].lstrip()
        if line.startswith("STURNUS_APP_KEY="):
            value = line[len("STURNUS_APP_KEY="):].strip()
            if len(value) >= 2 and value[0] == value[-1] and value[0] in "\"'":
                value = value[1:-1]
            return value or None
    return lines[0] if len(lines) == 1 else None


def _decoded(value):
    """A header value as the revision encodes it when it is not plain ASCII: =?base64?...?="""
    if isinstance(value, str) and value.startswith("=?base64?") and value.endswith("?=") and len(value) >= 11:
        try:
            return base64.b64decode(value[9:-2], validate=True).decode("utf-8")
        except ValueError:
            return _TWICE
    return value if isinstance(value, str) and _printable(value) else _TWICE


def _printable(value):
    return all(" " <= c <= "~" or c == "\t" for c in value)


def _once(pairs):
    """A JSON object whose keys are each given once: two `method`s could be read differently by two readers."""
    seen = {}
    for name, value in pairs:
        if name in seen:
            raise ValueError("the key %r is given twice" % name)
        seen[name] = value
    return seen


def _no_constant(name):
    raise ValueError("%s is not JSON" % name)


def _whole(digits):
    if len(digits) > MAX_DIGITS:
        raise ValueError("a number of %d digits" % len(digits))
    return int(digits)


def _shown(text, most):
    """TEXT for a log line: its plain characters, the others as `?`, MOST of them."""
    return "".join(c if "!" <= c <= "~" else "?" for c in str(text)[:most])


def _answer(status, body, extra=None):
    headers = {"Content-Type": "application/json", "Cache-Control": "no-store", "X-Content-Type-Options": "nosniff",
               "Content-Length": str(len(body))}
    headers.update(extra or {})
    return status, headers, body


def _json(status, value, extra=None):
    return _answer(status, json.dumps(value, separators=(",", ":")).encode("ascii"), extra)


def _plain(status, text, extra=None):
    """A refusal before the protocol: a sentence, no JSON-RPC (the body was not read as one)."""
    return _json(status, {"error": text}, extra)


def _result(rid, result):
    return _json(200, {"jsonrpc": "2.0", "id": rid, "result": dict(result, resultType="complete")})


def _error(status, rid, code, message, data=None):
    error = {"code": code, "message": message}
    if data is not None:
        error["data"] = data
    msg = {"jsonrpc": "2.0", "error": error}
    if rid is not None:
        msg["id"] = rid
    return _json(status, msg)


def _mismatch(rid, text):
    return _error(400, rid, -32020, "Header mismatch: " + text)


def _send(handler, answer, close=False):
    status, headers, body = answer
    try:
        # (send_response_only: no Server line saying what runs the app)
        handler.send_response_only(status)
        handler.send_header("Date", handler.date_time_string())
        for name, value in headers.items():
            handler.send_header(name, value)
        if close:
            handler.send_header("Connection", "close")
        handler.end_headers()
        if body and handler.command != "HEAD":
            handler.wfile.write(body)
        handler.wfile.flush()
    except OSError:
        handler.close_connection = True
    handler.log_request(status)


def _linger(handler):
    """After a refusal sent before the body was read: let the client finish sending for a moment, the bytes thrown
    away, so that the refusal reaches it rather than a reset connection."""
    try:
        handler.connection.shutdown(socket.SHUT_WR)
        until, thrown = _clock() + LINGER, 0
        while thrown < MAX_BODY and _clock() < until:
            handler.connection.settimeout(max(0.05, until - _clock()))
            chunk = handler.connection.recv(65536)
            if not chunk:
                break
            thrown += len(chunk)
    except (AttributeError, OSError):
        pass
