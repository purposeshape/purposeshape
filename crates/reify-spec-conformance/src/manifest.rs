//! `manifest.json`: the generated index of the corpus.
//!
//! The manifest is DERIVED, never hand-written (PRD D4). [`derive`] is the one
//! derivation: `spec-conformance-manifest-gen --write` ([`regenerate`]) runs it
//! with freshly measured costs and writes the file, and `--check` ([`check`])
//! runs it again with the committed costs carried over and compares bytes, so
//! generation and check cannot disagree (the PTODO single-derivation model).
//!
//! `cost_ms` is measured, and wall time does not reproduce, so the check
//! carries each committed `cost_ms` instead of re-measuring it and requires
//! only that it be a non-negative integer: a hand edit to a cost VALUE is the
//! one edit the gate does not see (plan design decision 8). Every other field
//! is directive-derived and compared exactly. The merge-gate subset is a
//! manifest query ([`select`]), so tier membership has one source.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::baseline::BaselineFile;
use crate::error::HarnessError;
use crate::fixture::{Fixture, Tier};
use crate::layout::{Layout, MANIFEST_PATH, load_corpus, section_of};
use crate::observe::DriverSet;
use crate::run::run_case;
use crate::verdict::render_code;

/// Bumped on any incompatible change to [`Manifest`].
pub const MANIFEST_SCHEMA_VERSION: u32 = 1;

/// Every key of a case, in serialization order.
pub const CASE_FIELDS: &[&str] = &[
    "fixture", "section", "anchors", "tier", "driver", "mode", "phase", "codes", "regime",
    "features", "annex", "deferred", "cost_ms",
];

/// One fixture's entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ManifestCase {
    /// Full repo-relative path.
    pub fixture: String,
    pub section: String,
    pub anchors: Vec<String>,
    pub tier: String,
    pub driver: String,
    pub mode: String,
    pub phase: Option<String>,
    /// Declared `code:` values, as mnemonics.
    pub codes: Vec<String>,
    pub regime: Option<String>,
    pub features: Vec<String>,
    pub annex: Vec<String>,
    /// The `deferred: #NNNN` task id.
    pub deferred: Option<u32>,
    pub cost_ms: u64,
}

/// The whole manifest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub schema_version: u32,
    pub cases: Vec<ManifestCase>,
}

/// Derive the manifest from typed fixtures, taking each case's cost from
/// `cost_of(fixture path)`.
pub fn derive(fixtures: &[Fixture], cost_of: &dyn Fn(&str) -> u64) -> Manifest {
    let mut cases: Vec<ManifestCase> = fixtures
        .iter()
        .map(|f| ManifestCase {
            fixture: f.path.clone(),
            section: section_of(&f.path).unwrap_or_default().to_string(),
            anchors: f.anchors.clone(),
            tier: f.tier.as_str().to_string(),
            driver: f.driver.as_str().to_string(),
            mode: f.mode.as_str().to_string(),
            phase: f.phase.map(|p| p.as_str().to_string()),
            codes: f.codes.iter().map(|c| render_code(*c)).collect(),
            regime: f.regime.map(|r| r.as_str().to_string()),
            features: f.features.clone(),
            annex: f.annex.clone(),
            deferred: f.deferred.as_ref().map(|d| d.task),
            cost_ms: cost_of(&f.path),
        })
        .collect();
    cases.sort_by(|a, b| a.fixture.cmp(&b.fixture));
    Manifest {
        schema_version: MANIFEST_SCHEMA_VERSION,
        cases,
    }
}

/// Pretty JSON, fixed key order, trailing newline.
pub fn render(manifest: &Manifest) -> String {
    let mut text = serde_json::to_string_pretty(manifest).expect("Manifest always serializes");
    text.push('\n');
    text
}

/// The cases of `tier` — the per-tier subset is a manifest query.
pub fn select(manifest: &Manifest, tier: Tier) -> Vec<&ManifestCase> {
    manifest
        .cases
        .iter()
        .filter(|c| c.tier == tier.as_str())
        .collect()
}

impl Manifest {
    /// Read and parse the committed manifest.
    pub fn load(layout: &Layout) -> Result<Manifest, HarnessError> {
        let io = |err: String| HarnessError::Io {
            path: MANIFEST_PATH.to_string(),
            err,
        };
        let text =
            std::fs::read_to_string(layout.manifest_path()).map_err(|e| io(e.to_string()))?;
        serde_json::from_str(&text).map_err(|e| io(e.to_string()))
    }
}

/// Re-measure every case through the runner and rewrite `manifest.json`.
pub fn regenerate(layout: &Layout, drivers: &DriverSet) -> Result<Manifest, Vec<HarnessError>> {
    let corpus = load_corpus(layout);
    if !corpus.errors.is_empty() {
        return Err(corpus.errors);
    }
    let costs: BTreeMap<String, u64> = corpus
        .fixtures
        .iter()
        .map(|f| {
            let result = run_case(f, drivers, &BaselineFile::default());
            (f.path.clone(), result.cost_ms)
        })
        .collect();
    let manifest = derive(&corpus.fixtures, &|path| {
        costs.get(path).copied().unwrap_or(0)
    });
    std::fs::write(layout.manifest_path(), render(&manifest)).map_err(|e| {
        vec![HarnessError::Io {
            path: MANIFEST_PATH.to_string(),
            err: e.to_string(),
        }]
    })?;
    Ok(manifest)
}

/// One way the committed manifest departs from the derivation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Drift {
    /// The case's fixture path, or empty for a file-level drift.
    pub fixture: String,
    /// The field, or `(case)` / `(order)` / `(file)`.
    pub field: String,
    pub why: String,
}

impl fmt::Display for Drift {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let case = if self.fixture.is_empty() {
            "(manifest)"
        } else {
            self.fixture.as_str()
        };
        write!(
            f,
            "manifest drift in {MANIFEST_PATH}: {case} field `{}`: {}",
            self.field, self.why
        )
    }
}

/// The outcome of [`check`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CheckOutcome {
    Ok,
    Drift(Vec<Drift>),
    HarnessErrors(Vec<HarnessError>),
}

fn drift(fixture: &str, field: &str, why: impl Into<String>) -> Drift {
    Drift {
        fixture: fixture.to_string(),
        field: field.to_string(),
        why: why.into(),
    }
}

/// Compare the committed manifest with the derivation.
pub fn check(layout: &Layout) -> CheckOutcome {
    let corpus = load_corpus(layout);
    if !corpus.errors.is_empty() {
        return CheckOutcome::HarnessErrors(corpus.errors);
    }
    const REGEN: &str = "regenerate with `spec-conformance-manifest-gen --write`";
    let text = match std::fs::read_to_string(layout.manifest_path()) {
        Ok(text) => text,
        Err(e) => {
            return CheckOutcome::Drift(vec![drift(
                "",
                "(file)",
                format!("unreadable ({e}); {REGEN}"),
            )]);
        }
    };
    let committed: Value = match serde_json::from_str(&text) {
        Ok(v) => v,
        Err(e) => {
            return CheckOutcome::Drift(vec![drift(
                "",
                "(file)",
                format!("not JSON ({e}); {REGEN}"),
            )]);
        }
    };
    let mut out = Vec::new();
    let Some(top) = committed.as_object() else {
        return CheckOutcome::Drift(vec![drift(
            "",
            "(file)",
            format!("not a JSON object; {REGEN}"),
        )]);
    };
    for key in top
        .keys()
        .filter(|k| !["schema_version", "cases"].contains(&k.as_str()))
    {
        out.push(drift("", key, "unknown top-level field"));
    }
    if top.get("schema_version") != Some(&Value::from(MANIFEST_SCHEMA_VERSION)) {
        out.push(drift(
            "",
            "schema_version",
            format!("must be {MANIFEST_SCHEMA_VERSION}"),
        ));
    }
    let empty = Vec::new();
    let cases = top.get("cases").and_then(Value::as_array).unwrap_or(&empty);

    let mut committed_by_fixture: BTreeMap<String, &serde_json::Map<String, Value>> =
        BTreeMap::new();
    let mut committed_order = Vec::new();
    let mut costs = BTreeMap::new();
    for (i, case) in cases.iter().enumerate() {
        let Some(obj) = case.as_object() else {
            out.push(drift(
                &format!("(case #{i})"),
                "(case)",
                "not a JSON object",
            ));
            continue;
        };
        let Some(fixture) = obj.get("fixture").and_then(Value::as_str) else {
            out.push(drift(
                &format!("(case #{i})"),
                "fixture",
                "missing or not a string",
            ));
            continue;
        };
        if committed_by_fixture
            .insert(fixture.to_string(), obj)
            .is_some()
        {
            out.push(drift(fixture, "(case)", "listed twice"));
        }
        committed_order.push(fixture.to_string());
        match obj.get("cost_ms") {
            None => out.push(drift(
                fixture,
                "cost_ms",
                "missing; it is measured by --write",
            )),
            Some(v) => match v.as_u64() {
                Some(cost) => {
                    costs.insert(fixture.to_string(), cost);
                }
                None => out.push(drift(
                    fixture,
                    "cost_ms",
                    format!("`{v}` is not a non-negative integer"),
                )),
            },
        }
    }

    let expected = derive(&corpus.fixtures, &|path| {
        costs.get(path).copied().unwrap_or(0)
    });
    let mut derived_fixtures = BTreeSet::new();
    for case in &expected.cases {
        derived_fixtures.insert(case.fixture.clone());
        let Some(obj) = committed_by_fixture.get(&case.fixture) else {
            out.push(drift(
                &case.fixture,
                "(case)",
                format!("missing from the manifest; {REGEN}"),
            ));
            continue;
        };
        let derived = serde_json::to_value(case).expect("ManifestCase always serializes");
        for key in obj.keys().filter(|k| !CASE_FIELDS.contains(&k.as_str())) {
            out.push(drift(&case.fixture, key, "unknown field"));
        }
        for field in CASE_FIELDS.iter().filter(|f| **f != "cost_ms") {
            let (have, want) = (obj.get(*field), derived.get(*field));
            if have != want {
                let show = |v: Option<&Value>| v.map_or("(absent)".to_string(), Value::to_string);
                out.push(drift(
                    &case.fixture,
                    field,
                    format!("committed {}, derived {}", show(have), show(want)),
                ));
            }
        }
    }
    for fixture in committed_by_fixture
        .keys()
        .filter(|f| !derived_fixtures.contains(*f))
    {
        out.push(drift(fixture, "(case)", "no such fixture in the corpus"));
    }
    let mut sorted = committed_order.clone();
    sorted.sort();
    if sorted != committed_order {
        out.push(drift("", "(order)", "cases are not sorted by fixture path"));
    }
    if out.is_empty() && render(&expected) != text {
        out.push(drift(
            "",
            "(file)",
            format!("not in canonical form; {REGEN}"),
        ));
    }
    if out.is_empty() {
        CheckOutcome::Ok
    } else {
        CheckOutcome::Drift(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::HarnessError;
    use crate::fixture::{Driver, Mode, Phase, Tier};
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
        write(
            root,
            "docs/reify-language-spec.md",
            "<!-- sc-anchor: sc-f3d1cd -->\nA.\n<!-- sc-anchor: sc-000001 -->\nB.\n",
        );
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
            drift
                .iter()
                .any(|d| d.fixture.contains(fixture) && d.field == field),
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
        let m = derive(&corpus.fixtures, &|path| {
            if path.ends_with("a.ri") { 7 } else { 9 }
        });
        assert_eq!(m.schema_version, 1);
        let fixtures: Vec<&str> = m.cases.iter().map(|c| c.fixture.as_str()).collect();
        assert_eq!(
            fixtures,
            vec![
                format!("{FIXTURES_DIR}/10/a.ri"),
                format!("{FIXTURES_DIR}/9.2/b.ri")
            ]
        );
        let b = &m.cases[1];
        assert_eq!(b.section, "9.2");
        assert_eq!(b.anchors, vec!["sc-f3d1cd", "sc-000001"]);
        assert_eq!(
            (b.tier, b.driver, b.mode),
            (Tier::Cli, Driver::Check, Mode::Reject)
        );
        assert_eq!(b.phase, Some(Phase::Check));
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
        let keys: Vec<String> = serde_json::from_str::<serde_json::Value>(&text).unwrap()["cases"]
            [0]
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
        let fast: Vec<&str> = select(&m, Tier::Fast)
            .iter()
            .map(|c| c.fixture.as_str())
            .collect();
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
            write(
                root,
                MANIFEST_PATH,
                &(serde_json::to_string_pretty(&v).unwrap() + "\n"),
            );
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

        // Control: the committed bytes restored. (A serde_json::Value round
        // trip is not a control: without serde_json's preserve_order it sorts
        // keys, which the byte-exact gate rightly reports as non-canonical.)
        write(root, MANIFEST_PATH, &clean);
        assert_eq!(
            check(&Layout::for_repo(root)),
            CheckOutcome::Ok,
            "unedited control"
        );
    }

    #[test]
    fn a_manifest_with_an_unknown_tier_does_not_load() {
        let dir = mini_repo();
        let root = dir.path();
        regenerate_in(root);
        let clean = manifest_text(root);
        assert_eq!(clean.matches("\"tier\": \"fast\"").count(), 1);
        write(
            root,
            MANIFEST_PATH,
            &clean.replacen("\"tier\": \"fast\"", "\"tier\": \"warp\"", 1),
        );
        match Manifest::load(&Layout::for_repo(root)) {
            Err(HarnessError::Io { path, .. }) => assert_eq!(path, MANIFEST_PATH),
            other => panic!("an unknown tier must not load, got {other:?}"),
        }
        assert_drift(root, "10/a.ri", "tier");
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
        write(
            dir.path(),
            &format!("{FIXTURES_DIR}/10/a.ri"),
            &A.replace("//@ tier: fast\n", "//@ tier: fast\n//@ colour: blue\n"),
        );
        match check(&Layout::for_repo(dir.path())) {
            CheckOutcome::HarnessErrors(errs) => {
                assert!(
                    errs.iter()
                        .any(|e| matches!(e, HarnessError::UnknownDirective { .. })),
                    "{errs:#?}"
                );
            }
            other => panic!("expected HarnessErrors, got {other:?}"),
        }
    }
}
