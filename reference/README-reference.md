# The Python version (0.44.0), kept as the reference

Sturnus was a Python program up to 0.44.0; since 0.45.0 it is the Rust program in this tree. This folder holds the
Python version as it was, moved here byte for byte: the specification the Rust is held to (the cross tests in
`crates/*/tests` and the contract tests in `tests/contract` run it beside the Rust). It is not installed, and a release
holds none of it. `web`, `teams`, `zellij-jump.wasm`, `README.md` and `LICENSE` here are links to the tree's own.

Its own tests, from the top of the tree: `cd reference && /usr/bin/python3 -m unittest tests.test_app tests.test_sessions
tests.test_kept tests.test_matters tests.test_phone tests.test_review tests.test_teams tests.test_addons tests.test_agents`

© 2026 Ethan H.B. Zhou
