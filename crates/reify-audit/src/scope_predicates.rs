//! The paths each ratchet reads, parsed from `scope-predicates.toml`, the one
//! home reify-audit shares with the verify pipeline's selection. That file's
//! header gives the grammar. A detector keeps its own named predicate and
//! asks this module for the rule. The module imports nothing from the crate,
//! so any detector can read it without forming a cycle.

use serde::Deserialize;
use std::fmt;
use std::sync::LazyLock;

/// The shared file, named in every refusal.
const FILE: &str = "crates/reify-audit/scope-predicates.toml";
const EMBEDDED: &str = include_str!("../scope-predicates.toml");

/// The embedded file's predicates, parsed once.
///
/// # Panics
/// When the embedded file breaks an invariant.
pub(crate) fn predicates() -> &'static ScopePredicates {
    static PREDICATES: LazyLock<ScopePredicates> =
        LazyLock::new(|| ScopePredicates::parse(EMBEDDED).unwrap_or_else(|e| panic!("{e}")));
    &PREDICATES
}

// -- the file as written ----------------------------------------------------

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ScopeFile {
    ptodo: PtodoTable,
    test_path: TestPathTable,
    pdiag: PdiagTable,
    pdoccover: PdoccoverTable,
    pdrop: PdropTable,
    stdlib_census: PathScopeTable,
    declaration_scope: PathScopeTable,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PtodoTable {
    swept_extensions: Vec<SweptExtension>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SweptExtension {
    extension: String,
    language: SweptLang,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TestPathTable {
    contains: Vec<String>,
    ends_with: Vec<String>,
    examples_inside: Vec<String>,
    examples_outside: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PdiagTable {
    baseline: String,
    swept: PathScopeTable,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PdoccoverTable {
    census: Vec<String>,
    baseline: String,
    chunks: PathScopeTable,
    oracle: Vec<PathScopeTable>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PdropTable {
    baseline: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PathScopeTable {
    roots: Vec<String>,
    extensions: Vec<String>,
    #[serde(default)]
    exclude_prefixes: Vec<String>,
    #[serde(default)]
    exclude_test_paths: bool,
    examples_inside: Vec<String>,
    examples_outside: Vec<String>,
}

// -- the predicates ---------------------------------------------------------

/// The language a file PTODO sweeps is scanned as: which line-comment syntax
/// it has and whether the `.rs`-only lanes apply.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum SweptLang {
    /// `//` comments plus the Rust-only lanes: stub macros, `#[ignore]`, δ-A,
    /// δ-B and G-allow.
    Rust,
    /// `//` line comments, no Rust-only lane.
    SlashComment,
    /// `#` line comments.
    HashComment,
}

impl SweptLang {
    /// The language of `path`, or `None` when PTODO does not sweep it.
    pub(crate) fn of_path(path: &str) -> Option<SweptLang> {
        predicates().ptodo.language_of(path)
    }

    pub(crate) fn is_rust(self) -> bool {
        self == SweptLang::Rust
    }

    /// Whether the language writes line comments as `//`.
    pub(crate) fn has_slash_line_comments(self) -> bool {
        matches!(self, SweptLang::Rust | SweptLang::SlashComment)
    }
}

/// Every predicate the file declares. Built only by
/// [`ScopePredicates::parse`], so one that exists meets every invariant.
#[derive(Debug)]
pub(crate) struct ScopePredicates {
    pub(crate) ptodo: PtodoScope,
    pub(crate) test_path: TestPathRule,
    pub(crate) pdiag_swept: PathScope,
    pub(crate) pdoccover_chunks: PathScope,
    pub(crate) pdoccover_oracle: Vec<PathScope>,
    pub(crate) stdlib_census: PathScope,
    pub(crate) declaration_scope: PathScope,
}

impl ScopePredicates {
    pub(crate) fn parse(text: &str) -> Result<ScopePredicates, ScopePredicatesError> {
        let file: ScopeFile =
            toml::from_str(text).map_err(|e| ScopePredicatesError::from_toml(text, &e))?;
        check_file_path("pdiag.baseline", &file.pdiag.baseline)?;
        check_file_path("pdoccover.baseline", &file.pdoccover.baseline)?;
        check_file_path("pdrop.baseline", &file.pdrop.baseline)?;
        check_not_empty("pdoccover", "census", &file.pdoccover.census)?;
        for path in &file.pdoccover.census {
            check_file_path("pdoccover.census", path)?;
        }
        check_not_empty("pdoccover", "oracle", &file.pdoccover.oracle)?;

        let test_path = TestPathRule::from_table(file.test_path)?;
        let scope = |table, name: &str| PathScope::from_table(table, name, &test_path);
        Ok(ScopePredicates {
            ptodo: PtodoScope::from_table(file.ptodo)?,
            pdiag_swept: scope(file.pdiag.swept, "pdiag.swept")?,
            pdoccover_chunks: scope(file.pdoccover.chunks, "pdoccover.chunks")?,
            pdoccover_oracle: file
                .pdoccover
                .oracle
                .into_iter()
                .enumerate()
                .map(|(n, table)| scope(table, &format!("pdoccover.oracle[{n}]")))
                .collect::<Result<_, _>>()?,
            stdlib_census: scope(file.stdlib_census, "stdlib_census")?,
            declaration_scope: scope(file.declaration_scope, "declaration_scope")?,
            test_path,
        })
    }
}

/// The extensions PTODO sweeps, each with its language.
#[derive(Debug)]
pub(crate) struct PtodoScope(Vec<SweptExtension>);

impl PtodoScope {
    fn from_table(table: PtodoTable) -> Result<Self, ScopePredicatesError> {
        let rows = table.swept_extensions;
        check_not_empty("ptodo", "swept_extensions", &rows)?;
        for (n, SweptExtension { extension, .. }) in rows.iter().enumerate() {
            check_extension("ptodo", extension)?;
            if *extension != extension.to_lowercase() {
                return Err(ScopePredicatesError::ExtensionNotLowerCase(
                    extension.clone(),
                ));
            }
            if rows[..n].iter().any(|row| row.extension == *extension) {
                return Err(ScopePredicatesError::ExtensionListedTwice(
                    extension.clone(),
                ));
            }
        }
        Ok(PtodoScope(rows))
    }

    /// The language of `path` by its case-insensitive extension, or `None`
    /// when no row declares it.
    pub(crate) fn language_of(&self, path: &str) -> Option<SweptLang> {
        let path = path.to_lowercase();
        self.0
            .iter()
            .find(|row| path.ends_with(&row.extension))
            .map(|row| row.language)
    }
}

/// The `[test_path]` rule.
#[derive(Debug, Clone)]
pub(crate) struct TestPathRule {
    contains: Vec<String>,
    ends_with: Vec<String>,
}

impl TestPathRule {
    fn from_table(table: TestPathTable) -> Result<Self, ScopePredicatesError> {
        const TABLE: &str = "test_path";
        check_not_empty(TABLE, "contains", &table.contains)?;
        check_not_empty(TABLE, "ends_with", &table.ends_with)?;
        let rule = TestPathRule {
            contains: table.contains,
            ends_with: table.ends_with,
        };
        check_examples(
            TABLE,
            &table.examples_inside,
            &table.examples_outside,
            |path| rule.holds(path),
        )?;
        Ok(rule)
    }

    /// Whether the repo-root-relative `path` is a test path.
    pub(crate) fn holds(&self, path: &str) -> bool {
        let path = format!("/{path}");
        self.contains.iter().any(|part| path.contains(part))
            || self.ends_with.iter().any(|end| path.ends_with(end))
    }
}

/// One path scope.
#[derive(Debug)]
pub(crate) struct PathScope {
    roots: Vec<String>,
    extensions: Vec<String>,
    exclude_prefixes: Vec<String>,
    /// The rule for the paths outside this scope, when it excludes test paths.
    excluded_test_path: Option<TestPathRule>,
}

impl PathScope {
    fn from_table(
        table: PathScopeTable,
        name: &str,
        test_path: &TestPathRule,
    ) -> Result<Self, ScopePredicatesError> {
        check_not_empty(name, "roots", &table.roots)?;
        check_not_empty(name, "extensions", &table.extensions)?;
        for root in &table.roots {
            check_root(name, root)?;
        }
        for extension in &table.extensions {
            check_extension(name, extension)?;
        }
        let scope = PathScope {
            roots: table.roots,
            extensions: table.extensions,
            exclude_prefixes: table.exclude_prefixes,
            excluded_test_path: table.exclude_test_paths.then(|| test_path.clone()),
        };
        check_examples(
            name,
            &table.examples_inside,
            &table.examples_outside,
            |path| scope.contains(path),
        )?;
        Ok(scope)
    }

    /// Whether the repo-root-relative `path` is in the scope.
    pub(crate) fn contains(&self, path: &str) -> bool {
        self.extensions.iter().any(|end| path.ends_with(end))
            && self.roots.iter().any(|root| is_under(root, path))
            && !self.exclude_prefixes.iter().any(|p| path.starts_with(p))
            && !self
                .excluded_test_path
                .as_ref()
                .is_some_and(|rule| rule.holds(path))
    }
}

/// Whether `path` lies below the directory `root` names, segment by segment.
fn is_under(root: &str, path: &str) -> bool {
    let mut rest = path;
    root.split_terminator('/')
        .all(|segment| match rest.split_once('/') {
            Some((head, tail)) if segment == "*" || segment == head => {
                rest = tail;
                true
            }
            _ => false,
        })
}

// -- the invariants ---------------------------------------------------------

fn check_not_empty<T>(
    table: &str,
    key: &'static str,
    list: &[T],
) -> Result<(), ScopePredicatesError> {
    if list.is_empty() {
        return Err(ScopePredicatesError::EmptyList {
            table: table.to_string(),
            key,
        });
    }
    Ok(())
}

/// A root is a repo-relative directory prefix whose `*` segments are whole.
fn check_root(table: &str, root: &str) -> Result<(), ScopePredicatesError> {
    let partial_star = root.split('/').any(|s| s.contains('*') && s != "*");
    if !root.ends_with('/') || root.starts_with('/') || partial_star {
        return Err(ScopePredicatesError::Root {
            table: table.to_string(),
            root: root.to_string(),
        });
    }
    Ok(())
}

/// An extension holds one `.`, at its start, so none is a suffix of another.
fn check_extension(table: &str, extension: &str) -> Result<(), ScopePredicatesError> {
    match extension.strip_prefix('.') {
        Some(name) if !name.is_empty() && !name.contains(['.', '/']) => Ok(()),
        _ => Err(ScopePredicatesError::Extension {
            table: table.to_string(),
            extension: extension.to_string(),
        }),
    }
}

/// A ledger or census path names one repo-relative file.
fn check_file_path(key: &'static str, path: &str) -> Result<(), ScopePredicatesError> {
    if path.is_empty() || path.starts_with('/') || path.ends_with('/') || path.contains('*') {
        return Err(ScopePredicatesError::FilePath {
            key,
            path: path.to_string(),
        });
    }
    Ok(())
}

fn check_examples(
    table: &str,
    inside: &[String],
    outside: &[String],
    holds: impl Fn(&str) -> bool,
) -> Result<(), ScopePredicatesError> {
    check_not_empty(table, "examples_inside", inside)?;
    check_not_empty(table, "examples_outside", outside)?;
    if let Some(path) = inside.iter().find(|path| !holds(path)) {
        return Err(ScopePredicatesError::ExampleOutside {
            table: table.to_string(),
            path: path.clone(),
        });
    }
    if let Some(path) = outside.iter().find(|path| holds(path)) {
        return Err(ScopePredicatesError::ExampleInside {
            table: table.to_string(),
            path: path.clone(),
        });
    }
    Ok(())
}

/// Why the file is unusable: one variant per invariant, each carrying the
/// offending value.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum ScopePredicatesError {
    /// Not TOML, or not this schema (a missing, mistyped or unknown key).
    Toml {
        line: Option<usize>,
        message: String,
    },
    EmptyList {
        table: String,
        key: &'static str,
    },
    Root {
        table: String,
        root: String,
    },
    Extension {
        table: String,
        extension: String,
    },
    ExtensionNotLowerCase(String),
    ExtensionListedTwice(String),
    FilePath {
        key: &'static str,
        path: String,
    },
    /// An `examples_inside` path the table does not hold.
    ExampleOutside {
        table: String,
        path: String,
    },
    /// An `examples_outside` path the table holds.
    ExampleInside {
        table: String,
        path: String,
    },
}

impl ScopePredicatesError {
    fn from_toml(text: &str, error: &toml::de::Error) -> Self {
        let line = error
            .span()
            .map(|span| text[..span.start.min(text.len())].matches('\n').count() + 1);
        ScopePredicatesError::Toml {
            line,
            message: error.message().trim().to_string(),
        }
    }
}

impl fmt::Display for ScopePredicatesError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use ScopePredicatesError::*;
        write!(f, "{FILE}: ")?;
        match self {
            Toml {
                line: Some(line),
                message,
            } => write!(f, "line {line} does not fit the schema: {message}"),
            Toml {
                line: None,
                message,
            } => write!(f, "does not fit the schema: {message}"),
            EmptyList { table, key } => write!(f, "[{table}] {key} is empty"),
            Root { table, root } => write!(
                f,
                "[{table}] root `{root}` is not a repo-relative directory ending in `/` \
                 whose every `*` is a whole segment"
            ),
            Extension { table, extension } => write!(
                f,
                "[{table}] extension `{extension}` is not one `.` and a name without `.` or `/`"
            ),
            ExtensionNotLowerCase(extension) => write!(
                f,
                "[ptodo] extension `{extension}` is not lower-case; it is matched in lower case"
            ),
            ExtensionListedTwice(extension) => {
                write!(f, "[ptodo] extension `{extension}` is listed twice")
            }
            FilePath { key, path } => {
                write!(f, "{key} `{path}` does not name one repo-relative file")
            }
            ExampleOutside { table, path } => write!(
                f,
                "[{table}] does not hold `{path}`, which its examples_inside lists"
            ),
            ExampleInside { table, path } => {
                write!(
                    f,
                    "[{table}] holds `{path}`, which its examples_outside lists"
                )
            }
        }
    }
}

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
