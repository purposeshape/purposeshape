//! PVAC — the INV-PD-2 result-field vacuity gate, and its canonical
//! definition (`docs/prds/v0_6/result-field-vacuity-closure.md` §4 contract
//! C4′, rulings D3/D8/D9, §12 OQ1).
//!
//! INV-PD-2: every field a Rust producer writes into a `.ri`-declared result
//! structure is populated, declared-degraded with a reason, or allowlisted
//! to a live owning task, and those three sets of its C1′
//! `FieldDispositionDeclaration` partition the structure's declared fields;
//! a written-but-undeclared field is carried by a C1′-2 `UndeclaredWrite`
//! registry entry with a live owner.
//!
//! # Inputs and scopes
//!
//! - **The stdlib census** (the shared `crate::stdlib_census`): every tracked
//!   `.ri` under `crates/reify-compiler/stdlib/`, read through the parser. A
//!   result structure's declared fields are its own top-level `param`
//!   members, the set the engine registry's `field_layout` holds. Only the
//!   census's unreadable-file problems concern PVAC; an `@optimized`
//!   annotation it cannot read is PDROP's finding, not PVAC's.
//! - **The declarations and registry entries**: every
//!   `FieldDispositionDeclaration` and `UndeclaredWrite` const/static literal
//!   in the shared declaration scope (`crate::declaration_scope`: tracked
//!   `crates/<crate>/src/**/*.rs` outside this crate and outside the test
//!   paths), outside `#[cfg(test)]` items, read by `declaration` over the
//!   shared `crate::const_literal`.
//! - **Task facts**, for owner liveness only: statuses from the run's one
//!   status source and `do_not_complete` from the task corpus, through
//!   `AuditContext::owner_liveness`.
//!
//! # Kinds, by contract-C4′ mode
//!
//! Every kind is High except the Lows `allowlist-entry` and
//! `undeclared-write`.
//!
//! - (a) `field-in-no-set`: a declared field no set names; at the
//!   declaration's header line, citing the structure def.
//! - (b) `field-not-on-structure`: a listed field the structure does not
//!   declare; at the entry's line.
//! - (b′) the C1′-2 registry: an admitted entry is a Low `undeclared-write`
//!   naming `Structure.field` and `#owner`; one whose owner is terminal,
//!   parked or absent is `undeclared-write-unowned`, and one whose structure
//!   now declares the field is `undeclared-write-stale`; at the entry's line.
//! - (c) `owner-terminal` / `owner-parked` / `owner-absent`: an `allowlisted`
//!   owner, or a `degraded` entry's `upgrade` task, that is done or
//!   cancelled, non-terminal but `do_not_complete`, or not in the census; at
//!   the entry's line. A live (or unchecked) allowlist owner makes the entry
//!   a Low `allowlist-entry` naming `Structure.field` and `#owner`: these
//!   Lows ARE the field allowlist, and there is no second ledger (D8). A live
//!   upgrade cite emits nothing, since a degraded field is honest already.
//! - (d) `sets-overlap`: a field listed more than once across populated,
//!   degraded and allowlisted; at the header line.
//! - (e) `scan-vacuous`, run-level: the scan read no declaration, or no
//!   stdlib structure, so it checked nothing and is never a clean result.
//! - `reason-malformed`: a degraded reason that is not one brace-free line,
//!   α's form (`DegradedField::has_well_formed_reason`), enforced again here
//!   because the textual reader depends on it; at the entry's line.
//! - `structure-not-in-stdlib`: a declaration or registry entry naming a
//!   structure no tracked stdlib file defines.
//! - `declaration-unreadable`: a literal outside the reader's grammar.
//! - `declaration-duplicated`: a second readable declaration of one
//!   (producer, structure) pair, at its header, citing the first; both are
//!   still checked. Two producers of one structure each declare it (C1′-4).
//! - `input-unreadable`: a stdlib or declaration-scope file that cannot be
//!   read or parsed.
//!
//! # The owner predicate
//!
//! An owner is live only when it is present in the census, non-terminal and
//! not `do_not_complete`: `task_rows::task_liveness`, the predicate PDROP's
//! and PTODO's owner lanes share, where a terminal status outranks the
//! parked flag. Without a census the allowlist and registry Lows are still
//! emitted, saying liveness was not checked, and the run reports
//! `DbUse::NotRead`, so the dispatcher prints its degradation breadcrumb
//! (`--require-tasks-db` makes that a refusal).
//!
//! # Opt-in
//!
//! PVAC is never in the default sweep: its exit code is the High count, so a
//! dead owner would turn every bare run non-zero. It is a merge gate run by
//! `tests/infra/test_reify_audit_pvac.sh`, and on demand by
//! `--pattern PVAC`.
//!
//! # Known limits
//!
//! - There is no write census: (b′) is read from the C1′-2 registry only. A
//!   write with no registry entry is the runtime half's to catch, the
//!   per-builder `key_set_parity` tests, because the gate never infers
//!   population from `.fields` writes (C3′) and textual inference cannot see
//!   a write through a helper or a `.field` const (D3).
//! - A declaration's producer is not checked against a dispatch census: it
//!   is a label, and a producer with no declaration is not found.
//! - The shared declaration scope reads a test-only file reached through a
//!   parent's `#[cfg(test)] mod x;` as production unless its path is a test
//!   path or its items carry `#[cfg(test)]` (`crate::declaration_scope`).
//! - Fields a structure inherits from a trait, or declares inside a guarded
//!   or match-arm group, are not read; a declaration naming one reads as
//!   `field-not-on-structure`.

mod declaration;

use crate::declaration_scope::scoped_files;
use crate::kind::{Kind, PvacKind};
use crate::stdlib_census::{Census, CensusProblem, StdlibStructure, read_census};
use crate::task_rows::DbUse;
use crate::{AuditContext, EvidenceRef, Finding, Severity, TrackedFiles};
use declaration::{FieldDispositions, Unreadable};

/// One PVAC run: its findings, and whether the owner lane read the run's
/// task statuses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PvacRun {
    pub findings: Vec<Finding>,
    pub tasks_db: DbUse,
}

/// PVAC over the tracked tree.
pub fn check(ctx: &AuditContext<'_>, tracked: &TrackedFiles) -> PvacRun {
    let mut findings = Vec::new();
    let census = read_stdlib(ctx, tracked, &mut findings);
    let declarations = read_declarations(ctx, tracked, &mut findings);
    for (path, read) in &declarations {
        match read {
            Ok(declaration) => check_structure(&census, path, declaration, &mut findings),
            Err(unreadable) => findings.push(Finding::at_line(
                Kind::PVac(PvacKind::DeclarationUnreadable),
                Severity::High,
                *path,
                unreadable.line,
                None,
                format!(
                    "a FieldDispositionDeclaration PVAC cannot read: {}; write it as the plain \
                     struct literal C1′ rules for, so its sets can be checked",
                    unreadable.reason
                ),
            )),
        }
    }
    allowlist_lane(&declarations, &mut findings);
    PvacRun {
        findings,
        tasks_db: DbUse::NotRead,
    }
}

/// The shared stdlib census; each file it could not read or parse is an
/// `input-unreadable` finding. Its unread-annotation problems are PDROP's.
fn read_stdlib(ctx: &AuditContext<'_>, tracked: &TrackedFiles, findings: &mut Vec<Finding>) -> Census {
    let (census, problems) = read_census(ctx, tracked);
    for problem in problems {
        if let CensusProblem::Unreadable { path, reason } = problem {
            findings.push(Finding::at_path(
                Kind::PVac(PvacKind::InputUnreadable),
                Severity::High,
                path,
                format!("{reason}, so no structure it defines can be checked"),
            ));
        }
    }
    census
}

/// Every declaration in the shared declaration scope, readable or not, with
/// its path. A scoped file that cannot be read is an `input-unreadable`
/// finding, since it may hide a declaration.
fn read_declarations<'t>(
    ctx: &'t AuditContext<'_>,
    tracked: &'t TrackedFiles,
    findings: &mut Vec<Finding>,
) -> Vec<(&'t str, Result<FieldDispositions, Unreadable>)> {
    let mut declarations = Vec::new();
    for file in scoped_files(ctx, tracked) {
        let path = file.path;
        let Some(content) = file.content else {
            findings.push(Finding::at_path(
                Kind::PVac(PvacKind::InputUnreadable),
                Severity::High,
                path,
                format!(
                    "{path} is tracked but cannot be read as UTF-8, so a \
                     FieldDispositionDeclaration or UndeclaredWrite in it would go unchecked"
                ),
            ));
            continue;
        };
        declarations.extend(
            declaration::dispositions_in(&content)
                .into_iter()
                .map(|read| (path, read)),
        );
    }
    declarations
}

/// The structural lane over one readable declaration at `path`: its
/// structure exists in the stdlib, its degraded reasons keep α's form, and
/// its three sets partition the structure's declared fields.
fn check_structure(
    census: &Census,
    path: &str,
    declaration: &FieldDispositions,
    findings: &mut Vec<Finding>,
) {
    let FieldDispositions {
        producer,
        structure,
        ..
    } = declaration;
    findings.extend(reason_findings(path, declaration));
    let Some((stdlib_path, stdlib_structure)) = census.structure(structure) else {
        findings.push(at_header(
            path,
            declaration,
            PvacKind::StructureNotInStdlib,
            structure.clone(),
            format!(
                "the `{producer}` declaration is for result structure `{structure}`, which no \
                 tracked stdlib file defines; name the structure the producer builds"
            ),
        ));
        return;
    };
    let partition = Partition {
        path,
        declaration,
        stdlib_path,
        stdlib_structure,
        listed: listed_fields(declaration),
    };
    findings.extend(partition.overlap_findings());
    findings.extend(partition.unlisted_field_findings());
    findings.extend(partition.unknown_field_findings());
}

/// Whether `reason` keeps α's form: one line free of `{` and `}`, so the
/// declaration literal's delimiters stay unambiguous to a textual reader
/// (`DegradedField::has_well_formed_reason`, PRD §12 OQ1).
fn reason_is_well_formed(reason: &str) -> bool {
    !reason.contains(['{', '}', '\n', '\r'])
}

/// One `reason-malformed` per degraded entry whose reason breaks α's form,
/// at the entry's line.
fn reason_findings(path: &str, declaration: &FieldDispositions) -> Vec<Finding> {
    let FieldDispositions {
        producer,
        structure,
        ..
    } = declaration;
    declaration
        .degraded
        .iter()
        .filter(|entry| !reason_is_well_formed(&entry.reason))
        .map(|entry| {
            Finding::at_line(
                Kind::PVac(PvacKind::ReasonMalformed),
                Severity::High,
                path,
                entry.line,
                Some(format!("{structure}.{}", entry.field)),
                format!(
                    "the `{producer}` declaration degrades `{structure}.{}` with a reason that \
                     is not one line free of `{{` and `}}` ({:?}), the form a textual reader of \
                     the literal depends on; reword it on one line without braces",
                    entry.field, entry.reason
                ),
            )
        })
        .collect()
}

/// A High finding of `kind` at `declaration`'s header line in `path`, its
/// evidence naming `symbol`.
fn at_header(
    path: &str,
    declaration: &FieldDispositions,
    kind: PvacKind,
    symbol: String,
    detail: String,
) -> Finding {
    Finding::at_line(
        Kind::PVac(kind),
        Severity::High,
        path,
        declaration.line,
        Some(symbol),
        detail,
    )
}

/// One readable declaration at `path` beside the stdlib structure it names:
/// what contract C4′ (a), (b) and (d) check, that its three sets partition
/// the structure's declared fields.
struct Partition<'a> {
    path: &'a str,
    declaration: &'a FieldDispositions,
    stdlib_path: &'a str,
    stdlib_structure: &'a StdlibStructure,
    /// Every field the declaration lists, as [`listed_fields`] gives them.
    listed: Vec<(&'a str, &'static str, usize)>,
}

impl Partition<'_> {
    /// The structure def, the evidence a finding about one of its fields
    /// cites.
    fn structure_def(&self) -> EvidenceRef {
        EvidenceRef::FileLine {
            path: self.stdlib_path.to_string(),
            line: self.stdlib_structure.line,
            symbol: Some(self.declaration.structure.clone()),
        }
    }

    /// C4′ (d): one `sets-overlap` per field listed more than once, at the
    /// header, naming each set and line it is listed at, in listed order.
    fn overlap_findings(&self) -> Vec<Finding> {
        let FieldDispositions {
            producer,
            structure,
            ..
        } = self.declaration;
        let mut listings: Vec<(&str, Vec<String>)> = Vec::new();
        for &(field, set, line) in &self.listed {
            let at = format!("{set} (line {line})");
            match listings.iter_mut().find(|(f, _)| *f == field) {
                Some((_, sets)) => sets.push(at),
                None => listings.push((field, vec![at])),
            }
        }
        listings
            .into_iter()
            .filter(|(_, sets)| sets.len() > 1)
            .map(|(field, sets)| {
                at_header(
                    self.path,
                    self.declaration,
                    PvacKind::SetsOverlap,
                    format!("{structure}.{field}"),
                    format!(
                        "the `{producer}` declaration lists `{structure}.{field}` in more than \
                         one set: {}; C1′ needs populated, degraded and allowlisted disjoint, so \
                         keep it in exactly one",
                        sets.join(", ")
                    ),
                )
            })
            .collect()
    }

    /// C4′ (a): one `field-in-no-set` per declared field no set lists, at
    /// the header, citing the structure def.
    fn unlisted_field_findings(&self) -> Vec<Finding> {
        let FieldDispositions {
            producer,
            structure,
            ..
        } = self.declaration;
        self.stdlib_structure
            .params
            .iter()
            .filter(|field| !self.listed.iter().any(|&(f, _, _)| f == field.as_str()))
            .map(|field| {
                at_header(
                    self.path,
                    self.declaration,
                    PvacKind::FieldInNoSet,
                    format!("{structure}.{field}"),
                    format!(
                        "`{structure}.{field}` is a declared field of the stdlib result \
                         structure ({} line {}) but in no set of the `{producer}` declaration; \
                         populate it, or list it as degraded with its reason or as allowlisted \
                         with its live owning task",
                        self.stdlib_path, self.stdlib_structure.line
                    ),
                )
                .with_evidence(self.structure_def())
            })
            .collect()
    }

    /// C4′ (b): one `field-not-on-structure` per listed field the structure
    /// does not declare, at the line of its first entry.
    fn unknown_field_findings(&self) -> Vec<Finding> {
        let FieldDispositions {
            producer,
            structure,
            ..
        } = self.declaration;
        let mut reported: Vec<&str> = Vec::new();
        let mut findings = Vec::new();
        for &(field, set, entry_line) in &self.listed {
            if self.stdlib_structure.params.iter().any(|p| p == field) || reported.contains(&field)
            {
                continue;
            }
            reported.push(field);
            findings.push(
                Finding::at_line(
                    Kind::PVac(PvacKind::FieldNotOnStructure),
                    Severity::High,
                    self.path,
                    entry_line,
                    Some(format!("{structure}.{field}")),
                    format!(
                        "the `{producer}` declaration lists `{structure}.{field}` in {set}, but \
                         the stdlib result structure ({} line {}) declares no field `{field}`; \
                         drop the entry, or declare the field",
                        self.stdlib_path, self.stdlib_structure.line
                    ),
                )
                .with_evidence(self.structure_def()),
            );
        }
        findings
    }
}

/// Every field `declaration` lists, in populated, degraded, allowlisted
/// order: the field, its set's name, and its entry's line.
fn listed_fields(declaration: &FieldDispositions) -> Vec<(&str, &'static str, usize)> {
    let populated = declaration
        .populated
        .iter()
        .map(|e| (e.field.as_str(), "populated", e.line));
    let degraded = declaration
        .degraded
        .iter()
        .map(|e| (e.field.as_str(), "degraded", e.line));
    let allowlisted = declaration
        .allowlisted
        .iter()
        .map(|e| (e.field.as_str(), "allowlisted", e.line));
    populated.chain(degraded).chain(allowlisted).collect()
}

/// The visible allowlist: one Low `allowlist-entry` per allowlisted field of
/// each readable declaration, naming `Structure.field` and its owner.
fn allowlist_lane(
    declarations: &[(&str, Result<FieldDispositions, Unreadable>)],
    findings: &mut Vec<Finding>,
) {
    for (path, read) in declarations {
        let Ok(declaration) = read else {
            continue;
        };
        let FieldDispositions {
            producer,
            structure,
            ..
        } = declaration;
        for entry in &declaration.allowlisted {
            let owner = entry.owner;
            findings.push(Finding::at_line(
                Kind::PVac(PvacKind::AllowlistEntry),
                Severity::Low,
                *path,
                entry.line,
                Some(format!("{structure}.{}", entry.field)),
                format!(
                    "the `{producer}` declaration allowlists `{structure}.{}` to #{owner}: owner \
                     liveness not checked: no task-status census",
                    entry.field
                ),
            ));
        }
    }
}
