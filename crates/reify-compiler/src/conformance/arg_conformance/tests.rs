use super::*;
use std::collections::{HashMap, HashSet};

use reify_core::{ContentHash, DimensionVector, ValueCellId};
use reify_ir::Value;

use crate::types::{CompiledPort, CompiledTrait, EntityKind, Visibility};

/// Build a `TopologyTemplate` holding only `cells`; every other field is
/// empty.
fn minimal_template(name: &str, cells: Vec<ValueCellDecl>) -> TopologyTemplate {
    TopologyTemplate {
        name: name.to_string(),
        doc: None,
        entity_kind: EntityKind::Structure,
        visibility: Visibility::Public,
        type_params: vec![],
        trait_bounds: vec![],
        value_cells: cells,
        constraints: vec![],
        realizations: vec![],
        sub_components: vec![],
        relations: vec![],
        ports: vec![],
        connections: vec![],
        guarded_groups: vec![],
        structure_controlling: HashSet::new(),
        objective: None,
        meta: HashMap::new(),
        content_hash: ContentHash(0),
        is_recursive: false,
        annotations: vec![],
        pragmas: vec![],
        match_arm_groups: vec![],
        forall_templates: vec![],
        assoc_fns: vec![],
        assoc_types: vec![],
    }
}

/// Regression for task-2543 / task-2458: `check_trait_arg_conformance` must
/// recurse into `ReflectiveCellList` elements the same way it recurses into
/// `ListLiteral` elements.
///
/// # Why this test lives here (and cannot move to `tests/*.rs`)
///
/// `ReflectiveCellList` is produced exclusively at activation time by
/// `expand_purpose_reflective_placeholders` (reify-eval), *after* compile-time
/// conformance has already run — there is no `compile_source(...)` string that
/// routes an RCL node into `check_trait_arg_conformance`. The fixture must be
/// hand-built, which requires `pub(crate)` access to
/// `check_trait_arg_conformance`.
///
/// # RED before the fix (task-2543)
///
/// The `(Type::List, ListLiteral)` arm in `walk_param_against_arg` does not
/// match the `ReflectiveCellList` variant. The walker falls through to the
/// type-level fallback; `walk_param_against_arg_type(List<MS>, List<MS>)` sees
/// identical wrapper shapes and emits no diagnostic. The element's actual
/// `StructureRef("NotAMaterial")` is never inspected → 0 diagnostics.
///
/// # GREEN after the fix (task-2543)
///
/// The merged `ListLiteral | ReflectiveCellList` arm iterates the elements.
/// The leaf check sees `StructureRef("NotAMaterial")`, looks up "NotAMaterial"
/// (no `MaterialSpec` in `trait_bounds`), and emits
/// `TypeNotConformingToTrait`.
///
/// # Fixture shape (design decision #3)
///
/// The RCL `result_type` is set to `List<TraitObject("MaterialSpec")>` —
/// identical to the param type — so the type-level fallback finds no
/// wrapper-level mismatch. This is what makes the test RED before the fix:
/// only the dedicated literal arm can see the element's actual type.
#[test]
fn walk_param_against_arg_recurses_into_reflective_cell_list_elements() {
    // ── Trait registry ────────────────────────────────────────────────────
    let material_spec = CompiledTrait {
        name: "MaterialSpec".to_string(),
        is_pub: true,
        doc: None,
        type_params: vec![],
        refinements: vec![],
        required_members: vec![],
        defaults: vec![],
        content_hash: ContentHash(0),
        annotations: vec![],
        pragmas: vec![],
    };
    let mut trait_registry: HashMap<String, &CompiledTrait> = HashMap::new();
    trait_registry.insert("MaterialSpec".to_string(), &material_spec);

    // ── Template registry ─────────────────────────────────────────────────
    // "Host" template with one param: `ms : List<MaterialSpec>`.
    let ms_cell = ValueCellDecl {
        id: ValueCellId::new("Host", "ms"),
        kind: ValueCellKind::Param,
        visibility: Visibility::Public,
        is_aux: false,
        cell_type: Type::List(Box::new(Type::TraitObject("MaterialSpec".to_string()))),
        default_expr: None,
        solver_hints: vec![],
        span: SourceSpan::empty(0),
    };
    let host_template = minimal_template("Host", vec![ms_cell]);

    // "NotAMaterial" template — no trait_bounds, so does NOT refine MaterialSpec.
    let not_a_material = minimal_template("NotAMaterial", vec![]);

    let mut template_registry: HashMap<String, &TopologyTemplate> = HashMap::new();
    template_registry.insert("Host".to_string(), &host_template);
    template_registry.insert("NotAMaterial".to_string(), &not_a_material);

    // ── Hand-built RCL compiled arg ───────────────────────────────────────
    // RCL result_type intentionally matches the param type (List<MaterialSpec>)
    // so the type-level fallback finds no wrapper mismatch — the only way to
    // catch the element violation is via the dedicated literal arm (task-2543
    // design decision #3).
    let elem = CompiledExpr::value_ref(
        ValueCellId::new("E", "x"),
        Type::StructureRef("NotAMaterial".to_string()),
    );
    let rcl = CompiledExpr::reflective_cell_list(
        vec![elem],
        Type::List(Box::new(Type::TraitObject("MaterialSpec".to_string()))),
    );

    // ── Invoke the walker ─────────────────────────────────────────────────
    let mut diagnostics: Vec<Diagnostic> = vec![];
    check_trait_arg_conformance(
        "Host",
        "ms",
        &rcl,
        SourceSpan::empty(0),
        ConformanceRegistries {
            templates: &template_registry,
            traits: &trait_registry,
            enum_defs: &crate::type_resolution::EnumTable::default(),
        },
        &mut diagnostics,
    );

    // ── Assertions ────────────────────────────────────────────────────────
    assert_eq!(
        diagnostics.len(),
        1,
        "expected exactly 1 diagnostic (RCL element 'NotAMaterial' does not conform \
         to 'MaterialSpec'), got {}: {diagnostics:?}",
        diagnostics.len(),
    );
    let d = &diagnostics[0];
    // check_trait_arg_conformance is a ctor-conformance entry, so its diagnostics
    // are emitted at CTOR_FIELD_CONFORMANCE_SEVERITY. Task 5302 α downgraded that
    // knob to Warning (Option-A uniform downgrade); task 5306 δ flipped it back to
    // Error. Code/count/message were unchanged by both moves. Written as a literal
    // rather than a read of the const so a future re-flip cannot pass vacuously.
    assert_eq!(d.severity, Severity::Error);
    assert_eq!(
        d.code,
        Some(DiagnosticCode::TypeNotConformingToTrait),
        "expected TypeNotConformingToTrait, got {:?}",
        d.code,
    );
    assert!(
        d.message.contains("NotAMaterial"),
        "diagnostic message should mention 'NotAMaterial', got: {:?}",
        d.message,
    );
    assert!(
        d.message.contains("MaterialSpec"),
        "diagnostic message should mention 'MaterialSpec', got: {:?}",
        d.message,
    );
}

// ── task-4081 step-3: check_fn_arg_conformance unit tests ────────────────

/// Build a marker trait with no requirements.
fn marker_trait(name: &str) -> CompiledTrait {
    CompiledTrait {
        name: name.to_string(),
        is_pub: false,
        doc: None,
        type_params: vec![],
        refinements: vec![],
        required_members: vec![],
        defaults: vec![],
        content_hash: ContentHash(0),
        annotations: vec![],
        pragmas: vec![],
    }
}

/// Build a `TopologyTemplate` with the given `trait_bounds` and no value cells.
fn template_with_bounds(name: &str, bounds: Vec<&str>) -> TopologyTemplate {
    TopologyTemplate {
        name: name.to_string(),
        doc: None,
        entity_kind: EntityKind::Structure,
        visibility: Visibility::Public,
        type_params: vec![],
        trait_bounds: bounds.into_iter().map(|s| s.to_string()).collect(),
        value_cells: vec![],
        constraints: vec![],
        realizations: vec![],
        sub_components: vec![],
        relations: vec![],
        ports: vec![],
        connections: vec![],
        guarded_groups: vec![],
        structure_controlling: HashSet::new(),
        objective: None,
        meta: HashMap::new(),
        content_hash: ContentHash(0),
        is_recursive: false,
        annotations: vec![],
        pragmas: vec![],
        match_arm_groups: vec![],
        forall_templates: vec![],
        assoc_fns: vec![],
        assoc_types: vec![],
    }
}

/// (a) NonConforming arg against DrivingJoint param → one TypeNotConformingToTrait.
/// RED until step-4: `check_fn_arg_conformance` does not exist yet.
#[test]
fn fn_arg_conformance_non_conforming_emits_diagnostic() {
    let conforming = template_with_bounds("Conforming", vec!["DrivingJoint"]);
    let non_conforming = template_with_bounds("NonConforming", vec![]);
    let template_registry: HashMap<String, &TopologyTemplate> = [
        ("Conforming", &conforming),
        ("NonConforming", &non_conforming),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v))
    .collect();

    let dj = marker_trait("DrivingJoint");
    let trait_registry: HashMap<String, &CompiledTrait> = [("DrivingJoint", &dj)]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v))
        .collect();

    let compiled_arg = CompiledExpr::value_ref(
        ValueCellId::new("Test", "x"),
        Type::StructureRef("NonConforming".to_string()),
    );
    let mut diagnostics: Vec<Diagnostic> = vec![];
    check_fn_arg_conformance(
        &Type::TraitObject("DrivingJoint".to_string()),
        "joint",
        &compiled_arg,
        SourceSpan::empty(0),
        ConformanceRegistries {
            templates: &template_registry,
            traits: &trait_registry,
            enum_defs: &crate::type_resolution::EnumTable::default(),
        },
        &mut diagnostics,
    );

    assert_eq!(
        diagnostics.len(),
        1,
        "expected exactly 1 TypeNotConformingToTrait diagnostic, got: {:?}",
        diagnostics
    );
    let d = &diagnostics[0];
    assert_eq!(d.code, Some(DiagnosticCode::TypeNotConformingToTrait));
    assert!(
        d.message.contains("NonConforming"),
        "diagnostic should mention 'NonConforming'; got: {}",
        d.message
    );
    assert!(
        d.message.contains("DrivingJoint"),
        "diagnostic should mention 'DrivingJoint'; got: {}",
        d.message
    );
}

/// (b) Conforming arg against DrivingJoint param → zero diagnostics.
#[test]
fn fn_arg_conformance_conforming_emits_no_diagnostic() {
    let conforming = template_with_bounds("Conforming", vec!["DrivingJoint"]);
    let template_registry: HashMap<String, &TopologyTemplate> = [("Conforming", &conforming)]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v))
        .collect();
    let dj = marker_trait("DrivingJoint");
    let trait_registry: HashMap<String, &CompiledTrait> = [("DrivingJoint", &dj)]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v))
        .collect();

    let compiled_arg = CompiledExpr::value_ref(
        ValueCellId::new("Test", "x"),
        Type::StructureRef("Conforming".to_string()),
    );
    let mut diagnostics: Vec<Diagnostic> = vec![];
    check_fn_arg_conformance(
        &Type::TraitObject("DrivingJoint".to_string()),
        "joint",
        &compiled_arg,
        SourceSpan::empty(0),
        ConformanceRegistries {
            templates: &template_registry,
            traits: &trait_registry,
            enum_defs: &crate::type_resolution::EnumTable::default(),
        },
        &mut diagnostics,
    );

    assert!(
        diagnostics.is_empty(),
        "expected no diagnostics for conforming arg, got: {:?}",
        diagnostics
    );
}

/// (c) Type::Error arg → zero diagnostics (anti-cascade).
#[test]
fn fn_arg_conformance_error_arg_no_cascade() {
    let template_registry: HashMap<String, &TopologyTemplate> = HashMap::new();
    let trait_registry: HashMap<String, &CompiledTrait> = HashMap::new();

    let error_arg = CompiledExpr::literal(Value::Real(0.0), Type::Error);
    let mut diagnostics: Vec<Diagnostic> = vec![];
    check_fn_arg_conformance(
        &Type::TraitObject("DrivingJoint".to_string()),
        "joint",
        &error_arg,
        SourceSpan::empty(0),
        ConformanceRegistries {
            templates: &template_registry,
            traits: &trait_registry,
            enum_defs: &crate::type_resolution::EnumTable::default(),
        },
        &mut diagnostics,
    );

    assert!(
        diagnostics.is_empty(),
        "Type::Error arg must not produce diagnostics (anti-cascade), got: {:?}",
        diagnostics
    );
}

/// (d) Bare trait param + `Type::TypeParam` (non-literal ValueRef) arg → zero
/// diagnostics. An unresolved generic type variable forwarded to a trait param
/// routes through the literal walker (`check_leaf_trait_conformance`); it is
/// unverifiable here, not non-conforming, so it must be skipped rather than emit a
/// false-positive `TypeNotConformingToTrait` (esc-4081 amend,
/// reviewer_comprehensive robustness_false_positive).
#[test]
fn fn_arg_conformance_type_param_arg_skipped() {
    let template_registry: HashMap<String, &TopologyTemplate> = HashMap::new();
    let dj = marker_trait("DrivingJoint");
    let trait_registry: HashMap<String, &CompiledTrait> = [("DrivingJoint", &dj)]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v))
        .collect();

    // A non-literal arg (ValueRef) whose result_type is an unresolved type param.
    let compiled_arg = CompiledExpr::value_ref(
        ValueCellId::new("Test", "inner"),
        Type::TypeParam("T".to_string()),
    );
    let mut diagnostics: Vec<Diagnostic> = vec![];
    check_fn_arg_conformance(
        &Type::TraitObject("DrivingJoint".to_string()),
        "joint",
        &compiled_arg,
        SourceSpan::empty(0),
        ConformanceRegistries {
            templates: &template_registry,
            traits: &trait_registry,
            enum_defs: &crate::type_resolution::EnumTable::default(),
        },
        &mut diagnostics,
    );

    assert!(
        diagnostics.is_empty(),
        "an unresolved TypeParam arg must not produce a conformance diagnostic \
         (unverifiable, not non-conforming), got: {:?}",
        diagnostics
    );
}

/// (e) Wrapper trait param `Option<DrivingJoint>` + `Option<TypeParam>`
/// (non-literal ValueRef) arg → zero diagnostics. The wrapper case routes through
/// the type-level walker (`walk_param_against_arg_type`); its `TypeParam` leaf must
/// be skipped for the same reason as the bare case above.
#[test]
fn fn_arg_conformance_wrapped_type_param_arg_skipped() {
    let template_registry: HashMap<String, &TopologyTemplate> = HashMap::new();
    let dj = marker_trait("DrivingJoint");
    let trait_registry: HashMap<String, &CompiledTrait> = [("DrivingJoint", &dj)]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v))
        .collect();

    // Non-literal `Option<T>` ValueRef against an `Option<DrivingJoint>` param.
    let compiled_arg = CompiledExpr::value_ref(
        ValueCellId::new("Test", "inner"),
        Type::Option(Box::new(Type::TypeParam("T".to_string()))),
    );
    let mut diagnostics: Vec<Diagnostic> = vec![];
    check_fn_arg_conformance(
        &Type::Option(Box::new(Type::TraitObject("DrivingJoint".to_string()))),
        "joint",
        &compiled_arg,
        SourceSpan::empty(0),
        ConformanceRegistries {
            templates: &template_registry,
            traits: &trait_registry,
            enum_defs: &crate::type_resolution::EnumTable::default(),
        },
        &mut diagnostics,
    );

    assert!(
        diagnostics.is_empty(),
        "an unresolved Option<TypeParam> arg must not produce a conformance \
         diagnostic (unverifiable, not non-conforming), got: {:?}",
        diagnostics
    );
}

// ── task-4584 step-1: walk_param_against_arg_type StructureRef leaf arm ──

/// RED until step-2 (impl): `walk_param_against_arg_type` currently falls
/// through the `_` arm silently for `Type::StructureRef` params, so no
/// diagnostic is emitted even for clear mismatches like String-arg vs Part-param.
///
/// (a) String-typed arg against StructureRef("Part") param → exactly one
///     `TypeNotConformingToStructureRef`.
#[test]
fn structureref_param_rejects_string_arg() {
    let template_registry: HashMap<String, &TopologyTemplate> = HashMap::new();
    let trait_registry: HashMap<String, &CompiledTrait> = HashMap::new();
    let compiled_arg = CompiledExpr::value_ref(ValueCellId::new("Test", "x"), Type::String);
    let mut diagnostics: Vec<Diagnostic> = vec![];
    check_fn_arg_conformance(
        &Type::StructureRef("Part".to_string()),
        "part",
        &compiled_arg,
        SourceSpan::empty(0),
        ConformanceRegistries {
            templates: &template_registry,
            traits: &trait_registry,
            enum_defs: &crate::type_resolution::EnumTable::default(),
        },
        &mut diagnostics,
    );
    assert_eq!(
        diagnostics.len(),
        1,
        "expected exactly 1 TypeNotConformingToStructureRef diagnostic for String arg \
         against Part param, got {}: {:?}",
        diagnostics.len(),
        diagnostics,
    );
    let d = &diagnostics[0];
    assert_eq!(d.severity, Severity::Error);
    assert_eq!(
        d.code,
        Some(DiagnosticCode::TypeNotConformingToStructureRef),
        "expected TypeNotConformingToStructureRef, got {:?}",
        d.code,
    );
}

/// (b) Matching `StructureRef("Part")` arg against `StructureRef("Part")`
///     param → ZERO diagnostics (identity passes).
#[test]
fn structureref_param_accepts_same_structureref_arg() {
    let template_registry: HashMap<String, &TopologyTemplate> = HashMap::new();
    let trait_registry: HashMap<String, &CompiledTrait> = HashMap::new();
    let compiled_arg = CompiledExpr::value_ref(
        ValueCellId::new("Test", "x"),
        Type::StructureRef("Part".to_string()),
    );
    let mut diagnostics: Vec<Diagnostic> = vec![];
    check_fn_arg_conformance(
        &Type::StructureRef("Part".to_string()),
        "part",
        &compiled_arg,
        SourceSpan::empty(0),
        ConformanceRegistries {
            templates: &template_registry,
            traits: &trait_registry,
            enum_defs: &crate::type_resolution::EnumTable::default(),
        },
        &mut diagnostics,
    );
    assert_eq!(
        diagnostics.len(),
        0,
        "expected ZERO diagnostics for Part arg vs Part param (identity), \
         got {}: {:?}",
        diagnostics.len(),
        diagnostics,
    );
}

/// (c) Different `StructureRef("Other")` arg against `StructureRef("Part")`
///     param → exactly one `TypeNotConformingToStructureRef` (nominal mismatch).
#[test]
fn structureref_param_rejects_different_structureref_arg() {
    let template_registry: HashMap<String, &TopologyTemplate> = HashMap::new();
    let trait_registry: HashMap<String, &CompiledTrait> = HashMap::new();
    let compiled_arg = CompiledExpr::value_ref(
        ValueCellId::new("Test", "x"),
        Type::StructureRef("Other".to_string()),
    );
    let mut diagnostics: Vec<Diagnostic> = vec![];
    check_fn_arg_conformance(
        &Type::StructureRef("Part".to_string()),
        "part",
        &compiled_arg,
        SourceSpan::empty(0),
        ConformanceRegistries {
            templates: &template_registry,
            traits: &trait_registry,
            enum_defs: &crate::type_resolution::EnumTable::default(),
        },
        &mut diagnostics,
    );
    assert_eq!(
        diagnostics.len(),
        1,
        "expected exactly 1 TypeNotConformingToStructureRef for Other vs Part, \
         got {}: {:?}",
        diagnostics.len(),
        diagnostics,
    );
    let d = &diagnostics[0];
    assert_eq!(d.severity, Severity::Error);
    assert_eq!(
        d.code,
        Some(DiagnosticCode::TypeNotConformingToStructureRef),
        "expected TypeNotConformingToStructureRef, got {:?}",
        d.code,
    );
}

/// (d) `Type::TypeParam` and `Type::Error` args against a `StructureRef`
///     param → ZERO diagnostics (anti-cascade / unverifiable skip).
#[test]
fn structureref_param_skips_typeparam_and_error_args() {
    let template_registry: HashMap<String, &TopologyTemplate> = HashMap::new();
    let trait_registry: HashMap<String, &CompiledTrait> = HashMap::new();

    // Type::TypeParam — unresolved generic, skip.
    let typeparam_arg = CompiledExpr::value_ref(
        ValueCellId::new("Test", "x"),
        Type::TypeParam("T".to_string()),
    );
    let mut diagnostics: Vec<Diagnostic> = vec![];
    check_fn_arg_conformance(
        &Type::StructureRef("Part".to_string()),
        "part",
        &typeparam_arg,
        SourceSpan::empty(0),
        ConformanceRegistries {
            templates: &template_registry,
            traits: &trait_registry,
            enum_defs: &crate::type_resolution::EnumTable::default(),
        },
        &mut diagnostics,
    );
    assert_eq!(
        diagnostics.len(),
        0,
        "TypeParam arg must emit ZERO diagnostics (unverifiable), \
         got {}: {:?}",
        diagnostics.len(),
        diagnostics,
    );

    // Type::Error — anti-cascade, check_fn_arg_conformance returns early.
    let error_arg = CompiledExpr::value_ref(ValueCellId::new("Test", "y"), Type::Error);
    let mut diagnostics2: Vec<Diagnostic> = vec![];
    check_fn_arg_conformance(
        &Type::StructureRef("Part".to_string()),
        "part",
        &error_arg,
        SourceSpan::empty(0),
        ConformanceRegistries {
            templates: &template_registry,
            traits: &trait_registry,
            enum_defs: &crate::type_resolution::EnumTable::default(),
        },
        &mut diagnostics2,
    );
    assert_eq!(
        diagnostics2.len(),
        0,
        "Type::Error arg must emit ZERO diagnostics (anti-cascade early return), \
         got {}: {:?}",
        diagnostics2.len(),
        diagnostics2,
    );
}

/// Pin the intentional leniency in `check_param_default_conformance` for the
/// `Type::StructureRef` arm: a `StructureRef("Other")` effective type in the
/// default expression is conservatively **skipped** (zero diagnostics), even
/// though the param's declared cell_type is `StructureRef("Part")`.
///
/// ## Why this is intentional
///
/// In Reify, a concrete structure type used as a default for a param that is
/// declared with a *different* structure name is not necessarily incompatible —
/// structural compatibility is assessed at evaluation time, not by a nominal
/// name comparison alone (e.g. `param material : Material = Steel_AISI_1045()`
/// is a common valid pattern).  The `check_param_default_conformance` arm
/// therefore skips StructureRef effective types and only rejects clearly
/// incompatible *primitive* types (String, Int, …).
///
/// This contrasts with the constructor-arg path (`walk_param_against_arg_type`
/// StructureRef arm) which uses `type_compatible` and does reject a
/// `StructureRef("Other")` arg for a `StructureRef("Part")` param.  The two
/// paths are deliberately asymmetric on this case; this test pins that gap so
/// any future tightening is made consciously.
#[test]
fn structureref_param_default_with_different_structureref_silently_accepted() {
    // Build a Param cell: `param part : Part = <expr of type Other>`.
    let param_cell = ValueCellDecl {
        id: ValueCellId::new("Test", "part"),
        kind: ValueCellKind::Param,
        visibility: Visibility::Private,
        is_aux: false,
        cell_type: Type::StructureRef("Part".to_string()),
        default_expr: Some(CompiledExpr::value_ref(
            ValueCellId::new("OtherStruct", "instance"),
            Type::StructureRef("Other".to_string()),
        )),
        solver_hints: vec![],
        span: SourceSpan::empty(0),
    };
    let template = minimal_template("Test", vec![param_cell]);
    let diagnostics = param_default_diagnostics(&template, &RejectedParamDefaults::default());
    assert_eq!(
        diagnostics.len(),
        0,
        "StructureRef default for StructureRef param with different name must emit \
         ZERO diagnostics (intentional leniency — not a primitive mismatch), \
         got {}: {:?}",
        diagnostics.len(),
        diagnostics,
    );
}

/// Task 7174: a port-body param default (`CompiledPort.members`) must reach
/// the SAME `check_param_default_conformance` walk as a top-level
/// `value_cells` param default.
///
/// `template.value_cells` and `template.ports[].members` are disjoint lists
/// (deliberately — see `param_default_cells`'s doc comment). Before the fix,
/// `check_param_default_conformance` walked only `value_cells`, so pushing a
/// `Geometry` param cell onto `template.ports` instead of `template.value_cells`
/// made it invisible to the walk: RED (zero diagnostics) until
/// `param_default_cells` chains `template.ports[].members` in.
///
/// Its integration twin `port_member_geometry_param_default_errors`
/// (`harness_structure_declarations`) proves the same diagnostic end-to-end from
/// real source, so this probe is not here for the diagnostic — it is here for
/// the ROUTE. Constructing the cell on `ports[].members` and nowhere else is
/// the only way to distinguish "the chain reached the port list" from "the
/// producer merged port members into `value_cells` after all", and that second
/// shape is a regression of the disjointness the GUI / `set_parameter` /
/// `find_param_default_expr` consumers depend on, which the integration probe
/// would happily stay green through.
#[test]
fn port_member_param_default_reaches_conformance_walk() {
    let region_cell = ValueCellDecl {
        id: ValueCellId::new("Test", "mount.region"),
        kind: ValueCellKind::Param,
        visibility: Visibility::Private,
        is_aux: false,
        cell_type: Type::Geometry,
        default_expr: Some(CompiledExpr::literal(
            reify_ir::Value::Real(5.0),
            Type::Scalar {
                dimension: DimensionVector::LENGTH,
            },
        )),
        solver_hints: vec![],
        span: SourceSpan::new(10, 20),
    };
    let mut template = minimal_template("Test", vec![]);
    template.ports.push(CompiledPort {
        name: "mount".to_string(),
        direction: reify_core::PortDirection::Bidi,
        type_name: "P".to_string(),
        members: vec![region_cell],
        constraints: vec![],
        frame_expr: None,
        is_priv: false,
    });

    let diagnostics = param_default_diagnostics(&template, &RejectedParamDefaults::default());
    assert_eq!(
        diagnostics.len(),
        1,
        "port-member param default must reach the conformance walk and emit exactly \
         one diagnostic, got {}: {:?}",
        diagnostics.len(),
        diagnostics,
    );
    assert!(
        diagnostics[0].message.contains("mount.region"),
        "message must name the composite port-member param 'mount.region', got: {:?}",
        diagnostics[0].message
    );
}

fn geometry_cell_with_scalar_default(member: &str, span: SourceSpan) -> ValueCellDecl {
    ValueCellDecl {
        id: ValueCellId::new("Test", member),
        kind: ValueCellKind::Param,
        visibility: Visibility::Private,
        is_aux: false,
        cell_type: Type::Geometry,
        default_expr: Some(CompiledExpr::literal(
            reify_ir::Value::Real(5.0),
            Type::dimensionless_scalar(),
        )),
        solver_hints: vec![],
        span,
    }
}

fn param_default_diagnostics(
    template: &TopologyTemplate,
    rejected_at_declaration: &RejectedParamDefaults,
) -> Vec<Diagnostic> {
    let template_registry: HashMap<String, &TopologyTemplate> = HashMap::new();
    let trait_registry: HashMap<String, &CompiledTrait> = HashMap::new();
    let mut diagnostics: Vec<Diagnostic> = vec![];
    check_param_default_conformance(
        template,
        ConformanceRegistries {
            templates: &template_registry,
            traits: &trait_registry,
            enum_defs: &crate::type_resolution::EnumTable::default(),
        },
        rejected_at_declaration,
        &mut diagnostics,
    );
    diagnostics
}

/// The `rejected_at_declaration` skip is per cell: of two equally mistaken
/// defaults in one template, only the recorded one is skipped, and the
/// other is still judged.
#[test]
fn rejected_at_declaration_skips_only_the_cell_with_that_span() {
    let rejected_cell = geometry_cell_with_scalar_default("rejected", SourceSpan::new(10, 20));
    let mut rejected = RejectedParamDefaults::default();
    rejected.record(&rejected_cell);
    let template = minimal_template(
        "Test",
        vec![
            rejected_cell,
            geometry_cell_with_scalar_default("judged", SourceSpan::new(30, 40)),
        ],
    );

    let diagnostics = param_default_diagnostics(&template, &rejected);
    assert_eq!(diagnostics.len(), 1, "got: {diagnostics:?}");
    assert!(
        diagnostics[0].message.contains("'judged'"),
        "the cell outside the set must still be judged, got: {:?}",
        diagnostics[0].message
    );
}

/// A cell that shares only its span with a recorded rejection (a trait
/// default injected from another file) is still judged.
#[test]
fn rejected_at_declaration_does_not_skip_a_cell_that_only_shares_its_span() {
    let shared_span = SourceSpan::new(10, 20);
    let rejected_cell = geometry_cell_with_scalar_default("rejected", shared_span);
    let mut rejected = RejectedParamDefaults::default();
    rejected.record(&rejected_cell);
    let template = minimal_template(
        "Test",
        vec![
            rejected_cell,
            geometry_cell_with_scalar_default("injected", shared_span),
        ],
    );

    let diagnostics = param_default_diagnostics(&template, &rejected);
    assert_eq!(diagnostics.len(), 1, "got: {diagnostics:?}");
    assert!(
        diagnostics[0].message.contains("'injected'"),
        "the span-sharing cell must still be judged, got: {:?}",
        diagnostics[0].message
    );
}

// ── task-4622: walk_param_against_arg_type Vector leaf arm ───────────────

/// (a) Bare scalar arg against `Vector3<Length>` param →
/// exactly one `TypeNotConformingToVector` Error.
///
/// RED until S4 adds the `Type::Vector` arm to `walk_param_against_arg_type`.
#[test]
fn vector_param_rejects_scalar_arg() {
    let template_registry: HashMap<String, &TopologyTemplate> = HashMap::new();
    let trait_registry: HashMap<String, &CompiledTrait> = HashMap::new();
    // Bare Real scalar: `1.0`
    let compiled_arg =
        CompiledExpr::literal(reify_ir::Value::Real(1.0), Type::dimensionless_scalar());
    let param_type = Type::vec3(Type::Scalar {
        dimension: DimensionVector::LENGTH,
    });
    let mut diagnostics: Vec<Diagnostic> = vec![];
    check_fn_arg_conformance(
        &param_type,
        "axis",
        &compiled_arg,
        SourceSpan::empty(0),
        ConformanceRegistries {
            templates: &template_registry,
            traits: &trait_registry,
            enum_defs: &crate::type_resolution::EnumTable::default(),
        },
        &mut diagnostics,
    );
    assert_eq!(
        diagnostics.len(),
        1,
        "expected exactly 1 TypeNotConformingToVector diagnostic for scalar arg \
         against Vector3<Length> param, got {}: {:?}",
        diagnostics.len(),
        diagnostics,
    );
    let d = &diagnostics[0];
    assert_eq!(d.severity, Severity::Error);
    assert_eq!(
        d.code,
        Some(DiagnosticCode::TypeNotConformingToVector),
        "expected TypeNotConformingToVector, got {:?}",
        d.code,
    );
}

/// (b) A dimensionless `Vector{n:3}` arg at a `Vector3<Length>` param is one
/// `ArgTypeMismatch`: V2 (task 9568, Leo, esc-8739-2). Rule and rationale:
/// the "Point / Vector quantity-slot convention" section of
/// `crates/reify-core/src/ty.rs`.
#[test]
fn vector_param_rejects_dimensionless_vector_arg() {
    assert_quantity_slot_conflict(
        Type::vec3(Type::Scalar {
            dimension: DimensionVector::LENGTH,
        }),
        // A dimensionless Vec3 arg: `vec3(0.0, 0.0, 1.0)` compiles to Vector{n:3, Real}.
        Type::Vector {
            n: 3,
            quantity: Box::new(Type::dimensionless_scalar()),
        },
        "axis",
        "Scalar[m]",
        "Real",
        "a dimensionless Vector3 arg at a Vector3<Length> param must be REJECTED: a \
         dimensionless slot names DIMENSIONLESS on the arg side too (task 9568, V2).",
    );
}

/// (c) A `Vector{n:2}` (vec2) arg against `Vector3<Length>` param →
/// exactly one `TypeNotConformingToVector` Error (arity mismatch).
///
/// Locks the arity-check added in the amendment pass: shape-based conformance now
/// also requires matching `n` for `Type::Vector` args. `vec2` is a real mismatch
/// for a `vec3`-typed param and must be rejected at compile time.
///
/// This probe builds its `Type::Vector { n: 2, .. }` by hand, so it reaches the
/// walker without depending on `math_fn_result_type`'s name-suffix `n` inference.
/// The `.ri` twin that DOES depend on that inference, and so is the one that would
/// notice it ceasing to produce a `Type::Vector { n: 2, .. }` at all, is
/// `vec2_arg_at_vector3_param_errors_arity_type_not_conforming`
/// (`struct_ctor_field_conformance_tests.rs`). Sibling of
/// `point_param_rejects_wrong_arity_point_arg`.
#[test]
fn vector_param_rejects_wrong_arity_vector_arg() {
    let template_registry: HashMap<String, &TopologyTemplate> = HashMap::new();
    let trait_registry: HashMap<String, &CompiledTrait> = HashMap::new();
    // A vec2 arg: Vector{n:2, dimensionless} — correct shape, wrong arity.
    let compiled_arg = CompiledExpr::value_ref(
        ValueCellId::new("Test", "v"),
        Type::Vector {
            n: 2,
            quantity: Box::new(Type::dimensionless_scalar()),
        },
    );
    let param_type = Type::vec3(Type::Scalar {
        dimension: DimensionVector::LENGTH,
    });
    let mut diagnostics: Vec<Diagnostic> = vec![];
    check_fn_arg_conformance(
        &param_type,
        "axis",
        &compiled_arg,
        SourceSpan::empty(0),
        ConformanceRegistries {
            templates: &template_registry,
            traits: &trait_registry,
            enum_defs: &crate::type_resolution::EnumTable::default(),
        },
        &mut diagnostics,
    );
    assert_eq!(
        diagnostics.len(),
        1,
        "expected exactly 1 TypeNotConformingToVector for Vector2 arg vs \
         Vector3<Length> param (arity mismatch), got {}: {:?}",
        diagnostics.len(),
        diagnostics,
    );
    let d = &diagnostics[0];
    assert_eq!(d.severity, Severity::Error);
    assert_eq!(
        d.code,
        Some(DiagnosticCode::TypeNotConformingToVector),
        "expected TypeNotConformingToVector, got {:?}",
        d.code,
    );
}

/// The `Type::Point` arm's sibling of
/// `vector_param_rejects_dimensionless_vector_arg`: a DIMENSIONLESS
/// `Point{n:3}` arg at a `Point3<Length>` param is one `ArgTypeMismatch`
/// (task 9568, V2).
#[test]
fn point_param_rejects_dimensionless_point_arg() {
    assert_quantity_slot_conflict(
        Type::point3(Type::Scalar {
            dimension: DimensionVector::LENGTH,
        }),
        Type::Point {
            n: 3,
            quantity: Box::new(Type::dimensionless_scalar()),
        },
        "origin",
        "Scalar[m]",
        "Real",
        "a dimensionless Point3 arg at a Point3<Length> param must be REJECTED: a \
         dimensionless slot names DIMENSIONLESS on the arg side too (task 9568, V2).",
    );
}

/// CROSS-DIMENSION leg of the `Type::Point` arm (task 5766): a `Point{n:3}`
/// arg whose quantity slot names a CONCRETE dimension different from the
/// param's is exactly one `ArgTypeMismatch`.
///
/// Constructed as a direct `Type` so the probe reaches the walker without
/// depending on `math_fn_result_type`'s agreeing-components quantity
/// inference — NOT because a `.ri` source cannot produce a dimensioned
/// `Type::Point` arg. That older premise expired when task 5344
/// (`3c4ee5e9ac`) claimed `point3` / `point2` into the math construction
/// family; it must not be re-asserted.
///
/// The `.ri` twin of this exact cell is
/// `point3_cross_dimension_at_dimensioned_point_param_warns_arg_type_mismatch`
/// (`struct_ctor_field_conformance_tests.rs`, ctor path, `Severity::Error`
/// since δ / task #5306).
/// Pinning BOTH seams matters because they reach this arm by different
/// routes — a hand-built `Type` here, versus a `FunctionCall`'s inferred
/// `result_type` there — so this probe holds the walker's rule whatever the
/// inference chain does, while only the `.ri` fixture would notice that
/// chain ceasing to produce a dimensioned `Type::Point` at all. This is the
/// same two-seams shape `vector_param_rejects_cross_dimension_vector_arg`
/// states one arm over.
///
/// The value-cell route (`let p = point3(…); Anchor(origin: p)`) is a THIRD
/// entry point and NOTHING here stands in for it — this probe builds no
/// `CompiledExpr` at all. It is pinned by its own fixture,
/// `point3_cross_dimension_via_let_at_dimensioned_point_param_errors_arg_type_mismatch`.
///
/// `point_param_rejects_dimensionless_point_arg` directly above pins the
/// dimensionless arg; this one pins two concrete dimensions that differ.
#[test]
fn point_param_rejects_cross_dimension_point_arg() {
    assert_quantity_slot_conflict(
        Type::point3(Type::Scalar {
            dimension: DimensionVector::LENGTH,
        }),
        Type::Point {
            n: 3,
            quantity: Box::new(Type::Scalar {
                dimension: DimensionVector::MASS,
            }),
        },
        "origin",
        "Scalar[m]",
        "Scalar[kg]",
        "a Point3<Mass> arg at a Point3<Length> param must be REJECTED — both sides name a \
         concrete dimension and they disagree (task 5766).",
    );
}

/// CROSS-DIMENSION leg of the `Type::Vector` arm at the direct-`Type` seam
/// (task 5766), sibling of `point_param_rejects_cross_dimension_point_arg`.
///
/// The `.ri` seam for the same rule is
/// `vec3_cross_dimension_at_dimensioned_vector_param_errors_arg_type_mismatch`
/// in `struct_ctor_field_conformance_tests.rs`. Pinning BOTH seams matters
/// because they reach the arm by different routes — a hand-built `Type`
/// here, versus a `FunctionCall`'s inferred `result_type` there — so this
/// probe holds the walker's rule whatever the inference chain does.
///
/// The code assertion is the load-bearing half: a quantity conflict must
/// route to `ArgTypeMismatch`, NOT to this arm's bespoke
/// `TypeNotConformingToVector`, which keeps owning ARITY/FAMILY failures only
/// (`vector_param_rejects_wrong_arity_vector_arg` pins that side).
#[test]
fn vector_param_rejects_cross_dimension_vector_arg() {
    assert_quantity_slot_conflict(
        Type::vec3(Type::Scalar {
            dimension: DimensionVector::LENGTH,
        }),
        Type::Vector {
            n: 3,
            quantity: Box::new(Type::Scalar {
                dimension: DimensionVector::MASS,
            }),
        },
        "axis",
        "Scalar[m]",
        "Scalar[kg]",
        "a Vector3<Mass> arg at a Vector3<Length> param must be REJECTED — both sides name a \
         concrete dimension and they disagree (task 5766) — and the QUANTITY conflict must \
         route to ArgTypeMismatch, leaving TypeNotConformingToVector owning ARITY/FAMILY only.",
    );
}

/// Run `arg_ty` against `param_type` on the empty-registry
/// `check_fn_arg_conformance` entry point and return whatever it emitted.
///
/// Every probe of the QUANTITY-SLOT rule (tasks 5766 / 6159) reaches the
/// walker through here, via [`assert_quantity_slot_clean`] or
/// [`assert_quantity_slot_conflict`] — accepting and rejecting legs alike —
/// so a future change to how they reach it is made in one place. The
/// hand-rolled `check_fn_arg_conformance` call sites remaining in this module
/// pin a DIFFERENT rule (the task 5465 family/arity checks, whose
/// expectations are `TypeNotConformingToVector` rather than a quantity
/// conflict) and are deliberately not routed here.
fn quantity_slot_diags(param_type: Type, arg_ty: Type, arg_name: &str) -> Vec<Diagnostic> {
    let template_registry: HashMap<String, &TopologyTemplate> = HashMap::new();
    let trait_registry: HashMap<String, &CompiledTrait> = HashMap::new();
    let compiled_arg = CompiledExpr::value_ref(ValueCellId::new("Test", "a"), arg_ty);
    let mut diagnostics: Vec<Diagnostic> = vec![];
    check_fn_arg_conformance(
        &param_type,
        arg_name,
        &compiled_arg,
        SourceSpan::empty(0),
        ConformanceRegistries {
            templates: &template_registry,
            traits: &trait_registry,
            enum_defs: &crate::type_resolution::EnumTable::default(),
        },
        &mut diagnostics,
    );
    diagnostics
}

/// Assert that `arg_ty` at `param_type` produces NO diagnostic — the
/// accepting half of the task 5766 boundary fences.
fn assert_quantity_slot_clean(param_type: Type, arg_ty: Type, arg_name: &str, why: &str) {
    let diagnostics = quantity_slot_diags(param_type, arg_ty, arg_name);
    assert_eq!(
        diagnostics.len(),
        0,
        "{why}\ngot {} diagnostic(s): {:?}",
        diagnostics.len(),
        diagnostics,
    );
}

/// Rejecting sibling of [`assert_quantity_slot_clean`]: assert that `arg_ty`
/// at `param_type` produces exactly one `ArgTypeMismatch`, at
/// `Severity::Error`, naming `expected_param_quantity` after
/// `requires quantity` and `expected_arg_quantity` after `has quantity`.
/// Returns the diagnostics so a probe can pin more without compiling twice.
///
/// EVERY pair in this signature runs PARAM-then-ARG — the two `Type`s, then
/// the two expected quantity renderings — so a call site reads in one
/// direction top to bottom and the strings cannot silently run counter to the
/// types directly above them.
///
/// The two renderings are the DISCRIMINATING part of the message and are
/// written by hand at each probe rather than derived from the `Type`s under
/// test: an expectation computed by the same extraction the emitter uses
/// could not detect a transposition. They also pin the QUANTITY phrasing that
/// separates this emitter from `emit_arg_type_mismatch`. The label
/// expectation IS derived from those same two hand-written quantities — a
/// fixed two-slot rendering, so a transposition still swaps both
/// substitutions — and the WHOLE message is pinned exactly once, by
/// `dimensionless_quantity_param_rejects_dimensioned_vector_arg`, whose two
/// quantities differ asymmetrically (`Scalar[m]` vs `Real`) so a
/// transposition there cannot render as a no-op.
///
/// For a probe whose types are WRAPPERS (the `List<Vector3<…>>` recursion
/// probe), the quantities named are the INNER ones the rule fires on.
///
/// This pins the fn-call entry point this scaffold drives, which sets
/// `Severity::Error`. The ctor entry sets [`CTOR_FIELD_CONFORMANCE_SEVERITY`]
/// instead (Warning at α, `Error` since δ / task #5306, so the two entries no
/// longer split on severity) and is pinned by the `.ri` fixtures in
/// `struct_ctor_field_conformance_tests.rs`.
fn assert_quantity_slot_conflict(
    param_type: Type,
    arg_ty: Type,
    arg_name: &str,
    expected_param_quantity: &str,
    expected_arg_quantity: &str,
    why: &str,
) -> Vec<Diagnostic> {
    let diagnostics = quantity_slot_diags(param_type, arg_ty, arg_name);
    assert_eq!(
        diagnostics.len(),
        1,
        "{why}\ngot {} diagnostic(s): {:?}",
        diagnostics.len(),
        diagnostics,
    );
    assert_eq!(
        diagnostics[0].code,
        Some(DiagnosticCode::ArgTypeMismatch),
        "{why}\na quantity conflict must route to ArgTypeMismatch, got {:?}",
        diagnostics[0].code,
    );
    assert_eq!(
        diagnostics[0].severity,
        Severity::Error,
        "{why}\nthe fn-call entry point sets Severity::Error (the ctor entry sets the \
         CTOR_FIELD_CONFORMANCE_SEVERITY knob, Error since δ); the quantity rule inherits \
         whichever the walk was entered with. Got {:?}",
        diagnostics[0].severity,
    );
    // The message must name the QUANTITY slots, not just the whole types: at
    // the Matrix/Tensor arm the family/arity difference the whole-type
    // rendering leads with (`Tensor2x3` vs `Matrix3x3`) is exactly what this
    // arm ACCEPTS, so it points the reader away from the actual cause.
    //
    // The two anchored fragments below are what DISCRIMINATES a correct
    // emission from a transposed one; the surrounding prose is pinned whole
    // exactly once, at the flagship probe named in this fn's doc.
    let has_quantity = format!("has quantity '{expected_arg_quantity}'");
    let requires_quantity = format!("requires quantity '{expected_param_quantity}'");
    assert!(
        diagnostics[0].message.contains(&has_quantity)
            && diagnostics[0].message.contains(&requires_quantity),
        "{why}\nthe message must name the ARG's quantity slot after `has quantity` \
         ({has_quantity:?}) and the PARAM's after `requires quantity` \
         ({requires_quantity:?}) — transposed, it reads as the exact opposite of the rule \
         that fired. Got: {:?}",
        diagnostics[0].message,
    );
    assert_eq!(
        diagnostics[0].labels.len(),
        1,
        "{why}\nthe quantity diagnostic carries exactly one span label, got {:?}",
        diagnostics[0].labels,
    );
    assert_eq!(
        diagnostics[0].labels[0].message,
        format!(
            "quantity mismatch: expected '{expected_param_quantity}', \
             got '{expected_arg_quantity}'"
        ),
        "{why}\nthe label must name the PARAM slot as `expected` and the ARG slot as `got` — \
         transposed, it reads as the exact opposite of the rule that fired",
    );
    diagnostics
}

/// FENCE (a-i), task 5766 unknown-ness boundary: a dimension-GENERIC param
/// slot accepts a concretely-dimensioned arg.
///
/// `Vec3<Q: Dimension>` in `stdlib/trajectory.ri` resolves its quantity to
/// `Type::ScalarParam("Q")`. A generic slot names no dimension, so there is
/// nothing to conflict with and the rule must stay silent — otherwise every
/// instantiation of a dimension-generic vector wrapper would warn.
#[test]
fn generic_quantity_param_accepts_dimensioned_vector_arg() {
    assert_quantity_slot_clean(
        Type::vec3(Type::ScalarParam("Q".to_string())),
        Type::Vector {
            n: 3,
            quantity: Box::new(Type::Scalar {
                dimension: DimensionVector::LENGTH,
            }),
        },
        "axis",
        "a Vector3<Length> arg at a dimension-GENERIC Vector3<Scalar<Q>> param must stay \
         CLEAN — a ScalarParam slot names no dimension on either side (D4-5), so there is \
         nothing to conflict with (task 5766; task 9568's V2 covers Scalar and Int, not a \
         ScalarParam).",
    );
}

/// FENCE (a-ii), the SAME boundary in the opposite direction: a concretely
/// dimensioned param slot accepts a dimension-GENERIC arg.
///
/// Pinned separately from (a-i) because a rule that compared only one side
/// against `None` would pass (a-i) and fail here. Together they pin that
/// [`crate::type_acceptance::quantity_verdict`] requires BOTH sides to name a dimension —
/// which is also how the `is_numeric_scalar_leaf` unknown-ness fence
/// (D4-5) survives at these arms.
#[test]
fn dimensioned_quantity_param_accepts_generic_vector_arg() {
    assert_quantity_slot_clean(
        Type::vec3(Type::Scalar {
            dimension: DimensionVector::LENGTH,
        }),
        Type::Vector {
            n: 3,
            quantity: Box::new(Type::ScalarParam("Q".to_string())),
        },
        "axis",
        "a dimension-GENERIC Vector3<Scalar<Q>> arg at a Vector3<Length> param must stay \
         CLEAN — the rule requires BOTH sides to name a concrete dimension before it can \
         fire (task 5766); widening it here would re-open the D4-5 unknown-ness hole.",
    );
}

/// THE PARAM-SIDE RULING (task 6159): a DIMENSIONLESS param slot REJECTS a
/// concretely-dimensioned arg.
///
/// The mirror of `vector_param_rejects_dimensionless_vector_arg` (task 9568,
/// V2); (a-i)/(a-ii) keep the rule silent when either side names a
/// `ScalarParam`. On the param side `.ri` REQUIRES the quantity type-arg
/// (`type_resolution.rs`'s `Vector3`/`Matrix`/`Tensor` arities), so a param's
/// slot is always a WRITTEN DECLARATION and never `infer_type()` output —
/// there is no absent spelling that could silently default to dimensionless.
/// Post task 5848 (merged), `Vector3<Dimensionless>` on a direction field is
/// a deliberate assertion of unit-lessness rather than a grammar workaround,
/// so a `Vector3<Length>` arg there is a real error.
///
/// Ruling and its basis: `crates/reify-core/src/ty.rs`. The ctor-path `.ri`
/// twin of this same cell is
/// `vec3_dimensioned_at_dimensionless_vector_param_warns_arg_type_mismatch`
/// (`struct_ctor_field_conformance_tests.rs`), at `Severity::Error` since
/// δ / task #5306 — so the two paths no longer split on severity.
#[test]
fn dimensionless_quantity_param_rejects_dimensioned_vector_arg() {
    let diagnostics = assert_quantity_slot_conflict(
        Type::vec3(Type::dimensionless_scalar()),
        Type::Vector {
            n: 3,
            quantity: Box::new(Type::Scalar {
                dimension: DimensionVector::LENGTH,
            }),
        },
        "direction",
        "Real",
        "Scalar[m]",
        "a Vector3<Length> arg at a DIMENSIONLESS Vector3<Dimensionless> param must be \
         REJECTED (task 6159) — a param's quantity slot is a written declaration, never an \
         erasure, so `Dimensionless` there asserts unit-lessness. Its arg-side mirror is \
         `vector_param_rejects_dimensionless_vector_arg` (task 9568).",
    );
    // The ONE whole-message pin for `emit_quantity_conflict`'s rendering
    // — see `assert_quantity_slot_conflict`'s doc for why it is here and only
    // here. This probe is chosen because its two quantities differ
    // ASYMMETRICALLY (`Scalar[m]` arg, `Real` param), so a transposition
    // anywhere in the rendering cannot come out as a no-op. Every other probe
    // asserts the two discriminating fragments only, so a rewording of the
    // surrounding prose is a ONE-site edit.
    //
    // Note "the compared shape … is otherwise accepted at …", not "the arg
    // type … at param type …": on the wrapper recursion the pair named is the
    // ELEMENT pair, which is not what the user wrote
    // (`list_wrapped_vector_param_rejects_cross_dimension_element`).
    assert_eq!(
        diagnostics[0].message,
        "argument 'direction' has quantity 'Scalar[m]' but param 'direction' requires \
         quantity 'Real' (the compared shape 'Vector3<Scalar[m]>' is otherwise accepted at \
         'Vector3<Real>'; only the quantity slot disagrees)",
        "the quantity diagnostic's WHOLE rendering is pinned here (and only here): it must \
         name the arg's quantity after `has quantity`, the param's after `requires \
         quantity`, and claim ACCEPTANCE of the compared shape rather than shape EQUALITY \
         — two of the three arms reach it with a genuinely different shape.",
    );
}

/// THE PARAM-SIDE RULING (task 6159) at the `Matrix`/`Tensor` arm.
///
/// [`crate::type_acceptance::quantity_verdict`] is shared by all three shape arms, but the
/// ruling's new cell was pinned only at the `Vector` one, and
/// `crates/reify-core/src/ty.rs` asserts a consequence specific to THIS arm:
/// a dimensioned `matrix(…)` at a `Matrix<M, N, Dimensionless>` param is
/// rejected, where before only a dimensioned param slot could trip it. That
/// claim is only true if this arm actually compares a dimensionless PARAM
/// slot — the arm's one other quantity fixture
/// (`matrix_builtin_cross_dimension_at_inertia_param_errors_…` in
/// `struct_ctor_field_conformance_tests.rs`) is concrete×concrete, so it
/// cannot tell a dimensionless slot that names DIMENSIONLESS from one that
/// names nothing.
#[test]
fn dimensionless_quantity_matrix_param_rejects_dimensioned_tensor_arg() {
    assert_quantity_slot_conflict(
        Type::Matrix {
            m: 3,
            n: 3,
            quantity: Box::new(Type::dimensionless_scalar()),
        },
        Type::tensor(
            2,
            3,
            Type::Scalar {
                dimension: DimensionVector::LENGTH,
            },
        ),
        "jacobian",
        "Real",
        "Scalar[m]",
        "a Tensor2x3<Length> arg at a DIMENSIONLESS Matrix3x3<Dimensionless> param must be \
         REJECTED (task 6159): the arity check passes, so the quantity slot is the \
         only separator — and the ty.rs ruling's Matrix/Tensor consequence is stated in terms \
         of exactly this cell.",
    );
}

/// THE PARAM-SIDE RULING (task 6159) at the `Point` arm — sibling of
/// `dimensionless_quantity_matrix_param_rejects_dimensioned_tensor_arg`,
/// closing the third of the three arms [`crate::type_acceptance::quantity_verdict`] serves.
///
/// Constructed as a direct `Type` so the probe reaches the walker without
/// depending on `math_fn_result_type`'s agreeing-components quantity
/// inference — NOT because a `.ri` source cannot produce a dimensioned
/// `Type::Point` arg. That older premise expired when task 5344
/// (`3c4ee5e9ac`) claimed `point3` / `point2` into the math construction
/// family; it must not be re-asserted.
/// Rule and the measured `.ri`-level cells: the "Point / Vector
/// quantity-slot convention" section of `crates/reify-core/src/ty.rs`. The
/// stale sites that section used to point at were corrected by task 6436;
/// there are none outstanding.
///
/// The `.ri` twin of this exact cell is
/// `point3_dimensioned_at_dimensionless_point_param_errors_arg_type_mismatch`
/// (`struct_ctor_field_conformance_tests.rs`, ctor path, `Severity::Error`
/// since δ / task #5306), which pins the inference chain this direct-`Type`
/// probe deliberately
/// bypasses.
#[test]
fn dimensionless_quantity_point_param_rejects_dimensioned_point_arg() {
    assert_quantity_slot_conflict(
        Type::point3(Type::dimensionless_scalar()),
        Type::Point {
            n: 3,
            quantity: Box::new(Type::Scalar {
                dimension: DimensionVector::LENGTH,
            }),
        },
        "origin",
        "Real",
        "Scalar[m]",
        "a Point3<Length> arg at a DIMENSIONLESS Point3<Dimensionless> param must be \
         REJECTED (task 6159): the arity check passes, so the STRICT param-side predicate \
         decides — the same cell the Vector arm's probe pins, reached through a different \
         arm.",
    );
}

/// FENCE (b): an `Int` quantity slot names DIMENSIONLESS (task 9568, V2).
///
/// `vec3(0, 1, 0)` types as `Vector3<Int>`, so an `Int` slot that named
/// nothing would leave the headline cell of V2 silent at the `Vector` arm.
#[test]
fn int_quantity_vector_arg_at_dimensioned_param_rejects() {
    assert_quantity_slot_conflict(
        Type::vec3(Type::Scalar {
            dimension: DimensionVector::LENGTH,
        }),
        Type::Vector {
            n: 3,
            quantity: Box::new(Type::Int),
        },
        "axis",
        "Scalar[m]",
        "Int",
        "a Vector3<Int> arg at a Vector3<Length> param must be REJECTED: an Int quantity \
         slot names DIMENSIONLESS (task 9568, V2).",
    );
}

/// FENCE (b-param): the PARAM-side mirror of fence (b) directly above. It pins
/// that ONE predicate names a quantity slot's dimension on both sides
/// (task 9568), so an `Int` param slot names DIMENSIONLESS too.
///
/// A fence on the predicate's shape, not on a reachable source cell:
/// `param v : Vector3<Int>` is a resolution error (`resolve_dimension_type`
/// accepts named dimensions plus `Dimensionless` / `Real` only), so a
/// `Type::Int` quantity slot arises on the ARG side only, via
/// `math_fn_result_type`'s `vec3`/`point3` arm. Task 5889's narrowing keeps it
/// there because `Int` and `Real` agree on dimension
/// (`vec_result_type_int_and_real_elements_agree_and_keep_int_quantity`).
#[test]
fn int_quantity_vector_param_rejects_dimensioned_vector_arg() {
    assert_quantity_slot_conflict(
        Type::Vector {
            n: 3,
            quantity: Box::new(Type::Int),
        },
        Type::vec3(Type::Scalar {
            dimension: DimensionVector::LENGTH,
        }),
        "axis",
        "Int",
        "Scalar[m]",
        "a Vector3<Length> arg at a Vector3<Int> PARAM must be REJECTED: the one quantity \
         predicate names DIMENSIONLESS for an Int slot on the param side as on the arg side \
         (task 9568).",
    );
}

// FENCE (c) — the `Type::Field` arm's domain/codomain verdicts — is pinned by
// the relation's `field_judges_domain_and_codomain_except_where_erased`
// (`type_acceptance.rs`) and by `field_judges_typed_args_and_skips_real_domain`
// (`acceptance_divergence_parity_tests.rs`); not re-fixtured here.

/// FENCE (d), task 5766: the `Vector` arm's rank-1 `Type::Tensor` arg leg
/// REJECTS a conflicting dimension.
///
/// `Tensor<1,3,…>` is the one non-`Type::Vector` shape the `Vector` arm
/// accepts (Rules 1a/1b make the two interconvertible), so it reaches the
/// quantity comparison by a different route than
/// `vector_param_rejects_cross_dimension_vector_arg` — and nothing else
/// pinned it.
#[test]
fn vector_param_rejects_cross_dimension_rank1_tensor_arg() {
    assert_quantity_slot_conflict(
        Type::vec3(Type::Scalar {
            dimension: DimensionVector::LENGTH,
        }),
        Type::tensor(
            1,
            3,
            Type::Scalar {
                dimension: DimensionVector::MASS,
            },
        ),
        "axis",
        "Scalar[m]",
        "Scalar[kg]",
        "a Tensor1x3<Mass> arg at a Vector3<Length> param must be REJECTED: the Vector arm \
         accepts a rank-1 Tensor as vector-shaped, so the quantity slots are then compared \
         and both name a concrete — and different — dimension (task 5766).",
    );
}

/// FENCE (e), task 5766: the `Matrix`/`Tensor` arm's `Type::Vector` arg leg
/// REJECTS a conflicting dimension.
///
/// `tensor_param_given_vector_stays_clean`
/// (`struct_ctor_field_conformance_tests.rs`) covers only the MATCHING case
/// for this leg, so without this probe the `Vector`-arg reject route through
/// the `Matrix`/`Tensor` arm has no coverage.
#[test]
fn matrix_param_rejects_cross_dimension_vector_arg() {
    assert_quantity_slot_conflict(
        Type::Matrix {
            m: 3,
            n: 3,
            quantity: Box::new(Type::Scalar {
                dimension: DimensionVector::MOMENT_OF_INERTIA,
            }),
        },
        Type::vec3(Type::Scalar {
            dimension: DimensionVector::LENGTH,
        }),
        "inertia",
        "Scalar[m^2·kg·rad^-2]",
        "Scalar[m]",
        "a Vector3<Length> arg at a Matrix<3,3,MomentOfInertia> param must be REJECTED: \
         Rules 1a/1b make Vector conforming at this arm, so the quantity slots are then \
         compared and both name a concrete — and different — dimension (task 5766).",
    );
}

/// FENCE (f), task 5766: the `Matrix`/`Tensor` arm's `Type::Matrix` arg leg
/// REJECTS a conflicting dimension.
///
/// `matrix_param_rejects_matrix_arg_of_other_arity` below builds a
/// same-dimension `Matrix` arg, so it exercises only the arity leg. This is
/// the `Type::Matrix`-arg quantity reject leg.
///
/// Note the deliberate arity AGREEMENT here (`Matrix<3,3>` at `Matrix<3,3>`):
/// the arity check passes, so the quantity slot is the only thing that can
/// separate these two types.
#[test]
fn matrix_param_rejects_cross_dimension_matrix_arg() {
    assert_quantity_slot_conflict(
        Type::Matrix {
            m: 3,
            n: 3,
            quantity: Box::new(Type::Scalar {
                dimension: DimensionVector::MOMENT_OF_INERTIA,
            }),
        },
        Type::Matrix {
            m: 3,
            n: 3,
            quantity: Box::new(Type::Scalar {
                dimension: DimensionVector::LENGTH,
            }),
        },
        "inertia",
        "Scalar[m^2·kg·rad^-2]",
        "Scalar[m]",
        "a Matrix<3,3,Length> arg at a Matrix<3,3,MomentOfInertia> param must be REJECTED: \
         the families agree and the arity check passes, so the quantity slot is the \
         only separator and both sides name a concrete — and different — dimension \
         (task 5766).",
    );
}

/// FENCE (g), task 5766: the rule fires through the WRAPPER recursion, exactly
/// once.
///
/// The quantity check lives inside `walk_param_against_arg_type`, which the
/// `Option`/`List`/`Set`/`Map` arms re-enter on their inner types, so a
/// `List<Vector3<Length>>` param reaches the `Vector` arm one level down. Every
/// other quantity-slot probe here enters that arm directly, so nothing pinned
/// the recursive route — the shape most likely to expose a DOUBLE emission
/// (wrapper-shape diagnostic plus quantity diagnostic) or a MISSED one if the
/// recursion or the hoisted anti-cascade guard is changed.
/// `assert_quantity_slot_conflict` asserts `len() == 1`, so both failure modes
/// are caught here.
#[test]
fn list_wrapped_vector_param_rejects_cross_dimension_element() {
    assert_quantity_slot_conflict(
        Type::List(Box::new(Type::vec3(Type::Scalar {
            dimension: DimensionVector::LENGTH,
        }))),
        Type::List(Box::new(Type::Vector {
            n: 3,
            quantity: Box::new(Type::Scalar {
                dimension: DimensionVector::MASS,
            }),
        })),
        "axes",
        // The INNER element quantities, PARAM then ARG as everywhere else:
        // the rule fires one level down,
        // after the `List`/`List` wrapper arm has recursed. That is also why
        // the message says "the compared shape" rather than "the arg type" —
        // the shapes it names here are `Vector3<…>`, which appear nowhere in
        // a source that wrote `List<Vector3<…>>`.
        "Scalar[m]",
        "Scalar[kg]",
        "a List<Vector3<Mass>> arg at a List<Vector3<Length>> param must be REJECTED with \
         EXACTLY ONE diagnostic: the List/List wrapper arm recurses lockstep into the \
         element types, so the quantity rule fires at the Vector arm one level down and \
         the wrapper walk must not also emit a shape diagnostic on top of it (task 5766).",
    );
}

/// Arity leg of the `Type::Point` arm (task 5465, family 1): a `Point{n:2}`
/// arg against a `Point3<Length>` param is exactly one `ArgTypeMismatch`.
///
/// **The param-side asymmetry, and what does NOT follow from it.** The
/// surface language has no `Point2` PARAM spelling:
/// `resolve_parameterized_builtin_type` recognises `Point3` only — its arms
/// are `"Point3" if type_args.len() == 1` (`type_resolution.rs`, two sites),
/// with no `"Point2"` arm anywhere. That is why this probe's param type is
/// `Point3<Length>` and why the `.ri` twin's param must be spelled the same
/// way. It does NOT follow that the arity rule is unreachable from
/// inline-source fixtures — a param spelling constrains PARAMS, not ARGS,
/// and that inference must not be re-asserted over the arg side. The `.ri`
/// twin named below carries the detail.
///
/// The arity leg IS now pinned from `.ri` source, by
/// `point2_arg_at_point3_param_errors_arity_arg_type_mismatch`
/// (`struct_ctor_field_conformance_tests.rs`). This probe stays as the
/// direct-`Type` seam of the same pair the cross-dimension probe above
/// describes: constructed directly so it reaches the walker without
/// depending on `math_fn_result_type`'s name-suffix `n` inference, while the
/// `.ri` fixture is the one that would notice that inference ceasing to
/// produce a `Type::Point { n: 2, .. }` at all. (Task 5889 narrowed that
/// arm's QUANTITY slot and deliberately left `n` alone — it still comes from
/// the name suffix.)
///
/// Sibling of `vector_param_rejects_wrong_arity_vector_arg`, which is also a
/// direct-`Type` arity probe — note its own doc claims no erasure premise,
/// so nothing there needs the correction this block carries. The `Vector`
/// arm has the same asymmetry (no `Vector2` param spelling; `vec2` claimed
/// into the same collapsed arm by 5344) and now has the matching `.ri` twin,
/// `vec2_arg_at_vector3_param_errors_arity_type_not_conforming`. The two
/// arms' arity legs differ in EMITTER, not in reachability: `Point` routes
/// arity through `emit_arg_type_mismatch`, `Vector` keeps its bespoke
/// `TypeNotConformingToVector`, and each `.ri` twin asserts its own code so
/// the split cannot drift.
#[test]
fn point_param_rejects_wrong_arity_point_arg() {
    let template_registry: HashMap<String, &TopologyTemplate> = HashMap::new();
    let trait_registry: HashMap<String, &CompiledTrait> = HashMap::new();
    let compiled_arg = CompiledExpr::value_ref(
        ValueCellId::new("Test", "p"),
        Type::Point {
            n: 2,
            quantity: Box::new(Type::dimensionless_scalar()),
        },
    );
    let param_type = Type::point3(Type::Scalar {
        dimension: DimensionVector::LENGTH,
    });
    let mut diagnostics: Vec<Diagnostic> = vec![];
    check_fn_arg_conformance(
        &param_type,
        "origin",
        &compiled_arg,
        SourceSpan::empty(0),
        ConformanceRegistries {
            templates: &template_registry,
            traits: &trait_registry,
            enum_defs: &crate::type_resolution::EnumTable::default(),
        },
        &mut diagnostics,
    );
    assert_eq!(
        diagnostics.len(),
        1,
        "expected exactly 1 ArgTypeMismatch for Point2 arg vs Point3<Length> param \
         (arity mismatch), got {}: {:?}",
        diagnostics.len(),
        diagnostics,
    );
    assert_eq!(
        diagnostics[0].code,
        Some(DiagnosticCode::ArgTypeMismatch),
        "expected ArgTypeMismatch, got {:?}",
        diagnostics[0].code,
    );
}

/// Arity leg of the `Matrix`/`Tensor` arm: a genuinely `Type::Matrix`-typed
/// value cell whose rows and columns differ from the `Matrix` param's.
///
/// Since task 9570 a nested list is no longer a matrix spelling, so every
/// matrix arg carries its shape in its type and the arm checks rows/cols
/// before the quantity slot, as the `Point`/`Vector` arms check arity. The
/// `.ri`-level twin, which takes its `Type::Matrix` arg from a
/// `Matrix`-typed param, is the parity probe
/// `matrix_rejects_matrix_arg_of_other_arity`.
#[test]
fn matrix_param_rejects_matrix_arg_of_other_arity() {
    let template_registry: HashMap<String, &TopologyTemplate> = HashMap::new();
    let trait_registry: HashMap<String, &CompiledTrait> = HashMap::new();
    let compiled_arg = CompiledExpr::value_ref(
        ValueCellId::new("Test", "m"),
        Type::Matrix {
            m: 2,
            n: 2,
            quantity: Box::new(Type::Scalar {
                dimension: DimensionVector::LENGTH,
            }),
        },
    );
    let param_type = Type::Matrix {
        m: 3,
        n: 3,
        quantity: Box::new(Type::Scalar {
            dimension: DimensionVector::LENGTH,
        }),
    };
    let mut diagnostics: Vec<Diagnostic> = vec![];
    check_fn_arg_conformance(
        &param_type,
        "inertia",
        &compiled_arg,
        SourceSpan::empty(0),
        ConformanceRegistries {
            templates: &template_registry,
            traits: &trait_registry,
            enum_defs: &crate::type_resolution::EnumTable::default(),
        },
        &mut diagnostics,
    );
    assert_eq!(
        diagnostics.len(),
        1,
        "a Matrix2x2 arg at a Matrix3x3 param must be rejected once, got {}: {:?}",
        diagnostics.len(),
        diagnostics,
    );
    assert_eq!(diagnostics[0].severity, Severity::Error);
    assert_eq!(diagnostics[0].code, Some(DiagnosticCode::ArgTypeMismatch));
    assert_eq!(
        diagnostics[0].message,
        "argument 'inertia' has type 'Matrix2x2<Scalar[m]>' but param 'inertia' requires \
         type 'Matrix3x3<Scalar[m]>'",
    );
}

/// Lambda leg of the `Type::Field` arm (task 5465, family 3): a
/// `Type::Function` arg is a legitimate spelling of a field-shaped arg at a
/// `Field` slot, and one whose param is Real is not judged, because an
/// unannotated lambda param is typed Real whatever slot it targets.
#[test]
fn field_param_does_not_judge_real_domain_function_arg() {
    let template_registry: HashMap<String, &TopologyTemplate> = HashMap::new();
    let trait_registry: HashMap<String, &CompiledTrait> = HashMap::new();
    let compiled_arg = CompiledExpr::value_ref(
        ValueCellId::new("Test", "f"),
        Type::Function {
            params: vec![Type::dimensionless_scalar()],
            return_type: Box::new(Type::dimensionless_scalar()),
        },
    );
    let param_type = Type::Field {
        domain: Box::new(Type::point3(Type::Scalar {
            dimension: DimensionVector::LENGTH,
        })),
        codomain: Box::new(Type::vec3(Type::Scalar {
            dimension: DimensionVector::LENGTH,
        })),
    };
    let mut diagnostics: Vec<Diagnostic> = vec![];
    check_fn_arg_conformance(
        &param_type,
        "mode_shape",
        &compiled_arg,
        SourceSpan::empty(0),
        ConformanceRegistries {
            templates: &template_registry,
            traits: &trait_registry,
            enum_defs: &crate::type_resolution::EnumTable::default(),
        },
        &mut diagnostics,
    );
    assert_eq!(
        diagnostics.len(),
        0,
        "a Real-param lambda arg must not be judged at a Field param, got {}: {:?}",
        diagnostics.len(),
        diagnostics,
    );
}

/// A minimal declared-enum table for the two erasure-symmetry probes below.
///
/// Only `EnumDef::name` is load-bearing here —
/// [`crate::type_compat::base_enum_name`]'s membership test is what
/// distinguishes an applied ENUM from an applied generic STRUCTURE
/// (`Coupling<T>`), and it reads nothing else.
fn enum_table(names: &[&str]) -> Vec<reify_ir::EnumDef> {
    names
        .iter()
        .map(|n| reify_ir::EnumDef {
            name: (*n).to_string(),
            variants: vec![],
            doc: None,
            type_params: vec![],
            is_pub: true,
        })
        .collect()
}

/// REVERSE leg of the enum-erasure tolerance (task 5465 amendment): a param
/// declared as the BARE `Type::Enum("Result")` supplied an arg whose
/// `result_type` is the APPLIED `Type::Applied { name: "Result", .. }` must
/// be accepted.
///
/// **Why this is an in-module unit test.** The integration probes in
/// `struct_ctor_field_conformance_tests.rs` cover the forward leg (applied
/// param ← bare-enum arg), which is what enum erasure produces from a
/// constructed variant. This pairing is the mirror image, reachable from a
/// `ValueRef` to a cell declared with the applied annotation or from a fn
/// whose return annotation is the applied form (cf.
/// `parse_len` in `examples/m6_result_recovery.ri`); constructing the two `Type`s
/// directly pins it without depending on which surface spellings happen to
/// survive inference today.
///
/// It is a REGRESSION fence, not a new capability: the pairing was silent
/// before `Type::Enum(_)` was promoted, and the first cut of family 4 made
/// it a spurious `ArgTypeMismatch` because the payload-field enum predicate of
/// that time matched only a bare `Type::Enum` on the supplied side. Routing both sides through
/// [`crate::type_compat::base_enum_name`] restored the acceptance
/// symmetrically. `Severity` here is `Error` (this entry point is the
/// fn-call path), which is exactly why the false positive mattered: it
/// failed the compile rather than warning.
#[test]
fn enum_param_accepts_applied_enum_arg_of_same_base() {
    let template_registry: HashMap<String, &TopologyTemplate> = HashMap::new();
    let trait_registry: HashMap<String, &CompiledTrait> = HashMap::new();
    let enum_defs = enum_table(&["Result"]);
    let compiled_arg = CompiledExpr::value_ref(
        ValueCellId::new("Test", "r"),
        Type::Applied {
            name: "Result".to_string(),
            args: vec![
                Type::Scalar {
                    dimension: DimensionVector::LENGTH,
                },
                Type::String,
            ],
        },
    );
    let param_type = Type::Enum("Result".to_string());
    let mut diagnostics: Vec<Diagnostic> = vec![];
    check_fn_arg_conformance(
        &param_type,
        "r",
        &compiled_arg,
        SourceSpan::empty(0),
        ConformanceRegistries {
            templates: &template_registry,
            traits: &trait_registry,
            enum_defs: &enum_defs,
        },
        &mut diagnostics,
    );
    assert_eq!(
        diagnostics.len(),
        0,
        "a bare Enum(\"Result\") param given an Applied{{\"Result\"}} arg must be accepted — \
         the erasure tolerance is symmetric, and type_compatible has no Applied-vs-Enum arm \
         in EITHER direction. Got {}: {:?}",
        diagnostics.len(),
        diagnostics,
    );
}

/// Fence on the reverse leg: symmetry must not become a blanket enum bypass.
///
/// A bare `Enum("Hue")` param supplied an applied `Result<…>` arg resolves
/// to two DIFFERENT base names, so it must still be exactly one
/// `ArgTypeMismatch` — the same verdict the forward-direction cross-enum
/// probe (`enum_param_given_wrong_enum_errors_arg_type_mismatch`) pins.
#[test]
fn enum_param_rejects_applied_enum_arg_of_different_base() {
    let template_registry: HashMap<String, &TopologyTemplate> = HashMap::new();
    let trait_registry: HashMap<String, &CompiledTrait> = HashMap::new();
    let enum_defs = enum_table(&["Hue", "Result"]);
    let compiled_arg = CompiledExpr::value_ref(
        ValueCellId::new("Test", "r"),
        Type::Applied {
            name: "Result".to_string(),
            args: vec![Type::String, Type::String],
        },
    );
    let param_type = Type::Enum("Hue".to_string());
    let mut diagnostics: Vec<Diagnostic> = vec![];
    check_fn_arg_conformance(
        &param_type,
        "c",
        &compiled_arg,
        SourceSpan::empty(0),
        ConformanceRegistries {
            templates: &template_registry,
            traits: &trait_registry,
            enum_defs: &enum_defs,
        },
        &mut diagnostics,
    );
    assert_eq!(
        diagnostics.len(),
        1,
        "expected exactly 1 ArgTypeMismatch for Applied{{\"Result\"}} arg vs Enum(\"Hue\") \
         param (different base enums), got {}: {:?}",
        diagnostics.len(),
        diagnostics,
    );
    assert_eq!(
        diagnostics[0].code,
        Some(DiagnosticCode::ArgTypeMismatch),
        "expected ArgTypeMismatch, got {:?}",
        diagnostics[0].code,
    );
}

/// Fence on [`crate::type_compat::base_enum_name`]'s `enum_defs` membership
/// test at THIS arm: an applied generic STRUCTURE (`Coupling<T>`) is spelled
/// `Type::Applied` too, and must NOT be treated as an enum.
///
/// With "Coupling" absent from the enum table both sides resolve to `None`,
/// so the leaf falls through to `general_leaf_param_family_is_validated`,
/// which does not vet `Type::Applied` — the pre-5465 silence for applied
/// generic structures is preserved. Without the membership test this would
/// instead take the enum branch.
#[test]
fn applied_generic_structure_param_is_not_treated_as_enum() {
    let template_registry: HashMap<String, &TopologyTemplate> = HashMap::new();
    let trait_registry: HashMap<String, &CompiledTrait> = HashMap::new();
    let enum_defs = enum_table(&["Result"]);
    let compiled_arg = CompiledExpr::value_ref(
        ValueCellId::new("Test", "c"),
        Type::Enum("Coupling".to_string()),
    );
    let param_type = Type::Applied {
        name: "Coupling".to_string(),
        args: vec![Type::String],
    };
    let mut diagnostics: Vec<Diagnostic> = vec![];
    check_fn_arg_conformance(
        &param_type,
        "c",
        &compiled_arg,
        SourceSpan::empty(0),
        ConformanceRegistries {
            templates: &template_registry,
            traits: &trait_registry,
            enum_defs: &enum_defs,
        },
        &mut diagnostics,
    );
    assert_eq!(
        diagnostics.len(),
        0,
        "an applied generic STRUCTURE param must stay outside the enum branch and fall \
         through the allowlist silently (pre-5465 behaviour), got {}: {:?}",
        diagnostics.len(),
        diagnostics,
    );
}
