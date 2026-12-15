#!/usr/bin/env bash
# Shim only: the gate logic lives in scripts/verify.py and the scripts/reify_verify package (planning: scripts/reify_verify/build.py).
exec /usr/bin/python3 -I -B -u "$(dirname -- "${BASH_SOURCE[0]}")/verify.py" "$@"
