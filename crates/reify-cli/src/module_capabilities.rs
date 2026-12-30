//! Static, pre-eval capability probes over a compiled module that pick a command's
//! engine route.

/// Returns `true` if the compiled module contains geometry — i.e. any template
/// has a realization with at least one geometry operation, OR any value cell
/// is typed `reify_core::Type::Geometry`.
///
/// Two compile-time signals are OR'd (no kernel required):
///
/// * **(a) Realization with ops** — any template has a realization with at
///   least one geometry operation. This is the exact signal used by
///   `engine_build.rs`'s `had_realization_ops` gate internally.
///
/// * **(b) `Type::Geometry` value cell** — any template has a value cell
///   typed [`reify_core::Type::Geometry`]. This clause is intentionally
///   conservative/defensive: a module with only (b) true (e.g. a structure
///   that exposes a `Solid`-typed parameter without a realization op) is
///   still routed through `with_registered_kernel + realize_for_check()`. In
///   that sub-case the realization skips the geometry pipeline (no ops → no
///   handles) and geometry-query cells stay `undef`, but the routing is
///   harmless: the kernel block is a no-op without ops and the broader gate
///   future-proofs detection for geometry-forwarding structures.
///
/// Both signals are present for `examples/spec-shape-physical.ri` (the
/// `box(...)` realization op + the `geometry : Solid` cell) and absent for
/// all existing non-geometry eval fixtures.
///
/// Used by [`module_needs_realization`], the routing rule shared by
/// [`geometry_routed_front_end`](crate::geometry_routing::geometry_routed_front_end)
/// (`cmd_eval`, `cmd_check --purpose`) and `cmd_check`'s no-purpose kernel
/// gates: geometry-query value cells such as `mass`/`centroid` are resolved
/// only by `run_post_processes`/`post_process_geometry_queries`, on the
/// realizing path.
pub(crate) fn module_has_geometry(module: &reify_compiler::CompiledModule) -> bool {
    module.templates.iter().any(|t| {
        t.realizations.iter().any(|r| !r.operations.is_empty())
            || t.value_cells
                .iter()
                .any(|vc| vc.cell_type == reify_core::Type::Geometry)
    })
}

/// Returns `true` when the module has cells only the realizing path resolves:
/// geometry-query cells ([`module_has_geometry`], resolved by
/// `post_process_geometry_queries`) or `relate` blocks
/// ([`reify_eval::relate_solve::module_declares_relations`], solved only by
/// `solve_scopes`). Such a module is loaded on a kernel-backed engine and
/// realized rather than only evaluated.
pub(crate) fn module_needs_realization(module: &reify_compiler::CompiledModule) -> bool {
    module_has_geometry(module) || reify_eval::relate_solve::module_declares_relations(module)
}

/// Returns `true` when any template in the module carries at least one
/// `RepresentationWithin(subject, bound)` constraint.
///
/// Used by `cmd_check` to decide whether to route through the kernel-backed
/// `set_capture_repr_tol(true)` → `tessellate_realizations` → `check` path
/// (so that `dispatch_constraints` can evaluate the assertion against the
/// populated `achieved_repr_tol` map) or to stay on the existing lightweight
/// `Engine::new(None)+check()` path for modules with no such assertion.
///
/// # Delegation (task #6170)
///
/// The walk itself lives in
/// [`reify_eval::tolerance_combine::module_declares_representation_within`],
/// which is defined as `!compute_representation_bounds(module).is_empty()` — so
/// this predicate and the C-BOUND bound table are the same traversal rather than
/// two that must be kept in sync. It reaches the canonical recognition gate (UFC
/// name + arity + arg0 ValueRef:StructureRef + arg1 Literal Scalar LENGTH
/// finite≥0) that the engine's dispatch interception also uses.
///
/// This CLI-local name is retained (rather than inlining the call) so
/// `cmd_check`'s routing reads unchanged.
///
/// # Not the export-refusal gate
///
/// Both export-refusal sites — `cmd_build`'s `-o` arm in cmd/build.rs, and
/// `Engine::build_outputs_with_result` in the engine — need the bound TABLE
/// rather than a boolean, because the refusal names the unenforced bound. They
/// therefore call
/// [`reify_eval::tolerance_combine::unenforced_representation_bound_diagnostic`]
/// instead of this predicate; its `None` case is exactly this function returning
/// `false`, so all three sites still share one traversal.
///
/// Non-assertion modules: this function returns `false` and `cmd_check` keeps
/// the existing path verbatim (C2 — byte-identical behavior for all existing
/// `reify check` inputs).
pub(crate) fn module_has_representation_within(module: &reify_compiler::CompiledModule) -> bool {
    reify_eval::tolerance_combine::module_declares_representation_within(module)
}

/// Returns `true` when `module` contains at least one template whose
/// [`reify_compiler::TopologyTemplate::trait_bounds`] includes `"DFMRule"`.
///
/// This gate keys on the `: DFMRule` trait declaration as a deliberate static
/// *proxy* for the engine's duck-typed DFM rule recognition.  The engine's
/// `measure_dfm_rules` (engine_constraints.rs) discovers DFM rules entirely by
/// duck-typing on field shape via `dfm_rule_spec` — it requires a
/// `severity : DFMSeverity` enum field, an `applies_to` struct instance carrying
/// an overhang/draft angle scalar, and a `subject` field — and does **not**
/// reference `trait_bounds` or `satisfies_trait_bound`.  The two predicates are
/// intentionally different: this gate is a static pre-eval check on declarations
/// (no evaluated values are available at routing time), whereas the engine's
/// recognition fires at measurement time on evaluated field shapes.
///
/// **Accepted limitation:** a structure that duck-types as a DFM rule (matching
/// `dfm_rule_spec`) but omits the `: DFMRule` declaration would make this gate
/// return `false`, silently keeping the lightweight `Engine::new(None)`+`check()`
/// path, never calling `build()`, and therefore leaving `realization_handles`
/// unpopulated — `measure_dfm_rules` would emit nothing.  By convention all DFM
/// rule structures in the stdlib and user code declare `: DFMRule` explicitly, so
/// this case is out of scope for the routing gate.
///
/// `DFMRule` is a terminal stdlib trait (process.ri: `trait DFMRule {}`; no
/// refinements, no subtraits), so a direct name-equality match (`b == "DFMRule"`)
/// is exact.  A `: DFMRule` conformer is always compiled to a top-level
/// `module.templates` entry regardless of instantiation site, so scanning
/// templates catches both of `measure_dfm_rules`' discovery sources (A:
/// top-level templates; B: sub-component instances).
///
/// When `true`, `cmd_check` routes through the kernel-backed
/// `build(ExportFormat::Step)`-before-`check` path so that
/// `realization_handles` is populated with live B-rep handles — `measure_dfm_rules`
/// reads `self.realization_handles` to set each rule's `subject_handle`, and
/// skips any rule where `subject_handle.is_none()` (the handle is only present
/// after `build()`).  The C1 no-kernel no-op (the `default_kernel_name` None
/// guard in `measure_dfm_rules` fires when OCCT is absent, emitting nothing)
/// and C2 byte-identical behavior for non-DFM modules are both preserved.
pub(crate) fn module_has_dfm_rule(module: &reify_compiler::CompiledModule) -> bool {
    module
        .templates
        .iter()
        .any(|t| t.trait_bounds.iter().any(|b| b == "DFMRule"))
}

/// Returns `true` when `module` has both a `DFMRule` conformer AND at least
/// one template that declares a `min_feature_size : Length` value cell.
///
/// This is a STATIC pre-eval proxy for the engine's runtime `dfm_thickness_spec`
/// (engine_constraints.rs, which requires `applies_to.min_feature_size` to be
/// of type `Length` at eval time).  `min_feature_size : Length` is declared on
/// the `Subtracting`, `Adding`, and `Parting` process traits (process.ri:55,
/// 69, 98); a conformer's template carries it as a `ValueCellDecl` with
/// `cell_type == Type::Scalar { dimension: DimensionVector::LENGTH }` (ty.rs:81).
///
/// `Forming` (draft-only: `draft_angle : Angle`, no `min_feature_size`) returns
/// `false` → `ensure_openvdb_kernel` is NOT called → alloc-cost optimization
/// preserved (the voxelization path is never needed for draft/overhang checks).
///
/// Accepted limitation: over-acquires OpenVDB in a contrived module that
/// combines a `min_feature_size` process conformer with a `DFMRule` applying
/// to a DIFFERENT process that is Forming-only.  Cost-only (wasted allocation),
/// never a wrong diagnostic; never under-acquires for realistic single-process
/// fixtures.  Mirrors the accepted-limitation note on `module_has_dfm_rule`.
///
/// `cmd_check` calls this BEFORE `engine.ensure_openvdb_kernel()` so that
/// non-thickness modules (Forming/overhang/draft) and non-DFM modules keep
/// the single-pick OCCT engine (engine_admin.rs:754-760 alloc-cost contract).
pub(crate) fn module_has_thickness_dfm_rule(module: &reify_compiler::CompiledModule) -> bool {
    module_has_dfm_rule(module)
        && module.templates.iter().any(|t| {
            t.value_cells.iter().any(|vc| {
                vc.id.member == "min_feature_size"
                    && matches!(
                        &vc.cell_type,
                        reify_core::Type::Scalar { dimension }
                            if *dimension == reify_core::DimensionVector::LENGTH
                    )
            })
        })
}

/// Returns `true` when `module` contains at least one realization operation
/// that is `CompiledGeometryOp::Isosurface` (the `isosurface(...)` builtin,
/// which lowers to the runtime-IR `Operation::Surface` — engine_build.rs:1961).
///
/// This is a STATIC pre-eval proxy mirroring [`module_has_thickness_dfm_rule`]'s
/// routing-gate shape: `cmd_build` calls this BEFORE
/// `engine.ensure_openvdb_kernel()` so that non-isosurface modules keep the
/// single-pick OCCT engine (alloc-cost contract, engine_admin.rs) and stay
/// byte-identical (C2). Isosurface modules need OpenVDB registered because
/// the operand's Mesh→Voxel voxelize stage and the terminal Voxel→Mesh
/// marching-cubes stage (task γ/5001) both dispatch to the openvdb kernel.
///
/// Note: `CompiledGeometryOp::Surface { kind: SurfaceKind, .. }` (free-form
/// `nurbs_surface` construction) is a DISTINCT variant from `Isosurface` —
/// this predicate matches only the latter.
pub(crate) fn module_has_isosurface(module: &reify_compiler::CompiledModule) -> bool {
    module.templates.iter().any(|t| {
        t.realizations.iter().any(|r| {
            r.operations
                .iter()
                .any(|op| matches!(op, reify_compiler::CompiledGeometryOp::Isosurface { .. }))
        })
    })
}

/// Returns `true` when `module` carries a *geometric* `Conforms` instance — one
/// whose compiled [`reify_compiler::CompiledConstraint::arg_bindings`] include an
/// explicit `actual` binding (η/4480).
///
/// This is the CLI counterpart of the engine's own `has_geometric_conforms`
/// fast-path inside `Engine::measure_gdt_conformance`: both key on the presence
/// of an `"actual"` arg-binding on a template (or guarded-group) constraint.
/// `Conforms`'s predicate body never references `actual`, so the binding captured
/// at instantiation is the only static trace of geometric intent — a *scalar*
/// `Conforms` (whose `actual` fell to its `nominal()` default) is NOT detected,
/// so `cmd_check` keeps its scalar verdict byte-identical (B4). The two gates are
/// deliberately the same predicate so the routing decision cannot drift from the
/// pass's own no-op check.
///
/// When `true`, `cmd_check` routes through the kernel-backed
/// `build(ExportFormat::Step)`-before-`check` path so that `realization_handles`
/// is populated with live B-rep handles for the pass — a `MaxDeviation` query is
/// `BRepOnly`, and only `build()` (not `tessellate_realizations`) populates that
/// map. When `false`, the existing RepresentationWithin and lightweight paths are
/// kept verbatim (C2).
pub(crate) fn module_has_geometric_conforms(module: &reify_compiler::CompiledModule) -> bool {
    module.templates.iter().any(|t| {
        let top = t.constraints.iter();
        let guarded = t
            .guarded_groups
            .iter()
            .flat_map(|g| g.constraints.iter().chain(g.else_constraints.iter()));
        top.chain(guarded)
            .any(|c| c.arg_bindings.iter().any(|(n, _)| n == "actual"))
    })
}

/// Returns `true` when `reify build -o <path>` writing `format` acquires
/// Manifold for `module` (task 5317): `format` is one `ManifoldKernel::export`
/// writes (see [`manifold_exports`]) and `module` passes
/// [`module_routes_batch_difference_to_manifold`]. Every other build keeps the
/// single-pick OCCT engine. OBJ is refused even for a routed module, because
/// Manifold has no OBJ exporter; an OBJ build keeps main's behaviour.
pub(crate) fn build_acquires_manifold_for(
    format: reify_ir::ExportFormat,
    module: &reify_compiler::CompiledModule,
) -> bool {
    manifold_exports(format) && module_routes_batch_difference_to_manifold(module)
}

/// The format half of [`build_acquires_manifold_for`]: whether
/// `ManifoldKernel::export` writes `format`. The match is exhaustive, so a new
/// format must be decided here. The unit test
/// `manifold_exports_names_exactly_the_formats_the_manifold_kernel_writes`
/// checks this list against the kernel's own `export`.
fn manifold_exports(format: reify_ir::ExportFormat) -> bool {
    use reify_ir::ExportFormat;
    match format {
        ExportFormat::Stl | ExportFormat::ThreeMF => true,
        ExportFormat::Step | ExportFormat::Obj => false,
    }
}

/// The module half of [`build_acquires_manifold_for`]: `true` when `module`'s
/// batch difference (the `difference` peephole's
/// `CompiledGeometryOp::BatchDifference`) may be realized by
/// `manifold::batch_difference` with the batch body the only thing Manifold is
/// handed: by no other op, no placement and no compound.
///
/// Today's engine cannot confine Manifold to one op: once it is in the kernel
/// map, every Mesh-demanded boolean routes to it and `prefer_kernel` cannot
/// steer a single op back. Export then places and compounds bodies on their
/// owning kernel. So the module must satisfy ALL of:
///
/// * **G1** some realization's last op is a `BatchDifference`;
/// * **G2** no `CompiledGeometryOp::Boolean` anywhere in the module. Hazard: a
///   plain boolean would also route to Manifold. Manifold claims only
///   booleans, so the batch op is then the only thing it can be handed;
/// * **G3** every `BatchDifference` is its realization's last op. Hazard: a
///   later op of the same realization would be handed a Manifold Mesh it
///   cannot consume;
/// * **G4** every geometry operand of every op is a `GeomRef::Step`. Hazard:
///   a cross-realization operand could carry a Manifold handle into another
///   realization's ops. Within ONE template, a geometry let that another op
///   reads lowers to `GeomRef::Sub(<let name>)` (task #4668's sibling
///   realization ref): `let moved = translate(plate, ..)` over the batch
///   `plate`, or `linear_pattern(hole, ..)` over `let hole = ..`. G4 is the
///   only clause that refuses such a module; a `Sub` or `InstanceMember`
///   operand naming a second template is refused by G7 as well;
/// * **G5** no expression root of any template (every one
///   `template_expression_roots` lists) reads a realization holding a
///   `BatchDifference`. Hazard: a post-process geometry query would resolve
///   that realization's Manifold handle through the default (OCCT) kernel;
/// * **G6** no sub (collection, guarded or keyed included) instances a
///   template holding a `BatchDifference`. Hazard: sub placement
///   (`ApplyTransform`) and assembly compounding run on the instanced
///   realization's kernel, and Manifold supports neither. Every instance is
///   refused, an identity pose included, because poses are run-time values;
/// * **G7** exactly one template in the module holds realizations. Hazard:
///   export compounds every root template's final body on one owning kernel;
///   Manifold cannot make a compound, and bodies of two kernels cannot form
///   one. With G1 and G6 that template is an un-instanced root, so the export
///   is its final body alone.
///
/// Every other module keeps the single-pick OCCT engine unchanged. On it a
/// boolean realizes on OCCT whatever the export format, because the engine
/// plans only over the kernels it holds (since #6104). The general
/// mesh-boolean route belongs to #5220.
pub(crate) fn module_routes_batch_difference_to_manifold(
    module: &reify_compiler::CompiledModule,
) -> bool {
    use reify_compiler::{CompiledGeometryOp as Op, GeomRef};

    let realizations = || module.templates.iter().flat_map(|t| t.realizations.iter());

    // G1 + G3, collecting the realization names G5 checks reads against and
    // the template names G6 checks instances of.
    let mut batch_realizations = std::collections::HashSet::new();
    let mut batch_templates = std::collections::HashSet::new();
    for template in &module.templates {
        for realization in &template.realizations {
            let ops = &realization.operations;
            for (i, op) in ops.iter().enumerate() {
                if !matches!(op, Op::BatchDifference { .. }) {
                    continue;
                }
                if i + 1 != ops.len() {
                    return false;
                }
                // An unnamed realization (test builders only) cannot be
                // checked for readers, so it is refused.
                let Some(name) = realization.name.as_deref() else {
                    return false;
                };
                batch_realizations.insert(name);
                batch_templates.insert(template.name.as_str());
            }
        }
    }
    if batch_realizations.is_empty() {
        return false;
    }

    // G2 + G4. Exhaustive (no `_` arm): a new op variant must say what it
    // reads before it can pass the gate.
    let operands_are_steps = |op: &Op| {
        let is_step = |r: &GeomRef| matches!(r, GeomRef::Step(_));
        match op {
            Op::Boolean { .. } => false,
            Op::Primitive { .. } | Op::Curve { .. } | Op::Profile { .. } | Op::Surface { .. } => {
                true
            }
            Op::Modify { target, .. }
            | Op::Transform { target, .. }
            | Op::Pattern { target, .. } => is_step(target),
            Op::Sweep { profiles, .. } => profiles.iter().all(is_step),
            Op::Isosurface { grid, .. } => is_step(grid),
            Op::BatchDifference { base, tools } => is_step(base) && tools.iter().all(is_step),
        }
    };
    if !realizations()
        .flat_map(|r| r.operations.iter())
        .all(operands_are_steps)
    {
        return false;
    }

    // G5.
    let reads_a_batch_realization = |expr: &reify_ir::CompiledExpr| {
        expr.contains_value_ref_matching(|id| batch_realizations.contains(id.member.as_str()))
    };
    let batch_is_read = module
        .templates
        .iter()
        .flat_map(template_expression_roots)
        .any(reads_a_batch_realization);

    !batch_is_read && batch_body_is_the_only_export(module, &batch_templates)
}

/// G6 + G7 of `module_routes_batch_difference_to_manifold`: no sub instances a
/// template in `batch_templates`, and exactly one template holds realizations.
/// The sub match is the export walk's own `template.name == sub.structure_name`
/// match, so the gate and the walk agree on what is instanced.
fn batch_body_is_the_only_export(
    module: &reify_compiler::CompiledModule,
    batch_templates: &std::collections::HashSet<&str>,
) -> bool {
    let batch_is_instanced = module
        .templates
        .iter()
        .flat_map(|t| t.sub_components.iter())
        .any(|sub| batch_templates.contains(sub.structure_name.as_str()));
    let geometry_bearing_templates = module
        .templates
        .iter()
        .filter(|t| !t.realizations.is_empty())
        .count();
    !batch_is_instanced && geometry_bearing_templates == 1
}

/// Every expression root of `template`: the roots G5 checks for a read of a
/// batch realization. A root is the top of one expression tree; G5's
/// `contains_value_ref_matching` walks into it.
///
/// The destructure names every `TopologyTemplate` field with no `..`, so a new
/// field does not compile until it is walked here or listed as carrying no
/// expression. That keeps the gate from widening on its own when the template
/// grows. Walked (the field list `reify-eval`'s `module_binds_selector` uses):
///
/// - `value_cells[*].default_expr`;
/// - `constraints[*]`: `.expr` and `.arg_bindings` (a geometric
///   `Conforms(actual: plate)` binds the geometry there);
/// - `realizations[*].operations[*]` arguments;
/// - `sub_components[*]`: `.args`, the compiled `.guard_state`, `.pose`,
///   `.auto_pose.params`, `.keyed_member_overrides`;
/// - `relations[*]`;
/// - `ports[*]`: `.members`, `.constraints`, `.frame_expr`;
/// - `guarded_groups[*]`: `.guard_expr`, then and else members and
///   constraints;
/// - `objective.terms[*].expr`;
/// - `match_arm_groups[*].arms[*].guard_expr`;
/// - `forall_templates[*].body`: a constraint body or connect params;
/// - `assoc_fns[*].function`: `.param_defaults`, `.body.let_bindings`,
///   `.body.result_expr`.
///
/// Skipped: `annotations` and `pragmas` hold uncompiled AST, not a
/// `CompiledExpr`. Every other skipped field holds no expression.
fn template_expression_roots(
    template: &reify_compiler::TopologyTemplate,
) -> Vec<&reify_ir::CompiledExpr> {
    use reify_compiler::{CompiledConstraint, CompiledForallBody, ValueCellDecl};
    use reify_ir::CompiledExpr;

    fn cells(cells: &[ValueCellDecl]) -> impl Iterator<Item = &CompiledExpr> {
        cells.iter().filter_map(|c| c.default_expr.as_ref())
    }
    fn constraints(constraints: &[CompiledConstraint]) -> impl Iterator<Item = &CompiledExpr> {
        constraints
            .iter()
            .flat_map(|c| std::iter::once(&c.expr).chain(c.arg_bindings.iter().map(|(_, e)| e)))
    }
    fn bound(args: &[(String, CompiledExpr)]) -> impl Iterator<Item = &CompiledExpr> {
        args.iter().map(|(_, e)| e)
    }

    let reify_compiler::TopologyTemplate {
        value_cells,
        constraints: template_constraints,
        realizations,
        sub_components,
        relations,
        ports,
        guarded_groups,
        objective,
        match_arm_groups,
        forall_templates,
        assoc_fns,
        // Uncompiled AST, not a `CompiledExpr`.
        annotations: _,
        pragmas: _,
        // No expression in these types.
        name: _,
        module: _,
        doc: _,
        entity_kind: _,
        visibility: _,
        type_params: _,
        trait_bounds: _,
        connections: _,
        structure_controlling: _,
        meta: _,
        content_hash: _,
        is_recursive: _,
        assoc_types: _,
    } = template;

    let mut roots: Vec<&CompiledExpr> = cells(value_cells).collect();
    roots.extend(constraints(template_constraints));
    for realization in realizations {
        for op in &realization.operations {
            roots.extend(bound(op.args()));
        }
    }
    for sub in sub_components {
        roots.extend(bound(&sub.args));
        roots.extend(sub.guard_state.compiled());
        roots.extend(sub.pose.as_ref());
        roots.extend(sub.auto_pose.iter().flat_map(|ap| bound(&ap.params)));
        roots.extend(
            sub.keyed_member_overrides
                .iter()
                .flat_map(|(_, args)| bound(args)),
        );
    }
    roots.extend(relations.iter());
    for port in ports {
        roots.extend(cells(&port.members));
        roots.extend(constraints(&port.constraints));
        roots.extend(port.frame_expr.as_ref());
    }
    for group in guarded_groups {
        roots.push(&group.guard_expr);
        roots.extend(cells(&group.members));
        roots.extend(constraints(&group.constraints));
        roots.extend(cells(&group.else_members));
        roots.extend(constraints(&group.else_constraints));
    }
    roots.extend(
        objective
            .iter()
            .flat_map(|o| o.terms.iter().map(|t| &t.expr)),
    );
    for group in match_arm_groups {
        roots.extend(group.arms.iter().map(|arm| &arm.guard_expr));
    }
    for forall in forall_templates {
        match &forall.body {
            CompiledForallBody::Constraint { body_expr } => roots.push(body_expr),
            CompiledForallBody::Connect { params, .. } => roots.extend(bound(params)),
        }
    }
    for assoc in assoc_fns {
        let function = &assoc.function;
        roots.extend(function.param_defaults.iter().flatten());
        roots.extend(bound(&function.body.let_bindings));
        roots.push(&function.body.result_expr);
    }
    roots
}

#[cfg(test)]
mod eval_geometry_gate_tests {
    use super::module_has_geometry;

    /// RED until `module_has_geometry` is implemented (step-2).
    ///
    /// Compiles two sources with the stdlib:
    /// 1. A geometry-bearing `Bracket : Physical` module (has a `box(...)` realization
    ///    op and a `geometry : Solid` value cell) — expects `true`.
    /// 2. A plain numeric module with no realization ops and no `Geometry`-typed
    ///    cells — expects `false`.
    ///
    /// No OCCT required: the predicate is compile-time only.
    #[test]
    fn module_has_geometry_detects_geometry_vs_plain() {
        // Geometry-bearing: Bracket : Physical has `param geometry : Solid = box(...)`
        // (a realization with operations) and a `geometry : Solid` value cell.
        let geometry_source = r#"
structure def Bracket : Physical {
    param geometry : Solid = box(10mm, 20mm, 30mm)
    param material : Material = Steel_AISI_1045()
}
"#;
        let compiled_geo = reify_test_support::bootstrap_parse_and_compile_with_stdlib(geometry_source);
        assert!(
            module_has_geometry(&compiled_geo),
            "Bracket : Physical should be detected as a geometry module"
        );

        // Plain numeric: no realization, no Geometry-typed cells.
        let plain_source = r#"
structure def Plain {
    param x : Real = 1.0
    let y = x + 2.0
}
"#;
        let compiled_plain = reify_test_support::bootstrap_parse_and_compile_with_stdlib(plain_source);
        assert!(
            !module_has_geometry(&compiled_plain),
            "Plain numeric module should NOT be detected as a geometry module"
        );

        // Third case: Type::Geometry cell only — no realization operations.
        // This exercises clause (b) of module_has_geometry independently of
        // clause (a). The Bracket test above triggers both clauses simultaneously;
        // this case ensures a regression that breaks the cell_type check while
        // leaving the realization check intact would still fail.
        //
        // Constructed directly via the builder API (no stdlib compile needed)
        // so we can precisely control which fields are set.
        let geo_cell_only =
            reify_test_support::CompiledModuleBuilder::new(reify_core::ModulePath::new(vec![
                "test".to_string(),
            ]))
            .template(
                reify_test_support::TopologyTemplateBuilder::new("GeoCell")
                    .param("GeoCell", "shape", reify_core::Type::Geometry, None)
                    .build(),
            )
            .build();
        assert!(
            module_has_geometry(&geo_cell_only),
            "Module with a Type::Geometry value cell (no realization ops) should be \
             detected as geometry (clause (b) of module_has_geometry)"
        );
    }
}

#[cfg(test)]
mod needs_realization_gate_tests {
    use reify_compiler::cfg::CfgSet;
    use tempfile::TempDir;

    use super::module_needs_realization;

    fn needs_realization_at(path: &str) -> bool {
        let program = crate::parse_and_prepare_program(path, &CfgSet::default())
            .unwrap_or_else(|code| panic!("{path} must compile, got exit {code:?}"));
        module_needs_realization(program.evaluated())
    }

    fn fixture(name: &str) -> String {
        format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"))
    }

    /// A module needs realization when it has geometry OR declares relations:
    /// both carry cells only the realizing path resolves. A plain module
    /// needs neither.
    #[test]
    fn module_needs_realization_covers_geometry_and_relations() {
        assert!(
            needs_realization_at(&fixture("relate_static_violated_datum_only.ri")),
            "relate_static_violated_datum_only.ri has no geometry but declares relations, \
             which only the realizing path solves"
        );
        assert!(
            needs_realization_at(&fixture("geometry_query_violated.ri")),
            "geometry_query_violated.ri carries geometry, whose query cells only the \
             realizing path resolves"
        );

        let dir = TempDir::new().expect("a temp dir must be creatable");
        let plain = dir.path().join("plain.ri");
        std::fs::write(&plain, "structure def Plain { param x : Real = 1.0 }\n")
            .expect("the temp source must be writable");
        assert!(
            !needs_realization_at(plain.to_str().expect("temp paths are UTF-8")),
            "a plain module with neither geometry nor relations must not need realization"
        );
    }
}

#[cfg(test)]
mod representation_within_gate_tests {
    use super::module_has_representation_within;

    /// Non-OCCT routing gate test: `module_has_representation_within` must
    /// correctly detect a `RepresentationWithin` constraint in real compiled
    /// IR, and must return `false` for a plain module without one.
    ///
    /// This test is always-running (no OCCT guard) so that a regression in
    /// template-level recognition (e.g. if the compiler changes the IR shape
    /// for resolved stdlib calls) fails CI independently of OCCT availability.
    /// Without this test, the OCCT-gated CLI test would silently pass even if
    /// routing is broken: in stub mode `cmd_check` exits 0 regardless of
    /// whether it took the kernel-backed path or the lightweight path.
    ///
    /// Uses `bootstrap_parse_and_compile` (no stdlib) because `mm` is a built-in length
    /// unit, mirroring the INTERCEPTION_SOURCE fixture used by the engine-level
    /// interception tests in `representation_within_assertion.rs`.
    #[test]
    fn module_has_representation_within_detects_assertion_vs_plain() {
        // Assertion module: Checker carries a `RepresentationWithin(subject, 1mm)`
        // template constraint — must be detected (returns `true`) so that
        // `cmd_check` routes through the kernel-backed
        // `set_capture_repr_tol(true)` → `tessellate_realizations` → `check`
        // path.
        let assertion_source = r#"
structure MyGeom {
    param x : Real = 1.0
}

structure Checker {
    param subject : MyGeom
    param w : Real = 5.0
    constraint RepresentationWithin(subject, 1mm)
    constraint w > 0.0
}
"#;
        let compiled_assertion = reify_test_support::bootstrap_parse_and_compile(assertion_source);
        assert!(
            module_has_representation_within(&compiled_assertion),
            "module with a RepresentationWithin template constraint should be \
             detected (routing gate must return true)"
        );

        // Plain module: no RepresentationWithin constraints anywhere — must NOT
        // be detected (returns `false`) so that `cmd_check` keeps the existing
        // lightweight `Engine::new(None)+check()` path (C2).
        let plain_source = r#"
structure Plain {
    param x : Real = 1.0
    constraint x > 0.0
}
"#;
        let compiled_plain = reify_test_support::bootstrap_parse_and_compile(plain_source);
        assert!(
            !module_has_representation_within(&compiled_plain),
            "module without RepresentationWithin constraints must NOT be detected \
             (routing gate must return false — C2 path preserved)"
        );
    }
}

#[cfg(test)]
mod geometric_conforms_gate_tests {
    use super::module_has_geometric_conforms;

    /// Non-OCCT routing gate test: `module_has_geometric_conforms` must detect a
    /// *geometric* `Conforms` instance (one carrying an explicit `actual`
    /// binding) in real compiled IR, and must return `false` for a *scalar*
    /// `Conforms` (no `actual`) and for a plain module with no `Conforms` at all.
    ///
    /// This is the CLI counterpart of the engine's own `has_geometric_conforms`
    /// fast-path gate (`Engine::measure_gdt_conformance`): both key on the
    /// presence of an `"actual"` arg-binding on a template (or guarded-group)
    /// constraint. `Conforms`'s predicate body never references `actual`, so the
    /// arg-binding — captured at instantiation on `CompiledConstraint` — is the
    /// only static trace of geometric intent.
    ///
    /// Always-running (no OCCT guard) so a regression in template-level
    /// recognition fails CI independently of OCCT availability: in stub mode
    /// `cmd_check` exits 0 regardless of which path it took, so the OCCT-gated
    /// CLI test alone could not catch broken routing.
    ///
    /// Uses `bootstrap_parse_and_compile_with_stdlib` because `Conforms`, `Flatness`, and
    /// `Geometry` are stdlib-prelude entities, mirroring the engine GD&T
    /// conformance fixtures.
    #[test]
    fn module_has_geometric_conforms_detects_explicit_actual_vs_scalar_and_plain() {
        // Geometric module: a `Conforms` instance with an EXPLICIT `actual`
        // binding — must be detected (returns `true`) so that `cmd_check` routes
        // through the kernel-backed build-before-check path that populates live
        // B-rep handles for the η `measure_gdt_conformance` pass.
        let geometric_source = r#"
structure def Probe {
    param tol : Flatness = Flatness(tolerance_value: 0.1mm, feature: box(1mm, 1mm, 1mm))
    param act : Geometry = box(1mm, 1mm, 1mm)
    constraint Conforms(tolerance: tol, measured_deviation: 0mm, feature_departure: 0mm, actual: act)
}
"#;
        let compiled_geometric = reify_test_support::bootstrap_parse_and_compile_with_stdlib(geometric_source);
        assert!(
            module_has_geometric_conforms(&compiled_geometric),
            "module with a Conforms instance binding an explicit `actual` should be \
             detected (routing gate must return true)"
        );

        // Scalar module: a `Conforms` instance with NO `actual` (falls to its
        // `nominal()` default) — must NOT be detected (returns `false`) so that
        // `cmd_check` keeps the lightweight path and the scalar verdict stays
        // byte-identical (B4).
        let scalar_source = r#"
structure def Probe {
    param tol : Flatness = Flatness(tolerance_value: 0.1mm, feature: box(1mm, 1mm, 1mm))
    constraint Conforms(tolerance: tol, measured_deviation: 0mm, feature_departure: 0mm)
}
"#;
        let compiled_scalar = reify_test_support::bootstrap_parse_and_compile_with_stdlib(scalar_source);
        assert!(
            !module_has_geometric_conforms(&compiled_scalar),
            "module with a scalar-only Conforms (no explicit `actual`) must NOT be \
             detected (routing gate must return false — B4 scalar path preserved)"
        );

        // Plain module: no `Conforms` constraints anywhere — must NOT be detected.
        let plain_source = r#"
structure def Plain {
    param x : Length = 1mm
    constraint x > 0mm
}
"#;
        let compiled_plain = reify_test_support::bootstrap_parse_and_compile_with_stdlib(plain_source);
        assert!(
            !module_has_geometric_conforms(&compiled_plain),
            "module without any Conforms constraints must NOT be detected \
             (routing gate must return false)"
        );
    }
}

#[cfg(test)]
mod dfm_rule_gate_tests {
    use super::module_has_dfm_rule;

    /// Non-OCCT routing gate test: `module_has_dfm_rule` must detect a
    /// `DFMRule` conformer template in real compiled IR, and must return
    /// `false` for a plain module without one.
    ///
    /// Always-running (no OCCT guard) so a regression in template-level
    /// recognition fails CI independently of OCCT availability: in stub mode
    /// `cmd_check` exits 0 regardless of which path it took, so the
    /// OCCT-gated CLI test alone could not catch broken routing.
    ///
    /// Uses `bootstrap_parse_and_compile_with_stdlib` because `DFMRule`, `DFMSeverity`,
    /// `Adding`, and `Process` are stdlib-prelude entities (std.process).
    #[test]
    fn module_has_dfm_rule_detects_conformer_vs_plain() {
        // DFM module: a `structure def OverhangRule : DFMRule {...}` conformer
        // — must be detected (returns `true`) so that `cmd_check` routes
        // through the kernel-backed build(Step)-before-check path that populates
        // `realization_handles` for `measure_dfm_rules`.
        let dfm_source = r#"
import std.process

structure def FDM : Adding {
    param duration           : Time   = 60min
    param cost               : Money  = 5USD
    param layer_thickness    : Length = 0.2mm
    param min_feature_size   : Length = 0.4mm
    param build_volume       : Solid  = box(200mm, 200mm, 200mm)
    param max_overhang_angle : Angle  = 0deg
}

structure def OverhangRule : DFMRule {
    param rule_name  : String      = "overhang-check"
    param severity   : DFMSeverity = DFMSeverity.Warning
    param applies_to : Process     = FDM()
    param subject    : Solid       = box(50mm, 30mm, 20mm)
}
"#;
        let compiled_dfm = reify_test_support::bootstrap_parse_and_compile_with_stdlib(dfm_source);
        assert!(
            module_has_dfm_rule(&compiled_dfm),
            "module with a DFMRule conformer (OverhangRule : DFMRule) should be \
             detected (routing gate must return true)"
        );

        // Plain module: no DFMRule conformer anywhere — must NOT be detected
        // (returns `false`) so that `cmd_check` keeps the existing lightweight
        // `Engine::new(None)+check()` path (C2).
        let plain_source = r#"
structure def Plain {
    param x : Length = 1mm
    constraint x > 0mm
}
"#;
        let compiled_plain = reify_test_support::bootstrap_parse_and_compile_with_stdlib(plain_source);
        assert!(
            !module_has_dfm_rule(&compiled_plain),
            "module without any DFMRule conformer must NOT be detected \
             (routing gate must return false — C2 path preserved)"
        );
    }
}

#[cfg(test)]
mod thickness_dfm_gate_tests {
    use super::module_has_thickness_dfm_rule;

    /// Cfg-independent routing gate test: `module_has_thickness_dfm_rule` must
    /// return `true` for a module with a Subtracting (or Adding) conformer
    /// carrying `min_feature_size : Length` plus a `DFMRule` conformer, and
    /// `false` for a Forming-based draft-only DFMRule module (no `min_feature_size`)
    /// and for a plain non-DFM module.
    ///
    /// This is the static-gate half of the "doesn't allocate by default"
    /// regression pin: the gate prevents `ensure_openvdb_kernel` from being
    /// called on Forming (draft-only) or plain modules, preserving the
    /// single-pick OCCT engine's alloc-cost contract.
    ///
    /// Always-running (no has_openvdb / OCCT guard): the gate inspects only
    /// compiled IR — it does not perform geometry operations.
    #[test]
    fn module_has_thickness_dfm_rule_detects_thickness_vs_draft_only_vs_plain() {
        // (a) TRUE — Subtracting conformer carrying `min_feature_size : Length`
        // plus a `DFMRule` conformer: the gate must return `true` so that
        // `cmd_check` calls `ensure_openvdb_kernel()`.
        let subtracting_dfm_source = r#"
import std.process

structure def Milling : Subtracting {
    param duration          : Time   = 30min
    param cost              : Money  = 10USD
    param tool_access       : Solid  = box(200mm, 200mm, 200mm)
    param min_feature_size  : Length = 2mm
    param achievable_finish : Length = 0.01mm
}

structure def ThicknessRule : DFMRule {
    param rule_name  : String      = "thickness-check"
    param severity   : DFMSeverity = DFMSeverity.Warning
    param applies_to : Process     = Milling()
    param subject    : Solid       = box(10mm, 10mm, 1mm)
}
"#;
        let compiled_subtracting =
            reify_test_support::bootstrap_parse_and_compile_with_stdlib(subtracting_dfm_source);
        assert!(
            module_has_thickness_dfm_rule(&compiled_subtracting),
            "Subtracting+DFMRule module with min_feature_size : Length must return \
             true (thickness-DFM gate — OpenVDB acquisition required)"
        );

        // (b) FALSE — Forming conformer (draft-only: has `draft_angle : Angle`
        // but NO `min_feature_size : Length`) plus a `DFMRule` conformer: the
        // gate must return `false` so that `ensure_openvdb_kernel` is NOT called
        // (alloc-cost optimization preserved; overhang/draft arm never needs
        // the voxelization path).
        let forming_dfm_source = r#"
import std.process

structure def Stamping : Forming {
    param duration       : Time   = 10min
    param cost           : Money  = 3USD
    param min_bend_radius : Length = 2mm
    param max_draw_depth : Length = 50mm
    param draft_angle    : Angle  = 3deg
}

structure def DraftRule : DFMRule {
    param rule_name  : String      = "draft-check"
    param severity   : DFMSeverity = DFMSeverity.Warning
    param applies_to : Process     = Stamping()
    param subject    : Solid       = box(50mm, 30mm, 20mm)
}
"#;
        let compiled_forming =
            reify_test_support::bootstrap_parse_and_compile_with_stdlib(forming_dfm_source);
        assert!(
            !module_has_thickness_dfm_rule(&compiled_forming),
            "Forming+DFMRule module (draft-only, no min_feature_size) must return \
             false (alloc-cost optimization: OpenVDB must NOT be acquired for draft/overhang)"
        );

        // (c) FALSE — plain module with no DFMRule at all: must return false
        // so the existing `Engine::new(None)+check()` lightweight path is
        // preserved (C2).
        let plain_source = r#"
structure def Plain {
    param x : Length = 1mm
    constraint x > 0mm
}
"#;
        let compiled_plain = reify_test_support::bootstrap_parse_and_compile_with_stdlib(plain_source);
        assert!(
            !module_has_thickness_dfm_rule(&compiled_plain),
            "plain module (no DFMRule, no min_feature_size) must return false (C2 path)"
        );

        // (d) FALSE — Subtracting conformer WITH `min_feature_size : Length`
        // but NO `DFMRule` conformer anywhere: the gate must return `false`
        // because the `module_has_dfm_rule` conjunct is load-bearing.
        //
        // This is the configuration most likely to regress if the conjunction
        // order in `module_has_thickness_dfm_rule` is refactored (e.g. the
        // min_feature_size check is mistakenly left as the only conjunct,
        // dropping the `module_has_dfm_rule` AND). Without this pin, a
        // Subtracting process module with no DFMRule would incorrectly trigger
        // `ensure_openvdb_kernel`, breaking the single-pick OCCT alloc-cost
        // contract for non-DFM files.
        let subtracting_no_dfm_source = r#"
import std.process

structure def Milling : Subtracting {
    param duration          : Time   = 30min
    param cost              : Money  = 10USD
    param tool_access       : Solid  = box(200mm, 200mm, 200mm)
    param min_feature_size  : Length = 2mm
    param achievable_finish : Length = 0.01mm
}
"#;
        let compiled_subtracting_no_dfm =
            reify_test_support::bootstrap_parse_and_compile_with_stdlib(subtracting_no_dfm_source);
        assert!(
            !module_has_thickness_dfm_rule(&compiled_subtracting_no_dfm),
            "Subtracting conformer with min_feature_size but NO DFMRule must return \
             false — the DFMRule conjunct in module_has_thickness_dfm_rule is \
             load-bearing and cannot be dropped by a refactor"
        );
    }
}

#[cfg(test)]
mod isosurface_gate_tests {
    use super::module_has_isosurface;

    /// Cfg-independent routing gate test (mirrors
    /// `module_has_thickness_dfm_rule_detects_thickness_vs_draft_only_vs_plain`):
    /// `module_has_isosurface` must return `true` for a module with an
    /// `isosurface(...)` realization, and `false` for a module using the
    /// distinct `nurbs_surface(...)` builtin (a different
    /// `CompiledGeometryOp::Surface` variant — free-form NURBS construction,
    /// not marching-cubes surfacing) and for a plain module with neither.
    ///
    /// Always-running (no has_openvdb / OCCT guard): the gate inspects only
    /// compiled IR — it does not perform geometry operations.
    #[test]
    fn module_has_isosurface_detects_isosurface_vs_nurbs_surface_vs_plain() {
        // (a) TRUE — `isosurface(solid)` realization: the gate must return
        // `true` so that `cmd_build` calls `ensure_openvdb_kernel()`.
        let isosurface_source = r#"
structure IsoWire {
    param size: Length = 20mm
    let solid = box(size, size, size)
    let shell = isosurface(solid)
}
"#;
        let compiled_isosurface =
            reify_test_support::bootstrap_parse_and_compile_with_stdlib(isosurface_source);
        assert!(
            module_has_isosurface(&compiled_isosurface),
            "module with an isosurface(...) realization must be detected \
             (routing gate must return true)"
        );

        // (b) FALSE — `nurbs_surface(...)` lowers to `CompiledGeometryOp::Surface
        // { kind: SurfaceKind::Nurbs, .. }`, a DISTINCT variant from
        // `Isosurface`: the gate must NOT match it, so a NURBS-only module
        // keeps the single-pick OCCT engine (OpenVDB is never acquired).
        let nurbs_surface_source = r#"
structure def NurbsOnly {
    let p = nurbs_surface(
        [[point3(0mm,0mm,0mm),point3(0mm,10mm,0mm)],[point3(10mm,0mm,0mm),point3(10mm,10mm,5mm)]],
        [[1.0,1.0],[1.0,1.0]],
        [0,0,1,1],
        [0,0,1,1],
        1,
        1
    )
}
"#;
        let compiled_nurbs_surface =
            reify_test_support::bootstrap_parse_and_compile_with_stdlib(nurbs_surface_source);
        assert!(
            !module_has_isosurface(&compiled_nurbs_surface),
            "module with only a nurbs_surface(...) (CompiledGeometryOp::Surface, \
             distinct from Isosurface) must NOT be detected by this gate"
        );

        // (c) FALSE — plain module with no Surface-family op at all.
        let plain_source = r#"
structure def Plain {
    param x : Length = 1mm
    constraint x > 0mm
}
"#;
        let compiled_plain = reify_test_support::bootstrap_parse_and_compile_with_stdlib(plain_source);
        assert!(
            !module_has_isosurface(&compiled_plain),
            "plain module (no isosurface, no nurbs_surface) must return false \
             (C2 path preserved — OpenVDB never acquired for non-surfacing builds)"
        );
    }
}

#[cfg(test)]
mod batch_difference_gate_tests {
    use std::collections::HashSet;

    use reify_compiler::cfg::CfgSet;
    use reify_compiler::{CompiledGeometryOp, CompiledModule, GeomRef};
    use reify_ir::ExportFormat;

    use super::{build_acquires_manifold_for, module_routes_batch_difference_to_manifold};

    /// A through-hole cylinder at a fixed offset, written inline so every
    /// pattern over it reads a `GeomRef::Step` target.
    const HOLE: &str = "translate(cylinder(2mm, 12mm), -10mm, 0mm, -6mm)";

    /// `difference(box, union_all(grid, grid))` over inline hole grids.
    fn plate_expr() -> String {
        format!(
            "difference(box(40mm, 40mm, 4mm), union_all(\
             linear_pattern_2d({HOLE}, dir(1, 0, 0), 3, 10mm, dir(0, 1, 0), 3, 10mm), \
             linear_pattern_2d({HOLE}, dir(1, 0, 0), 2, 10mm, dir(0, 1, 0), 2, 10mm)))"
        )
    }

    fn compile(source: &str) -> CompiledModule {
        let module = reify_test_support::bootstrap_parse_and_compile_with_stdlib(source);
        let errors = reify_test_support::errors_only(&module);
        assert!(errors.is_empty(), "the fixture must compile cleanly: {errors:?}\n{source}");
        module
    }

    fn all_ops(module: &CompiledModule) -> impl Iterator<Item = &CompiledGeometryOp> {
        module
            .templates
            .iter()
            .flat_map(|t| t.realizations.iter())
            .flat_map(|r| r.operations.iter())
    }

    /// Precondition for a FALSE case that must fail a clause OTHER than "has
    /// a batch difference": the module really carries one.
    fn assert_has_batch_difference(module: &CompiledModule) {
        assert!(
            all_ops(module).any(|op| matches!(op, CompiledGeometryOp::BatchDifference { .. })),
            "the fixture must carry a BatchDifference for this case to test its clause"
        );
    }

    fn routes_at(path: &str) -> bool {
        let program = crate::parse_and_prepare_program(path, &CfgSet::default())
            .unwrap_or_else(|code| panic!("{path} must compile, got exit {code:?}"));
        module_routes_batch_difference_to_manifold(program.evaluated())
    }

    #[test]
    fn the_perforated_plate_example_routes_to_manifold() {
        let path = format!("{}/../../examples/perforated_plate.ri", env!("CARGO_MANIFEST_DIR"));
        assert!(
            routes_at(&path),
            "examples/perforated_plate.ri is the gate's target shape: one terminal batch \
             difference, no plain boolean, no cross-realization operand, no query"
        );
    }

    #[test]
    fn an_inline_difference_of_a_pattern_routes_to_manifold() {
        let module = compile(&format!(
            "structure def S {{\n    let plate = difference(box(40mm, 40mm, 4mm), \
             linear_pattern({HOLE}, dir(1, 0, 0), 3, 10mm))\n}}\n"
        ));
        assert!(module_routes_batch_difference_to_manifold(&module));
    }

    /// G1: no batch difference, nothing for Manifold to do.
    #[test]
    fn a_module_without_a_batch_difference_does_not_route() {
        let plain = compile(
            "structure def S {\n    let plate = difference(box(40mm, 40mm, 4mm), \
             cylinder(2mm, 12mm))\n}\n",
        );
        assert!(!module_routes_batch_difference_to_manifold(&plain), "a plain difference");

        let pattern_only = compile(&format!(
            "structure def S {{\n    let holes = linear_pattern({HOLE}, dir(1, 0, 0), 3, 10mm)\n}}\n"
        ));
        assert!(
            !all_ops(&pattern_only).any(|op| matches!(op, CompiledGeometryOp::Boolean { .. })),
            "the pattern-only fixture must hold no Boolean, so only G1 refuses it"
        );
        assert!(!module_routes_batch_difference_to_manifold(&pattern_only), "a pattern only");
    }

    /// G2: a plain boolean anywhere in the module would also route to
    /// Manifold once it is in the engine.
    #[test]
    fn a_plain_boolean_anywhere_in_the_module_does_not_route() {
        let separate_union = compile(&format!(
            "structure def S {{\n    let plate = {}\n    let u = union(box(1mm, 1mm, 1mm), \
             translate(box(1mm, 1mm, 1mm), 5mm, 0mm, 0mm))\n}}\n",
            plate_expr()
        ));
        assert_has_batch_difference(&separate_union);
        assert!(
            !module_routes_batch_difference_to_manifold(&separate_union),
            "a separate union() realization"
        );

        let nested_union_tool = compile(&format!(
            "structure def S {{\n    let plate = difference(box(40mm, 40mm, 4mm), \
             union_all(union({HOLE}, translate(cylinder(2mm, 12mm), 0mm, 0mm, -6mm)), \
             translate(cylinder(2mm, 12mm), 10mm, 0mm, -6mm)))\n}}\n"
        ));
        assert_has_batch_difference(&nested_union_tool);
        assert!(
            !module_routes_batch_difference_to_manifold(&nested_union_tool),
            "a union() nested as a batch tool"
        );
    }

    /// G3: the batch result must feed no later op of its realization.
    #[test]
    fn a_batch_difference_that_is_not_its_realizations_last_op_does_not_route() {
        let moved = compile(&format!(
            "structure def S {{\n    let moved = translate({}, 1mm, 0mm, 0mm)\n}}\n",
            plate_expr()
        ));
        let realization = &moved.templates[0].realizations[0];
        assert!(
            realization
                .operations
                .iter()
                .any(|op| matches!(op, CompiledGeometryOp::BatchDifference { .. }))
                && !matches!(
                    realization.operations.last(),
                    Some(CompiledGeometryOp::BatchDifference { .. })
                ),
            "the fixture must carry a non-terminal BatchDifference; ops {:?}",
            realization.operations
        );
        assert!(!module_routes_batch_difference_to_manifold(&moved));
    }

    /// G4: an operand read from another realization could hand a Manifold
    /// handle across realizations.
    ///
    /// These two-template fixtures read a second template that holds
    /// realizations (here `Blank`), so G7 refuses them too. The single-template
    /// cases G4 alone refuses are
    /// `a_sibling_realization_operand_does_not_route`.
    #[test]
    fn a_cross_realization_operand_does_not_route() {
        let blank = "structure def Blank {\n    let body = box(40mm, 40mm, 4mm)\n}\n";
        let plate = format!(
            "let plate = difference(blank.body, linear_pattern({HOLE}, dir(1, 0, 0), 3, 10mm))"
        );
        type Case = (&'static str, String, fn(&GeomRef) -> bool);
        let cases: [Case; 2] = [
            (
                "a sub member as the batch base",
                format!("{blank}structure def S {{\n    sub blank = Blank()\n    {plate}\n}}\n"),
                |r| matches!(r, GeomRef::Sub(_)),
            ),
            (
                "a let-constructed instance member as the batch base",
                format!("{blank}structure def S {{\n    let blank = Blank()\n    {plate}\n}}\n"),
                |r| matches!(r, GeomRef::InstanceMember(_)),
            ),
        ];
        for (case, source, is_cross_realization) in cases {
            let module = compile(&source);
            let base_is_cross_realization = all_ops(&module).any(|op| {
                matches!(op, CompiledGeometryOp::BatchDifference { base, .. }
                    if is_cross_realization(base))
            });
            assert!(
                base_is_cross_realization,
                "{case}: the batch base must be that GeomRef"
            );
            assert!(
                !module_routes_batch_difference_to_manifold(&module),
                "{case}"
            );
        }
    }

    /// G4 in isolation: within one template, a geometry let that another op
    /// reads lowers to `GeomRef::Sub(<let name>)` (task #4668's sibling
    /// realization ref). Each fixture has one template, no sub, no plain
    /// Boolean, a terminal batch op and no expression read, so G1, G2, G3,
    /// G5, G6 and G7 all pass and only G4 refuses it.
    #[test]
    fn a_sibling_realization_operand_does_not_route() {
        let cases: [(&str, String); 2] = [
            (
                "a Transform over the batch realization",
                format!(
                    "structure def S {{\n    let plate = difference(box(40mm, 40mm, 4mm), \
                     linear_pattern({HOLE}, dir(1, 0, 0), 3, 10mm))\n    \
                     let moved = translate(plate, 100mm, 0mm, 0mm)\n}}\n"
                ),
            ),
            (
                "a batch tool pattern over a sibling let",
                format!(
                    "structure def S {{\n    let hole = {HOLE}\n    \
                     let plate = difference(box(40mm, 40mm, 4mm), \
                     linear_pattern(hole, dir(1, 0, 0), 3, 10mm))\n}}\n"
                ),
            ),
        ];
        for (case, source) in cases {
            let module = compile(&source);
            assert_has_batch_difference(&module);
            assert!(
                all_ops(&module).any(|op| match op {
                    CompiledGeometryOp::Transform { target, .. }
                    | CompiledGeometryOp::Pattern { target, .. } =>
                        matches!(target, GeomRef::Sub(_)),
                    _ => false,
                }),
                "{case}: some op operand must be a GeomRef::Sub; ops {:?}",
                all_ops(&module).collect::<Vec<_>>()
            );
            assert!(
                super::batch_body_is_the_only_export(&module, &HashSet::from(["S"])),
                "{case}: G6 and G7 must pass, so only G4 can refuse it"
            );
            assert!(
                !module_routes_batch_difference_to_manifold(&module),
                "{case}: G4 refuses it"
            );
        }
    }

    /// G5: a value cell or constraint that queries the batch realization would
    /// resolve its Manifold handle through the default (OCCT) kernel.
    #[test]
    fn a_query_over_the_batch_realization_does_not_route() {
        let value_cell = compile(&format!(
            "structure def S {{\n    let plate = {}\n    let v = volume(plate)\n}}\n",
            plate_expr()
        ));
        assert_has_batch_difference(&value_cell);
        assert!(
            !module_routes_batch_difference_to_manifold(&value_cell),
            "a value cell reading volume(plate)"
        );

        let constraint = compile(&format!(
            "structure def S {{\n    let plate = {}\n    constraint volume(plate) > 1mm^3\n}}\n",
            plate_expr()
        ));
        assert_has_batch_difference(&constraint);
        assert!(
            !module_routes_batch_difference_to_manifold(&constraint),
            "a constraint over volume(plate)"
        );
    }

    /// G5 over two roots beyond value cells and constraint bodies: an
    /// objective term, and a constraint's argument bindings, where a geometric
    /// `Conforms(actual: plate)` binds the geometry. Each
    /// refused module differs from a routed control only by that read.
    #[test]
    fn a_read_in_an_objective_or_a_constraint_binding_does_not_route() {
        let plate = plate_expr();
        let objective = |line: &str| {
            compile(&format!(
                "structure def S {{\n    let plate = {plate}\n{line}}}\n"
            ))
        };
        assert!(
            module_routes_batch_difference_to_manifold(&objective("")),
            "control: the bare plate routes"
        );
        let minimized = objective("    minimize volume(plate)\n");
        assert_has_batch_difference(&minimized);
        assert!(
            !module_routes_batch_difference_to_manifold(&minimized),
            "an objective term over volume(plate)"
        );

        let conforms = |actual: &str| {
            compile(&format!(
                "structure def S {{\n    let plate = {plate}\n    param tol : Flatness = \
                 Flatness(tolerance_value: 0.1mm, feature: box(1mm, 1mm, 1mm))\n    \
                 constraint Conforms(tolerance: tol, measured_deviation: 0mm, \
                 feature_departure: 0mm{actual})\n}}\n"
            ))
        };
        assert!(
            module_routes_batch_difference_to_manifold(&conforms("")),
            "control: a scalar Conforms with no `actual` binding routes"
        );
        let geometric = conforms(", actual: plate");
        assert_has_batch_difference(&geometric);
        assert!(
            !module_routes_batch_difference_to_manifold(&geometric),
            "a Conforms binding `actual: plate`"
        );
    }

    /// `structure def Plate { let plate = <plate_expr> }`, the batch-holding
    /// template the G6/G7 cases compose.
    fn plate_template() -> String {
        format!(
            "structure def Plate {{\n    let plate = {}\n}}\n",
            plate_expr()
        )
    }

    /// An OCCT-only geometry template, unrelated to the plate.
    const PEG: &str = "structure def Peg {\n    let peg = cylinder(3mm, 10mm)\n}\n";

    /// A pose 100 mm along +x, so the instance needs a real placement.
    const POSE: &str = "at transform3(orient_identity(), vec3(100mm, 0mm, 0mm))";

    /// G6: export places each sub instance's body with ApplyTransform, and
    /// compounds several of them, on the body's own kernel; Manifold supports
    /// neither. Every instance of a batch-holding template is refused, the
    /// lone identity sub included (by design: the gate cannot see poses).
    #[test]
    fn a_batch_template_instanced_as_a_sub_does_not_route() {
        let cases = [
            (
                "a posed two-instance assembly",
                format!("    sub a = Plate()\n    sub b = Plate() {POSE}\n"),
            ),
            (
                "two identity subs",
                "    sub a = Plate()\n    sub b = Plate()\n".to_string(),
            ),
            ("one posed sub", format!("    sub a = Plate() {POSE}\n")),
            ("one identity sub", "    sub a = Plate()\n".to_string()),
        ];
        for (case, subs) in cases {
            let module = compile(&format!(
                "{}structure def Assy {{\n{subs}}}\n",
                plate_template()
            ));
            assert_has_batch_difference(&module);
            assert!(
                !module_routes_batch_difference_to_manifold(&module),
                "{case}"
            );
        }
    }

    /// G7: export compounds every root template's final body on one owning
    /// kernel; Manifold cannot make a compound, and bodies of two kernels
    /// cannot form one.
    #[test]
    fn a_second_geometry_bearing_template_does_not_route() {
        let second_plate = format!(
            "structure def OtherPlate {{\n    let plate = {}\n}}\n",
            plate_expr()
        );
        let posed_peg_sub = format!(
            "{PEG}structure def Plate {{\n    sub peg = Peg() {POSE}\n    let plate = {}\n}}\n",
            plate_expr()
        );
        let cases = [
            (
                "an unrelated Peg root beside the plate",
                format!("{}{PEG}", plate_template()),
            ),
            (
                "two root templates, each with a batch plate",
                format!("{}{second_plate}", plate_template()),
            ),
            ("the plate holding a posed Peg sub", posed_peg_sub),
        ];
        for (case, source) in cases {
            let module = compile(&source);
            assert_has_batch_difference(&module);
            assert!(
                !module_routes_batch_difference_to_manifold(&module),
                "{case}"
            );
        }
    }

    /// A geometry-free sub (a parameter holder) adds no body to the export,
    /// so G6/G7 must not refuse it.
    #[test]
    fn a_geometry_free_sub_still_routes() {
        let module = compile(&format!(
            "structure def Spec {{\n    param pitch : Length = 10mm\n}}\n\
             structure def Plate {{\n    sub spec = Spec()\n    let plate = \
             difference(box(40mm, 40mm, 4mm), linear_pattern({HOLE}, dir(1, 0, 0), 3, \
             spec.pitch))\n}}\n"
        ));
        assert_has_batch_difference(&module);
        assert!(
            module_routes_batch_difference_to_manifold(&module),
            "a geometry-free parameter sub read as the pattern spacing"
        );
    }

    /// Every `ExportFormat`, once each: `all_spellings` reaches every format
    /// (reify-ir's `every_export_format_is_reachable_by_some_spelling`).
    fn every_export_format() -> Vec<ExportFormat> {
        let mut formats = Vec::new();
        for format in ExportFormat::all_spellings().filter_map(ExportFormat::from_spelling) {
            if !formats.contains(&format) {
                formats.push(format);
            }
        }
        formats
    }

    /// The format half of the acquire is checked against the kernel it names:
    /// `manifold_exports(f)` holds exactly when `ManifoldKernel::export` writes
    /// `f` for a valid body. Manifold gaining or losing a format reds here.
    #[test]
    fn manifold_exports_names_exactly_the_formats_the_manifold_kernel_writes() {
        use reify_ir::{GeometryKernel, MeshIngest};
        let mut kernel = reify_kernel_manifold::kernel::ManifoldKernel::new();
        let cube = kernel
            .ingest_mesh(&reify_test_support::validated(
                reify_test_support::mesh_fixtures::unit_cube_mesh(),
            ))
            .expect("the unit cube is a valid manifold")
            .id;
        let formats = every_export_format();
        assert!(
            formats.contains(&ExportFormat::Obj),
            "the walk must reach OBJ"
        );
        for format in formats {
            let written = kernel.export(cube, format, &mut Vec::new()).is_ok();
            assert_eq!(
                super::manifold_exports(format),
                written,
                "{format:?}: manifold_exports must match whether ManifoldKernel::export \
                 writes it"
            );
        }
    }

    /// A routed module acquires Manifold for STL and 3MF only: OBJ and STEP
    /// keep main's route. A module the gate refuses acquires for no format.
    #[test]
    fn a_routed_module_acquires_manifold_only_for_a_format_manifold_exports() {
        let routed = compile(&plate_template());
        assert!(
            module_routes_batch_difference_to_manifold(&routed),
            "precondition"
        );
        for (format, expected) in [
            (ExportFormat::Stl, true),
            (ExportFormat::ThreeMF, true),
            (ExportFormat::Obj, false),
            (ExportFormat::Step, false),
        ] {
            assert_eq!(
                build_acquires_manifold_for(format, &routed),
                expected,
                "{format:?}"
            );
        }

        let refused = compile(&format!("{}{PEG}", plate_template()));
        assert!(
            !module_routes_batch_difference_to_manifold(&refused),
            "precondition"
        );
        for format in every_export_format() {
            assert!(!build_acquires_manifold_for(format, &refused), "{format:?}");
        }
    }
}
