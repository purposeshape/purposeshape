#!/usr/bin/env bash
exec /usr/bin/python3 -I -B -u "$(dirname -- "${BASH_SOURCE[0]}")/verify.py" "$@"
