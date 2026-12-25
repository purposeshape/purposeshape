//! The fast-tier runners (`support::faithful_runner_set`: the `check` runner
//! and the `eval` value runner) over a tempdir mini-corpus: what they
//! observe, what they cannot, and that a judged case reaches a real verdict.

mod support;

use std::path::Path;

use reify_spec_conformance::baseline::BaselineFile;
use reify_spec_conformance::layout::{FIXTURES_DIR, Layout, load_corpus};
use reify_spec_conformance::run::{CaseResult, run_case};
use reify_spec_conformance::verdict::{MismatchKind, Verdict};
use support::faithful_runner_set;

const SPEC: &str = "# Spec\n\n<!-- sc-anchor: sc-f3d1cd -->\nComparisons yield Bool.\n";

/// Every fixture's first two directives; each case names its own driver.
const HEADER: &str = "//@ anchors: sc-f3d1cd\n//@ tier: fast\n";

const CLEAN_BODY: &str = "structure def S {\n    param w : Length = 1mm\n}\n";

fn write(root: &Path, rel: &str, text: &str) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

/// A mini-repo with the spec, an empty tombstone sidecar and `fixtures`, each
/// `(name, directives, body)` written as `9.2/<name>.ri` with a matching
/// `module <name>` line unless the body supplies its own.
fn mini_repo(fixtures: &[(&str, &str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "docs/reify-language-spec.md", SPEC);
    write(dir.path(), "docs/reify-language-spec.tombstones", "");
    for (name, directives, body) in fixtures {
        let module = if body.starts_with("module ") {
            String::new()
        } else {
            format!("module {name}\n\n")
        };
        write(
            dir.path(),
            &format!("{FIXTURES_DIR}/9.2/{name}.ri"),
            &format!("{HEADER}{directives}\n{module}{body}"),
        );
    }
    dir
}

/// Run every fixture of the mini-repo on the faithful runner, by file stem.
fn run_all(root: &Path) -> Vec<(String, CaseResult)> {
    let layout = Layout::for_repo(root);
    let corpus = load_corpus(&layout);
    assert!(corpus.errors.is_empty(), "{:#?}", corpus.errors);
    let runners = faithful_runner_set(root);
    let baseline = BaselineFile::parse("").expect("an empty baseline parses");
    corpus
        .fixtures
        .iter()
        .map(|f| {
            let stem = Path::new(&f.path)
                .file_stem()
                .unwrap()
                .to_string_lossy()
                .into_owned();
            (stem, run_case(f, &runners, &baseline))
        })
        .collect()
}

fn case<'a>(cases: &'a [(String, CaseResult)], name: &str) -> &'a CaseResult {
    &cases
        .iter()
        .find(|(stem, _)| stem == name)
        .unwrap_or_else(|| panic!("no case {name}"))
        .1
}

#[test]
fn the_faithful_runner_judges_check_phase_cases_and_refuses_eval_phase_ones() {
    let dir = mini_repo(&[
        (
            "clean_accept",
            "//@ driver: check\n//@ mode: accept\n",
            CLEAN_BODY,
        ),
        (
            "header_mismatch",
            "//@ driver: check\n//@ mode: reject\n//@ phase: check\n//@ code: E_MODULE_PATH_MISMATCH\n",
            "module not_this_file\n\nstructure def S {\n    param w : Length = 1mm\n}\n",
        ),
        (
            "silent_accept",
            "//@ driver: check\n//@ mode: reject\n//@ phase: check\n//@ code: E_FALLBACK_TYPE\n",
            CLEAN_BODY,
        ),
        (
            "eval_reject",
            "//@ driver: check\n//@ mode: reject\n//@ phase: eval\n//@ code: E_FALLBACK_TYPE\n",
            CLEAN_BODY,
        ),
    ]);
    let cases = run_all(dir.path());

    // Controls: a clean accept and an observed check-phase rejection PASS.
    for name in ["clean_accept", "header_mismatch"] {
        let result = case(&cases, name);
        assert_eq!(result.verdict, Verdict::Pass, "{name}: {}", result.detail());
    }

    // B5: a check-phase rejection whose source is clean is a silent accept.
    let silent = case(&cases, "silent_accept");
    match &silent.verdict {
        Verdict::Fail(mismatches) => assert!(
            mismatches
                .iter()
                .any(|m| m.kind == MismatchKind::SilentAccept),
            "{}",
            silent.detail()
        ),
        other => panic!("silent_accept must FAIL silent-accept, got {other:?}"),
    }

    // The rung stops after compiling: an eval-phase rejection is UNPROVABLE,
    // naming the shared engine constructor's owner.
    let eval = case(&cases, "eval_reject");
    match &eval.verdict {
        Verdict::Unprovable(reason) => {
            assert!(reason.contains("#6773"), "{reason}")
        }
        other => panic!("eval_reject must be UNPROVABLE naming #6773, got {other:?}"),
    }
}

/// `r` is `true and u` with `u` an unset Bool: undef by §9.2.3.
const KLEENE_BODY: &str =
    "structure def K {\n    param u : Bool\n    let r : Bool = true and u\n}\n";

const VALUE_TRUE_UNDEF: &str =
    "//@ driver: eval\n//@ mode: value\n//@ regime: closed-form\n//@ query: r == undef\n";
const VALUE_TRUE_TRUE: &str =
    "//@ driver: eval\n//@ mode: value\n//@ regime: closed-form\n//@ query: r == true\n";
const VALUE_ABSENT: &str =
    "//@ driver: eval\n//@ mode: value\n//@ regime: closed-form\n//@ query: no_such_let == true\n";

#[test]
fn the_value_runner_judges_value_fixtures_and_refuses_other_eval_modes() {
    let dir = mini_repo(&[
        ("value_pass", VALUE_TRUE_UNDEF, KLEENE_BODY),
        ("value_wrong", VALUE_TRUE_TRUE, KLEENE_BODY),
        ("value_absent", VALUE_ABSENT, KLEENE_BODY),
        (
            "eval_accept",
            "//@ driver: eval\n//@ mode: accept\n",
            CLEAN_BODY,
        ),
    ]);
    let cases = run_all(dir.path());

    // The observed undef is the expected one.
    let pass = case(&cases, "value_pass");
    assert_eq!(pass.verdict, Verdict::Pass, "{}", pass.detail());

    // The same source asserting `true` fails on the value alone.
    let wrong = case(&cases, "value_wrong");
    match &wrong.verdict {
        Verdict::Fail(mismatches) => {
            let kinds: Vec<MismatchKind> = mismatches.iter().map(|m| m.kind).collect();
            assert_eq!(kinds, vec![MismatchKind::WrongValue], "{}", wrong.detail());
            assert_eq!(
                wrong.detail(),
                format!("{FIXTURES_DIR}/9.2/value_wrong.ri@wrong-value")
            );
        }
        other => panic!("value_wrong must FAIL wrong-value, got {other:?}"),
    }

    // A query naming no cell cannot be observed: UNPROVABLE naming the cell.
    let absent = case(&cases, "value_absent");
    match &absent.verdict {
        Verdict::Unprovable(reason) => assert!(reason.contains("no_such_let"), "{reason}"),
        other => panic!("value_absent must be UNPROVABLE naming the cell, got {other:?}"),
    }

    // The value runner observes value fixtures only: an eval-driver accept
    // needs the engine, owned by the shared engine constructor.
    let accept = case(&cases, "eval_accept");
    match &accept.verdict {
        Verdict::Unprovable(reason) => assert!(reason.contains("#6773"), "{reason}"),
        other => panic!("eval_accept must be UNPROVABLE naming #6773, got {other:?}"),
    }
}
