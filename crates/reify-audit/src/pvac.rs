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
//! - `declaration-unreadable`: a literal outside the reader's grammar, or a
//!   stray literal that is not its own typed `const`/`static` (an array
//!   element, a fn's value, a match-arm value), at the literal's line.
//!   Neither is counted in the scan's stats.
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
//! - Discovery is textual (`crate::const_literal`): a literal is placed by
//!   its own typed `const`/`static` header, and any other literal of either
//!   type is a stray, `declaration-unreadable`. A destructuring pattern of
//!   either type outside a `let` or `for` (a match arm, an
//!   `if let Some(T { .. })`, a parameter) is read as a stray too. Destructure
//!   with `let` in production code.

mod declaration;

use crate::declaration_scope::scoped_files;
use crate::kind::{Kind, PvacKind};
use crate::stdlib_census::{Census, CensusProblem, StdlibStructure, read_census};
use crate::task_rows::{DbUse, TaskLiveness};
use crate::{AuditContext, EvidenceRef, Finding, Severity, TrackedFiles};
use declaration::{FieldDispositions, UndeclaredWriteEntry, Unreadable};
use std::collections::BTreeSet;

/// One PVAC run: its findings, what the scan read, and whether the owner
/// lane read the run's task statuses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PvacRun {
    pub findings: Vec<Finding>,
    pub stats: PvacStats,
    pub tasks_db: DbUse,
}

/// What one PVAC scan read, counted over its readable inputs: what the C4′
/// (e) floor reads, and the labelled counts the CLI prints as its scan line
/// ([`PvacStats::counts`]), which the merge gate's runner re-asserts.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PvacStats {
    /// Readable `FieldDispositionDeclaration`s.
    pub declarations: usize,
    /// Distinct producers over the readable declarations.
    pub producers: usize,
    /// Distinct result structures over the readable declarations.
    pub structures: usize,
    /// Allowlisted fields over the readable declarations.
    pub allowlisted: usize,
    /// Readable C1′-2 `UndeclaredWrite` registry entries.
    pub undeclared_writes: usize,
    /// Structures in the stdlib census.
    pub stdlib_structures: usize,
}

impl PvacStats {
    /// The C4′ (e) floor's one home: a scan that read no declaration, or no
    /// stdlib structure, checked nothing, so it is a broken scanner, never a
    /// clean tree.
    fn is_vacuous(&self) -> bool {
        self.declarations == 0 || self.stdlib_structures == 0
    }

    /// The counts as labelled pairs, in the scan line's order.
    pub fn counts(&self) -> Vec<(&'static str, usize)> {
        vec![
            ("declarations", self.declarations),
            ("producers", self.producers),
            ("structures", self.structures),
            ("allowlisted", self.allowlisted),
            ("undeclared-writes", self.undeclared_writes),
            ("stdlib-structures", self.stdlib_structures),
        ]
    }

    /// The counts of the readable inputs PVAC read.
    fn of(census: &Census, read: &Declarations<'_>) -> PvacStats {
        let declarations: Vec<&FieldDispositions> = read
            .dispositions
            .iter()
            .filter_map(|(_, read)| read.as_ref().ok())
            .collect();
        let distinct = |of: fn(&FieldDispositions) -> &str| {
            declarations
                .iter()
                .map(|d| of(d))
                .collect::<BTreeSet<_>>()
                .len()
        };
        PvacStats {
            declarations: declarations.len(),
            producers: distinct(|d| d.producer.as_str()),
            structures: distinct(|d| d.structure.as_str()),
            allowlisted: declarations.iter().map(|d| d.allowlisted.len()).sum(),
            undeclared_writes: read
                .undeclared_writes
                .iter()
                .filter(|(_, read)| read.is_ok())
                .count(),
            stdlib_structures: census.structures.len(),
        }
    }

    /// The run-level `scan-vacuous` finding when the floor is not met,
    /// naming which count is zero.
    fn floor_finding(&self) -> Option<Finding> {
        if !self.is_vacuous() {
            return None;
        }
        let mut empty = Vec::new();
        if self.declarations == 0 {
            empty.push(
                "no FieldDispositionDeclaration was discovered in any tracked \
                 crates/<crate>/src/ production file (declarations=0, producers=0)",
            );
        }
        if self.stdlib_structures == 0 {
            empty.push(
                "the stdlib census under crates/reify-compiler/stdlib/ holds no structure \
                 (stdlib-structures=0)",
            );
        }
        Some(Finding::run_level(
            Kind::PVac(PvacKind::ScanVacuous),
            Severity::High,
            format!(
                "the scan is vacuous: {}; the INV-PD-2 family is known non-empty, so an empty \
                 scan is a broken scanner, not a clean tree — check that --project-root is the \
                 reify worktree",
                empty.join(", and ")
            ),
        ))
    }
}

/// PVAC over the tracked tree.
pub fn check(ctx: &AuditContext<'_>, tracked: &TrackedFiles) -> PvacRun {
    let mut findings = Vec::new();
    let census = read_stdlib(ctx, tracked, &mut findings);
    let read = read_declarations(ctx, tracked, &mut findings);
    let mut owned = Vec::new();
    for (path, declaration) in &read.dispositions {
        match declaration {
            Ok(declaration) => {
                check_structure(&census, path, declaration, &mut findings);
                owned.extend(owned_entries(path, declaration));
            }
            Err(unreadable) => findings.push(unreadable_finding(
                path,
                unreadable,
                "FieldDispositionDeclaration",
                "its sets",
            )),
        }
    }
    for (path, write) in &read.undeclared_writes {
        match write {
            Ok(write) => owned.extend(check_undeclared_write(&census, path, write, &mut findings)),
            Err(unreadable) => findings.push(unreadable_finding(
                path,
                unreadable,
                "UndeclaredWrite",
                "its admission",
            )),
        }
    }
    findings.extend(duplicate_findings(&read.dispositions));
    findings.extend(owned.iter().filter_map(|entry| entry.finding(ctx)));
    let stats = PvacStats::of(&census, &read);
    findings.extend(stats.floor_finding());
    let tasks_db = if ctx.status_source().statuses().is_some() {
        DbUse::Read
    } else {
        DbUse::NotRead
    };
    PvacRun {
        findings,
        stats,
        tasks_db,
    }
}

/// C1′ allows one declaration per (producer, structure) pair: each readable
/// declaration of a pair an earlier one in tracked order already declares is
/// a `declaration-duplicated` at its own header, citing the first. Each copy
/// is still checked on its own; the High stops two copies that each read
/// clean from disagreeing over which set a field is in.
fn duplicate_findings(
    declarations: &[(&str, Result<FieldDispositions, Unreadable>)],
) -> Vec<Finding> {
    let mut first: Vec<(&str, &FieldDispositions)> = Vec::new();
    let mut findings = Vec::new();
    for (path, read) in declarations {
        let Ok(declaration) = read else {
            continue;
        };
        let FieldDispositions {
            producer,
            structure,
            ..
        } = declaration;
        let earlier = first
            .iter()
            .find(|(_, d)| &d.producer == producer && &d.structure == structure);
        let Some(&(first_path, first_declaration)) = earlier else {
            first.push((path, declaration));
            continue;
        };
        findings.push(
            at_header(
                path,
                declaration,
                PvacKind::DeclarationDuplicated,
                structure.clone(),
                format!(
                    "a second declaration of `{producer}` for result structure `{structure}`; \
                     the first is at {first_path} line {}. C1′ allows one declaration per \
                     structure a producer builds, and two copies can disagree on which set a \
                     field is in while each reads clean; merge this one into the first and \
                     delete it",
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

/// A `declaration-unreadable` at `unreadable`'s header in `path`, for a
/// literal of type `type_name` whose `checked` could not be checked.
fn unreadable_finding(
    path: &str,
    unreadable: &Unreadable,
    type_name: &str,
    checked: &str,
) -> Finding {
    Finding::at_line(
        Kind::PVac(PvacKind::DeclarationUnreadable),
        Severity::High,
        path,
        unreadable.line,
        None,
        format!(
            "a {type_name} PVAC cannot read: {}; write it as the plain struct literal C1′ rules \
             for, so {checked} can be checked",
            unreadable.reason
        ),
    )
}

/// The shared stdlib census; each file it could not read or parse is an
/// `input-unreadable` finding. Its unread-annotation problems are PDROP's.
fn read_stdlib(
    ctx: &AuditContext<'_>,
    tracked: &TrackedFiles,
    findings: &mut Vec<Finding>,
) -> Census {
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

/// Every C1′ declaration and C1′-2 registry entry in the declaration scope,
/// readable or not, each with its path.
struct Declarations<'t> {
    dispositions: Vec<(&'t str, Result<FieldDispositions, Unreadable>)>,
    undeclared_writes: Vec<(&'t str, Result<UndeclaredWriteEntry, Unreadable>)>,
}

/// Every declaration and registry entry in the shared declaration scope. A
/// scoped file that cannot be read is an `input-unreadable` finding, since
/// it may hide either.
fn read_declarations<'t>(
    ctx: &'t AuditContext<'_>,
    tracked: &'t TrackedFiles,
    findings: &mut Vec<Finding>,
) -> Declarations<'t> {
    let mut read = Declarations {
        dispositions: Vec::new(),
        undeclared_writes: Vec::new(),
    };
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
        read.dispositions.extend(
            declaration::dispositions_in(&content)
                .into_iter()
                .map(|declaration| (path, declaration)),
        );
        read.undeclared_writes.extend(
            declaration::undeclared_writes_in(&content)
                .into_iter()
                .map(|write| (path, write)),
        );
    }
    read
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

/// C1′-2 over one readable registry entry at `path`: its structure exists
/// in the stdlib and still does not declare the field (the check
/// `UndeclaredWrite::check_undeclared` states). An admitted entry is returned
/// for the owner lane; a stale or unplaced one is a High here and admits
/// nothing.
fn check_undeclared_write<'a>(
    census: &Census,
    path: &'a str,
    write: &'a UndeclaredWriteEntry,
    findings: &mut Vec<Finding>,
) -> Option<OwnedEntry<'a>> {
    let UndeclaredWriteEntry {
        line,
        structure,
        field,
        owner,
    } = write;
    let high = |kind: PvacKind, detail: String| {
        Finding::at_line(
            Kind::PVac(kind),
            Severity::High,
            path,
            *line,
            Some(format!("{structure}.{field}")),
            detail,
        )
    };
    let Some((stdlib_path, stdlib_structure)) = census.structure(structure) else {
        findings.push(high(
            PvacKind::StructureNotInStdlib,
            format!(
                "the C1′-2 registry admits `{structure}.{field}` to #{owner}, but no tracked \
                 stdlib file defines result structure `{structure}`; name the structure the \
                 builder writes, or delete the entry"
            ),
        ));
        return None;
    };
    if stdlib_structure.params.iter().any(|p| p == field) {
        findings.push(
            high(
                PvacKind::UndeclaredWriteStale,
                format!(
                    "the C1′-2 registry admits `{structure}.{field}` to #{owner} as an undeclared \
                     write, but the stdlib structure ({stdlib_path} line {}) now declares \
                     `{field}`, so the entry admits nothing; delete it, and disposition the \
                     field in each producer's declaration",
                    stdlib_structure.line
                ),
            )
            .with_evidence(EvidenceRef::FileLine {
                path: stdlib_path.to_string(),
                line: stdlib_structure.line,
                symbol: Some(structure.clone()),
            }),
        );
        return None;
    }
    Some(OwnedEntry {
        path,
        line: *line,
        class: OwnerClass::UndeclaredWrite,
        holder: "the C1′-2 registry".to_string(),
        structure,
        field,
        owner: *owner,
    })
}

/// Every owner-bearing entry of one readable declaration: each allowlisted
/// field, and each degraded field that cites an upgrade task.
fn owned_entries<'a>(path: &'a str, declaration: &'a FieldDispositions) -> Vec<OwnedEntry<'a>> {
    let holder = format!("the `{}` declaration", declaration.producer);
    let allowlisted = declaration.allowlisted.iter().map(|entry| OwnedEntry {
        path,
        line: entry.line,
        class: OwnerClass::Allowlisted,
        holder: holder.clone(),
        structure: &declaration.structure,
        field: &entry.field,
        owner: entry.owner,
    });
    let upgrades = declaration.degraded.iter().filter_map(|entry| {
        Some(OwnedEntry {
            path,
            line: entry.line,
            class: OwnerClass::Upgrade,
            holder: holder.clone(),
            structure: &declaration.structure,
            field: &entry.field,
            owner: entry.upgrade?,
        })
    });
    allowlisted.chain(upgrades).collect()
}

/// What an owner-bearing entry's owner owns. Each class's half of the owner
/// lane's mapping is its own: how a detail phrases the entry, the remedy a
/// dead owner's High carries, the kind that High takes, and the Low (if any)
/// a standing owner leaves. [`OwnedEntry::finding`] holds the other half, the
/// verdict, once for every class.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OwnerClass {
    /// An allowlisted field: the owner will make it real.
    Allowlisted,
    /// A degraded field's upgrade cite: the owner will populate it.
    Upgrade,
    /// A C1′-2 registry entry: the owner will declare or delete the write.
    UndeclaredWrite,
}

impl OwnerClass {
    /// What the entry does, as a detail says it after its holder.
    fn phrase(self, structure: &str, field: &str, owner: u32) -> String {
        match self {
            OwnerClass::Allowlisted => format!("allowlists `{structure}.{field}` to #{owner}"),
            OwnerClass::Upgrade => {
                format!("degrades `{structure}.{field}` citing #{owner} for its upgrade")
            }
            OwnerClass::UndeclaredWrite => format!(
                "admits `{structure}.{field}`, a field `{structure}` does not declare, to #{owner}"
            ),
        }
    }

    /// What a dead owner's High tells the author to do.
    fn remedy(self) -> &'static str {
        match self {
            OwnerClass::Allowlisted => {
                "repoint the entry to a live, completable owning task, or populate or degrade \
                 the field"
            }
            OwnerClass::Upgrade => {
                "repoint the upgrade cite to a live, completable task, or drop it (`upgrade: \
                 None`)"
            }
            OwnerClass::UndeclaredWrite => {
                "repoint the entry to a live, completable owning task, declare the field in the \
                 .ri, or delete the write"
            }
        }
    }

    /// The kind of a dead owner's High, given the verdict's `owner-*` kind: a
    /// registry entry's is `undeclared-write-unowned` whatever the verdict,
    /// a field's is the verdict's own.
    fn dead_kind(self, verdict: PvacKind) -> PvacKind {
        match self {
            OwnerClass::UndeclaredWrite => PvacKind::UndeclaredWriteUnowned,
            OwnerClass::Allowlisted | OwnerClass::Upgrade => verdict,
        }
    }

    /// The Low a live or unchecked owner leaves: the visible allowlist for an
    /// allowlisted field or a registry entry, and nothing for an upgrade
    /// cite, since a degraded field is honest already.
    fn standing_kind(self) -> Option<PvacKind> {
        match self {
            OwnerClass::Allowlisted => Some(PvacKind::AllowlistEntry),
            OwnerClass::UndeclaredWrite => Some(PvacKind::UndeclaredWrite),
            OwnerClass::Upgrade => None,
        }
    }
}

/// One entry whose owner the owner lane classifies, at `line` of `path`.
struct OwnedEntry<'a> {
    path: &'a str,
    line: usize,
    class: OwnerClass,
    /// Who names the owner, as a detail opens: "the `p` declaration".
    holder: String,
    structure: &'a str,
    field: &'a str,
    owner: u32,
}

impl OwnedEntry<'_> {
    /// The owner lane's ONE mapping from an owner verdict to a finding,
    /// through `AuditContext::owner_liveness`, reading the entry's
    /// [`OwnerClass`] for everything class-specific: a live owner, or one no
    /// census checked, leaves the class's standing Low (or nothing); a
    /// terminal, parked or absent owner is a High of the class's dead kind,
    /// carrying its remedy.
    fn finding(&self, ctx: &AuditContext<'_>) -> Option<Finding> {
        let OwnedEntry {
            structure,
            field,
            owner,
            class,
            ..
        } = *self;
        let standing = |why: String| Some((class.standing_kind()?, Severity::Low, why));
        let dead = |verdict: PvacKind, why: String| {
            Some((
                class.dead_kind(verdict),
                Severity::High,
                format!("{why}; {}", class.remedy()),
            ))
        };
        let (kind, severity, why) = match ctx.owner_liveness(owner) {
            None => standing("owner liveness not checked: no task-status census".to_string()),
            Some(TaskLiveness::Live { status }) => standing(format!(
                "its owner #{owner} is live (status={status}), so the entry stands until \
                 #{owner} lands"
            )),
            Some(TaskLiveness::Terminal { status }) => dead(
                PvacKind::OwnerTerminal,
                format!(
                    "its owner #{owner} is terminal (status={status}), so nothing will act on it"
                ),
            ),
            Some(TaskLiveness::Parked { status }) => dead(
                PvacKind::OwnerParked,
                format!(
                    "its owner #{owner} is parked (status={status}, do_not_complete), not \
                     promised, so it owns nothing"
                ),
            ),
            Some(TaskLiveness::Absent) => dead(
                PvacKind::OwnerAbsent,
                format!("its owner #{owner} is absent: not in the run's task census"),
            ),
        }?;
        Some(Finding::at_line(
            Kind::PVac(kind),
            severity,
            self.path,
            self.line,
            Some(format!("{structure}.{field}")),
            format!(
                "{} {}: {why}",
                self.holder,
                class.phrase(structure, field, owner)
            ),
        ))
    }
}
