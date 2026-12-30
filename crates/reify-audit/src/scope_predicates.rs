#[cfg(test)]
mod tests {
    use super::*;

    /// A small valid file, one `(header, body)` per table.
    const VALID: &[(&str, &str)] = &[
        (
            "[ptodo]",
            r#"swept_extensions = [
    { extension = ".rs", language = "rust" },
    { extension = ".sh", language = "hash-comment" },
]"#,
        ),
        (
            "[test_path]",
            r#"contains = ["/tests/", ".test."]
ends_with = ["_test.rs", "/tests.rs", "_tests.rs", "/tests", "_tests"]
examples_inside = ["tests/a.rs"]
examples_outside = ["src/a.rs"]"#,
        ),
        ("[pdiag]", r#"baseline = "crates/x/pdiag.txt""#),
        ("[pdiag.swept]", ANY_SCOPE),
        (
            "[pdoccover]",
            r#"census = ["crates/x/src/names.rs"]
baseline = "crates/x/pdoccover.txt""#,
        ),
        ("[pdoccover.chunks]", ANY_SCOPE),
        ("[[pdoccover.oracle]]", ANY_SCOPE),
        ("[pdrop]", r#"baseline = "crates/x/pdrop.txt""#),
        ("[stdlib_census]", ANY_SCOPE),
        ("[declaration_scope]", ANY_SCOPE),
    ];

    const ANY_SCOPE: &str = r#"roots = ["src/"]
extensions = [".rs"]
examples_inside = ["src/a.rs"]
examples_outside = ["docs/a.rs"]"#;

    /// [`VALID`] with the body of the table `header` opens replaced.
    fn with(header: &str, body: &str) -> String {
        assert!(
            VALID.iter().any(|(h, _)| *h == header),
            "{header} is a table of the valid text"
        );
        VALID
            .iter()
            .map(|&(h, valid)| format!("{h}\n{}\n", if h == header { body } else { valid }))
            .collect()
    }

    fn refused(header: &str, body: &str) -> ScopePredicatesError {
        ScopePredicates::parse(&with(header, body)).expect_err("the text breaks an invariant")
    }

    /// The path scope `rules` declares, given one path it holds.
    fn scope(rules: &str, inside: &str) -> PathScope {
        let body =
            format!("{rules}\nexamples_inside = [\"{inside}\"]\nexamples_outside = [\"nowhere\"]");
        ScopePredicates::parse(&with("[stdlib_census]", &body))
            .expect("the rules are valid")
            .stdlib_census
    }

    fn assert_scope(scope: &PathScope, inside: &[&str], outside: &[&str]) {
        for path in inside {
            assert!(scope.contains(path), "{path} is inside");
        }
        for path in outside {
            assert!(!scope.contains(path), "{path} is outside");
        }
    }

    // -- grammar ------------------------------------------------------------

    #[test]
    fn a_literal_root_is_a_string_prefix() {
        assert_scope(
            &scope("roots = [\"a/b/\"]\nextensions = [\".rs\"]", "a/b/c.rs"),
            &["a/b/c.rs", "a/b/c/d.rs"],
            &["a/bc.rs", "a/b.rs", "x/a/b/c.rs", "a//b/c.rs"],
        );
    }

    #[test]
    fn a_star_root_segment_stands_for_exactly_one_segment() {
        assert_scope(
            &scope(
                "roots = [\"crates/*/src/\"]\nextensions = [\".rs\"]",
                "crates/x/src/a.rs",
            ),
            &[
                "crates/x/src/a.rs",
                "crates/x/src/deep/a.rs",
                "crates//src/a.rs",
            ],
            &[
                "crates/x/y/src/a.rs",
                "crates/src/a.rs",
                "crates/x/src.rs",
                "crates/x/src",
            ],
        );
    }

    #[test]
    fn an_extension_anchors_at_the_end_of_the_path() {
        assert_scope(
            &scope(
                "roots = [\"a/\"]\nextensions = [\".rs\", \".ri\"]",
                "a/b.rs",
            ),
            &["a/b.rs", "a/b.ri", "a/b.x.rs"],
            &["a/b.rs.orig", "a/b.rs/c", "a/b.RS", "a/brs"],
        );
    }

    #[test]
    fn an_excluded_prefix_is_a_string_prefix() {
        assert_scope(
            &scope(
                "roots = [\"a/\"]\nextensions = [\".rs\"]\nexclude_prefixes = [\"a/no/\"]",
                "a/b.rs",
            ),
            &["a/b.rs", "a/not/b.rs", "a/x/a/no/b.rs"],
            &["a/no/b.rs"],
        );
    }

    #[test]
    fn test_paths_are_outside_only_a_scope_that_excludes_them() {
        let rules = "roots = [\"a/\"]\nextensions = [\".rs\"]";
        let test_path = "a/tests/b.rs";
        assert_scope(&scope(rules, "a/b.rs"), &["a/b.rs", test_path], &[]);
        assert_scope(
            &scope(&format!("{rules}\nexclude_test_paths = false"), "a/b.rs"),
            &["a/b.rs", test_path],
            &[],
        );
        assert_scope(
            &scope(&format!("{rules}\nexclude_test_paths = true"), "a/b.rs"),
            &["a/b.rs"],
            &[test_path],
        );
    }

    #[test]
    fn test_path_entries_are_tested_against_the_path_with_a_leading_slash() {
        let rule = ScopePredicates::parse(&with("[pdrop]", "baseline = \"b.txt\""))
            .expect("the valid text parses")
            .test_path;
        for path in [
            "tests/foo.rs",
            "crates/x/tests/a.rs",
            "crates/x/src/foo/tests.rs",
            "x_tests.rs",
            "crates/x/tests",
            "crates/x/src/foo_tests",
        ] {
            assert!(rule.holds(path), "{path} is a test path");
        }
        for path in ["crates/x/src/tests_support.rs", "latest.rs", "tests.rs.rs"] {
            assert!(!rule.holds(path), "{path} is not a test path");
        }
    }

    #[test]
    fn a_ptodo_extension_is_matched_case_insensitively() {
        let ptodo = ScopePredicates::parse(&with("[pdrop]", "baseline = \"b.txt\""))
            .expect("the valid text parses")
            .ptodo;
        assert_eq!(ptodo.language_of("a.rs"), Some(SweptLang::Rust));
        assert_eq!(ptodo.language_of("X.RS"), Some(SweptLang::Rust));
        assert_eq!(ptodo.language_of("d/a.Sh"), Some(SweptLang::HashComment));
        assert_eq!(ptodo.language_of("a.md"), None);
        assert_eq!(ptodo.language_of("a.rs.orig"), None);
    }

    // -- refusals -----------------------------------------------------------

    /// The line and message of a refusal the TOML schema itself makes.
    fn schema_refusal(text: &str) -> (Option<usize>, String) {
        match ScopePredicates::parse(text) {
            Err(ScopePredicatesError::Toml { line, message }) => (line, message),
            other => panic!("expected a schema refusal, got {other:?}"),
        }
    }

    #[test]
    fn a_text_outside_the_schema_is_refused() {
        assert_eq!(schema_refusal("[ptodo\n").0, Some(1));

        let (_, message) = schema_refusal(&with("[pdrop]", ""));
        assert!(message.contains("baseline"), "{message}");

        let text = with("[pdrop]", "baseline = \"b.txt\"\nledger = \"c.txt\"");
        let line = text.lines().position(|l| l.starts_with("ledger")).unwrap() + 1;
        let (at, message) = schema_refusal(&text);
        assert_eq!(at, Some(line));
        assert!(message.contains("ledger"), "{message}");

        let (_, message) = schema_refusal(&with(
            "[ptodo]",
            r#"swept_extensions = [{ extension = ".rs", language = "cobol" }]"#,
        ));
        assert!(message.contains("cobol"), "{message}");
    }

    #[test]
    fn a_root_that_is_not_a_repo_relative_directory_of_whole_segments_is_refused() {
        for root in ["src", "", "/src/", "/", "cr*tes/", "crates/x*/src/", "**/"] {
            let body = ANY_SCOPE.replace("\"src/\"", &format!("\"{root}\""));
            assert_eq!(
                refused("[pdiag.swept]", &body),
                ScopePredicatesError::Root {
                    table: "pdiag.swept".to_string(),
                    root: root.to_string(),
                }
            );
        }
    }

    #[test]
    fn an_empty_list_is_refused_by_table_and_key() {
        for (header, table, key, valid) in [
            ("[pdiag.swept]", "pdiag.swept", "roots", ANY_SCOPE),
            (
                "[pdoccover.chunks]",
                "pdoccover.chunks",
                "extensions",
                ANY_SCOPE,
            ),
            (
                "[stdlib_census]",
                "stdlib_census",
                "examples_inside",
                ANY_SCOPE,
            ),
            (
                "[declaration_scope]",
                "declaration_scope",
                "examples_outside",
                ANY_SCOPE,
            ),
            ("[test_path]", "test_path", "contains", VALID[1].1),
            ("[test_path]", "test_path", "ends_with", VALID[1].1),
            ("[test_path]", "test_path", "examples_inside", VALID[1].1),
            ("[test_path]", "test_path", "examples_outside", VALID[1].1),
        ] {
            let body: String = valid
                .lines()
                .map(|line| match line.starts_with(&format!("{key} = ")) {
                    true => format!("{key} = []\n"),
                    false => format!("{line}\n"),
                })
                .collect();
            assert_eq!(
                refused(header, &body),
                ScopePredicatesError::EmptyList {
                    table: table.to_string(),
                    key,
                }
            );
        }
        assert_eq!(
            refused("[ptodo]", "swept_extensions = []"),
            ScopePredicatesError::EmptyList {
                table: "ptodo".to_string(),
                key: "swept_extensions",
            }
        );
        assert_eq!(
            refused("[pdoccover]", "census = []\nbaseline = \"b.txt\""),
            ScopePredicatesError::EmptyList {
                table: "pdoccover".to_string(),
                key: "census",
            }
        );
    }

    #[test]
    fn an_extension_that_is_not_one_dotted_suffix_is_refused() {
        for extension in ["rs", ".", "", ".d.ts", "./rs"] {
            assert_eq!(
                refused(
                    "[pdoccover.chunks]",
                    &ANY_SCOPE.replace("\".rs\"", &format!("\"{extension}\"")),
                ),
                ScopePredicatesError::Extension {
                    table: "pdoccover.chunks".to_string(),
                    extension: extension.to_string(),
                }
            );
            assert_eq!(
                refused(
                    "[ptodo]",
                    &format!(
                        r#"swept_extensions = [{{ extension = "{extension}", language = "rust" }}]"#
                    ),
                ),
                ScopePredicatesError::Extension {
                    table: "ptodo".to_string(),
                    extension: extension.to_string(),
                }
            );
        }
    }

    #[test]
    fn a_ptodo_extension_that_is_upper_case_or_listed_twice_is_refused() {
        assert_eq!(
            refused(
                "[ptodo]",
                r#"swept_extensions = [{ extension = ".Rs", language = "rust" }]"#
            ),
            ScopePredicatesError::ExtensionNotLowerCase(".Rs".to_string())
        );
        assert_eq!(
            refused(
                "[ptodo]",
                r#"swept_extensions = [
    { extension = ".rs", language = "rust" },
    { extension = ".rs", language = "slash-comment" },
]"#
            ),
            ScopePredicatesError::ExtensionListedTwice(".rs".to_string())
        );
    }

    #[test]
    fn a_ledger_or_census_path_that_names_no_one_file_is_refused() {
        for path in ["", "/a.txt", "a/", "a/*.txt"] {
            for (header, body, key) in [
                (
                    "[pdiag]",
                    format!("baseline = \"{path}\""),
                    "pdiag.baseline",
                ),
                (
                    "[pdrop]",
                    format!("baseline = \"{path}\""),
                    "pdrop.baseline",
                ),
                (
                    "[pdoccover]",
                    format!("census = [\"a.rs\"]\nbaseline = \"{path}\""),
                    "pdoccover.baseline",
                ),
                (
                    "[pdoccover]",
                    format!("census = [\"a.rs\", \"{path}\"]\nbaseline = \"b.txt\""),
                    "pdoccover.census",
                ),
            ] {
                assert_eq!(
                    refused(header, &body),
                    ScopePredicatesError::FilePath {
                        key,
                        path: path.to_string(),
                    }
                );
            }
        }
    }

    #[test]
    fn an_example_its_table_contradicts_is_refused() {
        let inside = ANY_SCOPE.replace("[\"src/a.rs\"]", "[\"src/a.rs\", \"docs/b.rs\"]");
        assert_eq!(
            refused(
                "[[pdoccover.oracle]]",
                &format!("{ANY_SCOPE}\n[[pdoccover.oracle]]\n{inside}")
            ),
            ScopePredicatesError::ExampleOutside {
                table: "pdoccover.oracle[1]".to_string(),
                path: "docs/b.rs".to_string(),
            }
        );
        let outside = ANY_SCOPE.replace("[\"docs/a.rs\"]", "[\"docs/a.rs\", \"src/b.rs\"]");
        assert_eq!(
            refused("[declaration_scope]", &outside),
            ScopePredicatesError::ExampleInside {
                table: "declaration_scope".to_string(),
                path: "src/b.rs".to_string(),
            }
        );
        let test_path = VALID[1].1;
        assert_eq!(
            refused(
                "[test_path]",
                &test_path.replace("\"tests/a.rs\"", "\"a.rs\"")
            ),
            ScopePredicatesError::ExampleOutside {
                table: "test_path".to_string(),
                path: "a.rs".to_string(),
            }
        );
        assert_eq!(
            refused(
                "[test_path]",
                &test_path.replace("\"src/a.rs\"", "\"src/tests\"")
            ),
            ScopePredicatesError::ExampleInside {
                table: "test_path".to_string(),
                path: "src/tests".to_string(),
            }
        );
    }

    #[test]
    fn a_refusal_names_the_file_and_the_offending_value() {
        let error = refused("[pdiag]", "baseline = \"a/\"");
        let shown = error.to_string();
        for needle in [
            "crates/reify-audit/scope-predicates.toml",
            "pdiag.baseline",
            "`a/`",
        ] {
            assert!(shown.contains(needle), "{shown:?} names {needle}");
        }
    }

    // -- the embedded file is what each detector applies ----------------------

    /// The embedded file as written, with the paths and examples that
    /// [`ScopePredicates`] checks and does not keep.
    fn embedded() -> ScopeFile {
        toml::from_str(EMBEDDED).expect("the embedded file fits the schema")
    }

    #[test]
    fn the_embedded_file_meets_every_invariant() {
        predicates();
    }

    #[test]
    fn the_embedded_paths_are_the_detectors_own() {
        let file = embedded();
        assert_eq!(file.pdiag.baseline, crate::pdiag::BASELINE_PATH);
        assert_eq!(
            file.pdoccover.census,
            crate::pdoccover::REGISTRY_CENSUS_PATHS
        );
        assert_eq!(
            file.pdoccover.baseline,
            crate::pdoccover_baseline::BASELINE_PATH
        );
        assert_eq!(file.pdrop.baseline, crate::pdrop_baseline::BASELINE_PATH);
        assert_eq!(
            file.pdoccover.chunks.roots,
            [crate::pdoccover::CHUNKS_PREFIX]
        );
        assert_eq!(
            file.stdlib_census.roots,
            [crate::stdlib_census::STDLIB_PREFIX]
        );
    }

    #[test]
    fn ptodo_sweeps_every_embedded_extension_in_its_language() {
        for row in embedded().ptodo.swept_extensions {
            for path in [
                format!("probe{}", row.extension),
                format!("probe{}", row.extension.to_uppercase()),
            ] {
                assert!(crate::ptodo::is_swept_ext(&path), "{path} is swept");
                assert_eq!(SweptLang::of_path(&path), Some(row.language), "{path}");
            }
        }
    }

    #[test]
    fn the_detectors_agree_with_the_embedded_examples() {
        fn assert_agrees(applies: fn(&str) -> bool, inside: &[String], outside: &[String]) {
            for path in inside {
                assert!(applies(path), "{path} is inside");
            }
            for path in outside {
                assert!(!applies(path), "{path} is outside");
            }
        }
        let file = embedded();
        assert_agrees(
            crate::pdiag::is_swept_path,
            &file.pdiag.swept.examples_inside,
            &file.pdiag.swept.examples_outside,
        );
        assert_agrees(
            crate::declaration_scope::in_scope,
            &file.declaration_scope.examples_inside,
            &file.declaration_scope.examples_outside,
        );
        assert_agrees(
            crate::source_shape::is_test_path,
            &file.test_path.examples_inside,
            &file.test_path.examples_outside,
        );
    }
}
