//! Check or shrink `crates/reify-spec-conformance/divergence-baseline.txt`.
//!
//! ```text
//! divergence-baseline-gen [--repo-root <path>] [--check | --write] [--results <dir>]
//! ```
//!
//! This is the operator's tool. The gate itself is
//! `crates/reify-spec-conformance/tests/real_corpus.rs`, which runs the same
//! [`gate::check`] under `cargo test -p reify-spec-conformance`.
//!
//! `--check` (the default) runs the corpus once and evaluates lanes (a), (b),
//! (d) and the structural row rules, printing every lane's status. `--write`
//! first sorts the rows into canonical order (a row added by hand in the wrong
//! place is the one malformation it repairs), then rewrites the baseline
//! SHRINK-ONLY (stale rows dropped, header and marker kept) and prints a row
//! template for each unbaselined divergence: it never adds a row, because a
//! row needs an owner task filed first. `--results <dir>` also writes
//! `<dir>/spec-conformance/results.json`. Lane (c) (terminal owner) is
//! `reify-audit --pattern PTODO`'s.
//!
//! Exit 0 clean, 1 on any violation or harness error, 2 on a usage error.

use std::path::PathBuf;
use std::process::ExitCode;

use reify_spec_conformance::gate::{self, Lane};
use reify_spec_conformance::layout::{BASELINE_PATH, Layout};
use reify_spec_conformance::observe::RunnerSet;
use reify_spec_conformance::results;

const USAGE: &str =
    "usage: divergence-baseline-gen [--repo-root <path>] [--check | --write] [--results <dir>]";

struct Args {
    root: PathBuf,
    write: bool,
    results: Option<PathBuf>,
}

fn parse_args() -> Result<Args, String> {
    let mut args = Args {
        root: PathBuf::from("."),
        write: false,
        results: None,
    };
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--repo-root" => args.root = it.next().ok_or("--repo-root needs a path")?.into(),
            "--results" => {
                args.results = Some(it.next().ok_or("--results needs a directory")?.into())
            }
            "--check" => args.write = false,
            "--write" => args.write = true,
            "-h" | "--help" => return Err(String::new()),
            other => return Err(format!("unknown argument `{other}`")),
        }
    }
    Ok(args)
}

fn main() -> ExitCode {
    let args = match parse_args() {
        Ok(args) => args,
        Err(why) => {
            if !why.is_empty() {
                eprintln!("divergence-baseline-gen: {why}");
            }
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    let layout = Layout::for_repo(&args.root);
    let harness_errors = |errors: Vec<_>| {
        for e in &errors {
            eprintln!("error: {e}");
        }
        eprintln!("{} harness error(s)", errors.len());
        ExitCode::from(1)
    };
    if args.write {
        match gate::sort_baseline(&layout) {
            Ok(true) => eprintln!("sorted {BASELINE_PATH} into canonical row order"),
            Ok(false) => {}
            Err(errors) => return harness_errors(errors),
        }
    }
    let report = match gate::check(&layout, &RunnerSet::in_tree()) {
        Ok(report) => report,
        Err(errors) => return harness_errors(errors),
    };
    if let Some(dir) = &args.results {
        match results::write_results(dir, &results::results_doc(&report.cases)) {
            Ok(path) => eprintln!("wrote {}", path.display()),
            Err(e) => {
                eprintln!("error: {e}");
                return ExitCode::from(1);
            }
        }
    }
    eprint!("{}", report.render());
    if !args.write {
        return if report.is_clean() {
            ExitCode::SUCCESS
        } else {
            ExitCode::from(1)
        };
    }

    let shrunk = report.shrunk_baseline();
    if shrunk != report.baseline {
        if let Err(e) = std::fs::write(layout.baseline_path(), shrunk.render()) {
            eprintln!("error: cannot write {BASELINE_PATH}: {e}");
            return ExitCode::from(1);
        }
        eprintln!(
            "rewrote {BASELINE_PATH}: {} row(s) -> {} row(s)",
            report.baseline.rows.len(),
            shrunk.rows.len()
        );
    }
    let templates = report.row_templates();
    for t in &templates {
        eprintln!("unbaselined divergence; file an owner task, then add: {t}");
    }
    let remaining = report.violations.iter().any(|v| v.lane != Lane::B);
    if remaining {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}
