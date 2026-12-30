#!/bin/sh
# Everything that must hold before something is merged into the `rust` branch: the Rust code formatted, free of
# lints and passing its tests (the cross tests against the Python among them), the slow differential runs, and the
# contract tests on both implementations. Ends with "all checks: ok", or stops at the first thing that fails.
set -eu
cd "$(dirname "$0")/.."
unset CARGO_TARGET_DIR CARGO_BUILD_TARGET_DIR STURNUS_BIN  # (the comparisons take the program from target/debug)
say() { printf '== %s\n' "$*"; }
say "format";  cargo fmt --all --check
say "lints";   cargo clippy --workspace --all-targets -- -D warnings
say "web sessions and queue"; node --test crates/deck/tests/review_page.js
say "tests";   cargo test --workspace
say "build";   cargo build -p sturnus
# (the two small files beside the program, and the release archive as it is made: nothing is built here)
say "packaging"; python3 -m unittest -q packaging/test_packaging.py
# (the kit an app carries to offer tools to agents: its rules, real servers on this machine, the example app with it)
say "the app kit"; python3 -m unittest -q kit/test_sturnus_app.py
# (the public snapshot's tool, where it is: the private tree only)
if [ -f scripts/test_public.py ]; then say "the public snapshot"; python3 -m unittest -q scripts/test_public.py; fi
if [ -f scripts/release-kit/test_here.py ]; then say "a version for this Mac alone"; python3 -m unittest -q scripts/release-kit/test_here.py; fi
# (the rules of the comparison run by hand on the machine's real conversation files, crates/transcripts/tests/real.py:
# which folders it may ask the disk about, what its sandbox shuts. Nothing real is read here)
say "the rules of the comparison on real files"; python3 -m unittest -q crates/transcripts/tests/test_real.py
# (the same for the comparison run by hand on the machine's real record, crates/store/tests/real.py: the calls made
# from what a record holds, how a copy is known to be whole and unchanged. A made-up record; nothing real is read)
say "the rules of the comparison on the real record"; python3 -m unittest -q crates/store/tests/test_real.py
# (and for the comparison run by hand of what a deck shows on a copy of the machine's real state,
# tests/contract/real_state.py: how the folders the person is asked about are respelt and a name left is found, how
# the paths into the state follow it, what two runs differ in by nature, what the sandbox shuts. Made-up data)
say "the rules of the comparison on the real state"; python3 -W ignore -m unittest -q tests/contract/real_state_rules.py
if [ "${1:-}" != "--quick" ]; then
  say "the conversation files, against the Python (about two minutes)"
  python3 crates/transcripts/tests/differ.py
  say "the state the page polls, the Rust deck against the Python (about a minute)"
  sh scripts/state-differ.sh
fi
for impl in python rust; do
  say "contract tests on the $impl program"
  STURNUS_IMPL=$impl python3 -W ignore -m unittest discover -s tests/contract -t . -p "test_*.py"
done
echo "all checks: ok"
