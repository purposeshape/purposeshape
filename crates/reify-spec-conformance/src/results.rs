#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::{Driver as DriverKind, Tier};
    use crate::run::CaseResult;
    use crate::verdict::Verdict;

    fn case(verdict: Verdict) -> CaseResult {
        CaseResult {
            fixture: "crates/reify-spec-conformance/fixtures/9.2/a.ri".into(),
            anchors: vec!["sc-f3d1cd".into()],
            tier: Tier::Fast,
            driver: DriverKind::Check,
            verdict,
            cost_ms: 3,
            observed: None,
        }
    }

    #[test]
    fn the_document_has_the_versioned_schema() {
        let doc = results_doc(&[
            case(Verdict::Unprovable("no driver (#6908)".into())),
            case(Verdict::Waived("deferred: #6909 later".into())),
        ]);
        let json: serde_json::Value = serde_json::from_str(&render_results(&doc)).unwrap();
        assert_eq!(json["schema_version"], 1);
        let row = &json["rows"][0];
        let keys: Vec<&str> = row.as_object().unwrap().keys().map(String::as_str).collect();
        assert_eq!(keys.len(), 7, "{keys:?}");
        for key in ["anchor", "fixture", "tier", "driver", "verdict", "cost_ms", "detail"] {
            assert!(row.get(key).is_some(), "row lacks {key}: {row}");
        }
        assert_eq!(row["fixture"], "crates/reify-spec-conformance/fixtures/9.2/a.ri");
        assert_eq!(row["tier"], "fast");
        assert_eq!(row["driver"], "check");
        assert_eq!(row["verdict"], "UNPROVABLE");
        assert_eq!(row["detail"], "no driver (#6908)");
        assert!(row["cost_ms"].is_u64());
        assert_eq!(json["rows"][1]["verdict"], "WAIVED");
    }

    #[test]
    fn verdict_strings_are_the_prd_algebra() {
        for (v, s) in [
            (Verdict::Pass, "PASS"),
            (Verdict::Fail(vec![]), "FAIL"),
            (Verdict::Unprovable("r".into()), "UNPROVABLE"),
            (Verdict::Baselined(vec![6908]), "BASELINED"),
            (Verdict::Waived("w".into()), "WAIVED"),
        ] {
            assert_eq!(results_doc(&[case(v)]).rows[0].verdict, s);
        }
    }

    #[test]
    fn write_results_creates_the_file_and_its_parents() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("nested").join("target");
        let doc = results_doc(&[case(Verdict::Pass)]);
        let written = write_results(&target, &doc).expect("write");
        assert_eq!(written, target.join("spec-conformance").join("results.json"));
        let back: ResultsDoc = serde_json::from_str(&std::fs::read_to_string(&written).unwrap()).unwrap();
        assert_eq!(back, doc);
    }

    #[test]
    fn results_dir_prefers_cargo_target_dir() {
        let root = std::path::Path::new("/repo");
        assert_eq!(results_dir_from(root, None), root.join("target"));
        assert_eq!(results_dir_from(root, Some("/elsewhere".into())), std::path::Path::new("/elsewhere"));
        assert_eq!(results_dir_from(root, Some("rel".into())), root.join("rel"));
    }
}
