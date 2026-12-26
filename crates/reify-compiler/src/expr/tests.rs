use super::*;

use reify_core::Severity;

use crate::types::{GuardedDeclArm, GuardedDeclGroup};

/// The compiler expression-recursion cap fires at
/// `MAX_COMPILE_RECURSION_DEPTH`: pre-seeding the thread-local with that
/// many live `RecursionDepthGuard`s (pure counter bumps, no real frames)
/// makes even a trivial `NumberLiteral` compile to a `Type::Error` poison
/// carrying the `ExpressionNestingTooDeep` diagnostic — while without the
/// pre-seed the same expr compiles cleanly. Mirrors the
/// `trait_requirements.rs` "invoke at MAX+1 directly" test strategy, and
/// exercises the cap without real deep recursion.
#[test]
fn compile_expr_recursion_cap_fires_past_max_depth() {
    use crate::recursion_guard::{MAX_COMPILE_RECURSION_DEPTH, RecursionDepthGuard};

    let trivial = reify_ast::Expr {
        kind: reify_ast::ExprKind::NumberLiteral {
            value: 1.0,
            is_real: false,
        },
        span: reify_core::SourceSpan::new(0, 1),
    };
    let scope = CompilationScope::unbound("test");
    let enum_defs = crate::type_resolution::EnumTable::default();
    let functions: Vec<CompiledFunction> = vec![];

    // Baseline: with no pre-seeded depth, the trivial expr compiles cleanly
    // (proves the cap only fires past MAX, not on ordinary input).
    {
        let mut diagnostics: Vec<Diagnostic> = vec![];
        let compiled =
            compile_expr(&trivial, &scope, &enum_defs, &functions, &mut diagnostics);
        assert_ne!(
            compiled.result_type,
            Type::Error,
            "trivial expr should compile without the cap engaged"
        );
        assert!(
            !diagnostics.iter().any(|d| d.code
                == Some(reify_core::DiagnosticCode::ExpressionNestingTooDeep)),
            "no too-deep diagnostic without pre-seeded depth, got: {:?}",
            diagnostics
        );
    }

    // Cap: pre-seed MAX live guards so the real cegwe entry pushes the depth
    // to MAX+1 and the cap fires — poison result + the too-deep diagnostic.
    let guards: Vec<RecursionDepthGuard> = (0..MAX_COMPILE_RECURSION_DEPTH)
        .map(|_| RecursionDepthGuard::enter())
        .collect();
    let mut diagnostics: Vec<Diagnostic> = vec![];
    let compiled = compile_expr(&trivial, &scope, &enum_defs, &functions, &mut diagnostics);
    assert_eq!(
        compiled.result_type,
        Type::Error,
        "cap should poison the result once depth exceeds MAX"
    );
    assert!(
        diagnostics
            .iter()
            .any(|d| d.code == Some(reify_core::DiagnosticCode::ExpressionNestingTooDeep)),
        "expected the ExpressionNestingTooDeep diagnostic, got: {:?}",
        diagnostics
    );

    // Releasing the pre-seeded guards must return the counter to 0 (and
    // re-arm the report latch), so the NEXT compile on this thread is not
    // permanently poisoned. Without this re-run, an early-return path that
    // leaked a count (or dropped the guard eagerly) would go unnoticed.
    drop(guards);
    let mut diagnostics: Vec<Diagnostic> = vec![];
    let compiled = compile_expr(&trivial, &scope, &enum_defs, &functions, &mut diagnostics);
    assert_ne!(
        compiled.result_type,
        Type::Error,
        "a later compile on the same thread must not inherit the cap"
    );
    assert!(
        !diagnostics
            .iter()
            .any(|d| d.code == Some(reify_core::DiagnosticCode::ExpressionNestingTooDeep)),
        "the depth counter must return to 0 once the guards drop, got: {:?}",
        diagnostics
    );
}

/// A WIDE node sitting at the cap boundary reports the too-deep error ONCE,
/// not once per over-deep child (the `recursion_guard` reporting contract —
/// otherwise a 3-element literal would spam three identical diagnostics into
/// the GUI error panel). Every child still fails: the list's element type
/// comes out poisoned.
#[test]
fn compile_expr_recursion_cap_reports_once_for_wide_boundary_node() {
    use crate::recursion_guard::{MAX_COMPILE_RECURSION_DEPTH, RecursionDepthGuard};

    let num = || reify_ast::Expr {
        kind: reify_ast::ExprKind::NumberLiteral {
            value: 1.0,
            is_real: false,
        },
        span: reify_core::SourceSpan::new(0, 1),
    };
    // Three children, so pre-latch this node would emit three diagnostics.
    let wide = reify_ast::Expr {
        kind: reify_ast::ExprKind::ListLiteral(vec![num(), num(), num()]),
        span: reify_core::SourceSpan::new(0, 1),
    };
    let scope = CompilationScope::unbound("test");
    let enum_defs = crate::type_resolution::EnumTable::default();
    let functions: Vec<CompiledFunction> = vec![];

    // MAX-1 pre-seeded guards: the list literal itself enters at exactly MAX
    // (allowed, so its arm runs and compiles every element), and each child
    // enters at MAX+1 — the cap fires once per child.
    let guards: Vec<RecursionDepthGuard> = (0..MAX_COMPILE_RECURSION_DEPTH - 1)
        .map(|_| RecursionDepthGuard::enter())
        .collect();
    let mut diagnostics: Vec<Diagnostic> = vec![];
    let _ = compile_expr(&wide, &scope, &enum_defs, &functions, &mut diagnostics);
    let too_deep = diagnostics
        .iter()
        .filter(|d| d.code == Some(reify_core::DiagnosticCode::ExpressionNestingTooDeep))
        .count();
    assert_eq!(
        too_deep, 1,
        "a wide over-deep node must report once, not once per child: {:?}",
        diagnostics
    );
    drop(guards);
}

/// Verify the `unwrap_or_else` safety fallback in `resolve_collection_sub_to_list`:
/// when the scope holds no sub record for the sub name (as in a manually-constructed
/// CompilationScope used in unit tests), the field name is used as the StructureRef name.
///
/// This path cannot be triggered by the full compilation pipeline (entity.rs always
/// records every sub declaration), but it must not panic —
/// and this test documents and guards that contract.
#[test]
fn collection_sub_fallback_without_a_sub_record_uses_field_name() {
    let mut scope = CompilationScope::unbound("S");
    // Populate collection_sub_names so the name is recognised as a collection sub,
    // but record no sub facts for it.
    scope.collection_sub_names.insert("parts".to_string());

    let result = resolve_collection_sub_to_list(&scope, "parts");

    // Cell ID should be S.__list_parts
    let expected_id = ValueCellId::new("S", "__list_parts");
    let refs = result.collect_value_refs();
    assert!(
        refs.contains(&expected_id),
        "safety-fallback cell ID should be S.__list_parts, got: {:?}",
        refs
    );

    // Type should be List(StructureRef("parts")) — the field name, not a structure type name
    match &result.result_type {
        Type::List(inner) => {
            assert_eq!(
                inner.as_ref(),
                &Type::StructureRef("parts".to_string()),
                "safety-fallback inner type should be StructureRef(\"parts\") (field name), got: {:?}",
                inner
            );
        }
        other => panic!("expected List type, got: {:?}", other),
    }
}

/// `try_emit_cross_sub_geometry` must name the child **structure type** in the
/// diagnostic's "compose geometry inside '...'" phrase, not the sub instance name.
///
/// Concretely: given `sub bolts : List<Bolt>`, the diagnostic for the still-
/// unsupported collection-sub geometry access must say "compose geometry
/// inside 'Bolt'" — not "inside 'bolts'".  The sub's record holds both the
/// realization names and the structure type name ("Bolt") the instance name
/// ("bolts") was declared as, and `try_emit_cross_sub_geometry` names the
/// latter.  Naming the instance instead would produce "inside 'bolts'"
/// (lower-case instance name), which is the bug this test exists to prevent.
///
/// This is an end-to-end test using the full compile pipeline so it exercises
/// the production code path through `entity.rs` (which records the sub) and
/// through `try_emit_cross_sub_geometry` (which reads the record).
///
/// **Task 3441 note.**  The original test used `sub inner = Inner()` +
/// `let copy = self.inner.body` to exercise the diagnostic path.  Task 3441
/// flipped non-collection sub geometry access to a working-path lowering, so
/// the diagnostic no longer fires for that shape.  The test now uses a
/// **collection sub** (`bolts : List<Bolt>` with `bolts[0].body`) to keep
/// exercising the same diagnostic-emitting branch — collection-sub cross-sub
/// geometry remains deferred in v0.1 and continues to call
/// `try_emit_cross_sub_geometry`.
#[test]
fn cross_sub_geometry_diagnostic_names_child_structure_type() {
    use reify_test_support::bootstrap_compile_source;
    use reify_core::Severity;
    // "Bolt" (capital-B structure type) vs "bolts" (lower-case instance name).
    // The diagnostic's "compose geometry inside '...'" phrase must use the former.
    let source = r#"pub structure Bolt {
    param body : Solid = cylinder(2mm, 10mm)
}
pub structure Rack {
    sub bolts : List<Bolt>
    let first = bolts[0].body
}"#;
    let compiled = bootstrap_compile_source(source);
    let errors: Vec<_> = compiled
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();

    // (a) A geometry-specific diagnostic must fire.
    let geometry_diagnostic = errors
        .iter()
        .find(|d| d.message.contains("geometry") && d.message.contains("not yet"));
    assert!(
        geometry_diagnostic.is_some(),
        "expected a geometry-specific diagnostic for `bolts[0].body`; got: {:?}",
        errors.iter().map(|d| &d.message).collect::<Vec<_>>()
    );

    // (b) The "compose geometry inside '...'" phrase must name 'Bolt' (capital-B
    //     structure type name from the sub's record), not 'bolts' (instance name).
    let msg = &geometry_diagnostic.unwrap().message;
    assert!(
        msg.contains("inside 'Bolt'"),
        "diagnostic must say \"inside 'Bolt'\" (the structure type name), \
         not \"inside 'bolts'\" (the instance name); got: {:?}",
        msg
    );
}

/// `compile_expr_guarded` on `self.<cluster>.<inner>` must use the helper's
/// empty-per_arm diagnostic when the cluster is registered but
/// `match_arm_group_arm_member_types` has no entry for it (producer-side bug).
///
/// This path is unreachable through the full compilation pipeline (entity.rs's
/// `if !group_arms.is_empty()` gate prevents `register_match_arm_group` from
/// being called when no arms compile), so the test hand-constructs a
/// `CompilationScope` to exercise the call-site branch directly.
///
/// Paired coverage at both call-site and helper levels
/// (`resolve_cluster_inner_member_empty_per_arm_returns_poison_without_panic`)
/// prevents future drift from reintroducing the duplication removed in task 2869.
#[test]
fn compile_expr_inner_cluster_missing_per_arm_returns_helper_diagnostic() {
    use reify_ir::Value;

    // Build the scope: entity "Bolt" with a registered "head" cluster but no
    // per-arm type map — this is the bug-condition the test pins.
    let mut scope = CompilationScope::unbound("Bolt");
    scope.is_entity_scope = true;
    let group = GuardedDeclGroup {
        name: "head".to_string(),
        arms: vec![GuardedDeclArm {
            guard_expr: CompiledExpr::literal(Value::Bool(true), Type::Bool),
            guard_value_cell: ValueCellId::new("Bolt", "__guard_0"),
            arm_type: Type::StructureRef("HexHead".to_string()),
        }],
    };
    scope.register_match_arm_group("head", group);
    // Deliberately leave `match_arm_group_arm_member_types` empty for "head".

    // Build AST: self.head.across_flats (two nested MemberAccess nodes).
    let self_expr = reify_ast::Expr {
        kind: reify_ast::ExprKind::Ident("self".to_string()),
        span: SourceSpan::prelude(),
    };
    let self_head = reify_ast::Expr {
        kind: reify_ast::ExprKind::MemberAccess {
            object: Box::new(self_expr),
            member: "head".to_string(),
        },
        span: SourceSpan::prelude(),
    };
    let expr = reify_ast::Expr {
        kind: reify_ast::ExprKind::MemberAccess {
            object: Box::new(self_head),
            member: "across_flats".to_string(),
        },
        span: SourceSpan::prelude(),
    };

    let mut diagnostics: Vec<Diagnostic> = vec![];
    let mut lambda_counter = 0u32;
    let result = compile_expr_guarded(
        &expr,
        &scope,
        &crate::type_resolution::EnumTable::default(),
        &[],
        &mut diagnostics,
        None,
        &mut lambda_counter,
    );

    // (a) poison literal returned.
    assert_eq!(
        result.result_type,
        Type::Error,
        "missing per_arm at inner call site must return Type::Error; got: {:?}",
        result.result_type
    );
    // (b) exactly one Severity::Error diagnostic.
    assert_eq!(
        diagnostics.len(),
        1,
        "missing per_arm must produce exactly one diagnostic; got {}: {:?}",
        diagnostics.len(),
        diagnostics
    );
    assert_eq!(diagnostics[0].severity, Severity::Error);
    // (c) message matches the helper's empty-per_arm shape.
    assert!(
        diagnostics[0]
            .message
            .contains("match-arm cluster 'head' has no resolvable arm structures"),
        "diagnostic must mention the cluster shape; got: {:?}",
        diagnostics[0].message
    );
    assert!(
        diagnostics[0]
            .message
            .contains("cannot resolve member 'across_flats'"),
        "diagnostic must name the unresolvable member; got: {:?}",
        diagnostics[0].message
    );
    // (d) label text mirrors the helper's empty-per_arm label.
    let label_msgs: Vec<&str> = diagnostics[0]
        .labels
        .iter()
        .map(|l| l.message.as_str())
        .collect();
    assert!(
        label_msgs.contains(&"cluster has no resolved arm structures"),
        "diagnostic must carry the cluster label; got labels: {:?}",
        label_msgs
    );
}

// ───────────────────────────────────────────────────────────────────────
// task 3540 step-15: structure-instance ctor lowering (RED)
//
// When a FunctionCall callee resolves to a `structure def` template in
// `scope.template_registry`, the compiler must emit
// `CompiledExprKind::StructureInstanceCtor` instead of a stdlib
// `FunctionCall` (design-decision-2). type_id is a baked
// `StructureTypeId(0)` placeholder; (type_name, version) are authoritative
// (esc-3540-173 / RULING 2+3). version is read via `template.version()`
// (the @version(N) accessor, esc-3540-176). Builtins (e.g. `cos`) are NOT
// perturbed.
//
// NOTE (escalate_info, design_concern, non-blocking): plan step-15(b)
// posits a `Beam { length: 2.0m }` "named-arg form". There is no
// record/struct-literal `ExprKind` in the surface grammar
// (reify-syntax/src/lib.rs ExprKind has FunctionCall only) — structure
// construction is positional-call form exclusively. Scenario (b) is
// therefore covered by the positional-binding test below rather than a
// separate `{}` form.
// ───────────────────────────────────────────────────────────────────────

/// Build a minimal structure-def `TopologyTemplate` with the given
/// `(param_name, default)` params (mirrors scc.rs::minimal_template).
fn sct_template(
    name: &str,
    params: &[(&str, Option<CompiledExpr>)],
) -> crate::types::TopologyTemplate {
    let value_cells = params
        .iter()
        .map(|(pname, default)| crate::types::ValueCellDecl {
            id: ValueCellId::new(name, *pname),
            kind: crate::types::ValueCellKind::Param,
            visibility: crate::types::Visibility::Public,
            is_aux: false,
            cell_type: Type::dimensionless_scalar(),
            default_expr: default.clone(),
            solver_hints: vec![],
            span: SourceSpan::prelude(),
        })
        .collect();
    crate::types::TopologyTemplate {
        module: reify_core::ModulePath::single("test"),
        name: name.to_string(),
        doc: None,
        entity_kind: crate::types::EntityKind::Structure,
        visibility: crate::types::Visibility::Public,
        type_params: vec![],
        trait_bounds: vec![],
        value_cells,
        constraints: vec![],
        realizations: vec![],
        sub_components: vec![],
        relations: vec![],
        ports: vec![],
        connections: vec![],
        guarded_groups: vec![],
        structure_controlling: std::collections::HashSet::new(),
        objective: None,
        meta: std::collections::HashMap::new(),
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

/// A module env whose constructor view and template registry are
/// `registry`: what the constructor role and member walk of a hand-built
/// scope read (#11488).
struct RegistryEnv<'r>(&'r std::collections::HashMap<String, &'r crate::types::TopologyTemplate>);

impl crate::scope::module_env_view::ModuleEnvView for RegistryEnv<'_> {
    fn path(&self) -> &reify_core::ModulePath {
        static PATH: reify_core::ModulePath = reify_core::ModulePath(Vec::new());
        &PATH
    }

    fn constructor(&self, name: &str) -> Option<&crate::types::TopologyTemplate> {
        self.0.get(name).copied()
    }

    fn template_registry(
        &self,
    ) -> Option<&std::collections::HashMap<String, &crate::types::TopologyTemplate>> {
        Some(self.0)
    }

    fn enum_table(&self) -> &EnumTable<'_> {
        EnumTable::empty()
    }

    fn function_table(&self) -> &[CompiledFunction] {
        &[]
    }
}

fn call_expr(name: &str, args: Vec<reify_ast::Expr>) -> reify_ast::Expr {
    let n = args.len();
    reify_ast::Expr {
        kind: reify_ast::ExprKind::FunctionCall {
            name: name.to_string(),
            args,
            arg_names: vec![None; n],
        },
        span: SourceSpan::prelude(),
    }
}

fn num_expr(v: f64) -> reify_ast::Expr {
    reify_ast::Expr {
        kind: reify_ast::ExprKind::NumberLiteral {
            value: v,
            is_real: true,
        },
        span: SourceSpan::prelude(),
    }
}

/// Like `call_expr`, but carries a caller-supplied (non-prelude) span —
/// task 4089 step-3: drives the StructureInstanceCtor span-threading test.
fn call_expr_at(name: &str, args: Vec<reify_ast::Expr>, span: SourceSpan) -> reify_ast::Expr {
    let n = args.len();
    reify_ast::Expr {
        kind: reify_ast::ExprKind::FunctionCall {
            name: name.to_string(),
            args,
            arg_names: vec![None; n],
        },
        span,
    }
}

#[test]
fn structure_def_zero_arg_call_lowers_to_ctor() {
    let tmpl = sct_template(
        "Steel_AISI_1045",
        &[(
            "youngs_modulus",
            Some(CompiledExpr::literal(Value::Int(200), Type::Int)),
        )],
    );
    let mut registry: std::collections::HashMap<String, &crate::types::TopologyTemplate> =
        std::collections::HashMap::new();
    registry.insert("Steel_AISI_1045".to_string(), &tmpl);

    let env = RegistryEnv(&registry);
    let mut scope = CompilationScope::new("Host", &env, &crate::scope::module_env_view::NoModules);
    scope.is_entity_scope = true;

    let mut diags: Vec<Diagnostic> = vec![];
    let result = compile_expr(
        &call_expr("Steel_AISI_1045", vec![]),
        &scope,
        &crate::type_resolution::EnumTable::default(),
        &[],
        &mut diags,
    );

    match &result.kind {
        CompiledExprKind::StructureInstanceCtor {
            type_name,
            version,
            ordered_args,
            defaults,
            ..
        } => {
            assert_eq!(type_name, "Steel_AISI_1045");
            assert_eq!(*version, 1, "absent @version defaults to 1 via version()");
            assert!(ordered_args.is_empty(), "zero-arg call → no ordered args");
            assert!(
                defaults.iter().any(|(n, _)| n == "youngs_modulus"),
                "omitted param's default must be captured, got {:?}",
                defaults.iter().map(|(n, _)| n).collect::<Vec<_>>()
            );
        }
        other => panic!("expected StructureInstanceCtor, got {:?}", other),
    }
    assert_eq!(
        result.result_type,
        Type::StructureRef("Steel_AISI_1045".to_string())
    );
}

#[test]
fn structure_def_positional_args_bind_in_declaration_order() {
    let tmpl = sct_template(
        "PointLoad",
        &[
            ("target", Some(CompiledExpr::literal(Value::Undef, Type::dimensionless_scalar()))),
            (
                "magnitude",
                Some(CompiledExpr::literal(Value::Int(0), Type::Int)),
            ),
        ],
    );
    let mut registry: std::collections::HashMap<String, &crate::types::TopologyTemplate> =
        std::collections::HashMap::new();
    registry.insert("PointLoad".to_string(), &tmpl);

    let env = RegistryEnv(&registry);
    let mut scope = CompilationScope::new("Host", &env, &crate::scope::module_env_view::NoModules);
    scope.is_entity_scope = true;

    let mut diags: Vec<Diagnostic> = vec![];
    let result = compile_expr(
        &call_expr("PointLoad", vec![num_expr(5.0)]),
        &scope,
        &crate::type_resolution::EnumTable::default(),
        &[],
        &mut diags,
    );

    match &result.kind {
        CompiledExprKind::StructureInstanceCtor {
            ordered_args,
            defaults,
            ..
        } => {
            assert_eq!(ordered_args.len(), 1, "one positional arg supplied");
            assert_eq!(
                ordered_args[0].0, "target",
                "first positional binds to first param in declaration order"
            );
            assert!(
                defaults.iter().any(|(n, _)| n == "magnitude"),
                "uncovered param keeps its default"
            );
            assert!(
                !defaults.iter().any(|(n, _)| n == "target"),
                "covered param must NOT appear in defaults"
            );
        }
        other => panic!("expected StructureInstanceCtor, got {:?}", other),
    }
}

// ── task 4089 step-3 RED: StructureInstanceCtor.span threading ──────────
//
// Compiling a structure-def ctor call must populate the NEW `span` field
// with the AST `FunctionCall` node's own source span (the same span the
// ctor arm already uses for diagnostics, e.g. `expr.span` at the
// deprecation-warning call a few lines above the ctor-emission `return`).
// Fails until step-4 adds the `span` field/param.
#[test]
fn structure_def_ctor_call_carries_source_span() {
    let tmpl = sct_template(
        "FixedSupport",
        &[(
            "target",
            Some(CompiledExpr::literal(Value::Undef, Type::dimensionless_scalar())),
        )],
    );
    let mut registry: std::collections::HashMap<String, &crate::types::TopologyTemplate> =
        std::collections::HashMap::new();
    registry.insert("FixedSupport".to_string(), &tmpl);

    let env = RegistryEnv(&registry);
    let mut scope = CompilationScope::new("Host", &env, &crate::scope::module_env_view::NoModules);
    scope.is_entity_scope = true;

    let mut diags: Vec<Diagnostic> = vec![];
    let call_span = SourceSpan::new(40, 68);
    let result = compile_expr(
        &call_expr_at("FixedSupport", vec![], call_span),
        &scope,
        &crate::type_resolution::EnumTable::default(),
        &[],
        &mut diags,
    );

    match &result.kind {
        CompiledExprKind::StructureInstanceCtor { span, .. } => {
            assert_eq!(
                *span,
                Some(call_span),
                "StructureInstanceCtor.span must carry the AST ctor call's source span"
            );
        }
        other => panic!("expected StructureInstanceCtor, got {:?}", other),
    }
}

#[test]
fn builtin_call_not_perturbed_by_ctor_path() {
    // Empty template registry → `cos` is not a structure-def → must stay
    // a FunctionCall (the stdlib path), NOT a StructureInstanceCtor.
    let registry: std::collections::HashMap<String, &crate::types::TopologyTemplate> =
        std::collections::HashMap::new();
    let mut scope = CompilationScope::unbound("Host");
    scope.is_entity_scope = true;
    scope.set_template_registry(&registry);

    let mut diags: Vec<Diagnostic> = vec![];
    let result = compile_expr(
        &call_expr("cos", vec![num_expr(0.0)]),
        &scope,
        &crate::type_resolution::EnumTable::default(),
        &[],
        &mut diags,
    );

    assert!(
        !matches!(result.kind, CompiledExprKind::StructureInstanceCtor { .. }),
        "builtin `cos` must not lower to StructureInstanceCtor"
    );
    assert!(
        matches!(result.kind, CompiledExprKind::FunctionCall { .. }),
        "builtin `cos` must remain a FunctionCall, got {:?}",
        result.kind
    );
}

/// RBD-β (task 3829, step-9). `body_mass_props` is a **name-recognised
/// compiler builtin** (registered in `builtin_families.rs` `DYNAMICS_QUERY_NAMES`),
/// NOT a `pub fn`. With an empty template + function registry it must lower
/// to a stdlib `FunctionCall` whose `result_type` is
/// `StructureRef("MassProperties")` — set up-front by the `is_dynamics_query`
/// arm in the `NoUserFunctions` ladder so the cell typechecks (avoiding the
/// first-arg fallback type, which would be the body's `Solid`/`Real` type
/// and trip `assert_value_cell_types_representable`). Mirrors
/// `builtin_call_not_perturbed_by_ctor_path` ("builtin `cos` must remain a
/// FunctionCall") and the `is_geometry_query_helper => Type::Bool` arm.
///
/// Also pins that a **1-arg call stays 1-arg**: because no user fn declares
/// an optional `density` default for this name, the `NoUserFunctions` path
/// performs NO default-padding (the `NoMatch` `try_default_padding` branch
/// is only reached when same-named user fns exist). This is the load-bearing
/// reason the builtin approach — rather than a `pub fn` with an optional
/// `density` default — keeps the "no explicit density" rung (and thus the
/// `E_DynamicsNoDensity` error path) reachable.
#[test]
fn body_mass_props_resolves_to_function_call_returning_mass_properties() {
    // Empty template registry → `body_mass_props` is not a structure-def →
    // it must stay a stdlib FunctionCall, NOT a StructureInstanceCtor.
    let registry: std::collections::HashMap<String, &crate::types::TopologyTemplate> =
        std::collections::HashMap::new();
    let mut scope = CompilationScope::unbound("Host");
    scope.is_entity_scope = true;
    scope.set_template_registry(&registry);

    // No user functions (`functions = &[]`), so resolution lands in the
    // `NoUserFunctions` arm — the only place the dynamics-query builtin is
    // recognised.
    let mut diags: Vec<Diagnostic> = vec![];
    let result = compile_expr(
        &call_expr("body_mass_props", vec![num_expr(0.0)]),
        &scope,
        &crate::type_resolution::EnumTable::default(),
        &[],
        &mut diags,
    );

    match &result.kind {
        CompiledExprKind::FunctionCall { function, args } => {
            assert_eq!(
                function.name, "body_mass_props",
                "body_mass_props must lower to a FunctionCall named body_mass_props"
            );
            assert_eq!(
                args.len(),
                1,
                "a 1-arg body_mass_props call must stay 1-arg — it is a NoUserFunctions \
                 builtin, so the NoMatch default-padding branch (which would otherwise pad \
                 an optional `density`) is never reached; got {} args",
                args.len()
            );
        }
        other => panic!(
            "body_mass_props must lower to a stdlib FunctionCall, got {:?}",
            other
        ),
    }
    assert_eq!(
        result.result_type,
        Type::StructureRef("MassProperties".to_string()),
        "body_mass_props result_type must be StructureRef(MassProperties), set up-front \
         by the is_dynamics_query arm in the NoUserFunctions ladder (not the first-arg \
         fallback); got {:?}",
        result.result_type
    );
}

/// End-to-end cell-type test for the §13 joint-constructor family (mechanism
/// β, task 4311). With an empty template registry (so the lowercase builtins
/// are NOT structure-def ctors) and empty user functions (so resolution lands
/// in `NoUserFunctions`), each joint-constructor call must lower to a
/// `CompiledExprKind::FunctionCall` whose `result_type` is the nominal
/// `Type::StructureRef(...)` — NOT the first-arg fallback (e.g. Real).
///
/// Tests four names for cross-arm coverage:
/// - `prismatic` (driving kind) → StructureRef("Prismatic")
/// - `couple` (coupling kind) → StructureRef("Coupling")
/// - `bind` (JointBinding) → StructureRef("JointBinding")
/// - `joint_jacobian` (Jacobian column) → StructureRef("JacobianColumn")
///
/// Mirrors `body_mass_props_resolves_to_function_call_returning_mass_properties`.
/// RED until step-6 wires the `is_joint_typed_fn` arm into the ladder.
#[test]
fn joint_ctor_calls_resolve_to_function_calls_returning_nominal_struct_types() {
    // Empty template registry → joint names are not structure-defs → FunctionCall.
    let registry: std::collections::HashMap<String, &crate::types::TopologyTemplate> =
        std::collections::HashMap::new();
    let mut scope = CompilationScope::unbound("Host");
    scope.is_entity_scope = true;
    scope.set_template_registry(&registry);

    // Helper: compile a call and assert the result type.
    let check = |name: &str, n_args: usize, expected_type: Type| {
        let args: Vec<reify_ast::Expr> = (0..n_args).map(|_| num_expr(1.0)).collect();
        let mut diags: Vec<Diagnostic> = vec![];
        let result = compile_expr(
            &call_expr(name, args),
            &scope,
            &crate::type_resolution::EnumTable::default(),
            &[],
            &mut diags,
        );
        match &result.kind {
            CompiledExprKind::FunctionCall { function, .. } => {
                assert_eq!(
                    function.name, name,
                    "{name} must lower to a FunctionCall named {name}"
                );
            }
            other => panic!("{name} must lower to a stdlib FunctionCall, got {other:?}"),
        }
        assert_eq!(
            result.result_type,
            expected_type,
            "{name} result_type must be {expected_type:?} (joint β arm), got {:?}",
            result.result_type
        );
    };

    // Driving kind → named kind type.
    check("prismatic", 1, Type::StructureRef("Prismatic".to_string()));
    // Coupling kind → Applied("Coupling", [arg.result_type]).
    // The check helper passes `num 1.0` typed as Type::dimensionless_scalar()
    // (no stdlib loaded), so couple(1.0) → Applied("Coupling",[dimensionless_scalar]).
    // (task #4605 ε: couple is args-aware.)
    check(
        "couple",
        1,
        Type::applied("Coupling", vec![Type::dimensionless_scalar()]),
    );
    // JointBinding → JointBinding.
    check("bind", 2, Type::StructureRef("JointBinding".to_string()));
    // Joint Jacobian → JacobianColumn (task 6102: dpose/dq, not a Twist).
    check(
        "joint_jacobian",
        1,
        Type::StructureRef("JacobianColumn".to_string()),
    );
}

/// `TraitStaticCall` dispatch arm (task η 3945) — after the placeholder is
/// replaced with real dispatch, calling `C::make()` where trait `C` is unknown
/// must emit exactly one unknown-trait-static-fn diagnostic.
///
/// ## What this test pins (post-η)
///
/// * Exactly one error fires (the "unknown static function" diagnostic).
/// * The message does NOT contain "not yet supported" (placeholder text gone).
/// * The message references the trait name `C` or method `make`.
///
/// RED until step-4 of task η implements the real dispatch arm.
#[test]
fn trait_static_call_unknown_trait_emits_unknown_fn_diagnostic() {
    use reify_core::Severity;
    use reify_test_support::bootstrap_compile_source;

    // `C::make()` — trait `C` does not exist in this module.  The real dispatch
    // arm should emit an unknown-static-fn error, NOT "not yet supported".
    let source = "pub structure A { let s : Real = C::make() }";
    let compiled = bootstrap_compile_source(source);
    let errors: Vec<_> = compiled
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    assert_eq!(
        errors.len(),
        1,
        "TraitStaticCall: expected exactly one error for unknown trait 'C', \
         got: {:?}",
        errors.iter().map(|d| &d.message).collect::<Vec<_>>()
    );
    assert!(
        !errors[0].message.contains("not yet supported"),
        "TraitStaticCall: placeholder 'not yet supported' text must be gone; \
         got: {:?}",
        errors[0].message
    );
    assert!(
        errors[0].message.contains("C") || errors[0].message.contains("make"),
        "TraitStaticCall: diagnostic should name the unknown trait/method; \
         got: {:?}",
        errors[0].message
    );
}

/// `TraitMethodCall` anti-cascade arm (task γ placeholder → task ζ=3941 real
/// dispatch).
///
/// With ζ's instance dispatch implemented (this commit's sibling work), the
/// obsolete "not yet supported (task δ/ζ)" placeholder text is GONE. When the
/// receiver is itself unresolved (`pin` is undeclared in `A`), the dispatch
/// arm compiles the object to a poison `Type::Error` value and the
/// `Type::Error => return …` arm propagates EXACTLY the upstream
/// "unresolved name" error — no placeholder, and no cascading second
/// diagnostic. (Updated from the former keep-green placeholder test that
/// asserted the now-removed "not yet supported" message.)
#[test]
fn trait_method_call_poison_receiver_propagates_without_placeholder() {
    use reify_core::Severity;
    use reify_test_support::bootstrap_compile_source;

    // `pin` is undeclared, so the receiver compiles to a poison `Type::Error`
    // value; the dispatch arm's anti-cascade arm propagates without a new error.
    let source2 = "pub structure A { let w = pin.(C::area)() }";
    let compiled2 = bootstrap_compile_source(source2);
    let errors2: Vec<_> = compiled2
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    assert_eq!(
        errors2.len(),
        1,
        "TraitMethodCall: a poison receiver should yield exactly one (upstream) \
         error with no cascade, got: {:?}",
        errors2.iter().map(|d| &d.message).collect::<Vec<_>>()
    );
    assert!(
        !errors2[0].message.contains("not yet supported"),
        "TraitMethodCall: the obsolete 'not yet supported' placeholder must be \
         gone now that ζ implements instance dispatch; got: {:?}",
        errors2[0].message
    );
    assert!(
        errors2[0].message.contains("pin"),
        "TraitMethodCall: the single error should be the upstream unresolved \
         receiver `pin`, got: {:?}",
        errors2[0].message
    );
}

/// ε-phase lowering contract: the match compiler correctly maps AST patterns to
/// structured `CompiledPattern` values:
/// `MatchPattern::Wildcard` → `CompiledPattern::Wildcard` and
/// `MatchPattern::VariantBind { name, binders }` → `CompiledPattern::VariantBind { name, binders }`
/// where each binder entry is a `(field_name, ValueCellId)` pair freshly allocated
/// for this arm (ε wires binder cell allocation).
///
/// `MatchPattern::Variant` is already exercised by existing compiler tests
/// (constructor_hash_tests, geometry tests).  This test pins the structured ε
/// lowering so a regression — e.g. accidentally emitting a bare string, dropping
/// the Wildcard variant, carrying over the wrong tag name, or dropping binder cells
/// — would be caught before silently breaking exhaustiveness checking or
/// variant-validation downstream.
#[test]
fn gamma_lowering_wildcard_and_variantbind_produce_compiled_patterns() {
    use reify_ir::{CompiledExprKind, CompiledPattern};

    let sp = SourceSpan::prelude();
    let num = |v: f64| reify_ast::Expr {
        kind: reify_ast::ExprKind::NumberLiteral {
            value: v,
            is_real: false,
        },
        span: sp,
    };

    let arms = vec![
        // arm0: Wildcard → CompiledPattern::Wildcard
        reify_ast::MatchArm {
            patterns: vec![reify_ast::MatchPattern::Wildcard],
            body: num(0.0),
            span: sp,
        },
        // arm1: VariantBind → CompiledPattern::VariantBind{name, binders} (ε wires cells)
        reify_ast::MatchArm {
            patterns: vec![reify_ast::MatchPattern::VariantBind {
                name: "Circle".to_string(),
                binders: vec![("radius".to_string(), "r".to_string())],
            }],
            body: num(1.0),
            span: sp,
        },
    ];
    let expr = reify_ast::Expr {
        kind: reify_ast::ExprKind::Match {
            discriminant: Box::new(num(0.0)),
            arms,
        },
        span: sp,
    };

    let scope = CompilationScope::unbound("S");
    let mut diags: Vec<Diagnostic> = vec![];
    let result = compile_expr(&expr, &scope, &crate::type_resolution::EnumTable::default(), &[], &mut diags);

    let CompiledExprKind::Match { arms: compiled_arms, .. } = &result.kind else {
        panic!("expected CompiledExprKind::Match, got: {:?}", result.kind);
    };
    assert_eq!(compiled_arms.len(), 2);
    assert_eq!(
        compiled_arms[0].patterns,
        vec![CompiledPattern::Wildcard],
        "Wildcard should produce CompiledPattern::Wildcard, got: {:?}",
        compiled_arms[0].patterns,
    );
    // ε: VariantBind must produce VariantBind (not Variant); binder field name "radius".
    let CompiledPattern::VariantBind { name, binders } = &compiled_arms[1].patterns[0] else {
        panic!(
            "VariantBind {{ name: \"Circle\", binders: [(\"radius\", \"r\")] }} \
             should produce CompiledPattern::VariantBind, got: {:?}",
            compiled_arms[1].patterns,
        );
    };
    assert_eq!(name, "Circle", "VariantBind tag name mismatch");
    assert_eq!(binders.len(), 1, "expected exactly one binder for \"radius\", got: {:?}", binders);
    assert_eq!(binders[0].0, "radius", "binder field name mismatch");
}

/// ε binder-in-scope contract: when a VariantBind arm body references the bound
/// name (e.g. `r`), it must compile to a `CompiledExprKind::ValueRef` pointing at
/// the binder's freshly-allocated `ValueCellId` — proving the cell is brought into
/// the arm scope by the match compiler.
///
/// RED today: the γ-phase match arm degrades `VariantBind` to `Variant` (binders
/// dropped), so an `Ident("r")` body compiles to an "unresolved name" error
/// instead of a `ValueRef`.
#[test]
fn variantbind_binder_brought_into_arm_scope() {
    use reify_ir::{CompiledExprKind, CompiledPattern};

    let sp = SourceSpan::prelude();
    let num = |v: f64| reify_ast::Expr {
        kind: reify_ast::ExprKind::NumberLiteral {
            value: v,
            is_real: false,
        },
        span: sp,
    };
    let ident = |n: &str| reify_ast::Expr {
        kind: reify_ast::ExprKind::Ident(n.to_string()),
        span: sp,
    };

    // arm0: wildcard → 0.0 (provides a body for the non-binding arm)
    // arm1: Circle{radius: r} → r  (body is just the bound identifier)
    let arms = vec![
        reify_ast::MatchArm {
            patterns: vec![reify_ast::MatchPattern::Wildcard],
            body: num(0.0),
            span: sp,
        },
        reify_ast::MatchArm {
            patterns: vec![reify_ast::MatchPattern::VariantBind {
                name: "Circle".to_string(),
                binders: vec![("radius".to_string(), "r".to_string())],
            }],
            body: ident("r"),
            span: sp,
        },
    ];
    let expr = reify_ast::Expr {
        kind: reify_ast::ExprKind::Match {
            discriminant: Box::new(num(0.0)),
            arms,
        },
        span: sp,
    };

    let scope = CompilationScope::unbound("S");
    let mut diags: Vec<Diagnostic> = vec![];
    let result = compile_expr(&expr, &scope, &crate::type_resolution::EnumTable::default(), &[], &mut diags);

    let CompiledExprKind::Match { arms: compiled_arms, .. } = &result.kind else {
        panic!("expected CompiledExprKind::Match");
    };
    // Extract the binder cell from arm1's pattern.
    let CompiledPattern::VariantBind { binders, .. } = &compiled_arms[1].patterns[0] else {
        panic!(
            "arm1 pattern must be VariantBind with a binder cell; got: {:?}",
            compiled_arms[1].patterns,
        );
    };
    assert_eq!(binders.len(), 1, "expected one binder");
    let binder_cell = &binders[0].1;

    // The arm body (Ident "r") must compile to a ValueRef pointing at the binder cell.
    let CompiledExprKind::ValueRef(ref_cell) = &compiled_arms[1].body.kind else {
        panic!(
            "arm body (Ident \"r\") must compile to ValueRef(binder_cell); \
             got: {:?}\ndiags: {:?}",
            compiled_arms[1].body.kind,
            diags,
        );
    };
    assert_eq!(
        ref_cell, binder_cell,
        "body ValueRef must point at the binder cell"
    );
}
// ── task-4342 step-3a: StructureInstanceCtor.lets collected at lowering ───

/// Build a `TopologyTemplate` with both Param and Let value_cells.
/// Params: nominal (Real), upper_deviation (Real), lower_deviation (Real).
/// Lets:   upper_limit = ValueRef("nominal") + ValueRef("upper_deviation")
///         lower_limit = ValueRef("nominal") - ValueRef("lower_deviation")
fn sct_template_with_lets(
    name: &str,
    params: &[(&str, Option<CompiledExpr>)],
    lets: &[(&str, CompiledExpr)],
) -> crate::types::TopologyTemplate {
    let mut value_cells: Vec<crate::types::ValueCellDecl> = params
        .iter()
        .map(|(pname, default)| crate::types::ValueCellDecl {
            id: ValueCellId::new(name, *pname),
            kind: crate::types::ValueCellKind::Param,
            visibility: crate::types::Visibility::Public,
            is_aux: false,
            cell_type: Type::dimensionless_scalar(),
            default_expr: default.clone(),
            solver_hints: vec![],
            span: SourceSpan::prelude(),
        })
        .collect();
    for (lname, let_expr) in lets {
        value_cells.push(crate::types::ValueCellDecl {
            id: ValueCellId::new(name, *lname),
            kind: crate::types::ValueCellKind::Let,
            visibility: crate::types::Visibility::Public,
            is_aux: false,
            cell_type: let_expr.result_type.clone(),
            default_expr: Some(let_expr.clone()),
            solver_hints: vec![],
            span: SourceSpan::prelude(),
        });
    }
    crate::types::TopologyTemplate {
        module: reify_core::ModulePath::single("test"),
        name: name.to_string(),
        doc: None,
        entity_kind: crate::types::EntityKind::Structure,
        visibility: crate::types::Visibility::Public,
        type_params: vec![],
        trait_bounds: vec![],
        value_cells,
        constraints: vec![],
        realizations: vec![],
        sub_components: vec![],
        relations: vec![],
        ports: vec![],
        connections: vec![],
        guarded_groups: vec![],
        structure_controlling: std::collections::HashSet::new(),
        objective: None,
        meta: std::collections::HashMap::new(),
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

/// step_3a RED: compiling a FunctionCall to a template with Let cells must
/// produce a StructureInstanceCtor whose `lets` list the Let members in
/// declaration order with non-empty compiled exprs.
///
/// RED on current base: `lets` is Vec::new() (step_4 will populate it).
#[test]
fn structure_def_with_let_cells_lowering_emits_lets_in_ctor() {
    // Build a DimensionalTolerance-shaped template:
    //   param nominal, param upper_deviation
    //   let upper_limit = ValueRef(nominal) + ValueRef(upper_deviation)
    let ref_nominal =
        CompiledExpr::value_ref(ValueCellId::new("DimTol", "nominal"), Type::dimensionless_scalar());
    let ref_upper_dev =
        CompiledExpr::value_ref(ValueCellId::new("DimTol", "upper_deviation"), Type::dimensionless_scalar());
    let upper_limit_expr =
        CompiledExpr::binop(BinOp::Add, ref_nominal.clone(), ref_upper_dev.clone(), Type::dimensionless_scalar());

    let tmpl = sct_template_with_lets(
        "DimTol",
        &[
            ("nominal", None),
            ("upper_deviation", None),
        ],
        &[("upper_limit", upper_limit_expr.clone())],
    );

    let mut registry: std::collections::HashMap<String, &crate::types::TopologyTemplate> =
        std::collections::HashMap::new();
    registry.insert("DimTol".to_string(), &tmpl);
    let env = RegistryEnv(&registry);
    let mut scope = CompilationScope::new("Host", &env, &crate::scope::module_env_view::NoModules);
    scope.is_entity_scope = true;

    let mut diags: Vec<Diagnostic> = vec![];
    // Call DimTol(5.0, 0.02) — both params supplied as positional args.
    let result = compile_expr(
        &call_expr("DimTol", vec![num_expr(5.0), num_expr(0.02)]),
        &scope,
        &crate::type_resolution::EnumTable::default(),
        &[],
        &mut diags,
    );

    // Must lower to StructureInstanceCtor.
    match &result.kind {
        CompiledExprKind::StructureInstanceCtor { ordered_args, defaults, lets, .. } => {
            assert_eq!(ordered_args.len(), 2, "both params supplied as ordered_args");
            assert!(defaults.is_empty(), "no uncovered defaults");
            // RED: currently lets is Vec::new() because step_4 is not yet done.
            assert_eq!(
                lets.len(), 1,
                "one Let cell (upper_limit) must be present in the ctor; got {} lets: {:?}",
                lets.len(),
                lets.iter().map(|(n, _)| n).collect::<Vec<_>>()
            );
            assert_eq!(lets[0].0, "upper_limit", "Let member name must be upper_limit");
            // The let expr must be non-trivial (not just Undef or Error).
            assert_ne!(
                lets[0].1.result_type,
                Type::Error,
                "let expr result_type must not be Error (should be Real)"
            );
        }
        other => panic!("expected StructureInstanceCtor, got {:?}", other),
    }
}

// ── task-4701 test helpers ────────────────────────────────────────────────

fn list_lit_expr(elems: Vec<reify_ast::Expr>) -> reify_ast::Expr {
    reify_ast::Expr {
        kind: reify_ast::ExprKind::ListLiteral(elems),
        span: SourceSpan::prelude(),
    }
}

fn set_lit_expr(elems: Vec<reify_ast::Expr>) -> reify_ast::Expr {
    reify_ast::Expr {
        kind: reify_ast::ExprKind::SetLiteral(elems),
        span: SourceSpan::prelude(),
    }
}

fn map_lit_expr(entries: Vec<(reify_ast::Expr, reify_ast::Expr)>) -> reify_ast::Expr {
    reify_ast::Expr {
        kind: reify_ast::ExprKind::MapLiteral(entries),
        span: SourceSpan::prelude(),
    }
}

fn bool_lit_expr(b: bool) -> reify_ast::Expr {
    reify_ast::Expr {
        kind: reify_ast::ExprKind::BoolLiteral(b),
        span: SourceSpan::prelude(),
    }
}

fn string_lit_expr(s: &str) -> reify_ast::Expr {
    reify_ast::Expr {
        kind: reify_ast::ExprKind::StringLiteral(s.to_string()),
        span: SourceSpan::prelude(),
    }
}

// ── task-4701 step-3 RED: List-arm tests via compile_expr_guarded_with_expected
// Fails to compile until step-4 introduces the function.

#[test]
fn list_arm_engaged_empty_resolves_to_expected_elem_no_warning() {
    let scope = CompilationScope::unbound("S");
    let expr = list_lit_expr(vec![]);
    let mut diags: Vec<Diagnostic> = vec![];
    let expected = Type::List(Box::new(Type::Int));
    let result = compile_expr_guarded_with_expected(
        &expr, &scope, &crate::type_resolution::EnumTable::default(), &[], &mut diags, None, &mut 0, Some(&expected),
    );
    assert_eq!(result.result_type, Type::List(Box::new(Type::Int)));
    assert!(diags.is_empty(), "engaged empty list must produce no warnings, got: {:?}", diags);
}

#[test]
fn list_arm_none_empty_warns_and_defaults_to_real() {
    let scope = CompilationScope::unbound("S");
    let expr = list_lit_expr(vec![]);
    let mut diags: Vec<Diagnostic> = vec![];
    let result = compile_expr_guarded_with_expected(
        &expr, &scope, &crate::type_resolution::EnumTable::default(), &[], &mut diags, None, &mut 0, None,
    );
    assert_eq!(result.result_type, Type::List(Box::new(Type::dimensionless_scalar())));
    assert_eq!(diags.len(), 1, "expected exactly one warning for unresolved empty list, got: {:?}", diags);
    assert!(
        diags[0].message.contains("cannot infer element type of empty list"),
        "warning must mention 'cannot infer element type of empty list', got: {:?}",
        diags[0].message,
    );
}
// ── end task-4701 step-3 ─────────────────────────────────────────────────

// ── task-4701 step-5 RED: List recursion + §11 scope-guard tests ─────────
// These fail RED until step-6 pushes expected_elem into child compilation.

#[test]
fn list_arm_engaged_nested_empty_resolves_inner_elem_type() {
    // [[]] with expected List<List<Int>> → inner [] must resolve to List<Int> (no warning)
    let scope = CompilationScope::unbound("S");
    let inner_empty = list_lit_expr(vec![]);
    let outer = list_lit_expr(vec![inner_empty]);
    let mut diags: Vec<Diagnostic> = vec![];
    let expected = Type::List(Box::new(Type::List(Box::new(Type::Int))));
    let result = compile_expr_guarded_with_expected(
        &outer, &scope, &crate::type_resolution::EnumTable::default(), &[], &mut diags, None, &mut 0, Some(&expected),
    );
    assert_eq!(result.result_type, Type::List(Box::new(Type::List(Box::new(Type::Int)))));
    assert!(diags.is_empty(), "nested empty list must produce no warnings, got: {:?}", diags);
}

#[test]
fn list_arm_engaged_non_empty_uses_actual_child_type_not_expected() {
    // [true] with expected List<Int> → result is List<Bool> (§11: no enforcement)
    let scope = CompilationScope::unbound("S");
    let list_expr = list_lit_expr(vec![bool_lit_expr(true)]);
    let mut diags: Vec<Diagnostic> = vec![];
    let expected = Type::List(Box::new(Type::Int));
    let result = compile_expr_guarded_with_expected(
        &list_expr, &scope, &crate::type_resolution::EnumTable::default(), &[], &mut diags, None, &mut 0, Some(&expected),
    );
    assert_eq!(result.result_type, Type::List(Box::new(Type::Bool)));
    assert!(diags.is_empty(), "non-empty engaged list must produce no warnings, got: {:?}", diags);
}
// ── end task-4701 step-5 ─────────────────────────────────────────────────

// ── task-4701 step-7 RED: SetLiteral-arm tests ───────────────────────────
// RED until step-8 wires set_engagement into the SetLiteral arm.

#[test]
fn set_arm_engaged_empty_resolves_to_expected_elem_no_warning() {
    let scope = CompilationScope::unbound("S");
    let expr = set_lit_expr(vec![]);
    let mut diags: Vec<Diagnostic> = vec![];
    let expected = Type::Set(Box::new(Type::Int));
    let result = compile_expr_guarded_with_expected(
        &expr, &scope, &crate::type_resolution::EnumTable::default(), &[], &mut diags, None, &mut 0, Some(&expected),
    );
    assert_eq!(result.result_type, Type::Set(Box::new(Type::Int)));
    assert!(diags.is_empty(), "engaged empty set must produce no warnings, got: {:?}", diags);
}

#[test]
fn set_arm_engaged_nested_empty_list_elem_resolves() {
    // set{ [] } with expected Set<List<Int>> → inner [] resolves to List<Int>, no warning
    let scope = CompilationScope::unbound("S");
    let inner_empty = list_lit_expr(vec![]);
    let expr = set_lit_expr(vec![inner_empty]);
    let mut diags: Vec<Diagnostic> = vec![];
    let expected = Type::Set(Box::new(Type::List(Box::new(Type::Int))));
    let result = compile_expr_guarded_with_expected(
        &expr, &scope, &crate::type_resolution::EnumTable::default(), &[], &mut diags, None, &mut 0, Some(&expected),
    );
    assert_eq!(result.result_type, Type::Set(Box::new(Type::List(Box::new(Type::Int)))));
    assert!(diags.is_empty(), "engaged set with nested empty list must produce no warnings, got: {:?}", diags);
}

#[test]
fn set_arm_engaged_non_empty_uses_actual_child_type_not_expected() {
    // set{true} with expected Set<Int> → result is Set<Bool> (§11: no enforcement), no diag
    let scope = CompilationScope::unbound("S");
    let expr = set_lit_expr(vec![bool_lit_expr(true)]);
    let mut diags: Vec<Diagnostic> = vec![];
    let expected = Type::Set(Box::new(Type::Int));
    let result = compile_expr_guarded_with_expected(
        &expr, &scope, &crate::type_resolution::EnumTable::default(), &[], &mut diags, None, &mut 0, Some(&expected),
    );
    assert_eq!(result.result_type, Type::Set(Box::new(Type::Bool)));
    assert!(diags.is_empty(), "non-empty engaged set must produce no warnings, got: {:?}", diags);
}

#[test]
fn set_arm_none_empty_warns_and_defaults_to_real() {
    let scope = CompilationScope::unbound("S");
    let expr = set_lit_expr(vec![]);
    let mut diags: Vec<Diagnostic> = vec![];
    let result = compile_expr_guarded_with_expected(
        &expr, &scope, &crate::type_resolution::EnumTable::default(), &[], &mut diags, None, &mut 0, None,
    );
    assert_eq!(result.result_type, Type::Set(Box::new(Type::dimensionless_scalar())));
    assert_eq!(diags.len(), 1, "expected exactly one warning for unresolved empty set, got: {:?}", diags);
    assert!(
        diags[0].message.contains("cannot infer element type of empty set"),
        "warning must mention 'cannot infer element type of empty set', got: {:?}",
        diags[0].message,
    );
}
// ── end task-4701 step-7 ─────────────────────────────────────────────────

// ── task-4701 step-9 RED: MapLiteral-arm tests ───────────────────────────
// RED until step-10 wires map_engagement into the MapLiteral arm.

#[test]
fn map_arm_engaged_empty_resolves_to_expected_key_val_no_warning() {
    // empty map with expected Map<String, Int> → no warning, result is Map<String, Int>
    let scope = CompilationScope::unbound("S");
    let expr = map_lit_expr(vec![]);
    let mut diags: Vec<Diagnostic> = vec![];
    let expected = Type::Map(Box::new(Type::String), Box::new(Type::Int));
    let result = compile_expr_guarded_with_expected(
        &expr, &scope, &crate::type_resolution::EnumTable::default(), &[], &mut diags, None, &mut 0, Some(&expected),
    );
    assert_eq!(result.result_type, Type::Map(Box::new(Type::String), Box::new(Type::Int)));
    assert!(diags.is_empty(), "engaged empty map must produce no warnings, got: {:?}", diags);
}

#[test]
fn map_arm_engaged_value_nested_empty_list_resolves() {
    // map{"k": []} with expected Map<String, List<Int>> → value [] resolves to List<Int>, no warning
    let scope = CompilationScope::unbound("S");
    let key = string_lit_expr("k");
    let val = list_lit_expr(vec![]);
    let expr = map_lit_expr(vec![(key, val)]);
    let mut diags: Vec<Diagnostic> = vec![];
    let expected = Type::Map(Box::new(Type::String), Box::new(Type::List(Box::new(Type::Int))));
    let result = compile_expr_guarded_with_expected(
        &expr, &scope, &crate::type_resolution::EnumTable::default(), &[], &mut diags, None, &mut 0, Some(&expected),
    );
    assert_eq!(
        result.result_type,
        Type::Map(Box::new(Type::String), Box::new(Type::List(Box::new(Type::Int)))),
    );
    assert!(diags.is_empty(), "engaged map with nested empty list value must produce no warnings, got: {:?}", diags);
}

#[test]
fn map_arm_engaged_non_empty_uses_actual_child_types_not_expected() {
    // map{"k": true} with expected Map<String, Int> → result is Map<String, Bool>
    // (§11: no enforcement on non-empty engaged literals), no diag
    let scope = CompilationScope::unbound("S");
    let key = string_lit_expr("k");
    let val = bool_lit_expr(true);
    let expr = map_lit_expr(vec![(key, val)]);
    let mut diags: Vec<Diagnostic> = vec![];
    let expected = Type::Map(Box::new(Type::String), Box::new(Type::Int));
    let result = compile_expr_guarded_with_expected(
        &expr, &scope, &crate::type_resolution::EnumTable::default(), &[], &mut diags, None, &mut 0, Some(&expected),
    );
    assert_eq!(
        result.result_type,
        Type::Map(Box::new(Type::String), Box::new(Type::Bool)),
    );
    assert!(diags.is_empty(), "non-empty engaged map must produce no warnings, got: {:?}", diags);
}

#[test]
fn map_arm_none_empty_warns_and_defaults_to_string_real() {
    // None empty map → warn at key step, key defaults to String, val to Real
    let scope = CompilationScope::unbound("S");
    let expr = map_lit_expr(vec![]);
    let mut diags: Vec<Diagnostic> = vec![];
    let result = compile_expr_guarded_with_expected(
        &expr, &scope, &crate::type_resolution::EnumTable::default(), &[], &mut diags, None, &mut 0, None,
    );
    assert_eq!(
        result.result_type,
        Type::Map(Box::new(Type::String), Box::new(Type::dimensionless_scalar())),
    );
    assert_eq!(diags.len(), 1, "expected exactly one warning for unresolved empty map, got: {:?}", diags);
    assert!(
        diags[0].message.contains("cannot infer key type of empty map"),
        "warning must mention 'cannot infer key type of empty map', got: {:?}",
        diags[0].message,
    );
}
// ── end task-4701 step-9 ─────────────────────────────────────────────────

// ── task-4702 step-1 RED: KindMismatch arm CollectionLiteralKindMismatch tests ──
// RED today: the merged KindMismatch|NotEngaged arm emits no error.
// Empty literal → emits "cannot infer element type" warning (code=None).
// Non-empty literal → emits nothing (0 diagnostics).
// β step-2 splits the KindMismatch arm to emit exactly one
// CollectionLiteralKindMismatch error and suppress the warning.

#[test]
fn list_arm_kind_mismatch_error_empty() {
    // [] with expected Int (not List<_>) → exactly one CollectionLiteralKindMismatch error;
    // result_type is the natural default List<dimensionless_scalar> (no Type::Error poison).
    let scope = CompilationScope::unbound("S");
    let expr = list_lit_expr(vec![]);
    let mut diags: Vec<Diagnostic> = vec![];
    let expected = Type::Int; // kind mismatch: Int ≠ List<_>
    let result = compile_expr_guarded_with_expected(
        &expr, &scope, &crate::type_resolution::EnumTable::default(), &[], &mut diags, None, &mut 0, Some(&expected),
    );
    assert_eq!(
        result.result_type,
        Type::List(Box::new(Type::dimensionless_scalar())),
        "result_type must be the natural default (no Type::Error poison), got: {:?}",
        result.result_type,
    );
    assert_eq!(diags.len(), 1, "expected exactly one diagnostic, got: {:?}", diags);
    assert_eq!(
        diags[0].code,
        Some(DiagnosticCode::CollectionLiteralKindMismatch),
        "expected CollectionLiteralKindMismatch code, got: {:?}",
        diags[0].code,
    );
    assert_eq!(
        diags[0].severity,
        Severity::Error,
        "expected Severity::Error, got: {:?}",
        diags[0].severity,
    );
    assert!(
        diags[0].message.contains("cannot satisfy annotation"),
        "message must contain 'cannot satisfy annotation', got: {:?}",
        diags[0].message,
    );
    assert!(
        !diags[0].labels.is_empty() && diags[0].labels[0].span == SourceSpan::prelude(),
        "label span must equal expr.span (prelude), got: {:?}",
        diags[0].labels,
    );
}

#[test]
fn list_arm_kind_mismatch_error_nonempty() {
    // [true] with expected Int (not List<_>) → exactly one CollectionLiteralKindMismatch error.
    let scope = CompilationScope::unbound("S");
    let expr = list_lit_expr(vec![bool_lit_expr(true)]);
    let mut diags: Vec<Diagnostic> = vec![];
    let expected = Type::Int; // kind mismatch: Int ≠ List<_>
    let _ = compile_expr_guarded_with_expected(
        &expr, &scope, &crate::type_resolution::EnumTable::default(), &[], &mut diags, None, &mut 0, Some(&expected),
    );
    assert_eq!(diags.len(), 1, "expected exactly one diagnostic, got: {:?}", diags);
    assert_eq!(
        diags[0].code,
        Some(DiagnosticCode::CollectionLiteralKindMismatch),
        "expected CollectionLiteralKindMismatch code, got: {:?}",
        diags[0].code,
    );
    assert_eq!(diags[0].severity, Severity::Error);
    assert!(
        diags[0].message.contains("cannot satisfy annotation"),
        "message must contain 'cannot satisfy annotation', got: {:?}",
        diags[0].message,
    );
    assert!(
        !diags[0].labels.is_empty() && diags[0].labels[0].span == SourceSpan::prelude(),
        "label span must equal expr.span (prelude), got: {:?}",
        diags[0].labels,
    );
}

#[test]
fn set_arm_kind_mismatch_error_empty() {
    // set{} with expected List<Int> (not Set<_>) → exactly one CollectionLiteralKindMismatch error;
    // result_type is the natural default Set<dimensionless_scalar> (no Type::Error poison).
    let scope = CompilationScope::unbound("S");
    let expr = set_lit_expr(vec![]);
    let mut diags: Vec<Diagnostic> = vec![];
    let expected = Type::List(Box::new(Type::Int)); // kind mismatch: List ≠ Set<_>
    let result = compile_expr_guarded_with_expected(
        &expr, &scope, &crate::type_resolution::EnumTable::default(), &[], &mut diags, None, &mut 0, Some(&expected),
    );
    assert_eq!(
        result.result_type,
        Type::Set(Box::new(Type::dimensionless_scalar())),
        "result_type must be the natural default (no Type::Error poison), got: {:?}",
        result.result_type,
    );
    assert_eq!(diags.len(), 1, "expected exactly one diagnostic, got: {:?}", diags);
    assert_eq!(
        diags[0].code,
        Some(DiagnosticCode::CollectionLiteralKindMismatch),
        "expected CollectionLiteralKindMismatch code, got: {:?}",
        diags[0].code,
    );
    assert_eq!(diags[0].severity, Severity::Error);
    assert!(
        diags[0].message.contains("cannot satisfy annotation"),
        "message must contain 'cannot satisfy annotation', got: {:?}",
        diags[0].message,
    );
    assert!(
        !diags[0].labels.is_empty() && diags[0].labels[0].span == SourceSpan::prelude(),
        "label span must equal expr.span (prelude), got: {:?}",
        diags[0].labels,
    );
}

#[test]
fn set_arm_kind_mismatch_error_nonempty() {
    // set{true} with expected List<Int> (not Set<_>) → exactly one CollectionLiteralKindMismatch error.
    let scope = CompilationScope::unbound("S");
    let expr = set_lit_expr(vec![bool_lit_expr(true)]);
    let mut diags: Vec<Diagnostic> = vec![];
    let expected = Type::List(Box::new(Type::Int)); // kind mismatch: List ≠ Set<_>
    let _ = compile_expr_guarded_with_expected(
        &expr, &scope, &crate::type_resolution::EnumTable::default(), &[], &mut diags, None, &mut 0, Some(&expected),
    );
    assert_eq!(diags.len(), 1, "expected exactly one diagnostic, got: {:?}", diags);
    assert_eq!(
        diags[0].code,
        Some(DiagnosticCode::CollectionLiteralKindMismatch),
        "expected CollectionLiteralKindMismatch code, got: {:?}",
        diags[0].code,
    );
    assert_eq!(diags[0].severity, Severity::Error);
    assert!(
        diags[0].message.contains("cannot satisfy annotation"),
        "message must contain 'cannot satisfy annotation', got: {:?}",
        diags[0].message,
    );
    assert!(
        !diags[0].labels.is_empty() && diags[0].labels[0].span == SourceSpan::prelude(),
        "label span must equal expr.span (prelude), got: {:?}",
        diags[0].labels,
    );
}

#[test]
fn map_arm_kind_mismatch_error_empty() {
    // map{} with expected Int (not Map<_,_>) → exactly one CollectionLiteralKindMismatch error;
    // result_type is the natural default Map<String, dimensionless_scalar> (no Type::Error poison).
    let scope = CompilationScope::unbound("S");
    let expr = map_lit_expr(vec![]);
    let mut diags: Vec<Diagnostic> = vec![];
    let expected = Type::Int; // kind mismatch: Int ≠ Map<_,_>
    let result = compile_expr_guarded_with_expected(
        &expr, &scope, &crate::type_resolution::EnumTable::default(), &[], &mut diags, None, &mut 0, Some(&expected),
    );
    assert_eq!(
        result.result_type,
        Type::Map(Box::new(Type::String), Box::new(Type::dimensionless_scalar())),
        "result_type must be the natural default (no Type::Error poison), got: {:?}",
        result.result_type,
    );
    assert_eq!(diags.len(), 1, "expected exactly one diagnostic, got: {:?}", diags);
    assert_eq!(
        diags[0].code,
        Some(DiagnosticCode::CollectionLiteralKindMismatch),
        "expected CollectionLiteralKindMismatch code, got: {:?}",
        diags[0].code,
    );
    assert_eq!(diags[0].severity, Severity::Error);
    assert!(
        diags[0].message.contains("cannot satisfy annotation"),
        "message must contain 'cannot satisfy annotation', got: {:?}",
        diags[0].message,
    );
    assert!(
        !diags[0].labels.is_empty() && diags[0].labels[0].span == SourceSpan::prelude(),
        "label span must equal expr.span (prelude), got: {:?}",
        diags[0].labels,
    );
}

#[test]
fn map_arm_kind_mismatch_error_nonempty() {
    // map{"k": true} with expected Int (not Map<_,_>) → exactly one CollectionLiteralKindMismatch error.
    let scope = CompilationScope::unbound("S");
    let expr = map_lit_expr(vec![(string_lit_expr("k"), bool_lit_expr(true))]);
    let mut diags: Vec<Diagnostic> = vec![];
    let expected = Type::Int; // kind mismatch: Int ≠ Map<_,_>
    let _ = compile_expr_guarded_with_expected(
        &expr, &scope, &crate::type_resolution::EnumTable::default(), &[], &mut diags, None, &mut 0, Some(&expected),
    );
    assert_eq!(diags.len(), 1, "expected exactly one diagnostic, got: {:?}", diags);
    assert_eq!(
        diags[0].code,
        Some(DiagnosticCode::CollectionLiteralKindMismatch),
        "expected CollectionLiteralKindMismatch code, got: {:?}",
        diags[0].code,
    );
    assert_eq!(diags[0].severity, Severity::Error);
    assert!(
        diags[0].message.contains("cannot satisfy annotation"),
        "message must contain 'cannot satisfy annotation', got: {:?}",
        diags[0].message,
    );
    assert!(
        !diags[0].labels.is_empty() && diags[0].labels[0].span == SourceSpan::prelude(),
        "label span must equal expr.span (prelude), got: {:?}",
        diags[0].labels,
    );
}
// ── end task-4702 step-1 ─────────────────────────────────────────────────

/// End-to-end compile-pipeline test for the Mul/Div operand-kind guard
/// (task compiler-type-hygiene β2, `E_ArithOperandKind`): a concrete,
/// runtime-unsupported operand pairing — a struct instance × a struct
/// instance, one of the `Type::StructureRef`/`Type::Applied`/`Type::Union`
/// kinds the guard above deliberately does NOT skip (see its doc comment:
/// "correctly hard-erroring on them is this task's entire purpose, not a
/// regression") — must actually reach the guard through the full
/// `bootstrap_compile_source` pipeline (parse → resolve → `compile_binop`), not
/// just the unit-level `infer_mul_div_result` partition exercised in
/// `operator_typing.rs`'s test module. Mirrors
/// `undef_literal_compile_tests.rs`'s `get_let_expr`-based pattern for
/// inspecting a compiled `let` binding's `result_type` directly, via
/// `get_let_expr_in` (this module declares two structure defs, so the
/// template is looked up by name rather than relying on "first template").
#[test]
fn struct_times_struct_emits_arith_operand_kind_and_poisons_result() {
    use reify_test_support::{bootstrap_compile_source, get_let_expr_in};

    let source = r#"
structure def Widget {
    param width : Real = 3.5
}
structure S {
    param w1 : Widget
    param w2 : Widget
    let a = w1 * w2
}
"#;
    let compiled = bootstrap_compile_source(source);

    // Exactly one ArithOperandKind — the guard's poison-and-emit contract,
    // not just an absence/presence check.
    let arith_count = compiled
        .diagnostics
        .iter()
        .filter(|d| d.code == Some(DiagnosticCode::ArithOperandKind))
        .count();
    assert_eq!(
        arith_count, 1,
        "expected exactly ONE ArithOperandKind for `w1 * w2` (struct × \
         struct, a concrete runtime-unsupported operand kind); got \
         {arith_count}: {:?}",
        compiled.diagnostics
    );

    // The guard must also poison `a`'s static result type to Type::Error
    // (not merely emit a diagnostic beside an unpoisoned type) — this is
    // the anti-cascade half of the contract, unverified by a diagnostics-
    // only assertion.
    let expr = get_let_expr_in(&compiled, "S", "a");
    assert_eq!(
        expr.result_type,
        Type::Error,
        "`w1 * w2` (struct × struct) must poison `a`'s result_type to \
         Type::Error, got: {:?}",
        expr.result_type
    );
}

/// End-to-end no-false-positive test for the Mul/Div operand-kind guard,
/// complementing the hard-error test above: a concrete, runtime-SUPPORTED
/// operand pairing — two dimensioned `Scalar` params of DIFFERENT
/// dimensions (`Length` and `Time`) — must reach the guard through the
/// full `bootstrap_compile_source` pipeline and emit ZERO `ArithOperandKind`, while
/// the COMBINED dimension `infer_mul_div_result`'s Scalar⊗Scalar arm
/// computes (pinned at the unit level by
/// `infer_mul_div_result_scalar_times_scalar_multiplies_dimensions` in
/// `operator_typing.rs`) actually reaches `result_type` unchanged. The
/// supported partition was previously exercised only at the
/// `infer_mul_div_result` unit level (never through the real guard's `if
/// let Some(None)` branch in `compile_binop`) — a diagnostics-only
/// no-error assertion alone would not catch the guard misfiring on a
/// `Some` result and falling back to the `Type::Int` placeholder instead
/// of the correctly-dimensioned type.
#[test]
fn scalar_times_scalar_of_different_dimensions_emits_no_arith_operand_kind_and_combines_dimension()
 {
    use reify_test_support::{bootstrap_compile_source, get_let_expr_in};

    let source = r#"
structure S {
    param len : Length
    param t : Time
    let v = len * t
}
"#;
    let compiled = bootstrap_compile_source(source);

    let arith_count = compiled
        .diagnostics
        .iter()
        .filter(|d| d.code == Some(DiagnosticCode::ArithOperandKind))
        .count();
    assert_eq!(
        arith_count, 0,
        "`len * t` (Scalar<Length> * Scalar<Time>, runtime-supported \
         dimension algebra) must NOT emit ArithOperandKind; got \
         {arith_count}: {:?}",
        compiled.diagnostics
    );

    let expr = get_let_expr_in(&compiled, "S", "v");
    assert_eq!(
        expr.result_type,
        Type::Scalar {
            dimension: DimensionVector::LENGTH.mul(&DimensionVector::TIME),
        },
        "`len * t` must produce the correctly-COMBINED Length\u{d7}Time \
         dimension (not a placeholder or poisoned type); got: {:?}",
        expr.result_type
    );
}

/// `Scalar<Q> * Scalar<Q>` inside a dimension-kinded generic fn body —
/// `Type::ScalarParam("Q")` on both sides — goes through the real Mul/Div
/// operand-kind guard in `compile_expr_guarded_with_expected_inner`'s
/// binary-operator arm: it is runtime-legal, so it never emits
/// `ArithOperandKind`, but its Q² result is not expressible as `Scalar<Q>`,
/// so the guard emits `DimParamCompound` and poisons the result.
#[test]
fn scalar_param_times_scalar_param_in_generic_fn_is_a_compound_dimension_not_arith_operand_kind() {
    use reify_test_support::bootstrap_compile_source;

    let source = r#"
fn area<Q: Dimension>(x: Scalar<Q>) -> Scalar<Q> {
    x * x
}
"#;
    let compiled = bootstrap_compile_source(source);

    let arith_count = compiled
        .diagnostics
        .iter()
        .filter(|d| d.code == Some(DiagnosticCode::ArithOperandKind))
        .count();
    assert_eq!(
        arith_count, 0,
        "`Scalar<Q> * Scalar<Q>` inside a generic fn body must NOT emit \
         ArithOperandKind (the pairing is runtime-legal); got \
         {arith_count}: {:?}",
        compiled.diagnostics
    );

    // Half two: the Q² value is never typed `Scalar<Q>`. The guard reports
    // the compound dimension and poisons the result.
    assert!(
        compiled
            .diagnostics
            .iter()
            .any(|d| d.code == Some(DiagnosticCode::DimParamCompound)),
        "`x * x` must emit DimParamCompound; got: {:?}",
        compiled.diagnostics
    );
    let area_fn = compiled
        .functions
        .iter()
        .find(|f| f.name == "area")
        .expect("area function should be compiled");
    assert_eq!(
        area_fn.body.result_expr.result_type,
        Type::Error,
        "`x * x` must poison to Type::Error, never propagate ScalarParam(\"Q\"); got: {:?}",
        area_fn.body.result_expr.result_type
    );
}

// ── compiler-type-hygiene ε1 step-1 ─────────────────────────────────────

/// CHARACTERIZATION (compiler-type-hygiene ε1, step-1): `.count` on a
/// NON-collection receiver types to `Type::Int` with NO diagnostic.
///
/// The collection-aggregation dispatch's `"count" => Type::Int` arm (the
/// shared fall-through tail, member_access.rs's
/// `member_access_aggregation_or_unsupported`) is intentionally
/// receiver-agnostic: per its own doc comment, it returns `Type::Int` for
/// ANY receiver reaching this arm, not just List/Map/collection-sub
/// receivers — the forall-count synthesis path relies on this being
/// unconditional. Every existing `.count` test in the repo
/// (`collection_compile_tests.rs`, `collection_sub_tests.rs`,
/// `wrong_receiver_member_tests.rs`) exercises a List/collection-sub
/// receiver; a plain leaf receiver (e.g. `Type::Int`) has ZERO coverage
/// today. This is the one true coverage gap the ε1 reshape's grouped
/// 28-variant tail arm must reproduce byte-for-byte.
///
/// `n : Int` is not one of the 11 "special" receiver classes
/// (StructureRef/TraitObject/TypeParam/datum/feature), so `n.count`
/// exercises the reshape's grouped tail arm directly (not a
/// fall-through residual from one of the special arms).
#[test]
fn count_on_non_collection_int_receiver_types_to_int_with_no_diagnostics() {
    use reify_test_support::{bootstrap_compile_source, get_let_expr};

    let source = r#"
structure S {
    param n : Int = 5
    let y = n.count
}
"#;
    let m = bootstrap_compile_source(source);

    assert!(
        m.diagnostics.is_empty(),
        "expected zero diagnostics for `n.count` on a plain Int receiver, got: {:?}",
        m.diagnostics
    );

    let expr = get_let_expr(&m, "y");
    assert_eq!(
        expr.result_type,
        Type::Int,
        "expected `n.count` on a Type::Int receiver to type as Type::Int \
         (the receiver-agnostic count arm), got: {:?}",
        expr.result_type
    );
}

// ── compiler-type-hygiene ε1 step-3 ─────────────────────────────────────
//
// Characterize the fall-through routing into `member_access_aggregation_
// or_unsupported` (step-2) plus the exact poison wording, ahead of the
// exhaustive-match conversion (step-6). These are the paths a naive match
// most easily breaks: the tail's message string, and the three arms whose
// *residual* (not their happy path) reaches the tail.

/// True iff `diagnostics` has exactly one `Severity::Error` entry; returns
/// it. Local equivalent of `wrong_receiver_member_tests.rs`'s
/// `has_error_code`/`error_count` pair, shaped for these single-diagnostic
/// pinning tests (reused across all four step-3 tests below).
///
/// Deliberately typed over `&[Diagnostic]` (from `reify_core`, which has
/// no dependency back onto this crate) rather than `&CompiledModule`:
/// `reify_test_support` is a dev-dependency that itself depends on
/// `reify-compiler`, so this crate's OWN `--lib` unit-test binary and the
/// ordinary rlib `reify_test_support` links against are two separate
/// compilations — a locally-declared `&CompiledModule` parameter would be
/// a nominally different (if structurally identical) type from the
/// `CompiledModule` returned by `reify_test_support::bootstrap_compile_source`, and
/// the two would not type-check against each other. Passing
/// `&m.diagnostics` sidesteps this entirely.
#[track_caller]
fn the_one_error(diagnostics: &[Diagnostic]) -> &Diagnostic {
    let errors: Vec<_> = diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    assert_eq!(
        errors.len(),
        1,
        "expected exactly one Severity::Error diagnostic, got: {:?}",
        diagnostics
    );
    errors[0]
}

/// (a) EXACT poison-message pin: an unsupported, non-aggregation member on
/// a plain (non-special) receiver must emit `member access not yet
/// supported: .foo` verbatim, with no `DiagnosticCode`. No existing test
/// pins the exact per-member string — byte-identity (PRD §8 row 12)
/// requires it, since a naive match conversion could easily reword or
/// drop the `.{member}` suffix.
#[test]
fn unsupported_member_on_plain_receiver_pins_exact_poison_message() {
    use reify_test_support::{bootstrap_compile_source, get_let_expr};

    let source = r#"
structure S {
    param n : Int = 5
    let y = n.foo
}
"#;
    let m = bootstrap_compile_source(source);
    let err = the_one_error(&m.diagnostics);
    assert_eq!(
        err.message, "member access not yet supported: .foo",
        "poison message must be byte-identical; got: {:?}",
        err.message
    );
    assert_eq!(
        err.code, None,
        "generic poison-tail diagnostic must carry no DiagnosticCode; got: {:?}",
        err.code
    );

    let expr = get_let_expr(&m, "y");
    assert_eq!(expr.result_type, Type::Error);
}

/// (b) `.sum` on a non-List/non-Map receiver must emit
/// `DiagnosticCode::AggregationReceiverNotCollection` and type as
/// `Type::Error` (anti-cascade). Mirrors
/// `wrong_receiver_member_tests.rs::sum_on_non_list_receiver_emits_error`
/// (a different receiver shape) as an in-file regression net local to the
/// file being reshaped.
#[test]
fn sum_on_non_collection_receiver_emits_aggregation_receiver_not_collection() {
    use reify_test_support::{bootstrap_compile_source, get_let_expr};

    let source = r#"
structure S {
    param n : Int = 5
    let y = n.sum
}
"#;
    let m = bootstrap_compile_source(source);
    let err = the_one_error(&m.diagnostics);
    assert_eq!(
        err.code,
        Some(DiagnosticCode::AggregationReceiverNotCollection),
        "expected AggregationReceiverNotCollection; got: {:?}",
        err
    );

    let expr = get_let_expr(&m, "y");
    assert_eq!(expr.result_type, Type::Error);
}

/// (c) A datum receiver (`Axis`) accessed with a member that is neither a
/// recognized datum-projection member (a `DatumMember`) nor a
/// collection-aggregation member must fall through PAST the datum-
/// projection arm entirely — that arm only fires for a RECOGNIZED member
/// (guard: `DatumMember::from_name(member).is_some()`)
/// — to the generic poison tail, NOT `DatumProjectionUnavailable` (that
/// code is reserved for a recognized-but-inapplicable projection, e.g.
/// `point.dir`). Proves the datum fall-through residual routes to the
/// shared tail.
#[test]
fn unsupported_member_on_datum_receiver_falls_through_to_poison_tail() {
    use reify_test_support::bootstrap_compile_source;

    let source = r#"
structure S {
    param a : Axis
    let y = a.foo
}
"#;
    let m = bootstrap_compile_source(source);
    let err = the_one_error(&m.diagnostics);
    assert_eq!(
        err.message, "member access not yet supported: .foo",
        "datum fall-through must reach the byte-identical generic poison \
         message; got: {:?}",
        err.message
    );
    assert_eq!(
        err.code, None,
        "must NOT be DatumProjectionUnavailable/Ambiguous (reserved for a \
         recognized member on the wrong datum) nor any other named code; \
         got: {:?}",
        err.code
    );
}

/// (d) A `Type::TypeParam`-typed receiver whose compiled object is NOT a
/// `ValueRef` must fall through the `TypeParam` branch's `if let
/// CompiledExprKind::ValueRef(..)` guard to the generic poison tail — NOT
/// `TypeParamMemberNotInBound` (that code requires the ValueRef path to
/// even run the bound-trait lookup). Proves the TypeParam non-ValueRef
/// fall-through residual documented at member_access.rs's
/// `member_access_on_type_param` "If the receiver is not a ValueRef (e.g. a
/// nested expr)" comment.
///
/// Receiver shape: `seals[0]` where `seals : List<T>` is a plain param
/// (NOT a registered `collection_sub`, so Part A's `<col>[i].member`
/// pre-check does not intercept it). The general `IndexAccess` arm always
/// builds a fresh `CompiledExpr::index_access(...)` node — it never
/// collapses to a flat `ValueRef` — so `seals[0]` carries
/// `result_type == Type::TypeParam("T")` with `kind = IndexAccess`,
/// exactly the "nested expr" the fall-through comment anticipates.
#[test]
fn typeparam_receiver_via_non_valueref_expr_falls_through_to_poison_tail() {
    use reify_test_support::bootstrap_compile_source;

    let source = r#"
trait Seal {
    param thickness : Length
}

structure def Bearing<T: Seal> {
    param seals : List<T>
    let y = seals[0].thickness
}
"#;
    let m = bootstrap_compile_source(source);
    let err = the_one_error(&m.diagnostics);
    assert_eq!(
        err.message, "member access not yet supported: .thickness",
        "TypeParam-non-ValueRef fall-through must reach the byte-identical \
         generic poison message; got: {:?}",
        err.message
    );
    assert_ne!(
        err.code,
        Some(DiagnosticCode::TypeParamMemberNotInBound),
        "must NOT be classified as TypeParamMemberNotInBound (that requires \
         the ValueRef path); got: {:?}",
        err.code
    );
    assert_eq!(
        err.code, None,
        "generic poison-tail diagnostic must carry no DiagnosticCode; got: {:?}",
        err.code
    );
}

// ── compiler-type-hygiene ε1 step-5 ─────────────────────────────────────
//
// CHARACTERIZATION of the exhaustive-match "everything else" (28-variant)
// tail arm, ahead of the step-6 conversion to `match &compiled_obj.result_type`.
// Step-1 already pinned the tail for a plain `Type::Int` receiver; step-3
// pinned the three special-arm fall-through residuals. These tests add one
// more representative receiver from each of the remaining tail-routed
// `Type` shapes (named-string, unit-with-Box-inner ×2, two-arg
// parameterized, and the Map-vs-List aggregation contrast) so the step-6
// grouped 28-variant match arm has a byte-identical target for the whole
// class, not just the single Int receiver step-1 covers.

/// `Type::Enum(String)` receiver: an unsupported member falls to the
/// poison tail with the byte-identical generic message; `.count` stays
/// the receiver-agnostic `Type::Int` arm.
#[test]
fn enum_receiver_routes_to_tail_poison_and_count_arm() {
    use reify_test_support::{bootstrap_compile_source, get_let_expr};

    let source = r#"
enum Shape { Round, Square, Hex }

structure S {
    param s : Shape = Shape.Round
    let y = s.foo
    let z = s.count
}
"#;
    let m = bootstrap_compile_source(source);
    let err = the_one_error(&m.diagnostics);
    assert_eq!(
        err.message, "member access not yet supported: .foo",
        "Enum receiver must fall through to the byte-identical generic \
         poison message; got: {:?}",
        err.message
    );
    assert_eq!(get_let_expr(&m, "y").result_type, Type::Error);
    assert_eq!(
        get_let_expr(&m, "z").result_type,
        Type::Int,
        "`.count` on an Enum receiver must type as Type::Int (receiver-agnostic)"
    );
}

/// `Type::Range(Box<Type>)` receiver: an unsupported member falls to the
/// poison tail with the byte-identical generic message; `.count` stays
/// the receiver-agnostic `Type::Int` arm.
#[test]
fn range_receiver_routes_to_tail_poison_and_count_arm() {
    use reify_test_support::{bootstrap_compile_source, get_let_expr};

    let source = r#"
structure S {
    let r = 0mm .. 10mm
    let y = r.foo
    let z = r.count
}
"#;
    let m = bootstrap_compile_source(source);
    let err = the_one_error(&m.diagnostics);
    assert_eq!(
        err.message, "member access not yet supported: .foo",
        "Range receiver must fall through to the byte-identical generic \
         poison message; got: {:?}",
        err.message
    );
    assert_eq!(get_let_expr(&m, "y").result_type, Type::Error);
    assert_eq!(
        get_let_expr(&m, "z").result_type,
        Type::Int,
        "`.count` on a Range receiver must type as Type::Int (receiver-agnostic)"
    );
}

/// `Type::Transform(usize)` receiver (surfaced via the `Transform3` type
/// name, task 4577): an unsupported member falls to the poison tail with
/// the byte-identical generic message; `.count` stays the
/// receiver-agnostic `Type::Int` arm.
#[test]
fn transform_receiver_routes_to_tail_poison_and_count_arm() {
    use reify_test_support::{bootstrap_compile_source, get_let_expr};

    let source = r#"
structure S {
    param t : Transform3
    let y = t.foo
    let z = t.count
}
"#;
    let m = bootstrap_compile_source(source);
    let err = the_one_error(&m.diagnostics);
    assert_eq!(
        err.message, "member access not yet supported: .foo",
        "Transform receiver must fall through to the byte-identical \
         generic poison message; got: {:?}",
        err.message
    );
    assert_eq!(get_let_expr(&m, "y").result_type, Type::Error);
    assert_eq!(
        get_let_expr(&m, "z").result_type,
        Type::Int,
        "`.count` on a Transform receiver must type as Type::Int (receiver-agnostic)"
    );
}

/// `Type::Complex(Box<Type>)` receiver: an unsupported member falls to
/// the poison tail with the byte-identical generic message; `.count`
/// stays the receiver-agnostic `Type::Int` arm.
#[test]
fn complex_receiver_routes_to_tail_poison_and_count_arm() {
    use reify_test_support::{bootstrap_compile_source, get_let_expr};

    let source = r#"
structure S {
    let z = complex(1.0m, 2.0m)
    let y = z.foo
    let n = z.count
}
"#;
    let m = bootstrap_compile_source(source);
    let err = the_one_error(&m.diagnostics);
    assert_eq!(
        err.message, "member access not yet supported: .foo",
        "Complex receiver must fall through to the byte-identical \
         generic poison message; got: {:?}",
        err.message
    );
    assert_eq!(get_let_expr(&m, "y").result_type, Type::Error);
    assert_eq!(
        get_let_expr(&m, "n").result_type,
        Type::Int,
        "`.count` on a Complex receiver must type as Type::Int (receiver-agnostic)"
    );
}

/// `Type::Set(Box<Type>)` receiver: an unsupported member falls to the
/// poison tail with the byte-identical generic message; `.count` stays
/// the receiver-agnostic `Type::Int` arm.
#[test]
fn set_receiver_routes_to_tail_poison_and_count_arm() {
    use reify_test_support::{bootstrap_compile_source, get_let_expr};

    let source = r#"
structure S {
    param items : Set<Length>
    let y = items.foo
    let z = items.count
}
"#;
    let m = bootstrap_compile_source(source);
    let err = the_one_error(&m.diagnostics);
    assert_eq!(
        err.message, "member access not yet supported: .foo",
        "Set receiver must fall through to the byte-identical generic \
         poison message; got: {:?}",
        err.message
    );
    assert_eq!(get_let_expr(&m, "y").result_type, Type::Error);
    assert_eq!(
        get_let_expr(&m, "z").result_type,
        Type::Int,
        "`.count` on a Set receiver must type as Type::Int (receiver-agnostic)"
    );
}

/// `Type::Map(Box<Type>, Box<Type>)` receiver: `.sum` is a recognized
/// aggregation member but Map is not List, so it must emit
/// `DiagnosticCode::AggregationReceiverNotCollection` (anti-cascade
/// `Type::Error`); `.count` stays the receiver-agnostic `Type::Int` arm.
/// The Map-vs-List contrast to the happy-path List `.sum` test below.
#[test]
fn map_receiver_sum_is_aggregation_receiver_not_collection_count_is_int() {
    use reify_test_support::{bootstrap_compile_source, get_let_expr};

    let source = r#"
structure S {
    param coll : Map<String, Length>
    let y = coll.sum
    let z = coll.count
}
"#;
    let m = bootstrap_compile_source(source);
    let err = the_one_error(&m.diagnostics);
    assert_eq!(
        err.code,
        Some(DiagnosticCode::AggregationReceiverNotCollection),
        "Map.sum must emit AggregationReceiverNotCollection; got: {:?}",
        err
    );
    assert_eq!(get_let_expr(&m, "y").result_type, Type::Error);
    assert_eq!(
        get_let_expr(&m, "z").result_type,
        Type::Int,
        "`.count` on a Map receiver must type as Type::Int (receiver-agnostic)"
    );
}

/// Happy-path aggregation contrast: a `Type::List` receiver's `.sum`
/// resolves to the list's element type (not `Type::Error`) — pins that
/// the aggregation dispatch inside the tail is receiver-KIND-sensitive,
/// not just member-NAME-sensitive, from a non-Map/Map contrast.
#[test]
fn list_receiver_sum_resolves_to_element_type() {
    use reify_test_support::{bootstrap_compile_source, get_let_expr};

    let source = r#"
structure S {
    let items = [1, 2, 3]
    let y = items.sum
}
"#;
    let m = bootstrap_compile_source(source);
    assert!(
        m.diagnostics.is_empty(),
        "expected zero diagnostics for `items.sum` on a List<Int> receiver, got: {:?}",
        m.diagnostics
    );
    assert_eq!(
        get_let_expr(&m, "y").result_type,
        Type::Int,
        "`[1, 2, 3].sum` must resolve to the List's element type (Int), got: {:?}",
        get_let_expr(&m, "y").result_type
    );
}

/// The GENERAL `OverloadResolution::NoMatch` poison Error carries
/// `DiagnosticCode::NoMatchingOverload` (`E_NO_MATCHING_OVERLOAD`), and its
/// rendered message is byte-identical to the pre-#5476 text.
///
/// A nominal (structure-typed) param called with a bare dimensioned literal
/// is the plainest general no-match: it is not a `Selector`→`Selector` kind
/// mismatch, so it must take the `else` branch of the NoMatch arm's code
/// conditional. The verbatim message assertion is the mechanical form of the
/// task's "message text unchanged" contract — a future edit that improves the
/// wording has to come here and say so, rather than silently breaking every
/// consumer that greps the string.
///
/// PRD `docs/prds/v0_6/placeholder-type-eradication-ratchet.md` §3.3 /
/// INV-SF-6 (task #5476).
#[test]
fn no_matching_overload_error_carries_no_matching_overload_code() {
    use reify_test_support::bootstrap_compile_source;

    let source = r#"
structure def Marker { }
pub fn takes_marker(m: Marker) -> Real { 1.0 }
structure def Probe { let x = takes_marker(5mm) }
"#;
    let compiled = bootstrap_compile_source(source);
    let err = the_one_error(&compiled.diagnostics);

    assert_eq!(
        err.code,
        Some(DiagnosticCode::NoMatchingOverload),
        "the general no-match poison Error must carry NoMatchingOverload, got: {:?}",
        err
    );
    assert_eq!(
        err.message,
        "no matching overload for takes_marker(Scalar[m]), \
         candidates: takes_marker(Marker) -> Real",
        "the NoMatch message text must be unchanged by the code tagging"
    );
}

/// Non-clobber guard for the code added above: when the no-match is
/// specifically a wrong-kind `Selector`→`Selector` param mismatch,
/// `coerce::is_selector_kind_mismatch_nomatch` holds and the diagnostic keeps
/// `DiagnosticCode::SelectorKindMismatch` — it must NOT be overwritten with
/// `NoMatchingOverload`.
///
/// `edges(b)` is `Selector(Edge)`; `f`'s param is `FaceSelector` =
/// `Selector(Face)`. Same arity, non-generic, every other param equal — the
/// exact shape `is_selector_kind_mismatch_nomatch` looks for. This pins the
/// task 4581 / esc-4120-17 BT1↔BT6 code-uniformity contract, which is what
/// makes the composition path (`builtin_families.rs`) and this param-binding path report
/// one code. GREEN before #5476 and must stay GREEN after.
#[test]
fn selector_kind_mismatch_nomatch_keeps_its_own_code() {
    use reify_test_support::bootstrap_compile_source_with_stdlib;

    let source = r#"module test.selector_kind_nomatch
pub fn takes_face(f: FaceSelector) -> Real { 1.0 }
structure def Probe {
    let b = box(10mm, 10mm, 10mm)
    let x = takes_face(edges(b))
}
"#;
    let compiled = bootstrap_compile_source_with_stdlib(source);
    let nomatch: Vec<_> = compiled
        .diagnostics
        .iter()
        .filter(|d| d.message.starts_with("no matching overload for takes_face"))
        .collect();
    assert_eq!(
        nomatch.len(),
        1,
        "expected exactly one no-match diagnostic for takes_face, got: {:?}",
        compiled.diagnostics
    );
    assert_eq!(
        nomatch[0].code,
        Some(DiagnosticCode::SelectorKindMismatch),
        "a wrong-kind Selector→Selector no-match must KEEP SelectorKindMismatch \
         and must not be clobbered with NoMatchingOverload, got: {:?}",
        nomatch[0]
    );
}

/// An instance call whose conformer the template registry does not hold keys
/// its callee on the module the scope's env names (C-I7, #11488). Before the
/// scope carried its env, this path needed `compiling_module` and drew an
/// internal compiler error without it.
#[test]
fn instance_call_keys_on_the_scope_module_when_the_registry_lacks_the_conformer() {
    use crate::scope::module_env_view::{EmptyModuleEnv, NoModules};

    let module = reify_core::ModulePath::single("m");
    let env = EmptyModuleEnv::at(&module);
    let mut scope = CompilationScope::new("E", &env, &NoModules);
    scope.is_entity_scope = true;
    assert!(scope.template_registry.is_none());
    let candidate = AssocFnDispatchCandidate::new(
        crate::types::CompiledAssocFnSig {
            name: "f".to_string(),
            has_self: true,
            params: vec![],
            return_type: Type::dimensionless_scalar(),
        },
        &HashSet::new(),
    );
    scope
        .trait_assoc_fn_overloads
        .entry("T".to_string())
        .or_default()
        .insert("f".to_string(), vec![candidate]);
    scope.register("c", Type::StructureRef("C".to_string()));

    let call = reify_ast::Expr {
        kind: reify_ast::ExprKind::TraitMethodCall {
            object: Box::new(reify_ast::Expr {
                kind: reify_ast::ExprKind::Ident("c".to_string()),
                span: SourceSpan::prelude(),
            }),
            trait_name: "T".to_string(),
            method: "f".to_string(),
            args: vec![],
        },
        span: SourceSpan::prelude(),
    };
    let mut diags: Vec<Diagnostic> = vec![];
    let compiled = compile_expr(
        &call,
        &scope,
        &crate::type_resolution::EnumTable::default(),
        &[],
        &mut diags,
    );
    assert!(diags.is_empty(), "no diagnostic, got {diags:?}");
    match &compiled.kind {
        CompiledExprKind::UserFunctionCall { callee, args } => {
            assert_eq!(callee.def.module, module);
            assert_eq!(callee.def.name, instance_assoc_fn_symbol("C", "T", "f"));
            assert_eq!(args.len(), 1, "the receiver is the bound self");
        }
        other => panic!("expected a UserFunctionCall, got {other:?}"),
    }
}

// ── The constructor role reads the scope's module env (#11488) ──────────

/// A module defining `structure def Widget(w: Length = 1mm)`.
fn widget_module() -> crate::types::CompiledModule {
    crate::compile_builder::test_support::compile_src(
        "structure def Widget { param w : Length = 1mm }",
    )
}

/// `Widget(args)` compiled in `scope`.
fn compile_widget_call(
    scope: &CompilationScope<'_>,
    args: Vec<(Option<&str>, reify_ast::Expr)>,
) -> (CompiledExpr, Vec<Diagnostic>) {
    let n = args.len();
    let (arg_names, args): (Vec<Option<String>>, Vec<reify_ast::Expr>) = args
        .into_iter()
        .map(|(name, arg)| (name.map(str::to_string), arg))
        .unzip();
    assert_eq!(arg_names.len(), n);
    let call = reify_ast::Expr {
        kind: reify_ast::ExprKind::FunctionCall {
            name: "Widget".to_string(),
            args,
            arg_names,
        },
        span: SourceSpan::prelude(),
    };
    let mut diags: Vec<Diagnostic> = vec![];
    let compiled = compile_expr(
        &call,
        scope,
        &crate::type_resolution::EnumTable::default(),
        &[],
        &mut diags,
    );
    (compiled, diags)
}

fn auto_expr() -> reify_ast::Expr {
    reify_ast::Expr {
        kind: reify_ast::ExprKind::Auto {
            free: false,
            params: vec![],
        },
        span: SourceSpan::prelude(),
    }
}

fn draws_auto_not_at_binding_site(diags: &[Diagnostic]) -> bool {
    diags
        .iter()
        .any(|d| d.code == Some(reify_core::DiagnosticCode::AutoNotAtBindingSite))
}

/// A scope over a real env whose own templates hold `Widget`, with no
/// template registry, lowers `Widget()` as its constructor.
#[test]
fn constructor_lowers_from_the_module_env() {
    use crate::compile_builder::module_env::{ModuleEnv, OwnDefinitions};
    use crate::compile_builder::test_support::constructed_params;
    use crate::scope::module_env_view::NoModules;

    let module = widget_module();
    let env = ModuleEnv::of(OwnDefinitions::compiled(&module), &[]);
    let mut scope = CompilationScope::new("Host", &env, &NoModules);
    scope.is_entity_scope = true;
    // The scope's member walk is the env's; clear it, so only the
    // constructor role's own read of the env can make the constructor.
    scope.template_registry = None;

    let (compiled, diags) = compile_widget_call(&scope, vec![]);
    assert_eq!(
        constructed_params(&compiled),
        Some(vec!["w".to_string()]),
        "Widget() constructs Widget, filling w from its default; got {:?}, {diags:?}",
        compiled.kind
    );
}

/// The member-walk registry alone does not make a constructor: a scope over
/// the empty env whose template registry holds `Widget` lowers no
/// `StructureInstanceCtor`.
#[test]
fn the_member_walk_registry_does_not_make_a_constructor() {
    use crate::compile_builder::test_support::constructed_params;
    use crate::scope::module_env_view::{EmptyModuleEnv, NoModules};

    let module = widget_module();
    let registry: std::collections::HashMap<String, &crate::types::TopologyTemplate> = module
        .templates
        .iter()
        .map(|t| (t.name.clone(), t))
        .collect();
    let path = module.path.clone();
    let env = EmptyModuleEnv::at(&path);
    let mut scope = CompilationScope::new("Host", &env, &NoModules);
    scope.is_entity_scope = true;
    scope.set_template_registry(&registry);

    let (compiled, _) = compile_widget_call(&scope, vec![]);
    assert_eq!(
        constructed_params(&compiled),
        None,
        "got {:?}",
        compiled.kind
    );
}

/// The `auto`-argument gate asks the same question as the lowering: over the
/// env that binds `Widget`, `Widget(w: auto)` is a binding site; over the
/// registry alone it is a function call, which draws `AutoNotAtBindingSite`.
#[test]
fn auto_arg_gate_reads_the_module_env() {
    use crate::compile_builder::module_env::{ModuleEnv, OwnDefinitions};
    use crate::scope::module_env_view::{EmptyModuleEnv, NoModules};

    let module = widget_module();
    let env = ModuleEnv::of(OwnDefinitions::compiled(&module), &[]);
    let mut over_env = CompilationScope::new("Host", &env, &NoModules);
    over_env.is_entity_scope = true;
    let (_, diags) = compile_widget_call(&over_env, vec![(Some("w"), auto_expr())]);
    assert!(
        !draws_auto_not_at_binding_site(&diags),
        "Widget(w: auto) over the env is a construction site; got {diags:?}"
    );

    let registry: std::collections::HashMap<String, &crate::types::TopologyTemplate> = module
        .templates
        .iter()
        .map(|t| (t.name.clone(), t))
        .collect();
    let path = module.path.clone();
    let empty = EmptyModuleEnv::at(&path);
    let mut over_registry = CompilationScope::new("Host", &empty, &NoModules);
    over_registry.is_entity_scope = true;
    over_registry.set_template_registry(&registry);
    let (_, diags) = compile_widget_call(&over_registry, vec![(Some("w"), auto_expr())]);
    assert!(
        draws_auto_not_at_binding_site(&diags),
        "Widget(w: auto) over the registry alone is a function call; got {diags:?}"
    );
}

// ── compile_expr reads the scope env's tables (task #11489) ──────────────

/// A module declaring the enum `Shade` and the function `twice`, compiled
/// with no prelude.
fn shade_and_twice() -> crate::types::CompiledModule {
    let parsed = reify_syntax::parse(
        "enum Shade { Light, Dark }\nfn twice(x: Real) -> Real { x * 2.0 }\n",
        reify_core::ModulePath::single("shades"),
    );
    assert!(parsed.errors.is_empty(), "fixture: {:?}", parsed.errors);
    let module = crate::compile_with_prelude(&parsed, &[]);
    assert!(
        module.enum_defs.iter().any(|e| e.name == "Shade")
            && module.functions.iter().any(|f| f.name == "twice"),
        "NON-VACUITY: the fixture declares Shade and twice"
    );
    module
}

/// `text` parsed as one expression: the value of a throwaway let.
fn probe_expr(text: &str) -> reify_ast::Expr {
    let source = format!("structure def ProbeHolder {{ let probe = {text} }}");
    let parsed = reify_syntax::parse(&source, reify_core::ModulePath::single("probe"));
    assert!(parsed.errors.is_empty(), "probe: {:?}", parsed.errors);
    parsed
        .declarations
        .iter()
        .find_map(|decl| match decl {
            reify_ast::Declaration::Structure(def) => def.members.iter().find_map(|m| match m {
                reify_ast::MemberDecl::Let(l) if l.name == "probe" => Some(l.value.clone()),
                _ => None,
            }),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no probe let in:\n{source}"))
}

/// `text` compiled by `compile_expr` on a scope over `env`.
fn compile_over(
    text: &str,
    env: &dyn crate::scope::module_env_view::ModuleEnvView,
) -> (CompiledExpr, Vec<Diagnostic>) {
    let scope = CompilationScope::new("Probe", env, &crate::scope::module_env_view::NoModules);
    let mut diagnostics = Vec::new();
    let compiled = compile_expr(&probe_expr(text), &scope, &mut diagnostics);
    (compiled, diagnostics)
}

fn has_error(diagnostics: &[Diagnostic]) -> bool {
    diagnostics.iter().any(|d| d.severity == Severity::Error)
}

/// An enum variant resolves against the enum table of the scope's env, and
/// against nothing else.
#[test]
fn compile_expr_resolves_an_enum_variant_from_the_scopes_env() {
    use crate::scope::module_env_view::{EmptyModuleEnv, EnvWithTables};
    let module = shade_and_twice();
    let path = reify_core::ModulePath::single("probe");
    let bare = EmptyModuleEnv::at(&path);
    let table = EnumTable::all_nameable_borrowed(&module.enum_defs);
    let with_enums = EnvWithTables::over(&bare, &table, &[]);

    let (tree, diagnostics) = compile_over("Shade.Dark", &with_enums);
    assert!(!has_error(&diagnostics), "{diagnostics:?}");
    assert_eq!(tree.result_type, Type::Enum("Shade".to_string()));

    let (tree, diagnostics) = compile_over("Shade.Dark", &bare);
    assert!(
        has_error(&diagnostics),
        "an env with no enum table does not resolve Shade: {tree:?}"
    );
    assert_ne!(tree.result_type, Type::Enum("Shade".to_string()));
}

/// A call resolves against the function table of the scope's env, and against
/// nothing else.
#[test]
fn compile_expr_resolves_a_call_from_the_scopes_env() {
    use crate::scope::module_env_view::{EmptyModuleEnv, EnvWithTables};
    let module = shade_and_twice();
    let path = reify_core::ModulePath::single("probe");
    let bare = EmptyModuleEnv::at(&path);
    let with_functions = EnvWithTables::over(&bare, EnumTable::empty(), &module.functions);
    let twice = reify_core::DefRef::new(module.path.clone(), "twice");

    let (tree, diagnostics) = compile_over("twice(2.0)", &with_functions);
    assert!(!has_error(&diagnostics), "{diagnostics:?}");
    match &tree.kind {
        CompiledExprKind::UserFunctionCall { callee, .. } => assert_eq!(callee.def, twice),
        other => panic!("twice(2.0) lowers to a user function call, got {other:?}"),
    }

    let (tree, diagnostics) = compile_over("twice(2.0)", &bare);
    assert!(
        !matches!(&tree.kind, CompiledExprKind::UserFunctionCall { callee, .. } if callee.def == twice),
        "an env with no function table does not call twice: {tree:?}"
    );
    assert!(
        diagnostics.iter().any(|d| d.message.contains("twice")),
        "the unresolved call is reported: {diagnostics:?}"
    );
}

/// The hide set travels with the env's enum table: a hidden enum is not
/// nameable until a revealing copy of the table is the env's.
#[test]
fn a_hidden_enum_in_the_scopes_env_is_not_nameable_until_revealed() {
    use crate::scope::module_env_view::{EmptyModuleEnv, EnvWithTables};
    let module = shade_and_twice();
    let path = reify_core::ModulePath::single("probe");
    let bare = EmptyModuleEnv::at(&path);
    let shade = HashSet::from(["Shade".to_string()]);
    let hidden = EnumTable::new(module.enum_defs.clone(), shade.clone());
    let revealed = hidden.revealing(&shade);

    let (tree, diagnostics) =
        compile_over("Shade.Dark", &EnvWithTables::over(&bare, &hidden, &[]));
    assert!(
        has_error(&diagnostics),
        "a hidden enum is not nameable: {tree:?}"
    );

    let (tree, diagnostics) =
        compile_over("Shade.Dark", &EnvWithTables::over(&bare, &revealed, &[]));
    assert!(!has_error(&diagnostics), "{diagnostics:?}");
    assert_eq!(tree.result_type, Type::Enum("Shade".to_string()));
}
