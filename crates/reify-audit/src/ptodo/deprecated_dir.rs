//! The directories a task's `metadata.files` cite must no longer use, and the
//! matcher that tells whether a cited path lies under one. PTODO's inverse
//! lane reports such a cite as `task-cites-deprecated-dir`; rule and rationale:
//! `docs/prds/reify-audit-ptodo-detector.md` §22.

/// One deprecated location: the directory glob a `metadata.files` cite must
/// not use, and the document that deprecated it.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct DeprecatedDir {
    pub(super) glob: &'static str,
    pub(super) standard: &'static str,
}

pub(super) const DEPRECATED_DIRS: &[DeprecatedDir] = &[];

pub(super) fn deprecated_dir_of(_path: &str) -> Option<&'static DeprecatedDir> {
    None
}

#[cfg(test)]
mod tests {
    use super::{DEPRECATED_DIRS, deprecated_dir_of};

    const PRD_FIXTURES_GLOB: &str = "docs/prds/**/fixtures/";

    fn matched_glob(path: &str) -> Option<&'static str> {
        deprecated_dir_of(path).map(|dir| dir.glob)
    }

    #[test]
    fn paths_under_a_prd_fixtures_directory_are_deprecated() {
        for path in [
            "docs/prds/v0_6/fixtures/indexed_sub_self_member_misrouted.ri",
            "docs/prds/fixtures/x.ri",
            "docs/prds/v0_6/a/b/fixtures/x.ri",
            "docs/prds/v0_6/fixtures/nested/x.ri",
            "docs/prds/v0_6/fixtures",
            "docs/prds/v0_6/fixtures/",
            "./docs/prds/v0_6/fixtures/x.ri",
        ] {
            assert_eq!(matched_glob(path), Some(PRD_FIXTURES_GLOB), "{path}");
        }
    }

    #[test]
    fn paths_outside_every_deprecated_directory_are_not() {
        for path in [
            "tests/prd-gate/fixtures/indexed_sub_self_member_misrouted.ri",
            "docs/prds/v0_6/fixtures.md",
            "docs/prds/v0_6/fixtures_old/x.ri",
            "docs/prds/v0_6/x.md",
            "docs/notes/fixtures/x.ri",
            "docs/prdsx/v0_6/fixtures/x.ri",
            "xdocs/prds/v0_6/fixtures/x.ri",
            "crates/reify-audit/tests/fixtures/ptodo/x.rs",
            "docs/prds",
        ] {
            assert_eq!(matched_glob(path), None, "{path}");
        }
    }

    #[test]
    fn every_deprecated_dir_entry_is_well_formed() {
        assert!(!DEPRECATED_DIRS.is_empty());
        for dir in DEPRECATED_DIRS {
            assert!(dir.glob.ends_with('/'), "{} must end with '/'", dir.glob);
            assert!(!dir.glob.starts_with('/'), "{} must be repo-relative", dir.glob);
            assert!(
                dir.glob.trim_end_matches('/').split('/').all(|c| !c.is_empty()),
                "{} has an empty component",
                dir.glob
            );
            assert!(!dir.standard.is_empty(), "{} names no standard", dir.glob);
        }
    }
}
