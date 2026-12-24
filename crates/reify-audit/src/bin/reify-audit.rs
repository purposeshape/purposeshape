//! `reify-audit` CLI binary.
//!
//! Collects argv and hands it, with the process's seams, to
//! [`reify_audit::cli::run`], where the CLI's policy lives: its modes, its
//! output and its exit codes are documented there.

use std::process::ExitCode;

use reify_audit::cli::{
    self,
    seams::{Process, Seams},
};

fn main() -> ExitCode {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    // The process's own stdout/stderr handles (the ones println!/eprintln!
    // use), never an extra BufWriter, so every line keeps its order against
    // the library's own direct stderr writes.
    let mut stdout = std::io::stdout();
    let mut stderr = std::io::stderr();
    let seams = Seams {
        git: &Process,
        jcodemunch: &Process,
        tasks: &Process,
        stdout: &mut stdout,
        stderr: &mut stderr,
    };
    ExitCode::from(cli::run(&argv, seams).code())
}
