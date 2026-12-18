"""atomicfile — write a file whole, so a reader sees no file or the old one or the whole new one (task 12226).

write_text puts the text in a temporary file in the target's own directory,
which then replaces the target; on any failure the temporary file is removed
and the error raised. write_json is the shape the run records share: the
data as indented JSON with a trailing newline, the directory made first.

It imports nothing from the package, so any module that writes a record can
import it. Importing this module has no side effect.
"""

import json
import os
import tempfile
from pathlib import Path


def write_text(path: Path, text: str) -> None:
    """Write `text` at `path` whole, in `path`'s existing directory; the error raised when it cannot be."""
    fd, temporary = tempfile.mkstemp(prefix=f".{path.name}.", dir=path.parent)
    try:
        with os.fdopen(fd, "w", encoding="utf-8") as handle:
            handle.write(text)
        os.replace(temporary, path)
    except BaseException:
        Path(temporary).unlink(missing_ok=True)
        raise


def write_json(path: Path, data: object) -> None:
    """Write `data` at `path` whole as indented JSON and a newline, making its directory first."""
    path.parent.mkdir(parents=True, exist_ok=True)
    write_text(path, json.dumps(data, indent=1) + "\n")
