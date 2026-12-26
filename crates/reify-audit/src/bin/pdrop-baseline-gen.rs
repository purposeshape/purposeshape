//! `pdrop-baseline-gen` — the one regenerator of
//! `crates/reify-audit/pdrop-baseline.txt`, PDROP's coverage ledger: the
//! stdlib `@optimized` targets that carry no C1 `HonoredSetDeclaration` yet.
//!
//! ```text
//! cargo run -p reify-audit --bin pdrop-baseline-gen -- --project-root . --write
//! ```
//!
//! `--write` replaces the ledger in place. Never redirect stdout into the
//! ledger instead: the shell truncates it before the run reads its rows.
//!
//! SHRINK-ONLY by default: it writes `Ledger::kept()`, the committed rows
//! that are still undeclared targets, so a row whose trampoline has landed
//! its declaration, or that no stdlib target carries, drops out and nothing
//! is added. `--admit-new` writes every undeclared target instead; it is the
//! only way the ledger grows, and every row it adds must be justified in
//! review.
//!
//! The rows are `pdrop::baseline_ledger`, the same derivation `pdrop::check`
//! settles; the bytes are `pdrop_baseline::render_baseline`. Argv, the
//! stdout/stderr split and the exit-code contract are the shared
//! `ratchet_ledger::regenerator` driver's. Its refusal (exit `3`, nothing on
//! stdout) here also covers a tree whose PDROP inputs did not read cleanly.
//! The ledger is keyed by trampoline id, which no file move changes, so
//! there is no `--rename`.

use std::process::ExitCode;

use reify_audit::pdrop::baseline_ledger;
use reify_audit::pdrop_baseline::{BASELINE_PATH, render_baseline};
use reify_audit::ratchet_ledger::regenerator::Regenerator;

const USAGE: &str = "\
Usage: pdrop-baseline-gen [--project-root <path>] [--admit-new] [--write]
Emits the PDROP coverage ledger to stdout, or with --write replaces
crates/reify-audit/pdrop-baseline.txt in place. Never redirect stdout
into that file: the shell truncates it before its rows are read.
  default       keep only committed rows that are still undeclared targets
  --admit-new   ledger EVERY undeclared target (justify every added row in review)
  --write       replace the ledger file instead of printing it";

fn main() -> ExitCode {
    Regenerator {
        name: "pdrop-baseline-gen",
        usage: USAGE,
        ledger: BASELINE_PATH,
        derive: baseline_ledger,
        render: render_baseline,
        describe_rows: |rows| format!("{} undeclared trampoline row(s)", rows.len()),
        remedy: "land a C1 HonoredSetDeclaration for the trampoline",
        rename: None,
    }
    .main()
}
