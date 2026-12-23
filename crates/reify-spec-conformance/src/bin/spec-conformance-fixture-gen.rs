//! Generate or check the generated §9.2 fixtures, `fixtures/9.2/gen_*.ri`.
//!
//! ```text
//! spec-conformance-fixture-gen [--repo-root <path>] [--check | --write]
//! ```
//!
//! `--check` (the default) never writes: it compares every committed `gen_`
//! file with the generator's output and names each missing, differing and
//! stale one. `--write` rewrites every case's file and removes stale ones.
//! Both run the one `generated::cases` derivation.
//!
//! Exit 0 clean, 1 on drift or a write error (each named on stderr), 2 on a
//! usage error.

use std::path::PathBuf;
use std::process::ExitCode;

use reify_spec_conformance::generated::{self, REGENERATE};
use reify_spec_conformance::layout::Layout;

const USAGE: &str = "usage: spec-conformance-fixture-gen [--repo-root <path>] [--check | --write]";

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
                eprintln!("spec-conformance-fixture-gen: {why}");
            }
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    let layout = Layout::for_repo(&root);
    match mode {
        Mode::Write => match generated::write(&layout) {
            Ok(n) => {
                eprintln!("wrote {n} generated fixture(s)");
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("error: writing the generated fixtures: {e}");
                ExitCode::from(1)
            }
        },
        Mode::Check => {
            let drift = generated::check(&layout);
            if drift.is_empty() {
                eprintln!("the generated fixtures match the generator");
                return ExitCode::SUCCESS;
            }
            for d in &drift {
                eprintln!("error: {d}");
            }
            eprintln!("{} drift(s); regenerate with `{REGENERATE}`", drift.len());
            ExitCode::from(1)
        }
    }
}
