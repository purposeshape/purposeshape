// SPDX-License-Identifier: AGPL-3.0-or-later

//! `#!/bin/sh` stub slicers for the unit tests of the trampolines that run
//! PrusaSlicer: `fdm::slice` and the `fdm::as_printed_material` ladder. A test
//! hands the stub's path to the trampoline's dispatch seam, so no test mutates
//! `$PATH`. A stub ignores the body STL it is given and only drives the
//! outcome a test needs. This module holds no test.

use std::path::{Path, PathBuf};

/// Write a `#!/bin/sh` stub "slicer" with `body` into `dir` as `name`, mark it
/// executable, and return its path.
pub(crate) fn write_stub_script(dir: &Path, name: &str, body: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let path = dir.join(name);
    std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).expect("write stub");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).expect("chmod +x stub");
    path
}

/// A stub body: copy `fixture` to whatever `-o <path>` the composed args
/// carry, and exit 0 — a successful slice.
pub(crate) fn emit_fixture_body(fixture: &Path) -> String {
    format!(
        "out=\"\"\nprev=\"\"\nfor a in \"$@\"; do\n  \
         if [ \"$prev\" = \"-o\" ]; then out=\"$a\"; fi\n  prev=\"$a\"\ndone\ncp '{f}' \"$out\"\n",
        f = fixture.display(),
    )
}

/// [`emit_fixture_body`], first appending one line to `counter` (the
/// run-count seam) — a successful slice that records that it ran.
pub(crate) fn emit_fixture_counting_body(fixture: &Path, counter: &Path) -> String {
    format!(
        "echo x >> '{c}'\n{body}",
        c = counter.display(),
        body = emit_fixture_body(fixture),
    )
}

/// How many times a counting stub ran: the lines in its `counter`, 0 before
/// the first run.
pub(crate) fn run_count(counter: &Path) -> usize {
    std::fs::read_to_string(counter)
        .map(|s| s.lines().count())
        .unwrap_or(0)
}
