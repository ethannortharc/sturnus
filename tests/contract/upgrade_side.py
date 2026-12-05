"""An installed Python version's own command (`upgrade`), run in a test's home with nothing of the world in reach:

    python3 upgrade_side.py <the installed sturnus> <a folder holding the release's two files> <its version> <arguments>

Two things are put out of the program's reach before it runs. Tailscale, as `sealed.py` does it (see there). And
the network: the newest release is the one the test made (the list GitHub would give, naming two addresses that do
not exist), and those two addresses give the two files in the folder; any other address asked for ends the run.
Nothing else of the program is changed: its own `upgrade` checks the archive, unpacks it and becomes the new
version's install, as it would on a person's machine."""
import importlib.machinery
import importlib.util
import os
import sys

path, folder, version, argv = sys.argv[1], sys.argv[2], sys.argv[3], sys.argv[4:]
sys.argv = [path, *argv]
loader = importlib.machinery.SourceFileLoader('sturnus', path)
S = importlib.util.module_from_spec(importlib.util.spec_from_loader('sturnus', loader))
loader.exec_module(S)
S.tailscale = lambda: None

NAMES = (f'sturnus-{version}.tar.gz', f'sturnus-{version}.tar.gz.sha256')
FROM = 'https://releases.invalid/'


def http_json(url, data=None, headers=None, method=None, timeout=90):
    if url != f'https://api.github.com/repos/{S.RELEASES}/releases/latest' or data is not None:
        raise AssertionError(f'the upgrade asked for {url}')
    return {'tag_name': f'v{version}', 'assets': [{'name': n, 'browser_download_url': FROM + n} for n in NAMES]}


class Answer:
    def __init__(self, data):
        self.data = data

    def read(self):
        return self.data


def urlopen(req, *args, **kw):
    url = getattr(req, 'full_url', req)
    if not (isinstance(url, str) and url.startswith(FROM) and url[len(FROM):] in NAMES):
        raise AssertionError(f'the upgrade asked for {url}')
    with open(os.path.join(folder, url[len(FROM):]), 'rb') as f:
        return Answer(f.read())


S.http_json = http_json
S.urllib.request.urlopen = urlopen
S.main(argv)
