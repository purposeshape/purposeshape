//! `reify build <file>`: realizes the design and writes its output artifacts.

use std::process::ExitCode;

use reify_constraints::SimpleConstraintChecker;
use reify_core::Severity;
use reify_ir::ExportFormat;

use crate::args::{extra_positional, missing_value, split_cfg_args_or_usage, unknown_flag};
use crate::artifact_triangles::{stl_triangle_count, threemf_triangle_count};
use crate::check_verdict::has_error_diagnostic;
use crate::constraint_report::{finish_build, report_eval_output};
use crate::help::BUILD_USAGE;
use crate::module_capabilities::{
    module_has_isosurface, module_routes_batch_difference_to_manifold,
};
use crate::{configured_check_build_engine, parse_and_prepare_program};

/// `reify build`'s flags and its one file path.
struct BuildOptions {
    file: String,
    /// `-o <output>`: imperative single-output mode, writing to this path.
    output: Option<String>,
    /// `--out-dir <dir>`: the base for declarative mode's relative output paths.
    out_dir: Option<String>,
    verbose: bool,
}

impl BuildOptions {
    /// Parse the flags and the one file path, in any order. Any other `-`-prefixed
    /// token, a second positional, or `-o` / `--out-dir` with no value (or a
    /// flag-shaped one) is refused, so a typo never runs as if it were absent;
    /// every refusal has already printed its error and the usage.
    fn parse(args: &[String]) -> Result<Self, ExitCode> {
        let mut output = None;
        let mut out_dir = None;
        let mut verbose = false;
        let mut file: Option<&str> = None;
        let mut args = args.iter();
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--verbose" => verbose = true,
                "-o" => output = Some(flag_value("-o", args.next())?),
                "--out-dir" => out_dir = Some(flag_value("--out-dir", args.next())?),
                flag if flag.starts_with('-') => {
                    return Err(unknown_flag("build", flag, BUILD_USAGE));
                }
                path => {
                    if file.is_some() {
                        return Err(extra_positional(path, BUILD_USAGE));
                    }
                    file = Some(path);
                }
            }
        }
        let Some(file) = file else {
            eprintln!("{BUILD_USAGE}");
            return Err(ExitCode::FAILURE);
        };
        Ok(Self {
            file: file.to_owned(),
            output,
            out_dir,
            verbose,
        })
    }
}

/// The value `flag` takes: the next token, unless it is missing or flag-shaped.
fn flag_value(flag: &str, next: Option<&String>) -> Result<String, ExitCode> {
    next.filter(|value| !value.starts_with('-'))
        .cloned()
        .ok_or_else(|| missing_value(flag, BUILD_USAGE))
}

pub(crate) fn cmd_build(args: &[String]) -> ExitCode {
    let (cfg, rest) = match split_cfg_args_or_usage(args, BUILD_USAGE) {
        Ok(v) => v,
        Err(code) => return code,
    };
    let options = match BuildOptions::parse(&rest) {
        Ok(options) => options,
        Err(code) => return code,
    };
    let file = &options.file;
    let verbose = options.verbose;

    // `-o` present selects imperative single-output mode; its absence selects
    // the declarative occurrence-driven driver (which writes nothing when the
    // design declares no `: Output` occurrences). Either mode is valid with or
    // without `--verbose` — the historical "no -o requires --verbose" guard is
    // gone now that a bare `reify build f.ri` runs the driver.
    //
    // `--out-dir` only affects the declarative (no-`-o`) driver: warn rather than
    // silently discard the user's intent when `-o` makes it have no effect.
    if options.out_dir.is_some() && options.output.is_some() {
        eprintln!(
            "warning: --out-dir is ignored when -o is given \
             (imperative single-output mode writes to the -o path)"
        );
    }

    let output_target: Option<(&String, ExportFormat)> = match &options.output {
        None => None,
        Some(path) => match export_format_for_output_path(path) {
            Ok(format) => Some((path, format)),
            Err(message) => {
                eprintln!("{message}");
                eprintln!("{BUILD_USAGE}");
                return ExitCode::FAILURE;
            }
        },
    };

    let program = match parse_and_prepare_program(file, &cfg) {
        Ok(program) => program,
        Err(code) => return code,
    };

    if has_error_diagnostic(&program.evaluated().diagnostics) {
        return ExitCode::FAILURE;
    }

    let checker = SimpleConstraintChecker;
    let mut engine = configured_check_build_engine(|posture| {
        reify_eval::Engine::with_registered_kernel(posture, Box::new(checker))
    });
    let evaluated = engine.load(program);
    // Lazily acquire OpenVDB for an `isosurface(...)` op (task δ/5002), whose voxelize and
    // marching-cubes stages need it; every other build stays byte-identical (as cmd_check's
    // thickness-DFM gate). A registry without "openvdb" makes this a no-op.
    if module_has_isosurface(&evaluated) {
        engine.ensure_openvdb_kernel();
    }
    // Task 5317: a Mode (A) STL or 3MF build of a module whose batch difference is the only
    // thing Manifold can be handed acquires Manifold, so that op realizes in one
    // `batch_difference` pass. The static gate is what keeps every other module, Mode (B)
    // (`: Output` exports through the default kernel, #6366) and the STEP route on the
    // single-pick OCCT engine. OBJ is not admitted: `ManifoldKernel::export` writes only STL
    // and 3MF, so an OBJ build keeps main's behaviour.
    if let Some((_, ExportFormat::Stl | ExportFormat::ThreeMF)) = output_target
        && module_routes_batch_difference_to_manifold(&evaluated)
    {
        engine.ensure_manifold_kernel();
    }
    match output_target {
        // ===== Mode (A): imperative single-output (`-o` present). Back-compat
        //       path (B10): the `-o` extension selects the format (an
        //       unrecognised one was refused before parsing, see
        //       `export_format_for_output_path`), build() serializes the
        //       product bodies, and the bytes are written verbatim to the `-o`
        //       target. =====
        Some((path, format)) => {
            // Export refusal (docs/prds/v0_6/precision-nominal-representation-guarantee.md §1.1 /
            // C-SURFACE (2)) gates the WRITE: it returns before `std::fs::write`, which an Error
            // diagnostic alone cannot stop, and before `engine.build()`, skipping realization.
            if let Some(diag) =
                reify_eval::tolerance_combine::unenforced_representation_bound_diagnostic(
                    &evaluated,
                )
            {
                // Reported via report_eval_output like every other diagnostic (INV-SF-2).
                // The exit is unconditional, so write-suppression and exit code cannot decouple.
                debug_assert_eq!(
                    diag.severity,
                    Severity::Error,
                    "the export refusal must be Error-severity: it is what the rest of \
                     the CLI's reporting treats as a refusal rather than an advisory"
                );
                let diagnostics = [diag];
                let _ = report_eval_output(
                    &[],
                    &diagnostics,
                    &mut std::io::stdout(),
                    &mut std::io::stderr(),
                );
                return ExitCode::FAILURE;
            }

            let result = engine.build(&evaluated, format);

            let outcome = report_eval_output(
                &result.constraint_results,
                &result.diagnostics,
                &mut std::io::stdout(),
                &mut std::io::stderr(),
            );

            if verbose {
                print_verbose_provenance(&engine);
            }

            match result.geometry_output {
                Some(data) => {
                    if let Err(e) = std::fs::write(path, &data) {
                        eprintln!("Error writing {}: {}", path, e);
                        return ExitCode::FAILURE;
                    }
                    println!("Wrote {} ({} bytes)", path, data.len());
                    // Mode A only (task δ/5002): counted from the bytes written, matching the file.
                    match format {
                        ExportFormat::Stl => println!("Triangles: {}", stl_triangle_count(&data)),
                        ExportFormat::ThreeMF => {
                            println!("Triangles: {}", threemf_triangle_count(&data))
                        }
                        ExportFormat::Step | ExportFormat::Obj => {}
                    }
                    finish_build(&outcome, &result.diagnostics, &mut std::io::stdout())
                }
                None => {
                    eprintln!("No geometry output produced");
                    ExitCode::FAILURE
                }
            }
        }

        // ===== Mode (B): declarative occurrence-driven export (no `-o`). The
        //       DSL `: Output` occurrences drive the format(s) + path(s); the
        //       CLI is a thin writer. =====
        None => {
            // CI escape hatch: --out-dir overrides the design-file directory as
            // the base for relative occurrence paths.
            let out_dir_override = options.out_dir.as_deref().map(std::path::Path::new);
            // design_dir = the .ri file's parent (B7: occurrence paths are
            // design-file-relative, not cwd-relative). A bare "foo.ri" (empty
            // parent) resolves against ".".
            let design_dir = std::path::Path::new(file)
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or_else(|| std::path::Path::new("."));

            // One realization yields the artifacts plus its constraint results and diagnostics;
            // the verbose provenance below reads the engine state it populated.
            let outputs =
                engine.build_outputs_with_result(&evaluated, design_dir, out_dir_override);
            let artifacts = &outputs.artifacts;

            // Surface BOTH the build diagnostics AND every per-artifact
            // diagnostic (an I_DISPLAY_OUTPUT_DEFERRED info, or a per-occurrence
            // export error) through the shared reporter + exit gate.
            let mut all_diagnostics = outputs.diagnostics.clone();
            for artifact in artifacts {
                all_diagnostics.extend(artifact.diagnostics.iter().cloned());
            }

            let outcome = report_eval_output(
                &outputs.constraint_results,
                &all_diagnostics,
                &mut std::io::stdout(),
                &mut std::io::stderr(),
            );

            // Printed even with ZERO Output occurrences (cli_build_verbose regression guard).
            if verbose {
                print_verbose_provenance(&engine);
            }

            // Write one file per artifact. Gate on non-empty bytes (NEVER on
            // format): a DisplayOutput-deferred or failed-occurrence artifact
            // carries empty bytes and must write no file.
            // No `Triangles: N` count here: task δ/5002 scoped it to the `-o` path.
            let mut files_written = 0usize;
            for artifact in artifacts {
                if artifact.bytes.is_empty() {
                    continue;
                }
                if let Some(parent) = artifact.path.parent()
                    && !parent.as_os_str().is_empty()
                    && let Err(e) = std::fs::create_dir_all(parent)
                {
                    eprintln!("Error creating {}: {}", parent.display(), e);
                    return ExitCode::FAILURE;
                }
                if let Err(e) = std::fs::write(&artifact.path, &artifact.bytes) {
                    eprintln!("Error writing {}: {}", artifact.path.display(), e);
                    return ExitCode::FAILURE;
                }
                println!(
                    "Wrote {} ({} bytes)",
                    artifact.path.display(),
                    artifact.bytes.len()
                );
                files_written += 1;
            }

            // Explain a zero-file success, so a forgotten `-o` or `: Output` never passes
            // silently (per-occurrence diagnostics were already reported above).
            if files_written == 0 {
                if artifacts.is_empty() {
                    println!(
                        "No output files written: the design declares no `: Output` \
                         occurrences. Use `-o <file>` to write a single file, or add an \
                         output occurrence (e.g. `sub o = STLOutput(subject: <part>, \
                         path: \"out.stl\")`)."
                    );
                } else {
                    println!(
                        "No output files written: all {} `: Output` occurrence(s) were \
                         deferred or failed (see diagnostics above).",
                        artifacts.len()
                    );
                }
            }

            finish_build(&outcome, &all_diagnostics, &mut std::io::stdout())
        }
    }
}

/// `--verbose`: per-realization kernel provenance, then this build's
/// mesh-morph activity (task 4744 β: the morph_stats counters, also exposed via
/// the mesh_morph_stats debug RPC), to stdout.
fn print_verbose_provenance(engine: &reify_eval::Engine) {
    for entry in &engine.realization_kernel_provenance() {
        println!(
            "  {}: kernel: {}, repr: {:?}",
            entry.realization,
            entry.kernel.as_registry_name(),
            entry.repr,
        );
    }
    println!(
        "  {}",
        reify_mesh_morph::diagnostics::format_summary(&reify_mesh_morph::diagnostics::snapshot())
    );
}

/// The export format an `-o` path's suffix spells, case-insensitively, or a
/// usage error naming the path and every accepted suffix.
fn export_format_for_output_path(path: &str) -> Result<ExportFormat, String> {
    std::path::Path::new(path)
        .extension()
        .and_then(std::ffi::OsStr::to_str)
        .and_then(|suffix| ExportFormat::from_spelling(&suffix.to_ascii_lowercase()))
        .ok_or_else(|| {
            let accepted: Vec<String> = ExportFormat::all_spellings()
                .map(|s| format!(".{s}"))
                .collect();
            format!(
                "cannot tell the export format from -o {path:?}: its suffix must be one of {}",
                accepted.join(", ")
            )
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(tokens: &[&str]) -> BuildOptions {
        let args: Vec<String> = tokens.iter().map(|t| t.to_string()).collect();
        BuildOptions::parse(&args).unwrap_or_else(|_| panic!("{tokens:?} should parse"))
    }

    #[test]
    fn the_output_flag_reads_the_same_before_or_after_the_file() {
        for argv in [["-o", "out.step", "f.ri"], ["f.ri", "-o", "out.step"]] {
            let options = parse(&argv);
            assert_eq!(options.file, "f.ri", "argv: {argv:?}");
            assert_eq!(
                options.output.as_deref(),
                Some("out.step"),
                "argv: {argv:?}"
            );
        }
    }

    #[test]
    fn verbose_reads_the_same_before_or_after_the_file() {
        for argv in [["--verbose", "f.ri"], ["f.ri", "--verbose"]] {
            let options = parse(&argv);
            assert_eq!(options.file, "f.ri", "argv: {argv:?}");
            assert!(options.verbose, "argv: {argv:?}");
        }
    }

    #[test]
    fn the_out_dir_value_is_never_read_as_the_file() {
        let options = parse(&["--out-dir", "d", "f.ri"]);
        assert_eq!(options.file, "f.ri");
        assert_eq!(options.out_dir.as_deref(), Some("d"));
        assert_eq!(options.output, None);
    }
}
