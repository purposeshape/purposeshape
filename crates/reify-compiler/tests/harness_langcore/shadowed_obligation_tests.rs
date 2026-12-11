//! The obligation-aware conformance diagnostic, observed through the compile
//! `reify check` runs: PRD `docs/prds/v0_6/enum-shadow-coherence.md` §5 C2/C3
//! and §6 rows 1-4, 6 and 9.
//!
//! A module-local `enum N` shadows a prelude `structure def N`, so a prelude
//! trait's member typed by structure `N` cannot be met without renaming the
//! enum. Conformance must report exactly one `ShadowedNameTraitObligation`
//! Error per (structure, member), naming the trait, the member, the declaring
//! module and the remedy, and never the generic `TypeMismatchForTraitMember`
//! beside it (C2, row 9). The controls pin C3: shadowing alone and the renamed
//! enum stay clean, and a `sub` obligation is not a collision.
//!
//! The fixtures and the inline controls compile through
//! `reify_test_support::strict_compile`, the NS-V1 compile `reify check` runs,
//! so zero Errors here means exit 0 there (INV-SF-2).

use std::path::Path;

use reify_compiler::CompiledModule;
use reify_core::{Diagnostic, DiagnosticCode, Severity, Type};
use reify_test_support::strict_compile::compile_entry_source;
use reify_test_support::{compile_source_named, compile_source_with_prelude};

const REDECLARED: &str =
    include_str!("../../../../tests/prd-gate/fixtures/shadow_oblig_redeclared.ri");
const REQUIRED: &str = include_str!("../../../../tests/prd-gate/fixtures/shadow_oblig_required.ri");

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
fn sole_obligation_error(module: &CompiledModule) -> &Diagnostic {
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

/// The obligation Error's shared shape: its message names every word in
/// `words`, never prints the two bare types against each other (D5), and its
/// second label marks the local `enum_decl` in `source`. No generic mismatch
/// co-fires (row 9).
fn assert_obligation_shape(module: &CompiledModule, source: &str, words: &[&str], enum_decl: &str) {
    let error = sole_obligation_error(module);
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

/// `<template>.<member>`'s lowered `cell_type`, or a panic naming what the
/// module does have.
fn member_cell_type(module: &CompiledModule, template: &str, member: &str) -> Type {
    let tpl = module
        .templates
        .iter()
        .find(|t| t.name == template)
        .unwrap_or_else(|| {
            panic!(
                "template {template:?} not found; available: {:?}",
                module.templates.iter().map(|t| &t.name).collect::<Vec<_>>()
            )
        });
    tpl.value_cells
        .iter()
        .find(|vc| vc.id.member == member)
        .unwrap_or_else(|| {
            panic!(
                "{template}.{member} not found; available: {:?}",
                tpl.value_cells
                    .iter()
                    .map(|vc| &vc.id.member)
                    .collect::<Vec<_>>()
            )
        })
        .cell_type
        .clone()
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
/// name does not make a sub obligation unsatisfiable.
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
    let obligations = obligation_errors(&module.diagnostics);
    assert!(
        obligations.is_empty(),
        "a sub obligation is not an obligation collision; got: {obligations:?}"
    );
}
