//! The rung ratchet: the migration ledger of the unfaithful test-support
//! rungs (spec-conformance ο, task #6908).

#[cfg(test)]
mod tests {
    use super::*;

    const LOUD: &[&str] = &[
        "bootstrap_compile_source",
        "bootstrap_compile_source_with_stdlib",
        "bootstrap_make_engine",
    ];
    const LEGACY: &[&str] = &["compile_source", "make_engine"];

    fn names() -> Names {
        Names::new(LOUD, LEGACY)
    }

    fn census_of(files: &[(&str, &str)]) -> Census {
        census(files, &names())
    }

    fn loud(c: &Census, path: &str, name: &str) -> usize {
        c.file(path)
            .map_or(0, |f| f.loud.get(name).copied().unwrap_or(0))
    }

    fn legacy(c: &Census, path: &str, name: &str) -> usize {
        c.file(path)
            .map_or(0, |f| f.legacy.get(name).copied().unwrap_or(0))
    }

    fn baseline(text: &str) -> Baseline {
        Baseline::parse(text).unwrap_or_else(|e| panic!("{e}"))
    }

    fn lanes(report: &Report) -> Vec<(Lane, String)> {
        report
            .violations
            .iter()
            .map(|v| (v.lane, v.file.clone()))
            .collect()
    }

    const A: &str = "crates/x/tests/a.rs";
    const B: &str = "crates/x/tests/b.rs";

    const CALLS_LOUD: &str = "use reify_test_support::*;\n\n#[test]\nfn t() {\n    let m = bootstrap_compile_source(\"structure def S {}\");\n    assert!(m.diagnostics.is_empty());\n}\n";
    const CALLS_LEGACY: &str = "use reify_test_support::*;\n\n#[test]\nfn t() {\n    let m = compile_source(\"structure def S {}\");\n    assert!(m.diagnostics.is_empty());\n}\n";
    const CALLS_NOTHING: &str =
        "use reify_test_support::check_faithful;\n\n#[test]\nfn t() {\n    let c = check_faithful::check_source_as(\"m\", \"module m\");\n    assert!(c.diagnostics.is_empty());\n}\n";

    // ---- census -------------------------------------------------------

    #[test]
    fn census_counts_code_view_identifier_tokens_of_a_loud_name() {
        let text = "fn t() {\n    let a = bootstrap_compile_source(X); let b = bootstrap_compile_source(Y);\n    let e = bootstrap_make_engine();\n}\n";
        let c = census_of(&[(A, text)]);
        assert_eq!(loud(&c, A, "bootstrap_compile_source"), 2);
        assert_eq!(loud(&c, A, "bootstrap_make_engine"), 1);
        assert_eq!(loud(&c, A, "bootstrap_compile_source_with_stdlib"), 0);
    }

    #[test]
    fn mentions_in_comments_doc_comments_and_strings_do_not_count() {
        let text = "//! bootstrap_compile_source in an inner doc\n/// bootstrap_compile_source in a doc\n// bootstrap_compile_source in a comment\n/* bootstrap_compile_source\n   in a block */\nfn t() {\n    let s = \"bootstrap_compile_source(x)\";\n    let r = r#\"bootstrap_compile_source\"#;\n    let n = compile_source_note; // compile_source\n}\n";
        let c = census_of(&[(A, text)]);
        assert_eq!(loud(&c, A, "bootstrap_compile_source"), 0);
        assert_eq!(legacy(&c, A, "compile_source"), 0);
        // Control: the same file with one real call counts exactly one.
        let called = format!("{text}fn u() {{ bootstrap_compile_source(X); }}\n");
        let c = census_of(&[(A, &called)]);
        assert_eq!(loud(&c, A, "bootstrap_compile_source"), 1);
    }

    #[test]
    fn a_longer_identifier_is_not_a_shorter_rungs_token() {
        let text = "fn t() {\n    bootstrap_compile_source_with_stdlib(X);\n    xbootstrap_compile_source(Y);\n    compile_source_with_stdlib(Z);\n}\n";
        let c = census_of(&[(A, text)]);
        assert_eq!(loud(&c, A, "bootstrap_compile_source"), 0);
        assert_eq!(loud(&c, A, "bootstrap_compile_source_with_stdlib"), 1);
        assert_eq!(legacy(&c, A, "compile_source"), 0);
    }

    #[test]
    fn a_legacy_name_the_file_defines_itself_is_local_not_the_alias() {
        let shadowing = "fn compile_source(src: &str) -> CompiledModule {\n    reify_compiler::compile(src)\n}\n\n#[test]\nfn t() {\n    compile_source(\"x\");\n    compile_source(\"y\");\n}\n";
        let c = census_of(&[(A, shadowing)]);
        assert_eq!(legacy(&c, A, "compile_source"), 0);
        // ...but a path through reify_test_support is still the alias.
        let through = format!("{shadowing}fn u() {{ reify_test_support::compile_source(\"z\"); }}\n");
        let c = census_of(&[(A, &through)]);
        assert_eq!(legacy(&c, A, "compile_source"), 1);
        // Control: without the local definition every call is the alias.
        let c = census_of(&[(A, CALLS_LEGACY)]);
        assert_eq!(legacy(&c, A, "compile_source"), 1);
    }

    #[test]
    fn a_legacy_name_reached_through_another_module_is_not_the_alias() {
        let text = "mod common;\nuse common::make_engine;\n\n#[test]\nfn t() {\n    let e = make_engine();\n    let f = common::make_engine();\n}\n";
        let c = census_of(&[(A, text)]);
        assert_eq!(legacy(&c, A, "make_engine"), 0);
        let qualified = "fn t() {\n    let e = reify_test_support::make_engine();\n}\n";
        let c = census_of(&[(A, qualified)]);
        assert_eq!(legacy(&c, A, "make_engine"), 1);
    }

    #[test]
    fn files_where_the_rungs_are_defined_are_never_census_subjects() {
        let path = format!("{DEFINING_DIR}compile.rs");
        let c = census_of(&[(&path, CALLS_LOUD), (A, CALLS_LOUD)]);
        assert!(c.file(&path).is_none(), "{path} is the rungs' own home");
        assert_eq!(loud(&c, A, "bootstrap_compile_source"), 1);
    }

    // ---- baseline grammar ---------------------------------------------

    #[test]
    fn baseline_rows_are_paths_with_an_optional_legacy_names_field() {
        let b = baseline(
            "# a comment\n\ncrates/x/tests/a.rs\n   # indented comment\ncrates/x/tests/b.rs :: legacy-names\n",
        );
        assert_eq!(
            b.rows,
            vec![
                Row {
                    path: A.to_string(),
                    legacy_names: false
                },
                Row {
                    path: B.to_string(),
                    legacy_names: true
                },
            ]
        );
    }

    #[test]
    fn render_sorts_rows_bytewise_and_round_trips() {
        let b = Baseline {
            rows: vec![
                Row {
                    path: "crates/a/tests/z.rs".to_string(),
                    legacy_names: true,
                },
                Row {
                    path: "crates/B/tests/y.rs".to_string(),
                    legacy_names: false,
                },
                Row {
                    path: "crates/a/tests/_u.rs".to_string(),
                    legacy_names: false,
                },
            ],
        };
        let text = b.render();
        let paths: Vec<&str> = text
            .lines()
            .filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#'))
            .collect();
        assert_eq!(
            paths,
            [
                "crates/B/tests/y.rs",
                "crates/a/tests/_u.rs",
                "crates/a/tests/z.rs :: legacy-names",
            ],
            "LC_ALL=C order: uppercase before underscore before lowercase"
        );
        let again = baseline(&text);
        assert_eq!(again.render(), text);
        assert_eq!(again.rows.len(), 3);
    }

    #[test]
    fn a_malformed_row_is_a_parse_error_naming_its_line() {
        for (bad, line) in [
            ("crates/x/tests/a.rs :: bogus\n", 1),
            ("# c\ncrates/x/tests/a.rs ::\n", 2),
            ("crates/x/tests/a.rs\ncrates/x/tests/a.rs\n", 2),
            ("crates/x/tests/b.rs\ncrates/x/tests/a.rs\n", 2),
            ("crates/x/tests/a b.rs\n", 1),
            ("crates/x/tests/a.rs :: legacy-names :: x\n", 1),
        ] {
            let err = Baseline::parse(bad).expect_err(bad);
            assert!(err.contains(&format!("line {line}")), "{bad:?}: {err}");
        }
    }

    // ---- lanes --------------------------------------------------------

    #[test]
    fn lane_a_a_file_outside_the_baseline_calling_a_loud_rung_is_a_violation() {
        let c = census_of(&[(A, CALLS_LOUD)]);
        let report = check(&c, &baseline(""));
        assert_eq!(lanes(&report), [(Lane::NewFile, A.to_string())]);
        assert!(
            report.violations[0].why.contains("bootstrap_compile_source"),
            "{}",
            report.violations[0].why
        );
        // Control: the same file with a row is clean.
        let report = check(&c, &baseline(&format!("{A}\n")));
        assert!(report.is_clean(), "{}", report.render());
        // Control: a file calling no rung needs no row.
        let report = check(&census_of(&[(B, CALLS_NOTHING)]), &baseline(""));
        assert!(report.is_clean(), "{}", report.render());
    }

    #[test]
    fn lane_b_a_row_whose_file_no_longer_calls_a_rung_is_stale() {
        let c = census_of(&[(A, CALLS_NOTHING), (B, CALLS_LOUD)]);
        let report = check(&c, &baseline(&format!("{A}\n{B}\n")));
        assert_eq!(lanes(&report), [(Lane::StaleRow, A.to_string())]);
        // A row for a file that is gone altogether is stale too.
        let report = check(&census_of(&[(B, CALLS_LOUD)]), &baseline(&format!("{A}\n{B}\n")));
        assert_eq!(lanes(&report), [(Lane::StaleRow, A.to_string())]);
        // Control.
        let report = check(&c, &baseline(&format!("{B}\n")));
        assert!(report.is_clean(), "{}", report.render());
    }

    #[test]
    fn lane_c_a_legacy_name_needs_a_legacy_names_row() {
        let c = census_of(&[(A, CALLS_LEGACY)]);
        for text in [String::new(), format!("{A}\n")] {
            let report = check(&c, &baseline(&text));
            assert_eq!(
                lanes(&report),
                [(Lane::LegacyName, A.to_string())],
                "baseline {text:?}"
            );
            assert!(
                report.violations[0].why.contains("compile_source"),
                "{}",
                report.violations[0].why
            );
        }
        // Control.
        let report = check(&c, &baseline(&format!("{A} :: legacy-names\n")));
        assert!(report.is_clean(), "{}", report.render());
    }

    #[test]
    fn lane_c_a_legacy_names_marker_whose_file_dropped_the_names_is_stale() {
        let c = census_of(&[(A, CALLS_LOUD)]);
        let report = check(&c, &baseline(&format!("{A} :: legacy-names\n")));
        assert_eq!(lanes(&report), [(Lane::StaleLegacyMarker, A.to_string())]);
    }

    #[test]
    fn lane_d_the_allow_marker_exempts_a_file_and_needs_a_reason() {
        let allowed = format!(
            "// bootstrap-rung:allow — exercises the stub checker on purpose\n{CALLS_LOUD}"
        );
        let report = check(&census_of(&[(A, &allowed)]), &baseline(""));
        assert!(report.is_clean(), "{}", report.render());

        for marker in [
            "// bootstrap-rung:allow\n",
            "// bootstrap-rung:allow —   \n",
            "// bootstrap-rung:allow:\n",
        ] {
            let empty = format!("{marker}{CALLS_LOUD}");
            let report = check(&census_of(&[(A, &empty)]), &baseline(""));
            let got = lanes(&report);
            assert!(
                got.contains(&(Lane::EmptyAllowReason, A.to_string())),
                "{marker:?}: {got:?}"
            );
            assert!(
                got.contains(&(Lane::NewFile, A.to_string())),
                "an empty marker exempts nothing: {marker:?}: {got:?}"
            );
        }
    }

    #[test]
    fn a_marker_inside_a_string_literal_is_not_a_marker() {
        let text = format!(
            "fn seed() -> &'static str {{\n    \"// bootstrap-rung:allow\\n\"\n}}\n{CALLS_LOUD}"
        );
        let report = check(&census_of(&[(A, &text)]), &baseline(""));
        assert_eq!(lanes(&report), [(Lane::NewFile, A.to_string())]);
    }

    // ---- regeneration -------------------------------------------------

    #[test]
    fn shrunk_drops_stale_rows_and_markers_and_never_adds() {
        let c = census_of(&[(A, CALLS_LOUD), (B, CALLS_NOTHING), ("crates/x/tests/new.rs", CALLS_LOUD)]);
        let b = baseline(&format!("{A} :: legacy-names\n{B}\n"));
        assert_eq!(
            shrunk(&c, &b).rows,
            [Row {
                path: A.to_string(),
                legacy_names: false
            }]
        );
        // A legacy call never gains a marker by shrinking.
        let c = census_of(&[(A, CALLS_LEGACY)]);
        let b = baseline(&format!("{A}\n"));
        assert_eq!(shrunk(&c, &b), b);
    }

    #[test]
    fn seeded_renders_the_whole_census() {
        let allowed = format!("// bootstrap-rung:allow — internals\n{CALLS_LOUD}");
        let c = census_of(&[
            (A, CALLS_LOUD),
            (B, CALLS_LEGACY),
            ("crates/x/tests/c.rs", CALLS_NOTHING),
            ("crates/x/tests/d.rs", &allowed),
        ]);
        assert_eq!(
            seeded(&c).rows,
            [
                Row {
                    path: A.to_string(),
                    legacy_names: false
                },
                Row {
                    path: B.to_string(),
                    legacy_names: true
                },
            ]
        );
        assert!(check(&c, &seeded(&c)).is_clean());
    }

    #[test]
    fn admitted_new_adds_unbaselined_loud_files_but_never_a_legacy_marker() {
        let c = census_of(&[(A, CALLS_LOUD), (B, CALLS_LEGACY)]);
        let admitted = admitted_new(&c, &baseline(""));
        assert_eq!(
            admitted.rows,
            [
                Row {
                    path: A.to_string(),
                    legacy_names: false
                },
                Row {
                    path: B.to_string(),
                    legacy_names: false
                },
            ]
        );
        let report = check(&c, &admitted);
        assert_eq!(lanes(&report), [(Lane::LegacyName, B.to_string())]);
    }

    #[test]
    fn the_report_counts_every_lane_then_lists_each_violation() {
        let empty = format!("// bootstrap-rung:allow\n{CALLS_NOTHING}");
        let c = census_of(&[(A, CALLS_LOUD), (B, &empty)]);
        let text = check(&c, &baseline("crates/x/tests/gone.rs\n")).render();
        for lane in Lane::ALL {
            assert!(text.contains(&format!("{}=", lane.label())), "{lane:?}: {text}");
        }
        for line in [
            format!("violation: new-file: {A} -- "),
            format!("violation: empty-allow-reason: {B} -- "),
            "violation: stale-row: crates/x/tests/gone.rs -- ".to_string(),
        ] {
            assert!(text.contains(&line), "missing {line:?}: {text}");
        }
        assert!(check(&census_of(&[]), &baseline("")).is_clean());
    }
}
