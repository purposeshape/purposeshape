//! `reify check <file>`: resolves autos and reports every constraint verdict.

use std::process::ExitCode;

use crate::args::{
    PurposeActivation, extra_positional, missing_value, parse_purpose_flag,
    split_cfg_args_or_usage, unknown_flag,
};
use crate::check_verdict::{
    dedup_diagnostics, drop_falsified_constraint_diagnostics, has_error_diagnostic,
    merge_build_diagnostics, merge_post_build_verdicts, strip_diagnostics_reproduced_by,
};
use crate::constraint_report::{finish_check, report_achieved_deviations, report_eval_output};
use crate::geometry_routing::{
    FrontEnd, geometry_routed_front_end, kernel_backed_engine, kernel_less_engine,
};
use crate::help::CHECK_USAGE;
use crate::module_capabilities::{
    module_has_dfm_rule, module_has_geometric_conforms, module_has_representation_within,
    module_has_thickness_dfm_rule, module_needs_realization,
};
use crate::{configured_check_build_engine, parse_and_prepare_program};

/// `reify check <file>` — resolves autos and reports every constraint verdict.
///
/// Routing rationale for the three sub-paths: docs/notes/reify-check-routing.md.
///
/// Every engine comes from
/// [`configured_check_build_engine`](crate::configured_check_build_engine): the
/// solver and the compute trampolines, with no persistent cache.
///
/// `--verbose` adds a full-precision achieved-deviation readout to stdout
/// ([`report_achieved_deviations`]) and changes nothing else. It is refused
/// with `--purpose`: that path never measures a deviation, so it would print
/// nothing.
///
/// **`error:` lines.** Every `Severity::Error` diagnostic makes `check` exit
/// non-zero through [`has_error_diagnostic`]; nothing excuses one.  The residual
/// shapes across `examples/**/*.ri` are inventoried in #7308 (with the sweep
/// command that measures them), which owns triaging them — never by excusing
/// them at the gate.
pub(crate) fn cmd_check(args: &[String]) -> ExitCode {
    let (cfg, rest) = match split_cfg_args_or_usage(args, CHECK_USAGE) {
        Ok(v) => v,
        Err(code) => return code,
    };
    let args = rest.as_slice();
    // Flag walk modeled on cmd_doc/cmd_gui: an unknown `--` flag is rejected, so a typo
    // like `--purpouse` fails loud instead of being read as the file path, and a second
    // positional is rejected rather than silently dropped.
    let mut purpose_values: Vec<String> = Vec::new();
    let mut strict = false;
    let mut verbose = false;
    let mut file: Option<&str> = None;
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        match a {
            "--strict" => {
                strict = true;
                i += 1;
            }
            "--verbose" => {
                verbose = true;
                i += 1;
            }
            "--purpose" => {
                if i + 1 >= args.len() {
                    return missing_value("--purpose", CHECK_USAGE);
                }
                purpose_values.push(args[i + 1].clone());
                i += 2;
            }
            flag if flag.starts_with("--") => return unknown_flag("check", flag, CHECK_USAGE),
            _ => {
                if let Some(first) = file {
                    // `check` has no single-dash flag, but a lone `-`-prefixed token is
                    // read as the file. Beside a second positional, name the
                    // `-`-prefixed one as the unknown flag, not the other as extra.
                    return match [first, a].into_iter().find(|t| t.starts_with('-')) {
                        Some(flag) => unknown_flag("check", flag, CHECK_USAGE),
                        None => extra_positional(a, CHECK_USAGE),
                    };
                }
                file = Some(a);
                i += 1;
            }
        }
    }

    if verbose && !purpose_values.is_empty() {
        eprintln!(
            "Error: --verbose cannot be combined with --purpose (the --purpose path measures no achieved deviation)"
        );
        eprintln!("{}", CHECK_USAGE);
        return ExitCode::FAILURE;
    }

    let file = match file {
        Some(f) => f,
        None => {
            eprintln!("{}", CHECK_USAGE);
            return ExitCode::FAILURE;
        }
    };

    let program = match parse_and_prepare_program(file, &cfg) {
        Ok(program) => program,
        Err(code) => return code,
    };

    if has_error_diagnostic(&program.evaluated().diagnostics) {
        return ExitCode::FAILURE;
    }

    if purpose_values.is_empty() {
        // No --purpose: sub-path (a) or (b) by routing kind (docs/notes/reify-check-routing.md §1-§3).
        let has_geometric_conforms = module_has_geometric_conforms(program.evaluated());
        let has_representation_within = module_has_representation_within(program.evaluated());
        let has_dfm_rule = module_has_dfm_rule(program.evaluated());
        let has_thickness_dfm = module_has_thickness_dfm_rule(program.evaluated());
        let needs_realization = module_needs_realization(program.evaluated());
        // Both nested gates below include needs_realization (note §2).
        // The realization's BuildResult, for merge_post_build_verdicts (note §2).
        let mut build_result: Option<reify_eval::BuildResult> = None;
        // Copied out so the engine — and any live B-rep state — drops with its arm.
        let take_deviation_readout = |engine: &reify_eval::Engine| -> Option<Vec<(String, f64)>> {
            verbose.then(|| {
                engine
                    .achieved_repr_tol_by_occurrence()
                    .map(|(occurrence, deviation)| (occurrence.to_owned(), deviation))
                    .collect()
            })
        };
        let (result, deviation_readout) = if has_geometric_conforms
            || has_representation_within
            || has_dfm_rule
            || needs_realization
        {
            let mut engine = configured_check_build_engine(kernel_backed_engine);
            let evaluated = engine.load(program);
            if has_representation_within {
                // Record deviation during tessellation.
                engine.set_capture_repr_tol(true);
            }
            if has_geometric_conforms || has_dfm_rule || needs_realization {
                // Realize BEFORE tessellate_realizations; the BuildResult is captured (note §2).
                build_result = Some(engine.realize_for_check(&evaluated));
            }
            if has_representation_within {
                // Populate `achieved_repr_tol`. Does not touch
                // `realization_handles`, so the build handles above survive.
                engine.tessellate_realizations(&evaluated);
            }
            if has_thickness_dfm {
                // The thickness arm of measure_dfm_rules needs the SDF; a registry without
                // openvdb makes this a no-op (note §2, §3).
                engine.ensure_openvdb_kernel();
            }
            // check() reads each map a side effect above populated (note §2).
            let result = engine.check(&evaluated);
            (result, take_deviation_readout(&engine))
        } else {
            // Lightweight arm: no geometry kernel, no tessellation (C2).
            let mut engine = configured_check_build_engine(kernel_less_engine);
            let evaluated = engine.load(program);
            let result = engine.check(&evaluated);
            (result, take_deviation_readout(&engine))
        };

        let mut result = result;
        // ORDER IS LOAD-BEARING: merge_post_build_verdicts, then drop_falsified_constraint_diagnostics, then merge_build_diagnostics (note §4; pinned by d2_pass_ordering_tests).
        merge_post_build_verdicts(&mut result, build_result.as_ref());

        let build_diagnostics: Vec<reify_core::Diagnostic> = drop_falsified_constraint_diagnostics(
            build_result
                .as_ref()
                .map(|b| b.diagnostics.as_slice())
                .unwrap_or(&[]),
            &result.constraint_results,
        );
        let merged_diagnostics = merge_build_diagnostics(&result.diagnostics, &build_diagnostics);

        let outcome = report_eval_output(
            &result.constraint_results,
            &merged_diagnostics,
            &mut std::io::stdout(),
            &mut std::io::stderr(),
        );
        if let Some(readout) = deviation_readout {
            report_achieved_deviations(readout, &mut std::io::stdout());
        }

        let exit = finish_check(
            &outcome,
            &result.constraint_results,
            strict,
            &mut std::io::stdout(),
            &mut std::io::stderr(),
        );

        // INV-SF-2 gate over the MERGED list, after finish_check: only the exit code escalates (note §4).
        if has_error_diagnostic(&merged_diagnostics) {
            return ExitCode::FAILURE;
        }

        exit
    } else {
        // --purpose: sub-path (c), check_constraints_with_values over the front end's values (note §5).

        // Parse all --purpose values up front so a malformed value fails
        // before we touch the engine.
        let mut activations: Vec<PurposeActivation> = Vec::with_capacity(purpose_values.len());
        for value in &purpose_values {
            match parse_purpose_flag(value) {
                Ok(a) => activations.push(a),
                Err(e) => {
                    eprintln!("Error: {}", e);
                    return ExitCode::FAILURE;
                }
            }
        }

        // D1 item 2: geometry routing as under `reify eval` (note §5). The engine outlives
        // this destructure: purpose activation and checking run on it below.
        let FrontEnd {
            values,
            diagnostics: front_end_diagnostics,
            mut engine,
            evaluated,
            realized,
        } = geometry_routed_front_end(program, configured_check_build_engine);

        // Activate each purpose in flag order; one check_constraints_with_values
        // call after the loop collects results for ALL injected constraints.
        for activation in &activations {
            // A bare single binding (`name=entity`) takes the activate_purpose shim (C6); any
            // other form goes through activate_purpose_with_bindings for C2/C3 validation.
            let is_bare_single =
                activation.bindings.len() == 1 && activation.bindings[0].param.is_none();

            if is_bare_single {
                engine.activate_purpose(&activation.name, &activation.bindings[0].entity);

                // activate_purpose is silent on every failure mode; is_purpose_active is the
                // only signal, so a false result surfaces them all.
                if !engine.is_purpose_active(&activation.name) {
                    eprintln!(
                        "Error: could not activate purpose '{}' (no such purpose in the file, or it requires per-param bindings)",
                        activation.name
                    );
                    return ExitCode::FAILURE;
                }
            } else {
                // Every binding must name its param, or an empty param reaches the engine;
                // parse_purpose_flag already rejects this, the guard keeps cmd_check self-consistent.
                if activation.bindings.iter().any(|b| b.param.is_none()) {
                    eprintln!(
                        "Error: purpose '{}' has multiple bindings; name every parameter (e.g. 'part:PartA,envelope:BoxB')",
                        activation.name
                    );
                    return ExitCode::FAILURE;
                }
                let pairs: Vec<(String, String)> = activation
                    .bindings
                    .iter()
                    .map(|b| (b.param.clone().unwrap_or_default(), b.entity.clone()))
                    .collect();
                if let Err(e) = engine.activate_purpose_with_bindings(&activation.name, &pairs) {
                    eprintln!("Error: {e}");
                    return ExitCode::FAILURE;
                }
            }
        }

        // No verdict merge here: check_constraints_with_values never re-runs eval (note §5).
        let (constraint_results, check_diags) =
            match engine.check_constraints_with_values(&values) {
                Ok(v) => v,
                Err(e) => {
                    eprintln!("Error: {}", e);
                    return ExitCode::FAILURE;
                }
            };

        // GD&T legality, computed here because the realized arm withdraws its copy below (note §5).
        let gdt_diagnostics = engine.run_gdt_check_passes(&evaluated, &values);

        // Front-end diagnostics first, then check diagnostics — chronological order.
        let mut diagnostics = if realized {
            // D2 on sub-path (c): drop-falsified, strip, dedup, merge, in that order (note §5).
            let front_end_diagnostics =
                drop_falsified_constraint_diagnostics(&front_end_diagnostics, &constraint_results);
            let realization_only =
                strip_diagnostics_reproduced_by(&front_end_diagnostics, &gdt_diagnostics);
            let deduped_build = dedup_diagnostics(&realization_only);
            merge_build_diagnostics(&deduped_build, &check_diags)
        } else {
            // Not realized: plain chronological concatenation, never deduped (note §5).
            let mut d = front_end_diagnostics.clone();
            d.extend(check_diags);
            d
        };

        // Both arms append the one authoritative GD&T run, so multiplicity is right (note §5).
        diagnostics.extend(gdt_diagnostics);

        let outcome = report_eval_output(
            &constraint_results,
            &diagnostics,
            &mut std::io::stdout(),
            &mut std::io::stderr(),
        );

        // Same summary + exit-code mapping as the no-purpose sub-paths.
        let exit = finish_check(
            &outcome,
            &constraint_results,
            strict,
            &mut std::io::stdout(),
            &mut std::io::stderr(),
        );

        // INV-SF-2: the same gate as sub-path (b), after finish_check (note §4, §5).
        if has_error_diagnostic(&diagnostics) {
            return ExitCode::FAILURE;
        }

        exit
    }
}

#[cfg(test)]
mod routing_precondition_tests {
    use reify_compiler::CompiledModule;
    use reify_compiler::cfg::CfgSet;

    use crate::module_capabilities::{
        module_has_dfm_rule, module_has_geometric_conforms, module_has_geometry,
        module_has_representation_within,
    };

    type RoutingKind = fn(&CompiledModule) -> bool;

    /// The datum-only fixtures `cli_check_driver_parity` drives through
    /// `reify check`.
    const DATUM_ONLY_RELATE_FIXTURES: [&str; 4] = [
        "relate_conflict_datum_only.ri",
        "relate_static_violated_datum_only.ri",
        "relate_static_ok_datum_only.ri",
        "relate_static_violated_datum_only_purpose.ri",
    ];

    /// Those CLI tests discriminate the relations half of
    /// `module_needs_realization` only while no other routing kind claims the
    /// fixtures: if one did, they would stay green with relations dropped from
    /// it.
    #[test]
    fn datum_only_relate_fixtures_route_on_has_relations_alone() {
        let other_kinds: [(&str, RoutingKind); 4] = [
            (
                "module_has_geometric_conforms",
                module_has_geometric_conforms,
            ),
            (
                "module_has_representation_within",
                module_has_representation_within,
            ),
            ("module_has_dfm_rule", module_has_dfm_rule),
            ("module_has_geometry", module_has_geometry),
        ];
        for fixture in DATUM_ONLY_RELATE_FIXTURES {
            let path = format!("{}/tests/fixtures/{fixture}", env!("CARGO_MANIFEST_DIR"));
            let program = crate::parse_and_prepare_program(&path, &CfgSet::default())
                .unwrap_or_else(|code| panic!("{fixture} must compile, got exit {code:?}"));
            let module = program.evaluated();
            assert!(
                reify_eval::relate_solve::module_declares_relations(module),
                "{fixture} must declare relations"
            );
            for (name, claims) in other_kinds {
                assert!(!claims(module), "{name} must not claim {fixture}");
            }
        }
    }
}
