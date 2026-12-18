//! Tasks #5903 / #6960 — a `self.<sub>.<member>` read whose sub target is a
//! MODULE-LOCAL structure declared LATER in the file must be typed from that
//! structure, exactly as it is when the target is declared first.
//!
//! The Sub pre-pass in `entity.rs` fills a sub's member maps only from an
//! already-compiled child template. Compiling in bare source order, a later
//! local target has none yet, so the sub is left in the "forward-declared"
//! shape (`sub_component_types` set, `sub_member_types` unset) that
//! `scope::sub_member_is_cross_sub_geometry_or_forward_declared` admits
//! optimistically: the relaying `let` became a `Type::Error` value cell plus a
//! bogus `RealizationDecl`, silently, and an unknown member drew no diagnostic.
//!
//! Every positive test below FIRST compiles the backward-declared order of the
//! same source and asserts the expected type there (the achievability basis),
//! then asserts the forward order matches it.

use reify_compiler::CompiledModule;
use reify_core::{DimensionVector, Type};

use crate::cell_type_lookup::member_cell_type;
use crate::realization_lookup::assert_no_realization_named;

/// The Length-dimensioned scalar type, spelled once.
fn scalar_length() -> Type {
    Type::Scalar {
        dimension: DimensionVector::LENGTH,
    }
}

/// Compile `source` against the stdlib prelude (panics on parse errors only).
fn compile(source: &str) -> CompiledModule {
    reify_test_support::compile_source_with_stdlib(source)
}

/// Fetch the named template, panicking with every compiled template's name.
fn template<'a>(compiled: &'a CompiledModule, name: &str) -> &'a reify_compiler::TopologyTemplate {
    reify_compiler::find_template(&compiled.templates, name).unwrap_or_else(|| {
        let names: Vec<&str> = compiled.templates.iter().map(|t| t.name.as_str()).collect();
        panic!("template {name} absent from compiled module; have: {names:?}")
    })
}

/// Assert `compiled` carries no Error-severity diagnostic.
fn assert_no_errors(compiled: &CompiledModule, what: &str) {
    let errors = reify_test_support::errors_only(compiled);
    assert!(
        errors.is_empty(),
        "{what}: expected no errors; got: {errors:?}"
    );
}

/// Assert `<template>.<member>` is a `Scalar[Length]` value read in `compiled`,
/// not lowered to a realization, with no error diagnostics.
fn assert_relay_is_length(
    compiled: &CompiledModule,
    template_name: &str,
    member: &str,
    what: &str,
) {
    assert_eq!(
        member_cell_type(compiled, template_name, member),
        scalar_length(),
        "{what}: {template_name}.{member} must be typed from the sub's real member",
    );
    assert_no_realization_named(template(compiled, template_name), member);
    assert_no_errors(compiled, what);
}

// ─────────────────────────────────────────────────────────────────────────────
// (a) a forward-declared sub's PARAM
// ─────────────────────────────────────────────────────────────────────────────

const SRC_PARAM_FORWARD: &str = r#"
structure def Fwd {
    sub k = Later()
    let r = self.k.off
}

structure def Later {
    param off : Length = 3mm
}
"#;

const SRC_PARAM_BACKWARD: &str = r#"
structure def Later {
    param off : Length = 3mm
}

structure def Fwd {
    sub k = Later()
    let r = self.k.off
}
"#;

#[test]
fn forward_declared_sub_param_read_is_typed_not_geometry() {
    assert_relay_is_length(&compile(SRC_PARAM_BACKWARD), "Fwd", "r", "backward control");
    assert_relay_is_length(&compile(SRC_PARAM_FORWARD), "Fwd", "r", "forward order");
}

// ─────────────────────────────────────────────────────────────────────────────
// (b) a forward-declared sub's un-annotated LET
// ─────────────────────────────────────────────────────────────────────────────

const SRC_LET_FORWARD: &str = r#"
structure def Fwd {
    sub k = Later()
    let r = self.k.off
}

structure def Later {
    param w : Length = 10mm
    let off = w * 2.0
}
"#;

const SRC_LET_BACKWARD: &str = r#"
structure def Later {
    param w : Length = 10mm
    let off = w * 2.0
}

structure def Fwd {
    sub k = Later()
    let r = self.k.off
}
"#;

/// An un-annotated `let` has no type until its expression is compiled, so only
/// a genuinely compiled child template can type the read.
#[test]
fn forward_declared_sub_let_read_is_typed() {
    assert_relay_is_length(&compile(SRC_LET_BACKWARD), "Fwd", "r", "backward control");
    assert_relay_is_length(&compile(SRC_LET_FORWARD), "Fwd", "r", "forward order");
}

// ─────────────────────────────────────────────────────────────────────────────
// (c) a chain of two forward subs
// ─────────────────────────────────────────────────────────────────────────────

const SRC_CHAIN_FORWARD: &str = r#"
structure def Top {
    sub f = Fwd()
    let z = self.f.r
}

structure def Fwd {
    sub k = Later()
    let r = self.k.off
}

structure def Later {
    param off : Length = 3mm
}
"#;

const SRC_CHAIN_BACKWARD: &str = r#"
structure def Later {
    param off : Length = 3mm
}

structure def Fwd {
    sub k = Later()
    let r = self.k.off
}

structure def Top {
    sub f = Fwd()
    let z = self.f.r
}
"#;

#[test]
fn forward_chain_through_two_subs_is_typed() {
    let backward = compile(SRC_CHAIN_BACKWARD);
    assert_relay_is_length(&backward, "Fwd", "r", "backward control");
    assert_relay_is_length(&backward, "Top", "z", "backward control");

    let forward = compile(SRC_CHAIN_FORWARD);
    assert_relay_is_length(&forward, "Fwd", "r", "forward order");
    assert_relay_is_length(&forward, "Top", "z", "forward order");
}

// ─────────────────────────────────────────────────────────────────────────────
// (d) an unknown member on a forward-declared sub is DIAGNOSED
// ─────────────────────────────────────────────────────────────────────────────

const SRC_UNKNOWN_MEMBER_FORWARD: &str = r#"
structure def Fwd {
    sub k = Later()
    let r = self.k.nope
}

structure def Later {
    param off : Length = 3mm
}
"#;

const SRC_UNKNOWN_MEMBER_BACKWARD: &str = r#"
structure def Later {
    param off : Length = 3mm
}

structure def Fwd {
    sub k = Later()
    let r = self.k.nope
}
"#;

/// The negative half: a bogus member name on a forward sub was accepted with
/// zero diagnostics while the sub sat in the forward-declared shape.
#[test]
fn unknown_member_on_forward_declared_sub_is_diagnosed() {
    for (what, source) in [
        ("backward control", SRC_UNKNOWN_MEMBER_BACKWARD),
        ("forward order", SRC_UNKNOWN_MEMBER_FORWARD),
    ] {
        let compiled = compile(source);
        let errors = reify_test_support::errors_only(&compiled);
        assert!(
            errors
                .iter()
                .any(|d| d.message.contains("nope") && d.message.contains("'k'")),
            "{what}: reading a non-existent member of a local sub must be diagnosed, \
             whatever the declaration order; got: {errors:?}",
        );
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// (e) a pulled-ahead child still sees the structures declared above it
// ─────────────────────────────────────────────────────────────────────────────

const SRC_PREFIX_FORWARD: &str = r#"
structure def Fwd {
    sub k = Later()
    let r = self.k.mw
}

structure def Mid {
    param w : Length = 2mm
}

structure def Later {
    let made = Mid(w: 3mm)
    let mw = made.w
}
"#;

const SRC_PREFIX_BACKWARD: &str = r#"
structure def Mid {
    param w : Length = 2mm
}

structure def Later {
    let made = Mid(w: 3mm)
    let mw = made.w
}

structure def Fwd {
    sub k = Later()
    let r = self.k.mw
}
"#;

/// `Later` must be compiled before `Fwd`, but NOT before `Mid`, which is
/// declared above it: a source-order compile shows `Later` the `Mid` template,
/// so `Mid(w: 3mm)` lowers to a typed instance constructor.
#[test]
fn pulled_ahead_child_still_sees_structures_declared_above_it() {
    let backward = compile(SRC_PREFIX_BACKWARD);
    assert_relay_is_length(&backward, "Later", "mw", "backward control");
    assert_relay_is_length(&backward, "Fwd", "r", "backward control");

    let forward = compile(SRC_PREFIX_FORWARD);
    assert_relay_is_length(&forward, "Later", "mw", "forward order");
    assert_relay_is_length(&forward, "Fwd", "r", "forward order");
}

// ─────────────────────────────────────────────────────────────────────────────
// (f) control: a genuine cross-sub GEOMETRY alias still realizes
// ─────────────────────────────────────────────────────────────────────────────

const SRC_GEOMETRY_FORWARD: &str = r#"
structure def Fwd {
    sub k = Later()
    let r = self.k.body
}

structure def Later {
    let body = box(1mm, 2mm, 3mm)
}
"#;

#[test]
fn forward_declared_sub_geometry_alias_still_realizes() {
    let compiled = compile(SRC_GEOMETRY_FORWARD);
    let fwd = template(&compiled, "Fwd");
    assert!(
        fwd.realizations
            .iter()
            .any(|r| r.name.as_deref() == Some("r")),
        "Fwd.r aliases the sub's GEOMETRY and must still lower to a RealizationDecl; \
         got: {:?}",
        fwd.realizations,
    );
}

// ─────────────────────────────────────────────────────────────────────────────
// (g) control: compiled templates keep their declaration order
// ─────────────────────────────────────────────────────────────────────────────

#[test]
fn compiled_templates_keep_declaration_order() {
    let compiled = compile(SRC_PARAM_FORWARD);
    let order: Vec<&str> = compiled
        .templates
        .iter()
        .map(|t| t.name.as_str())
        .filter(|n| *n == "Fwd" || *n == "Later")
        .collect();
    assert_eq!(
        order,
        vec!["Fwd", "Later"],
        "CompiledModule::templates must list templates in declaration order, \
         whatever order the pass compiled them in",
    );
}
