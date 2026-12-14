//! Eval readiness: whether a compiled module's evaluation graph may be handed
//! to the engine at all.
//!
//! The engine asserts, in debug builds, that every value cell in the graph has
//! a `cell_type` with a runtime `Value` counterpart
//! (`assert_value_cell_types_representable`); in release the assertion is
//! elided and eval instead yields a confusing `TypeKindMismatch`/`Undef`.
//! [`first_unrepresentable_cell`] answers that question before eval, so a
//! caller can skip `Engine::eval`/`check` and say why instead of crashing.
//!
//! The cells it finds are typed by a generic type parameter that no
//! substitution reached: a declared-only generic structure, an explicit
//! generic instantiation, or a failed `auto:` resolution over a body that uses
//! the parameter. The root cause is task #6851's; generic-instantiation task
//! #9361 rewrites or deletes this predicate.
//!
//! Reporting is the caller's: this module only names the offending cell.

use reify_compiler::CompiledModule;
use reify_core::{Type, ValueCellId};

use crate::def_env::DefEnv;
use crate::graph::{EvaluationGraph, cell_contributions};
use crate::is_representable_cell_type;

/// A value cell in a module's evaluation graph whose type has no runtime
/// `Value`, so the engine must not evaluate that graph.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct UnrepresentableCell {
    /// The cell's id in the evaluation graph.
    pub id: ValueCellId,
    /// The cell's type, which [`is_representable_cell_type`] rejects.
    pub cell_type: Type,
}

/// `Some(cell)` when the evaluation graph the engine would build for
/// `compiled` carries a value cell whose type has no runtime `Value`
/// counterpart; `None` when that graph is safe to evaluate. `None` is the
/// only answer that permits `Engine::eval`/`check` on `compiled`.
///
/// "First" is first in `EvaluationGraph::value_cells`' iteration order, which
/// is hash order, not source order: a module with several such cells reports
/// an arbitrary one of them.
///
/// The question is asked of the GRAPH, through the engine's own
/// `EvaluationGraph::from_env` and its own [`is_representable_cell_type`], so
/// there is no second notion of "unrepresentable" to drift. Neither cheaper
/// proxy is equivalent:
///
/// - Compile diagnostics are not. A failed `auto:` resolution that leaves the
///   type parameter unused creates no such cell and evaluates safely, while a
///   declared-only generic or an explicit instantiation compiles clean and
///   still carries one.
/// - A scan of `compiled.templates` is not. A successful instantiation leaves
///   the generic template carrying its `TypeParam` cell, and only the
///   monomorph's same-id cell, written later into the graph, makes it safe:
///   the last writer wins.
///
/// The tests in this module pin each of those cases.
///
/// # Cost
///
/// Two stages, because building the graph is not free. Stage 1 is an
/// allocation-free scan of the cell types `from_env` folds into the graph
/// (`cell_contributions::contributed_cell_types`): when all of them are
/// representable, so is every graph cell, and the answer is `None`. Stage 1
/// may only prove ABSENCE. A contributed cell can be unrepresentable while the
/// graph is safe (the successful-instantiation case), so when stage 1 finds a
/// candidate, stage 2 builds the graph with `from_env` and asks it exactly.
pub fn first_unrepresentable_cell(compiled: &CompiledModule) -> Option<UnrepresentableCell> {
    if stage_one_proves_absence(compiled) {
        return None;
    }
    EvaluationGraph::from_env(engine_env(compiled))
        .value_cells
        .iter()
        .find(|(_, node)| !is_representable_cell_type(&node.cell_type))
        .map(|(id, node)| UnrepresentableCell {
            id: id.clone(),
            cell_type: node.cell_type.clone(),
        })
}

/// Stage 1 of [`first_unrepresentable_cell`]: `true` only when every cell
/// type `from_env` would insert into the graph is representable.
fn stage_one_proves_absence(compiled: &CompiledModule) -> bool {
    cell_contributions::contributed_cell_types(engine_env(compiled)).all(is_representable_cell_type)
}

/// The definition environment the engine builds `compiled`'s graph in: its own
/// templates over the stdlib.
fn engine_env(compiled: &CompiledModule) -> DefEnv<'_> {
    DefEnv::of_module(compiled, reify_compiler::stdlib_loader::load_stdlib())
}

#[cfg(test)]
mod tests {
    use reify_compiler::CompiledModule;
    use reify_constraints::SimpleConstraintChecker;
    use reify_core::{DiagnosticCode, ModulePath, Severity, Type, ValueCellId};

    use super::{UnrepresentableCell, first_unrepresentable_cell, stage_one_proves_absence};

    /// PRD B8's evidence fixture: a generic structure that is declared and
    /// never instantiated. Its `module` header names it, so it compiles under
    /// [`PRD_FIXTURE_MODULE`].
    const PRD_FIXTURE_SRC: &str =
        include_str!("../../../tests/prd-gate/fixtures/tooling_fe_unrepresentable_generic.ri");
    const PRD_FIXTURE_MODULE: &str = "tooling_fe_unrepresentable_generic";

    /// A failed `auto:` resolution over a body that USES `T`. One candidate,
    /// and a constraint over a literal-default param that the real checker
    /// finds violated, so resolution fails and `seal` keeps `TypeParam("T")`.
    const AUTO_FAIL_USES_T_SRC: &str = r#"trait Seal {}
structure def GasketSeal : Seal { param d : Real = 2.0 }
structure def Bearing<T: Seal> {
    param bore : Real = 1.0
    param seal : T
    constraint bore > 10.0
}
structure def Assembly { sub b = Bearing<auto: Seal>() }
"#;

    /// A failed `auto:` resolution that leaves `T` UNUSED in the target body:
    /// a constant constraint violates both candidates, but no cell is typed `T`.
    const AUTO_FAIL_T_UNUSED_SRC: &str = r#"trait Seal {}
structure def GasketSeal : Seal { param d : Real = 2.0 }
structure def OringSeal : Seal { param d : Real = 3.0 }
structure def Bearing<T: Seal> {
    param bore : Real = 1.0
    constraint 0 > 1
}
structure def Assembly { sub b = Bearing<auto: Seal>() }
"#;

    /// [`AUTO_FAIL_USES_T_SRC`] with `param seal : T` moved inside a guarded
    /// `where` group.
    const GUARDED_AUTO_FAIL_USES_T_SRC: &str = r#"trait Seal {}
structure def GasketSeal : Seal { param d : Real = 2.0 }
structure def Bearing<T: Seal> {
    param bore : Real = 1.0
    where bore > 0.5 {
        param seal : T
    }
    constraint bore > 10.0
}
structure def Assembly { sub b = Bearing<auto: Seal>() }
"#;

    /// A SUCCESSFUL `auto:` resolution: the monomorph substitutes `T`.
    const AUTO_SUCCESS_SRC: &str = r#"trait Seal {}
structure def GasketSeal : Seal { param d : Real = 2.0 }
structure def Bearing<T: Seal> {
    param bore : Real = 1.0
    param seal : T
    constraint bore > 0.1
}
structure def Assembly { sub b = Bearing<auto: Seal>() }
"#;

    /// An EXPLICIT generic instantiation, `Bearing<GasketSeal>()`.
    const EXPLICIT_INSTANTIATION_SRC: &str = r#"trait Seal {}
structure def GasketSeal : Seal { param d : Real = 2.0 }
structure def Bearing<T: Seal> {
    param bore : Real = 1.0
    param seal : T
}
structure def Assembly { sub b = Bearing<GasketSeal>() }
"#;

    /// Compile `src` the way the language server does: stdlib prelude and the
    /// real constraint checker.
    fn compile_as(src: &str, module: &str) -> CompiledModule {
        let parsed = reify_compiler::parse_with_stdlib(src, ModulePath::single(module));
        assert!(
            parsed.errors.is_empty(),
            "every source here is ordinary `.ri` and must parse; parse errors: {:#?}",
            parsed.errors
        );
        reify_compiler::compile_with_stdlib_checked(&parsed, &SimpleConstraintChecker)
    }

    fn compile(src: &str) -> CompiledModule {
        compile_as(src, "test")
    }

    fn compile_prd_fixture() -> CompiledModule {
        compile_as(PRD_FIXTURE_SRC, PRD_FIXTURE_MODULE)
    }

    fn error_diagnostics(compiled: &CompiledModule) -> Vec<&reify_core::Diagnostic> {
        compiled
            .diagnostics
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .collect()
    }

    fn assert_no_errors(compiled: &CompiledModule, what: &str) {
        let errors = error_diagnostics(compiled);
        assert!(
            errors.is_empty(),
            "anti-vacuity: {what} must compile with ZERO Error-severity \
             diagnostics, so the predicate's answer does not ride on a compile \
             error. errors: {errors:#?}"
        );
    }

    fn assert_auto_resolution_failed(compiled: &CompiledModule, what: &str) {
        assert!(
            compiled
                .diagnostics
                .iter()
                .any(|d| d.severity == Severity::Error
                    && d.code == Some(DiagnosticCode::AutoTypeParamNoCandidate)),
            "anti-vacuity: the real checker must fail `auto:` resolution on \
             {what} with an Error-severity AutoTypeParamNoCandidate; that \
             failed resolution is the premise of the case. diagnostics: {:#?}",
            compiled.diagnostics
        );
    }

    fn bearing_seal() -> UnrepresentableCell {
        UnrepresentableCell {
            id: ValueCellId::new("Bearing", "seal"),
            cell_type: Type::TypeParam("T".into()),
        }
    }

    /// PRD B8: the declared-only generic fixture compiles clean, and the
    /// predicate names its one `T`-typed cell.
    #[test]
    fn b8_declared_generic_prd_fixture_names_bearing_seal() {
        let compiled = compile_prd_fixture();
        assert_no_errors(&compiled, "the PRD fixture");
        assert_eq!(
            first_unrepresentable_cell(&compiled),
            Some(bearing_seal()),
            "the declared-only generic's `Bearing.seal : TypeParam(\"T\")` \
             reaches the graph. The fixture's graph has exactly ONE \
             unrepresentable cell, so this equality is independent of \
             `value_cells`' hash iteration order"
        );
    }

    /// The predicate asks the GRAPH the engine would build, not the compile
    /// diagnostics and not the templates.
    ///
    /// A diagnostic-code proxy (`AutoTypeParam*`) is wrong in both directions,
    /// and a flat template scan over-fires on every successful generic
    /// instantiation; the cases below are the measured proof. They compile
    /// real sources rather than hand-building `CompiledModule`s, because the
    /// property under test is a fact about the graph the COMPILER produces.
    #[test]
    fn first_unrepresentable_cell_tracks_the_graph_not_the_diagnostic_codes() {
        fn fires(compiled: &CompiledModule) -> bool {
            first_unrepresentable_cell(compiled).is_some()
        }

        // (1) POSITIVE: the hazard itself. A failed `auto:` resolution over a
        // body that USES `T` leaves `Bearing.seal : TypeParam("T")` in the
        // graph, which is exactly what `assert_value_cell_types_representable`
        // panics on.
        let auto_fail = compile(AUTO_FAIL_USES_T_SRC);
        assert_auto_resolution_failed(&auto_fail, "AUTO_FAIL_USES_T_SRC");
        assert!(
            fires(&auto_fail),
            "a failed `auto:` resolution over a body that uses `T` leaves an \
             unrepresentable cell in the graph; the predicate MUST fire, or the \
             engine panics (task #6851)"
        );

        // (2) NEGATIVE: the diagnostic-code proxy's OVER-fire. Same failed
        // `auto:` resolution, but `T` is unused in the target body, so no
        // unrepresentable cell is ever created and eval is provably safe. An
        // `AutoTypeParam*` code match fires here and would blank every eval
        // diagnostic for the whole document; the graph-level predicate does not.
        let t_unused = compile(AUTO_FAIL_T_UNUSED_SRC);
        assert_auto_resolution_failed(&t_unused, "AUTO_FAIL_T_UNUSED_SRC");
        assert!(
            !fires(&t_unused),
            "a failed `auto:` resolution that leaves `T` UNUSED puts no \
             unrepresentable cell in the graph and eval is safe; the predicate \
             must NOT fire"
        );

        // (3) NEGATIVE: an Error-severity compile diagnostic that leaves the
        // graph representable. A blanket `any(severity == Error)` gate fires
        // here; eval readiness is a graph question, not an error count.
        let unresolved = compile("structure S { param x : Real = nope }\n");
        assert!(
            !error_diagnostics(&unresolved).is_empty(),
            "anti-vacuity: `= nope` must still be an Error-severity compile \
             diagnostic, or this case no longer tests an error that leaves the \
             graph representable. diagnostics: {:#?}",
            unresolved.diagnostics
        );
        assert!(
            !fires(&unresolved),
            "an UnresolvedName compile error leaves the graph representable; \
             the predicate must not drift into a blanket error gate"
        );

        // (4) NEGATIVE: the template-scan formulation, rejected. A SUCCESSFUL
        // `auto:` resolution leaves the generic `Bearing` template in
        // `compiled.templates` still carrying `Bearing.seal : TypeParam("T")`;
        // only the monomorph's same-id cell, written later into
        // `graph.value_cells`, makes it safe. A flat scan of
        // `compiled.templates` fires here; the graph-level predicate does not.
        //
        // This case doubles as the pin for the STAGE-1 FAST PATH. That stage
        // scans every contributed cell type, the surviving generic template's
        // included, and is sound only as an ABSENCE proof. This source is
        // exactly the shape where it finds a candidate and the graph is
        // nevertheless safe, so an edit that let stage 1 answer `Some` on its
        // own (rather than falling through to the exact `from_env` walk) goes
        // RED right here.
        assert!(
            !fires(&compile(AUTO_SUCCESS_SRC)),
            "a SUCCESSFUL `auto:` resolution is safe even though the surviving \
             generic template still carries a TypeParam cell: the monomorph \
             overwrites it at the same ValueCellId when the graph is built"
        );

        // (5) POSITIVE: case (1)'s hazard with the `param seal : T` member
        // inside a GUARDED group, which is where an absence proof scanning only
        // `TopologyTemplate::value_cells` was UNSOUND. A guarded member never
        // appears in `value_cells`, yet `from_env` inserts it into
        // `graph.value_cells` all the same. Measured before stage 1 scanned
        // the guarded arm: it found every scanned cell representable and
        // short-circuited to `None`, while the graph carried
        // `Bearing.seal : TypeParam("T")` and the engine panicked in
        // `assert_value_cell_types_representable`. So this case is not a
        // variant spelling of (1): it is the arm (1) cannot reach.
        let guarded = compile(GUARDED_AUTO_FAIL_USES_T_SRC);
        assert_auto_resolution_failed(&guarded, "GUARDED_AUTO_FAIL_USES_T_SRC");
        let bearing = guarded
            .templates
            .iter()
            .find(|t| t.name == "Bearing")
            .expect("the generic `Bearing` template survives compilation");
        assert!(
            !bearing.value_cells.iter().any(|c| c.id.member == "seal")
                && bearing
                    .guarded_member_decls()
                    .any(|c| c.id.member == "seal"),
            "anti-vacuity: `seal` must live only in a guarded group, or this \
             case collapses into (1)"
        );
        assert!(
            fires(&guarded),
            "a failed `auto:` resolution leaves an unrepresentable cell in the \
             graph whether `param seal : T` is plain or GUARDED; the predicate \
             MUST fire on both"
        );

        // (6)-(7) POSITIVE, and COMPILE-CLEAN: the two shapes with no `auto:`
        // clause anywhere. Every other firing case here also carries an
        // `AutoTypeParamNoCandidate` error, so without these two the family
        // would stay green under a narrowing of the predicate back toward an
        // `auto:`-specific test.
        //
        // (6), the declared-only generic, is
        // `b8_declared_generic_prd_fixture_names_bearing_seal`, which also
        // names the cell.
        let explicit = compile(EXPLICIT_INSTANTIATION_SRC);
        assert_no_errors(
            &explicit,
            "the explicit `Bearing<GasketSeal>()` instantiation",
        );
        assert!(
            fires(&explicit),
            "an EXPLICIT `Bearing<GasketSeal>()` instantiation leaves its \
             TypeParam cells unsubstituted just as a failed `auto:` resolution \
             does, and compiles clean; the predicate MUST fire"
        );
    }

    /// Pin stage 1 from both sides.
    ///
    /// Its soundness (every graph cell's type is scanned) is owned by the
    /// replay oracle over `contributed_cells`, whose type set stage 1 scans.
    /// What stays here: stage 1 declines on both unsubstituted-`TypeParam`
    /// arms so stage 2 runs and names the offender, and it DOES prove absence
    /// on healthy modules. A stage 1 that always declined would be sound but
    /// would put the full `from_env` walk on every call.
    #[test]
    fn stage_one_proves_absence_only_where_the_graph_is_safe() {
        let healthy = [
            (
                "plain sub",
                r#"structure def Inner { param x : Real = 1.0 }
structure Outer { sub i = Inner() }
"#,
            ),
            (
                "guarded group, both branches",
                r#"enum Shape { Round, Square }
enum Finish { Raw, Coated }
structure Fitting {
    let shape = Shape.Round
    param size : Real = 10.0
    where shape == Shape.Round {
        param ribs : Int = 3
    } else {
        param finish : Finish = Finish.Raw
    }
}
"#,
            ),
        ];
        for (shape, src) in healthy {
            let compiled = compile(src);
            assert!(
                stage_one_proves_absence(&compiled),
                "stage 1 must prove absence on a healthy {shape} module, or \
                 every call pays for the stage-2 `from_env` walk"
            );
            assert_eq!(
                first_unrepresentable_cell(&compiled),
                None,
                "a healthy {shape} module is ready to evaluate"
            );
        }

        assert!(
            !stage_one_proves_absence(&compile(AUTO_FAIL_USES_T_SRC)),
            "stage 1 must decline when a plain sub's instance cell keeps \
             `TypeParam(\"T\")`, or the engine panics on it (task #6851)"
        );

        let guarded = compile(GUARDED_AUTO_FAIL_USES_T_SRC);
        assert!(
            !stage_one_proves_absence(&guarded),
            "stage 1 must decline when a GUARDED member keeps \
             `TypeParam(\"T\")`; proving absence here short-circuits to `None` \
             and the engine panics"
        );
        assert_eq!(
            first_unrepresentable_cell(&guarded),
            Some(bearing_seal()),
            "stage 2 must then name the offender. The source's graph has \
             exactly ONE unrepresentable cell, so this equality is independent \
             of `value_cells`' hash iteration order"
        );
    }
}
