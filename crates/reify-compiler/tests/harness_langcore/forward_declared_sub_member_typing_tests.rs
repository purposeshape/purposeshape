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
use reify_core::{ContentHash, DimensionVector, Type};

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
    reify_test_support::bootstrap_compile_source_with_stdlib(source)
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

/// The monomorph tail of `CompiledModule::templates` follows the declaration
/// order of the `auto:` use sites' owners too: `First` is compiled after
/// `Later`, which it subs, yet its `Bearing` monomorph comes first.
#[test]
fn monomorph_templates_keep_their_owners_declaration_order() {
    let source = r#"
trait Seal {}
structure def GasketSeal : Seal { param d : Real = 2.0 }
structure def Bearing<T: Seal> { param seal : T }
structure def Hub<T: Seal> { param seal : T }
structure def First {
    sub b = Bearing<auto: Seal>()
    sub l = Later()
}
structure def Later { sub h = Hub<auto: Seal>() }
"#;
    let compiled = compile(source);
    assert_no_errors(&compiled, "monomorph order");
    let monomorphs: Vec<&str> = compiled
        .templates
        .iter()
        .map(|t| t.name.as_str())
        .filter(|n| n.contains('$'))
        .collect();
    assert_eq!(monomorphs, vec!["Bearing$GasketSeal", "Hub$GasketSeal"]);
}

// ─────────────────────────────────────────────────────────────────────────────
// (h)–(j) purpose-nested structures (task #6144)
// ─────────────────────────────────────────────────────────────────────────────

const SRC_TOP_READS_NESTED_FORWARD: &str = r#"
structure def Fwd {
    sub k = Inner()
    let r = self.k.off
}

purpose Explore() {
    structure def Inner {
        param off : Length = 3mm
    }
}
"#;

const SRC_TOP_READS_NESTED_BACKWARD: &str = r#"
purpose Explore() {
    structure def Inner {
        param off : Length = 3mm
    }
}

structure def Fwd {
    sub k = Inner()
    let r = self.k.off
}
"#;

/// A top-level structure whose sub target is a structure nested in a purpose
/// declared later.
#[test]
fn top_level_reading_a_later_purpose_nested_structure_is_typed() {
    assert_relay_is_length(
        &compile(SRC_TOP_READS_NESTED_BACKWARD),
        "Fwd",
        "r",
        "backward control",
    );
    assert_relay_is_length(
        &compile(SRC_TOP_READS_NESTED_FORWARD),
        "Fwd",
        "r",
        "forward order",
    );
}

const SRC_NESTED_READS_TOP_FORWARD: &str = r#"
purpose Explore() {
    structure def Inner {
        sub k = Later()
        let r = self.k.off
    }
}

structure def Later {
    param off : Length = 3mm
}
"#;

const SRC_NESTED_READS_TOP_BACKWARD: &str = r#"
structure def Later {
    param off : Length = 3mm
}

purpose Explore() {
    structure def Inner {
        sub k = Later()
        let r = self.k.off
    }
}
"#;

/// A purpose-nested structure whose sub target is a top-level structure
/// declared later.
#[test]
fn purpose_nested_structure_reading_a_later_top_level_structure_is_typed() {
    assert_relay_is_length(
        &compile(SRC_NESTED_READS_TOP_BACKWARD),
        "Inner",
        "r",
        "backward control",
    );
    assert_relay_is_length(
        &compile(SRC_NESTED_READS_TOP_FORWARD),
        "Inner",
        "r",
        "forward order",
    );
}

/// A fully-valid `Material(...)` constructor for steel.
const STEEL_CTOR: &str = r#"Material(name: "steel", density: 7850kg/m^3, youngs_modulus: 200GPa)"#;

/// A fully-valid `Material(...)` constructor for aluminum.
const ALUMINUM_CTOR: &str =
    r#"Material(name: "aluminum", density: 2700kg/m^3, youngs_modulus: 69GPa)"#;

/// `default Material` at file scope (steel) and in the purpose (aluminum), a
/// `Physical` structure nested in the purpose, and a top-level `User` that subs
/// it, placed BEFORE or AFTER the purpose.
fn ambient_source(user_first: bool) -> String {
    let user = "structure def User {\n    sub k = InPurpose()\n}\n";
    let purpose = format!(
        "purpose Exploration() {{\n    default Material = {ALUMINUM_CTOR}\n\n    \
         structure def InPurpose : Physical {{\n        \
         param geometry : Solid = box(20mm, 20mm, 20mm)\n        \
         let rho = material.density\n    }}\n}}\n"
    );
    let file_default = format!("default Material = {STEEL_CTOR}\n");
    if user_first {
        format!("{file_default}\n{user}\n{purpose}")
    } else {
        format!("{file_default}\n{purpose}\n{user}")
    }
}

/// What a compile says about `InPurpose`'s injected material: the `material`
/// cell's default expression, rendered, and its content hash (which, unlike
/// the rendering, carries no source span, so it compares across layouts), and
/// every error message (sorted: diagnostic order across entities is not a
/// contract).
fn injected_material(compiled: &CompiledModule) -> (String, Option<ContentHash>, Vec<String>) {
    let cell = template(compiled, "InPurpose")
        .value_cells
        .iter()
        .find(|c| c.id.member == "material")
        .unwrap_or_else(|| panic!("InPurpose has no injected `material` cell"));
    let mut errors: Vec<String> = reify_test_support::errors_only(compiled)
        .iter()
        .map(|d| d.message.clone())
        .collect();
    errors.sort();
    (
        format!("{:?}", cell.default_expr),
        cell.default_expr.as_ref().map(|e| e.content_hash),
        errors,
    )
}

/// Control (green before and after the purpose-nested scheduling): a
/// purpose-nested structure resolves its ambient default at its PURPOSE scope
/// (aluminum, not the file's steel) whether or not an earlier top-level
/// structure subs it.
#[test]
fn purpose_nested_structure_keeps_its_purpose_ambient_scope_when_subbed_earlier() {
    let purpose_first = injected_material(&compile(&ambient_source(false)));
    assert!(
        purpose_first.0.contains("aluminum"),
        "fixture premise: the purpose-level default must be the one injected; \
         got: {}",
        purpose_first.0,
    );
    let user_first = injected_material(&compile(&ambient_source(true)));
    assert_eq!(
        (user_first.1, user_first.2),
        (purpose_first.1, purpose_first.2),
        "InPurpose's injected material and the module's errors must not depend \
         on whether User is declared before the purpose",
    );
}

// ─────────────────────────────────────────────────────────────────────────────
// (k) a sub target declared ABOVE stays typed while a later target is pulled
// ─────────────────────────────────────────────────────────────────────────────

const SRC_GEARBOX_BACKWARD: &str = r#"
structure def Shaft {
    param dia : Length = 5mm
}

structure def Gear {
    sub shaft = Shaft()
    param pitch : Length = 2mm
}

structure def Gearbox {
    sub g = Gear()
    let d = self.g.pitch
}
"#;

const SRC_GEARBOX_REVIEW_ORDER: &str = r#"
structure def Gear {
    sub shaft = Shaft()
    param pitch : Length = 2mm
}

structure def Gearbox {
    sub g = Gear()
    let d = self.g.pitch
}

structure def Shaft {
    param dia : Length = 5mm
}
"#;

#[test]
fn a_sub_target_declared_above_stays_typed_while_a_later_target_is_pulled() {
    // Defect review:6960:6dbcb9bc52cb.
    assert_relay_is_length(
        &compile(SRC_GEARBOX_BACKWARD),
        "Gearbox",
        "d",
        "backward control",
    );
    assert_relay_is_length(
        &compile(SRC_GEARBOX_REVIEW_ORDER),
        "Gearbox",
        "d",
        "review order",
    );
}

// ─────────────────────────────────────────────────────────────────────────────
// (l)–(o) an entity READING a structure that waits on a later sub target
// compiles after it (review of task 6960, esc-6960-17)
// ─────────────────────────────────────────────────────────────────────────────

/// `Gear` waits on `Shaft`; `Gearbox` reads `Gear` through `reader`, the body
/// of a `structure def Gearbox`. Returns the backward order (Shaft, Gear,
/// Gearbox) and the review's order (Gear, Gearbox, Shaft), both with any
/// `extra` declarations placed between Gear and Gearbox.
fn gear_reader_sources(extra: &str, reader: &str) -> (String, String) {
    let shaft = "structure def Shaft {\n    param dia : Length = 5mm\n}\n";
    let gear = "structure def Gear {\n    sub shaft = Shaft()\n    param pitch : Length = 2mm\n}\n";
    let gearbox = format!("structure def Gearbox {{\n{reader}\n}}\n");
    (
        format!("{shaft}\n{gear}\n{extra}\n{gearbox}"),
        format!("{gear}\n{extra}\n{gearbox}\n{shaft}"),
    )
}

/// Compile both orders of a Gear-reader fixture and assert `Gearbox.d` is
/// `Scalar[Length]` in each, the backward order first.
fn assert_gear_reader_is_typed(extra: &str, reader: &str) {
    let (backward, review) = gear_reader_sources(extra, reader);
    assert_relay_is_length(&compile(&backward), "Gearbox", "d", "backward control");
    assert_relay_is_length(&compile(&review), "Gearbox", "d", "review order");
}

/// (l) A param typed by a structure declared ABOVE that is itself waiting on
/// a later sub target: source order showed `Gearbox` the `Gear` template.
#[test]
fn a_param_typed_by_a_waiting_structure_is_typed() {
    assert_gear_reader_is_typed("", "    param g : Gear\n    let d = self.g.pitch");
}

/// (m) The same read through a constructor call.
#[test]
fn a_constructor_of_a_waiting_structure_is_typed() {
    assert_gear_reader_is_typed("", "    let g = Gear()\n    let d = g.pitch");
}

/// (n) The same read through a fn's return type: `Gearbox` never names `Gear`
/// itself, so the read is found through the fn it calls.
#[test]
fn a_waiting_structure_returned_by_a_fn_is_typed() {
    assert_gear_reader_is_typed(
        "fn make_gear() -> Gear {\n    Gear()\n}\n",
        "    let g = make_gear()\n    let d = g.pitch",
    );
}

const SRC_SHADOW_BACKWARD: &str = r#"
structure def Z {
    param q : Length = 1mm
}

structure def Color {
    sub z = Z()
    param r : Length = 1mm
}

structure def Later {
    let c = Color()
    let rr = c.r
}
"#;

const SRC_SHADOW_REVIEW_ORDER: &str = r#"
structure def Color {
    sub z = Z()
    param r : Length = 1mm
}

structure def Later {
    let c = Color()
    let rr = c.r
}

structure def Z {
    param q : Length = 1mm
}
"#;

/// (o) A local `Color` shadows the prelude's. Compiled before the local one,
/// `Later`'s `Color()` would bind the prelude `Color` (`r : Real`) with only
/// the shadow warning, which says the local definition wins.
#[test]
fn a_local_structure_shadowing_a_prelude_name_is_read_after_it_compiles() {
    assert_relay_is_length(
        &compile(SRC_SHADOW_BACKWARD),
        "Later",
        "rr",
        "backward control",
    );
    assert_relay_is_length(
        &compile(SRC_SHADOW_REVIEW_ORDER),
        "Later",
        "rr",
        "review order",
    );
}
