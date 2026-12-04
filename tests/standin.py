"""No test starts the real Zellij, nor a real agent. A stand-in named `zellij` is put first on the PATH of the tests and of whatever they
start (a deck run for a test inherits it): the real one is a client of the person's own Zellij servers, and a test has
no business with the sessions he works in."""
import os
import tempfile

_dir = tempfile.mkdtemp(prefix='sturnus-standin-')
_exe = os.path.join(_dir, 'zellij')
with open(_exe, 'w') as _f:
    _f.write('#!/bin/sh\n# a stand-in: the tests reach no real Zellij\nexit 1\n')
os.chmod(_exe, 0o755)
# (nor any agent: a test that reaches one by a path it did not mean to, the bot's reading at the line most of all, finds
# one that does nothing and says so, and no model is asked on the person's account)
for _name in ('claude', 'codex', 'pi', 'cursor-agent'):
    with open(os.path.join(_dir, _name), 'w') as _f:
        _f.write(f'#!/bin/sh\necho "a stand-in {_name}: the tests start no real agent" >&2\nexit 1\n')
    os.chmod(os.path.join(_dir, _name), 0o755)
os.environ['PATH'] = _dir + os.pathsep + os.environ.get('PATH', '')
for _k in ('ZELLIJ', 'ZELLIJ_SESSION_NAME', 'ZELLIJ_PANE_ID'):  # (nor do they take the pane they are run from for one of their own)
    os.environ.pop(_k, None)
