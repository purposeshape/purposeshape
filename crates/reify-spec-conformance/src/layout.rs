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
        write(root, "docs/reify-language-spec.md", "<!-- sc-anchor: sc-f3d1cd -->\nA.\n");
        write(root, "docs/reify-language-spec.tombstones", "# none\n");
        write(root, &format!("{FIXTURES_DIR}/README.md"), "# charter\n");
        write(root, &format!("{FIXTURES_DIR}/_placement-probe/probe.ri"), "}}} not parseable {{{\n");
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
        assert_eq!(l.fixtures_dir(), Path::new("/r/crates/reify-spec-conformance/fixtures"));
        assert_eq!(l.manifest_path(), Path::new("/r/crates/reify-spec-conformance/manifest.json"));
        assert_eq!(
            l.baseline_path(),
            Path::new("/r/crates/reify-spec-conformance/divergence-baseline.txt")
        );
        assert_eq!(l.spec_path(), Path::new("/r/docs/reify-language-spec.md"));
        assert_eq!(l.tombstones_path(), Path::new("/r/docs/reify-language-spec.tombstones"));
    }

    #[test]
    fn corpus_files_are_sorted_repo_relative_section_residents() {
        let dir = mini_repo();
        write(dir.path(), &format!("{FIXTURES_DIR}/9.2/b.ri"), GOOD);
        write(dir.path(), &format!("{FIXTURES_DIR}/9.2/a.ri"), GOOD);
        write(dir.path(), &format!("{FIXTURES_DIR}/10/c.ri"), GOOD);
        write(dir.path(), &format!("{FIXTURES_DIR}/9.2/notes.md"), "ignored\n");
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
        assert_eq!(corpus.fixtures[0].path, format!("{FIXTURES_DIR}/9.2/good.ri"));
        assert_eq!(corpus.errors.len(), 2, "{:#?}", corpus.errors);
        assert!(corpus.errors.iter().any(|e| matches!(e, HarnessError::UnknownDirective { .. })));
        assert!(corpus.errors.iter().any(|e| matches!(e, HarnessError::UnresolvedAnchor { .. })));
    }

    #[test]
    fn an_absent_fixtures_dir_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let (_, errs) = Layout::for_repo(dir.path()).corpus_files();
        assert!(matches!(errs.as_slice(), [HarnessError::Io { .. }]), "{errs:#?}");
    }
}
