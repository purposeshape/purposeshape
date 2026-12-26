//! `manifest.json`: the generated index of the corpus.
//!
//! The manifest is DERIVED, never hand-written (PRD D4). [`derive()`] is the one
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
use crate::fixture::{Driver, Fixture, Mode, Phase, Regime, Tier};
use crate::layout::{FIXTURES_DIR, Layout, MANIFEST_PATH, load_corpus, section_of};
use crate::observe::RunnerSet;
use crate::run::run_case;
use crate::verdict::render_code;

/// Bumped on any incompatible change to [`Manifest`].
pub const MANIFEST_SCHEMA_VERSION: u32 = 1;

/// One fixture's entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ManifestCase {
    /// Full repo-relative path.
    pub fixture: String,
    pub section: String,
    pub anchors: Vec<String>,
    pub tier: Tier,
    pub driver: Driver,
    pub mode: Mode,
    pub phase: Option<Phase>,
    /// Declared `code:` values, as mnemonics.
    pub codes: Vec<String>,
    pub regime: Option<Regime>,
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
///
/// # Panics
///
/// If a fixture's path is not `<FIXTURES_DIR>/<section>/<name>.ri`. Corpus
/// fixtures always are (the layout walk loads nothing else), so a panic here
/// is a caller passing a fixture that is not from the corpus, never a
/// manifest to write with an empty section.
pub fn derive(fixtures: &[Fixture], cost_of: &dyn Fn(&str) -> u64) -> Manifest {
    let mut cases: Vec<ManifestCase> = fixtures
        .iter()
        .map(|f| ManifestCase {
            fixture: f.path.clone(),
            section: section_of(&f.path)
                .unwrap_or_else(|| {
                    panic!(
                        "derive takes corpus fixtures, at {FIXTURES_DIR}/<section>/<name>.ri; {} is not one",
                        f.path
                    )
                })
                .to_string(),
            anchors: f.anchors.clone(),
            tier: f.tier,
            driver: f.driver,
            mode: f.mode,
            phase: f.phase,
            codes: f.codes.iter().map(|c| render_code(*c)).collect(),
            regime: f.regime,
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
// G-allow: the per-tier subset query (external callers: tests/real_corpus.rs and tests/parity_gate.rs select the fast tier, tests/heavy_tier.rs the kernel and geometry tiers); the bins select no tier
pub fn select(manifest: &Manifest, tier: Tier) -> Vec<&ManifestCase> {
    manifest.cases.iter().filter(|c| c.tier == tier).collect()
}

impl Manifest {
    /// Read and parse the committed manifest. A read failure is `Io`; text
    /// that is not a manifest (bad JSON, an unknown field or spelling) is
    /// `MalformedArtifact` at the line serde reports.
    pub fn load(layout: &Layout) -> Result<Manifest, HarnessError> {
        let text =
            std::fs::read_to_string(layout.manifest_path()).map_err(|e| HarnessError::Io {
                path: MANIFEST_PATH.to_string(),
                err: e.to_string(),
            })?;
        serde_json::from_str(&text).map_err(|e| HarnessError::MalformedArtifact {
            path: MANIFEST_PATH.to_string(),
            line: e.line(),
            why: e.to_string(),
        })
    }
}

/// Re-measure every case through the runner and rewrite `manifest.json`.
pub fn regenerate(layout: &Layout, runners: &RunnerSet) -> Result<Manifest, Vec<HarnessError>> {
    let corpus = load_corpus(layout);
    if !corpus.errors.is_empty() {
        return Err(corpus.errors);
    }
    let costs: BTreeMap<String, u64> = corpus
        .fixtures
        .iter()
        .map(|f| {
            let result = run_case(f, runners, &BaselineFile::default());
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

const REGEN: &str = "regenerate with `spec-conformance-manifest-gen --write`";

/// The committed manifest, read case by case so a departure can be named by
/// fixture and field rather than as a whole-file parse failure.
struct Committed {
    by_fixture: BTreeMap<String, serde_json::Map<String, Value>>,
    /// Fixture paths in committed order.
    order: Vec<String>,
    /// Each case's committed `cost_ms`, when it is a non-negative integer.
    costs: BTreeMap<String, u64>,
}

/// Read the committed manifest's cases, with every case- or field-level
/// drift met on the way. `Err` is a file-level drift that leaves nothing to
/// compare (not JSON, or not an object).
fn read_committed(text: &str) -> Result<(Committed, Vec<Drift>), Drift> {
    let committed: Value = serde_json::from_str(text)
        .map_err(|e| drift("", "(file)", format!("not JSON ({e}); {REGEN}")))?;
    let Some(top) = committed.as_object() else {
        return Err(drift("", "(file)", format!("not a JSON object; {REGEN}")));
    };
    let mut out = Vec::new();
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
    let cases = match top.get("cases").and_then(Value::as_array) {
        Some(cases) => cases.as_slice(),
        None => {
            out.push(drift(
                "",
                "cases",
                format!("missing or not an array; {REGEN}"),
            ));
            &[]
        }
    };

    let mut read = Committed {
        by_fixture: BTreeMap::new(),
        order: Vec::new(),
        costs: BTreeMap::new(),
    };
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
        if read
            .by_fixture
            .insert(fixture.to_string(), obj.clone())
            .is_some()
        {
            out.push(drift(fixture, "(case)", "listed twice"));
        }
        read.order.push(fixture.to_string());
        match obj.get("cost_ms") {
            None => out.push(drift(
                fixture,
                "cost_ms",
                "missing; it is measured by --write",
            )),
            Some(v) => match v.as_u64() {
                Some(cost) => {
                    read.costs.insert(fixture.to_string(), cost);
                }
                None => out.push(drift(
                    fixture,
                    "cost_ms",
                    format!("`{v}` is not a non-negative integer"),
                )),
            },
        }
    }
    Ok((read, out))
}

/// Every way `committed` departs from `expected`, field by field. The fields
/// are `expected`'s own serialized keys, so [`ManifestCase`] is their one
/// home; `cost_ms` is carried over rather than compared (module doc).
fn compare(expected: &Manifest, committed: &Committed) -> Vec<Drift> {
    let mut out = Vec::new();
    let mut derived_fixtures = BTreeSet::new();
    for case in &expected.cases {
        derived_fixtures.insert(case.fixture.as_str());
        let Some(obj) = committed.by_fixture.get(&case.fixture) else {
            out.push(drift(
                &case.fixture,
                "(case)",
                format!("missing from the manifest; {REGEN}"),
            ));
            continue;
        };
        let derived = match serde_json::to_value(case) {
            Ok(Value::Object(fields)) => fields,
            _ => unreachable!("ManifestCase serializes to a JSON object"),
        };
        for key in obj.keys().filter(|k| !derived.contains_key(*k)) {
            out.push(drift(&case.fixture, key, "unknown field"));
        }
        for (field, want) in derived.iter().filter(|(f, _)| *f != "cost_ms") {
            let have = obj.get(field);
            if have != Some(want) {
                out.push(drift(
                    &case.fixture,
                    field,
                    format!(
                        "committed {}, derived {want}",
                        have.map_or("(absent)".to_string(), Value::to_string)
                    ),
                ));
            }
        }
    }
    for fixture in committed
        .by_fixture
        .keys()
        .filter(|f| !derived_fixtures.contains(f.as_str()))
    {
        out.push(drift(fixture, "(case)", "no such fixture in the corpus"));
    }
    let mut sorted = committed.order.clone();
    sorted.sort();
    if sorted != committed.order {
        out.push(drift("", "(order)", "cases are not sorted by fixture path"));
    }
    out
}

/// Compare the committed manifest with the derivation.
pub fn check(layout: &Layout) -> CheckOutcome {
    let corpus = load_corpus(layout);
    if !corpus.errors.is_empty() {
        return CheckOutcome::HarnessErrors(corpus.errors);
    }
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
    let (committed, mut out) = match read_committed(&text) {
        Ok(read) => read,
        Err(fatal) => return CheckOutcome::Drift(vec![fatal]),
    };
    // A case with no usable committed cost already drifts on `cost_ms`; the
    // 0 only fills the derivation, whose `cost_ms` is never compared.
    let expected = derive(&corpus.fixtures, &|path| {
        committed.costs.get(path).copied().unwrap_or(0)
    });
    out.extend(compare(&expected, &committed));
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
    use crate::observe::RunnerSet;
    use crate::test_support::{TWO_ANCHOR_SPEC, repo_with_spec, write};
    use std::path::Path;

    const A: &str =
        "//@ anchors: sc-f3d1cd\n//@ tier: fast\n//@ driver: check\n//@ mode: accept\nlet x = 1\n";
    const B: &str = "//@ anchors: sc-f3d1cd, sc-000001\n//@ tier: cli\n//@ driver: check\n//@ mode: reject\n//@ phase: check\n//@ code: E_FALLBACK_TYPE\n//@ feature: units\n//@ deferred: #6913 cli runner\nlet x = 1\n";

    fn mini_repo() -> tempfile::TempDir {
        let dir = repo_with_spec(TWO_ANCHOR_SPEC, "");
        let root = dir.path();
        write(root, &format!("{FIXTURES_DIR}/9.2/b.ri"), B);
        write(root, &format!("{FIXTURES_DIR}/10/a.ri"), A);
        dir
    }

    fn manifest_text(root: &Path) -> String {
        std::fs::read_to_string(root.join(MANIFEST_PATH)).unwrap()
    }

    fn regenerate_in(root: &Path) -> Manifest {
        regenerate(&Layout::for_repo(root), &RunnerSet::in_tree()).expect("regenerate")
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
        let case = serde_json::from_str::<serde_json::Value>(&text).unwrap()["cases"][0].clone();
        assert_eq!(
            serde_json::from_value::<ManifestCase>(case).expect("a rendered case reads back"),
            m.cases[0]
        );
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

        edit(&|v| {
            v["cases"][0].as_object_mut().unwrap().remove("mode");
        });
        assert_drift(root, "10/a.ri", "mode");

        edit(&|v| {
            v.as_object_mut().unwrap().remove("cases");
        });
        assert_drift(root, "", "cases");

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
        let tier_line = 1 + clean[..clean.find("\"tier\": \"fast\"").unwrap()]
            .matches('\n')
            .count();
        match Manifest::load(&Layout::for_repo(root)) {
            Err(HarnessError::MalformedArtifact { path, line, why }) => {
                assert_eq!((path.as_str(), line), (MANIFEST_PATH, tier_line));
                assert!(why.contains("warp"), "{why}");
            }
            other => panic!("an unknown tier must not load, got {other:?}"),
        }
        assert_drift(root, "10/a.ri", "tier");
    }

    #[test]
    #[should_panic(expected = "derive takes corpus fixtures")]
    fn derive_refuses_a_fixture_outside_a_section() {
        let index = crate::anchors::AnchorIndex::in_memory(TWO_ANCHOR_SPEC, "").unwrap();
        let loose = Fixture::from_source(&format!("{FIXTURES_DIR}/loose.ri"), A, &index)
            .expect("a valid fixture text");
        derive(&[loose], &|_| 0);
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
