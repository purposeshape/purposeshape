//! `reify eval <file>`: evaluates the design and prints every top-level value cell.

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use reify_compiler::program::CompiledProgram;
use reify_core::{Diagnostic, Severity, ValueCellId};
use reify_eval::LoadedProgram;

use crate::args::split_cfg_args_or_usage;
use crate::body_census::{BodyCensus, template_modules};
use crate::check_verdict::has_error_diagnostic;
use crate::constraint_report::format_undef_cause;
use crate::design_report::{DesignReport, DiagnosticCounts, UndefCell, surfacing_errors};
use crate::geometry_routing::{FrontEnd, geometry_routed_front_end};
use crate::help::EVAL_USAGE;
use crate::{configured_eval_engine, parse_and_prepare_program};

/// `reify eval <file>` — compile the entry as a program (its `#cfg`-satisfied
/// imports resolved as under `reify check`, with repeated `--cfg` selecting
/// them), evaluate, and print every top-level value cell as
/// `entity.member = value`.
///
/// `--report json` prints the design-health manifest instead of the value
/// cells; its schema and limits are in `docs/design-health-report.md`.
///
/// This is the SIR-α user-observable signal (task 3540): structure
/// constructors evaluate to inspectable `Value::StructureInstance` values
/// (`TypeName { field: value, ... }` via `Value`'s `Display`) instead of
/// opaque `undef`. Cells are sorted for deterministic output.
///
/// The default [`reify_constraints::DimensionalSolver`] is wired so `auto`
/// params resolve: given box constraints and a `minimize`/`maximize` objective
/// the solver runs Nelder-Mead and prints the resulting numeric SI value
/// rather than `undef` (task 4132).
///
/// ## Geometry modules
///
/// [`geometry_routed_front_end`] picks the engine and the evaluation, and its
/// doc gives the reasons: a module with geometry or relations is realized on a
/// kernel-backed engine, so geometry-query value cells (e.g. `mass`, `centroid`)
/// resolve (task 4145) and `relate` blocks are solved. No product export is run — `reify eval` is a value-cell
/// inspector, not an exporter. That the realization resolves every cell
/// `build()` did is pinned by
/// `cli_gdt_integration_gate::b5_oracle_inside_oracles_agree`, which asserts
/// the `dev` and `pokeout` oracle CELLS parsed from this command's stdout
/// rather than merely its exit code.
///
/// When the OCCT kernel is absent (`cfg(has_occt)` unset), the registered kernel
/// inventory is empty; `with_registered_kernel` returns a None-kernel engine and
/// `realize_for_check` skips the geometry pipeline — geometry-query cells stay
/// `undef` and exit code remains 0, matching `cmd_build`'s existing degradation
/// in stub mode.
///
/// When OCCT is present but geometry realization fails at runtime (e.g. all ops
/// fail in the kernel), `realize_for_check` emits an `Error`-severity diagnostic
/// and those errors **do** propagate to `cmd_eval`'s exit code.  This widening is
/// intentional: a file whose geometry is fundamentally broken should not silently
/// exit 0 with all geometry-query cells reported as `undef`.
pub(crate) fn cmd_eval(args: &[String]) -> ExitCode {
    let (cfg, rest) = match split_cfg_args_or_usage(args, EVAL_USAGE) {
        Ok(v) => v,
        Err(code) => return code,
    };
    let options = match EvalOptions::parse(&rest) {
        Ok(options) => options,
        Err(code) => return code,
    };

    let program = match parse_and_prepare_program(&options.file, &cfg) {
        Ok(program) => program,
        Err(code) => return code,
    };

    if program
        .evaluated()
        .diagnostics
        .iter()
        .any(|d| d.severity == Severity::Error)
    {
        return ExitCode::FAILURE;
    }

    // Taken before the program moves into the front end: the report names the
    // entry module and attributes templates to modules from it.
    let compiled_program = Arc::clone(program.program());
    let mut front_end = evaluate(program, &options);

    match options.report {
        None => emit_text(&front_end, options.explain_undef),
        Some(ReportFormat::Json) => {
            if let Err(code) = emit_report(&mut front_end, &compiled_program, options.explain_undef)
            {
                return code;
            }
        }
    }

    // Under --verbose, print a persistent-cache hit/miss summary to stderr so
    // users can confirm whether the FEA result was served from the on-disk cache
    // (hit) or required a fresh solve (miss).  Only emitted when a cache dir is
    // configured — avoids noise for non-FEA modules and lightweight check paths.
    let engine = &front_end.engine;
    if options.verbose && engine.persistent_cache_dir().is_some() {
        let hits = engine.persistent_hit_count();
        let misses = engine.persistent_miss_count();
        eprintln!("persistent-cache: {} hit(s), {} miss(es)", hits, misses);
    }

    if has_error_diagnostic(&front_end.diagnostics) {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

/// The machine-readable form `--report <format>` selects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ReportFormat {
    /// The design-health manifest as one pretty-printed JSON document.
    Json,
}

impl ReportFormat {
    fn parse(value: &str) -> Option<Self> {
        match value {
            "json" => Some(Self::Json),
            _ => None,
        }
    }
}

/// `reify eval`'s arguments after `--cfg` is split off.
#[derive(Debug)]
struct EvalOptions {
    explain_undef: bool,
    verbose: bool,
    cache_dir: Option<PathBuf>,
    report: Option<ReportFormat>,
    file: String,
}

impl EvalOptions {
    /// Parse the flags and the one file path. Unknown flags are rejected so they
    /// are never silently misread as the file path; every refusal has already
    /// printed its error (and, for a flag problem, the usage).
    fn parse(args: &[String]) -> Result<Self, ExitCode> {
        let usage_error = |message: String| {
            eprintln!("Error: {message}");
            eprintln!("{EVAL_USAGE}");
            ExitCode::FAILURE
        };
        let mut explain_undef = false;
        let mut verbose = false;
        let mut cache_dir = None;
        let mut report = None;
        let mut file: Option<&str> = None;
        let mut args = args.iter();
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--explain-undef" => explain_undef = true,
                "--verbose" => verbose = true,
                "--cache-dir" => {
                    let Some(dir) = args.next() else {
                        return Err(usage_error("--cache-dir requires a path argument".into()));
                    };
                    cache_dir = Some(PathBuf::from(dir));
                }
                "--report" => {
                    let Some(value) = args.next() else {
                        return Err(usage_error("--report requires a format (json)".into()));
                    };
                    let Some(format) = ReportFormat::parse(value) else {
                        return Err(usage_error(format!(
                            "unknown --report format `{value}` (expected: json)"
                        )));
                    };
                    report = Some(format);
                }
                flag if flag.starts_with("--") => {
                    return Err(usage_error(format!("unknown flag for `eval`: {flag}")));
                }
                path => {
                    if file.is_some() {
                        eprintln!("Error: unexpected extra positional argument: {}", path);
                        return Err(ExitCode::FAILURE);
                    }
                    file = Some(path);
                }
            }
        }
        let Some(file) = file else {
            eprintln!("{EVAL_USAGE}");
            return Err(ExitCode::FAILURE);
        };
        Ok(Self {
            explain_undef,
            verbose,
            cache_dir,
            report,
            file: file.to_owned(),
        })
    }
}

/// Evaluate (and, for a geometry module, realize) the program on the engine
/// `reify eval` configures. The engine outlives the evaluation so
/// `trace_undef_causes` and the persistent-cache counters can still read it.
fn evaluate(program: LoadedProgram, options: &EvalOptions) -> FrontEnd {
    geometry_routed_front_end(program, |construct| {
        let mut engine = configured_eval_engine(construct);
        // `--cache-dir` outranks the directory `configured_eval_engine` resolved
        // from the environment and defaults.
        if let Some(override_dir) = &options.cache_dir {
            engine.set_persistent_cache_dir(Some(override_dir.clone()));
        }
        // Before evaluation, so `trace_undef_causes` can explain undef cells.
        engine.set_capture_undef_causes(true);
        engine
    })
}

/// The plain output: every value cell to stdout, then the diagnostics and the
/// undef notes to stderr.
fn emit_text(front_end: &FrontEnd, explain_undef: bool) {
    let FrontEnd {
        values,
        diagnostics,
        engine,
        ..
    } = front_end;

    let mut cells: Vec<(String, String)> = values
        .iter()
        .map(|(id, v)| (format!("{}", id), format!("{}", v)))
        .collect();
    cells.sort();
    for (id, v) in &cells {
        println!("{} = {}", id, v);
    }

    print_diagnostics(diagnostics);

    for id in &selected_undef_cells(front_end, explain_undef) {
        let causes = engine.trace_undef_causes(id);
        if causes.is_empty() {
            continue;
        }
        let because = causes
            .iter()
            .map(format_undef_cause)
            .collect::<Vec<_>>()
            .join(", ");
        eprintln!("note: {id} is undef (because: {because})");
    }
}

/// The undef cells `reify eval` explains, sorted by Display: the subjects of the
/// stderr undef notes and the cells of the report's `undef_cells`, so the two
/// outputs cannot disagree on scope.
///
/// Source selection (Q2 / §8.4 noise gate):
///   DEFAULT         — undef cells in the printed `values` only (the requested
///                     outputs the user sees; unbound input params are absent
///                     from EvalResult.values so they are silenced as subject
///                     lines while still appearing as because-causes inside the
///                     wall_thickness note).
///   --explain-undef — ALL undef cells in engine.snapshot().values, incl.
///                     unbound input params and internal cells.
fn selected_undef_cells(front_end: &FrontEnd, explain_undef: bool) -> Vec<ValueCellId> {
    let mut undef_cells: Vec<ValueCellId> = if explain_undef {
        // Widen to ALL undef cells: iterate the full snapshot value map.
        front_end
            .engine
            .snapshot()
            .map(|snap| {
                snap.values
                    .iter()
                    .filter(|(_, (v, _))| v.is_undef())
                    .map(|(id, _)| id.clone())
                    .collect()
            })
            .unwrap_or_default()
    } else {
        // Default: only the undef cells that were printed to stdout.
        front_end
            .values
            .iter()
            .filter(|(_, v)| v.is_undef())
            .map(|(id, _)| id.clone())
            .collect()
    };
    undef_cells.sort_by_key(|id| id.to_string());
    undef_cells
}

/// The diagnostics both outputs print to stderr, one `severity: message` line
/// each.
fn print_diagnostics(diagnostics: &[Diagnostic]) {
    for diag in diagnostics {
        eprintln!("{}: {}", diag.severity, diag.message);
    }
}

/// The report output: the diagnostics to stderr exactly as the plain output
/// prints them, and the design-health manifest to stdout in place of the value
/// cells and undef notes. A constraint re-check the engine refuses prints its
/// error and no report.
///
/// A realized design is surfaced by a second, tessellating realization pass on
/// the same engine, run last so the undef causes and the constraint table read
/// the front end's evaluation. From that pass only the meshes and the Error
/// diagnostics it adds (`surfacing_errors`) are kept. That excludes anything
/// the front end already reported and any constraint verdict. Its values and
/// other diagnostics are dropped, so the report's values, `diagnostic_counts`
/// and exit code stay plain `reify eval`'s.
fn emit_report(
    front_end: &mut FrontEnd,
    program: &CompiledProgram,
    explain_undef: bool,
) -> Result<(), ExitCode> {
    print_diagnostics(&front_end.diagnostics);
    // Traced before any later engine call in this path.
    let undef_cells = selected_undef_cells(front_end, explain_undef)
        .into_iter()
        .map(|cell| UndefCell {
            causes: front_end.engine.trace_undef_causes(&cell),
            cell,
        })
        .collect();
    // The snapshot's constraint graph re-checked against the front end's values
    // (realize_for_check's, for a geometry module). The verdict diagnostics it
    // returns are dropped: plain `reify eval` never prints them, and
    // `diagnostic_counts` counts what it prints.
    let constraints = match front_end
        .engine
        .check_constraints_with_values(&front_end.values)
    {
        Ok((constraints, _verdict_diagnostics)) => constraints,
        Err(e) => {
            eprintln!("Error: constraint check failed: {e}");
            return Err(ExitCode::FAILURE);
        }
    };
    let (meshes, surfacing_errors) = if front_end.realized {
        let surfaced = front_end
            .engine
            .tessellate_realizations(&front_end.evaluated);
        let errors = surfacing_errors(&surfaced.diagnostics, &front_end.diagnostics);
        (surfaced.meshes, errors)
    } else {
        (Vec::new(), Vec::new())
    };
    // Mass reads the front end's values: the ones every other section reports.
    let body_census = BodyCensus::of(&meshes, &template_modules(program), &front_end.values);
    let report = DesignReport {
        entry_module: program.entry().path.to_dotted(),
        realized: front_end.realized,
        kernel_registered: front_end.engine.default_kernel_name().is_some(),
        diagnostic_counts: DiagnosticCounts::of(&front_end.diagnostics),
        undef_cells,
        constraints,
        body_census,
        surfacing_errors,
    };
    let document = serde_json::to_string_pretty(&report.to_json())
        .expect("a serde_json::Value always serializes");
    println!("{document}");
    Ok(())
}
