#!/bin/sh
# The state the page polls, the Rust deck (target/debug/sturnus, built before) against the Python: a step of
# scripts/check-rust.sh, about a minute.
# (every key of the state but `version`; no field of a session is passed over; what the phone is shown of the same
# state: app, phone.inbox, phone.summary; what the matters' page is shown: desk, words, mem, model; and what
# `sturnus check` says on that machine: check. See "The state, compared from outside" in docs/design/porting.md)
set -eu
cd "$(dirname "$0")/.."
exec python3 tests/contract/state_differ.py --rust target/debug/sturnus --all \
  --keys sessions,deck.json,talk,groups,locks,tasks,spaces,recover,plans,accounts,agents,terminal,workspaces,projects,boards,muxes,voice,summarizer,decisions,models,review,queue,inbox,lock_issues,reports,reporting,topics,stories,storying,digests,digest,addons,pane_titles,me,dirs,launch,work_lang,about,kept,app,phone.inbox,phone.summary,check,events,desk,words,mem,model
