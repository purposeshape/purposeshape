//! Generate or check `crates/reify-spec-conformance/manifest.json`.
//!
//! ```text
//! spec-conformance-manifest-gen [--repo-root <path>] [--check | --write]
//! ```
//!
//! `--check` (the default) never writes: it re-derives the manifest from the
//! fixture corpus and compares it with the committed file. `--write`
//! re-measures every case through the runner and rewrites the file. Both run
//! the one `manifest::derive`.
//!
//! Exit 0 clean, 1 on drift or harness errors (each named on stderr), 2 on a
//! usage error.

use std::path::PathBuf;
use std::process::ExitCode;

use reify_spec_conformance::layout::{Layout, MANIFEST_PATH};
use reify_spec_conformance::manifest::{self, CheckOutcome};
use reify_spec_conformance::observe::DriverSet;

const USAGE: &str = "usage: spec-conformance-manifest-gen [--repo-root <path>] [--check | --write]";

enum Mode {
    Check,
    Write,
}

fn parse_args() -> Result<(PathBuf, Mode), String> {
    let mut root = PathBuf::from(".");
    let mut mode = Mode::Check;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--repo-root" => root = args.next().ok_or("--repo-root needs a path")?.into(),
            "--check" => mode = Mode::Check,
            "--write" => mode = Mode::Write,
            "-h" | "--help" => return Err(String::new()),
            other => return Err(format!("unknown argument `{other}`")),
        }
    }
    Ok((root, mode))
}

fn main() -> ExitCode {
    let (root, mode) = match parse_args() {
        Ok(parsed) => parsed,
        Err(why) => {
            if !why.is_empty() {
                eprintln!("spec-conformance-manifest-gen: {why}");
            }
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    let layout = Layout::for_repo(&root);
    match mode {
        Mode::Write => match manifest::regenerate(&layout, &DriverSet::in_tree()) {
            Ok(m) => {
                eprintln!("wrote {MANIFEST_PATH} ({} case(s))", m.cases.len());
                ExitCode::SUCCESS
            }
            Err(errors) => {
                for e in &errors {
                    eprintln!("error: {e}");
                }
                eprintln!(
                    "{} harness error(s); {MANIFEST_PATH} not written",
                    errors.len()
                );
                ExitCode::from(1)
            }
        },
        Mode::Check => match manifest::check(&layout) {
            CheckOutcome::Ok => {
                eprintln!("{MANIFEST_PATH} matches the fixture corpus");
                ExitCode::SUCCESS
            }
            CheckOutcome::Drift(drift) => {
                for d in &drift {
                    eprintln!("error: {d}");
                }
                eprintln!(
                    "{} drift(s); regenerate with `cargo run -p reify-spec-conformance --bin spec-conformance-manifest-gen -- --write`",
                    drift.len()
                );
                ExitCode::from(1)
            }
            CheckOutcome::HarnessErrors(errors) => {
                for e in &errors {
                    eprintln!("error: {e}");
                }
                eprintln!("{} harness error(s) in the fixture corpus", errors.len());
                ExitCode::from(1)
            }
        },
    }
}
