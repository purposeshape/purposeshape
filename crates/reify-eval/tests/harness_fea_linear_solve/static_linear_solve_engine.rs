//! The elastic-static linear solve through the engine: which tier a `.ri`
//! solve takes and says it took, the multigrid tier's phases and its agreement
//! with the direct one (PRD BT14, BT15), its Warning about a cap the direct
//! tier never read, the engine's own policy, the coded Errors of a solve that stops, the
//! one factor its load cases share, the factor it keeps across an edit of the
//! model (PRD BT32-BT34), and the replay of its Info from the persistent
//! cache.

use std::sync::{Arc, Mutex};

use reify_core::{Diagnostic, DiagnosticCode, Severity, ValueCellId};
use reify_eval::cache::NodeId;
use reify_eval::warm_pool::WarmPoolEvent;
use reify_eval::{Engine, EvalResult, SolverProgressSink, SolverProgressUpdate};
use reify_ir::Value;
use reify_solver_elastic::linear_solve::{AmgParams, SolvePolicy};
use reify_solver_elastic::linear_solve::fault_injection::{FaultProbe, ReservationSite};
use reify_test_support::{check_faithful, make_simple_engine};

const IMPORTS: &str = "\
import std.fea.multi_case
import std.materials.fea
import std.si_units
import std.solver.elastic
";

/// A box clamped at one end and loaded at the other, solved as `<name>.result`.
#[derive(Clone, Copy)]
struct Model<'a> {
    name: &'a str,
    /// Length, width, height.
    dims: &'a str,
    force: &'a str,
    material: &'a str,
    options: &'a str,
}

/// The 1 m steel cantilever.
const CANTILEVER: Model = Model {
    name: "Cantilever",
    dims: "1000mm, 100mm, 100mm",
    force: "1000N",
    material: "Steel_AISI_1045()",
    options: "ElasticOptions()",
};
const CANTILEVER_DOFS: &str = "2562 DOFs";

/// A thin plate, kept off the shell route.
const PLATE: Model = Model {
    name: "Plate",
    dims: "800mm, 500mm, 12mm",
    options: "ElasticOptions(shell_force: ShellForce.Off)",
    ..CANTILEVER
};
const PLATE_DOFS: &str = "5082 DOFs";

/// One module holding every one of `models`.
fn scene(models: &[Model]) -> String {
    let structures = models.iter().map(|model| {
        let Model {
            name,
            dims,
            force,
            material,
            options,
        } = model;
        format!(
            r#"
structure {name} {{
    let body = box({dims})
    let tip_load = PointLoad(point: vertex(body, "tip"), force: {force})
    let mount = FixedSupport(target: face(body, "root"))
    let result = solve_elastic_static(
        {material}, {dims}, [tip_load], [mount], {options}
    )
}}
"#
        )
    });
    std::iter::once(IMPORTS.to_string())
        .chain(structures)
        .collect()
}

/// The 1 m steel cantilever solved under `options`.
fn cantilever(options: &str) -> String {
    scene(&[Model {
        options,
        ..CANTILEVER
    }])
}

fn engine() -> Engine {
    let mut engine = make_simple_engine();
    reify_eval::compute_targets::register_compute_fns(&mut engine);
    engine
}

fn checked(source: &str) -> check_faithful::FaithfulCheck {
    let check = check_faithful::check_source_as("linear_solve_scene", source);
    assert!(check.errors().is_empty(), "{:?}", check.errors());
    check
}

/// `<structure>.result`, when the evaluated scene has one.
fn result_of(eval: &EvalResult, structure: &str) -> Option<Value> {
    eval.values
        .get(&ValueCellId::new(structure, "result"))
        .cloned()
}

/// `source` evaluated on `engine`: its diagnostics, and `Cantilever.result`
/// when the scene has one.
fn eval(engine: &mut Engine, source: &str) -> (Vec<Diagnostic>, Option<Value>) {
    let eval = engine.eval(checked(source).entry());
    let result = result_of(&eval, "Cantilever");
    (eval.diagnostics, result)
}

fn strategy_infos(diagnostics: &[Diagnostic]) -> Vec<&str> {
    diagnostics
        .iter()
        .filter(|d| d.code == Some(DiagnosticCode::FeaLinearSolveStrategy))
        .map(|d| {
            assert_eq!(d.severity, Severity::Info, "{d:?}");
            d.message.as_str()
        })
        .collect()
}

fn assert_no_error(diagnostics: &[Diagnostic]) {
    assert!(
        diagnostics.iter().all(|d| d.severity != Severity::Error),
        "{diagnostics:#?}"
    );
}

/// The Error carrying `code`; the scene's result cell must hold no solve.
fn failure(
    (diagnostics, result): (Vec<Diagnostic>, Option<Value>),
    code: DiagnosticCode,
) -> String {
    assert!(
        !matches!(result, Some(Value::StructureInstance(_))),
        "a failed solve must leave no ElasticResult, got {result:?}"
    );
    assert_eq!(strategy_infos(&diagnostics), Vec::<&str>::new());
    diagnostics
        .iter()
        .find(|d| d.code == Some(code))
        .unwrap_or_else(|| panic!("expected a {code:?} Error, got {diagnostics:#?}"))
        .message
        .clone()
}

/// Every whole number in `text`, as the byte counts of a message.
fn numbers(text: &str) -> Vec<u64> {
    text.split(|c: char| !c.is_ascii_digit())
        .filter_map(|digits| digits.parse().ok())
        .collect()
}

/// The whole number before `unit` in a strategy Info.
fn figure_before(info: &str, unit: &str) -> u64 {
    info.split_once(unit)
        .and_then(|(before, _)| numbers(before).pop())
        .unwrap_or_else(|| panic!("no `<n>{unit}` in `{info}`"))
}

/// How many diagnostics say a param had no effect.
fn not_applicable_count(diagnostics: &[Diagnostic]) -> usize {
    diagnostics
        .iter()
        .filter(|d| d.code == Some(DiagnosticCode::ParamNotApplicable))
        .count()
}

#[test]
fn a_dims_solve_reports_exactly_one_strategy() {
    let (diagnostics, result) = eval(&mut engine(), &cantilever("ElasticOptions()"));
    assert_no_error(&diagnostics);
    assert!(matches!(result, Some(Value::StructureInstance(_))));
    let infos = strategy_infos(&diagnostics);
    assert_eq!(infos.len(), 1, "{diagnostics:#?}");
    for needle in ["direct", "2562 DOFs", "2 GiB"] {
        assert!(infos[0].contains(needle), "{needle}: {}", infos[0]);
    }
}

/// An adaptive call solves several meshes, and its cap Warning speaks for the
/// one it reports: once when that solve was direct, never when it iterated.
#[test]
fn an_adaptive_call_judges_its_cap_warning_on_the_solve_it_reports() {
    let source = cantilever(
        "ElasticOptions(adaptive: true, target_accuracy: 0.000001, \
         max_refinement_iterations: 1, max_iter: 5000)",
    );

    let (diagnostics, _) = eval(&mut engine(), &source);
    assert_no_error(&diagnostics);
    let infos = strategy_infos(&diagnostics);
    let [seed, _, refined] = infos.as_slice() else {
        panic!("expected 3 solved meshes, got {infos:?}");
    };
    assert!(refined.contains("linear solve: direct"), "{refined}");
    assert!(
        figure_before(refined, " DOFs") > figure_before(seed, " DOFs"),
        "premise: the reported mesh is refined: {infos:?}"
    );
    assert_eq!(not_applicable_count(&diagnostics), 1, "{diagnostics:#?}");

    let seed_only = (figure_before(seed, " bytes") + figure_before(refined, " bytes")) / 2;
    let mut engine = engine().with_solve_policy(SolvePolicy {
        auto_direct_budget: seed_only,
        ..SolvePolicy::default()
    });
    let (diagnostics, _) = eval(&mut engine, &source);
    assert_no_error(&diagnostics);
    let infos = strategy_infos(&diagnostics);
    let [seed, _, refined] = infos.as_slice() else {
        panic!("expected 3 solved meshes, got {infos:?}");
    };
    assert!(seed.contains("linear solve: direct"), "{seed}");
    assert!(refined.contains("-pcg"), "{refined}");
    assert_eq!(not_applicable_count(&diagnostics), 0, "{diagnostics:#?}");
}

#[test]
fn a_direct_request_over_the_engines_ceiling_fails_naming_both_byte_counts() {
    let mut engine = engine().with_solve_policy(SolvePolicy {
        direct_ceiling: 1,
        ..SolvePolicy::default()
    });
    let message = failure(
        eval(
            &mut engine,
            &cantilever("ElasticOptions(linear_solver: LinearSolver.Direct)"),
        ),
        DiagnosticCode::FeaDirectFactorTooLarge,
    );
    let counts = numbers(&message);
    assert!(counts.contains(&1), "the ceiling: {message}");
    // A 2562-DOF factor stores at least its diagonal.
    assert!(
        counts.iter().any(|&n| n > 2562 * 8),
        "the predicted bytes: {message}"
    );
}

#[test]
fn an_unreservable_factor_is_an_out_of_memory_error() {
    let probe = FaultProbe::new();
    probe.fail_reservation(ReservationSite::FactorValues);
    let _installed = probe.install();
    let message = failure(
        eval(&mut engine(), &cantilever("ElasticOptions()")),
        DiagnosticCode::FeaSolverOutOfMemory,
    );
    let requested = probe.reservations()[0].bytes;
    assert!(message.contains("Factor"), "{message}");
    assert!(numbers(&message).contains(&requested), "{message}");
}

#[test]
fn a_load_cases_own_options_pick_its_tier() {
    let source = format!(
        r#"{IMPORTS}
structure def TwoTiers {{
    let auto_case = LoadCase(
        name:     "auto",
        loads:    [PointLoad(point: vertex(body, "tip"), force: 1000N)],
        supports: [FixedSupport(target: face(body, "root"))],
    )
    let iterative_case = LoadCase(
        name:     "iterative",
        loads:    [PointLoad(point: vertex(body, "tip"), force: 2000N)],
        supports: [FixedSupport(target: face(body, "root"))],
        options:  some(ElasticOptions(linear_solver: LinearSolver.Iterative)),
    )
    let result = solve_load_cases(
        Steel_AISI_1045(), 1000mm, 100mm, 100mm, [auto_case, iterative_case], ElasticOptions()
    )
    let body = box(1000mm, 100mm, 100mm)
}}
"#
    );
    let (diagnostics, _) = eval(&mut engine(), &source);
    assert_no_error(&diagnostics);
    let infos = strategy_infos(&diagnostics);
    let [auto, iterative] = infos.as_slice() else {
        panic!("expected one strategy per case, got {infos:?}");
    };
    assert!(auto.contains("linear solve: direct"), "{auto}");
    assert!(
        iterative.contains("linear solve: amg-pcg") && iterative.contains("requested"),
        "{iterative}"
    );
}

/// The default policy, but the AMG hierarchy coarsens to at most 200 DOFs: at
/// the default 4,000 the smoke cantilever is one factored level, a direct
/// solve in all but name.
fn coarsening() -> SolvePolicy {
    SolvePolicy {
        amg: AmgParams {
            coarse_max: 200,
            ..AmgParams::default()
        },
        ..SolvePolicy::default()
    }
}

/// Records the `(solver_kind, iter)` of every update.
#[derive(Default)]
struct RecordingSink(Mutex<Vec<(&'static str, u32)>>);

impl SolverProgressSink for RecordingSink {
    fn on_iteration(&self, update: &SolverProgressUpdate) {
        let mut updates = self.0.lock().unwrap();
        updates.push((update.solver_kind, update.iter));
    }
}

/// BT14: over the byte budget Auto takes the multigrid tier, says so, and
/// reports each level of a hierarchy that really coarsens.
#[test]
fn bt14_auto_over_the_budget_takes_the_multigrid_tier() {
    let source = cantilever("ElasticOptions()");
    let (diagnostics, _) = eval(&mut engine(), &source);
    let factor_bytes = figure_before(strategy_infos(&diagnostics)[0], " bytes");
    let budget = factor_bytes - 1;

    let sink = Arc::new(RecordingSink::default());
    let mut engine = engine().with_solve_policy(SolvePolicy {
        auto_direct_budget: budget,
        ..coarsening()
    });
    engine.set_solver_progress_sink(sink.clone());
    let (diagnostics, result) = eval(&mut engine, &source);
    assert_no_error(&diagnostics);
    let infos = strategy_infos(&diagnostics);
    let [info] = infos.as_slice() else {
        panic!("expected one strategy, got {infos:?}");
    };
    for needle in [
        "linear solve: amg-pcg",
        "exceeds",
        &format!("{factor_bytes} bytes"),
        &format!("{budget} bytes"),
    ] {
        assert!(info.contains(needle), "{needle}: {info}");
    }
    let Some(Value::StructureInstance(result)) = result else {
        panic!("expected an ElasticResult, got {result:?}");
    };
    let converged = result.fields.get(&"converged".to_string());
    assert_eq!(converged, Some(&Value::Bool(true)));

    let updates = sink.0.lock().unwrap().clone();
    let (analyse, iterative) = updates.split_first().expect("updates");
    assert_eq!(*analyse, ("direct", 0));
    assert!(
        iterative.iter().all(|&(kind, _)| kind == "amg-pcg"),
        "{updates:?}"
    );
    // One phase entry per level, then Iterate and Verify.
    let phases = iterative.iter().filter(|&&(_, iter)| iter == 0).count();
    eprintln!("BT14: {} levels; {info}", phases - 2);
    assert!(phases >= 3 + 2, "{updates:?}");
}

/// Auto's other budget, the predicted factorisation's flops, reaches the
/// author the same way.
#[test]
fn auto_over_the_work_budget_takes_the_multigrid_tier_and_names_the_flops() {
    let mut engine = engine().with_solve_policy(SolvePolicy {
        auto_direct_work_budget: Some(1e6),
        ..SolvePolicy::default()
    });
    let (diagnostics, _) = eval(&mut engine, &cantilever("ElasticOptions()"));
    assert_no_error(&diagnostics);
    let infos = strategy_infos(&diagnostics);
    let [info] = infos.as_slice() else {
        panic!("expected one strategy, got {infos:?}");
    };
    for needle in [
        "linear solve: amg-pcg",
        "flops exceeds the budget of 1.000e6",
    ] {
        assert!(info.contains(needle), "{needle}: {info}");
    }
}

/// BT15: both tiers solve the smoke cantilever to the same displacement.
#[test]
fn bt15_the_tiers_agree_on_the_displacement_field() {
    let displacement = |tier: &str| {
        let source = cantilever(&format!(
            "ElasticOptions(linear_solver: LinearSolver.{tier})"
        ));
        let mut engine = engine().with_solve_policy(coarsening());
        let (diagnostics, result) = eval(&mut engine, &source);
        assert_no_error(&diagnostics);
        field_samples(&result.expect("the cantilever solves"), "displacement")
    };
    let (direct, iterative) = (displacement("Direct"), displacement("Iterative"));
    assert_eq!(direct.len(), iterative.len());
    let norm = |v: &mut dyn Iterator<Item = f64>| v.map(|x| x * x).sum::<f64>().sqrt();
    let relative = norm(&mut direct.iter().zip(&iterative).map(|(d, i)| d - i))
        / norm(&mut direct.iter().copied());
    eprintln!("BT15: ‖u_amg − u_direct‖/‖u_direct‖ = {relative:.3e}");
    assert!(relative <= 1e-5, "{relative:.3e}");
}

/// Every sample of the field `name` of the ElasticResult `result`.
fn field_samples(result: &Value, name: &str) -> Vec<f64> {
    let Value::StructureInstance(instance) = result else {
        panic!("expected an ElasticResult, got {result:?}");
    };
    let Some(Value::Field { lambda, .. }) = instance.fields.get(&name.to_string()) else {
        panic!("`{name}` must be a field of {instance:?}");
    };
    let Value::SampledField(sampled) = lambda.as_ref() else {
        panic!("`{name}` must be sampled, got {lambda:?}");
    };
    assert!(sampled.data.iter().any(|x| *x != 0.0), "`{name}` is zero");
    sampled.data.to_vec()
}

fn field_bits(result: &Value, name: &str) -> Vec<u64> {
    let samples = field_samples(result, name);
    samples.iter().map(|x| x.to_bits()).collect()
}

#[test]
fn a_load_case_on_an_earlier_cases_factor_is_bit_identical_to_its_own_solve() {
    const LOAD_B: &str = "force: 1700N";
    let alone = cantilever("ElasticOptions()").replace("force: 1000N", LOAD_B);
    assert!(alone.contains(LOAD_B), "{alone}");
    let sweep = format!(
        r#"{IMPORTS}
structure Cantilever {{
    let body = box(1000mm, 100mm, 100mm)
    let mount = FixedSupport(target: face(body, "root"))
    let case_a = LoadCase(
        name:     "A",
        loads:    [PointLoad(point: vertex(body, "tip"), force: 1000N)],
        supports: [mount],
    )
    let case_b = LoadCase(
        name:     "B",
        loads:    [PointLoad(point: vertex(body, "tip"), {LOAD_B})],
        supports: [mount],
    )
    let results = solve_load_cases(
        Steel_AISI_1045(), 1000mm, 100mm, 100mm, [case_a, case_b], ElasticOptions()
    )
    let result = results.cases["B"]
}}
"#
    );
    let solve_b = |source: &str| {
        let probe = FaultProbe::new();
        let _installed = probe.install();
        let (diagnostics, result) = eval(&mut engine(), source);
        assert_no_error(&diagnostics);
        (
            result.expect("the scene has a result"),
            probe.numeric_calls(),
        )
    };
    let (shared, sweep_factorisations) = solve_b(&sweep);
    let (own, _) = solve_b(&alone);
    assert_eq!(sweep_factorisations, 1, "one factor for both cases");
    for field in ["displacement", "stress"] {
        assert!(
            field_bits(&shared, field) == field_bits(&own, field),
            "case B's {field} depends on whose factor it was solved on"
        );
    }
}

// ── the factor kept across an edit ───────────────────────────────────────────

const CACHED_FACTOR: &str = "; factor reused (cached)";
const CACHED_ANALYSIS: &str = "; symbolic analysis reused (cached)";

/// `before` evaluated on a new engine, then edited into `after` there.
struct Edited {
    /// The strategy Info of the first evaluation, then of the edit.
    infos: [String; 2],
    /// The symbolic and numeric factorisations the edit ran.
    factorisations: (usize, usize),
    after: EvalResult,
}

/// `source` applied to an evaluated `engine` as an edit, and re-solved. A
/// second `eval` without `edit_source` would serve the earlier result once.
fn edit(engine: &mut Engine, source: &str) -> EvalResult {
    let check = checked(source);
    engine
        .edit_source(check.entry())
        .expect("the engine has evaluated a module");
    engine.eval(check.entry())
}

fn edited(before: Model, after: Model) -> Edited {
    let only_info = |eval: &EvalResult| {
        assert_no_error(&eval.diagnostics);
        match strategy_infos(&eval.diagnostics)[..] {
            [info] => info.to_string(),
            ref infos => panic!("expected one strategy, got {infos:?}"),
        }
    };
    let probe = FaultProbe::new();
    let _installed = probe.install();
    let mut engine = engine();
    let first = only_info(&engine.eval(checked(&scene(&[before])).entry()));
    let (symbolic, numeric) = (probe.symbolic_calls(), probe.numeric_calls());
    let after = edit(&mut engine, &scene(&[after]));
    Edited {
        infos: [first, only_info(&after)],
        factorisations: (
            probe.symbolic_calls() - symbolic,
            probe.numeric_calls() - numeric,
        ),
        after,
    }
}

/// `model`'s fields hold the same bits in `reused` as in `fresh`, the scene
/// evaluated on a new engine.
fn assert_same_bits(reused: &EvalResult, fresh: &EvalResult, model: Model) {
    let [reused, fresh] =
        [reused, fresh].map(|eval| result_of(eval, model.name).expect("the scene has a result"));
    for field in ["displacement", "stress"] {
        assert!(
            field_bits(&reused, field) == field_bits(&fresh, field),
            "{}'s {field} depends on what the engine solved before",
            model.name
        );
    }
}

#[test]
fn bt32_a_load_edit_reuses_the_cached_factor() {
    let deterministic_cantilever = Model {
        options: "ElasticOptions(deterministic: true)",
        ..CANTILEVER
    };
    let deterministic_plate = Model {
        options: "ElasticOptions(shell_force: ShellForce.Off, deterministic: true)",
        ..PLATE
    };
    for (model, dofs) in [
        (CANTILEVER, CANTILEVER_DOFS),
        (PLATE, PLATE_DOFS),
        (deterministic_cantilever, CANTILEVER_DOFS),
        (deterministic_plate, PLATE_DOFS),
    ] {
        let reloaded = Model {
            force: "1700N",
            ..model
        };
        let Edited {
            infos: [first, second],
            factorisations,
            after,
        } = edited(model, reloaded);
        for info in [&first, &second] {
            assert!(info.contains("linear solve: direct"), "{info}");
            assert!(info.contains(dofs), "{info}");
        }
        assert!(!first.contains("reused"), "{first}");
        assert!(second.ends_with(CACHED_FACTOR), "{second}");
        assert_eq!(factorisations, (0, 0), "{second}");
        let fresh = engine().eval(checked(&scene(&[reloaded])).entry());
        assert_same_bits(&after, &fresh, reloaded);
    }
}

#[test]
fn bt33_a_material_edit_reuses_the_symbolic_analysis() {
    for model in [CANTILEVER, PLATE] {
        let softened = Model {
            material: "Steel_AISI_1045(youngs_modulus: 200GPa)",
            ..model
        };
        let Edited {
            infos: [_, info],
            factorisations,
            after,
        } = edited(model, softened);
        assert!(info.ends_with(CACHED_ANALYSIS), "{info}");
        assert_eq!(factorisations, (0, 1), "{info}");
        let fresh = engine().eval(checked(&scene(&[softened])).entry());
        assert_same_bits(&after, &fresh, softened);
    }
}

#[test]
fn bt34_an_evicted_factor_is_rebuilt_and_a_kept_one_reused() {
    let models = [(CANTILEVER, CANTILEVER_DOFS), (PLATE, PLATE_DOFS)];
    let info_with = |eval: &EvalResult, dofs: &str| -> String {
        assert_no_error(&eval.diagnostics);
        let infos = strategy_infos(&eval.diagnostics);
        infos
            .iter()
            .find(|info| info.contains(dofs))
            .unwrap_or_else(|| panic!("no solve of {dofs}: {infos:?}"))
            .to_string()
    };

    let fresh_engine = engine;
    let mut engine = fresh_engine();
    let first = engine.eval(checked(&scene(&[CANTILEVER, PLATE])).entry());
    let both_states: u64 = models
        .iter()
        .map(|(_, dofs)| {
            let info = info_with(&first, dofs);
            8 * figure_before(&info, " DOFs") + figure_before(&info, " bytes")
        })
        .sum();
    // Either state fits alone, and the two together do not.
    let budget = both_states - 1;
    engine.set_warm_state_budget(Some(budget));
    assert_eq!(
        engine.warm_pool().budget_bytes(),
        Some(budget as usize),
        "REIFY_WARM_STATE_BUDGET_BYTES overrides this test's budget"
    );

    let reloaded = [CANTILEVER, PLATE].map(|model| Model {
        force: "1700N",
        ..model
    });
    let check = checked(&scene(&reloaded));
    engine
        .edit_source(check.entry())
        .expect("the engine has evaluated a module");
    let evicted: Vec<String> = engine
        .warm_pool_mut()
        .drain_events()
        .into_iter()
        .filter_map(|event| match event {
            WarmPoolEvent::Evicted {
                node_id: NodeId::Compute(node),
                ..
            } => Some(node.entity),
            _ => None,
        })
        .collect();
    let [evicted] = evicted.as_slice() else {
        panic!("expected one eviction, got {evicted:?}");
    };

    let after = engine.eval(check.entry());
    let fresh = fresh_engine().eval(check.entry());
    for (model, dofs) in models {
        let info = info_with(&after, dofs);
        if model.name == evicted {
            assert!(!info.contains("reused"), "{evicted} was evicted: {info}");
        } else {
            assert!(
                info.ends_with(CACHED_FACTOR),
                "{evicted} was evicted: {info}"
            );
        }
        assert_same_bits(&after, &fresh, model);
    }
}

#[test]
fn a_persistent_hit_replays_the_same_strategy() {
    let cache = tempfile::TempDir::new().expect("a temp dir");
    let run = || {
        let mut engine = engine();
        engine.set_persistent_cache_dir(Some(cache.path().to_path_buf()));
        let (diagnostics, _) = eval(&mut engine, &cantilever("ElasticOptions()"));
        assert_no_error(&diagnostics);
        let infos: Vec<String> = strategy_infos(&diagnostics)
            .into_iter()
            .map(str::to_string)
            .collect();
        (infos, engine.persistent_hit_count())
    };
    let (cold, cold_hits) = run();
    let (warm, warm_hits) = run();
    assert_eq!((cold.len(), cold_hits), (1, 0));
    assert!(warm_hits >= 1, "the second engine must be served from disk");
    assert_eq!(warm, cold);
}
