// SPDX-License-Identifier: AGPL-3.0-or-later

//! The FDM as-printed fidelity ladder through the production path: a `.ri`
//! `as_printed_material(body, FDMProcess(), AsPrintedOptions(target_fidelity:
//! N))` is checked by `reify check`'s front end
//! (`reify_test_support::check_faithful`), installed with `Engine::load` and
//! built on an OCCT engine — the path reify-cli's build/check commands and
//! the GUI take. The call lowers to the `fdm::as_printed_material` ComputeNode,
//! whose post-hydration redispatch receives the realized body.
//!
//! - Production registration (`register_compute_fns`) at N = 1 branches on
//!   the trampoline's own slicer discovery (`discover_default_slicer`): R0 with
//!   a PrusaSlicer on `$PATH`, otherwise R-fast plus an Info
//!   `FdmSlicerUnavailable`.
//! - A "stub engine" registers only `fdm::as_printed_material`, bound to the
//!   public dispatch seam with an injected `#!/bin/sh` stub slicer that copies
//!   [`bed_centred_gcode`] to its `-o` path: G-code in the slicer's bed frame,
//!   not the body's, as a PrusaSlicer that arranges the model would emit.
//!   Everything but slicer resolution is production: compile, load, lowering,
//!   dispatch and redispatch, realization projection, a real subprocess and
//!   the R0 mapping. No `$PATH` mutation (it would race the test threads), and
//!   no override of a registered target (`register_compute_fn` panics on one).
//! - The FEA consumer solves the R0 and R-fast fields the `.ri` produced.
//!
//! Every test gates on `reify_kernel_occt::OCCT_AVAILABLE`: the body realizes
//! through OCCT before the body-consuming node redispatches.

use std::path::PathBuf;
use std::sync::OnceLock;

use crate::common;
use common::as_printed::{
    FEA_H, FEA_L, FEA_W, elastic_options, length, point_load_list, r0_toolpath_gcode, support_list,
};
use reify_core::{Diagnostic, DiagnosticCode, Severity, ValueCellId};
use reify_eval::compute_targets::as_printed_ladder::as_printed_material_dispatch;
use reify_eval::compute_targets::elastic_static::solve_elastic_static_trampoline;
use reify_eval::compute_targets::fdm_slice::discover_default_slicer;
use reify_eval::compute_targets::register_compute_fns;
use reify_eval::{CancellationHandle, ComputeOutcome, RealizationReadHandle};
use reify_ir::{ExportFormat, FieldSourceKind, OpaqueState, Value};
use reify_test_support::check_faithful;

/// The ladder's registered target.
const LADDER_TARGET: &str = "fdm::as_printed_material";

/// The `.ri` source: one structure with a 40 × 40 × 10 mm box body spanning
/// [0, 40] × [0, 40] × [10, 20] mm (lifted off z = 0, so a slicer's
/// drop-to-bed shows) and its as-printed material, at `target_fidelity` N
/// (the declared default when `None`).
fn ladder_source(target_fidelity: Option<i64>) -> String {
    let options = match target_fidelity {
        Some(n) => format!(", AsPrintedOptions(target_fidelity: {n})"),
        None => String::new(),
    };
    format!(
        "import std.fdm
import std.fdm.as_printed
import std.si_units

structure FidelityLadder {{
    let body = translate(box(40mm, 40mm, 10mm), 20mm, 20mm, 15mm)
    let material = as_printed_material(body, FDMProcess(){options})
}}
"
    )
}

/// A fresh engine backed by a real OCCT kernel.
fn make_occt_engine() -> reify_eval::Engine {
    let checker = reify_constraints::SimpleConstraintChecker;
    let kernel = reify_kernel_occt::OcctKernelHandle::spawn();
    reify_eval::Engine::new(
        reify_eval::SolverPosture::SolverFree,
        Box::new(checker),
        Some(Box::new(kernel)),
    )
}

/// What one build of the ladder source produced.
struct LadderBuild {
    /// `FidelityLadder.material`.
    material: Value,
    /// The build's diagnostics, compute-node diagnostics folded in.
    diagnostics: Vec<Diagnostic>,
    /// Every ComputeNode target in the built graph.
    targets: Vec<String>,
}

/// Check `ladder_source(target_fidelity)` through `reify check`'s front end
/// (asserting it is error-free), install it with `Engine::load` as
/// production does, and build the module `load` returns on `engine`.
fn build_ladder(mut engine: reify_eval::Engine, target_fidelity: Option<i64>) -> LadderBuild {
    let source = ladder_source(target_fidelity);
    let check = check_faithful::check_source_as("as_printed_fidelity_ladder", &source);
    assert!(
        check.errors().is_empty(),
        "the ladder source must check cleanly (target_fidelity {target_fidelity:?}), got: {:#?}",
        check.errors()
    );
    let module = engine.load(check.program.expect("the source parsed"));
    let build = engine.build(&module, ExportFormat::Step);
    let snapshot = engine
        .eval_state()
        .expect("eval_state must be Some after build()")
        .snapshot
        .clone();
    let targets = snapshot
        .graph
        .compute_nodes
        .iter()
        .map(|(_, data)| data.target.clone())
        .collect();
    let (material, _) = snapshot
        .values
        .get(&ValueCellId::new("FidelityLadder", "material"))
        .unwrap_or_else(|| {
            panic!(
                "FidelityLadder.material must have a value cell; build diagnostics: {:#?}",
                build.diagnostics
            )
        });
    LadderBuild {
        material: material.clone(),
        diagnostics: build.diagnostics,
        targets,
    }
}

// ── The stub slicer, one per scenario ────────────────────────────────────────

/// Scenario indices into [`STUBS`]: each scenario owns its stub, so parallel
/// tests never share a run counter.
const R0_SCENARIO: usize = 0;
const DEFAULT_SCENARIO: usize = 1;
const OFF_LADDER_SCENARIO: usize = 2;
const FEA_SCENARIO: usize = 3;

/// The toolpath a slicer that centres the body on a 200 × 200 mm bed emits:
/// `r0_toolpath_gcode()` moved +80 mm in X and Y, from the body's
/// [0, 40] × [0, 40] mm footprint to [80, 120] × [80, 120] mm. Z is
/// unchanged: the slicer slices from the body's lowest point, so the first
/// layer sits at 0.2 mm although the body starts at z = 10 mm.
#[cfg(unix)]
fn bed_centred_gcode() -> String {
    const BED_OFFSET_MM: f64 = 80.0;
    r0_toolpath_gcode()
        .lines()
        .map(|line| {
            if !line.starts_with("G1 ") {
                return line.to_string();
            }
            line.split(' ')
                .map(|word| match word.split_at_checked(1) {
                    Some((axis @ ("X" | "Y"), mm)) => {
                        let mm: f64 = mm.parse().expect("a numeric G-code coordinate");
                        format!("{axis}{}", mm + BED_OFFSET_MM)
                    }
                    _ => word.to_string(),
                })
                .collect::<Vec<_>>()
                .join(" ")
        })
        .map(|line| line + "\n")
        .collect()
}

/// A `#!/bin/sh` stub slicer and the file it appends one line to per run.
struct StubSlicer {
    /// Holds the stub's directory. A static is never dropped, so the
    /// directory outlives the run; its unique name keeps concurrent runs of
    /// this harness apart.
    _dir: tempfile::TempDir,
    path: PathBuf,
    counter: PathBuf,
}

impl StubSlicer {
    /// Write scenario `scenario`'s stub into a fresh directory under the
    /// system temp dir (resolved at run time, so no path is baked into the
    /// test binary): it appends a line to its counter, then copies a file
    /// holding [`bed_centred_gcode`] to the path after `-o`.
    #[cfg(unix)]
    fn write(scenario: usize) -> StubSlicer {
        use std::os::unix::fs::PermissionsExt;
        let owned = tempfile::Builder::new()
            .prefix(&format!("as_printed_fidelity_ladder-scenario-{scenario}-"))
            .tempdir()
            .expect("create the stub dir");
        let dir = owned.path();
        let gcode = dir.join("r0.gcode");
        std::fs::write(&gcode, bed_centred_gcode()).expect("write the stub's G-code");
        let counter = dir.join("run-count");
        let path = dir.join("stub-slicer.sh");
        let body = format!(
            "#!/bin/sh\necho x >> '{c}'\nout=\"\"\nprev=\"\"\nfor a in \"$@\"; do\n  \
             if [ \"$prev\" = \"-o\" ]; then out=\"$a\"; fi\n  prev=\"$a\"\ndone\ncp '{g}' \"$out\"\n",
            c = counter.display(),
            g = gcode.display(),
        );
        std::fs::write(&path, body).expect("write the stub slicer");
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
            .expect("chmod +x the stub slicer");
        StubSlicer {
            _dir: owned,
            path,
            counter,
        }
    }

    /// How many times the stub ran.
    fn runs(&self) -> usize {
        std::fs::read_to_string(&self.counter)
            .map(|s| s.lines().count())
            .unwrap_or(0)
    }
}

static STUBS: [OnceLock<StubSlicer>; 4] = [const { OnceLock::new() }; 4];

/// Scenario `S`'s stub, written on first use.
#[cfg(unix)]
fn stub<const S: usize>() -> &'static StubSlicer {
    STUBS[S].get_or_init(|| StubSlicer::write(S))
}

/// The ComputeFn the stub engine registers for scenario `S`: the ladder's
/// public dispatch with scenario `S`'s stub as the resolved slicer.
#[cfg(unix)]
fn stub_ladder<const S: usize>(
    value_inputs: &[Value],
    realization_inputs: &[RealizationReadHandle],
    _options: &Value,
    prior_warm_state: Option<&OpaqueState>,
    cancellation: &CancellationHandle,
) -> ComputeOutcome {
    as_printed_material_dispatch(
        value_inputs,
        realization_inputs,
        Some(&stub::<S>().path),
        prior_warm_state,
        cancellation,
    )
}

/// An OCCT engine registering ONLY `fdm::as_printed_material`, bound to
/// scenario `S`'s stub. The stub is written before the build starts.
#[cfg(unix)]
fn stub_engine<const S: usize>() -> reify_eval::Engine {
    stub::<S>();
    let mut engine = make_occt_engine();
    engine.register_compute_fn(LADDER_TARGET, stub_ladder::<S> as reify_eval::ComputeFn);
    engine
}

// ── Field readers ────────────────────────────────────────────────────────────

/// The 7-element `AsPrintedZones` lambda payload of `field`, asserting it is
/// not the degraded (Undef) field.
fn zone_payload(field: &Value) -> &[Value] {
    match field {
        Value::Field {
            source: FieldSourceKind::AsPrintedZones,
            lambda,
            ..
        } => match lambda.as_ref() {
            Value::List(items) => items,
            other => panic!("expected a realized zone payload, got {other:?}"),
        },
        other => panic!("expected an AsPrintedZones field, got {other:?}"),
    }
}

/// The law structure name of each zone material (wall, skin, infill).
fn zone_laws(field: &Value) -> Vec<String> {
    zone_payload(field)[4..7]
        .iter()
        .map(|material| {
            let Value::StructureInstance(material) = material else {
                panic!("expected an AnisotropicMaterial, got {material:?}");
            };
            match material.fields.get("law") {
                Some(Value::StructureInstance(law)) => law.type_name.clone(),
                other => panic!("expected a law structure, got {other:?}"),
            }
        })
        .collect()
}

/// The packed field-domain AABB `[min, max]`, in SI metres.
fn packed_aabb(field: &Value) -> [[f64; 3]; 2] {
    let point = |v: &Value| -> [f64; 3] {
        let Value::Point(coords) = v else {
            panic!("expected a Point3<Length>, got {v:?}");
        };
        std::array::from_fn(|k| match &coords[k] {
            Value::Scalar { si_value, .. } => *si_value,
            other => panic!("expected a Length coordinate, got {other:?}"),
        })
    };
    let payload = zone_payload(field);
    [point(&payload[0]), point(&payload[1])]
}

fn assert_aabb_near(got: [[f64; 3]; 2], want: [[f64; 3]; 2], tol: f64, what: &str) {
    for (g, w) in got.iter().flatten().zip(want.iter().flatten()) {
        assert!(
            (g - w).abs() <= tol,
            "{what}: packed AABB {got:?} must be {want:?} (±{tol})"
        );
    }
}

/// The body's AABB.
const BODY_AABB: [[f64; 3]; 2] = [[0.0, 0.0, 0.010], [0.040, 0.040, 0.020]];

fn coded(diagnostics: &[Diagnostic], code: DiagnosticCode) -> Vec<&Diagnostic> {
    diagnostics
        .iter()
        .filter(|d| d.code == Some(code))
        .collect()
}

fn errors(diagnostics: &[Diagnostic]) -> Vec<&Diagnostic> {
    diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect()
}

macro_rules! require_occt {
    ($name:literal) => {
        if !reify_kernel_occt::OCCT_AVAILABLE {
            eprintln!(concat!("skipping ", $name, ": OCCT not available"));
            return;
        }
    };
}

// ── Scenarios ────────────────────────────────────────────────────────────────

/// (1) Production registration, target_fidelity = 1: the `.ri` lowers to the
/// ladder node, and the delivered rung follows the trampoline's own slicer
/// discovery.
#[test]
fn production_ladder_at_r0_follows_slicer_discovery() {
    require_occt!("production_ladder_at_r0_follows_slicer_discovery");
    let mut engine = make_occt_engine();
    register_compute_fns(&mut engine);
    let built = build_ladder(engine, Some(1));
    assert!(
        built.targets.iter().any(|t| t == LADDER_TARGET),
        "as_printed_material must lower to a {LADDER_TARGET} ComputeNode, got {:?}",
        built.targets
    );
    let laws = zone_laws(&built.material);
    let unavailable = coded(&built.diagnostics, DiagnosticCode::FdmSlicerUnavailable);
    if discover_default_slicer().is_some() {
        assert_eq!(laws[2], "OrthotropicMaterial", "a slicer is on PATH: R0");
        assert!(unavailable.is_empty(), "{unavailable:#?}");
    } else {
        assert_eq!(
            laws[2], "TransverseIsotropicMaterial",
            "no slicer on PATH: R-fast"
        );
        assert!(
            unavailable.iter().any(|d| d.severity == Severity::Info),
            "no slicer on PATH: an Info FdmSlicerUnavailable, got {:#?}",
            built.diagnostics
        );
        assert!(
            errors(&built.diagnostics).is_empty(),
            "{:#?}",
            built.diagnostics
        );
    }
}

/// (2) target_fidelity = 1 with a slicer: the R0 field over the body's AABB,
/// from one real subprocess run. The stub's toolpath sits in the slicer's bed
/// frame ([`bed_centred_gcode`]), so a domain taken from the toolpath would
/// miss the body the FEA consumer meshes. The engine-built `FDMProcess()`
/// draws no INV-PD-1 diagnostic: the dispatch checks it before it slices.
#[cfg(unix)]
#[test]
fn target_fidelity_one_slices_and_maps_r0() {
    require_occt!("target_fidelity_one_slices_and_maps_r0");
    let built = build_ladder(stub_engine::<R0_SCENARIO>(), Some(1));
    assert_eq!(zone_laws(&built.material), ["OrthotropicMaterial"; 3]);
    assert_aabb_near(
        packed_aabb(&built.material),
        BODY_AABB,
        1e-6,
        "the R0 domain is the body's AABB, not the bed-frame toolpath's",
    );
    for code in [
        DiagnosticCode::FdmSlicerUnavailable,
        DiagnosticCode::FdmSliceFailed,
        DiagnosticCode::ParamNotApplicable,
        DiagnosticCode::ParamNotHonored,
    ] {
        assert!(
            coded(&built.diagnostics, code).is_empty(),
            "{code:?}: {:#?}",
            built.diagnostics
        );
    }
    assert!(
        errors(&built.diagnostics).is_empty(),
        "{:#?}",
        built.diagnostics
    );
    assert!(
        stub::<R0_SCENARIO>().runs() >= 1,
        "the stub slicer must have run"
    );
}

/// (3) The declared default target_fidelity (0) is R-fast over the body's
/// AABB, and never slices. The engine-built `FDMProcess()` draws no INV-PD-1
/// diagnostic: the dispatch checks it before it builds the field.
#[cfg(unix)]
#[test]
fn default_target_fidelity_is_r_fast_and_never_slices() {
    require_occt!("default_target_fidelity_is_r_fast_and_never_slices");
    let built = build_ladder(stub_engine::<DEFAULT_SCENARIO>(), None);
    assert_eq!(
        zone_laws(&built.material),
        ["TransverseIsotropicMaterial"; 3]
    );
    assert_aabb_near(
        packed_aabb(&built.material),
        BODY_AABB,
        1e-6,
        "R-fast's domain is the body's AABB",
    );
    assert_eq!(stub::<DEFAULT_SCENARIO>().runs(), 0, "R-fast never slices");
    for code in [
        DiagnosticCode::FdmSlicerUnavailable,
        DiagnosticCode::FdmSliceFailed,
        DiagnosticCode::ParamNotApplicable,
        DiagnosticCode::ParamNotHonored,
    ] {
        assert!(
            coded(&built.diagnostics, code).is_empty(),
            "{code:?}: {:#?}",
            built.diagnostics
        );
    }
}

/// (4) An Int naming no rung checks clean (the field is an Int) and is a
/// coded build error naming its path.
#[cfg(unix)]
#[test]
fn an_off_ladder_target_fidelity_is_a_coded_build_error() {
    require_occt!("an_off_ladder_target_fidelity_is_a_coded_build_error");
    for off in [2, -1] {
        let built = build_ladder(stub_engine::<OFF_LADDER_SCENARIO>(), Some(off));
        assert!(
            built
                .diagnostics
                .iter()
                .any(|d| d.severity == Severity::Error
                    && d.code == Some(DiagnosticCode::ComputeInputMalformed)
                    && d.message.contains("AsPrintedOptions.target_fidelity")),
            "target_fidelity {off}: expected a ComputeInputMalformed Error naming \
             AsPrintedOptions.target_fidelity, got {:#?}",
            built.diagnostics
        );
    }
}

/// Solve a cantilever on `material`: L × W × H = FEA_L × FEA_W × FEA_H, a
/// 1 kN tip load, a fixed root, deterministic options.
fn solve(material: Value) -> Value {
    let value_inputs = [
        material,
        length(FEA_L),
        length(FEA_W),
        length(FEA_H),
        point_load_list(1000.0),
        support_list(),
        elastic_options(true),
    ];
    match solve_elastic_static_trampoline(
        &value_inputs,
        &[],
        &Value::Undef,
        None,
        &CancellationHandle::new(),
    ) {
        ComputeOutcome::Completed { result, .. } => result,
        other => panic!("the FEA solve must complete, got {other:?}"),
    }
}

/// `ElasticResult.key`.
fn result_field<'a>(result: &'a Value, key: &str) -> &'a Value {
    match result {
        Value::StructureInstance(d) => d
            .fields
            .get(key)
            .unwrap_or_else(|| panic!("ElasticResult must carry {key}")),
        other => panic!("expected an ElasticResult, got {other:?}"),
    }
}

/// The raw displacement samples of an `ElasticResult`.
fn displacement(result: &Value) -> Vec<f64> {
    match result_field(result, "displacement") {
        Value::Field {
            source: FieldSourceKind::Sampled,
            lambda,
            ..
        } => match lambda.as_ref() {
            Value::SampledField(sf) => sf.data.clone(),
            other => panic!("expected a SampledField, got {other:?}"),
        },
        other => panic!("expected a sampled displacement field, got {other:?}"),
    }
}

/// (5) The FEA consumer on the fields the `.ri` produced: the R0 and R-fast
/// solves both converge with a finite positive deflection, differ, and a
/// repeated deterministic R0 solve is bit-identical.
#[cfg(unix)]
#[test]
fn fea_consumes_the_ri_produced_r0_and_r_fast_fields() {
    require_occt!("fea_consumes_the_ri_produced_r0_and_r_fast_fields");
    let r0 = build_ladder(stub_engine::<FEA_SCENARIO>(), Some(1)).material;
    assert_eq!(zone_laws(&r0), ["OrthotropicMaterial"; 3]);
    let r_fast = build_ladder(stub_engine::<FEA_SCENARIO>(), None).material;
    assert_eq!(zone_laws(&r_fast), ["TransverseIsotropicMaterial"; 3]);

    let solved_r0 = solve(r0.clone());
    let solved_r_fast = solve(r_fast);
    for (rung, result) in [("R0", &solved_r0), ("R-fast", &solved_r_fast)] {
        assert_eq!(
            result_field(result, "converged"),
            &Value::Bool(true),
            "{rung} must converge"
        );
        let deflection = reify_compute_contract::max_deflection_magnitude(&displacement(result));
        assert!(
            deflection.is_finite() && deflection > 0.0,
            "{rung} max deflection must be finite and positive, got {deflection}"
        );
    }
    assert_ne!(
        displacement(&solved_r0),
        displacement(&solved_r_fast),
        "the R0 and R-fast fields must drive different displacements"
    );

    let bits = |result: &Value| -> Vec<u64> {
        displacement(result).into_iter().map(f64::to_bits).collect()
    };
    assert_eq!(
        bits(&solved_r0),
        bits(&solve(r0)),
        "two deterministic R0 solves must be bit-identical"
    );
}
