//! `rung-ratchet-baseline-gen` — the one checker and regenerator of
//! `crates/reify-test-support/rung-ratchet-baseline.txt`, the migration ledger
//! of reify-test-support's unfaithful (`bootstrap_*`) rungs.
//!
//! ```text
//! cargo run -p reify-test-support --bin rung-ratchet-baseline-gen -- --repo-root . --check
//! ```
//!
//! Thin over `reify_test_support::rung_ratchet`, so checking and generating are
//! one derivation. Modes (one at most; `--check` is the default):
//!
//! - `--check`: exit 0 clean, 1 on any violation (the report goes to stderr).
//! - `--write`: SHRINK-ONLY. Drops stale rows and stale `legacy-names`
//!   markers; never adds a row or a marker.
//! - `--seed`: the one-shot full census. Refused (exit 1, file untouched) once
//!   git tracks a baseline.
//! - `--admit-new`: adds today's unbaselined files, never a `legacy-names`
//!   marker. ONLY for debt that arrived from main during a rebase (a file
//!   another branch landed while this one was in flight); never for a file
//!   this branch adds. Justify every added row in review.
//!
//! Exit 2 is a usage error. Regenerating is never the remedy for a new file:
//! migrate it to `check_faithful`, or mark a test of the bootstrap rung itself
//! `// bootstrap-rung:allow — <reason>`.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use reify_test_support::rung_ratchet::{
    BASELINE_PATH, Baseline, Census, admitted_new, baseline_is_tracked, check, seeded, shrunk,
    tree_census,
};

const NAME: &str = "rung-ratchet-baseline-gen";

const USAGE: &str = "\
Usage: rung-ratchet-baseline-gen [--repo-root <path>] [--check | --write | --seed | --admit-new]
Checks or regenerates crates/reify-test-support/rung-ratchet-baseline.txt.
  --check       (default) exit 0 clean, 1 on any violation
  --write       shrink-only: drop stale rows and legacy-names markers, never add
  --seed        one-shot full census; refused once git tracks a baseline
  --admit-new   add today's unbaselined files: ONLY for debt that arrived from
                main during a rebase; justify every added row in review";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Check,
    Write,
    Seed,
    AdmitNew,
}

fn usage_error(why: &str) -> ExitCode {
    eprintln!("{NAME}: {why}\n{USAGE}");
    ExitCode::from(2)
}

fn main() -> ExitCode {
    let mut root = PathBuf::from(".");
    let mut mode: Option<Mode> = None;
    let mut args = std::env::args_os().skip(1);
    while let Some(arg) = args.next() {
        let chosen = match arg.to_str() {
            Some("--repo-root") => {
                let Some(value) = args.next() else {
                    return usage_error("--repo-root needs a path");
                };
                root = PathBuf::from(value);
                continue;
            }
            Some("-h" | "--help") => {
                println!("{USAGE}");
                return ExitCode::SUCCESS;
            }
            Some("--check") => Mode::Check,
            Some("--write") => Mode::Write,
            Some("--seed") => Mode::Seed,
            Some("--admit-new") => Mode::AdmitNew,
            _ => return usage_error(&format!("unknown argument {arg:?}")),
        };
        if mode.is_some_and(|m| m != chosen) {
            return usage_error("choose one of --check, --write, --seed, --admit-new");
        }
        mode = Some(chosen);
    }
    match run(&root, mode.unwrap_or(Mode::Check)) {
        Ok(code) => code,
        Err(why) => {
            eprintln!("{NAME}: {why}");
            ExitCode::FAILURE
        }
    }
}

fn run(root: &Path, mode: Mode) -> Result<ExitCode, String> {
    let census = tree_census(root)?;
    let path = root.join(BASELINE_PATH);
    match mode {
        Mode::Check => {
            let Some(baseline) = load(&path)? else {
                return Err(format!(
                    "no baseline at {BASELINE_PATH}; seed one with --seed"
                ));
            };
            let report = check(&census, &baseline);
            eprint!("{}", report.render());
            Ok(if report.is_clean() {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            })
        }
        Mode::Write => {
            let before = load(&path)?.unwrap_or_default();
            write(&path, &census, &before, &shrunk(&census, &before))
        }
        Mode::AdmitNew => {
            let before = load(&path)?.unwrap_or_default();
            write(&path, &census, &before, &admitted_new(&census, &before))
        }
        Mode::Seed => {
            if baseline_is_tracked(root)? {
                return Err(format!(
                    "refusing to --seed: git already tracks {BASELINE_PATH}; use --write \
                     (shrink-only), or --admit-new for debt that arrived from main"
                ));
            }
            write(&path, &census, &Baseline::default(), &seeded(&census))
        }
    }
}

/// The ledger at `path`, `None` when there is none.
fn load(path: &Path) -> Result<Option<Baseline>, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => Baseline::parse(&text).map(Some),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("cannot read {}: {e}", path.display())),
    }
}

fn write(
    path: &Path,
    census: &Census,
    before: &Baseline,
    after: &Baseline,
) -> Result<ExitCode, String> {
    std::fs::write(path, after.render())
        .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    eprintln!(
        "{NAME}: wrote {BASELINE_PATH}: {} row(s) (was {})",
        after.rows.len(),
        before.rows.len()
    );
    eprint!("{}", check(census, after).render());
    Ok(ExitCode::SUCCESS)
}
