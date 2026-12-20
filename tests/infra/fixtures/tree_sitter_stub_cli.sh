#!/bin/sh
# Stub `tree-sitter` CLI shared by the hermetic members that drive
# scripts/tree-sitter-generate.sh through it:
# tests/infra/test_tree_sitter_generate_without_cli.py and
# tests/infra/test_verify_semaphore_e2e.sh. Each copies this file to
# <dir>/tree-sitter and makes it executable; it is never run in place.
#
# Every call appends its arguments to "$0.runs", beside the copy, so a member
# can count CLI runs. `generate` writes, under the cwd's src/, what the
# script's _stamp_is_current requires of a generate: parser.c declaring the
# passed --abi as LANGUAGE_VERSION, non-empty grammar.json and
# node-types.json, and the three GENERATED_HEADERS. Any other subcommand
# exits 0.
echo "$*" >> "$0.runs"
[ "$1" = generate ] || exit 0
abi=
want_abi=false
for arg in "$@"; do
    if [ "$want_abi" = true ]; then abi=$arg; want_abi=false; fi
    [ "$arg" = --abi ] && want_abi=true
done
mkdir -p src/tree_sitter
printf '#define LANGUAGE_VERSION %s\n' "$abi" > src/parser.c
echo '{}' > src/grammar.json
echo '[]' > src/node-types.json
for h in alloc array parser; do : > "src/tree_sitter/$h.h"; done
