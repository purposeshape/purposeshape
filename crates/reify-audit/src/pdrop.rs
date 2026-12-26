//! PDROP — the INV-PD-1 declared-param-reaches-kernel gate, and its
//! canonical definition (`docs/prds/v0_6/trampoline-param-drop-closure.md`
//! §3 Layer 3, contract C4, boundary rows B5/B6/B7, ruling D6).
//!
//! INV-PD-1: every param a compute trampoline is handed reaches its kernel,
//! or its C1 `HonoredSetDeclaration` says why not: `ignored`, owned by a
//! live task that will honor it, or `not_applicable`, with a reason.
//!
//! # Inputs and scopes
//!
//! - **The stdlib census**: every tracked `.ri` file under
//!   `crates/reify-compiler/stdlib/`, read through the parser for each
//!   structure's own top-level params and each `@optimized("<id>")` target
//!   (`stdlib`). A structure name defined twice keeps its first definition.
//! - **The declarations**: every `HonoredSetDeclaration` const/static literal
//!   in a tracked `crates/<crate>/src/**/*.rs` file outside this crate and
//!   outside the test paths `source_shape::is_test_path` names, and outside
//!   `#[cfg(test)]` items, read by the delimiter-based literal reader
//!   (`declaration`, PRD §12.1/§12.2). One trampoline may carry one
//!   declaration per structure it consumes (C1); each is checked on its own.
//! - **The coverage ledger** [`BASELINE_PATH`], read only when tracked.
//! - **Task facts**, for the owner lane only: statuses from the run's one
//!   status source, and `do_not_complete` from the task corpus.
//!
//! # Kinds, by contract-C4 mode
//!
//! Every kind is High except the Low `allowlist-entry`.
//!
//! - (a) `param-in-no-set`: a structure param no set names; at the
//!   declaration's header line, citing the structure def as evidence (B5).
//! - (b) `param-not-on-structure`: a listed param the structure lacks; at
//!   the entry's line (B7).
//! - (c) `owner-terminal` / `owner-parked` / `owner-absent`: an `ignored`
//!   entry whose owner is done or cancelled (B6), is non-terminal but
//!   `do_not_complete`, or is not in the census; at the entry's line. A live
//!   owner makes the entry an `allowlist-entry`: these Lows ARE the param
//!   allowlist (PRD §12.3), and there is no second param ledger.
//! - (d) `sets-overlap`: a param listed more than once across honored,
//!   ignored and not_applicable; at the header line.
//! - `structure-not-in-stdlib` / `trampoline-not-in-stdlib`: a declaration
//!   naming a structure, or a trampoline, the stdlib does not have.
//! - `declaration-unreadable`: a literal outside the reader's grammar.
//! - `declaration-duplicated`: a second readable declaration of one
//!   (trampoline, structure) pair, which C1 allows once; at its header line,
//!   citing the first. Both copies are still checked on their own.
//! - `trampoline-undeclared` / `stale-baseline-entry`: the coverage ledger,
//!   below.
//! - `input-unreadable`: a stdlib or declaration-scope file that cannot be
//!   read or parsed, an `@optimized` annotation the stdlib reader cannot take
//!   a target from (its line in the detail), or a malformed ledger row.
//!   `census-empty`: no stdlib
//!   target, or no declaration, was found, so the run checked nothing and is
//!   never a clean result.
//!
//! # Coverage: Shape 2 and the ledger
//!
//! Every stdlib `@optimized` target either carries a readable declaration or
//! is a row of [`BASELINE_PATH`], one trampoline id per line. A target the
//! ledger lacks is `trampoline-undeclared` at its first annotation line; a
//! row whose target is now declared, or that no stdlib target carries, is
//! `stale-baseline-entry`, High because a row left behind would let that
//! declaration be deleted silently. An untracked ledger is inert. The ledger
//! may only shrink: `pdrop-baseline-gen` regenerates it from
//! [`baseline_ledger`], the same derivation `check` settles, and refuses
//! while any input reads unclean.
//!
//! # The owner predicate
//!
//! An `ignored` entry's owner is live only when it is present in the
//! census, non-terminal, and not `do_not_complete`: the four-condition
//! predicate `task_rows::task_liveness`, which PTODO's cite lane also uses,
//! where a terminal status outranks the parked flag. Do NOT restore the PRD
//! C1-inv-2 status-only predicate: D6 consequence 2 rules a parked owner
//! dead. An unrecognised owner status reads as non-terminal, so an unparked
//! owner in one is a Low `allowlist-entry` quoting the raw text, and the
//! run's unknown-status line reports that status once. The lane reads the
//! run's one status source and never opens its own; with no census it emits
//! nothing and reports [`DbUse::NotRead`], so the dispatcher prints its
//! degradation breadcrumb and the structural and coverage lanes still run
//! (`--require-tasks-db` makes that a refusal).
//!
//! # Opt-in
//!
//! PDROP is never in the default sweep: it is a merge gate over a tree
//! whose exit code is the High count, run by
//! `tests/infra/test_reify_audit_pdrop.sh` and on demand by
//! `--pattern PDROP`.
//!
//! # Known limits
//!
//! - A declaration has no overload or path axis: its sets hold for the
//!   trampoline as a whole (PRD §12.2).
//! - A declared trampoline is not checked for declaring every structure it
//!   consumes; that needs signature analysis, so coverage is per trampoline.
//! - An unconsumed load type is out of reach by construction: it is not a
//!   param (PRD D6 note).
//! - A test-only file reached through a parent's `#[cfg(test)] mod x;` is
//!   masked only when its path is a test path (`tests.rs`, `*_tests.rs`, a
//!   `tests/` directory, `*_test.rs`): one named otherwise, say
//!   `fixtures.rs`, is read as production.
//! - Params a structure inherits from a trait, or declares inside a guarded
//!   or match-arm group, are not read; a declaration naming one reads as
//!   `param-not-on-structure`.

mod declaration;
mod stdlib;

use crate::kind::{Kind, PdropKind};
use crate::pdrop_baseline::{
    ADMIT_COMMAND, BASELINE_PATH, MalformedRow, REGENERATE_COMMAND, baseline_rows, parse_baseline,
};
use crate::ratchet_ledger::{Ledger, committed_rows};
use crate::task_rows::{DbUse, TaskLiveness, task_liveness};
use crate::{AuditContext, EvidenceRef, Finding, Severity, TrackedFiles};
use declaration::{Declaration, Unreadable};
use std::collections::BTreeSet;
use std::fmt;
use stdlib::{OptimizedTarget, StdlibFile, StdlibStructure};

/// The directory whose tracked `.ri` files are the stdlib census.
const STDLIB_PREFIX: &str = "crates/reify-compiler/stdlib/";

/// This crate's own sources, which the declaration scope excludes: the
/// detector's fixtures are not declarations.
const SELF_CRATE: &str = "reify-audit";

/// PDROP over the tracked tree: its findings, and whether the owner-liveness
/// lane read the run's task statuses.
pub fn check(ctx: &AuditContext<'_>, tracked: &TrackedFiles) -> (Vec<Finding>, DbUse) {
    let Audit {
        unread,
        census,
        declarations,
        ledger,
        ledger_unread,
    } = audit(ctx, tracked);
    let mut findings = unread;
    findings.extend(ledger_unread);
    for (path, declaration) in &declarations {
        if let Ok(declaration) = declaration {
            check_structure(&census, path, declaration, &mut findings);
        }
    }
    findings.extend(duplicate_findings(&declarations));
    settle_ledger(&census, &ledger, &mut findings);
    let db_use = owner_lane(ctx, &declarations, &mut findings);
    (findings, db_use)
}

/// The live coverage debt (every stdlib target no readable declaration
/// names) and the committed ledger, for `pdrop-baseline-gen`: the SAME
/// derivation [`check`] settles, so a regenerated ledger is by construction
/// one the gate accepts. Refuses when any input did not read cleanly, since
/// a target PDROP could not see would drop its row and a declaration it
/// could not read would ledger its trampoline as undeclared.
pub fn baseline_ledger(
    ctx: &AuditContext<'_>,
    tracked: &TrackedFiles,
) -> Result<Ledger<String>, InputsUnread> {
    let audit = audit(ctx, tracked);
    if audit.unread.is_empty() {
        Ok(audit.ledger)
    } else {
        Err(InputsUnread(audit.unread.iter().map(problem).collect()))
    }
}

/// PDROP's inputs did not read cleanly: [`check`] reports each problem as a
/// finding, and [`baseline_ledger`] refuses to settle the ledger over them.
/// Holds each problem's one-line summary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InputsUnread(Vec<String>);

impl fmt::Display for InputsUnread {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "PDROP's inputs did not read cleanly, so {BASELINE_PATH} cannot be settled — a \
             target it could not see would lose its row, and a declaration it could not read \
             would ledger its trampoline as undeclared: {}. Fix these first; `reify-audit \
             --pattern PDROP` lists them.",
            self.0.join("; ")
        )
    }
}

/// One read-phase finding as a refusal names it: its subject, line, kind
/// and detail.
fn problem(finding: &Finding) -> String {
    let at = match finding.line() {
        Some(line) => format!("{}:{line}", finding.subject_key()),
        None => finding.subject_key().to_string(),
    };
    format!("{at}: {}: {}", finding.kind().token(), finding.detail())
}

/// Everything PDROP reads, the one computation behind [`check`] and
/// [`baseline_ledger`].
struct Audit {
    /// The read-phase findings that make a ledger derivation untrustworthy:
    /// an unreadable input, an empty census, an unreadable declaration.
    unread: Vec<Finding>,
    census: Census,
    declarations: Vec<(String, Result<Declaration, Unreadable>)>,
    ledger: Ledger<String>,
    /// The ledger file's own unreadable lines, which a regeneration repairs.
    ledger_unread: Vec<Finding>,
}

fn audit(ctx: &AuditContext<'_>, tracked: &TrackedFiles) -> Audit {
    let mut unread = Vec::new();
    let census = read_stdlib(ctx, tracked, &mut unread);
    if census.targets.is_empty() {
        unread.push(Finding::at_path(
            Kind::PDrop(PdropKind::CensusEmpty),
            Severity::High,
            BASELINE_PATH,
            format!(
                "no tracked stdlib file under {STDLIB_PREFIX} carries an @optimized target, \
                 so no trampoline's declaration can be checked; check that --project-root is \
                 the reify worktree"
            ),
        ));
    }
    let declarations = read_declarations(ctx, tracked, &mut unread);
    if declarations.is_empty() {
        unread.push(Finding::at_path(
            Kind::PDrop(PdropKind::CensusEmpty),
            Severity::High,
            BASELINE_PATH,
            "no tracked production file under crates/<crate>/src/ holds a HonoredSetDeclaration \
             const, so no declared param can be checked; check that --project-root is the reify \
             worktree",
        ));
    }
    for (path, declaration) in &declarations {
        if let Err(unreadable) = declaration {
            unread.push(Finding::at_line(
                Kind::PDrop(PdropKind::DeclarationUnreadable),
                Severity::High,
                path.as_str(),
                unreadable.line,
                None,
                format!(
                    "a HonoredSetDeclaration PDROP cannot read: {}; write it as the plain \
                     struct literal C1 rules for, so its sets can be checked",
                    unreadable.reason
                ),
            ));
        }
    }

    let declared: BTreeSet<&str> = declarations
        .iter()
        .filter_map(|(_, read)| read.as_ref().ok())
        .map(|declaration| declaration.trampoline.as_str())
        .collect();
    let live = census
        .targets
        .iter()
        .map(|(_, t)| t.target.as_str())
        .filter(|target| !declared.contains(target))
        .map(str::to_string)
        .collect();
    let ledger = Ledger {
        live,
        committed: committed_rows(ctx, tracked, BASELINE_PATH, baseline_rows),
    };
    let ledger_unread = read_ledger_problems(ctx, tracked);
    Audit {
        unread,
        census,
        declarations,
        ledger,
        ledger_unread,
    }
}

/// The committed ledger's unreadable lines, each an `input-unreadable`
/// finding about the ledger; a tracked ledger that cannot be read at all is
/// one. An untracked ledger is inert, so it has none.
fn read_ledger_problems(ctx: &AuditContext<'_>, tracked: &TrackedFiles) -> Vec<Finding> {
    if !tracked.contains(BASELINE_PATH) {
        return Vec::new();
    }
    let unreadable = |detail: String| {
        Finding::at_path(
            Kind::PDrop(PdropKind::InputUnreadable),
            Severity::High,
            BASELINE_PATH,
            detail,
        )
    };
    let Some(content) = ctx.read_relative(BASELINE_PATH) else {
        return vec![unreadable(format!(
            "{BASELINE_PATH} is tracked but cannot be read as UTF-8, so every undeclared \
             target reads as new debt; restore it with `git checkout -- {BASELINE_PATH}`"
        ))];
    };
    parse_baseline(&content)
        .malformed
        .into_iter()
        .map(|MalformedRow { line, reason }| {
            unreadable(format!(
                "line {line}: {reason}; each row is one trampoline id, once — rewrite the \
                 file with `{REGENERATE_COMMAND}`"
            ))
        })
        .collect()
}

/// The coverage ledger settled against the live debt: each undeclared
/// target the ledger lacks is `trampoline-undeclared` at its first
/// `@optimized` line, and each row no undeclared target matches is
/// `stale-baseline-entry`.
fn settle_ledger(census: &Census, ledger: &Ledger<String>, findings: &mut Vec<Finding>) {
    for target in ledger.new_debt() {
        let Some((path, at)) = census.targets.iter().find(|(_, t)| t.target == target) else {
            continue;
        };
        findings.push(Finding::at_line(
            Kind::PDrop(PdropKind::TrampolineUndeclared),
            Severity::High,
            path.as_str(),
            at.line,
            Some(target.clone()),
            format!(
                "`{target}` is an @optimized target with no C1 HonoredSetDeclaration, and \
                 {BASELINE_PATH} does not list it; land a declaration per structure it \
                 consumes beside the trampoline's extraction code, or, only with review \
                 justification, ledger it with `{ADMIT_COMMAND}`"
            ),
        ));
    }
    for row in ledger.stale() {
        let why = if census.targets.iter().any(|(_, t)| t.target == row) {
            "is now declared by a C1 HonoredSetDeclaration; left behind, the row would let \
             that declaration be deleted silently"
        } else {
            "has no stdlib target carrying it: no tracked stdlib fn annotates it @optimized"
        };
        findings.push(Finding::at_path(
            Kind::PDrop(PdropKind::StaleBaselineEntry),
            Severity::High,
            BASELINE_PATH,
            format!(
                "the coverage ledger lists `{row}`, which {why}; delete the row, or rerun \
                 `{REGENERATE_COMMAND}`"
            ),
        ));
    }
}

/// Whether `path` is in the declaration scope: a tracked production Rust
/// file under a crate's `src/`, outside [`SELF_CRATE`]. The production/test
/// line is the crate's one test-path rule, `source_shape::is_test_path`, so
/// a god-file test eviction (`foo/tests.rs`, whose `#[cfg(test)]` sits on the
/// parent's `mod` line) is not read as production.
fn in_declaration_scope(path: &str) -> bool {
    let mut parts = path.split('/');
    let (Some("crates"), Some(krate), Some("src")) = (parts.next(), parts.next(), parts.next())
    else {
        return false;
    };
    krate != SELF_CRATE
        && parts.next().is_some()
        && path.ends_with(".rs")
        && !crate::source_shape::is_test_path(path)
}

/// Every declaration in the declaration scope, readable or not, with its
/// path. A scoped file that cannot be read is an `input-unreadable` finding,
/// since it may hide a declaration.
fn read_declarations(
    ctx: &AuditContext<'_>,
    tracked: &TrackedFiles,
    findings: &mut Vec<Finding>,
) -> Vec<(String, Result<Declaration, declaration::Unreadable>)> {
    let mut declarations = Vec::new();
    for path in tracked
        .paths()
        .iter()
        .filter(|path| in_declaration_scope(path))
    {
        let Some(content) = ctx.read_relative(path) else {
            findings.push(Finding::at_path(
                Kind::PDrop(PdropKind::InputUnreadable),
                Severity::High,
                path.as_str(),
                format!(
                    "{path} is tracked but cannot be read as UTF-8, so a HonoredSetDeclaration \
                     in it would go unchecked"
                ),
            ));
            continue;
        };
        declarations.extend(
            declaration::declarations_in(&content)
                .into_iter()
                .map(|read| (path.clone(), read)),
        );
    }
    declarations
}

/// The structural lane over one readable declaration at `path`: its
/// trampoline and structure exist in the stdlib, and its three sets partition
/// the structure's params.
fn check_structure(
    census: &Census,
    path: &str,
    declaration: &Declaration,
    findings: &mut Vec<Finding>,
) {
    let Declaration {
        trampoline,
        structure,
        ..
    } = declaration;
    if !census.targets.iter().any(|(_, t)| &t.target == trampoline) {
        findings.push(at_header(
            path,
            declaration,
            PdropKind::TrampolineNotInStdlib,
            trampoline.clone(),
            format!(
                "the {structure} declaration names trampoline `{trampoline}`, which no tracked \
                 stdlib fn annotates @optimized; repoint it to the target the stdlib names, or \
                 delete it with its trampoline"
            ),
        ));
    }
    let Some((stdlib_path, stdlib_structure)) = census.structure(structure) else {
        findings.push(at_header(
            path,
            declaration,
            PdropKind::StructureNotInStdlib,
            structure.clone(),
            format!(
                "the `{trampoline}` declaration is for structure `{structure}`, which no tracked \
                 stdlib file defines; name the structure the trampoline consumes"
            ),
        ));
        return;
    };
    let partition = Partition {
        path,
        declaration,
        stdlib_path,
        stdlib_structure,
        listed: listed_params(declaration),
    };
    findings.extend(partition.overlap_findings());
    findings.extend(partition.unlisted_param_findings());
    findings.extend(partition.unknown_param_findings());
}

/// C1 allows one declaration per structure a trampoline consumes: each
/// readable declaration of a (trampoline, structure) pair an earlier one in
/// tracked order already declares is a `declaration-duplicated` at its own
/// header line, citing the first. Each copy is still checked on its own; the
/// High is what stops two copies that each read clean from disagreeing over
/// which set a param is in, or over an `ignored` entry's owner.
fn duplicate_findings(declarations: &[(String, Result<Declaration, Unreadable>)]) -> Vec<Finding> {
    let mut first: Vec<(&str, &Declaration)> = Vec::new();
    let mut findings = Vec::new();
    for (path, read) in declarations {
        let Ok(declaration) = read else {
            continue;
        };
        let Declaration {
            trampoline,
            structure,
            ..
        } = declaration;
        let earlier = first
            .iter()
            .find(|(_, d)| &d.trampoline == trampoline && &d.structure == structure);
        let Some(&(first_path, first_declaration)) = earlier else {
            first.push((path.as_str(), declaration));
            continue;
        };
        findings.push(
            at_header(
                path,
                declaration,
                PdropKind::DeclarationDuplicated,
                structure.clone(),
                format!(
                    "a second declaration of `{trampoline}` for structure `{structure}`; the \
                     first is at {first_path} line {}. C1 allows one declaration per structure \
                     a trampoline consumes, and two copies can disagree on which set a param is \
                     in while each reads clean; merge this one into the first and delete it",
                    first_declaration.line
                ),
            )
            .with_evidence(EvidenceRef::FileLine {
                path: first_path.to_string(),
                line: first_declaration.line,
                symbol: Some(structure.clone()),
            }),
        );
    }
    findings
}

/// A High finding of `kind` at `declaration`'s header line in `path`, its
/// evidence naming `symbol`.
fn at_header(
    path: &str,
    declaration: &Declaration,
    kind: PdropKind,
    symbol: String,
    detail: String,
) -> Finding {
    Finding::at_line(
        Kind::PDrop(kind),
        Severity::High,
        path,
        declaration.line,
        Some(symbol),
        detail,
    )
}

/// One readable declaration at `path` beside the stdlib structure it names:
/// what contract C4 (a), (b) and (d) check, that its three sets partition
/// the structure's params. This is C1 invariant 1's rule, which reify-ir's
/// `HonoredSetDeclaration::check_partition` also checks over the linked const
/// at test time (through `declared_partition::Partition`); PDROP reads
/// declarations as text and cannot call it, so a change to the rule changes
/// both.
struct Partition<'a> {
    path: &'a str,
    declaration: &'a Declaration,
    stdlib_path: &'a str,
    stdlib_structure: &'a StdlibStructure,
    /// Every param the declaration lists, as [`listed_params`] gives them.
    listed: Vec<(&'a str, &'static str, usize)>,
}

impl Partition<'_> {
    /// The structure def, the evidence a finding about one of its params
    /// cites.
    fn structure_def(&self) -> EvidenceRef {
        EvidenceRef::FileLine {
            path: self.stdlib_path.to_string(),
            line: self.stdlib_structure.line,
            symbol: Some(self.declaration.structure.clone()),
        }
    }

    /// C4 (d): one `sets-overlap` per param listed more than once, at the
    /// header, naming each set and line it is listed at, in listed order.
    fn overlap_findings(&self) -> Vec<Finding> {
        let Declaration {
            trampoline,
            structure,
            ..
        } = self.declaration;
        let mut listings: Vec<(&str, Vec<String>)> = Vec::new();
        for &(param, set, line) in &self.listed {
            let at = format!("{set} (line {line})");
            match listings.iter_mut().find(|(p, _)| *p == param) {
                Some((_, sets)) => sets.push(at),
                None => listings.push((param, vec![at])),
            }
        }
        listings
            .into_iter()
            .filter(|(_, sets)| sets.len() > 1)
            .map(|(param, sets)| {
                at_header(
                    self.path,
                    self.declaration,
                    PdropKind::SetsOverlap,
                    format!("{structure}.{param}"),
                    format!(
                        "the `{trampoline}` declaration lists `{structure}.{param}` in more than \
                         one set: {}; C1 needs honored, ignored and not_applicable disjoint, so \
                         keep it in exactly one",
                        sets.join(", ")
                    ),
                )
            })
            .collect()
    }

    /// C4 (a): one `param-in-no-set` per structure param no set lists, at
    /// the header, citing the structure def (B5).
    fn unlisted_param_findings(&self) -> Vec<Finding> {
        let Declaration {
            trampoline,
            structure,
            ..
        } = self.declaration;
        self.stdlib_structure
            .params
            .iter()
            .filter(|param| !self.listed.iter().any(|&(p, _, _)| p == param.as_str()))
            .map(|param| {
                at_header(
                    self.path,
                    self.declaration,
                    PdropKind::ParamInNoSet,
                    format!("{structure}.{param}"),
                    format!(
                        "`{structure}.{param}` is a param of the stdlib structure \
                         ({} line {}) but in no set of the `{trampoline}` declaration; honor it, \
                         or list it as ignored with its owning task or as not_applicable with \
                         its reason",
                        self.stdlib_path, self.stdlib_structure.line
                    ),
                )
                .with_evidence(self.structure_def())
            })
            .collect()
    }

    /// C4 (b): one `param-not-on-structure` per listed param the structure
    /// lacks, at the line of its first entry (B7).
    fn unknown_param_findings(&self) -> Vec<Finding> {
        let Declaration {
            trampoline,
            structure,
            ..
        } = self.declaration;
        let mut reported: Vec<&str> = Vec::new();
        let mut findings = Vec::new();
        for &(param, set, entry_line) in &self.listed {
            if self.stdlib_structure.params.iter().any(|p| p == param) || reported.contains(&param)
            {
                continue;
            }
            reported.push(param);
            findings.push(
                Finding::at_line(
                    Kind::PDrop(PdropKind::ParamNotOnStructure),
                    Severity::High,
                    self.path,
                    entry_line,
                    Some(format!("{structure}.{param}")),
                    format!(
                        "the `{trampoline}` declaration lists `{structure}.{param}` in {set}, but \
                         the stdlib structure ({} line {}) has no param `{param}`; drop the \
                         entry, or restore the param",
                        self.stdlib_path, self.stdlib_structure.line
                    ),
                )
                .with_evidence(self.structure_def()),
            );
        }
        findings
    }
}

/// Every param `declaration` lists, in honored, ignored, not_applicable
/// order: the param, its set's name, and its entry's line.
fn listed_params(declaration: &Declaration) -> Vec<(&str, &'static str, usize)> {
    let honored = declaration
        .honored
        .iter()
        .map(|e| (e.param.as_str(), "honored", e.line));
    let ignored = declaration
        .ignored
        .iter()
        .map(|e| (e.param.as_str(), "ignored", e.line));
    let not_applicable = declaration
        .not_applicable
        .iter()
        .map(|e| (e.param.as_str(), "not_applicable", e.line));
    honored.chain(ignored).chain(not_applicable).collect()
}

/// The stdlib census: every tracked `.ri` under [`STDLIB_PREFIX`], each
/// target at the first path and line that annotates it. A file that cannot
/// be read or parsed is an `input-unreadable` finding, and so is each
/// `@optimized` annotation in a parsed file that names no readable target.
fn read_stdlib(
    ctx: &AuditContext<'_>,
    tracked: &TrackedFiles,
    findings: &mut Vec<Finding>,
) -> Census {
    let mut census = Census::default();
    for path in tracked
        .paths()
        .iter()
        .filter(|path| path.starts_with(STDLIB_PREFIX) && path.ends_with(".ri"))
    {
        let read = ctx
            .read_relative(path)
            .ok_or_else(|| format!("{path} is tracked but cannot be read as UTF-8"))
            .and_then(|source| stdlib::read_stdlib_file(path, &source));
        match read {
            Ok(file) => {
                findings.extend(file.unread.iter().map(|unread| {
                    Finding::at_path(
                        Kind::PDrop(PdropKind::InputUnreadable),
                        Severity::High,
                        path.as_str(),
                        format!("line {}: {}", unread.line, unread.reason),
                    )
                }));
                census.absorb(path, file);
            }
            Err(cause) => findings.push(Finding::at_path(
                Kind::PDrop(PdropKind::InputUnreadable),
                Severity::High,
                path.as_str(),
                cause,
            )),
        }
    }
    census
}

/// The stdlib's `@optimized` targets and structures, each with the file it
/// was first read from. A structure name defined twice keeps its first
/// definition, in tracked order.
#[derive(Debug, Default)]
struct Census {
    targets: Vec<(String, OptimizedTarget)>,
    structures: Vec<(String, StdlibStructure)>,
}

impl Census {
    fn absorb(&mut self, path: &str, file: StdlibFile) {
        for target in file.targets {
            if !self.targets.iter().any(|(_, t)| t.target == target.target) {
                self.targets.push((path.to_string(), target));
            }
        }
        for structure in file.structures {
            if self.structure(&structure.name).is_none() {
                self.structures.push((path.to_string(), structure));
            }
        }
    }

    /// The stdlib structure `name`, with its file.
    fn structure(&self, name: &str) -> Option<(&str, &StdlibStructure)> {
        self.structures
            .iter()
            .find(|(_, s)| s.name == name)
            .map(|(path, s)| (path.as_str(), s))
    }
}

/// The owner-liveness lane (C4 c): each `ignored` entry of each readable
/// declaration, classified by the shared four-condition predicate. A live
/// owner is a Low `allowlist-entry`; a terminal, parked or absent one is
/// High. With no status census it emits nothing and reports
/// [`DbUse::NotRead`].
fn owner_lane(
    ctx: &AuditContext<'_>,
    declarations: &[(String, Result<Declaration, Unreadable>)],
    findings: &mut Vec<Finding>,
) -> DbUse {
    let Some(statuses) = ctx.status_source().statuses() else {
        return DbUse::NotRead;
    };
    for (path, read) in declarations {
        let Ok(declaration) = read else {
            continue;
        };
        let Declaration {
            trampoline,
            structure,
            ..
        } = declaration;
        for entry in &declaration.ignored {
            let owner = entry.owner.to_string();
            let parked = ctx
                .task_metadata()
                .get(&owner)
                .is_some_and(|task| task.do_not_complete);
            let (kind, severity, why) = match task_liveness(statuses.status(&owner), parked) {
                TaskLiveness::Live { status } => (
                    PdropKind::AllowlistEntry,
                    Severity::Low,
                    format!(
                        "its owner #{owner} is live (status={status}), so the entry stands \
                         until #{owner} honors the param"
                    ),
                ),
                TaskLiveness::Terminal { status } => (
                    PdropKind::OwnerTerminal,
                    Severity::High,
                    format!(
                        "its owner #{owner} is terminal (status={status}), so nothing will \
                         honor the param; repoint the entry to a live, completable owning task, \
                         or honor the param"
                    ),
                ),
                TaskLiveness::Parked { status } => (
                    PdropKind::OwnerParked,
                    Severity::High,
                    format!(
                        "its owner #{owner} is parked (status={status}, do_not_complete), not \
                         promised, so it owns nothing (PRD D6); repoint the entry to a live, \
                         completable owning task, or honor the param"
                    ),
                ),
                TaskLiveness::Absent => (
                    PdropKind::OwnerAbsent,
                    Severity::High,
                    format!(
                        "its owner #{owner} is not in the run's task census; repoint the entry \
                         to a live, completable owning task, or honor the param"
                    ),
                ),
            };
            findings.push(Finding::at_line(
                Kind::PDrop(kind),
                severity,
                path.as_str(),
                entry.line,
                Some(format!("{structure}.{}", entry.param)),
                format!(
                    "the `{trampoline}` declaration ignores `{structure}.{}`: {why}",
                    entry.param
                ),
            ));
        }
    }
    DbUse::Read
}
