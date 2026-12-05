"""The Python's browser terminal, for the cross test of the bridge (crates/terms/tests/cross.rs): this tree's sturnus
loaded as its tests load it, its term_bridge run on a connection to the test's socket, with the test's own program in
place of the group's client (as test_app.py's ListenerMarked does).

    python3 bridge_side.py <sturnus> <a list of argvs as JSON> <socket path>

For each argv in turn: a connection to the socket, the bridge on it, the end awaited, the connection closed.

Run with STURNUS_CONF, STURNUS_CACHE, AMAIL_HOME, STURNUS_TASKS, AMAIL_CLAUDE_SESSIONS and HOME in a temporary folder.
"""
import importlib.machinery
import importlib.util
import json
import socket
import sys
import time

loader = importlib.machinery.SourceFileLoader('sturnus', sys.argv[1])
S = importlib.util.module_from_spec(importlib.util.spec_from_loader('sturnus', loader))
loader.exec_module(S)
for argv in json.loads(sys.argv[2]):
    S.term_argv = lambda loc, argv=argv: argv
    s = socket.socket(socket.AF_UNIX)
    s.connect(sys.argv[3])
    rfile = s.makefile('rb')
    try:
        S.term_bridge(rfile, s, {'mux': 'tmux', 'session': 'tmux:t', 'pane': None, 'sock': '/nowhere'}, 80, 24)
    except Exception as e:  # (struct.error, for one: it ends the bridge as the others do, and the handler's thread with it)
        print('raised', type(e).__name__, file=sys.stderr)
    time.sleep(1)  # (the reading thread sends its close; then the handler's connection is closed, as the server closes it)
    rfile.close()
    s.close()
