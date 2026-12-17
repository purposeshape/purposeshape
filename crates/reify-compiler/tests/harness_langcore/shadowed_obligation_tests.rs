//! The obligation-aware conformance diagnostic, observed through the compile
//! `reify check` runs: PRD `docs/prds/v0_6/enum-shadow-coherence.md` §5 C2/C3
//! and §6 rows 1-4, 6 and 9.
//!
//! A module-local `enum N` shadows a prelude `structure def N`, so a prelude
//! trait's member typed by structure `N` cannot be met without renaming the
//! enum. Conformance must report exactly one `ShadowedNameTraitObligation`
//! Error per (structure, member), naming the trait, the member, the declaring
//! module and the remedy, and never the generic `TypeMismatchForTraitMember`
//! beside it (C2, row 9), whether the member is written out or omitted (D3).
//! The controls pin C3: shadowing alone and the renamed enum stay clean, and a
//! `sub` obligation is not a collision. A generic local enum shadows like a
//! plain one (ruling esc-6955-5), so the same Error fires for it.
//!
//! The fixtures and the std-backed sources compile through
//! `reify_test_support::strict_compile`, the NS-V1 compile `reify check` runs,
//! so zero Errors here means exit 0 there (INV-SF-2). The sources that need a
//! user library compile against it as their prelude.

use std::collections::BTreeSet;
use std::path::Path;

use reify_compiler::CompiledModule;
use reify_core::{Diagnostic, DiagnosticCode, Severity, Type};
use reify_test_support::strict_compile::compile_entry_source;
use reify_test_support::{compile_source_named, compile_source_with_prelude};

use crate::cell_type_lookup::member_cell_type;

const REDECLARED: &str =
    include_str!("../../../../tests/prd-gate/fixtures/shadow_oblig_redeclared.ri");
const REQUIRED: &str = include_str!("../../../../tests/prd-gate/fixtures/shadow_oblig_required.ri");
const OMITTED: &str = include_str!("../../../../tests/prd-gate/fixtures/shadow_oblig_omitted.ri");

/// `source` compiled as the entry file `<stem>.ri`, the way `reify check`
/// compiles it.
fn strict(stem: &str, source: &str) -> CompiledModule {
    compile_entry_source(Path::new(&format!("{stem}.ri")), source)
        .unwrap_or_else(|errors| panic!("{stem}.ri must parse; got {errors:?}"))
        .into_entry()
}

fn errors(diagnostics: &[Diagnostic]) -> Vec<&Diagnostic> {
    diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect()
}

fn with_code(diagnostics: &[Diagnostic], code: DiagnosticCode) -> Vec<&Diagnostic> {
    diagnostics
        .iter()
        .filter(|d| d.code == Some(code))
        .collect()
}

fn obligation_errors(diagnostics: &[Diagnostic]) -> Vec<&Diagnostic> {
    with_code(diagnostics, DiagnosticCode::ShadowedNameTraitObligation)
}

/// The module's single Error, which must be the obligation Error; a panic
/// naming every Error otherwise.
fn only_error_is_obligation(module: &CompiledModule) -> &Diagnostic {
    let errors = errors(&module.diagnostics);
    assert_eq!(
        errors.len(),
        1,
        "exactly one Error expected; got: {errors:?}"
    );
    assert_eq!(
        errors[0].code,
        Some(DiagnosticCode::ShadowedNameTraitObligation),
        "the one Error must be the obligation Error; got: {:?}",
        errors[0]
    );
    errors[0]
}

/// The module's single diagnostic carrying the obligation code; a panic
/// naming every diagnostic otherwise. Other Errors may sit beside it, unlike
/// [`only_error_is_obligation`].
fn single_obligation_diagnostic(module: &CompiledModule) -> &Diagnostic {
    let obligations = obligation_errors(&module.diagnostics);
    assert_eq!(
        obligations.len(),
        1,
        "exactly one obligation Error expected; got: {:?}",
        module.diagnostics
    );
    obligations[0]
}

/// The module's single Error is the obligation Error, of the shared shape
/// [`assert_obligation_error_shape`] checks.
fn assert_obligation_shape(module: &CompiledModule, source: &str, words: &[&str], enum_decl: &str) {
    assert_obligation_error_shape(
        module,
        only_error_is_obligation(module),
        source,
        words,
        enum_decl,
    );
}

/// The obligation Error's shared shape: its message names every word in
/// `words`, never prints the two bare types against each other (D5), and its
/// second label marks the local `enum_decl` in `source`. No generic mismatch
/// co-fires (row 9).
fn assert_obligation_error_shape(
    module: &CompiledModule,
    error: &Diagnostic,
    source: &str,
    words: &[&str],
    enum_decl: &str,
) {
    for word in words {
        assert!(
            error.message.contains(word),
            "the obligation Error must name {word}; got: {}",
            error.message
        );
    }
    for forbidden in ["Enum(", "expected Appearance, got"] {
        assert!(
            !error.message.contains(forbidden),
            "the obligation Error must not print the bare types ({forbidden}); got: {}",
            error.message
        );
    }
    assert_eq!(
        error.labels.len(),
        2,
        "primary label at the conformer, secondary at the enum; got: {:?}",
        error.labels
    );
    let secondary = &error.labels[1].span;
    let marked = &source[secondary.start as usize..secondary.end as usize];
    assert!(
        marked.starts_with(enum_decl),
        "the secondary label must mark `{enum_decl}`; it marks {marked:?}"
    );
    let mismatches = with_code(
        &module.diagnostics,
        DiagnosticCode::TypeMismatchForTraitMember,
    );
    assert!(
        mismatches.is_empty(),
        "the generic mismatch must not co-fire; got: {mismatches:?}"
    );
}

/// Row 1: a REDECLARED defaulted obligation (the collision loop).
#[test]
fn redeclared_defaulted_obligation_emits_one_obligation_error() {
    let module = strict("shadow_oblig_redeclared", REDECLARED);
    assert_obligation_shape(
        &module,
        REDECLARED,
        &[
            "'Visual'",
            "'appearance'",
            "'Appearance'",
            "'std.materials.appearance'",
            "rename",
        ],
        "enum Appearance",
    );
}

/// Row 3: a REQUIRED obligation (the requirements loop).
#[test]
fn required_obligation_emits_one_obligation_error() {
    let module = strict("shadow_oblig_required", REQUIRED);
    assert_obligation_shape(
        &module,
        REQUIRED,
        &[
            "'Input'",
            "'provenance'",
            "'Provenance'",
            "'std.io'",
            "rename",
        ],
        "enum Provenance",
    );
}

/// Row 4 (C3): shadowing with no obligated conformance is clean, and the enum
/// wins the declared-type position.
#[test]
fn shadowing_without_obligated_conformance_is_clean_and_lowers_enum() {
    const SOURCE: &str = r#"module shadow_no_oblig

import std.materials.appearance

enum Appearance { Matte, Glossy }

structure def W {
    param x : Appearance = Appearance.Matte
}
"#;
    let module = strict("shadow_no_oblig", SOURCE);
    let errors = errors(&module.diagnostics);
    assert!(errors.is_empty(), "no Error expected; got: {errors:?}");
    let x = member_cell_type(&module, "W", "x");
    assert_eq!(
        x,
        Type::Enum("Appearance".to_string()),
        "the local enum must win `param x : Appearance`; got {x:?}"
    );
}

/// Row 6: renaming the local enum, the documented remedy, conforms cleanly.
/// The new name must not be one std.materials.appearance declares itself
/// (it has `enum Finish`), or the same-kind stdlib shadow lint fires instead.
#[test]
fn renamed_enum_conforms_cleanly() {
    const SOURCE: &str = r#"module renamed_enum

import std.materials.appearance

enum Sheen { Matte, Glossy }

structure def Widget : Visual {
    param sheen : Sheen = Sheen.Matte
}
"#;
    let module = strict("renamed_enum", SOURCE);
    let errors = errors(&module.diagnostics);
    assert!(errors.is_empty(), "no Error expected; got: {errors:?}");
}

/// OQ#2: a `sub` requirement compares structure NAMES and `Mount()` is ctor
/// position, which still reaches the library structure (D7), so a shadowed
/// name does not make a sub obligation unsatisfiable: the conformer compiles
/// with no Error at all, which also keeps the code-filtered check from passing
/// on a fixture that stopped reaching conformance.
#[test]
fn sub_obligation_is_not_an_obligation_collision() {
    const LIB: &str = r#"pub structure def Mount {
    param d : Real = 1.0
}

pub trait HasMount {
    sub m = Mount()
}
"#;
    const CONSUMER: &str = r#"enum Mount { A }

structure def S : HasMount {
    sub m = Mount()
}
"#;
    let lib = compile_source_named(LIB, "parts_lib");
    let module = compile_source_with_prelude(CONSUMER, &[lib]);
    let errors = errors(&module.diagnostics);
    assert!(
        errors.is_empty(),
        "the sub requirement must be met with no Error; got: {errors:?}"
    );
    let obligations = obligation_errors(&module.diagnostics);
    assert!(
        obligations.is_empty(),
        "a sub obligation is not an obligation collision; got: {obligations:?}"
    );
}

// ── Omitted members (R2, D3) ─────────────────────────────────────────────────

/// Row 2 (D3): an OMITTED defaulted obligation draws the same Error as the
/// redeclared one. Writing the member out and omitting it must agree.
#[test]
fn omitted_defaulted_obligation_emits_the_same_error_as_redeclared() {
    let omitted = strict("shadow_oblig_omitted", OMITTED);
    assert_obligation_shape(
        &omitted,
        OMITTED,
        &["'Visual'", "'appearance'", "'std.materials.appearance'"],
        "enum Appearance",
    );
    let redeclared = strict("shadow_oblig_redeclared", REDECLARED);
    assert_eq!(
        only_error_is_obligation(&omitted).message,
        only_error_is_obligation(&redeclared).message,
        "omitting the member and writing it out must draw the same Error"
    );
}

/// An omitted REQUIRED obligation draws the obligation Error, not
/// `MissingRequiredMember`: the member cannot be written without renaming the
/// enum, so "missing" would send the user toward this Error anyway.
#[test]
fn omitted_required_obligation_emits_the_obligation_error_not_missing_member() {
    const SOURCE: &str = r#"module shadow_missing

import std.io

enum Provenance { Internal, Vendor }

structure def ImportedBlock : Input {
    param source : String = "vendor.step"
}
"#;
    let module = strict("shadow_missing", SOURCE);
    let error = only_error_is_obligation(&module);
    for word in ["'Input'", "'provenance'"] {
        assert!(
            error.message.contains(word),
            "the obligation Error must name {word}; got: {}",
            error.message
        );
    }
    let missing = with_code(&module.diagnostics, DiagnosticCode::MissingRequiredMember);
    assert!(
        missing.is_empty(),
        "the missing-member Error must not fire; got: {missing:?}"
    );
}

/// A library whose `NeedsFinish` requires a `Finish` that `GivesFinish`
/// defaults, so a conformer to both may omit `finish`.
const FINISH_LIB: &str = r#"pub structure def Finish {
    param g : Real = 0.5
}

pub trait NeedsFinish {
    param finish : Finish
}

pub trait GivesFinish {
    param finish : Finish = Finish()
}
"#;

/// A conformer to both `FINISH_LIB` traits that omits `finish`, in a module
/// that declares `enum <local_enum> { Matte }`.
fn finish_consumer(local_enum: &str) -> CompiledModule {
    let lib = compile_source_named(FINISH_LIB, "parts_lib");
    let consumer = format!(
        "enum {local_enum} {{ Matte }}\n\n\
         structure def S : NeedsFinish + GivesFinish {{\n    param w : Real = 1.0\n}}\n"
    );
    compile_source_with_prelude(&consumer, &[lib])
}

/// A requirement met by ANOTHER trait's same-kind default (the requirements
/// loop's `available_defaults` path) is still an obligation the shadow makes
/// unwritable, so it draws the obligation Error instead of passing silently.
#[test]
fn requirement_filled_by_another_traits_default_emits_the_obligation_error() {
    let module = finish_consumer("Finish");
    let obligations = obligation_errors(&module.diagnostics);
    assert_eq!(
        obligations.len(),
        1,
        "exactly one obligation Error expected; got: {:?}",
        module.diagnostics
    );
    for word in ["'NeedsFinish'", "'finish'", "'parts_lib'"] {
        assert!(
            obligations[0].message.contains(word),
            "the obligation Error must name {word}; got: {}",
            obligations[0].message
        );
    }
    let mismatches = with_code(
        &module.diagnostics,
        DiagnosticCode::TypeMismatchForTraitMember,
    );
    assert!(
        mismatches.is_empty(),
        "the generic mismatch must not co-fire; got: {mismatches:?}"
    );
}

/// Control for the test above: the same consumer with the enum renamed has no
/// Error, so that Error is the shadow's and not the fixture's.
#[test]
fn requirement_filled_by_another_traits_default_is_clean_without_the_shadow() {
    let module = finish_consumer("Gloss");
    let errors = errors(&module.diagnostics);
    assert!(errors.is_empty(), "no Error expected; got: {errors:?}");
}

// ── Generic shadowing enums (ruling esc-6955-5) ──────────────────────────────

/// A module `<stem>` importing std.materials.appearance, whose GENERIC local
/// `enum Appearance<T>` shadows the prelude structure, and whose `Widget`
/// conforms to `Visual` with `body` as its one member. Returns the source and
/// its strict compile.
fn generic_shadow(stem: &str, body: &str) -> (String, CompiledModule) {
    let source = format!(
        "module {stem}\n\n\
         import std.materials.appearance\n\n\
         enum Appearance<T> {{ Matte, Tinted {{ tint: T }} }}\n\n\
         structure def Widget : Visual {{\n    {body}\n}}\n"
    );
    let module = strict(stem, &source);
    (source, module)
}

/// The words every generic-shadowing obligation Error names.
const VISUAL_OBLIGATION_WORDS: [&str; 5] = [
    "'Visual'",
    "'appearance'",
    "'Appearance'",
    "'std.materials.appearance'",
    "rename",
];

/// An OMITTED obligation under a generic shadowing enum draws the obligation
/// Error, labelled at the generic enum.
#[test]
fn generic_shadowing_enum_omitted_obligation_emits_the_obligation_error() {
    let (source, module) = generic_shadow("shadow_generic_omitted", "param w : Real = 1.0");
    assert_obligation_shape(
        &module,
        &source,
        &VISUAL_OBLIGATION_WORDS,
        "enum Appearance",
    );
}

/// An APPLIED explicit member, `Appearance<Length>`, is resolved against the
/// prelude structure `Appearance` (the structure arm runs before any enum arm),
/// which takes no type arguments: one coded `E_TYPE_ARG_ARITY` structure error,
/// a defect owned by #11977. The binder poisons the member's type with
/// `Type::Error` (anti-cascade, task 9358 α₁), so no obligation Error co-fires
/// and the applied form never takes the bare-name arity check. Errors are
/// matched by message, since conformance re-resolves a member's annotation and
/// repeats its arity Error (#11978). #11977 resolves the applied form as the
/// enum, after which it draws the obligation Error again.
#[test]
fn generic_shadowing_enum_applied_member_is_the_structure_arity_error() {
    let (_source, module) = generic_shadow(
        "shadow_generic_applied",
        "param appearance : Appearance<Length>",
    );
    let errors = errors(&module.diagnostics);
    assert!(
        !errors.is_empty() && errors.iter().all(|d| {
            d.code == Some(DiagnosticCode::TypeArgArity)
                && d.message
                    == "E_TYPE_ARG_ARITY: structure 'Appearance' expects 0 type argument(s), got 1"
        }),
        "every Error must be the structure arity Error; got: {errors:?}"
    );
    let bare_arity: Vec<_> = module
        .diagnostics
        .iter()
        .filter(|d| d.message.contains("enum 'Appearance' expects"))
        .collect();
    assert!(
        bare_arity.is_empty(),
        "the applied form must not take the bare-name arity check; got: {bare_arity:?}"
    );
}

/// A BARE explicit member, `Appearance`, draws two distinct Errors: the
/// annotation's own §3.9.2 arity Error and the conformance obligation Error.
/// Both are true, and renaming the enum fixes both. Errors are counted by
/// message, since conformance re-resolves a member's annotation and repeats
/// that annotation's arity Error, a defect owned by #11978, which can then
/// count Errors directly.
#[test]
fn generic_shadowing_enum_bare_member_reports_arity_and_obligation() {
    let (_, module) = generic_shadow("shadow_generic_bare", "param appearance : Appearance");
    let errors = errors(&module.diagnostics);
    let distinct: BTreeSet<&str> = errors.iter().map(|d| d.message.as_str()).collect();
    assert_eq!(
        distinct.len(),
        2,
        "the arity Error and the obligation Error expected; got: {errors:?}"
    );
    let arity: Vec<_> = distinct
        .iter()
        .filter(|m| {
            m.contains("E_TYPE_ARG_ARITY: enum 'Appearance' expects 1 type argument(s), got 0")
        })
        .collect();
    assert_eq!(
        arity.len(),
        1,
        "exactly one §3.9.2 arity Error expected; got: {errors:?}"
    );
    single_obligation_diagnostic(&module);
    let mismatches = with_code(
        &module.diagnostics,
        DiagnosticCode::TypeMismatchForTraitMember,
    );
    assert!(
        mismatches.is_empty(),
        "the generic mismatch must not co-fire; got: {mismatches:?}"
    );
}
