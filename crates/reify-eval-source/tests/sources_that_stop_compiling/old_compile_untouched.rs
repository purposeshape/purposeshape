//! Scenario S1 of docs/prds/solve-on-the-core.md section 10: the second
//! output's refusals of `auto(free)` for a value, of
//! `cost_robustness_tradeoff` and of an objective that can choose nothing,
//! and its warning of one that reads an unknown decided below, leave the old
//! compile alone (decision D14). Every tracked `.ri` file of the workspace
//! outside the corpus is compiled as `reify check` compiles it, and none of
//! its diagnostics carries any of these codes. The old compiler cannot construct them today; this is the guard
//! that keeps it so.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use reify_core::DiagnosticCode;
use reify_test_support::examples_corpus::tracked_ri_paths;
use reify_test_support::strict_compile::bootstrap_compile_entry_source;
use reify_test_support::workspace_root::workspace_root;

use crate::compiles::{STACK_BYTES, panic_message};
use crate::tracked::in_corpus;

/// The codes only the second output reports.
const SECOND_OUTPUT_ONLY: [DiagnosticCode; 4] = [
    DiagnosticCode::FreeAutoOnValue,
    DiagnosticCode::CostRobustnessTradeoffNotAccepted,
    DiagnosticCode::ObjectiveCanChooseNothing,
    DiagnosticCode::ObjectiveReadsUnknownDecidedBelow,
];

/// What the old compile made of one file.
enum Outcome {
    /// It compiled; the codes of `SECOND_OUTPUT_ONLY` among its diagnostics.
    Compiled(Vec<DiagnosticCode>),
    /// It does not parse, so it reports only parse errors.
    NotParsed,
    /// The file could not be read, or its compile panicked: why.
    Failed(String),
}

#[test]
fn scenario_s1_refusals_leave_old_compile() {
    let root = workspace_root();
    let paths: Vec<String> = tracked_ri_paths(root)
        .into_iter()
        .filter(|path| !in_corpus(path))
        .collect();
    let mut outcomes = compile_all(root, &paths);
    outcomes.sort_by(|a, b| a.0.cmp(&b.0));

    let mut compiled = 0;
    let mut not_parsed = 0;
    let mut failures = Vec::new();
    for (path, outcome) in &outcomes {
        match outcome {
            Outcome::Compiled(codes) => {
                compiled += 1;
                failures.extend(codes.iter().map(|code| format!("{path}: {code:?}")));
            }
            Outcome::NotParsed => not_parsed += 1,
            Outcome::Failed(why) => failures.push(format!("{path}: {why}")),
        }
    }
    println!(
        "scenario S1: {} tracked files listed outside the corpus, {compiled} compiled, \
         {not_parsed} not parsed",
        paths.len()
    );
    assert!(
        compiled > 0,
        "no tracked file was compiled; {} listed under {}",
        paths.len(),
        root.display()
    );
    assert!(
        failures.is_empty(),
        "the old compile reported a code only the second output may report, or failed:\n{}",
        failures.join("\n")
    );
}

/// The old compile of each of `paths`, under `root`, spread over a bounded
/// pool of large-stack threads, one panic caught per file.
fn compile_all(root: &Path, paths: &[String]) -> Vec<(String, Outcome)> {
    let workers = std::thread::available_parallelism()
        .map_or(1, usize::from)
        .min(8);
    let next = AtomicUsize::new(0);
    let outcomes = Mutex::new(Vec::with_capacity(paths.len()));
    std::thread::scope(|scope| {
        for _ in 0..workers {
            std::thread::Builder::new()
                .stack_size(STACK_BYTES)
                .spawn_scoped(scope, || {
                    loop {
                        let index = next.fetch_add(1, Ordering::Relaxed);
                        let Some(path) = paths.get(index) else {
                            break;
                        };
                        let outcome = compile_one(root, path);
                        outcomes
                            .lock()
                            .unwrap_or_else(|poisoned| poisoned.into_inner())
                            .push((path.clone(), outcome));
                    }
                })
                .unwrap_or_else(|e| panic!("cannot spawn a compile thread: {e}"));
        }
    });
    outcomes
        .into_inner()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The old compile of the tracked file `path`, under `root`.
fn compile_one(root: &Path, path: &str) -> Outcome {
    let file = root.join(path);
    let text = match std::fs::read_to_string(&file) {
        Ok(text) => text,
        Err(e) => return Outcome::Failed(format!("cannot read {}: {e}", file.display())),
    };
    let compiled = catch_unwind(AssertUnwindSafe(|| {
        bootstrap_compile_entry_source(&file, &text).map(|program| {
            program
                .entry()
                .diagnostics
                .iter()
                .filter_map(|diagnostic| diagnostic.code)
                .filter(|code| SECOND_OUTPUT_ONLY.contains(code))
                .collect::<Vec<_>>()
        })
    }));
    match compiled {
        Ok(Ok(codes)) => Outcome::Compiled(codes),
        Ok(Err(_parse_errors)) => Outcome::NotParsed,
        Err(payload) => Outcome::Failed(format!(
            "the compile panicked: {}",
            panic_message(payload.as_ref())
        )),
    }
}
