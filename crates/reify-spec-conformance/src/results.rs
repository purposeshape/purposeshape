//! `results.json`: the per-clause verdicts of one run.
//!
//! One row per (fixture, cited anchor), so a consumer such as PSPEC (#6909)
//! reads verdicts by clause. Written under the cargo target directory and
//! never committed.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::HarnessError;
use crate::fixture::{Driver, Tier};
use crate::run::CaseResult;
use crate::verdict::VerdictKind;

/// Bumped on any incompatible change to [`ResultsDoc`].
pub const RESULTS_SCHEMA_VERSION: u32 = 1;

/// One clause's verdict from one fixture.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResultRow {
    pub anchor: String,
    /// Full repo-relative path.
    pub fixture: String,
    pub tier: Tier,
    pub driver: Driver,
    pub verdict: VerdictKind,
    pub cost_ms: u64,
    pub detail: String,
}

/// The whole results document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResultsDoc {
    pub schema_version: u32,
    pub rows: Vec<ResultRow>,
}

/// One row per (case, cited anchor), in case then anchor order.
pub fn results_doc(cases: &[CaseResult]) -> ResultsDoc {
    let rows = cases
        .iter()
        .flat_map(|c| {
            c.anchors.iter().map(move |anchor| ResultRow {
                anchor: anchor.clone(),
                fixture: c.fixture.clone(),
                tier: c.tier,
                driver: c.driver,
                verdict: c.verdict.kind(),
                cost_ms: c.cost_ms,
                detail: c.detail(),
            })
        })
        .collect();
    ResultsDoc {
        schema_version: RESULTS_SCHEMA_VERSION,
        rows,
    }
}

/// Pretty JSON with a trailing newline.
fn render_results(doc: &ResultsDoc) -> String {
    let mut text = serde_json::to_string_pretty(doc).expect("ResultsDoc always serializes");
    text.push('\n');
    text
}

/// Write `<target_dir>/spec-conformance/results.json`, creating its parents.
pub fn write_results(target_dir: &Path, doc: &ResultsDoc) -> Result<PathBuf, HarnessError> {
    let dir = target_dir.join("spec-conformance");
    let path = dir.join("results.json");
    let io = |e: std::io::Error| HarnessError::Io {
        path: path.display().to_string(),
        err: e.to_string(),
    };
    std::fs::create_dir_all(&dir).map_err(io)?;
    std::fs::write(&path, render_results(doc)).map_err(io)?;
    Ok(path)
}

/// The cargo target directory: `$CARGO_TARGET_DIR` read at run time, else
/// `<repo_root>/target`.
// G-allow: where #6909's §9.2 slice writes target/spec-conformance/results.json via write_results; no non-test caller until then
pub fn results_dir(repo_root: &Path) -> PathBuf {
    results_dir_from(repo_root, std::env::var("CARGO_TARGET_DIR").ok())
}

/// [`results_dir`] with the environment value passed in; a relative
/// `CARGO_TARGET_DIR` resolves against the repo root.
fn results_dir_from(repo_root: &Path, cargo_target_dir: Option<String>) -> PathBuf {
    match cargo_target_dir.filter(|d| !d.is_empty()) {
        Some(dir) => repo_root.join(dir),
        None => repo_root.join("target"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::{Driver as DriverKind, Tier};
    use crate::run::CaseResult;
    use crate::verdict::{Verdict, VerdictKind};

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
        let keys: Vec<&str> = row
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(keys.len(), 7, "{keys:?}");
        for key in [
            "anchor", "fixture", "tier", "driver", "verdict", "cost_ms", "detail",
        ] {
            assert!(row.get(key).is_some(), "row lacks {key}: {row}");
        }
        assert_eq!(
            row["fixture"],
            "crates/reify-spec-conformance/fixtures/9.2/a.ri"
        );
        assert_eq!(row["tier"], "fast");
        assert_eq!(row["driver"], "check");
        assert_eq!(row["verdict"], "UNPROVABLE");
        assert_eq!(row["detail"], "no driver (#6908)");
        assert!(row["cost_ms"].is_u64());
        assert_eq!(json["rows"][1]["verdict"], "WAIVED");
    }

    #[test]
    fn verdict_strings_are_the_prd_algebra() {
        for (v, kind, s) in [
            (Verdict::Pass, VerdictKind::Pass, "PASS"),
            (Verdict::Fail(vec![]), VerdictKind::Fail, "FAIL"),
            (
                Verdict::Unprovable("r".into()),
                VerdictKind::Unprovable,
                "UNPROVABLE",
            ),
            (
                Verdict::Baselined(vec![6908]),
                VerdictKind::Baselined,
                "BASELINED",
            ),
            (Verdict::Waived("w".into()), VerdictKind::Waived, "WAIVED"),
        ] {
            let doc = results_doc(&[case(v)]);
            assert_eq!(doc.rows[0].verdict, kind);
            let json: serde_json::Value = serde_json::from_str(&render_results(&doc)).unwrap();
            assert_eq!(json["rows"][0]["verdict"], s);
        }
    }

    #[test]
    fn a_misspelt_verdict_or_tier_is_not_a_results_doc() {
        let text = render_results(&results_doc(&[case(Verdict::Unprovable(
            "no driver (#6908)".into(),
        ))]));
        assert!(serde_json::from_str::<ResultsDoc>(&text).is_ok(), "control");
        for (from, to) in [
            ("\"UNPROVABLE\"", "\"UNPROVEABLE\""),
            ("\"fast\"", "\"fats\""),
        ] {
            assert_eq!(text.matches(from).count(), 1, "{from} occurs once");
            let bad = text.replacen(from, to, 1);
            assert!(
                serde_json::from_str::<ResultsDoc>(&bad).is_err(),
                "{to} must not deserialize"
            );
        }
    }

    #[test]
    fn write_results_creates_the_file_and_its_parents() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("nested").join("target");
        let doc = results_doc(&[case(Verdict::Pass)]);
        let written = write_results(&target, &doc).expect("write");
        assert_eq!(
            written,
            target.join("spec-conformance").join("results.json")
        );
        let back: ResultsDoc =
            serde_json::from_str(&std::fs::read_to_string(&written).unwrap()).unwrap();
        assert_eq!(back, doc);
    }

    #[test]
    fn results_dir_prefers_cargo_target_dir() {
        let root = std::path::Path::new("/repo");
        assert_eq!(results_dir_from(root, None), root.join("target"));
        assert_eq!(
            results_dir_from(root, Some("/elsewhere".into())),
            std::path::Path::new("/elsewhere")
        );
        assert_eq!(results_dir_from(root, Some("rel".into())), root.join("rel"));
    }
}
