//! The elastic-static linear solve through the engine: which tier a `.ri`
//! solve takes and says it took, its Warning about a cap the direct tier never
//! read, the engine's own policy, the coded Errors of a solve that stops, the
//! one factor its load cases share, and the replay of its Info from the
//! persistent cache.

use reify_core::{Diagnostic, DiagnosticCode, Severity, ValueCellId};
use reify_eval::Engine;
use reify_ir::Value;
use reify_solver_elastic::linear_solve::SolvePolicy;
use reify_solver_elastic::linear_solve::fault_injection::{FaultProbe, ReservationSite};
use reify_test_support::{check_faithful, make_simple_engine};

const IMPORTS: &str = "\
import std.fea.multi_case
import std.materials.fea
import std.si_units
import std.solver.elastic
";

/// The 1 m steel cantilever (2562 DOFs) solved under `options`.
fn cantilever(options: &str) -> String {
    format!(
        r#"{IMPORTS}
structure Cantilever {{
    let body = box(1000mm, 100mm, 100mm)
    let tip_load = PointLoad(point: vertex(body, "tip"), force: 1000N)
    let mount = FixedSupport(target: face(body, "root"))
    let result = solve_elastic_static(
        Steel_AISI_1045(), 1000mm, 100mm, 100mm, [tip_load], [mount], {options}
    )
}}
"#
    )
}

fn engine() -> Engine {
    let mut engine = make_simple_engine();
    reify_eval::compute_targets::register_compute_fns(&mut engine);
    engine
}

/// `source` evaluated on `engine`: its diagnostics, and `Cantilever.result`
/// when the scene has one.
fn eval(engine: &mut Engine, source: &str) -> (Vec<Diagnostic>, Option<Value>) {
    let check = check_faithful::check_source_as("linear_solve_scene", source);
    assert!(check.errors().is_empty(), "{:?}", check.errors());
    let eval = engine.eval(check.entry());
    let result = eval
        .values
        .get(&ValueCellId::new("Cantilever", "result"))
        .cloned();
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
        iterative.contains("linear solve: jacobi-pcg") && iterative.contains("requested"),
        "{iterative}"
    );
}

/// Every sample of the field `name` of the ElasticResult `result`.
fn field_bits(result: &Value, name: &str) -> Vec<u64> {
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
    sampled.data.iter().map(|x| x.to_bits()).collect()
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
