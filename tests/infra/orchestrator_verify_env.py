"""
orchestrator_verify_env.py — reads dark-factory-orchestrator.yaml's
`verify_env:` block, the environment the orchestrator injects into every
verify run.

Not a test module itself (no `test_` prefix): run_all.sh never discovers it,
and the suites import it via the sys.path idiom. Stdlib only.
"""

import re
from pathlib import Path

INFRA_DIR = Path(__file__).resolve().parent
REPO_ROOT = INFRA_DIR.parents[1]
ORCHESTRATOR_YAML = REPO_ROOT / "dark-factory-orchestrator.yaml"

_VERIFY_ENV_HEADER_RE = re.compile(r"^verify_env:[ \t]*$")
_BLOCK_END_RE = re.compile(r"^[^\s#]")
_ENTRY_RE = re.compile(r"^[ \t]+([A-Za-z_][A-Za-z0-9_]*):(.*)$")


def verify_env_exports(yaml_path):
    """The `verify_env:` block of an orchestrator YAML, as {KEY: VALUE}.

    Deliberately not a YAML library call: this must agree with what the
    orchestrator injects, and the block is a flat scalar map, so a targeted
    reader keeps the dependency set empty (stdlib only, like every other
    Python member here).

    Block entry is a top-level `verify_env:` line. A later top-level
    non-comment line ends the block, so trailing top-level `#` comments (the
    jobserver-wiring note preceding the real file's `jobserver:` block) do not
    end it early. In-block blank and comment lines are skipped. A double-quoted
    value is taken verbatim between the first pair of quotes; a bare value is
    reduced to its first whitespace-delimited token, dropping any trailing
    inline comment.
    """
    exports = {}
    in_block = False
    for line in Path(yaml_path).read_text().splitlines():
        if not in_block:
            if _VERIFY_ENV_HEADER_RE.match(line):
                in_block = True
            continue
        if _BLOCK_END_RE.match(line):
            break
        if not line.strip() or line.lstrip().startswith("#"):
            continue
        entry = _ENTRY_RE.match(line)
        if entry:
            exports[entry.group(1)] = _parse_value(entry.group(2))
    return exports


def _parse_value(rest):
    rest = rest.lstrip()
    if rest.startswith('"'):
        tail = rest[1:]
        end = tail.find('"')
        return tail if end < 0 else tail[:end]
    tokens = rest.split()
    return tokens[0] if tokens else ""
