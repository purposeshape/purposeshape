//! The driver `pdoccover-baseline-gen` and `plinecite-baseline-gen` share. A
//! lane supplies a [`Regenerator`] — its name, usage, ledger derivation,
//! renderer and remedy — and this module owns the rest: the argv grammar, the
//! tree's enumeration, the shrink-only default against `--admit-new`,
//! `--write`, and the exit-code contract. `ptodo-baseline-gen` and
//! `pdiag-baseline-gen` keep their own argv but follow the same exit-code
//! contract, and refuse a tree they cannot enumerate through the same
//! [`enumerate_or_refuse`].
//!
//! Without `--write`, stdout is the ledger and nothing else; diagnostics go
//! to stderr. With `--write`, the ledger replaces the lane's file in place,
//! through a sibling temp file renamed over it. That is the way to regenerate:
//! the committed rows are read from the working tree, so redirecting stdout
//! into the ledger itself hands the run a file the shell has already
//! truncated, and a shrink-only render of it keeps nothing.
//!
//! Argv: `[--project-root <path>] [--admit-new] [--write]`, plus, for a lane
//! whose rows are keyed by a tracked file's path, its [`RenameFlag`]
//! (`--rename <old>=<new>`, repeatable). A rename re-keys the COMMITTED rows
//! before the settlement, so the shrink-only default, `--admit-new` and
//! `--write` then run unchanged over the carried ledger.
//!
//! Exit codes: `0` after rendering a ledger; `2` on `-h`/`--help` or a bad
//! argument — a lane's rename flag with no value, no `=`, an empty side or
//! `<old>` equal to `<new>`, a rename flag the lane does not offer, a
//! rename that re-keys no committed row, or one none of whose carried rows
//! a live cite matches — which render none (under a
//! redirect the shell has already truncated the target, so no such path may
//! report success); `3`, with
//! NOTHING rendered, when `git ls-files` cannot enumerate the tree, when the
//! lane's derivation refuses its tree, when a shrink-only run finds the
//! ledger file zero bytes long — a rendered ledger always carries its header,
//! so zero bytes is a truncation, never debt — or when `--write` cannot
//! replace the file.

use super::Ledger;
use crate::{AuditContext, GitOps, NoopJCodemunchOps, RealGitOps, TrackedFiles};
use std::collections::BTreeSet;
use std::fmt;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

/// A lane whose rows are keyed by a tracked file's path offers
/// `<flag> <old>=<new>`, repeatable, to carry a moved file's committed rows
/// to its new path.
pub struct RenameFlag<R> {
    /// The flag's spelling, e.g. `--rename`.
    pub flag: &'static str,
    /// `rekey(row, old, new)` is `row` re-keyed under `new` when it is keyed
    /// by `old`, else `None`.
    pub rekey: fn(&R, &str, &str) -> Option<R>,
}

/// What one lane's regenerator binary does not share with the others.
pub struct Regenerator<R: Ord + Clone, E: fmt::Display> {
    /// The binary's name; it prefixes every stderr line.
    pub name: &'static str,
    /// Printed on stderr for `--help` and after a refused argument.
    pub usage: &'static str,
    /// The ledger file, relative to the project root: what `--write`
    /// replaces, and what a shrink-only run refuses to find truncated.
    pub ledger: &'static str,
    /// The lane's live and committed debt — the same derivation its `check`
    /// settles, so a regenerated ledger is by construction one the ratchet
    /// accepts. It is handed the tree's one enumeration. An `Err` refuses the
    /// tree, and is reported on stderr.
    pub derive: fn(&AuditContext<'_>, &TrackedFiles) -> Result<Ledger<R>, E>,
    /// The ledger file's bytes for a set of rows.
    pub render: fn(&BTreeSet<R>) -> String,
    /// What the stderr summary says was written, e.g. `3 row(s)`.
    pub describe_rows: fn(&BTreeSet<R>) -> String,
    /// How to clear new debt instead of admitting it.
    pub remedy: &'static str,
    /// The lane's rename flag, or `None` when its rows are not keyed by a
    /// file's path; the flag is then an unknown argument.
    pub rename: Option<RenameFlag<R>>,
}

impl<R: Ord + Clone, E: fmt::Display> Regenerator<R, E> {
    /// The binary's whole `main`, over the process's own argv.
    pub fn main(&self) -> ExitCode {
        let rename_flag = self.rename.as_ref().map(|rename| rename.flag);
        match parse_args(std::env::args().skip(1), rename_flag) {
            Ok(args) => self.regenerate(&args),
            Err(NoRun::Help) => {
                eprintln!("{}", self.usage);
                ExitCode::from(2)
            }
            Err(NoRun::Refused(reason)) => {
                eprintln!("{}: {reason}\n{}", self.name, self.usage);
                ExitCode::from(2)
            }
        }
    }

    fn regenerate(&self, args: &Args) -> ExitCode {
        let ledger_file = args.project_root.join(self.ledger);
        if !args.admit_new && is_truncated(&ledger_file) {
            eprintln!(
                "{}: {} is zero bytes long — truncated, most likely by redirecting this \
                 run's stdout into it — so a shrink-only render would keep no row. \
                 Restore it with `git checkout -- {}` and regenerate with `--write`",
                self.name, self.ledger, self.ledger,
            );
            return ExitCode::from(3);
        }
        let git = RealGitOps::new(args.project_root.clone());
        let tracked = match enumerate_or_refuse(self.name, &git, &args.project_root, self.ledger) {
            Ok(tracked) => tracked,
            Err(refused) => return refused,
        };
        // A ratchet lane is structural: jcodemunch is never read, but
        // `AuditContext` requires the seam.
        let ctx = AuditContext::new(args.project_root.clone(), &git, &NoopJCodemunchOps);

        let mut ledger = match (self.derive)(&ctx, &tracked) {
            Ok(ledger) => ledger,
            Err(refusal) => {
                eprintln!("{}: {refusal}", self.name);
                return ExitCode::from(3);
            }
        };
        let carried = match self.carry(&mut ledger, &args.renames) {
            Ok(carried) => carried,
            Err(refused) => return refused,
        };

        let (rows, not_admitted) = if args.admit_new {
            (ledger.live.clone(), 0)
        } else {
            (ledger.kept(), ledger.new_debt().len())
        };
        let rendered = (self.render)(&rows);
        if args.write {
            if let Err(error) = replace_file(&ledger_file, &rendered) {
                eprintln!("{}: cannot write {}: {error}", self.name, self.ledger);
                return ExitCode::from(3);
            }
        } else {
            print!("{rendered}");
        }
        for line in carried {
            eprintln!("{}: {line}", self.name);
        }
        eprintln!(
            "{}: wrote {}; dropped {} stale row(s); {not_admitted} new-debt row(s) NOT \
             admitted — {}; `--admit-new` ledgers new debt, and every added row must \
             be justified in review",
            self.name,
            (self.describe_rows)(&rows),
            ledger.stale().len(),
            self.remedy,
        );
        ExitCode::SUCCESS
    }

    /// Re-key `ledger`'s committed rows through each `(old, new)` pair in
    /// order, returning one "carried" summary per pair. Each pair is checked
    /// on both sides, and a failing one is refused (exit 2) before anything
    /// is rendered: a pair that re-keys no committed row names a wrong
    /// `<old>` (a typo, or a reversed pair), and a pair none of whose carried
    /// rows a live cite matches names a wrong `<new>` (a typo, or a file that
    /// is untracked or out of scope), whose rows the shrink-only default
    /// would otherwise drop as stale. A pair's rows are followed through the
    /// later pairs, so a chained `a=b`, `b=c` is checked at `c`.
    fn carry(
        &self,
        ledger: &mut Ledger<R>,
        renames: &[(String, String)],
    ) -> Result<Vec<String>, ExitCode> {
        let Some(rename) = &self.rename else {
            return Ok(Vec::new());
        };
        // Each committed row, with the indices of the pairs that carried it.
        let mut rows: Vec<(R, Vec<usize>)> = ledger
            .committed
            .iter()
            .map(|row| (row.clone(), Vec::new()))
            .collect();
        let mut counts = Vec::with_capacity(renames.len());
        for (pair, (old, new)) in renames.iter().enumerate() {
            let mut count = 0;
            for (row, carriers) in &mut rows {
                if let Some(moved) = (rename.rekey)(row, old, new) {
                    *row = moved;
                    carriers.push(pair);
                    count += 1;
                }
            }
            if count == 0 {
                eprintln!(
                    "{}: {} {old}={new} re-keys no row of {} — check the old path \
                     and the order (<old>=<new>); nothing rendered",
                    self.name, rename.flag, self.ledger,
                );
                return Err(ExitCode::from(2));
            }
            counts.push(count);
        }
        for (pair, ((old, new), count)) in renames.iter().zip(&counts).enumerate() {
            let lands = rows
                .iter()
                .any(|(row, carriers)| carriers.contains(&pair) && ledger.live.contains(row));
            if !lands {
                eprintln!(
                    "{}: {} {old}={new} carried {count} row(s) of {}, but no live cite \
                     matches any of them — check the new path (a typo, or a file that \
                     is untracked or out of scope); nothing rendered",
                    self.name, rename.flag, self.ledger,
                );
                return Err(ExitCode::from(2));
            }
        }
        ledger.committed = rows.into_iter().map(|(row, _)| row).collect();
        Ok(renames
            .iter()
            .zip(counts)
            .map(|((old, new), count)| format!("carried {count} row(s) from {old} to {new}"))
            .collect())
    }
}

/// The tree's one enumeration, or every baseline generator's refusal of a tree
/// `git ls-files` cannot list: exit 3, after `name` tells stderr that nothing
/// was rendered over `target`. Call it before anything reaches stdout, since
/// the documented redirect has already truncated `target`.
pub fn enumerate_or_refuse(
    name: &str,
    git: &impl GitOps,
    project_root: &Path,
    target: &str,
) -> Result<TrackedFiles, ExitCode> {
    git.ls_files().map_err(|e| {
        eprintln!(
            "{name}: cannot enumerate the tree at {}: {e} — nothing rendered over {target}; \
             run inside a git work-tree whose `git ls-files` lists the tree",
            project_root.display()
        );
        ExitCode::from(3)
    })
}

/// A ledger that exists but holds no byte, not even its header.
fn is_truncated(ledger_file: &Path) -> bool {
    std::fs::metadata(ledger_file).is_ok_and(|meta| meta.is_file() && meta.len() == 0)
}

/// Replaces `path` with `content` so that no reader, and no failure, ever
/// sees a partial ledger.
fn replace_file(path: &Path, content: &str) -> std::io::Result<()> {
    let mut temp = path.as_os_str().to_owned();
    temp.push(".tmp");
    let temp = PathBuf::from(temp);
    std::fs::write(&temp, content)
        .and_then(|()| std::fs::rename(&temp, path))
        .inspect_err(|_| {
            let _ = std::fs::remove_file(&temp);
        })
}

struct Args {
    project_root: PathBuf,
    admit_new: bool,
    write: bool,
    /// `(old, new)` pairs of the lane's rename flag, in argv order.
    renames: Vec<(String, String)>,
}

/// Why argv names no regeneration.
enum NoRun {
    Help,
    Refused(String),
}

/// Only `--project-root <path>` names the root: a stray positional is refused
/// like an unknown flag, never silently taken as a different tree. The lane's
/// `rename_flag`, when it offers one, takes an `<old>=<new>` value; without
/// one, that spelling is an unknown argument.
fn parse_args(
    mut argv: impl Iterator<Item = String>,
    rename_flag: Option<&str>,
) -> Result<Args, NoRun> {
    let mut args = Args {
        project_root: PathBuf::from("."),
        admit_new: false,
        write: false,
        renames: Vec::new(),
    };
    while let Some(arg) = argv.next() {
        if rename_flag == Some(arg.as_str()) {
            args.renames.push(rename_pair(&arg, argv.next())?);
            continue;
        }
        match arg.as_str() {
            "--project-root" => match argv.next() {
                Some(root) => args.project_root = PathBuf::from(root),
                None => return Err(NoRun::Refused("--project-root requires a value".into())),
            },
            "--admit-new" => args.admit_new = true,
            "--write" => args.write = true,
            "-h" | "--help" => return Err(NoRun::Help),
            other => return Err(NoRun::Refused(format!("unknown argument {other:?}"))),
        }
    }
    Ok(args)
}

/// The `(old, new)` pair `flag`'s `value` names: split at the first `=`, both
/// sides non-empty and different.
fn rename_pair(flag: &str, value: Option<String>) -> Result<(String, String), NoRun> {
    let refuse = |why: &str| Err(NoRun::Refused(format!("{flag} {why}")));
    let Some(value) = value else {
        return refuse("requires a value <old>=<new>");
    };
    let Some((old, new)) = value.split_once('=') else {
        return refuse(&format!("{value:?} is not <old>=<new>"));
    };
    if old.is_empty() || new.is_empty() {
        return refuse(&format!("{value:?} names an empty path"));
    }
    if old == new {
        return refuse(&format!("{value:?} names the same path twice"));
    }
    Ok((old.to_string(), new.to_string()))
}
