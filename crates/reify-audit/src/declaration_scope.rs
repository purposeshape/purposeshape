//! The declaration scope PDROP and PVAC share: which tracked files are the
//! production Rust a declaration detector reads, and their contents.
//!
//! A file is in scope when it is a tracked `crates/<crate>/src/**/*.rs`
//! outside [`SELF_CRATE`] (the detectors' own fixtures are not declarations)
//! and outside the test paths `source_shape::is_test_path` names, the crate's
//! one production/test line, so a god-file test eviction (`foo/tests.rs`,
//! whose `#[cfg(test)]` sits on the parent's `mod` line) is not read as
//! production. A scoped file that cannot be read is yielded as unreadable,
//! never skipped, since it may hide a declaration.
//!
//! Known limit: a test-only file reached through a parent's
//! `#[cfg(test)] mod x;` is out of scope only when its path is a test path
//! (`tests.rs`, `*_tests.rs`, a `tests/` directory, `*_test.rs`); one named
//! otherwise, say `fixtures.rs`, is read as production unless its own items
//! carry `#[cfg(test)]`.

use crate::{AuditContext, TrackedFiles};

/// This crate's own sources, which the scope excludes.
const SELF_CRATE: &str = "reify-audit";

/// One tracked file in the declaration scope: its path, and its content, or
/// `None` when it cannot be read as UTF-8 (or is tracked but missing).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ScopedFile<'t> {
    pub(crate) path: &'t str,
    pub(crate) content: Option<String>,
}

/// Whether `path` is in the declaration scope: a production Rust file under
/// a crate's `src/`, outside [`SELF_CRATE`] and outside the test paths.
pub(crate) fn in_scope(path: &str) -> bool {
    let mut parts = path.split('/');
    let (Some("crates"), Some(krate), Some("src")) = (parts.next(), parts.next(), parts.next())
    else {
        return false;
    };
    krate != SELF_CRATE
        && parts.next().is_some()
        && path.ends_with(".rs")
        && !crate::source_shape::is_test_path(path)
}

/// Every tracked file in the declaration scope, in tracked order, each read
/// as it is reached.
pub(crate) fn scoped_files<'t>(
    ctx: &'t AuditContext<'_>,
    tracked: &'t TrackedFiles,
) -> impl Iterator<Item = ScopedFile<'t>> {
    tracked
        .paths()
        .iter()
        .filter(|path| in_scope(path))
        .map(|path| ScopedFile {
            path: path.as_str(),
            content: ctx.read_relative(path),
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::RepoFixture;

    /// Production Rust under a crate's `src/`, outside this crate and outside
    /// the crate's test paths, is in scope; nothing else is.
    #[test]
    fn the_scope_is_production_rust_under_a_crates_src_outside_this_crate() {
        for path in [
            "crates/demo/src/lib.rs",
            "crates/demo/src/a/b.rs",
            "crates/reify-eval/src/compute_targets/modal_result.rs",
        ] {
            assert!(in_scope(path), "{path} must be in scope");
        }
        for path in [
            "crates/x/tests/a.rs",
            "crates/x/src/foo/tests.rs",
            "crates/x/src/foo_tests.rs",
            "crates/reify-audit/src/a.rs",
            "crates/x/benches/a.rs",
            "crates/x/build.rs",
            "crates/x/src/a.ri",
            "crates/x/src/README.md",
            "crates/x/src",
            "src/lib.rs",
        ] {
            assert!(!in_scope(path), "{path} must be out of scope");
        }
    }

    /// Every scoped file is yielded in tracked order with its content; one
    /// that cannot be read as UTF-8 (or is tracked but missing) is yielded as
    /// unreadable rather than skipped, and out-of-scope files are not read.
    #[test]
    fn every_scoped_file_is_read_and_an_unreadable_one_is_reported() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let mut fx = RepoFixture::new(tmp.path());
        fx.write("crates/demo/src/lib.rs", "const A: u8 = 1;\n")
            .write_bytes("crates/demo/src/bad.rs", &[0xff, 0xfe, 0x00])
            .track_only("crates/demo/src/gone.rs")
            .write("crates/demo/tests/t.rs", "const T: u8 = 1;\n")
            .write("README.md", "");
        let files: Vec<(String, Option<String>)> = fx.run(|ctx, tracked| {
            scoped_files(ctx, tracked)
                .map(|file| (file.path.to_string(), file.content))
                .collect()
        });
        assert_eq!(
            files,
            [
                (
                    "crates/demo/src/lib.rs".to_string(),
                    Some("const A: u8 = 1;\n".to_string())
                ),
                ("crates/demo/src/bad.rs".to_string(), None),
                ("crates/demo/src/gone.rs".to_string(), None),
            ]
        );
    }
}
