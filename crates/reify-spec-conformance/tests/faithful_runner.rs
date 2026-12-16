//! The fast-tier faithful runner (`support::faithful_runner_set`) over a
//! tempdir mini-corpus: what it observes, what it cannot, and that a judged
//! case reaches a real verdict.

mod support;

use std::path::Path;

use reify_spec_conformance::baseline::BaselineFile;
use reify_spec_conformance::layout::{FIXTURES_DIR, Layout, load_corpus};
use reify_spec_conformance::run::{CaseResult, run_case};
use reify_spec_conformance::verdict::{MismatchKind, Verdict};
use support::faithful_runner_set;

const SPEC: &str = "# Spec\n\n<!-- sc-anchor: sc-f3d1cd -->\nComparisons yield Bool.\n";

const HEADER: &str = "//@ anchors: sc-f3d1cd\n//@ tier: fast\n//@ driver: check\n";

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
        ("clean_accept", "//@ mode: accept\n", CLEAN_BODY),
        (
            "header_mismatch",
            "//@ mode: reject\n//@ phase: check\n//@ code: E_MODULE_PATH_MISMATCH\n",
            "module not_this_file\n\nstructure def S {\n    param w : Length = 1mm\n}\n",
        ),
        (
            "silent_accept",
            "//@ mode: reject\n//@ phase: check\n//@ code: E_FALLBACK_TYPE\n",
            CLEAN_BODY,
        ),
        (
            "eval_reject",
            "//@ mode: reject\n//@ phase: eval\n//@ code: E_FALLBACK_TYPE\n",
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
