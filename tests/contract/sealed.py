"""The Python program as a contract test starts it: `python3 sealed.py <sturnus> <arguments>`.

One thing of the machine is put out of its reach before it runs: Tailscale. On macOS the program looks for the
Tailscale app at its fixed place before it looks along the PATH (`tailscale()`), so the stand-in a test's home puts
first on the PATH is passed by, and the real one is asked (`status --json`, by the gate at a request, whatever the
settings say). Here the program finds no Tailscale at all, as on a machine that has none (the Rust program is told
the same by STURNUS_TAILSCALE, which the Python does not read). Nothing else of it is changed: it is loaded from its
own file and its `main` is given the arguments."""
import importlib.machinery
import importlib.util
import sys

path, sys.argv = sys.argv[1], sys.argv[1:]
loader = importlib.machinery.SourceFileLoader('sturnus', path)
S = importlib.util.module_from_spec(importlib.util.spec_from_loader('sturnus', loader))
loader.exec_module(S)
S.tailscale = lambda: None
S.main(sys.argv[1:])
