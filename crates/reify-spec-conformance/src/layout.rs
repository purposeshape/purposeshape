//! Where the suite's files live, and the corpus walk.
//!
//! The corpus is `crates/reify-spec-conformance/fixtures/<section>/<name>.ri`,
//! exactly one level deep, where `<section>` is a spec section number
//! (`^[0-9]+(\.[0-9]+)*$`, e.g. `9.2`). A directory directly under `fixtures/`
//! whose name starts with `_` is NOT a spec section and is skipped unread
//! (`lib.rs` Obligation 2): [`is_non_section_dir`] is that rule's one home.

use std::path::{Path, PathBuf};

use crate::anchors::{AnchorIndex, SPEC_PATH, TOMBSTONES_PATH};
use crate::error::HarnessError;
use crate::fixture::Fixture;

/// The fixture tree, repo-relative.
pub const FIXTURES_DIR: &str = "crates/reify-spec-conformance/fixtures";
/// The generated manifest, repo-relative.
pub const MANIFEST_PATH: &str = "crates/reify-spec-conformance/manifest.json";
/// The divergence baseline, repo-relative.
pub const BASELINE_PATH: &str = "crates/reify-spec-conformance/divergence-baseline.txt";

/// The suite's paths under one repository root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    root: PathBuf,
}

/// Is a directory directly under `fixtures/` a non-section resident?
pub fn is_non_section_dir(name: &str) -> bool {
    name.starts_with('_')
}

/// `^[0-9]+(\.[0-9]+)*$` — a spec section number.
pub fn is_section_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .split('.')
            .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
}

/// The section of a repo-relative corpus path
/// (`<FIXTURES_DIR>/<section>/<name>.ri`).
pub fn section_of(rel: &str) -> Option<&str> {
    let rest = rel.strip_prefix(FIXTURES_DIR)?.strip_prefix('/')?;
    let (section, name) = rest.split_once('/')?;
    (is_section_name(section) && !name.contains('/')).then_some(section)
}

/// Typed fixtures plus every harness error met while loading them.
#[derive(Debug, Clone, Default)]
pub struct Corpus {
    pub fixtures: Vec<Fixture>,
    pub errors: Vec<HarnessError>,
}

impl Layout {
    pub fn for_repo(root: &Path) -> Layout {
        Layout {
            root: root.to_path_buf(),
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn fixtures_dir(&self) -> PathBuf {
        self.root.join(FIXTURES_DIR)
    }

    pub fn manifest_path(&self) -> PathBuf {
        self.root.join(MANIFEST_PATH)
    }

    pub fn baseline_path(&self) -> PathBuf {
        self.root.join(BASELINE_PATH)
    }

    pub fn spec_path(&self) -> PathBuf {
        self.root.join(SPEC_PATH)
    }

    pub fn tombstones_path(&self) -> PathBuf {
        self.root.join(TOMBSTONES_PATH)
    }

    /// Sorted repo-relative paths of every section fixture, plus a Layout
    /// error for every misplaced `.ri` or misnamed section directory.
    pub fn corpus_files(&self) -> (Vec<String>, Vec<HarnessError>) {
        let mut files = Vec::new();
        let mut misplaced: Vec<(String, String)> = Vec::new();
        let top = match sorted_entries(&self.fixtures_dir()) {
            Ok(entries) => entries,
            Err(err) => {
                return (
                    vec![],
                    vec![HarnessError::Io {
                        path: FIXTURES_DIR.to_string(),
                        err,
                    }],
                );
            }
        };
        for (name, path, is_dir) in top {
            let rel = format!("{FIXTURES_DIR}/{name}");
            if !is_dir {
                if is_ri(&name) {
                    misplaced.push((rel, "a fixture sits loose at the fixture-tree root; move it into `fixtures/<section>/`".into()));
                }
                continue;
            }
            if is_non_section_dir(&name) {
                continue;
            }
            if !is_section_name(&name) {
                misplaced.push((rel, "a section directory is named by its spec section number (^[0-9]+(\\.[0-9]+)*$, e.g. `9.2`)".into()));
                continue;
            }
            match sorted_entries(&path) {
                Ok(children) => {
                    for (child, child_path, child_is_dir) in children {
                        let child_rel = format!("{rel}/{child}");
                        if child_is_dir {
                            nested_ri(&child_path, &child_rel, &mut misplaced);
                        } else if is_ri(&child) {
                            files.push(child_rel);
                        }
                    }
                }
                Err(err) => misplaced.push((rel, format!("unreadable section directory: {err}"))),
            }
        }
        files.sort();
        misplaced.sort();
        let errors = misplaced
            .into_iter()
            .map(|(path, why)| HarnessError::Layout { path, why })
            .collect();
        (files, errors)
    }
}

/// Parse every section fixture against the repo's anchor index.
pub fn load_corpus(layout: &Layout) -> Corpus {
    let mut corpus = Corpus::default();
    let index = match AnchorIndex::load(layout.root()) {
        Ok(index) => index,
        Err(errors) => {
            corpus.errors = errors;
            return corpus;
        }
    };
    let (files, errors) = layout.corpus_files();
    corpus.errors = errors;
    for rel in files {
        let text = match std::fs::read_to_string(layout.root().join(&rel)) {
            Ok(text) => text,
            Err(e) => {
                corpus.errors.push(HarnessError::Io {
                    path: rel,
                    err: e.to_string(),
                });
                continue;
            }
        };
        match Fixture::from_source(&rel, &text, &index) {
            Ok(fixture) => corpus.fixtures.push(fixture),
            Err(mut errors) => corpus.errors.append(&mut errors),
        }
    }
    corpus
}

fn is_ri(name: &str) -> bool {
    Path::new(name).extension().and_then(|e| e.to_str()) == Some("ri")
}

/// `(name, path, is_dir)` for every entry of `dir`, sorted by name.
fn sorted_entries(dir: &Path) -> Result<Vec<(String, PathBuf, bool)>, String> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        out.push((name, path.clone(), path.is_dir()));
    }
    out.sort();
    Ok(out)
}

/// Report every `.ri` below a section directory's subdirectory.
fn nested_ri(dir: &Path, rel: &str, out: &mut Vec<(String, String)>) {
    let Ok(entries) = sorted_entries(dir) else {
        out.push((
            rel.to_string(),
            "unreadable directory below a section".into(),
        ));
        return;
    };
    for (name, path, is_dir) in entries {
        let child_rel = format!("{rel}/{name}");
        if is_dir {
            nested_ri(&path, &child_rel, out);
        } else if is_ri(&name) {
            out.push((
                child_rel,
                "a fixture sits exactly one level below `fixtures/`, in its section directory"
                    .into(),
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::HarnessError;
    use std::path::Path;

    fn write(root: &Path, rel: &str, text: &str) {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    const GOOD: &str =
        "//@ anchors: sc-f3d1cd\n//@ tier: fast\n//@ driver: check\n//@ mode: accept\nlet x = 1\n";

    fn mini_repo() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        write(
            root,
            "docs/reify-language-spec.md",
            "<!-- sc-anchor: sc-f3d1cd -->\nA.\n",
        );
        write(root, "docs/reify-language-spec.tombstones", "# none\n");
        write(root, &format!("{FIXTURES_DIR}/README.md"), "# charter\n");
        write(
            root,
            &format!("{FIXTURES_DIR}/_placement-probe/probe.ri"),
            "}}} not parseable {{{\n",
        );
        dir
    }

    fn layout_errors(errs: &[HarnessError]) -> Vec<(String, String)> {
        errs.iter()
            .map(|e| match e {
                HarnessError::Layout { path, why } => (path.clone(), why.clone()),
                other => panic!("expected only Layout errors, got {other:?}"),
            })
            .collect()
    }

    #[test]
    fn for_repo_names_every_artifact_under_the_root() {
        let l = Layout::for_repo(Path::new("/r"));
        assert_eq!(l.root(), Path::new("/r"));
        assert_eq!(
            l.fixtures_dir(),
            Path::new("/r/crates/reify-spec-conformance/fixtures")
        );
        assert_eq!(
            l.manifest_path(),
            Path::new("/r/crates/reify-spec-conformance/manifest.json")
        );
        assert_eq!(
            l.baseline_path(),
            Path::new("/r/crates/reify-spec-conformance/divergence-baseline.txt")
        );
        assert_eq!(l.spec_path(), Path::new("/r/docs/reify-language-spec.md"));
        assert_eq!(
            l.tombstones_path(),
            Path::new("/r/docs/reify-language-spec.tombstones")
        );
    }

    #[test]
    fn corpus_files_are_sorted_repo_relative_section_residents() {
        let dir = mini_repo();
        write(dir.path(), &format!("{FIXTURES_DIR}/9.2/b.ri"), GOOD);
        write(dir.path(), &format!("{FIXTURES_DIR}/9.2/a.ri"), GOOD);
        write(dir.path(), &format!("{FIXTURES_DIR}/10/c.ri"), GOOD);
        write(
            dir.path(),
            &format!("{FIXTURES_DIR}/9.2/notes.md"),
            "ignored\n",
        );
        let (files, errs) = Layout::for_repo(dir.path()).corpus_files();
        assert!(errs.is_empty(), "{errs:#?}");
        assert_eq!(
            files,
            vec![
                format!("{FIXTURES_DIR}/10/c.ri"),
                format!("{FIXTURES_DIR}/9.2/a.ri"),
                format!("{FIXTURES_DIR}/9.2/b.ri"),
            ]
        );
    }

    #[test]
    fn underscore_directories_are_skipped_unread() {
        let dir = mini_repo();
        let (files, errs) = Layout::for_repo(dir.path()).corpus_files();
        assert!(files.is_empty() && errs.is_empty(), "{files:?} {errs:#?}");
        let corpus = load_corpus(&Layout::for_repo(dir.path()));
        assert!(corpus.errors.is_empty(), "{:#?}", corpus.errors);
        assert!(corpus.fixtures.is_empty());
        assert!(is_non_section_dir("_placement-probe"));
        assert!(!is_non_section_dir("9.2"));
    }

    #[test]
    fn layout_violations_are_reported() {
        let dir = mini_repo();
        write(dir.path(), &format!("{FIXTURES_DIR}/loose.ri"), GOOD);
        write(dir.path(), &format!("{FIXTURES_DIR}/s9_2/a.ri"), GOOD);
        write(dir.path(), &format!("{FIXTURES_DIR}/misc/a.ri"), GOOD);
        write(dir.path(), &format!("{FIXTURES_DIR}/9.2/deeper/a.ri"), GOOD);
        let (files, errs) = Layout::for_repo(dir.path()).corpus_files();
        assert!(files.is_empty(), "{files:?}");
        let paths: Vec<String> = layout_errors(&errs).into_iter().map(|(p, _)| p).collect();
        assert_eq!(
            paths,
            vec![
                format!("{FIXTURES_DIR}/9.2/deeper/a.ri"),
                format!("{FIXTURES_DIR}/loose.ri"),
                format!("{FIXTURES_DIR}/misc"),
                format!("{FIXTURES_DIR}/s9_2"),
            ]
        );
    }

    #[test]
    fn section_names_are_dotted_numbers() {
        for ok in ["9", "9.2", "10.1.3"] {
            assert!(is_section_name(ok), "{ok}");
        }
        for bad in ["s9_2", "misc", "9.", ".9", "9..2", "9.x", ""] {
            assert!(!is_section_name(bad), "{bad}");
        }
        assert_eq!(section_of(&format!("{FIXTURES_DIR}/9.2/a.ri")), Some("9.2"));
        assert_eq!(section_of("elsewhere/a.ri"), None);
    }

    #[test]
    fn load_corpus_reports_every_error_from_every_file() {
        let dir = mini_repo();
        write(dir.path(), &format!("{FIXTURES_DIR}/9.2/good.ri"), GOOD);
        write(
            dir.path(),
            &format!("{FIXTURES_DIR}/9.2/colour.ri"),
            &GOOD.replace("//@ tier: fast\n", "//@ tier: fast\n//@ colour: blue\n"),
        );
        write(
            dir.path(),
            &format!("{FIXTURES_DIR}/9.2/stale.ri"),
            &GOOD.replace("sc-f3d1cd", "sc-abcdef"),
        );
        let corpus = load_corpus(&Layout::for_repo(dir.path()));
        assert_eq!(corpus.fixtures.len(), 1);
        assert_eq!(
            corpus.fixtures[0].path,
            format!("{FIXTURES_DIR}/9.2/good.ri")
        );
        assert_eq!(corpus.errors.len(), 2, "{:#?}", corpus.errors);
        assert!(
            corpus
                .errors
                .iter()
                .any(|e| matches!(e, HarnessError::UnknownDirective { .. }))
        );
        assert!(
            corpus
                .errors
                .iter()
                .any(|e| matches!(e, HarnessError::UnresolvedAnchor { .. }))
        );
    }

    #[test]
    fn an_absent_fixtures_dir_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let (_, errs) = Layout::for_repo(dir.path()).corpus_files();
        assert!(
            matches!(errs.as_slice(), [HarnessError::Io { .. }]),
            "{errs:#?}"
        );
    }
}
