//! The directories a task's `metadata.files` cite must no longer use, and the
//! matcher that tells whether a cited path lies under one. PTODO's inverse
//! lane reports such a cite as `task-cites-deprecated-dir`; rule and rationale:
//! `docs/prds/reify-audit-ptodo-detector.md` §22.

/// One deprecated location: the directory glob a `metadata.files` cite must
/// not use, the directory that replaces it, and the document that deprecated
/// it.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct DeprecatedDir {
    pub(super) glob: &'static str,
    pub(super) sanctioned: &'static str,
    pub(super) standard: &'static str,
}

/// Each entry names a directory a `metadata.files` cite must not use, its
/// sanctioned replacement, and the document that deprecated it. A new
/// deprecation is one added entry. Glob grammar: literal `/`-separated
/// components, `**` for zero or more components, and a trailing `/` meaning
/// the directory or anything under it.
pub(super) const DEPRECATED_DIRS: &[DeprecatedDir] = &[DeprecatedDir {
    glob: "docs/prds/**/fixtures/",
    sanctioned: "tests/prd-gate/fixtures/", // pg-drift-dir:allow — a finding's evidence string, never walked or read
    standard: "tests/prd-gate/README.md → \"Where fixtures live\"",
}];

/// The first [`DEPRECATED_DIRS`] entry the cited `path` lies in or under.
/// Empty and `.` components are dropped, so `./x`, `x/` and `x` compare alike.
pub(super) fn deprecated_dir_of(path: &str) -> Option<&'static DeprecatedDir> {
    let cited = components(path);
    DEPRECATED_DIRS
        .iter()
        .find(|dir| glob_prefixes(&components(dir.glob), &cited))
}

fn components(path: &str) -> Vec<&str> {
    path.split('/')
        .filter(|c| !c.is_empty() && *c != ".")
        .collect()
}

/// Whether `glob` matches a leading run of `path`'s components.
fn glob_prefixes(glob: &[&str], path: &[&str]) -> bool {
    match glob.split_first() {
        None => true,
        Some((&"**", rest)) => (0..=path.len()).any(|skip| glob_prefixes(rest, &path[skip..])),
        Some((head, rest)) => path
            .split_first()
            .is_some_and(|(first, tail)| first == head && glob_prefixes(rest, tail)),
    }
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
            "tests/prd-gate/fixtures/deprecated_dir_probe.ri",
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
            assert!(
                !dir.glob.starts_with('/'),
                "{} must be repo-relative",
                dir.glob
            );
            assert!(
                dir.glob
                    .trim_end_matches('/')
                    .split('/')
                    .all(|c| !c.is_empty()),
                "{} has an empty component",
                dir.glob
            );
            assert!(
                dir.sanctioned.ends_with('/') && !dir.sanctioned.starts_with('/'),
                "{}'s sanctioned home {} must be a repo-relative directory ending with '/'",
                dir.glob,
                dir.sanctioned
            );
            assert_eq!(
                deprecated_dir_of(dir.sanctioned),
                None,
                "{}'s sanctioned home {} is itself deprecated",
                dir.glob,
                dir.sanctioned
            );
            assert!(!dir.standard.is_empty(), "{} names no standard", dir.glob);
        }
    }
}
