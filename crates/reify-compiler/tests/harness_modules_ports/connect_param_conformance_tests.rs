//! Constructor-argument conformance for the `connect` connector block,
//! `connect a -> b : T { field = value }` (task 8125).
//!
//! A connector block lowers to a synthetic `__connector_N` sub of type `T`, so
//! each non-`auto` entry is a named constructor argument of `T` and is held to
//! the same two checks as the other construction surfaces (spec §4.9): the
//! field must exist (`CtorUnknownField`), and the value must conform to the
//! field's declared type (`ArgTypeMismatch` and the other ctor-conformance
//! codes). An `auto` entry keeps its own `connect` diagnostic and is never
//! double-reported here.
//!
//! Conventions follow `harness_structure_declarations/struct_ctor_spec_table_tests.rs`:
//! counts are narrowed to the ctor-conformance codes, and severity is asserted
//! as the literal `Severity::Error`, because the severity knob is `pub(crate)`.

use reify_compiler::CompiledModule;
use reify_core::diagnostics::DiagnosticCode;
use reify_core::{Diagnostic, Severity, Type};
use reify_test_support::{
    bootstrap_compile_source, bootstrap_compile_source_with_stdlib, ctor_diagnostic_names_arg, errors_only,
    is_ctor_conformance_code,
};

/// The trait the fixture ports carry, and the connector type the blocks
/// construct.
const TRAIT_T: &str = "trait T { param d : Length }\n";

const BOLT: &str = "structure def Bolt {
    param grade : Real = 8.8
    param length : Length = 10mm
    param limit : Option<Length> = none
}
";

/// `structure def S` with one `out`/`in` port pair and one connector block of
/// type `connector` whose body is `block`.
fn s_connecting(connector: &str, block: &str) -> String {
    format!(
        "structure def S {{
    port a : out T {{ param d : Length = 5mm }}
    port b : in T {{ param d : Length = 5mm }}
    connect a -> b : {connector} {{ {block} }}
}}
"
    )
}

/// The trait, `Bolt` declared BEFORE `S`, and `S` connecting through a `Bolt`
/// block with body `block`.
fn bolt_block_source(block: &str) -> String {
    format!("{TRAIT_T}{BOLT}{}", s_connecting("Bolt", block))
}

fn ctor_conformance_diags(module: &CompiledModule) -> Vec<&Diagnostic> {
    module
        .diagnostics
        .iter()
        .filter(|d| is_ctor_conformance_code(d.code))
        .collect()
}

fn ctor_conformance_diags_with_code(
    module: &CompiledModule,
    code: DiagnosticCode,
) -> Vec<&Diagnostic> {
    ctor_conformance_diags(module)
        .into_iter()
        .filter(|d| d.code == Some(code))
        .collect()
}

/// Assert exactly one ctor-conformance diagnostic, an Error with `code`, and
/// return it.
fn assert_single_error<'m>(
    module: &'m CompiledModule,
    code: DiagnosticCode,
    what: &str,
) -> &'m Diagnostic {
    let diags = ctor_conformance_diags(module);
    assert_eq!(
        diags.len(),
        1,
        "{what}: expected exactly one ctor-conformance diagnostic, got: {diags:#?}"
    );
    let diag = diags[0];
    assert_eq!(diag.severity, Severity::Error, "{what}: {diag:?}");
    assert_eq!(diag.code, Some(code), "{what}: {diag:?}");
    diag
}

/// [`assert_single_error`], and the diagnostic names `arg` in the
/// `argument '<arg>'` form the unknown-field and type-mismatch messages share.
fn assert_single_error_naming<'m>(
    module: &'m CompiledModule,
    code: DiagnosticCode,
    arg: &str,
    what: &str,
) -> &'m Diagnostic {
    let diag = assert_single_error(module, code, what);
    assert!(
        ctor_diagnostic_names_arg(&diag.message, arg),
        "{what}: diagnostic must name argument '{arg}': {diag:?}"
    );
    diag
}

fn byte_offset(source: &str, needle: &str) -> u32 {
    let at = source
        .find(needle)
        .unwrap_or_else(|| panic!("`{needle}` not found in fixture source"));
    u32::try_from(at).expect("fixture offset fits in u32")
}

/// An unknown field name in a connector block is a `CtorUnknownField` Error,
/// worded like the constructor-call form and anchored at the entry's value.
#[test]
fn connector_block_unknown_param_is_ctor_unknown_field() {
    let source = bolt_block_source("grde = 10.9");
    let module = bootstrap_compile_source(&source);

    let diag = assert_single_error_naming(
        &module,
        DiagnosticCode::CtorUnknownField,
        "grde",
        "unknown connector param",
    );
    assert!(diag.message.contains("'grde'"), "{diag:?}");
    assert!(diag.message.contains("'Bolt'"), "{diag:?}");
    let label = diag
        .labels
        .first()
        .unwrap_or_else(|| panic!("diagnostic must carry a label: {diag:?}"));
    assert_eq!(
        label.span.start,
        byte_offset(&source, "10.9"),
        "the label must start at the entry's value: {diag:?}"
    );
}

/// A wrong-dimension value is an `ArgTypeMismatch` Error naming the field, for
/// a bare field and for an `Option` field given `some(..)`.
#[test]
fn connector_block_wrong_dimension_is_arg_type_mismatch() {
    let bare = bootstrap_compile_source(&bolt_block_source("length = 5kg"));
    assert_single_error_naming(
        &bare,
        DiagnosticCode::ArgTypeMismatch,
        "length",
        "Mass given for a Length field",
    );

    let wrapped = bootstrap_compile_source(&bolt_block_source("limit = some(5kg)"));
    assert_single_error_naming(
        &wrapped,
        DiagnosticCode::ArgTypeMismatch,
        "limit",
        "some(Mass) given for an Option<Length> field",
    );
}

/// A connector type declared AFTER the structure that uses it is checked
/// against its complete declaration: the check is deferred, not skipped.
#[test]
fn forward_declared_connector_type_is_checked() {
    let source = format!(
        "{TRAIT_T}{}{BOLT}",
        s_connecting("Bolt", "grde = 10.9, length = 5kg")
    );
    let module = bootstrap_compile_source(&source);

    let all = ctor_conformance_diags(&module);
    assert_eq!(
        all.len(),
        2,
        "expected one diagnostic per bad entry, got: {all:#?}"
    );

    let unknown = ctor_conformance_diags_with_code(&module, DiagnosticCode::CtorUnknownField);
    assert_eq!(unknown.len(), 1, "{unknown:#?}");
    assert_eq!(unknown[0].severity, Severity::Error, "{:?}", unknown[0]);
    assert!(
        ctor_diagnostic_names_arg(&unknown[0].message, "grde"),
        "{:?}",
        unknown[0]
    );

    let mismatch = ctor_conformance_diags_with_code(&module, DiagnosticCode::ArgTypeMismatch);
    assert_eq!(mismatch.len(), 1, "{mismatch:#?}");
    assert_eq!(mismatch[0].severity, Severity::Error, "{:?}", mismatch[0]);
    assert!(
        ctor_diagnostic_names_arg(&mismatch[0].message, "length"),
        "{:?}",
        mismatch[0]
    );
}

/// A connector is a synthetic sub, and both `sub` forms check a bare
/// trait-typed field, so a connector block checks it too.
#[test]
fn connector_block_bare_trait_field_is_checked_like_sub_forms() {
    let mount = "trait Law { param k : Real }
structure def Linear : Law { param k : Real = 1.0 }
structure def Rubber { param shore : Real = 60 }
structure def Mount { param law : Law = undef }
";

    let rejected = bootstrap_compile_source(&format!(
        "{TRAIT_T}{mount}{}",
        s_connecting("Mount", "law = Rubber()")
    ));
    let diag = assert_single_error(
        &rejected,
        DiagnosticCode::TypeNotConformingToTrait,
        "non-conforming structure given for a bare trait field",
    );
    // The trait-conformance message names its field as `required by param
    // '<field>'`, not in the `argument '<field>'` form.
    assert!(
        diag.message.contains("required by param 'law'"),
        "the diagnostic must name field 'law': {diag:?}"
    );

    let accepted = bootstrap_compile_source(&format!(
        "{TRAIT_T}{mount}{}",
        s_connecting("Mount", "law = Linear()")
    ));
    // Unfiltered first: a `Linear()` that failed to compile would be
    // `Type::Error`, which the conformance check skips, so the narrowed count
    // below would pass vacuously.
    let errs = errors_only(&accepted);
    assert!(errs.is_empty(), "expected no errors, got: {errs:#?}");
    let diags = ctor_conformance_diags(&accepted);
    assert!(
        diags.is_empty(),
        "a conforming structure must be accepted, got: {diags:#?}"
    );
}

/// Guard: a well-formed connector block, declared before and after the user,
/// mixing a strict `auto` entry and a port mapping, compiles clean, and its
/// synthetic sub still carries every non-`auto` argument.
#[test]
fn well_formed_connector_block_compiles_clean() {
    let source = format!(
        "{TRAIT_T}structure def Bolt {{
    param grade : Real = 8.8
    param length : Length = 10mm
    param limit : Option<Length> = none
    param gain : Real = auto
}}
structure def S {{
    port a : out T {{ param d : Length = 5mm }}
    port b : in T {{ param d : Length = 5mm }}
    port c : out T {{ param d : Length = 5mm }}
    port e : in T {{ param d : Length = 5mm }}
    connect a -> b : Bolt {{ grade = 10.9, gain = auto, length = 20mm, limit = some(5mm), d -> d }}
    connect c -> e : Clamp {{ grade = 10.9, length = 20mm, limit = some(5mm) }}
}}
structure def Clamp {{
    param grade : Real = 8.8
    param length : Length = 10mm
    param limit : Option<Length> = none
}}
"
    );
    let module = bootstrap_compile_source(&source);

    let errs = errors_only(&module);
    assert!(errs.is_empty(), "expected no errors, got: {errs:#?}");

    let s = module
        .templates
        .iter()
        .find(|t| t.name == "S")
        .expect("expected template S");
    let connectors: Vec<_> = s
        .sub_components
        .iter()
        .filter(|sub| sub.name.starts_with("__connector_"))
        .collect();
    assert_eq!(connectors.len(), 2, "{connectors:#?}");
    for connector in connectors {
        let names: Vec<&str> = connector.args.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(
            names,
            vec!["grade", "length", "limit"],
            "connector `{}` ({}) must carry every non-auto argument",
            connector.name,
            connector.structure_name
        );
    }
}

/// Guard: an `auto` entry naming no field keeps its own `connect` diagnostic,
/// exactly once, and gets no ctor-conformance diagnostic on top.
#[test]
fn auto_connector_param_with_unknown_name_keeps_its_own_diagnostic() {
    let module = bootstrap_compile_source(&bolt_block_source("bogus = auto"));

    let auto_errors: Vec<_> = module
        .diagnostics
        .iter()
        .filter(|d| d.message.contains("connect `auto` param `bogus`"))
        .collect();
    assert_eq!(
        auto_errors.len(),
        1,
        "the auto entry's own diagnostic must appear exactly once: {:#?}",
        module.diagnostics
    );

    let diags = ctor_conformance_diags(&module);
    assert!(
        diags.is_empty(),
        "an auto entry must not also get a ctor-conformance diagnostic: {diags:#?}"
    );
}

/// `S` holding two `Vent`s and connecting each one's inlet to `sink` through a
/// `Bolt` block with body `block`, written as one `forall` declaration.
fn forall_bolt_source(block: &str) -> String {
    format!(
        "{TRAIT_T}{BOLT}structure def Vent {{
    port inlet : out T {{ param d : Length = 5mm }}
    param mass : Mass = 1kg
}}
structure def S {{
    sub vents : List<Vent>
    constraint vents.count == 2
    port sink : in T {{ param d : Length = 5mm }}
    forall v in vents: connect v.inlet -> sink : Bolt {{ {block} }}
}}
"
    )
}

/// The synthetic connector subs `forall_bolt_source` elaborates.
fn forall_connectors(module: &CompiledModule) -> Vec<&reify_compiler::SubComponentDecl> {
    let s = module
        .templates
        .iter()
        .find(|t| t.name == "S")
        .expect("expected template S");
    s.sub_components
        .iter()
        .filter(|sub| sub.name.starts_with("__connector_"))
        .collect()
}

/// One `forall` declaration reports each distinct diagnostic once (task 7195),
/// even though the connector check runs once per element.
#[test]
fn forall_connector_block_reports_each_distinct_diagnostic_once() {
    // (a) An element-independent entry.
    let unknown = bootstrap_compile_source(&forall_bolt_source("grde = 10.9"));
    assert_eq!(
        forall_connectors(&unknown).len(),
        2,
        "precondition: the forall must elaborate one connector per element"
    );
    assert_single_error_naming(
        &unknown,
        DiagnosticCode::CtorUnknownField,
        "grde",
        "forall connector unknown param",
    );

    // (b) An element-dependent entry: each element's copy is a different
    // expression with the same rendering.
    let mismatch = bootstrap_compile_source(&forall_bolt_source("grade = v.mass"));
    let connectors = forall_connectors(&mismatch);
    assert_eq!(
        connectors.len(),
        2,
        "precondition: the forall must elaborate one connector per element"
    );
    for connector in &connectors {
        let (_, grade) = connector
            .args
            .iter()
            .find(|(n, _)| n == "grade")
            .unwrap_or_else(|| panic!("connector must carry `grade`: {connector:#?}"));
        assert_ne!(
            grade.result_type,
            Type::Error,
            "precondition: the element-dependent arg must type, or the count is vacuous"
        );
    }
    assert_single_error_naming(
        &mismatch,
        DiagnosticCode::ArgTypeMismatch,
        "grade",
        "forall connector element-dependent mismatch",
    );
}

/// The per-element dedup is scoped to ONE `forall` declaration: distinct
/// `connect` statements, and distinct `forall` declarations, that repeat the
/// same bad entry each report it.
#[test]
fn distinct_connect_statements_with_the_same_bad_entry_each_report() {
    // (a) Two plain `connect` statements.
    let plain_source = format!(
        "{TRAIT_T}{BOLT}structure def S {{
    port a : out T {{ param d : Length = 5mm }}
    port b : in T {{ param d : Length = 5mm }}
    port c : out T {{ param d : Length = 5mm }}
    port e : in T {{ param d : Length = 5mm }}
    connect a -> b : Bolt {{ length = 5kg }}
    connect c -> e : Bolt {{ length = 5kg }}
}}
"
    );
    let plain = bootstrap_compile_source(&plain_source);
    let mismatches = ctor_conformance_diags_with_code(&plain, DiagnosticCode::ArgTypeMismatch);
    let mut label_starts: Vec<u32> = mismatches
        .iter()
        .map(|d| {
            d.labels
                .first()
                .unwrap_or_else(|| panic!("diagnostic must carry a label: {d:?}"))
                .span
                .start
        })
        .collect();
    label_starts.sort_unstable();
    let expected: Vec<u32> = plain_source
        .match_indices("5kg")
        .map(|(at, _)| u32::try_from(at).expect("fixture offset fits in u32"))
        .collect();
    assert_eq!(
        label_starts, expected,
        "each connect statement must report its own entry: {mismatches:#?}"
    );

    // (b) Two `forall` declarations over the same collection.
    let forall = bootstrap_compile_source(&format!(
        "{TRAIT_T}{BOLT}structure def Vent {{
    port inlet : out T {{ param d : Length = 5mm }}
}}
structure def S {{
    sub vents : List<Vent>
    constraint vents.count == 2
    port sink : in T {{ param d : Length = 5mm }}
    port drain : in T {{ param d : Length = 5mm }}
    forall v in vents: connect v.inlet -> sink : Bolt {{ length = 5kg }}
    forall w in vents: connect w.inlet -> drain : Bolt {{ length = 5kg }}
}}
"
    ));
    assert_eq!(
        forall_connectors(&forall).len(),
        4,
        "precondition: each forall must elaborate one connector per element"
    );
    let mismatches = ctor_conformance_diags_with_code(&forall, DiagnosticCode::ArgTypeMismatch);
    assert_eq!(
        mismatches.len(),
        2,
        "each forall declaration must report its entry once: {mismatches:#?}"
    );
}

/// A `forall` over a deferred-count collection never reaches the per-element
/// connector path: its body is captured for runtime re-elaboration. Its
/// connector-block entries are still checked, once, at capture.
#[test]
fn deferred_count_forall_connector_block_is_checked() {
    let module = bootstrap_compile_source(&format!(
        "{TRAIT_T}{BOLT}structure def Vent {{
    port inlet : out T {{ param d : Length = 5mm }}
}}
structure def S {{
    sub vents : List<Vent>
    param n : Int
    constraint vents.count == n
    port sink : in T {{ param d : Length = 5mm }}
    forall v in vents: connect v.inlet -> sink : Bolt {{ grde = 10.9, length = 5kg }}
}}
"
    ));
    let s = module
        .templates
        .iter()
        .find(|t| t.name == "S")
        .expect("expected template S");
    assert_eq!(
        s.forall_templates.len(),
        1,
        "precondition: the forall must be captured as a deferred-count template"
    );
    assert!(
        forall_connectors(&module).is_empty(),
        "precondition: a deferred-count forall elaborates no connector at compile time"
    );

    let all = ctor_conformance_diags(&module);
    assert_eq!(
        all.len(),
        2,
        "expected one diagnostic per bad entry, got: {all:#?}"
    );
    let unknown = ctor_conformance_diags_with_code(&module, DiagnosticCode::CtorUnknownField);
    assert_eq!(unknown.len(), 1, "{all:#?}");
    assert_eq!(unknown[0].severity, Severity::Error, "{:?}", unknown[0]);
    assert!(
        ctor_diagnostic_names_arg(&unknown[0].message, "grde"),
        "{:?}",
        unknown[0]
    );
    let mismatch = ctor_conformance_diags_with_code(&module, DiagnosticCode::ArgTypeMismatch);
    assert_eq!(mismatch.len(), 1, "{all:#?}");
    assert_eq!(mismatch[0].severity, Severity::Error, "{:?}", mismatch[0]);
    assert!(
        ctor_diagnostic_names_arg(&mismatch[0].message, "length"),
        "{:?}",
        mismatch[0]
    );
}

/// `structure def Machine` connecting a carriage to a rail through a stdlib
/// `Prismatic` block whose entries are `axis` plus `probe` (task 8125's
/// reproduction, corrected for `radial_stiffness` now being a real field).
fn prismatic_source(probe: &str) -> String {
    format!(
        "structure def Rail {{
    port guide : MechanicalPort {{}}
}}
structure def Carriage {{
    port bore : MechanicalPort {{}}
}}
structure def Machine {{
    sub rail = Rail()
    sub car = Carriage()
    connect car.bore -> rail.guide : Prismatic {{ axis = dir(1.0, 0.0, 0.0), {probe} }}
}}
"
    )
}

/// Ctor-conformance Errors in `module` that name `arg`. A stdlib compile
/// carries the prelude's diagnostics too, so every count narrows on the arg.
fn ctor_errors_naming<'m>(module: &'m CompiledModule, arg: &str) -> Vec<&'m Diagnostic> {
    ctor_conformance_diags(module)
        .into_iter()
        .filter(|d| d.severity == Severity::Error && ctor_diagnostic_names_arg(&d.message, arg))
        .collect()
}

#[test]
fn prismatic_connector_block_reproduces_task_8125() {
    // (a) A misspelled compliance field.
    let misspelled =
        bootstrap_compile_source_with_stdlib(&prismatic_source("radial_stifness = some(100N/m)"));
    let unknown = ctor_errors_naming(&misspelled, "radial_stifness");
    assert_eq!(unknown.len(), 1, "{:#?}", misspelled.diagnostics);
    assert_eq!(
        unknown[0].code,
        Some(DiagnosticCode::CtorUnknownField),
        "{:?}",
        unknown[0]
    );
    assert!(
        unknown[0].message.contains("'radial_stifness'"),
        "{:?}",
        unknown[0]
    );
    assert!(
        unknown[0].message.contains("'Prismatic'"),
        "{:?}",
        unknown[0]
    );

    // (b) A rotational stiffness given for a translational spring rate.
    let wrong_dim = bootstrap_compile_source_with_stdlib(&prismatic_source("spring_rate = some(1N*m/rad^2)"));
    let mismatch = ctor_errors_naming(&wrong_dim, "spring_rate");
    assert_eq!(mismatch.len(), 1, "{:#?}", wrong_dim.diagnostics);
    assert_eq!(
        mismatch[0].code,
        Some(DiagnosticCode::ArgTypeMismatch),
        "{:?}",
        mismatch[0]
    );

    // (c) Guard: the correctly spelled, correctly dimensioned fields pass.
    let well_formed = bootstrap_compile_source_with_stdlib(&prismatic_source(
        "radial_stiffness = some(100N/m), tilt_stiffness = some(5000N*m/rad^2)",
    ));
    let errs = errors_only(&well_formed);
    assert!(
        errs.is_empty(),
        "well-formed Prismatic entries must compile with no errors, got: {errs:#?}"
    );
}
