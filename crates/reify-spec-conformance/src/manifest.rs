#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::HarnessError;
    use crate::fixture::Tier;
    use crate::layout::{FIXTURES_DIR, Layout, MANIFEST_PATH, load_corpus};
    use crate::observe::DriverSet;
    use std::path::Path;

    fn write(root: &Path, rel: &str, text: &str) {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    const A: &str = "//@ anchors: sc-f3d1cd\n//@ tier: fast\n//@ driver: check\n//@ mode: accept\n//@ phase: check\nlet x = 1\n";
    const B: &str = "//@ anchors: sc-f3d1cd, sc-000001\n//@ tier: cli\n//@ driver: check\n//@ mode: reject\n//@ phase: check\n//@ code: E_FALLBACK_TYPE\n//@ feature: units\n//@ deferred: #6913 cli runner\nlet x = 1\n";

    fn mini_repo() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        write(root, "docs/reify-language-spec.md", "<!-- sc-anchor: sc-f3d1cd -->\nA.\n<!-- sc-anchor: sc-000001 -->\nB.\n");
        write(root, "docs/reify-language-spec.tombstones", "");
        write(root, &format!("{FIXTURES_DIR}/9.2/b.ri"), B);
        write(root, &format!("{FIXTURES_DIR}/10/a.ri"), A);
        dir
    }

    fn manifest_text(root: &Path) -> String {
        std::fs::read_to_string(root.join(MANIFEST_PATH)).unwrap()
    }

    fn regenerate_in(root: &Path) -> Manifest {
        regenerate(&Layout::for_repo(root), &DriverSet::in_tree()).expect("regenerate")
    }

    fn drift_of(root: &Path) -> Vec<Drift> {
        match check(&Layout::for_repo(root)) {
            CheckOutcome::Drift(d) => d,
            other => panic!("expected drift, got {other:?}"),
        }
    }

    fn assert_drift(root: &Path, fixture: &str, field: &str) {
        let drift = drift_of(root);
        assert!(
            drift.iter().any(|d| d.fixture.contains(fixture) && d.field == field),
            "expected drift on {fixture} / {field}, got {drift:#?}"
        );
        for d in &drift {
            assert!(d.to_string().contains(MANIFEST_PATH), "{d}");
        }
    }

    #[test]
    fn derive_gives_one_sorted_case_per_fixture() {
        let dir = mini_repo();
        let corpus = load_corpus(&Layout::for_repo(dir.path()));
        assert!(corpus.errors.is_empty(), "{:#?}", corpus.errors);
        let m = derive(&corpus.fixtures, &|path| if path.ends_with("a.ri") { 7 } else { 9 });
        assert_eq!(m.schema_version, 1);
        let fixtures: Vec<&str> = m.cases.iter().map(|c| c.fixture.as_str()).collect();
        assert_eq!(fixtures, vec![format!("{FIXTURES_DIR}/10/a.ri"), format!("{FIXTURES_DIR}/9.2/b.ri")]);
        let b = &m.cases[1];
        assert_eq!(b.section, "9.2");
        assert_eq!(b.anchors, vec!["sc-f3d1cd", "sc-000001"]);
        assert_eq!((b.tier.as_str(), b.driver.as_str(), b.mode.as_str()), ("cli", "check", "reject"));
        assert_eq!(b.phase.as_deref(), Some("check"));
        assert_eq!(b.codes, vec!["E_FALLBACK_TYPE"]);
        assert_eq!(b.regime, None);
        assert_eq!(b.features, vec!["units"]);
        assert!(b.annex.is_empty());
        assert_eq!(b.deferred, Some(6913));
        assert_eq!((m.cases[0].cost_ms, b.cost_ms), (7, 9));
    }

    #[test]
    fn rendering_is_byte_stable_pretty_json_with_fixed_keys() {
        let dir = mini_repo();
        let corpus = load_corpus(&Layout::for_repo(dir.path()));
        let m = derive(&corpus.fixtures, &|_| 1);
        let text = render(&m);
        assert!(text.ends_with("}\n"));
        assert_eq!(text, render(&derive(&corpus.fixtures, &|_| 1)));
        let keys: Vec<String> = serde_json::from_str::<serde_json::Value>(&text).unwrap()["cases"][0]
            .as_object()
            .unwrap()
            .keys()
            .cloned()
            .collect();
        assert_eq!(keys.len(), CASE_FIELDS.len());
        let first = text.find("\"fixture\"").unwrap();
        let last = text.find("\"cost_ms\"").unwrap();
        assert!(first < last, "fixture comes first, cost_ms last");
    }

    #[test]
    fn select_is_a_manifest_query() {
        let dir = mini_repo();
        let m = regenerate_in(dir.path());
        let fast: Vec<&str> = select(&m, Tier::Fast).iter().map(|c| c.fixture.as_str()).collect();
        assert_eq!(fast, vec![format!("{FIXTURES_DIR}/10/a.ri")]);
    }

    #[test]
    fn check_passes_on_a_just_written_manifest() {
        let dir = mini_repo();
        regenerate_in(dir.path());
        assert_eq!(check(&Layout::for_repo(dir.path())), CheckOutcome::Ok);
    }

    #[test]
    fn a_changed_cost_value_alone_is_not_drift() {
        let dir = mini_repo();
        regenerate_in(dir.path());
        let text = manifest_text(dir.path());
        let re = text.replacen("\"cost_ms\": 0", "\"cost_ms\": 4242", 1);
        let re = if re == text {
            // Measured cost was non-zero; rewrite the first cost_ms value.
            let at = text.find("\"cost_ms\": ").unwrap() + "\"cost_ms\": ".len();
            let end = at + text[at..].find(|c: char| !c.is_ascii_digit()).unwrap();
            format!("{}4242{}", &text[..at], &text[end..])
        } else {
            re
        };
        write(dir.path(), MANIFEST_PATH, &re);
        assert_eq!(check(&Layout::for_repo(dir.path())), CheckOutcome::Ok);
    }

    #[test]
    fn hand_edits_are_drift_naming_fixture_and_field() {
        let dir = mini_repo();
        let root = dir.path();
        regenerate_in(root);
        let clean = manifest_text(root);
        let edit = |f: &dyn Fn(&mut serde_json::Value)| {
            let mut v: serde_json::Value = serde_json::from_str(&clean).unwrap();
            f(&mut v);
            write(root, MANIFEST_PATH, &(serde_json::to_string_pretty(&v).unwrap() + "\n"));
        };

        edit(&|v| v["cases"][0]["tier"] = "cli".into());
        assert_drift(root, "10/a.ri", "tier");

        edit(&|v| {
            v["cases"].as_array_mut().unwrap().remove(1);
        });
        assert_drift(root, "9.2/b.ri", "(case)");

        edit(&|v| {
            let mut ghost = v["cases"][1].clone();
            ghost["fixture"] = format!("{FIXTURES_DIR}/9.2/ghost.ri").into();
            v["cases"].as_array_mut().unwrap().push(ghost);
        });
        assert_drift(root, "9.2/ghost.ri", "(case)");

        edit(&|v| v["cases"][0]["colour"] = "blue".into());
        assert_drift(root, "10/a.ri", "colour");

        edit(&|v| v["cases"].as_array_mut().unwrap().reverse());
        assert_drift(root, "", "(order)");

        edit(&|v| {
            v["cases"][0].as_object_mut().unwrap().remove("cost_ms");
        });
        assert_drift(root, "10/a.ri", "cost_ms");

        edit(&|v| v["cases"][0]["cost_ms"] = "fast".into());
        assert_drift(root, "10/a.ri", "cost_ms");

        edit(&|v| v["cases"][0]["cost_ms"] = (-3).into());
        assert_drift(root, "10/a.ri", "cost_ms");

        edit(&|_| {});
        assert_eq!(check(&Layout::for_repo(root)), CheckOutcome::Ok, "unedited control");
    }

    #[test]
    fn a_missing_manifest_is_drift() {
        let dir = mini_repo();
        assert_drift(dir.path(), "", "(file)");
    }

    #[test]
    fn harness_errors_fail_the_check_rather_than_pass() {
        let dir = mini_repo();
        regenerate_in(dir.path());
        write(dir.path(), &format!("{FIXTURES_DIR}/10/a.ri"), &A.replace("//@ tier: fast\n", "//@ tier: fast\n//@ colour: blue\n"));
        match check(&Layout::for_repo(dir.path())) {
            CheckOutcome::HarnessErrors(errs) => {
                assert!(errs.iter().any(|e| matches!(e, HarnessError::UnknownDirective { .. })), "{errs:#?}");
            }
            other => panic!("expected HarnessErrors, got {other:?}"),
        }
    }
}
