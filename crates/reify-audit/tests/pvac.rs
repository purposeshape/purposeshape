//! Behaviour tests for PVAC, the INV-PD-2 result-field vacuity gate, driven
//! only through the public `reify_audit::pvac::check` entry point.
//!
//! User-observable signal:
//!   `cargo test -p reify-audit --test pvac`
//!
//! Each case builds a [`RepoFixture`] over a tempdir: the stdlib `.ri` file
//! whose structures declare the result fields, the C1′ declarations and C1′-2
//! registry entries PVAC reads (the shared `common/pvac_fixtures.rs`, which
//! `tests/pvac_cli.rs` reads too), and the tracked listing `check` is handed.
//! Without a status source no owner's liveness is checked, so each allowlist
//! and registry entry is a Low naming its owner; the owner-lane cases supply
//! a census and corpus through `tests/common/task_store.rs`.

mod common;

#[path = "common/pvac_fixtures.rs"]
mod pvac_fixtures;

use common::task_store;
use pvac_fixtures::{CLEAN_DECL, DECL, REGISTRY, REGISTRY_RS, RES_RI, STDLIB_RES, edited};
use reify_audit::kind::{Kind, PvacKind};
use reify_audit::pvac::{self, PvacRun, PvacStats};
use reify_audit::task_rows::{DbUse, StatusSource};
use reify_audit::test_support::RepoFixture;
use reify_audit::{EvidenceRef, Finding, Pattern, Severity, Subject, TaskMetadata};
use tempfile::TempDir;

/// The declaration's header line in [`CLEAN_DECL`].
const HEADER: usize = 4;
/// The line of the degraded `b` entry in [`CLEAN_DECL`].
const B_LINE: usize = 11;
/// The line of the allowlisted `c` entry in [`CLEAN_DECL`].
const C_LINE: usize = 14;

/// Every finding is a PVAC finding.
fn assert_all_pvac(findings: &[Finding]) {
    for finding in findings {
        assert_eq!(finding.pattern(), Pattern::PVac, "{finding:?}");
    }
}

/// The High findings.
fn highs(findings: &[Finding]) -> Vec<&Finding> {
    findings
        .iter()
        .filter(|f| f.severity() == Severity::High)
        .collect()
}

/// The findings of `kind`.
fn of_kind(findings: &[Finding], kind: PvacKind) -> Vec<&Finding> {
    findings
        .iter()
        .filter(|f| f.kind() == Kind::PVac(kind))
        .collect()
}

/// PVAC over `stdlib` (as the one stdlib file) and `decl` (as [`DECL`]),
/// with no status source.
fn run_structural(stdlib: &str, decl: &str) -> Vec<Finding> {
    let tmp = TempDir::new().expect("tempdir");
    let mut fixture = RepoFixture::new(tmp.path());
    fixture.write(STDLIB_RES, stdlib).write(DECL, decl);
    let run: PvacRun = fixture.run(pvac::check);
    assert_all_pvac(&run.findings);
    run.findings
}

/// The one High of `findings`, which must be of `kind`, at line `line` of
/// [`DECL`], with a detail naming every one of `named`.
fn assert_only_high(findings: &[Finding], kind: PvacKind, line: usize, named: &[&str]) {
    let highs = highs(findings);
    assert_eq!(highs.len(), 1, "exactly one High: {findings:#?}");
    let finding = highs[0];
    assert_eq!(finding.kind(), Kind::PVac(kind), "{finding:#?}");
    assert_eq!(finding.subject(), &Subject::Path(DECL.to_string()));
    assert_eq!(finding.line(), Some(line), "{finding:#?}");
    for name in named {
        assert!(
            finding.detail().contains(name),
            "the {} detail must name {name:?}: {:?}",
            kind.token(),
            finding.detail()
        );
    }
}

/// The CLEAN declaration partitions `Res`: no High, and its one allowlisted
/// field is the one Low, naming `Res.c` and its owner, unchecked.
#[test]
fn a_clean_declaration_reports_only_its_allowlist_entry() {
    let findings = run_structural(RES_RI, CLEAN_DECL);
    assert!(highs(&findings).is_empty(), "{findings:#?}");
    assert_eq!(findings.len(), 1, "{findings:#?}");
    let entry = &findings[0];
    assert_eq!(entry.kind(), Kind::PVac(PvacKind::AllowlistEntry));
    assert_eq!(entry.severity(), Severity::Low);
    assert_eq!(entry.subject(), &Subject::Path(DECL.to_string()));
    assert_eq!(entry.line(), Some(C_LINE));
    for name in ["Res.c", "#1", "not checked"] {
        assert!(
            entry.detail().contains(name),
            "{name:?}: {:?}",
            entry.detail()
        );
    }
}

/// V1 (mode a): a declared field no set names reds at the header, its symbol
/// the field, citing the structure def.
#[test]
fn v1_a_field_in_no_set_is_field_in_no_set_at_the_header() {
    let decl = edited(CLEAN_DECL, "        \"a\",\n", "");
    let findings = run_structural(RES_RI, &decl);
    assert_only_high(
        &findings,
        PvacKind::FieldInNoSet,
        HEADER,
        &["demo::produce", "Res.a", STDLIB_RES],
    );
    let finding = highs(&findings)[0];
    assert_eq!(
        finding.evidence().first(),
        Some(&EvidenceRef::FileLine {
            path: DECL.to_string(),
            line: HEADER,
            symbol: Some("Res.a".to_string()),
        })
    );
    assert!(
        finding.evidence().contains(&EvidenceRef::FileLine {
            path: STDLIB_RES.to_string(),
            line: 1,
            symbol: Some("Res".to_string()),
        }),
        "a field-in-no-set finding cites the structure def: {:#?}",
        finding.evidence()
    );
}

/// V2 (mode b): a listed field the structure does not declare reds at the
/// entry's line.
#[test]
fn v2_a_listed_field_the_structure_lacks_is_field_not_on_structure() {
    let decl = edited(
        CLEAN_DECL,
        "        \"a\",\n",
        "        \"a\",\n        \"z\",\n",
    );
    let findings = run_structural(RES_RI, &decl);
    assert_only_high(
        &findings,
        PvacKind::FieldNotOnStructure,
        HEADER + 5,
        &["demo::produce", "Res.z", "populated"],
    );
}

/// V2 (mode b): an allowlisted field the structure lost reds at its entry.
#[test]
fn v2_an_allowlisted_field_the_structure_lost_is_field_not_on_structure() {
    let stdlib = edited(RES_RI, "    param c : Int = 3\n", "");
    let findings = run_structural(&stdlib, CLEAN_DECL);
    assert_only_high(
        &findings,
        PvacKind::FieldNotOnStructure,
        C_LINE,
        &["Res.c", "allowlisted"],
    );
}

/// V5 (mode d): a field in two sets reds at the header, naming both sets
/// and their lines.
#[test]
fn v5_a_field_in_two_sets_is_sets_overlap() {
    let decl = edited(
        CLEAN_DECL,
        "        \"a\",\n",
        "        \"a\",\n        \"b\",\n",
    );
    let findings = run_structural(RES_RI, &decl);
    assert_only_high(
        &findings,
        PvacKind::SetsOverlap,
        HEADER,
        &[
            "Res.b",
            &format!("populated (line {})", HEADER + 5),
            &format!("degraded (line {})", B_LINE + 1),
        ],
    );
}

/// A declaration for a structure the stdlib lacks reds at its header.
#[test]
fn a_declaration_for_a_structure_the_stdlib_lacks_is_structure_not_in_stdlib() {
    let decl = edited(CLEAN_DECL, "structure: \"Res\"", "structure: \"Missing\"");
    let findings = run_structural(RES_RI, &decl);
    assert_only_high(
        &findings,
        PvacKind::StructureNotInStdlib,
        HEADER,
        &["demo::produce", "Missing"],
    );
}

/// A degraded reason holding a brace breaks α's one-line, brace-free form.
#[test]
fn a_degraded_reason_holding_a_brace_is_reason_malformed() {
    let decl = edited(
        CLEAN_DECL,
        "reason: \"the demo solve never computes it\"",
        "reason: \"the demo solve never computes {it}\"",
    );
    let findings = run_structural(RES_RI, &decl);
    assert_only_high(&findings, PvacKind::ReasonMalformed, B_LINE, &["Res.b"]);
}

// ---------------------------------------------------------------------------
// The owner lane (mode c) and the C1′-2 registry (mode b′).
// ---------------------------------------------------------------------------

/// The registry entry's header line in [`REGISTRY_RS`].
const REGISTRY_LINE: usize = 4;

/// PVAC over `stdlib` and `files`, with `statuses` (if any) as the run's
/// status source and `tasks` as its corpus.
fn run_with(
    stdlib: &str,
    files: &[(&str, &str)],
    statuses: Option<StatusSource>,
    tasks: Vec<TaskMetadata>,
) -> PvacRun {
    let tmp = TempDir::new().expect("tempdir");
    let mut fixture = RepoFixture::new(tmp.path());
    fixture.write(STDLIB_RES, stdlib);
    for (path, content) in files {
        fixture.write(path, content);
    }
    let mut ctx = fixture.context().with_tasks(task_store::corpus(tasks));
    if let Some(statuses) = statuses {
        ctx = ctx.with_status_source(statuses);
    }
    let run = pvac::check(&ctx, &fixture.listing());
    assert_all_pvac(&run.findings);
    run
}

/// The CLEAN declaration's run with `rows` as the census.
fn run_owner(rows: &[(&str, &str)], tasks: Vec<TaskMetadata>) -> PvacRun {
    run_with(
        RES_RI,
        &[(DECL, CLEAN_DECL)],
        Some(task_store::open(rows)),
        tasks,
    )
}

/// The one finding of `findings`, of `kind` and `severity`, at `line` of
/// `path`, with a detail naming every one of `named`.
fn assert_only(
    findings: &[Finding],
    kind: PvacKind,
    severity: Severity,
    path: &str,
    line: usize,
    named: &[&str],
) {
    assert_eq!(findings.len(), 1, "exactly one finding: {findings:#?}");
    let finding = &findings[0];
    assert_eq!(finding.kind(), Kind::PVac(kind), "{finding:#?}");
    assert_eq!(finding.severity(), severity, "{finding:#?}");
    assert_eq!(finding.subject(), &Subject::Path(path.to_string()));
    assert_eq!(finding.line(), Some(line), "{finding:#?}");
    for name in named {
        assert!(
            finding.detail().contains(name),
            "the {} detail must name {name:?}: {:?}",
            kind.token(),
            finding.detail()
        );
    }
}

/// V4 (mode c): a cancelled allowlist owner reds at the entry, replacing
/// its Low.
#[test]
fn v4_a_cancelled_allowlist_owner_is_owner_terminal() {
    let run = run_owner(&[("1", "cancelled")], vec![]);
    assert_eq!(run.tasks_db, DbUse::Read);
    assert_only(
        &run.findings,
        PvacKind::OwnerTerminal,
        Severity::High,
        DECL,
        C_LINE,
        &["Res.c", "#1", "cancelled"],
    );
}

/// A live allowlist owner is the one Low, quoting its status.
#[test]
fn a_live_allowlist_owner_is_one_low_allowlist_entry() {
    let run = run_owner(&[("1", "pending")], vec![task_store::task("1", "pending")]);
    assert_eq!(run.tasks_db, DbUse::Read);
    assert_only(
        &run.findings,
        PvacKind::AllowlistEntry,
        Severity::Low,
        DECL,
        C_LINE,
        &["Res.c", "#1", "status=pending"],
    );
}

/// A pending but `do_not_complete` owner is parked: High.
#[test]
fn a_parked_allowlist_owner_is_owner_parked() {
    let run = run_owner(
        &[("1", "pending")],
        vec![task_store::parked_task("1", "pending")],
    );
    assert_only(
        &run.findings,
        PvacKind::OwnerParked,
        Severity::High,
        DECL,
        C_LINE,
        &["Res.c", "#1"],
    );
}

/// An owner the census lacks is absent: High.
#[test]
fn an_allowlist_owner_the_census_lacks_is_owner_absent() {
    let run = run_owner(&[("9", "pending")], vec![]);
    assert_only(
        &run.findings,
        PvacKind::OwnerAbsent,
        Severity::High,
        DECL,
        C_LINE,
        &["Res.c", "#1"],
    );
}

/// A degraded entry's upgrade task is owner-checked too: done reds at the
/// entry, while a live one emits nothing.
#[test]
fn a_degraded_upgrade_cite_reds_only_when_its_task_is_dead() {
    let decl = edited(CLEAN_DECL, "upgrade: None", "upgrade: Some(2)");
    let dead = run_with(
        RES_RI,
        &[(DECL, &decl)],
        Some(task_store::open(&[("1", "pending"), ("2", "done")])),
        vec![],
    );
    let terminal = of_kind(&dead.findings, PvacKind::OwnerTerminal);
    assert_eq!(terminal.len(), 1, "{:#?}", dead.findings);
    assert_eq!(terminal[0].severity(), Severity::High);
    assert_eq!(terminal[0].line(), Some(B_LINE));
    for name in ["Res.b", "#2", "done"] {
        assert!(
            terminal[0].detail().contains(name),
            "{name:?}: {terminal:#?}"
        );
    }
    assert_eq!(highs(&dead.findings).len(), 1, "{:#?}", dead.findings);

    let live = run_with(
        RES_RI,
        &[(DECL, &decl)],
        Some(task_store::open(&[("1", "pending"), ("2", "pending")])),
        vec![],
    );
    assert!(highs(&live.findings).is_empty(), "{:#?}", live.findings);
    assert!(
        live.findings.iter().all(|f| f.line() != Some(B_LINE)),
        "a live upgrade cite emits nothing: {:#?}",
        live.findings
    );
}

/// The registry entry's findings (every finding not about [`DECL`]).
fn registry_findings(run: &PvacRun) -> Vec<Finding> {
    run.findings
        .iter()
        .filter(|f| f.subject() == &Subject::Path(REGISTRY.to_string()))
        .cloned()
        .collect()
}

/// V3 (mode b′): with no census, an admitted registry entry is the one Low
/// naming its field and owner.
#[test]
fn v3_an_admitted_undeclared_write_is_one_low_without_a_census() {
    let run = run_with(
        RES_RI,
        &[(DECL, CLEAN_DECL), (REGISTRY, REGISTRY_RS)],
        None,
        vec![],
    );
    assert_eq!(run.tasks_db, DbUse::NotRead);
    assert!(highs(&run.findings).is_empty(), "{:#?}", run.findings);
    assert_only(
        &registry_findings(&run),
        PvacKind::UndeclaredWrite,
        Severity::Low,
        REGISTRY,
        REGISTRY_LINE,
        &["Res.extra", "#3", "not checked"],
    );
}

/// V3: a live registry owner keeps the Low, quoting its status.
#[test]
fn v3_a_live_registry_owner_is_one_low_undeclared_write() {
    let run = run_with(
        RES_RI,
        &[(DECL, CLEAN_DECL), (REGISTRY, REGISTRY_RS)],
        Some(task_store::open(&[("1", "pending"), ("3", "pending")])),
        vec![],
    );
    assert!(highs(&run.findings).is_empty(), "{:#?}", run.findings);
    assert_only(
        &registry_findings(&run),
        PvacKind::UndeclaredWrite,
        Severity::Low,
        REGISTRY,
        REGISTRY_LINE,
        &["Res.extra", "#3", "status=pending"],
    );
}

/// V3: a cancelled registry owner reds as `undeclared-write-unowned`, a
/// kind distinct from V4's `owner-terminal`.
#[test]
fn v3_a_cancelled_registry_owner_is_undeclared_write_unowned() {
    let run = run_with(
        RES_RI,
        &[(DECL, CLEAN_DECL), (REGISTRY, REGISTRY_RS)],
        Some(task_store::open(&[("1", "pending"), ("3", "cancelled")])),
        vec![],
    );
    assert_eq!(highs(&run.findings).len(), 1, "{:#?}", run.findings);
    assert_only(
        &registry_findings(&run),
        PvacKind::UndeclaredWriteUnowned,
        Severity::High,
        REGISTRY,
        REGISTRY_LINE,
        &["Res.extra", "#3", "terminal", "cancelled"],
    );
}

/// A registry entry whose structure now declares the field admits nothing:
/// High `undeclared-write-stale`.
#[test]
fn a_registry_entry_for_a_now_declared_field_is_undeclared_write_stale() {
    let stdlib = edited(
        RES_RI,
        "    param c : Int = 3\n",
        "    param c : Int = 3\n    param extra : Int = 4\n",
    );
    let decl = edited(
        CLEAN_DECL,
        "        \"a\",\n",
        "        \"a\",\n        \"extra\",\n",
    );
    let run = run_with(
        &stdlib,
        &[(DECL, &decl), (REGISTRY, REGISTRY_RS)],
        None,
        vec![],
    );
    assert_eq!(highs(&run.findings).len(), 1, "{:#?}", run.findings);
    assert_only(
        &registry_findings(&run),
        PvacKind::UndeclaredWriteStale,
        Severity::High,
        REGISTRY,
        REGISTRY_LINE,
        &["Res.extra", "#3"],
    );
}

/// A registry entry for a structure the stdlib lacks reds at its header.
#[test]
fn a_registry_entry_for_a_missing_structure_is_structure_not_in_stdlib() {
    let registry = edited(REGISTRY_RS, "structure: \"Res\"", "structure: \"Missing\"");
    let run = run_with(
        RES_RI,
        &[(DECL, CLEAN_DECL), (REGISTRY, &registry)],
        None,
        vec![],
    );
    assert_eq!(highs(&run.findings).len(), 1, "{:#?}", run.findings);
    assert_only(
        &registry_findings(&run),
        PvacKind::StructureNotInStdlib,
        Severity::High,
        REGISTRY,
        REGISTRY_LINE,
        &["Missing", "extra"],
    );
}

/// The run reads the task statuses whenever a census is open, even over a
/// tree with nothing to check, and never without one.
#[test]
fn the_run_reports_reading_the_tasks_db_iff_a_census_is_open() {
    let empty = run_with(
        RES_RI,
        &[("notes.txt", "")],
        Some(task_store::open(&[])),
        vec![],
    );
    assert_eq!(empty.tasks_db, DbUse::Read);
    let closed = run_with(RES_RI, &[(DECL, CLEAN_DECL)], None, vec![]);
    assert_eq!(closed.tasks_db, DbUse::NotRead);
}

// ---------------------------------------------------------------------------
// The vacuity floor (mode e), the scan's stats and the read-phase kinds.
// ---------------------------------------------------------------------------

/// V9 (mode e): a producer-free tree is never clean: one run-level High
/// `scan-vacuous` saying no declaration was discovered, and stats of zero.
#[test]
fn v9_a_tree_with_no_declaration_is_scan_vacuous() {
    let run = run_with(RES_RI, &[(DECL, "pub fn produce() {}\n")], None, vec![]);
    assert_eq!(run.findings.len(), 1, "{:#?}", run.findings);
    let vacuous = &run.findings[0];
    assert_eq!(vacuous.kind(), Kind::PVac(PvacKind::ScanVacuous));
    assert_eq!(vacuous.severity(), Severity::High);
    assert_eq!(vacuous.subject(), &Subject::Run);
    for name in ["no FieldDispositionDeclaration", "--project-root"] {
        assert!(
            vacuous.detail().contains(name),
            "{name:?}: {:?}",
            vacuous.detail()
        );
    }
    assert_eq!(run.stats.declarations, 0);
    assert_eq!(run.stats.producers, 0);
}

/// Mode e: declarations over an empty stdlib census are never clean either.
#[test]
fn a_tree_with_no_stdlib_structure_is_scan_vacuous() {
    let tmp = TempDir::new().expect("tempdir");
    let mut fixture = RepoFixture::new(tmp.path());
    fixture.write(DECL, CLEAN_DECL);
    let run = fixture.run(pvac::check);
    assert_all_pvac(&run.findings);
    let vacuous = of_kind(&run.findings, PvacKind::ScanVacuous);
    assert_eq!(vacuous.len(), 1, "{:#?}", run.findings);
    assert_eq!(vacuous[0].severity(), Severity::High);
    assert_eq!(vacuous[0].subject(), &Subject::Run);
    assert!(
        vacuous[0].detail().contains("stdlib"),
        "the detail must name the empty stdlib census: {:?}",
        vacuous[0].detail()
    );
    assert_eq!(run.stats.stdlib_structures, 0);
}

/// The stats count what was read: one declaration of one producer for one
/// structure, its allowlisted field, the registry entry, and both stdlib
/// structures; the labelled counts are the CLI's scan line.
#[test]
fn the_stats_count_what_the_scan_read() {
    let run = run_with(
        RES_RI,
        &[(DECL, CLEAN_DECL), (REGISTRY, REGISTRY_RS)],
        None,
        vec![],
    );
    assert_eq!(
        run.stats,
        PvacStats {
            declarations: 1,
            producers: 1,
            structures: 1,
            allowlisted: 1,
            undeclared_writes: 1,
            stdlib_structures: 2,
        }
    );
    assert_eq!(
        run.stats.counts(),
        [
            ("declarations", 1),
            ("producers", 1),
            ("structures", 1),
            ("allowlisted", 1),
            ("undeclared-writes", 1),
            ("stdlib-structures", 2),
        ]
    );
}

/// A literal outside the grammar reds at its header.
#[test]
fn a_declaration_outside_the_grammar_is_declaration_unreadable() {
    let decl = edited(CLEAN_DECL, "structure: \"Res\"", "structure: RES");
    let run = run_with(RES_RI, &[(DECL, &decl)], None, vec![]);
    let unreadable = of_kind(&run.findings, PvacKind::DeclarationUnreadable);
    assert_eq!(unreadable.len(), 1, "{:#?}", run.findings);
    assert_eq!(unreadable[0].severity(), Severity::High);
    assert_eq!(unreadable[0].subject(), &Subject::Path(DECL.to_string()));
    assert_eq!(unreadable[0].line(), Some(HEADER));
    assert!(
        unreadable[0].detail().contains("`structure`"),
        "{unreadable:#?}"
    );
}

/// A declaration or registry entry that is not its own typed const (an
/// array element, a fn's value) is never silently skipped: each is a
/// `declaration-unreadable` at its literal's line, and the scan does not
/// count it.
#[test]
fn a_literal_that_is_not_its_own_const_is_declaration_unreadable() {
    const ALL: &str = "crates/demo/src/all.rs";
    let array = edited(
        &edited(
            CLEAN_DECL,
            "const DEMO_RES_DISPOSITIONS: FieldDispositionDeclaration = FieldDispositionDeclaration {",
            "const ALL: &[FieldDispositionDeclaration] = &[FieldDispositionDeclaration {",
        ),
        "\n};\n",
        "\n}];\n",
    );
    let registry = edited(
        &edited(
            REGISTRY_RS,
            "const RES_EXTRA_UNDECLARED_WRITE: UndeclaredWrite = UndeclaredWrite {",
            "fn res_extra() -> UndeclaredWrite { UndeclaredWrite {",
        ),
        "owner: 3 };",
        "owner: 3 } }",
    );
    let run = run_with(
        RES_RI,
        &[(DECL, CLEAN_DECL), (ALL, &array), (REGISTRY, &registry)],
        None,
        vec![],
    );
    let highs = highs(&run.findings);
    assert_eq!(highs.len(), 2, "{:#?}", run.findings);
    for (finding, path, type_name) in [
        (highs[0], ALL, "FieldDispositionDeclaration"),
        (highs[1], REGISTRY, "UndeclaredWrite"),
    ] {
        assert_eq!(finding.kind(), Kind::PVac(PvacKind::DeclarationUnreadable));
        assert_eq!(finding.subject(), &Subject::Path(path.to_string()));
        assert_eq!(finding.line(), Some(HEADER), "{finding:#?}");
        for name in [type_name, "own `const` or `static`"] {
            assert!(
                finding.detail().contains(name),
                "{name:?}: {:?}",
                finding.detail()
            );
        }
    }
    assert_eq!(run.stats.declarations, 1);
    assert_eq!(run.stats.undeclared_writes, 0);
}

/// A literal that is a match arm's value (`=> T { .. }`, path-qualified or
/// not) is no header's own either, so it is `declaration-unreadable` at the
/// arm's line, never silently dropped; the `-> T` return type on each fn's
/// signature line is not a literal.
#[test]
fn a_match_arm_value_is_declaration_unreadable() {
    const PICK: &str = "crates/demo/src/pick.rs";
    const PICK_RS: &str = r#"use reify_ir::field_disposition::{FieldDispositionDeclaration, UndeclaredWrite};

fn pick(k: u8) -> FieldDispositionDeclaration {
    match k {
        0 => FieldDispositionDeclaration { producer: "demo::q", structure: "Res", populated: &[], degraded: &[], allowlisted: &[] },
        _ => DEMO_RES_DISPOSITIONS,
    }
}

fn pick_write(k: u8) -> UndeclaredWrite {
    match k {
        0 => reify_ir::field_disposition::UndeclaredWrite { structure: "Res", field: "extra", owner: 3 },
        _ => RES_EXTRA_UNDECLARED_WRITE,
    }
}
"#;
    /// The two arm lines in [`PICK_RS`], each with the type its literal is.
    const ARMS: [(usize, &str); 2] = [(5, "FieldDispositionDeclaration"), (12, "UndeclaredWrite")];
    let run = run_with(RES_RI, &[(DECL, CLEAN_DECL), (PICK, PICK_RS)], None, vec![]);
    let mut highs = highs(&run.findings);
    assert_eq!(highs.len(), 2, "{:#?}", run.findings);
    highs.sort_by_key(|finding| finding.line());
    for (finding, (line, type_name)) in highs.into_iter().zip(ARMS) {
        assert_eq!(finding.kind(), Kind::PVac(PvacKind::DeclarationUnreadable));
        assert_eq!(finding.subject(), &Subject::Path(PICK.to_string()));
        assert_eq!(finding.line(), Some(line), "{finding:#?}");
        for name in [type_name, "own `const` or `static`"] {
            assert!(
                finding.detail().contains(name),
                "{name:?}: {:?}",
                finding.detail()
            );
        }
    }
    assert_eq!(run.stats.declarations, 1);
    assert_eq!(run.stats.undeclared_writes, 0);
}

/// The types' own definitions, impls and `let` destructurings, as reify-ir
/// writes them, are not literals, so they are no finding.
#[test]
fn the_types_definitions_impls_and_let_patterns_are_not_strays() {
    const DEFS: &str = "crates/reify-ir/src/field_disposition.rs";
    const DEFINITIONS: &str = "pub struct FieldDispositionDeclaration {\n\
        \x20   pub producer: &'static str,\n\
        }\n\
        \n\
        impl FieldDispositionDeclaration {\n\
        \x20   pub fn producer(&self) -> &str {\n\
        \x20       let FieldDispositionDeclaration { producer, .. } = self;\n\
        \x20       producer\n\
        \x20   }\n\
        }\n\
        \n\
        pub struct UndeclaredWrite {\n\
        \x20   pub owner: u32,\n\
        }\n\
        \n\
        impl fmt::Display for UndeclaredWrite {\n\
        \x20   fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {\n\
        \x20       let UndeclaredWrite { owner } = self;\n\
        \x20       write!(f, \"#{owner}\")\n\
        \x20   }\n\
        }\n";
    let run = run_with(
        RES_RI,
        &[(DECL, CLEAN_DECL), (DEFS, DEFINITIONS)],
        None,
        vec![],
    );
    assert!(highs(&run.findings).is_empty(), "{:#?}", run.findings);
    assert_eq!(run.stats.declarations, 1);
}

/// A second declaration of one (producer, structure) pair reds at its own
/// header, citing the first; two producers of one structure read clean.
#[test]
fn a_second_declaration_of_a_producer_and_structure_is_declaration_duplicated() {
    const SECOND: &str = "crates/demo/src/second.rs";
    let run = run_with(
        RES_RI,
        &[(DECL, CLEAN_DECL), (SECOND, CLEAN_DECL)],
        None,
        vec![],
    );
    let duplicated = of_kind(&run.findings, PvacKind::DeclarationDuplicated);
    assert_eq!(duplicated.len(), 1, "{:#?}", run.findings);
    assert_eq!(highs(&run.findings).len(), 1, "{:#?}", run.findings);
    assert_eq!(duplicated[0].subject(), &Subject::Path(SECOND.to_string()));
    assert_eq!(duplicated[0].line(), Some(HEADER));
    assert!(
        duplicated[0].evidence().contains(&EvidenceRef::FileLine {
            path: DECL.to_string(),
            line: HEADER,
            symbol: Some("Res".to_string()),
        }),
        "the duplicate cites the first: {duplicated:#?}"
    );

    let other_producer = edited(CLEAN_DECL, "demo::produce", "demo::other_produce");
    let run = run_with(
        RES_RI,
        &[(DECL, CLEAN_DECL), (SECOND, &other_producer)],
        None,
        vec![],
    );
    assert!(
        highs(&run.findings).is_empty(),
        "C1′-4: {:#?}",
        run.findings
    );
    assert_eq!(run.stats.declarations, 2);
    assert_eq!(run.stats.producers, 2);
    assert_eq!(run.stats.structures, 1);
}

/// A stdlib file that does not parse is `input-unreadable`, while an
/// `@optimized` the stdlib reader cannot read (PDROP's problem) is no PVAC
/// finding.
#[test]
fn an_unparsed_stdlib_file_is_input_unreadable_and_an_unread_annotation_is_not() {
    const BROKEN: &str = "crates/reify-compiler/stdlib/broken.ri";
    let stdlib =
        format!("{RES_RI}\n@optimized(\"x\")\nstructure def Odd {{\n    param o : Int = 1\n}}\n");
    let run = run_with(
        &stdlib,
        &[
            (DECL, CLEAN_DECL),
            (BROKEN, "structure def Broken {\n    param a : = \n"),
        ],
        None,
        vec![],
    );
    let highs = highs(&run.findings);
    assert_eq!(highs.len(), 1, "{:#?}", run.findings);
    assert_eq!(highs[0].kind(), Kind::PVac(PvacKind::InputUnreadable));
    assert_eq!(highs[0].subject(), &Subject::Path(BROKEN.to_string()));
    assert!(highs[0].detail().contains(BROKEN), "{highs:#?}");
}

/// Declarations in an integration test, in this crate's own sources, or in
/// a `#[cfg(test)]` module are not read.
#[test]
fn test_only_and_self_crate_declarations_are_not_read() {
    let broken = edited(CLEAN_DECL, "        \"a\",\n", "");
    let in_test_module =
        format!("pub fn production() {{}}\n\n#[cfg(test)]\nmod tests {{\n{broken}\n}}\n");
    let run = run_with(
        RES_RI,
        &[
            (DECL, CLEAN_DECL),
            ("crates/demo/tests/x.rs", &broken),
            ("crates/reify-audit/src/fixture.rs", &broken),
            ("crates/demo/src/other.rs", &in_test_module),
        ],
        None,
        vec![],
    );
    assert!(highs(&run.findings).is_empty(), "{:#?}", run.findings);
    assert_eq!(run.stats.declarations, 1);
}
