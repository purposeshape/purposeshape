use std::collections::HashMap;

use reify_core::{
    ConstraintNodeId, Diagnostic, DiagnosticCode, DiagnosticLabel, SourceSpan, Type, ValueCellId,
};
use reify_ir::{
    BinOp, CompiledExpr, CompiledFunction, ObjectiveCombination, ObjectiveSense, ObjectiveSet,
    ObjectiveTerm, ReflectiveQueryKind, UnOp, Value,
};
use strum::IntoEnumIterator;

use crate::annotations::{
    deprecation_message, emit_deprecation_warning, lower_annotations, validate_annotations,
    validate_pragmas,
};
use crate::determinacy_intrinsic::{DeterminacyDesugar, desugar_determinacy_intrinsic};
use crate::expr::compile_expr;
use crate::fn_return_check::require_bodyless_return_annotation;
use crate::scope::CompilationScope;
use crate::scope::module_env_view::{EnvWithTables, ModuleEnvView, ModuleProvider};
use crate::type_resolution::{ResolutionCtx, lower_type_params, resolve_type_expr};
use crate::types::{
    CompiledAssocFnSig, CompiledConstraint, CompiledPurpose, CompiledPurposeLet,
    CompiledPurposeParam, CompiledTrait, DefaultKind, RequirementKind, ResolvedSchemaQuery,
    TopologyTemplate, TraitDefault, TraitRequirement, default_fn_type_param_scope,
    reflective_query_admits,
};
use crate::units::UnitRegistry;

/// Resolve a trait-member type annotation (`param x : T` or `let x : T = ...`).
///
/// Control flow:
///   1. Early-reject `DimensionalOp` with the historical "unexpected dimensional
///      expression" wording (the resolver silently returns None for it; pinned by
///      `type_expr_kind_dispatch_tests::dim_op_in_trait_param_emits_diagnostic`).
///   2. Early-reject `IntegerLiteral` — `resolve_type_expr` pushes its
///      own "integer literal `N` is only allowed as a type argument of Tensor or
///      Matrix" diagnostic and returns None; without an early skip we would emit a
///      second, less-useful "unknown type name" cascade.
///   3. Otherwise call `resolve_type_expr` (handles parameterized
///      builtins `Option<T>`/`List<T>`/`Set<T>`/`Map<K,V>`, parametric aliases,
///      structures, traits, and enums bare or applied). On `None`, emit the
///      "unresolved type in trait" diagnostic.
///
/// All resolution-failure paths return `Type::Error` (poison) so downstream trait
/// machinery short-circuits via `is_error()` instead of cascading off a silent `Real`.
fn resolve_trait_member_type_annotation(
    type_expr: &reify_ast::TypeExpr,
    trait_decl: &reify_ast::TraitDecl,
    rctx: &ResolutionCtx,
    diagnostics: &mut Vec<Diagnostic>,
) -> Type {
    match &type_expr.kind {
        reify_ast::TypeExprKind::DimensionalOp { .. } => {
            diagnostics.push(
                Diagnostic::error(format!(
                    "unresolved type in trait '{}': {}",
                    trait_decl.name, type_expr
                ))
                .with_code(DiagnosticCode::UnresolvedType)
                .with_label(DiagnosticLabel::new(
                    type_expr.span,
                    "unexpected dimensional expression",
                )),
            );
            return Type::Error;
        }
        reify_ast::TypeExprKind::IntegerLiteral(_) => {
            // Let the resolver emit its specific diagnostic by calling it once for
            // its side effect, then return Real without adding a cascade.
            let _ = resolve_type_expr(type_expr, rctx, diagnostics);
            return Type::Error;
        }
        _ => {}
    }
    // `rctx` carries compile_trait's enum fallback for a bare enum, and the
    // shared resolver binds an applied enum itself (task 9358 α₁), so `None`
    // is an unknown name.
    match resolve_type_expr(type_expr, rctx, diagnostics) {
        Some(t) => t,
        None => {
            diagnostics.push(
                Diagnostic::error(format!(
                    "unresolved type in trait '{}': {}",
                    trait_decl.name, type_expr
                ))
                .with_code(DiagnosticCode::UnresolvedType)
                .with_label(DiagnosticLabel::new(type_expr.span, "unknown type name")),
            );
            Type::Error
        }
    }
}

/// Derive the exact-match [`CompiledAssocFnSig`] for a trait associated function.
///
/// The leading `is_self` receiver (sentinel `self` named type, decl.rs:818-823)
/// is recorded as `has_self` and excluded from `params`; every other param's
/// `type_expr` and the `return_type` resolve through the same
/// [`resolve_trait_member_type_annotation`] path the rest of `compile_trait`
/// uses (so unresolved/DimensionalOp/IntegerLiteral annotations produce the
/// same diagnostics). A missing return type defaults to `Type::dimensionless_scalar()`, matching
/// `compile_function`'s convention; a bodyless one is reported by
/// `require_bodyless_return_annotation`. Added by task 3939 δ.
fn assoc_fn_sig(
    fn_def: &reify_ast::FnDef,
    trait_decl: &reify_ast::TraitDecl,
    rctx: &ResolutionCtx,
    diagnostics: &mut Vec<Diagnostic>,
) -> CompiledAssocFnSig {
    let mut has_self = false;
    let mut params = Vec::new();
    for p in &fn_def.params {
        if p.is_self {
            // The self receiver's sentinel `self` type is not resolved here;
            // it is mapped to the concrete conformer type during conformance /
            // dispatch (tasks δ/ζ). Record self-ness and skip.
            has_self = true;
            continue;
        }
        let ty = resolve_trait_member_type_annotation(&p.type_expr, trait_decl, rctx, diagnostics);
        params.push(ty);
    }
    let return_type = match &fn_def.return_type {
        Some(te) => resolve_trait_member_type_annotation(te, trait_decl, rctx, diagnostics),
        None => Type::dimensionless_scalar(),
    };
    CompiledAssocFnSig {
        name: fn_def.name.clone(),
        has_self,
        params,
        return_type,
    }
}

pub(crate) fn compile_trait(
    trait_decl: &reify_ast::TraitDecl,
    enum_defs: &crate::type_resolution::EnumTable,
    rctx: &ResolutionCtx,
    diagnostics: &mut Vec<Diagnostic>,
    // The module being compiled: the trait records it (C-I4).
    module: &reify_core::ModulePath,
) -> CompiledTrait {
    // The enums the module may name are the enum fallback for every member
    // annotation of this trait (param, let, assoc-fn signature, assoc-type
    // default), as they are for a conformer's members in compile_entity, so an
    // enum may appear as an inner type arg of a parameterized builtin
    // (`param m : Option<E>`) and trait and conformer resolve it alike (#12211).
    // `rctx` is shadowed by the derived context for the rest of this function.
    let enum_fallback = crate::type_resolution::EnumFallback::of(enum_defs);
    let rctx = &rctx.with_enum_fallback(&enum_fallback);

    let mut required_members = Vec::new();
    let mut defaults = Vec::new();

    for member in &trait_decl.members {
        match member {
            reify_ast::MemberDecl::Param(param) => {
                let ty = if let Some(type_expr) = &param.type_expr {
                    resolve_trait_member_type_annotation(type_expr, trait_decl, rctx, diagnostics)
                } else {
                    Type::dimensionless_scalar()
                };

                if param.default.is_some() {
                    // Param with default → trait default
                    defaults.push(TraitDefault {
                        name: Some(param.name.clone()),
                        kind: DefaultKind::Param {
                            cell_type: ty,
                            default_decl: param.clone(),
                        },
                        span: param.span,
                    });
                } else {
                    // Param without default → requirement
                    required_members.push(TraitRequirement {
                        name: param.name.clone(),
                        kind: RequirementKind::Param(ty),
                        span: param.span,
                    });
                }
            }
            reify_ast::MemberDecl::Let(let_decl) => {
                // Let bindings always have a value expression → default.
                // Resolve the annotation type when present; None when absent.
                // Shares the trait Param resolver so let-typed annotations support the
                // same parameterized builtins (`Option<T>`, `List<T>`, etc.) and produce
                // identical diagnostics for unresolved / DimensionalOp / IntegerLiteral
                // type expressions.
                let cell_type = let_decl.type_expr.as_ref().map(|type_expr| {
                    resolve_trait_member_type_annotation(type_expr, trait_decl, rctx, diagnostics)
                });
                defaults.push(TraitDefault {
                    name: Some(let_decl.name.clone()),
                    kind: DefaultKind::Let {
                        cell_type,
                        let_decl: let_decl.clone(),
                    },
                    span: let_decl.span,
                });
            }
            reify_ast::MemberDecl::Constraint(constraint_decl) => {
                if let Some(label) = &constraint_decl.label {
                    // Labeled constraint with expression in trait → default
                    // (override detection uses label matching at injection site)
                    defaults.push(TraitDefault {
                        name: Some(label.clone()),
                        kind: DefaultKind::Constraint(constraint_decl.clone()),
                        span: constraint_decl.span,
                    });
                } else {
                    // Unlabeled constraint → always injected as default
                    defaults.push(TraitDefault {
                        name: None,
                        kind: DefaultKind::Constraint(constraint_decl.clone()),
                        span: constraint_decl.span,
                    });
                }
            }
            reify_ast::MemberDecl::Sub(sub_decl) => {
                required_members.push(TraitRequirement {
                    name: sub_decl.name.clone(),
                    kind: RequirementKind::Sub(sub_decl.structure_name.clone()),
                    span: sub_decl.span,
                });
            }
            reify_ast::MemberDecl::Fn(fn_def) => {
                // Associated function (task 3939 δ). A bodyless fn is a required
                // member the conformer must provide; a fn with a body is a
                // default-providing member injected when not overridden.
                let sig = assoc_fn_sig(fn_def, trait_decl, rctx, diagnostics);
                if fn_def.body.is_none() {
                    require_bodyless_return_annotation(fn_def, &trait_decl.name, diagnostics);
                    required_members.push(TraitRequirement {
                        name: fn_def.name.clone(),
                        kind: RequirementKind::Fn(sig),
                        span: fn_def.span,
                    });
                } else {
                    // The stored signature (C-E8) is resolved with the fn's and
                    // the trait's type parameters in scope, so a generic
                    // default keeps its `Type::TypeParam`s for dispatch. The
                    // reporting resolution above keeps its scope, which has no
                    // type parameters (#7866); this one reports nothing. With
                    // no type parameter to bring into scope the two scopes are
                    // the same, so a non-generic default stores the reporting
                    // resolution's result rather than resolving it again.
                    let (names, dims) =
                        default_fn_type_param_scope(fn_def, &trait_decl.type_params);
                    let stored = if names.is_empty() {
                        sig
                    } else {
                        assoc_fn_sig(
                            fn_def,
                            trait_decl,
                            &rctx.with_type_params(&names, &dims),
                            &mut Vec::new(),
                        )
                    };
                    defaults.push(TraitDefault {
                        name: Some(fn_def.name.clone()),
                        kind: DefaultKind::Fn {
                            fn_def: fn_def.clone(),
                            sig: stored,
                        },
                        span: fn_def.span,
                    });
                }
            }
            reify_ast::MemberDecl::AssociatedType(at) => {
                // Associated type (task 3972 ιβ). A bodyless `type X` is a required
                // member the conformer must bind; `type X = Default` is a
                // default-providing member injected when not overridden.
                // Mirrors the Fn arm bodyless-vs-body split above.
                match &at.default_type {
                    None => {
                        required_members.push(TraitRequirement {
                            name: at.name.clone(),
                            kind: RequirementKind::AssocType(None),
                            span: at.span,
                        });
                    }
                    Some(te) => {
                        let ty =
                            resolve_trait_member_type_annotation(te, trait_decl, rctx, diagnostics);
                        defaults.push(TraitDefault {
                            name: Some(at.name.clone()),
                            kind: DefaultKind::AssocType(ty),
                            span: at.span,
                        });
                    }
                }
            }
            _ => {
                // Minimize, Maximize, GuardedGroup — skip
            }
        }
    }

    let content_hash = trait_decl.content_hash;

    // Lower the written type parameters; a default is reported once, by the
    // type_param_defaults phase.
    let type_params = lower_type_params(&trait_decl.type_params, rctx, &mut Vec::new());

    let annotations = lower_annotations(&trait_decl.annotations, diagnostics);
    validate_annotations(&annotations, "trait", diagnostics);
    validate_pragmas(&trait_decl.pragmas, "trait", diagnostics);

    CompiledTrait {
        name: trait_decl.name.clone(),
        module: module.clone(),
        is_pub: trait_decl.is_pub,
        doc: trait_decl.doc.clone(),
        type_params,
        refinements: trait_decl
            .refinements
            .iter()
            .map(|r| r.name.clone())
            .collect(),
        required_members,
        defaults,
        content_hash,
        annotations,
        pragmas: trait_decl.pragmas.clone(),
    }
}

/// Compile a purpose constraint expression, desugaring determinacy intrinsics first.
///
/// Encapsulates the `desugar_determinacy_intrinsic` → `compile_expr` dispatch
/// used at every constraint position inside a purpose body (top-level and guarded).
/// Avoids duplicating the three-arm match at each call site.
///
/// - If `expr` is a recognised intrinsic with a valid argument, the rewritten
///   AST is compiled and returned.
/// - If the intrinsic argument is invalid, a diagnostic has already been pushed
///   by `desugar_determinacy_intrinsic` and a poison expr is returned so
///   constraint indices remain stable without cascading.
/// - Otherwise, `expr` is compiled as-is via `compile_expr`.
fn compile_constraint_expr_desugared(
    expr: &reify_ast::Expr,
    scope: &CompilationScope,
    enum_defs: &crate::type_resolution::EnumTable,
    functions: &[CompiledFunction],
    diagnostics: &mut Vec<Diagnostic>,
) -> CompiledExpr {
    let is_purpose_param = |name: &str| scope.purpose_param_root(name).is_some();
    match desugar_determinacy_intrinsic(expr, is_purpose_param, diagnostics) {
        DeterminacyDesugar::Desugared(ref rewritten) => {
            compile_expr(rewritten, scope, enum_defs, functions, diagnostics)
        }
        DeterminacyDesugar::ArgumentRefused => {
            // Arg error — diagnostic already pushed; emit poison to keep
            // constraint indices stable and suppress cascading errors.
            CompiledExpr::literal(Value::Undef, Type::Error)
        }
        DeterminacyDesugar::NotAnIntrinsic => {
            compile_expr(expr, scope, enum_defs, functions, diagnostics)
        }
    }
}

/// Compile a parsed purpose declaration into a CompiledPurpose.
#[allow(clippy::too_many_arguments)]
pub(crate) fn compile_purpose(
    purpose_def: &reify_ast::PurposeDef,
    enum_defs: &crate::type_resolution::EnumTable,
    functions: &[CompiledFunction],
    unit_registry: &UnitRegistry,
    // The purpose scope's module env, whose template registry is also what
    // the params' deprecation check and schema queries read, and the
    // compile's provider.
    module_env: &dyn ModuleEnvView,
    provider: &dyn ModuleProvider,
    diagnostics: &mut Vec<Diagnostic>,
) -> CompiledPurpose {
    let purpose_name = &purpose_def.name;
    let no_templates = HashMap::new();
    let template_registry: &HashMap<String, &TopologyTemplate> =
        module_env.template_registry().unwrap_or(&no_templates);

    // Create a compilation scope for the purpose body, reading the caller's
    // enum and call tables over its env (C-E2).
    // Purpose params are registered so their members can be referenced.
    let module_tables = EnvWithTables::over(module_env, enum_defs, functions);
    let mut scope = CompilationScope::new(purpose_name, &module_tables, provider);
    scope.set_unit_registry(unit_registry);

    // Register purpose params as identifiers in scope.
    // Each param binds an entity reference (e.g., `subject : Structure`).
    // Use StructureRef so member access resolves correctly against the entity type.
    for param in &purpose_def.params {
        scope.register(&param.name, Type::StructureRef(param.entity_kind.clone()));
        // Register as a purpose param so expr.rs can look up the param root for the
        // per-param `{purpose}::{param}` entity stamp (task-2181 β, contract C1).
        scope.register_purpose_param(&param.name);
        // Deprecation check: warn if the referenced entity kind is @deprecated.
        if let Some(template) = template_registry.get(&param.entity_kind)
            && let Some(msg) = deprecation_message(&template.annotations)
        {
            let kind_label: &'static str = template.entity_kind.as_label();
            emit_deprecation_warning(kind_label, &param.entity_kind, msg, param.span, diagnostics);
        }
    }

    // Multi-StructureRef purpose params now compile under the per-param
    // `purpose::param` stamp scheme (task-2181 β, PRD §4.1 contract C1).
    // Activation-time remap is single-bound-entity here (one entity_ref applied
    // to every param stamp); task γ adds `activate_purpose_with_bindings` for
    // per-param binding maps.

    let mut constraints = Vec::new();
    let mut constraint_index = 0u32;
    let mut objective_terms: Vec<ObjectiveTerm> = Vec::new();
    let mut lets = Vec::new();

    for member in &purpose_def.members {
        match member {
            // `relate { }` is not a purpose-body member (δ scope: structures and
            // subs only); no-op here (task 4384).
            reify_ast::MemberDecl::Relate(_) => {}
            // `sketch { }` is not a purpose-body member either
            // (constrained-2d-sketch scope: structures and subs only); no-op
            // here, with the user-facing wording supplied by
            // `unsupported_purpose_member_info` below (task α 5506).
            reify_ast::MemberDecl::Sketch(_) => {}
            // Refused once per line by `compile_builder::purpose_application`.
            reify_ast::MemberDecl::PurposeApplication(_) => {}
            reify_ast::MemberDecl::Constraint(constraint) => {
                // Desugar determinacy intrinsics before compiling (task-4197 α).
                // If the constraint is AllParamsDetermined(X) or AllGeometryDetermined(X)
                // with a valid purpose-param arg, rewrite to the reflective forall form.
                // If the intrinsic is recognised but args are bad, use a poison expr
                // and skip compile_expr (to avoid cascading into the scope guard).
                let compiled_expr = compile_constraint_expr_desugared(
                    &constraint.expr,
                    &scope,
                    enum_defs,
                    functions,
                    diagnostics,
                );
                let id = ConstraintNodeId::new(purpose_name, constraint_index);
                constraints.push(CompiledConstraint {
                    id,
                    label: constraint.label.clone(),
                    expr: compiled_expr,
                    span: constraint.span,
                    domain: None,
                    optimized_target: None,
                    arg_bindings: Vec::new(),
                });
                constraint_index += 1;
            }
            reify_ast::MemberDecl::Minimize(min_decl) => {
                let compiled_expr =
                    compile_expr(&min_decl.expr, &scope, enum_defs, functions, diagnostics);
                objective_terms.push(ObjectiveTerm::new(ObjectiveSense::Minimize, compiled_expr));
            }
            reify_ast::MemberDecl::Maximize(max_decl) => {
                let compiled_expr =
                    compile_expr(&max_decl.expr, &scope, enum_defs, functions, diagnostics);
                objective_terms.push(ObjectiveTerm::new(ObjectiveSense::Maximize, compiled_expr));
            }
            reify_ast::MemberDecl::Let(let_decl) => {
                // Compile the let expression in the current scope (purpose params
                // + earlier lets are visible). Any forward reference to a name not
                // yet registered produces an unknown-identifier diagnostic via the
                // normal scope.resolve path — no special-casing needed.
                // Mirrors entity-body let semantics (ordered, no forward refs).
                let expr = compile_expr(&let_decl.value, &scope, enum_defs, functions, diagnostics);
                let cell_id = ValueCellId::new(purpose_name.as_str(), let_decl.name.as_str());
                lets.push(CompiledPurposeLet {
                    name: let_decl.name.clone(),
                    cell_id,
                    expr: expr.clone(),
                    span: let_decl.span,
                });
                // Register AFTER compiling the expr so the let name is not visible
                // to its own initialiser (ordered semantics, no forward refs).
                scope.register(&let_decl.name, expr.result_type);
            }
            reify_ast::MemberDecl::GuardedGroup(g) => {
                // Task ε (4012): lower guarded blocks to implication constraints at
                // compile time.  The activated graph must be deterministic (purposes are
                // graph-level), so guards CANNOT branch graph shape at runtime.
                //
                // Lowering:
                //   where C { constraint A }  →  inject `C implies A`
                //   else { constraint B }     →  inject `(not C) implies B`
                //   where C { let x = … }     →  append let to CompiledPurpose.lets and
                //                                register the name in scope
                //
                // The condition is compiled once; cloned for each where-arm implication
                // and negated+cloned for each else-arm implication, ensuring per-param β
                // stamping is applied identically across all arms.
                let cond = compile_expr(&g.condition, &scope, enum_defs, functions, diagnostics);

                // Helper closure: emit an implication constraint from an already-compiled
                // body expression.
                let emit_implies = |antecedent: CompiledExpr,
                                    body: CompiledExpr,
                                    label: Option<String>,
                                    span: SourceSpan,
                                    constraints: &mut Vec<CompiledConstraint>,
                                    idx: &mut u32| {
                    let implied_expr =
                        CompiledExpr::binop(BinOp::Implies, antecedent, body, Type::Bool);
                    let id = ConstraintNodeId::new(purpose_name, *idx);
                    constraints.push(CompiledConstraint {
                        id,
                        label,
                        expr: implied_expr,
                        span,
                        domain: None,
                        optimized_target: None,
                        arg_bindings: Vec::new(),
                    });
                    *idx += 1;
                };

                // Process both where-arm (g.members) and else-arm (g.else_members) through
                // the same per-member logic.  The only difference between the two arms is
                // the constraint antecedent:
                //   where-arm: C as-is
                //   else-arm:  (not C)
                // Encoding this as a `(members, negate)` pair eliminates duplication of
                // the Let and unsupported arms across the two loops.
                let arms: [(&[reify_ast::MemberDecl], bool); 2] = [
                    (g.members.as_slice(), false),     // ── where-arm ──
                    (g.else_members.as_slice(), true), // ── else-arm  ──
                ];
                for (members, negate) in &arms {
                    for m in *members {
                        match m {
                            reify_ast::MemberDecl::Constraint(c) => {
                                let antecedent = if *negate {
                                    CompiledExpr::unop(UnOp::Not, cond.clone(), Type::Bool)
                                } else {
                                    cond.clone()
                                };
                                // Desugar determinacy intrinsics in guarded constraints too
                                // (task-4197 α): same desugar as the top-level arm.
                                let body = compile_constraint_expr_desugared(
                                    &c.expr,
                                    &scope,
                                    enum_defs,
                                    functions,
                                    diagnostics,
                                );
                                emit_implies(
                                    antecedent,
                                    body,
                                    c.label.clone(),
                                    c.span,
                                    &mut constraints,
                                    &mut constraint_index,
                                );
                            }
                            reify_ast::MemberDecl::Let(let_decl) => {
                                // Guard-scoped lets: mirror the top-level Let arm (traits.rs:399-416).
                                // Name is registered in scope after compiling so no forward refs are
                                // possible within the same block (ordered semantics).
                                //
                                // NOTE (design coherence): the let *value* is always evaluated
                                // unconditionally — it is appended to CompiledPurpose.lets and
                                // injected at activation time regardless of whether the guard
                                // condition C holds.  Constraints referencing the let rely on the
                                // `C implies (let_ref op ...)` wrapper for vacuity when C is false;
                                // the let cell is evaluated but its value is never directly
                                // asserted without the implication guard.  See test
                                // `guarded_let_undef_value_when_cond_false_no_spurious_violation`
                                // in purpose_activation.rs for the no-spurious-violation pin.
                                //
                                // NOTE (name scoping): the let name leaks past the guard block
                                // into the enclosing purpose scope because CompilationScope has no
                                // cheap unregister; this is an accepted v1 limitation (task ε
                                // design decisions).
                                //
                                // NOTE (duplicate cell_ids): a let with the same name in both the
                                // where-arm and else-arm (or shadowing a top-level let) produces
                                // two CompiledPurposeLet entries with the same cell_id.  The
                                // injection loop in engine_purposes.rs seeds the same ValueCellId
                                // twice; the second write wins (last-writer-wins in
                                // snapshot.values).  This is the accepted v1 behaviour; see
                                // `guarded_duplicate_let_name_in_arms_produces_two_lets_entries`
                                // in purpose_compile_tests.rs for the pinning test.
                                let expr = compile_expr(
                                    &let_decl.value,
                                    &scope,
                                    enum_defs,
                                    functions,
                                    diagnostics,
                                );
                                let cell_id =
                                    ValueCellId::new(purpose_name.as_str(), let_decl.name.as_str());
                                lets.push(CompiledPurposeLet {
                                    name: let_decl.name.clone(),
                                    cell_id,
                                    expr: expr.clone(),
                                    span: let_decl.span,
                                });
                                scope.register(&let_decl.name, expr.result_type);
                            }
                            // Refused once per line by `compile_builder::purpose_application`,
                            // so it gets no "not supported in purpose" message here.
                            reify_ast::MemberDecl::PurposeApplication(_) => {}
                            unsupported => {
                                // Any member kind that is not Constraint or Let is unsupported
                                // inside a purpose guarded block; emit the same pattern used by
                                // the sibling top-level reject arms.
                                let (msg, span) = unsupported_purpose_member_info(unsupported);
                                diagnostics.push(Diagnostic::error(msg).with_label(
                                    DiagnosticLabel::new(
                                        span,
                                        "unsupported in purpose".to_string(),
                                    ),
                                ));
                            }
                        }
                    }
                }
            }
            reify_ast::MemberDecl::Param(p) => {
                diagnostics.push(
                    Diagnostic::error(
                        "param declarations in purpose bodies are not supported".to_string(),
                    )
                    .with_label(DiagnosticLabel::new(
                        p.span,
                        "unsupported in purpose".to_string(),
                    )),
                );
            }
            reify_ast::MemberDecl::Sub(s) => {
                diagnostics.push(
                    Diagnostic::error(
                        "sub declarations in purpose bodies are not supported".to_string(),
                    )
                    .with_label(DiagnosticLabel::new(
                        s.span,
                        "unsupported in purpose".to_string(),
                    )),
                );
            }
            reify_ast::MemberDecl::Port(p) => {
                diagnostics.push(
                    Diagnostic::error(
                        "port declarations in purpose bodies are not supported".to_string(),
                    )
                    .with_label(DiagnosticLabel::new(
                        p.span,
                        "unsupported in purpose".to_string(),
                    )),
                );
            }
            reify_ast::MemberDecl::Connect(c) => {
                diagnostics.push(
                    Diagnostic::error(
                        "connect declarations in purpose bodies are not supported".to_string(),
                    )
                    .with_label(DiagnosticLabel::new(
                        c.span,
                        "unsupported in purpose".to_string(),
                    )),
                );
            }
            reify_ast::MemberDecl::Chain(c) => {
                diagnostics.push(
                    Diagnostic::error(
                        "chain declarations in purpose bodies are not supported".to_string(),
                    )
                    .with_label(DiagnosticLabel::new(
                        c.span,
                        "unsupported in purpose".to_string(),
                    )),
                );
            }
            reify_ast::MemberDecl::AssociatedType(a) => {
                diagnostics.push(
                    Diagnostic::error(
                        "associated type declarations in purpose bodies are not supported"
                            .to_string(),
                    )
                    .with_label(DiagnosticLabel::new(
                        a.span,
                        "unsupported in purpose".to_string(),
                    )),
                );
            }
            reify_ast::MemberDecl::MetaBlock(m) => {
                diagnostics.push(
                    Diagnostic::error(
                        "meta blocks in purpose bodies are not supported".to_string(),
                    )
                    .with_label(DiagnosticLabel::new(
                        m.span,
                        "unsupported in purpose".to_string(),
                    )),
                );
            }
            reify_ast::MemberDecl::ConstraintInst(ci) => {
                diagnostics.push(
                    Diagnostic::error(
                        "constraint instantiations in purpose bodies are not supported".to_string(),
                    )
                    .with_label(DiagnosticLabel::new(
                        ci.span,
                        "unsupported in purpose".to_string(),
                    )),
                );
            }
            reify_ast::MemberDecl::ForallConnect(f) => {
                diagnostics.push(
                    Diagnostic::error(
                        "forall connect/chain statements in purpose bodies are not supported"
                            .to_string(),
                    )
                    .with_label(DiagnosticLabel::new(
                        f.span,
                        "unsupported in purpose".to_string(),
                    )),
                );
            }
            reify_ast::MemberDecl::ForallConstraint(f) => {
                diagnostics.push(
                    Diagnostic::error(
                        "forall constraint statements in purpose bodies are not supported"
                            .to_string(),
                    )
                    .with_label(DiagnosticLabel::new(
                        f.span,
                        "unsupported in purpose".to_string(),
                    )),
                );
            }
            reify_ast::MemberDecl::MatchArmDeclGroup(m) => {
                diagnostics.push(
                    Diagnostic::error(
                        "match-arm decl groups in purpose bodies are not supported".to_string(),
                    )
                    .with_label(DiagnosticLabel::new(
                        m.span,
                        "unsupported in purpose".to_string(),
                    )),
                );
            }
            reify_ast::MemberDecl::Fn(_) => {
                // Associated fn compilation deferred to task δ/ζ.
                // Trait fns are not valid in purpose bodies (grammar-enforced),
                // so this arm is unreachable in practice at γ.
            }
        }
    }

    let params: Vec<CompiledPurposeParam> = purpose_def
        .params
        .iter()
        .map(|p| CompiledPurposeParam {
            name: p.name.clone(),
            entity_kind: p.entity_kind.clone(),
        })
        .collect();

    let resolved_queries = resolve_schema_queries(&params, template_registry);

    let annotations = lower_annotations(&purpose_def.annotations, diagnostics);
    validate_annotations(&annotations, "purpose", diagnostics);
    validate_pragmas(&purpose_def.pragmas, "purpose", diagnostics);

    let objective = if objective_terms.is_empty() {
        None
    } else {
        Some(ObjectiveSet {
            terms: objective_terms,
            combination: ObjectiveCombination::WeightedSum,
            cost_robustness_lambda: None,
        })
    };

    CompiledPurpose {
        name: purpose_def.name.clone(),
        is_pub: purpose_def.is_pub,
        params,
        lets,
        constraints,
        objective,
        resolved_queries,
        content_hash: purpose_def.content_hash,
        annotations,
        pragmas: purpose_def.pragmas.clone(),
        declaration_span: purpose_def.span,
    }
}

/// Resolve each purpose param's reflective schema queries against its bound
/// entity's `TopologyTemplate`, omitting a query that admits no value cell.
/// Per param the queries follow `ReflectiveQueryKind` order, so `params`
/// stays first for `[0]`-positional readers (task-4137). A param whose entity
/// has no template (the `subject : Structure` wildcard) gets none; activation
/// resolves those against the bound entity instead.
fn resolve_schema_queries(
    params: &[CompiledPurposeParam],
    template_registry: &HashMap<String, &TopologyTemplate>,
) -> Vec<ResolvedSchemaQuery> {
    let mut resolved_queries = Vec::new();
    for param in params {
        let Some(template) = template_registry.get(&param.entity_kind) else {
            continue;
        };
        for query_kind in ReflectiveQueryKind::iter() {
            let resolved_ids: Vec<ValueCellId> = template
                .value_cells
                .iter()
                .filter(|vc| reflective_query_admits(query_kind, &vc.kind, &vc.cell_type))
                .map(|vc| vc.id.clone())
                .collect();
            if !resolved_ids.is_empty() {
                resolved_queries.push(ResolvedSchemaQuery {
                    param_name: param.name.clone(),
                    query_kind,
                    resolved_ids,
                });
            }
        }
    }
    resolved_queries
}

/// Return `(diagnostic_message, span)` for an unsupported [`reify_ast::MemberDecl`] found
/// inside a purpose-body guarded block (task ε).  Mirrors the wording used by the top-level
/// reject arms in `compile_purpose` so all "not supported in purpose" errors look identical.
///
/// Panics (unreachable!) for `Constraint` and `Let` — the two supported kinds — and for a
/// purpose application, which `compile_builder::purpose_application` reports; callers handle
/// all three before reaching this helper.
fn unsupported_purpose_member_info(m: &reify_ast::MemberDecl) -> (String, SourceSpan) {
    use reify_ast::MemberDecl;
    match m {
        MemberDecl::Relate(r) => (
            "relate blocks in purpose bodies are not supported".to_string(),
            r.span,
        ),
        MemberDecl::Sketch(s) => (
            "sketch blocks in purpose bodies are not supported".to_string(),
            s.span,
        ),
        MemberDecl::Param(p) => (
            "param declarations in purpose bodies are not supported".to_string(),
            p.span,
        ),
        MemberDecl::Sub(s) => (
            "sub declarations in purpose bodies are not supported".to_string(),
            s.span,
        ),
        MemberDecl::Port(p) => (
            "port declarations in purpose bodies are not supported".to_string(),
            p.span,
        ),
        MemberDecl::Connect(c) => (
            "connect declarations in purpose bodies are not supported".to_string(),
            c.span,
        ),
        MemberDecl::Chain(c) => (
            "chain declarations in purpose bodies are not supported".to_string(),
            c.span,
        ),
        MemberDecl::AssociatedType(a) => (
            "associated type declarations in purpose bodies are not supported".to_string(),
            a.span,
        ),
        MemberDecl::MetaBlock(mb) => (
            "meta blocks in purpose bodies are not supported".to_string(),
            mb.span,
        ),
        MemberDecl::ConstraintInst(ci) => (
            "constraint instantiations in purpose bodies are not supported".to_string(),
            ci.span,
        ),
        MemberDecl::ForallConnect(f) => (
            "forall connect/chain statements in purpose bodies are not supported".to_string(),
            f.span,
        ),
        MemberDecl::ForallConstraint(f) => (
            "forall constraint statements in purpose bodies are not supported".to_string(),
            f.span,
        ),
        MemberDecl::MatchArmDeclGroup(mg) => (
            "match-arm decl groups in purpose bodies are not supported".to_string(),
            mg.span,
        ),
        MemberDecl::Minimize(min) => (
            "minimize declarations in purpose bodies are not supported inside guarded blocks"
                .to_string(),
            min.span,
        ),
        MemberDecl::Maximize(max) => (
            "maximize declarations in purpose bodies are not supported inside guarded blocks"
                .to_string(),
            max.span,
        ),
        MemberDecl::GuardedGroup(g) => (
            "nested guarded blocks in purpose bodies are not supported".to_string(),
            g.span,
        ),
        MemberDecl::Fn(f) => (
            "fn declarations in purpose bodies are not supported".to_string(),
            f.span,
        ),
        MemberDecl::Constraint(_) | MemberDecl::Let(_) | MemberDecl::PurposeApplication(_) => {
            unreachable!(
                "unsupported_purpose_member_info called with a Constraint, Let or purpose \
                 application — the caller handles these"
            )
        }
    }
}

#[cfg(test)]
mod tests {
    //! Unit tests for `compile_trait` associated-function handling (task 3939 δ).
    //!
    //! These pin the producer contract for trait associated functions:
    //!   * a bodyless `fn req(self) -> Real` (FnDef.body = None) compiles to a
    //!     `RequirementKind::Fn(sig)` requirement, and
    //!   * a default-providing `fn area(self) -> Real { 3.14 }` (body = Some)
    //!     compiles to a `DefaultKind::Fn { fn_def, sig }` default, whose `sig`
    //!     is resolved once here, in the trait's compile (PRD
    //!     cross-module-lexical-scoping C-E8).
    //!
    //! `compile_trait` is `pub(crate)`, so these tests must live in-crate.
    use super::*;
    use crate::type_resolution::TypeAliasRegistry;
    use std::collections::HashSet;

    fn span() -> reify_core::SourceSpan {
        reify_core::SourceSpan::new(0, 0)
    }

    fn named_type(name: &str) -> reify_ast::TypeExpr {
        reify_ast::TypeExpr {
            kind: reify_ast::TypeExprKind::Named {
                name: name.to_string(),
                type_args: vec![],
            },
            span: span(),
        }
    }

    /// The implicit `self` receiver param: `is_self == true` with the sentinel
    /// `self` named type (per decl.rs:818-823).
    fn self_param() -> reify_ast::FnParam {
        reify_ast::FnParam {
            name: "self".to_string(),
            is_self: true,
            type_expr: named_type("self"),
            default: None,
            span: span(),
        }
    }

    /// Build an `FnDef` member, with `body` controlling required (None) vs
    /// default-providing (Some).
    fn fn_def(
        name: &str,
        params: Vec<reify_ast::FnParam>,
        return_type: Option<reify_ast::TypeExpr>,
        body: Option<reify_ast::FnBody>,
    ) -> reify_ast::FnDef {
        reify_ast::FnDef {
            name: name.to_string(),
            doc: None,
            is_pub: false,
            type_params: vec![],
            params,
            return_type,
            body,
            span: span(),
            content_hash: reify_core::ContentHash::of_str(name),
            annotations: vec![],
        }
    }

    /// Wrap members in a `TraitDecl` named `"T"`.
    fn trait_decl(members: Vec<reify_ast::MemberDecl>) -> reify_ast::TraitDecl {
        reify_ast::TraitDecl {
            name: "T".to_string(),
            doc: None,
            is_pub: false,
            type_params: vec![],
            refinements: vec![],
            members,
            span: span(),
            content_hash: reify_core::ContentHash::of_str("T"),
            pragmas: vec![],
            annotations: vec![],
        }
    }

    /// Run `compile_trait` with empty enum/alias/name registries.
    fn run(decl: &reify_ast::TraitDecl) -> (CompiledTrait, Vec<Diagnostic>) {
        run_with_enums(decl, &crate::type_resolution::EnumTable::default())
    }

    /// Run `compile_trait` with `enums` as its enum table and empty
    /// alias/name registries.
    fn run_with_enums(
        decl: &reify_ast::TraitDecl,
        enums: &crate::type_resolution::EnumTable,
    ) -> (CompiledTrait, Vec<Diagnostic>) {
        let alias_registry = TypeAliasRegistry::new();
        let ctors = crate::type_ctor_table::TypeCtorTable::default();
        let trait_names = HashSet::new();
        let mut diagnostics = Vec::new();
        let compiled = compile_trait(
            decl,
            enums,
            &crate::type_resolution::ResolutionCtx::module(
                &alias_registry,
                &ctors,
                &trait_names,
                &crate::type_resolution::EnumShadow::default(),
            ),
            &mut diagnostics,
            &reify_core::ModulePath::single("test"),
        );
        (compiled, diagnostics)
    }

    // (a) Bodyless `fn req(self) -> Real` → RequirementKind::Fn(sig).
    #[test]
    fn bodyless_assoc_fn_becomes_required_fn() {
        let decl = trait_decl(vec![reify_ast::MemberDecl::Fn(fn_def(
            "req",
            vec![self_param()],
            Some(named_type("Real")),
            None, // bodyless → required
        ))]);
        let (compiled, _diags) = run(&decl);

        let sig = compiled
            .required_members
            .iter()
            .find_map(|r| match &r.kind {
                RequirementKind::Fn(sig) => Some(sig.clone()),
                _ => None,
            })
            .expect("expected a RequirementKind::Fn requirement for the bodyless fn");

        assert_eq!(sig.name, "req");
        assert!(sig.has_self, "self receiver should set has_self = true");
        assert!(
            sig.params.is_empty(),
            "the self receiver must be excluded from params, got: {:?}",
            sig.params
        );
        assert_eq!(sig.return_type, Type::dimensionless_scalar());
        // A required (bodyless) fn must NOT also appear as a default.
        assert!(
            !compiled
                .defaults
                .iter()
                .any(|d| matches!(d.kind, DefaultKind::Fn { .. })),
            "a bodyless required fn must not produce a DefaultKind::Fn"
        );
    }

    // (b) `fn area(self) -> Real { 3.5 }` → DefaultKind::Fn { fn_def, sig }.
    // (Body value is irrelevant to this test — it only asserts the member becomes
    // a default-providing fn. Kept off `3.14…` to avoid clippy::approx_constant.)
    #[test]
    fn assoc_fn_with_body_becomes_default_fn() {
        let body = reify_ast::FnBody {
            let_bindings: vec![],
            result_expr: reify_ast::Expr {
                kind: reify_ast::ExprKind::NumberLiteral {
                    value: 3.5,
                    is_real: true,
                },
                span: span(),
            },
        };
        let decl = trait_decl(vec![reify_ast::MemberDecl::Fn(fn_def(
            "area",
            vec![self_param()],
            Some(named_type("Real")),
            Some(body), // has body → default-providing
        ))]);
        let (compiled, _diags) = run(&decl);

        let (default_fn_def, sig) = default_fn(&compiled, "area");

        assert_eq!(default_fn_def.name, "area");
        assert_eq!(
            sig,
            CompiledAssocFnSig {
                name: "area".to_string(),
                has_self: true,
                params: vec![],
                return_type: Type::dimensionless_scalar(),
            },
            "the default fn's signature is resolved in the trait's compile and stored"
        );
        // A default-providing fn must NOT also appear as a requirement.
        assert!(
            !compiled
                .required_members
                .iter()
                .any(|r| matches!(r.kind, RequirementKind::Fn(_))),
            "a default-providing fn must not produce a RequirementKind::Fn"
        );
    }

    /// Run `compile_trait` with a custom `structure_names` set so that named
    /// type expressions resolve to `Type::StructureRef`.
    fn run_with_structures(
        decl: &reify_ast::TraitDecl,
        structure_names: HashSet<String>,
    ) -> (CompiledTrait, Vec<Diagnostic>) {
        let enums = crate::type_resolution::EnumTable::default();
        let alias_registry = TypeAliasRegistry::new();
        let ctors = crate::type_ctor_table::TypeCtorTable::of_structure_names(structure_names);
        let trait_names = HashSet::new();
        let mut diagnostics = Vec::new();
        let compiled = compile_trait(
            decl,
            &enums,
            &crate::type_resolution::ResolutionCtx::module(
                &alias_registry,
                &ctors,
                &trait_names,
                &crate::type_resolution::EnumShadow::default(),
            ),
            &mut diagnostics,
            &reify_core::ModulePath::single("test"),
        );
        (compiled, diagnostics)
    }

    /// The `DefaultKind::Fn { fn_def, sig }` default named `name`, cloned.
    fn default_fn(compiled: &CompiledTrait, name: &str) -> (reify_ast::FnDef, CompiledAssocFnSig) {
        compiled
            .defaults
            .iter()
            .find_map(|d| match &d.kind {
                DefaultKind::Fn { fn_def, sig } if fn_def.name == name => {
                    Some((fn_def.clone(), sig.clone()))
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("expected a DefaultKind::Fn default named {name:?}"))
    }

    /// A non-self fn parameter `name: <type_expr>`.
    fn typed_param(name: &str, type_expr: reify_ast::TypeExpr) -> reify_ast::FnParam {
        reify_ast::FnParam {
            name: name.to_string(),
            is_self: false,
            type_expr,
            default: None,
            span: span(),
        }
    }

    /// An unbounded type parameter `<name>`.
    fn type_param(name: &str) -> reify_ast::TypeParamDecl {
        reify_ast::TypeParamDecl {
            name: name.to_string(),
            bounds: vec![],
            default: None,
            span: span(),
        }
    }

    /// A fn body whose result is the bare identifier `name`.
    fn ident_body(name: &str) -> reify_ast::FnBody {
        reify_ast::FnBody {
            let_bindings: vec![],
            result_expr: reify_ast::Expr {
                kind: reify_ast::ExprKind::Ident(name.to_string()),
                span: span(),
            },
        }
    }

    // `fn g(self, w: Widget, x: Length) -> Widget { w }`: the stored signature
    // carries the types the trait's own compile resolves its annotations to.
    #[test]
    fn default_fn_sig_resolves_written_types_in_the_traits_compile() {
        let decl = trait_decl(vec![reify_ast::MemberDecl::Fn(fn_def(
            "g",
            vec![
                self_param(),
                typed_param("w", named_type("Widget")),
                typed_param("x", named_type("Length")),
            ],
            Some(named_type("Widget")),
            Some(ident_body("w")),
        ))]);
        let (compiled, _diags) = run_with_structures(&decl, HashSet::from(["Widget".to_string()]));

        let (_, sig) = default_fn(&compiled, "g");
        assert!(sig.has_self);
        assert_eq!(
            sig.params,
            vec![Type::StructureRef("Widget".to_string()), Type::length()]
        );
        assert_eq!(sig.return_type, Type::StructureRef("Widget".to_string()));
    }

    // `fn pick<T>(self, x: T) -> T { x }`: the stored signature is resolved
    // with the fn's own type parameters in scope. (The trait's reporting pass,
    // which has no type parameters in scope, is #7866's and is not asserted.)
    #[test]
    fn default_fn_sig_keeps_the_fns_own_type_params() {
        let mut pick = fn_def(
            "pick",
            vec![self_param(), typed_param("x", named_type("T"))],
            Some(named_type("T")),
            Some(ident_body("x")),
        );
        pick.type_params = vec![type_param("T")];
        let decl = trait_decl(vec![reify_ast::MemberDecl::Fn(pick)]);
        let (compiled, _diags) = run(&decl);

        let (_, sig) = default_fn(&compiled, "pick");
        assert_eq!(sig.params, vec![Type::TypeParam("T".to_string())]);
        assert_eq!(sig.return_type, Type::TypeParam("T".to_string()));
    }

    // `trait T<U> { fn put(self, x: U) -> U { x } }`: the stored signature is
    // resolved with the trait's type parameters in scope too.
    #[test]
    fn default_fn_sig_keeps_the_traits_type_params() {
        let mut decl = trait_decl(vec![reify_ast::MemberDecl::Fn(fn_def(
            "put",
            vec![self_param(), typed_param("x", named_type("U"))],
            Some(named_type("U")),
            Some(ident_body("x")),
        ))]);
        decl.type_params = vec![type_param("U")];
        let (compiled, _diags) = run(&decl);

        let (_, sig) = default_fn(&compiled, "put");
        assert_eq!(sig.params, vec![Type::TypeParam("U".to_string())]);
        assert_eq!(sig.return_type, Type::TypeParam("U".to_string()));
    }

    /// Build an `AssociatedTypeDecl` member.
    fn assoc_type_decl(
        name: &str,
        default_type: Option<reify_ast::TypeExpr>,
    ) -> reify_ast::AssociatedTypeDecl {
        reify_ast::AssociatedTypeDecl {
            name: name.to_string(),
            default_type,
            span: span(),
            content_hash: reify_core::ContentHash::of_str(name),
        }
    }

    // (c) Bodyless `type Material` → RequirementKind::AssocType(None).
    //     `type Color = Red` → DefaultKind::AssocType(Type::StructureRef("Red")).
    //
    // RED until step-2 wires the AssociatedType arm in compile_trait.
    // Currently the `_ =>` wildcard at traits.rs:295-297 silently skips
    // AssociatedType members, so neither is produced.
    #[test]
    fn assoc_type_without_default_becomes_requirement() {
        let decl = trait_decl(vec![
            // `type Material` — no default → required
            reify_ast::MemberDecl::AssociatedType(assoc_type_decl("Material", None)),
            // `type Color = Red` — default → DefaultKind::AssocType
            reify_ast::MemberDecl::AssociatedType(assoc_type_decl(
                "Color",
                Some(named_type("Red")),
            )),
        ]);

        let structure_names: HashSet<String> = std::iter::once("Red".to_string()).collect();
        let (compiled, diags) = run_with_structures(&decl, structure_names);

        // Zero diagnostics — both members should compile cleanly.
        assert!(
            diags.is_empty(),
            "expected no diagnostics, got: {:?}",
            diags
        );

        // `type Material` → exactly one AssocType requirement named "Material".
        let material_req = compiled
            .required_members
            .iter()
            .find(|r| r.name == "Material")
            .expect("expected a required_member named 'Material'");
        assert!(
            matches!(material_req.kind, RequirementKind::AssocType(None)),
            "expected RequirementKind::AssocType(None), got {:?}",
            material_req.kind
        );

        // `type Color = Red` → exactly one AssocType default named "Color" resolving to StructureRef("Red").
        let color_default = compiled
            .defaults
            .iter()
            .find(|d| d.name.as_deref() == Some("Color"))
            .expect("expected a default named 'Color'");
        assert!(
            matches!(&color_default.kind, DefaultKind::AssocType(ty) if *ty == Type::StructureRef("Red".to_string())),
            "expected DefaultKind::AssocType(Type::StructureRef(\"Red\")), got {:?}",
            color_default.kind
        );

        // `type Material` must NOT appear as a default.
        assert!(
            !compiled
                .defaults
                .iter()
                .any(|d| d.name.as_deref() == Some("Material")),
            "a bodyless AssociatedType must not produce a default"
        );

        // `type Color = Red` must NOT appear as a required_member.
        assert!(
            !compiled.required_members.iter().any(|r| r.name == "Color"),
            "a default-providing AssociatedType must not produce a requirement"
        );
    }

    // ── ds-sentinel L1 (task #4646): trait-member invalid-type-expr poison. ────
    //
    // A no-default trait `param p` whose annotation is a DimOp (:44) or an
    // IntegerLiteral (:57) is PARSE-UNREACHABLE (the parser only yields
    // TypeExprKind::Named in annotation positions), so it is exercised here by
    // direct AST construction. The resulting requirement's Type must be
    // Type::Error (poison), not the silent dimensionless `Real` it was pre-fix.

    fn ds_dim_op_te() -> reify_ast::TypeExpr {
        reify_ast::TypeExpr {
            kind: reify_ast::TypeExprKind::DimensionalOp {
                op: reify_ast::DimOp::Mul,
                left: Box::new(named_type("Force")),
                right: Box::new(named_type("Length")),
            },
            span: span(),
        }
    }

    fn ds_int_lit_te() -> reify_ast::TypeExpr {
        reify_ast::TypeExpr {
            kind: reify_ast::TypeExprKind::IntegerLiteral(5),
            span: span(),
        }
    }

    /// A no-default `param p : <type_expr>` trait member.
    fn ds_param_member(type_expr: reify_ast::TypeExpr) -> reify_ast::MemberDecl {
        reify_ast::MemberDecl::Param(reify_ast::ParamDecl {
            is_priv: false,
            name: "p".to_string(),
            doc: None,
            type_expr: Some(type_expr),
            default: None,
            where_clause: None,
            annotations: vec![],
            span: span(),
            content_hash: reify_core::ContentHash::of_str("p"),
        })
    }

    // step-11: DimOp arm (:44) and IntegerLiteral arm (:57) — the resolved
    // requirement Type must be Type::Error.
    #[test]
    fn ds_l1_trait_member_invalid_type_exprs_are_error() {
        for te in [ds_dim_op_te(), ds_int_lit_te()] {
            let decl = trait_decl(vec![ds_param_member(te.clone())]);
            let (compiled, _diags) = run(&decl);
            let p = compiled
                .required_members
                .iter()
                .find(|r| r.name == "p")
                .expect("trait should have a required member p");
            match &p.kind {
                RequirementKind::Param(ty) => assert!(
                    ty.is_error(),
                    "trait-member type {:?} must resolve to Type::Error, got: {:?}",
                    te.kind,
                    ty
                ),
                other => panic!("expected RequirementKind::Param, got: {:?}", other),
            }
        }
    }

    // ── λ (task #5525): a trait's member types honour its module's hide set. ──
    //
    // `compile_trait` compiles the module's OWN traits, so a member type sees
    // the module's names: a direct import's non-pub enum is hidden from it
    // (resolution-unification D-5). An imported trait's member types were
    // resolved in its defining module, so esc-5525-9's reveal never reaches here.

    /// The enum table holding one non-pub enum `Pick`, as a direct import
    /// declares it.
    fn non_pub_pick() -> Vec<reify_ir::EnumDef> {
        vec![reify_ir::EnumDef {
            module: reify_core::ModulePath::single("test"),
            name: "Pick".to_string(),
            variants: vec!["Left".into(), "Right".into()],
            doc: None,
            type_params: vec![],
            is_pub: false,
        }]
    }

    fn required_param_type(compiled: &CompiledTrait) -> Type {
        match &compiled.required_members[0].kind {
            RequirementKind::Param(ty) => ty.clone(),
            other => panic!("expected RequirementKind::Param, got: {:?}", other),
        }
    }

    #[test]
    fn a_trait_member_type_cannot_spell_an_enum_its_module_hides() {
        let decl = trait_decl(vec![ds_param_member(named_type("Pick"))]);

        let (compiled, diags) = run_with_enums(
            &decl,
            &crate::type_resolution::EnumTable::all_nameable(non_pub_pick()),
        );
        assert_eq!(
            required_param_type(&compiled),
            Type::Enum("Pick".to_string())
        );
        assert!(
            diags.is_empty(),
            "an unhidden enum resolves cleanly, got: {diags:?}"
        );

        let hidden = crate::type_resolution::EnumTable::new(
            non_pub_pick(),
            HashSet::from(["Pick".to_string()]),
        );
        let (compiled, diags) = run_with_enums(&decl, &hidden);
        assert!(required_param_type(&compiled).is_error());
        assert!(
            diags
                .iter()
                .any(|d| d.message == "unresolved type in trait 'T': Pick"),
            "a hidden enum must not type a trait member, got: {diags:?}"
        );
    }

    /// `Option<inner>` as a trait-member annotation.
    fn option_of(inner: reify_ast::TypeExpr) -> reify_ast::TypeExpr {
        reify_ast::TypeExpr {
            kind: reify_ast::TypeExprKind::Named {
                name: "Option".to_string(),
                type_args: vec![inner],
            },
            span: span(),
        }
    }

    // #12211: compile_trait resolves its members inside an enum-fallback extent
    // derived over its module's enums, so an enum nested in a parameterized
    // builtin types the member; the module's hide set still reaches through it.
    #[test]
    fn a_trait_member_type_resolves_a_nameable_enum_inside_option() {
        let decl = trait_decl(vec![ds_param_member(option_of(named_type("Pick")))]);

        let (compiled, diags) = run_with_enums(
            &decl,
            &crate::type_resolution::EnumTable::all_nameable(non_pub_pick()),
        );
        assert_eq!(
            required_param_type(&compiled),
            Type::Option(Box::new(Type::Enum("Pick".to_string())))
        );
        assert!(
            diags.is_empty(),
            "a nameable enum inside Option resolves cleanly, got: {diags:?}"
        );

        // Control: a hidden enum stays unnameable through the builtin.
        let hidden = crate::type_resolution::EnumTable::new(
            non_pub_pick(),
            HashSet::from(["Pick".to_string()]),
        );
        let (compiled, diags) = run_with_enums(&decl, &hidden);
        assert!(required_param_type(&compiled).is_error());
        assert!(
            diags
                .iter()
                .any(|d| d.message == "unresolved type in trait 'T': Option<Pick>"),
            "a hidden enum inside Option must not type a trait member, got: {diags:?}"
        );
    }
}
