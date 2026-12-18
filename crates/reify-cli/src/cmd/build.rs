//! `reify build <file>`: realizes the design and writes its output artifacts.

use std::process::ExitCode;

use reify_constraints::SimpleConstraintChecker;
use reify_core::Severity;
use reify_ir::ExportFormat;

use crate::args::split_cfg_args_or_usage;
use crate::artifact_triangles::{stl_triangle_count, threemf_triangle_count};
use crate::constraint_report::{finish_build, report_eval_output};
use crate::help::BUILD_USAGE;
use crate::module_capabilities::module_has_isosurface;
use crate::{configured_check_build_engine, parse_and_prepare_program};

pub(crate) fn cmd_build(args: &[String]) -> ExitCode {
    let (cfg, rest) = match split_cfg_args_or_usage(args, BUILD_USAGE) {
        Ok(v) => v,
        Err(code) => return code,
    };
    let args = rest.as_slice();
    if args.is_empty() {
        eprintln!("{BUILD_USAGE}");
        return ExitCode::FAILURE;
    }

    // Detect `--verbose` anywhere in the args.
    let verbose = args.iter().any(|a| a == "--verbose");

    // Pre-compute the index of the value that follows `-o` (if present and
    // followed by an argument).  This is reused both to build `output_path`
    // and to exclude the `-o` value from the positional-file scan below so
    // that `reify build -o out.step file.ri` doesn't mistakenly treat
    // `out.step` as the input file.
    let o_value_pos: Option<usize> = args.iter().position(|a| a == "-o").and_then(|i| {
        if i + 1 < args.len() {
            Some(i + 1)
        } else {
            None
        }
    });

    // Likewise for `--out-dir <dir>` (declarative mode's CI escape hatch): its
    // value must be excluded from the positional-file scan so it is never
    // mistaken for the input file. The following token only counts as the
    // directory value when it is NOT itself a flag, so `--out-dir` immediately
    // followed by another flag (or appearing as the last token) is treated as
    // "no value given": `out_dir_value_pos` stays None, and the malformed
    // override is warned about + dropped below rather than silently consuming a
    // flag like `--verbose` as the directory.
    let out_dir_present = args.iter().any(|a| a == "--out-dir");
    let out_dir_value_pos: Option<usize> =
        args.iter().position(|a| a == "--out-dir").and_then(|i| {
            if i + 1 < args.len() && !args[i + 1].starts_with('-') {
                Some(i + 1)
            } else {
                None
            }
        });

    // Pick the first positional token: not a flag (`-`-prefixed) and not the
    // value following `-o` or `--out-dir`.  This makes flag ordering irrelevant,
    // so both `reify build file.ri --verbose` and `reify build --verbose file.ri`
    // correctly identify the input file.
    let file = match args.iter().enumerate().find(|(i, a)| {
        !a.starts_with('-') && Some(*i) != o_value_pos && Some(*i) != out_dir_value_pos
    }) {
        Some((_, f)) => f,
        None => {
            eprintln!("{BUILD_USAGE}");
            return ExitCode::FAILURE;
        }
    };

    // `-o` present selects imperative single-output mode; its absence selects
    // the declarative occurrence-driven driver (which writes nothing when the
    // design declares no `: Output` occurrences). Either mode is valid with or
    // without `--verbose` — the historical "no -o requires --verbose" guard is
    // gone now that a bare `reify build f.ri` runs the driver.
    let output_path: Option<&String> = o_value_pos.map(|i| &args[i]);

    // `--out-dir` only affects the declarative (no-`-o`) driver. Warn rather than
    // silently discard the user's intent when it can have no effect (`-o` present)
    // or is malformed (no directory argument follows).
    if out_dir_present {
        if output_path.is_some() {
            eprintln!(
                "warning: --out-dir is ignored when -o is given \
                 (imperative single-output mode writes to the -o path)"
            );
        } else if out_dir_value_pos.is_none() {
            eprintln!(
                "warning: --out-dir was given without a directory argument; ignoring it \
                 (relative output paths resolve against the design file's directory)"
            );
        }
    }

    let output_target: Option<(&String, ExportFormat)> = match output_path {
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

    if program
        .evaluated()
        .diagnostics
        .iter()
        .any(|d| d.severity == Severity::Error)
    {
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
            let out_dir_override =
                out_dir_value_pos.map(|i| std::path::Path::new(args[i].as_str()));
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
