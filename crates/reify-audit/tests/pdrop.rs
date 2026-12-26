//! Behaviour tests for PDROP, the INV-PD-1 param-drop gate, driven only
//! through the public `reify_audit::pdrop::check` entry point.
//!
//! User-observable signal:
//!   `cargo test -p reify-audit --test pdrop`
//!
//! Each case builds a [`RepoFixture`] over a tempdir: the stdlib `.ri` files
//! the census reads, the C1 declarations the structural lane reads, and the
//! tracked listing `check` is handed. Without a status source the
//! owner-liveness lane does not run and `check` reports [`DbUse::NotRead`];
//! the owner-lane cases at the end supply one, with the task corpus, through
//! `tests/common/task_store.rs`.

mod common;

use common::task_store;
use reify_audit::kind::{Kind, PdropKind};
use reify_audit::task_rows::{DbUse, StatusSource};
use reify_audit::test_support::RepoFixture;
use reify_audit::{EvidenceRef, Finding, Pattern, Severity, Subject, TaskMetadata};
use reify_audit::{pdrop, pdrop_baseline};
use tempfile::TempDir;

const STDLIB_OPTS: &str = "crates/reify-compiler/stdlib/opts.ri";
const LEDGER: &str = "crates/reify-audit/pdrop-baseline.txt";
const DECL: &str = "crates/demo/src/decl.rs";

/// A stdlib file with one structure and one `@optimized` target.
const OPTS_RI: &str = "structure def Opts {\n\
    \x20   param a : Int = 1\n\
    \x20   param b : Int = 2\n\
    \x20   param c : Int = 3\n\
    }\n\
    \n\
    @optimized(\"solver::demo\")\n\
    pub fn solve_demo(options : Opts = Opts()) -> Int { 0 }\n";

/// The structural lane's stdlib: `Opts` (a, b, c) at line 1, `Other` (x, y)
/// at line 7, and the `solver::demo` target.
const DEMO_RI: &str = "structure def Opts {\n\
    \x20   param a : Int = 1\n\
    \x20   param b : Int = 2\n\
    \x20   param c : Int = 3\n\
    }\n\
    \n\
    structure def Other {\n\
    \x20   param x : Int = 1\n\
    \x20   param y : Int = 2\n\
    }\n\
    \n\
    @optimized(\"solver::demo\")\n\
    pub fn solve_demo(options : Opts = Opts()) -> Int { 0 }\n";

/// The CLEAN declarations of `solver::demo`, one per consumed structure:
/// `Opts` (a, b honored; c ignored, owned by #1) with its header at line 4,
/// and `Other` (x, y honored) with its header at line 18.
const CLEAN_DECL: &str = r#"use reify_ir::honored_set::{HonoredSetDeclaration, IgnoredParam};

#[rustfmt::skip]
pub(crate) const DEMO_OPTS_HONORED_SET: HonoredSetDeclaration = HonoredSetDeclaration {
    trampoline: "solver::demo",
    structure: "Opts",
    honored: &[
        "a",
        "b",
    ],
    ignored: &[
        IgnoredParam { param: "c", owner: 1 },
    ],
    not_applicable: &[],
};

#[rustfmt::skip]
pub(crate) const DEMO_OTHER_HONORED_SET: HonoredSetDeclaration = HonoredSetDeclaration {
    trampoline: "solver::demo",
    structure: "Other",
    honored: &[
        "x",
        "y",
    ],
    ignored: &[],
    not_applicable: &[],
};
"#;

/// The `Opts` declaration's header line in [`CLEAN_DECL`].
const OPTS_HEADER: usize = 4;
/// The `Other` declaration's header line in [`CLEAN_DECL`].
const OTHER_HEADER: usize = 18;

/// The findings of `kind`.
fn of_kind(findings: &[Finding], kind: PdropKind) -> Vec<&Finding> {
    findings
        .iter()
        .filter(|f| f.kind() == Kind::PDrop(kind))
        .collect()
}

/// Every finding is a PDROP finding.
fn assert_all_pdrop(findings: &[Finding]) {
    for finding in findings {
        assert_eq!(finding.pattern(), Pattern::PDrop, "{finding:?}");
    }
}

#[test]
fn a_stdlib_file_with_a_syntax_error_is_input_unreadable() {
    let tmp = TempDir::new().expect("tempdir");
    let mut fixture = RepoFixture::new(tmp.path());
    fixture.write(STDLIB_OPTS, OPTS_RI).write(
        "crates/reify-compiler/stdlib/broken.ri",
        "structure def Broken {\n    param a : = \n",
    );

    let (findings, db_use) = fixture.run(pdrop::check);

    assert_all_pdrop(&findings);
    assert_eq!(db_use, DbUse::NotRead);
    let unreadable = of_kind(&findings, PdropKind::InputUnreadable);
    assert_eq!(unreadable.len(), 1, "{findings:#?}");
    assert_eq!(unreadable[0].severity(), Severity::High);
    assert_eq!(
        unreadable[0].subject(),
        &Subject::Path("crates/reify-compiler/stdlib/broken.ri".to_string())
    );
}

#[test]
fn a_tracked_but_absent_stdlib_file_is_input_unreadable() {
    let tmp = TempDir::new().expect("tempdir");
    let mut fixture = RepoFixture::new(tmp.path());
    fixture
        .write(STDLIB_OPTS, OPTS_RI)
        .track_only("crates/reify-compiler/stdlib/gone.ri");

    let (findings, db_use) = fixture.run(pdrop::check);

    assert_all_pdrop(&findings);
    assert_eq!(db_use, DbUse::NotRead);
    let unreadable = of_kind(&findings, PdropKind::InputUnreadable);
    assert_eq!(unreadable.len(), 1, "{findings:#?}");
    assert_eq!(unreadable[0].severity(), Severity::High);
    assert_eq!(
        unreadable[0].subject(),
        &Subject::Path("crates/reify-compiler/stdlib/gone.ri".to_string())
    );
}

/// An `@optimized` the census cannot take a target from is never a silent
/// skip: it is `input-unreadable` naming its line, and the ledger generator
/// refuses over it, since its trampoline would otherwise lose its row.
#[test]
fn an_optimized_annotation_naming_no_readable_target_is_input_unreadable() {
    let stdlib = format!(
        "{DEMO_RI}\n@optimized(OTHER)\npub fn solve_other(options : Opts = Opts()) -> Int {{ 1 }}\n"
    );
    let tmp = TempDir::new().expect("tempdir");
    let mut fixture = RepoFixture::new(tmp.path());
    fixture.write(STDLIB_OPTS, &stdlib).write(DECL, CLEAN_DECL);

    let (findings, _) = fixture.run(pdrop::check);

    assert_all_pdrop(&findings);
    assert_eq!(findings.len(), 1, "{findings:#?}");
    let unreadable = &findings[0];
    assert_eq!(unreadable.kind(), Kind::PDrop(PdropKind::InputUnreadable));
    assert_eq!(unreadable.severity(), Severity::High);
    assert_eq!(
        unreadable.subject(),
        &Subject::Path(STDLIB_OPTS.to_string())
    );
    assert!(
        unreadable.detail().contains("line 15"),
        "the detail names the annotation's line: {:?}",
        unreadable.detail()
    );
    let refusal = fixture
        .run(pdrop::baseline_ledger)
        .expect_err("the ledger cannot be settled over an unread annotation");
    assert!(refusal.to_string().contains("line 15"), "{refusal}");
}

#[test]
fn a_stdlib_with_no_optimized_target_is_census_empty() {
    let tmp = TempDir::new().expect("tempdir");
    let mut fixture = RepoFixture::new(tmp.path());
    fixture
        .write(
            STDLIB_OPTS,
            "structure def Opts {\n    param a : Int = 1\n}\n\npub fn plain(a : Int) -> Int { a }\n",
        )
        .write(DECL, CLEAN_DECL);

    let (findings, db_use) = fixture.run(pdrop::check);

    assert_all_pdrop(&findings);
    assert_eq!(db_use, DbUse::NotRead);
    let empty = of_kind(&findings, PdropKind::CensusEmpty);
    assert_eq!(empty.len(), 1, "{findings:#?}");
    assert_eq!(empty[0].severity(), Severity::High);
    assert_eq!(empty[0].subject(), &Subject::Path(LEDGER.to_string()));
    assert!(
        empty[0].detail().contains("@optimized"),
        "the census-empty detail must name the stdlib targets it found none of: {:?}",
        empty[0].detail()
    );
}

// ---------------------------------------------------------------------------
// The structural lane: contract C4 (a), (b) and (d).
// ---------------------------------------------------------------------------

/// `base` with `from` replaced by `to`; `from` must occur in it exactly once.
fn edited(base: &str, from: &str, to: &str) -> String {
    assert_eq!(
        base.matches(from).count(),
        1,
        "the fixture edit {from:?} must match exactly once"
    );
    base.replacen(from, to, 1)
}

/// PDROP over `stdlib` (as the one stdlib file) and `decl` (as [`DECL`]).
fn run_structural(stdlib: &str, decl: &str) -> Vec<Finding> {
    let tmp = TempDir::new().expect("tempdir");
    let mut fixture = RepoFixture::new(tmp.path());
    fixture.write(STDLIB_OPTS, stdlib).write(DECL, decl);
    let (findings, db_use) = fixture.run(pdrop::check);
    assert_all_pdrop(&findings);
    assert_eq!(db_use, DbUse::NotRead);
    findings
}

/// The one finding of `findings`, which must be of `kind`, High, at line
/// `line` of `path`, with a detail naming every one of `named`.
fn assert_only(findings: &[Finding], kind: PdropKind, path: &str, line: usize, named: &[&str]) {
    assert_eq!(findings.len(), 1, "exactly one finding: {findings:#?}");
    let finding = &findings[0];
    assert_eq!(finding.kind(), Kind::PDrop(kind), "{finding:#?}");
    assert_eq!(finding.severity(), Severity::High, "{finding:#?}");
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

#[test]
fn clean_declarations_partitioning_every_structure_report_nothing() {
    let findings = run_structural(DEMO_RI, CLEAN_DECL);
    assert!(findings.is_empty(), "{findings:#?}");
}

/// The two declarations of one trampoline are checked independently: the
/// clean `Opts` one does not cover `Other`'s missing `y`.
#[test]
fn a_structure_param_missing_from_its_own_declaration_is_param_in_no_set() {
    let decl = edited(
        CLEAN_DECL,
        "        \"x\",\n        \"y\",\n",
        "        \"x\",\n",
    );
    let findings = run_structural(DEMO_RI, &decl);
    assert_only(
        &findings,
        PdropKind::ParamInNoSet,
        DECL,
        OTHER_HEADER,
        &["solver::demo", "Other.y"],
    );
}

/// B5: a param added to the structure and to no set reds at the
/// declaration's header, with the structure def as evidence.
#[test]
fn b5_a_param_added_to_the_structure_is_param_in_no_set() {
    let stdlib = edited(
        DEMO_RI,
        "    param c : Int = 3\n",
        "    param c : Int = 3\n    param d : Int = 4\n",
    );
    let findings = run_structural(&stdlib, CLEAN_DECL);
    assert_only(
        &findings,
        PdropKind::ParamInNoSet,
        DECL,
        OPTS_HEADER,
        &["solver::demo", "Opts.d"],
    );
    assert!(
        findings[0].evidence().contains(&EvidenceRef::FileLine {
            path: STDLIB_OPTS.to_string(),
            line: 1,
            symbol: Some("Opts".to_string()),
        }),
        "a param-in-no-set finding cites the structure def: {:#?}",
        findings[0].evidence()
    );
}

/// B7: a param deleted from the structure but still honored reds at its
/// entry's line.
#[test]
fn b7_a_declared_param_the_structure_lost_is_param_not_on_structure() {
    let stdlib = edited(DEMO_RI, "    param b : Int = 2\n", "");
    let findings = run_structural(&stdlib, CLEAN_DECL);
    assert_only(
        &findings,
        PdropKind::ParamNotOnStructure,
        DECL,
        OPTS_HEADER + 5,
        &["solver::demo", "Opts.b"],
    );
}

/// (d): a param in two sets reds, naming both sets.
#[test]
fn a_param_in_two_sets_is_sets_overlap() {
    let decl = edited(
        CLEAN_DECL,
        "    not_applicable: &[],\n};\n\n#[rustfmt::skip]\n",
        "    not_applicable: &[\n        \
         InapplicableParam { param: \"a\", reason: \"r\" },\n    ],\n};\n\n#[rustfmt::skip]\n",
    );
    let findings = run_structural(DEMO_RI, &decl);
    assert_only(
        &findings,
        PdropKind::SetsOverlap,
        DECL,
        OPTS_HEADER,
        &["solver::demo", "Opts.a", "honored", "not_applicable"],
    );
}

#[test]
fn a_declaration_for_a_structure_the_stdlib_lacks_is_structure_not_in_stdlib() {
    let decl = edited(CLEAN_DECL, "structure: \"Opts\"", "structure: \"Nope\"");
    let findings = run_structural(DEMO_RI, &decl);
    assert_only(
        &findings,
        PdropKind::StructureNotInStdlib,
        DECL,
        OPTS_HEADER,
        &["solver::demo", "Nope"],
    );
}

#[test]
fn a_declaration_for_a_trampoline_the_stdlib_lacks_is_trampoline_not_in_stdlib() {
    let decl = edited(
        CLEAN_DECL,
        "    trampoline: \"solver::demo\",\n    structure: \"Other\"",
        "    trampoline: \"solver::nope\",\n    structure: \"Other\"",
    );
    let findings = run_structural(DEMO_RI, &decl);
    assert_only(
        &findings,
        PdropKind::TrampolineNotInStdlib,
        DECL,
        OTHER_HEADER,
        &["solver::nope", "Other"],
    );
}

#[test]
fn a_declaration_outside_the_literal_grammar_is_declaration_unreadable() {
    let decl = edited(CLEAN_DECL, "structure: \"Opts\"", "structure: STRUCTURE");
    let findings = run_structural(DEMO_RI, &decl);
    assert_only(
        &findings,
        PdropKind::DeclarationUnreadable,
        DECL,
        OPTS_HEADER,
        &["structure", "STRUCTURE"],
    );
}

/// A second declaration of `solver::demo` for `Opts`, which honors the `c`
/// that [`CLEAN_DECL`]'s first one ignores; its header is at line 4.
const DUP_DECL: &str = r#"use reify_ir::honored_set::HonoredSetDeclaration;

#[rustfmt::skip]
pub(crate) const DEMO_OPTS_AGAIN: HonoredSetDeclaration = HonoredSetDeclaration {
    trampoline: "solver::demo",
    structure: "Opts",
    honored: &[
        "a",
        "b",
        "c",
    ],
    ignored: &[],
    not_applicable: &[],
};
"#;

/// C1 allows one declaration per structure a trampoline consumes. A copy
/// that partitions the structure cleanly on its own still reds, at its own
/// header and citing the first: two copies can disagree on which set a
/// param is in, so the debt register would disagree with the kernel.
#[test]
fn a_second_declaration_of_one_trampoline_and_structure_is_declaration_duplicated() {
    let dup = "crates/demo/src/dup.rs";
    let tmp = TempDir::new().expect("tempdir");
    let mut fixture = RepoFixture::new(tmp.path());
    fixture
        .write(STDLIB_OPTS, DEMO_RI)
        .write(DECL, CLEAN_DECL)
        .write(dup, DUP_DECL);

    let (findings, db_use) = fixture.run(pdrop::check);

    assert_all_pdrop(&findings);
    assert_eq!(db_use, DbUse::NotRead);
    assert_only(
        &findings,
        PdropKind::DeclarationDuplicated,
        dup,
        4,
        &[
            "solver::demo",
            "Opts",
            &format!("{DECL} line {OPTS_HEADER}"),
        ],
    );
    assert!(
        findings[0].evidence().contains(&EvidenceRef::FileLine {
            path: DECL.to_string(),
            line: OPTS_HEADER,
            symbol: Some("Opts".to_string()),
        }),
        "a declaration-duplicated finding cites the first declaration: {:#?}",
        findings[0].evidence()
    );
}

/// One file holding both copies reds the same way, at the second's header.
#[test]
fn a_duplicate_declaration_in_the_same_file_is_declaration_duplicated() {
    let both = format!("{CLEAN_DECL}\n{}", DUP_DECL.split_once('\n').unwrap().1);
    let second_header = CLEAN_DECL.lines().count() + 1 + 3;
    let findings = run_structural(DEMO_RI, &both);
    assert_only(
        &findings,
        PdropKind::DeclarationDuplicated,
        DECL,
        second_header,
        &[
            "solver::demo",
            "Opts",
            &format!("{DECL} line {OPTS_HEADER}"),
        ],
    );
}

/// No declaration anywhere in scope: the structural lane read nothing, so
/// it cannot report clean.
#[test]
fn a_tree_with_no_declaration_is_census_empty() {
    let tmp = TempDir::new().expect("tempdir");
    let mut fixture = RepoFixture::new(tmp.path());
    fixture
        .write(STDLIB_OPTS, DEMO_RI)
        .write(DECL, "pub fn unrelated() {}\n");

    let (findings, db_use) = fixture.run(pdrop::check);

    assert_all_pdrop(&findings);
    assert_eq!(db_use, DbUse::NotRead);
    let empty = of_kind(&findings, PdropKind::CensusEmpty);
    assert_eq!(empty.len(), 1, "{findings:#?}");
    assert_eq!(empty[0].severity(), Severity::High);
    assert_eq!(empty[0].subject(), &Subject::Path(LEDGER.to_string()));
    assert!(
        empty[0].detail().contains("HonoredSetDeclaration"),
        "the census-empty detail must name the declarations it found none of: {:?}",
        empty[0].detail()
    );
}

/// Only tracked, non-test production declarations outside the detector's own
/// crate are read: each planted one here names an unknown trampoline, and
/// none reds.
#[test]
fn test_only_self_crate_and_untracked_declarations_are_not_read() {
    let nope = edited(
        CLEAN_DECL,
        "    trampoline: \"solver::demo\",\n    structure: \"Other\"",
        "    trampoline: \"solver::nope\",\n    structure: \"Other\"",
    );
    let test_only = format!(
        "pub fn production() {{}}\n\n#[cfg(test)]\nmod tests {{\n{}\n}}\n",
        nope.lines()
            .map(|line| format!("    {line}"))
            .collect::<Vec<_>>()
            .join("\n")
    );
    let tmp = TempDir::new().expect("tempdir");
    let mut fixture = RepoFixture::new(tmp.path());
    fixture
        .write(STDLIB_OPTS, DEMO_RI)
        .write(DECL, CLEAN_DECL)
        .write("crates/demo/src/stub.rs", &test_only)
        .write("crates/reify-audit/src/pdrop_fixture.rs", &nope)
        .write_untracked("crates/demo/src/untracked.rs", &nope);

    let (findings, db_use) = fixture.run(pdrop::check);

    assert_eq!(db_use, DbUse::NotRead);
    assert!(findings.is_empty(), "{findings:#?}");
}

/// A god-file test eviction under `src/` (`foo/tests.rs`, `foo_tests.rs`,
/// `foo/tests/x.rs`), whose `#[cfg(test)]` sits on the parent's `mod` line,
/// is a test path by the crate's one rule: a fixture declaration in it is
/// not read as production, so it does not red `trampoline-not-in-stdlib`.
#[test]
fn a_declaration_in_an_evicted_test_file_under_src_is_not_read() {
    let nope = edited(
        CLEAN_DECL,
        "    trampoline: \"solver::demo\",\n    structure: \"Other\"",
        "    trampoline: \"solver::nope\",\n    structure: \"Other\"",
    );
    let tmp = TempDir::new().expect("tempdir");
    let mut fixture = RepoFixture::new(tmp.path());
    fixture
        .write(STDLIB_OPTS, DEMO_RI)
        .write(DECL, CLEAN_DECL)
        .write("crates/demo/src/foo/tests.rs", &nope)
        .write("crates/demo/src/bar_tests.rs", &nope)
        .write("crates/demo/src/baz/tests/fixtures.rs", &nope);

    let (findings, db_use) = fixture.run(pdrop::check);

    assert_eq!(db_use, DbUse::NotRead);
    assert!(findings.is_empty(), "{findings:#?}");
}

/// A declaration outside a crate's `src/` (an integration test, a bench) is
/// not production code and is not read.
#[test]
fn a_declaration_outside_a_crates_src_is_not_read() {
    let nope = edited(
        CLEAN_DECL,
        "    trampoline: \"solver::demo\",\n    structure: \"Other\"",
        "    trampoline: \"solver::nope\",\n    structure: \"Other\"",
    );
    let tmp = TempDir::new().expect("tempdir");
    let mut fixture = RepoFixture::new(tmp.path());
    fixture
        .write(STDLIB_OPTS, DEMO_RI)
        .write(DECL, CLEAN_DECL)
        .write("crates/demo/tests/decl.rs", &nope)
        .write("scripts/decl.rs", &nope);

    let (findings, _) = fixture.run(pdrop::check);

    assert!(findings.is_empty(), "{findings:#?}");
}

// ---------------------------------------------------------------------------
// The Shape-2 coverage ledger: every undeclared @optimized target is a row.
// ---------------------------------------------------------------------------

/// [`DEMO_RI`] plus a second target, `solver::other`, that no declaration
/// covers; its annotation is at line [`OTHER_TARGET_LINE`].
fn two_target_ri() -> String {
    format!(
        "{DEMO_RI}\n@optimized(\"solver::other\")\npub fn solve_other(options : Opts = Opts()) -> Int {{ 1 }}\n"
    )
}

/// The line of `@optimized("solver::other")` in [`two_target_ri`].
const OTHER_TARGET_LINE: usize = 15;

/// The committed ledger holding exactly `rows`.
fn ledger_of(rows: &[&str]) -> String {
    pdrop_baseline::render_baseline(&rows.iter().map(|r| r.to_string()).collect())
}

/// PDROP over the two-target stdlib, the CLEAN declarations, and `ledger`
/// (tracked unless `None`).
fn run_ledgered(ledger: Option<&str>) -> Vec<Finding> {
    let tmp = TempDir::new().expect("tempdir");
    let mut fixture = RepoFixture::new(tmp.path());
    fixture
        .write(STDLIB_OPTS, &two_target_ri())
        .write(DECL, CLEAN_DECL);
    if let Some(ledger) = ledger {
        fixture.write(LEDGER, ledger);
    }
    let (findings, db_use) = fixture.run(pdrop::check);
    assert_all_pdrop(&findings);
    assert_eq!(db_use, DbUse::NotRead);
    findings
}

/// The one finding, which must be a High `kind` about the ledger file, with
/// a detail holding every one of `named`.
fn assert_only_about_ledger(findings: &[Finding], kind: PdropKind, named: &[&str]) {
    assert_eq!(findings.len(), 1, "exactly one finding: {findings:#?}");
    let finding = &findings[0];
    assert_eq!(finding.kind(), Kind::PDrop(kind), "{finding:#?}");
    assert_eq!(finding.severity(), Severity::High, "{finding:#?}");
    assert_eq!(finding.subject(), &Subject::Path(LEDGER.to_string()));
    for name in named {
        assert!(
            finding.detail().contains(name),
            "the {} detail must hold {name:?}: {:?}",
            kind.token(),
            finding.detail()
        );
    }
}

#[test]
fn an_undeclared_target_missing_from_the_ledger_is_trampoline_undeclared() {
    let findings = run_ledgered(None);
    assert_only(
        &findings,
        PdropKind::TrampolineUndeclared,
        STDLIB_OPTS,
        OTHER_TARGET_LINE,
        &["solver::other", LEDGER],
    );
}

#[test]
fn an_undeclared_target_the_ledger_lists_reports_nothing() {
    let findings = run_ledgered(Some(&ledger_of(&["solver::other"])));
    assert!(findings.is_empty(), "{findings:#?}");
}

/// A row for a trampoline that has since landed its declaration must go:
/// left behind, it would let the declaration be deleted silently.
#[test]
fn a_ledger_row_for_a_declared_target_is_stale() {
    let findings = run_ledgered(Some(&ledger_of(&["solver::demo", "solver::other"])));
    assert_only_about_ledger(
        &findings,
        PdropKind::StaleBaselineEntry,
        &["solver::demo", "now declared"],
    );
}

#[test]
fn a_ledger_row_no_stdlib_target_carries_is_stale() {
    let findings = run_ledgered(Some(&ledger_of(&["solver::gone", "solver::other"])));
    assert_only_about_ledger(
        &findings,
        PdropKind::StaleBaselineEntry,
        &["solver::gone", "no stdlib target"],
    );
}

#[test]
fn a_malformed_ledger_row_is_input_unreadable() {
    let ledger = format!("{}solver:: bad\n", ledger_of(&["solver::other"]));
    let bad_line = ledger.lines().count();
    let findings = run_ledgered(Some(&ledger));
    assert_only_about_ledger(
        &findings,
        PdropKind::InputUnreadable,
        &[&format!("line {bad_line}")],
    );
}

/// An untracked ledger is inert: it absorbs no debt.
#[test]
fn an_untracked_ledger_is_inert() {
    let tmp = TempDir::new().expect("tempdir");
    let mut fixture = RepoFixture::new(tmp.path());
    fixture
        .write(STDLIB_OPTS, &two_target_ri())
        .write(DECL, CLEAN_DECL)
        .write_untracked(LEDGER, &ledger_of(&["solver::other"]));

    let (findings, _) = fixture.run(pdrop::check);

    assert_only(
        &findings,
        PdropKind::TrampolineUndeclared,
        STDLIB_OPTS,
        OTHER_TARGET_LINE,
        &["solver::other"],
    );
}

/// `baseline_ledger`, which the generator writes, is the derivation `check`
/// settles: its new debt is what `check` reports undeclared, and its stale
/// rows are what `check` reports stale.
#[test]
fn baseline_ledger_agrees_with_what_check_reports() {
    let tmp = TempDir::new().expect("tempdir");
    let mut fixture = RepoFixture::new(tmp.path());
    fixture
        .write(STDLIB_OPTS, &two_target_ri())
        .write(DECL, CLEAN_DECL)
        .write(LEDGER, &ledger_of(&["solver::demo", "solver::gone"]));

    let ledger = fixture
        .run(pdrop::baseline_ledger)
        .unwrap_or_else(|e| panic!("the fixture's inputs read cleanly: {e}"));
    let (findings, _) = fixture.run(pdrop::check);

    assert_eq!(
        ledger.new_debt(),
        ["solver::other".to_string()].into_iter().collect()
    );
    assert_eq!(
        ledger.stale(),
        ["solver::demo".to_string(), "solver::gone".to_string()]
            .into_iter()
            .collect()
    );
    let undeclared: Vec<Option<&str>> = of_kind(&findings, PdropKind::TrampolineUndeclared)
        .iter()
        .map(|f| match f.evidence().first() {
            Some(EvidenceRef::FileLine { symbol, .. }) => symbol.as_deref(),
            _ => None,
        })
        .collect();
    assert_eq!(undeclared, [Some("solver::other")], "{findings:#?}");
    let stale = of_kind(&findings, PdropKind::StaleBaselineEntry);
    assert_eq!(stale.len(), ledger.stale().len(), "{findings:#?}");
    for row in ledger.stale() {
        let quoted = format!("`{row}`");
        assert_eq!(
            stale
                .iter()
                .filter(|f| f.detail().contains(&quoted))
                .count(),
            1,
            "exactly one stale finding names {quoted}: {findings:#?}"
        );
    }
    assert_eq!(findings.len(), 3, "{findings:#?}");
}

// ---------------------------------------------------------------------------
// The owner-liveness lane: contract C4 (c), with a parked owner dead (D6).
// ---------------------------------------------------------------------------

/// The line of `IgnoredParam { param: "c", owner: 1 }` in [`CLEAN_DECL`].
const C_ENTRY_LINE: usize = OPTS_HEADER + 8;

/// PDROP over `stdlib` and the CLEAN declarations (whose `Opts.c` is
/// ignored, owned by #1), with `statuses` as the run's status source and
/// `tasks` as its corpus.
fn run_owner(
    stdlib: &str,
    statuses: StatusSource,
    tasks: Vec<TaskMetadata>,
) -> (Vec<Finding>, DbUse) {
    let tmp = TempDir::new().expect("tempdir");
    let mut fixture = RepoFixture::new(tmp.path());
    fixture.write(STDLIB_OPTS, stdlib).write(DECL, CLEAN_DECL);
    let ctx = fixture
        .context()
        .with_status_source(statuses)
        .with_tasks(task_store::corpus(tasks));
    let (findings, db_use) = pdrop::check(&ctx, &fixture.listing());
    assert_all_pdrop(&findings);
    (findings, db_use)
}

/// B6: an owner cancelled after the declaration named it.
#[test]
fn b6_a_cancelled_owner_is_owner_terminal() {
    let (findings, db_use) = run_owner(
        DEMO_RI,
        task_store::open(&[("1", "cancelled")]),
        vec![task_store::task("1", "cancelled")],
    );
    assert_eq!(db_use, DbUse::Read);
    assert_only(
        &findings,
        PdropKind::OwnerTerminal,
        DECL,
        C_ENTRY_LINE,
        &["solver::demo", "Opts.c", "#1", "status=cancelled"],
    );
}

#[test]
fn a_done_owner_is_owner_terminal() {
    let (findings, db_use) = run_owner(
        DEMO_RI,
        task_store::open(&[("1", "done")]),
        vec![task_store::task("1", "done")],
    );
    assert_eq!(db_use, DbUse::Read);
    assert_only(
        &findings,
        PdropKind::OwnerTerminal,
        DECL,
        C_ENTRY_LINE,
        &["Opts.c", "#1", "status=done"],
    );
}

/// D6 consequence 2: a non-terminal owner marked `do_not_complete` is
/// parked, not promised, so the param it owns has no live owner. High, not
/// Medium.
#[test]
fn a_parked_owner_is_owner_parked_and_high() {
    let (findings, db_use) = run_owner(
        DEMO_RI,
        task_store::open(&[("1", "pending")]),
        vec![task_store::parked_task("1", "pending")],
    );
    assert_eq!(db_use, DbUse::Read);
    assert_only(
        &findings,
        PdropKind::OwnerParked,
        DECL,
        C_ENTRY_LINE,
        &["Opts.c", "#1", "status=pending", "do_not_complete"],
    );
}

/// A terminal status outranks the parked flag.
#[test]
fn a_done_and_parked_owner_is_owner_terminal() {
    let (findings, _) = run_owner(
        DEMO_RI,
        task_store::open(&[("1", "done")]),
        vec![task_store::parked_task("1", "done")],
    );
    assert_only(
        &findings,
        PdropKind::OwnerTerminal,
        DECL,
        C_ENTRY_LINE,
        &["Opts.c", "#1", "status=done"],
    );
}

#[test]
fn an_owner_the_census_lacks_is_owner_absent() {
    let (findings, db_use) = run_owner(DEMO_RI, task_store::open(&[("2", "pending")]), vec![]);
    assert_eq!(db_use, DbUse::Read);
    assert_only(
        &findings,
        PdropKind::OwnerAbsent,
        DECL,
        C_ENTRY_LINE,
        &["solver::demo", "Opts.c", "#1"],
    );
}

/// A live owner: the entry is the param allowlist, one Low per entry.
#[test]
fn a_live_owner_is_one_low_allowlist_entry() {
    let (findings, db_use) = run_owner(
        DEMO_RI,
        task_store::open(&[("1", "pending")]),
        vec![task_store::task("1", "pending")],
    );
    assert_eq!(db_use, DbUse::Read);
    assert_eq!(findings.len(), 1, "{findings:#?}");
    let entry = &findings[0];
    assert_eq!(entry.kind(), Kind::PDrop(PdropKind::AllowlistEntry));
    assert_eq!(entry.severity(), Severity::Low);
    assert_eq!(entry.subject(), &Subject::Path(DECL.to_string()));
    assert_eq!(entry.line(), Some(C_ENTRY_LINE));
    for name in ["solver::demo", "Opts.c", "#1", "status=pending"] {
        assert!(
            entry.detail().contains(name),
            "{name:?}: {:?}",
            entry.detail()
        );
    }
}

/// An owner status outside the Taskmaster spellings is not terminal, so with
/// no parked flag the owner is live: one Low allowlist entry that quotes the
/// raw text it saw. The run's unknown-status line is what makes the
/// spelling loud; the owner lane never reads it as dead.
#[test]
fn an_unrecognised_owner_status_is_one_low_allowlist_entry_quoting_it() {
    let (findings, db_use) = run_owner(
        DEMO_RI,
        task_store::open(&[("1", "in_progress")]),
        vec![task_store::task("1", "in_progress")],
    );
    assert_eq!(db_use, DbUse::Read);
    assert_eq!(findings.len(), 1, "{findings:#?}");
    let entry = &findings[0];
    assert_eq!(entry.kind(), Kind::PDrop(PdropKind::AllowlistEntry));
    assert_eq!(entry.severity(), Severity::Low);
    assert_eq!(entry.subject(), &Subject::Path(DECL.to_string()));
    assert_eq!(entry.line(), Some(C_ENTRY_LINE));
    for name in ["solver::demo", "Opts.c", "#1", "status=in_progress"] {
        assert!(
            entry.detail().contains(name),
            "{name:?}: {:?}",
            entry.detail()
        );
    }
}

/// With no status census the owner lane is skipped, never guessed: it emits
/// nothing and reports NotRead, so the dispatcher prints its breadcrumb,
/// while the structural lane still reports.
#[test]
fn without_statuses_the_owner_lane_emits_nothing_and_the_structural_lane_still_runs() {
    let stdlib = edited(
        DEMO_RI,
        "    param c : Int = 3\n",
        "    param c : Int = 3\n    param d : Int = 4\n",
    );
    let (findings, db_use) = run_owner(
        &stdlib,
        StatusSource::Unavailable {
            cause: "the test supplies none".to_string(),
        },
        vec![task_store::task("1", "cancelled")],
    );
    assert_eq!(db_use, DbUse::NotRead);
    assert_only(
        &findings,
        PdropKind::ParamInNoSet,
        DECL,
        OPTS_HEADER,
        &["Opts.d"],
    );
}
