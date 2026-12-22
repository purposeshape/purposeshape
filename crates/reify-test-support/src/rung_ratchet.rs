//! The rung ratchet: the migration ledger of reify-test-support's UNFAITHFUL
//! rungs (spec-conformance ο, introduced by #6908).
//!
//! An unfaithful rung compiles or evaluates a test source in a way `reify
//! check` does not. Each carries some of four infidelity [`Axis`]es; the
//! [`UNFAITHFUL_RUNGS`] registry names them, all spelled `bootstrap_*` so a
//! call site says what it is. The faithful default is
//! [`crate::check_faithful`].
//!
//! The ledger `crates/reify-test-support/rung-ratchet-baseline.txt` holds one
//! row per FILE still calling an unfaithful rung. The gate
//! (`tests/rung_ratchet.rs`, through the `rung-ratchet-baseline-gen` bin)
//! reds on five lanes ([`Lane`]): a new file calling one; a row whose file
//! no longer does; a quiet [`LEGACY_ALIASES`] name outside a row marked
//! `:: legacy-names` (those names survive only for the files held by #10510);
//! a `legacy-names` marker whose file dropped them; and a
//! `// bootstrap-rung:allow — <reason>` marker with no reason. The marker is
//! the reviewed escape for a test of the bootstrap rung or of compiler
//! internals themselves: it exempts its file from the new-file lane.
//!
//! A call site is an identifier token in the adoption ratchet's code view
//! (comments removed, string and char contents blanked), so a mention in a
//! comment or a literal never counts. A loud `bootstrap_*` name is unique to
//! reify-test-support, so every token of it counts whatever path or crate
//! alias reaches it; only its own `fn` definition and a `.method` do not. A
//! quiet [`LEGACY_ALIASES`] name is common, so it is the rung only where the
//! file could mean the rung: a path through `reify_test_support`,
//! `strict_compile` or a `use … as` alias of either counts, any other path
//! (`common::make_engine`) is that one other item, and a bare use counts
//! unless the file defines the name (`fn make_engine`) or `use`s it from
//! elsewhere (`use common::make_engine`).
//!
//! The census subjects are call sites, not wrappers. The rungs' own home,
//! [`DEFINING_DIR`], is never a subject, so a reify-test-support helper that
//! delegates to a rung (and its callers) is not counted, and a test-local
//! helper that wraps one is counted only in the file that defines it, not in
//! the files that call it.

use std::collections::BTreeMap;
use std::path::Path;

use crate::adoption_ratchet::lexer::{is_ident_char, lex};

/// Where the rungs are defined: never a census subject.
pub const DEFINING_DIR: &str = "crates/reify-test-support/src/";

/// The ledger, repo-relative.
pub const BASELINE_PATH: &str = "crates/reify-test-support/rung-ratchet-baseline.txt";

/// The reviewed escape: `// bootstrap-rung:allow — <reason>` anywhere in a file.
pub const ALLOW_MARKER: &str = "bootstrap-rung:allow";

/// The row field that lets a file use the [`LEGACY_ALIASES`].
pub const LEGACY_FIELD: &str = "legacy-names";

/// The census: tracked Rust sources under these git pathspecs (git's `*`
/// crosses directories).
pub const CENSUS_PATHSPECS: &[&str] = &["crates/*.rs", "gui/src-tauri/*.rs"];

/// The path segments a legacy name is the rung through (the crate, and its
/// `strict_compile` module, which the root glob does not re-export), besides
/// any `use … as` alias a file gives one of them: a legacy name on such a path
/// is the rung even where the file defines or imports a same-named item of
/// its own.
const HOME_QUALIFIERS: &[&str] = &["reify_test_support", "strict_compile"];

/// One way a rung is unfaithful to `reify check`, numbered as the rungs' docs
/// cite them. This enum is the one home of what each axis means; which rung
/// carries which is [`UNFAITHFUL_RUNGS`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    /// 1: compile-time constraints run on a stub (every one Indeterminate),
    /// not `reify check`'s `SimpleConstraintChecker`.
    StubChecker,
    /// 2: an empty, caller-chosen or ambient whole-stdlib prelude instead of
    /// `reify check`'s strict program compile (NS-V1 visibility, NS-V2
    /// fix-its, D-2 shadowing Error, module-header check, import DAG).
    AmbientPrelude,
    /// 3: module identity hard-coded `test`, not the file stem.
    ModuleIdentity,
    /// 4: `MockConstraintChecker::new()` reports every constraint Satisfied
    /// with zero diagnostics.
    MockSatisfied,
}

impl Axis {
    /// One line naming the axis.
    pub fn describe(self) -> &'static str {
        match self {
            Axis::StubChecker => "axis 1: stub (Indeterminate) constraint checker",
            Axis::AmbientPrelude => {
                "axis 2: empty or ambient prelude, not the strict program compile"
            }
            Axis::ModuleIdentity => "axis 3: module identity `test`, not the file stem",
            Axis::MockSatisfied => {
                "axis 4: MockConstraintChecker defaults every constraint Satisfied"
            }
        }
    }
}

/// A registered unfaithful rung: its (loud) name and its infidelity axes.
#[derive(Clone, Copy, Debug)]
pub struct Rung {
    pub name: &'static str,
    pub axes: &'static [Axis],
}

const AMBIENT_COMPILE: &[Axis] = &[
    Axis::StubChecker,
    Axis::AmbientPrelude,
    Axis::ModuleIdentity,
];
const NAMED_COMPILE: &[Axis] = &[Axis::StubChecker, Axis::AmbientPrelude];
const MOCK_ENGINE: &[Axis] = &[Axis::MockSatisfied];
const MOCK_EVAL: &[Axis] = &[
    Axis::StubChecker,
    Axis::AmbientPrelude,
    Axis::ModuleIdentity,
    Axis::MockSatisfied,
];
const STRICT_STUB: &[Axis] = &[Axis::StubChecker];

const fn rung(name: &'static str, axes: &'static [Axis]) -> Rung {
    Rung { name, axes }
}

/// The registry: every `bootstrap_*` rung reify-test-support defines, with
/// the axes it carries. `tests/rung_ratchet.rs` reconciles it with the
/// `pub fn bootstrap_*` definitions under [`DEFINING_DIR`], both ways.
///
/// It is not every unfaithful entry point, and the ratchet confines only the
/// call sites of these names. Unregistered today, so their callers have no
/// ledger row:
/// - quiet helpers built on `MockConstraintChecker::new()` (axis 4):
///   `eval_helpers::{make_engine_with_mock_kernel, build_against_mock_kernel,
///   run_modify_pipeline}` and `fixtures::{bracket_engine, two_body_engine}`;
/// - helpers that delegate to a rung (`compiled_problem::compiled_resolution_problem`,
///   `declaration_diagnostics::assert_single_declaration_error`,
///   `fixtures::two_body_module`): [`DEFINING_DIR`] is never a census subject;
/// - a test-local helper that wraps a rung, counted only in the file that
///   defines it, never in the files calling the helper.
pub const UNFAITHFUL_RUNGS: &[Rung] = &[
    rung("bootstrap_compile_source", AMBIENT_COMPILE),
    rung("bootstrap_compile_source_named", NAMED_COMPILE),
    rung("bootstrap_compile_source_with_prelude", AMBIENT_COMPILE),
    rung("bootstrap_compile_source_with_stdlib", AMBIENT_COMPILE),
    rung(
        "bootstrap_compile_source_allow_parse_errors",
        AMBIENT_COMPILE,
    ),
    rung(
        "bootstrap_compile_source_with_stdlib_allow_parse_errors",
        AMBIENT_COMPILE,
    ),
    rung("bootstrap_compile_first_template", AMBIENT_COMPILE),
    rung("bootstrap_compile_template", AMBIENT_COMPILE),
    rung("bootstrap_parse_and_compile", AMBIENT_COMPILE),
    rung("bootstrap_parse_and_compile_with_stdlib", AMBIENT_COMPILE),
    rung("bootstrap_parse_compile_expect_err", AMBIENT_COMPILE),
    rung(
        "bootstrap_compile_expecting_only_arg_type_mismatch",
        AMBIENT_COMPILE,
    ),
    rung("bootstrap_make_engine", MOCK_ENGINE),
    rung("bootstrap_eval_source", MOCK_EVAL),
    rung("bootstrap_check_source", AMBIENT_COMPILE),
    rung("bootstrap_check_source_with_stdlib", AMBIENT_COMPILE),
    rung("bootstrap_compile_entry_source", STRICT_STUB),
    rung("bootstrap_compile_entry_file", STRICT_STUB),
];

/// The quiet names kept as `#[doc(hidden)]` forwarding aliases for the files
/// held by #10510 (docs/notes/old-evaluation-core-hold.toml). Only rows
/// marked `:: legacy-names` may use them.
pub const LEGACY_ALIASES: &[&str] = &[
    "compile_source",
    "compile_source_with_stdlib",
    "parse_and_compile",
    "parse_and_compile_with_stdlib",
    "make_engine",
];

/// The names a census counts.
#[derive(Clone, Debug)]
pub struct Names {
    pub loud: Vec<String>,
    pub legacy: Vec<String>,
}

impl Names {
    pub fn new(loud: &[&str], legacy: &[&str]) -> Names {
        Names {
            loud: loud.iter().map(|n| n.to_string()).collect(),
            legacy: legacy.iter().map(|n| n.to_string()).collect(),
        }
    }

    /// [`UNFAITHFUL_RUNGS`] and [`LEGACY_ALIASES`].
    pub fn registry() -> Names {
        let loud: Vec<&str> = UNFAITHFUL_RUNGS.iter().map(|r| r.name).collect();
        Names::new(&loud, LEGACY_ALIASES)
    }
}

/// A file's allow marker.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Allow {
    Reason(String),
    /// A marker with nothing after it: a violation, and no exemption.
    EmptyReason,
}

/// What one file holds: each counted name's call sites, and its allow marker.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FileCensus {
    pub loud: BTreeMap<String, usize>,
    pub legacy: BTreeMap<String, usize>,
    pub allow: Option<Allow>,
}

impl FileCensus {
    fn calls_loud(&self) -> bool {
        !self.loud.is_empty()
    }

    fn calls_legacy(&self) -> bool {
        !self.legacy.is_empty()
    }

    fn exempt(&self) -> bool {
        matches!(self.allow, Some(Allow::Reason(_)))
    }

    /// Whether the file needs a baseline row: it calls a loud rung and is not
    /// exempt, or it uses a legacy name (which only a marked row allows).
    fn needs_row(&self) -> bool {
        (self.calls_loud() && !self.exempt()) || self.calls_legacy()
    }

    fn is_empty(&self) -> bool {
        self.loud.is_empty() && self.legacy.is_empty() && self.allow.is_none()
    }
}

/// The census of a file set: the files with a call site or an allow marker.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Census {
    files: BTreeMap<String, FileCensus>,
}

impl Census {
    pub fn file(&self, path: &str) -> Option<&FileCensus> {
        self.files.get(path)
    }

    pub fn files(&self) -> impl Iterator<Item = (&str, &FileCensus)> {
        self.files.iter().map(|(p, f)| (p.as_str(), f))
    }
}

/// Count `names` in `files` (`(repo-relative path, text)`), skipping
/// [`DEFINING_DIR`].
pub fn census(files: &[(&str, &str)], names: &Names) -> Census {
    let mut out = Census::default();
    for (path, text) in files {
        if path.starts_with(DEFINING_DIR) {
            continue;
        }
        let file = census_file(text, names);
        if !file.is_empty() {
            out.files.insert(path.to_string(), file);
        }
    }
    out
}

fn census_file(text: &str, names: &Names) -> FileCensus {
    // Most files mention no counted name and no marker: skip lexing them.
    let mentions = |n: &String| text.contains(n.as_str());
    if !names.loud.iter().any(mentions)
        && !names.legacy.iter().any(mentions)
        && !text.contains(ALLOW_MARKER)
    {
        return FileCensus::default();
    }
    let lexed = lex(text);
    let code: String = lexed
        .lines
        .iter()
        .map(|l| l.code.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    let tokens = tokens(&code);
    let uses = use_declarations(&tokens);
    // The paths a legacy name is the rung through: the home segments, plus
    // every alias the file's `use` declarations give one of them
    // (`use reify_test_support as ts`, `use reify_test_support::{self as ts}`).
    let mut home: Vec<&str> = HOME_QUALIFIERS.to_vec();
    for leaf in uses.iter().flat_map(|u| &u.leaves) {
        let aliased = if leaf.name.1 == "self" {
            leaf.path.last().copied()
        } else {
            Some(leaf.name.1)
        };
        if let (Some(target), Some((_, alias))) = (aliased, leaf.alias)
            && HOME_QUALIFIERS.contains(&target)
        {
            home.push(alias);
        }
    }
    let through_home = |path: &[String]| path.iter().any(|s| home.contains(&s.as_str()));
    // One pass over the tokens: each counted name's sites.
    let mut sites: BTreeMap<&str, Vec<Site>> = names
        .loud
        .iter()
        .chain(&names.legacy)
        .map(|n| (n.as_str(), Vec::new()))
        .collect();
    for (index, token) in tokens.iter().enumerate() {
        let Tok::Ident(at, name) = *token else {
            continue;
        };
        let Some(list) = sites.get_mut(name) else {
            continue;
        };
        let in_use = uses.iter().find(|u| u.span.contains(&at));
        let site = match in_use {
            None => site(&tokens, index),
            Some(decl) => match decl.leaves.iter().find_map(|leaf| leaf.site_of(at)) {
                Some(site) => site,
                // A path segment of an import, not an item it binds.
                None => continue,
            },
        };
        list.push(site);
    }
    // A loud name is unique to reify-test-support: every use is the rung.
    let count_loud = |name: &str| -> usize {
        sites[name]
            .iter()
            .filter(|s| !matches!(s, Site::Definition | Site::Method))
            .count()
    };
    // A legacy name is the rung through a home path, or bare where the file
    // neither defines it nor imports it from elsewhere.
    let count_legacy = |name: &str| -> usize {
        let sites = &sites[name];
        let shadowed = sites.iter().any(|s| match s {
            Site::Definition => true,
            Site::Import(path) => !through_home(path),
            _ => false,
        });
        sites
            .iter()
            .filter(|s| match s {
                Site::Qualified(path) | Site::Import(path) => through_home(path),
                Site::Bare => !shadowed,
                Site::Definition | Site::Method => false,
            })
            .count()
    };
    let tally = |list: &[String], count: &dyn Fn(&str) -> usize| -> BTreeMap<String, usize> {
        list.iter()
            .map(|n| (n.clone(), count(n)))
            .filter(|(_, c)| *c > 0)
            .collect()
    };
    FileCensus {
        loud: tally(&names.loud, &count_loud),
        legacy: tally(&names.legacy, &count_legacy),
        allow: allow_marker(lexed.lines.iter().map(|l| l.comment.as_str())),
    }
}

/// A token of the code view: an identifier with its byte offset, or one of
/// the punctuation characters a path or a `use` tree is made of (`::` is two
/// `:`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tok<'a> {
    Ident(usize, &'a str),
    Punct(char),
}

fn tokens(code: &str) -> Vec<Tok<'_>> {
    let mut out = Vec::new();
    let mut start: Option<usize> = None;
    for (at, c) in code.char_indices() {
        if is_ident_char(c) {
            start.get_or_insert(at);
            continue;
        }
        if let Some(s) = start.take() {
            out.push(Tok::Ident(s, &code[s..at]));
        }
        if !c.is_whitespace() {
            out.push(Tok::Punct(c));
        }
    }
    if let Some(s) = start {
        out.push(Tok::Ident(s, &code[s..]));
    }
    out
}

/// One `use` declaration: the byte span from `use` to its `;`, and the items
/// it binds.
struct UseDecl<'a> {
    span: std::ops::Range<usize>,
    leaves: Vec<UseLeaf<'a>>,
}

/// One item a `use` tree binds: `use a::{b::c as d}` binds `c` (path
/// `[a, b]`) under the alias `d`.
struct UseLeaf<'a> {
    path: Vec<&'a str>,
    name: (usize, &'a str),
    alias: Option<(usize, &'a str)>,
}

impl UseLeaf<'_> {
    /// The site of the token at byte `at`, when it is this leaf's name (an
    /// import from its path) or alias (a name the file binds itself).
    fn site_of(&self, at: usize) -> Option<Site> {
        if self.name.0 == at {
            Some(Site::Import(
                self.path.iter().map(|s| s.to_string()).collect(),
            ))
        } else if self.alias.is_some_and(|(a, _)| a == at) {
            Some(Site::Definition)
        } else {
            None
        }
    }
}

/// Every `use` declaration in `tokens`, its tree flattened to leaves. A glob
/// (`*`) binds no named leaf.
fn use_declarations<'a>(tokens: &[Tok<'a>]) -> Vec<UseDecl<'a>> {
    let mut out = Vec::new();
    let mut index = 0;
    while index < tokens.len() {
        let Tok::Ident(start, "use") = tokens[index] else {
            index += 1;
            continue;
        };
        // Groups open a new prefix; `cur` holds the segments since the last
        // `{` or `,`.
        let mut prefixes: Vec<Vec<&str>> = vec![Vec::new()];
        let mut cur: Vec<(usize, &str)> = Vec::new();
        let mut alias: Option<(usize, &str)> = None;
        let mut expect_alias = false;
        let mut leaves = Vec::new();
        let mut end = start;
        index += 1;
        while index < tokens.len() {
            let token = tokens[index];
            index += 1;
            match token {
                Tok::Ident(_, "as") if !cur.is_empty() => expect_alias = true,
                Tok::Ident(at, name) if expect_alias => {
                    alias = Some((at, name));
                    expect_alias = false;
                }
                Tok::Ident(at, name) => cur.push((at, name)),
                Tok::Punct('{') => {
                    let mut prefix = prefixes.last().cloned().unwrap_or_default();
                    prefix.extend(cur.drain(..).map(|(_, s)| s));
                    prefixes.push(prefix);
                }
                Tok::Punct('*') => cur.clear(),
                Tok::Punct(c @ (',' | '}' | ';')) => {
                    if let Some((&name, rest)) = cur.split_last() {
                        let mut path = prefixes.last().cloned().unwrap_or_default();
                        path.extend(rest.iter().map(|(_, s)| *s));
                        leaves.push(UseLeaf {
                            path,
                            name,
                            alias: alias.take(),
                        });
                    }
                    cur.clear();
                    alias = None;
                    expect_alias = false;
                    if c == '}' && prefixes.len() > 1 {
                        prefixes.pop();
                    }
                    if c == ';' {
                        break;
                    }
                }
                Tok::Punct(_) => {}
            }
            if let Tok::Ident(at, name) = token {
                end = at + name.len();
            }
        }
        out.push(UseDecl {
            span: start..end + 1,
            leaves,
        });
    }
    out
}

/// How a token occurs.
#[derive(Debug, PartialEq, Eq)]
enum Site {
    /// `fn <name>`, or `use … as <name>`: the file binds an item of that
    /// name itself.
    Definition,
    /// `<path>::<name>` outside a `use` (the path's segments, outermost
    /// first; empty after a non-path such as `<T as Trait>::`).
    Qualified(Vec<String>),
    /// The name a `use` declaration imports, with the path it imports it
    /// from.
    Import(Vec<String>),
    /// `.<name>`: a method of some other type.
    Method,
    Bare,
}

/// The site of the identifier `tokens[index]`, which is outside any `use`.
fn site(tokens: &[Tok<'_>], index: usize) -> Site {
    let before = |back: usize| index.checked_sub(back).map(|i| tokens[i]);
    match (before(2), before(1)) {
        (Some(Tok::Punct(':')), Some(Tok::Punct(':'))) => {
            let mut path = Vec::new();
            let mut at = index - 2;
            while let Some(Tok::Ident(_, segment)) = at.checked_sub(1).map(|i| tokens[i]) {
                path.push(segment.to_string());
                match at.checked_sub(3).map(|i| (tokens[i], tokens[i + 1])) {
                    Some((Tok::Punct(':'), Tok::Punct(':'))) => at -= 3,
                    _ => break,
                }
            }
            path.reverse();
            Site::Qualified(path)
        }
        (_, Some(Tok::Punct('.'))) => Site::Method,
        (_, Some(Tok::Ident(_, "fn"))) => Site::Definition,
        _ => Site::Bare,
    }
}

/// The file's allow marker, from its line comments: `EmptyReason` when any
/// marker carries no reason.
fn allow_marker<'a>(comments: impl Iterator<Item = &'a str>) -> Option<Allow> {
    let mut found: Option<Allow> = None;
    for comment in comments {
        let Some(at) = comment.find(ALLOW_MARKER) else {
            continue;
        };
        let rest = comment[at + ALLOW_MARKER.len()..].trim_start();
        let rest = ["—", "--", "-", ":"]
            .iter()
            .find_map(|sep| rest.strip_prefix(sep))
            .unwrap_or(rest)
            .trim();
        let this = if rest.is_empty() {
            Allow::EmptyReason
        } else {
            Allow::Reason(rest.to_string())
        };
        found = match (found, this) {
            (Some(Allow::EmptyReason), _) | (_, Allow::EmptyReason) => Some(Allow::EmptyReason),
            (Some(first), _) => Some(first),
            (None, this) => Some(this),
        };
    }
    found
}

/// One ledger row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub path: String,
    pub legacy_names: bool,
}

/// The ledger: rows sorted LC_ALL=C (bytewise) and unique by path.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Baseline {
    pub rows: Vec<Row>,
}

/// The ledger's header, rendered above its rows.
const HEADER: &str = "\
# rung-ratchet-baseline.txt: the migration ledger of reify-test-support's
# UNFAITHFUL rungs, the `bootstrap_*` names registered in
# crates/reify-test-support/src/rung_ratchet.rs (UNFAITHFUL_RUNGS, each with
# the infidelity axes it carries).
#
# A row `<path>` is a file that still calls an unfaithful rung: known debt,
# to migrate to the check-faithful rung (reify_test_support::check_faithful).
# The gate (crates/reify-test-support/tests/rung_ratchet.rs) reds on a NEW
# file calling one, on a row whose file no longer does, on a legacy name
# outside a `legacy-names` row, on a stale `legacy-names` marker, and on an
# allow marker with no reason.
#
# `<path> :: legacy-names` also lets that file use the quiet legacy names
# (compile_source, compile_source_with_stdlib, parse_and_compile,
# parse_and_compile_with_stdlib, make_engine): #[doc(hidden)] aliases kept in
# src/held_core_compat.rs only for the files held by #10510
# (docs/notes/old-evaluation-core-hold.toml). #12142 (held on #10510)
# renames those call sites and deletes the aliases.
#
# Regenerating this file is NOT a remediation for a new file. Migrate it to
# check_faithful or, for a test of the bootstrap rung or compiler internals
# themselves, mark it `// bootstrap-rung:allow — <reason>` (reviewed).
#
#   cargo run -p reify-test-support --bin rung-ratchet-baseline-gen -- --repo-root . --check
#     --write      shrink-only: drop stale rows and markers, never add
#     --seed       one-shot full census; refused once a baseline is tracked
#     --admit-new  add today's unbaselined files, ONLY for debt that arrived
#                  from main during a rebase; justify every row in review
#
# Rows are sorted LC_ALL=C and unique.
";

impl Baseline {
    /// Parse the ledger; an error names the 1-based line.
    pub fn parse(text: &str) -> Result<Baseline, String> {
        let mut rows: Vec<Row> = Vec::new();
        for (index, line) in text.lines().enumerate() {
            let number = index + 1;
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            let bad = |why: &str| format!("{BASELINE_PATH} line {number}: {why}: {line:?}");
            let fields: Vec<&str> = trimmed.split("::").map(str::trim).collect();
            let path = fields[0];
            if path.is_empty() || path.contains(char::is_whitespace) {
                return Err(bad(
                    "a row's path is one repo-relative path with no whitespace",
                ));
            }
            let legacy_names = match &fields[1..] {
                [] => false,
                [field] if *field == LEGACY_FIELD => true,
                [field] => {
                    return Err(bad(&format!(
                        "unknown field {field:?} (the one field is `{LEGACY_FIELD}`)"
                    )));
                }
                _ => return Err(bad("a row has at most one `::` field")),
            };
            if let Some(previous) = rows.last() {
                if previous.path.as_str() == path {
                    return Err(bad("duplicate row"));
                }
                if previous.path.as_str() > path {
                    return Err(bad("rows are sorted LC_ALL=C (bytewise)"));
                }
            }
            rows.push(Row {
                path: path.to_string(),
                legacy_names,
            });
        }
        Ok(Baseline { rows })
    }

    /// The ledger's text: the header, then the rows sorted bytewise.
    pub fn render(&self) -> String {
        let mut rows = self.rows.clone();
        rows.sort_by(|a, b| a.path.as_bytes().cmp(b.path.as_bytes()));
        rows.dedup_by(|a, b| a.path == b.path);
        let mut out = format!("{HEADER}\n");
        for row in rows {
            out.push_str(&row.path);
            if row.legacy_names {
                out.push_str(" :: ");
                out.push_str(LEGACY_FIELD);
            }
            out.push('\n');
        }
        out
    }

    fn row(&self, path: &str) -> Option<&Row> {
        self.rows.iter().find(|r| r.path == path)
    }

    fn sorted(mut rows: Vec<Row>) -> Baseline {
        rows.sort_by(|a, b| a.path.as_bytes().cmp(b.path.as_bytes()));
        rows.dedup_by(|a, b| a.path == b.path);
        Baseline { rows }
    }
}

/// A gate lane.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Lane {
    /// (A) a file outside the baseline calls a loud rung.
    NewFile,
    /// (B) a row whose file no longer calls any rung (or is gone).
    StaleRow,
    /// (C) a legacy name in a file whose row is not marked `legacy-names`.
    LegacyName,
    /// (C) a `legacy-names` marker whose file uses no legacy name.
    StaleLegacyMarker,
    /// (D) an allow marker with no reason.
    EmptyAllowReason,
}

impl Lane {
    pub const ALL: [Lane; 5] = [
        Lane::NewFile,
        Lane::StaleRow,
        Lane::LegacyName,
        Lane::StaleLegacyMarker,
        Lane::EmptyAllowReason,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Lane::NewFile => "new-file",
            Lane::StaleRow => "stale-row",
            Lane::LegacyName => "legacy-name",
            Lane::StaleLegacyMarker => "stale-legacy-marker",
            Lane::EmptyAllowReason => "empty-allow-reason",
        }
    }
}

/// One finding.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Violation {
    pub lane: Lane,
    pub file: String,
    pub why: String,
}

/// Every finding of a check, ordered by lane then file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    pub violations: Vec<Violation>,
}

impl Report {
    pub fn is_clean(&self) -> bool {
        self.violations.is_empty()
    }

    pub fn count(&self, lane: Lane) -> usize {
        self.violations.iter().filter(|v| v.lane == lane).count()
    }

    /// Every lane's count on one line, then one
    /// `violation: <lane>: <file> -- <why>` line each.
    pub fn render(&self) -> String {
        let counts: Vec<String> = Lane::ALL
            .iter()
            .map(|lane| format!("{}={}", lane.label(), self.count(*lane)))
            .collect();
        let mut out = format!("rung ratchet: {}\n", counts.join(" "));
        for v in &self.violations {
            out.push_str(&format!(
                "violation: {}: {} -- {}\n",
                v.lane.label(),
                v.file,
                v.why
            ));
        }
        out
    }
}

fn listed(names: &BTreeMap<String, usize>) -> String {
    names
        .iter()
        .map(|(n, c)| format!("{n} (x{c})"))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Judge `census` against `baseline`.
pub fn check(census: &Census, baseline: &Baseline) -> Report {
    let mut violations = Vec::new();
    let mut push = |lane: Lane, file: &str, why: String| {
        violations.push(Violation {
            lane,
            file: file.to_string(),
            why,
        })
    };
    for (path, file) in census.files() {
        let row = baseline.row(path);
        if file.calls_loud() && !file.exempt() && row.is_none() {
            push(
                Lane::NewFile,
                path,
                format!(
                    "calls the unfaithful rung(s) {} with no baseline row; compile through \
                     reify_test_support::check_faithful (check_source_as / check_file) instead, \
                     or mark a test of the bootstrap rung itself `// {ALLOW_MARKER} — <reason>`; \
                     regenerating the baseline is not a remedy",
                    listed(&file.loud)
                ),
            );
        }
        if file.calls_legacy() && !row.is_some_and(|r| r.legacy_names) {
            push(
                Lane::LegacyName,
                path,
                format!(
                    "uses the quiet legacy name(s) {}, which only rows marked `:: {LEGACY_FIELD}` \
                     (the files held by #10510) may use; call the `bootstrap_<name>` rung, or \
                     better check_faithful",
                    listed(&file.legacy)
                ),
            );
        }
        if file.allow == Some(Allow::EmptyReason) {
            push(
                Lane::EmptyAllowReason,
                path,
                format!(
                    "carries `{ALLOW_MARKER}` with no reason; write \
                     `// {ALLOW_MARKER} — <why this file needs the bootstrap rung>`"
                ),
            );
        }
    }
    for row in &baseline.rows {
        let file = census.file(&row.path);
        if !file.is_some_and(FileCensus::needs_row) {
            push(
                Lane::StaleRow,
                &row.path,
                "calls no unfaithful rung any more (or is gone); drop the row with `--write`"
                    .to_string(),
            );
        } else if row.legacy_names && !file.is_some_and(FileCensus::calls_legacy) {
            push(
                Lane::StaleLegacyMarker,
                &row.path,
                format!(
                    "is marked `{LEGACY_FIELD}` but uses no legacy name any more; drop the \
                     marker with `--write`"
                ),
            );
        }
    }
    violations.sort_by(|a, b| (a.lane, &a.file).cmp(&(b.lane, &b.file)));
    Report { violations }
}

/// The baseline minus its stale rows and stale `legacy-names` markers. Never
/// adds a row or a marker.
pub fn shrunk(census: &Census, baseline: &Baseline) -> Baseline {
    Baseline::sorted(
        baseline
            .rows
            .iter()
            .filter_map(|row| {
                let file = census.file(&row.path).filter(|f| f.needs_row())?;
                Some(Row {
                    path: row.path.clone(),
                    legacy_names: row.legacy_names && file.calls_legacy(),
                })
            })
            .collect(),
    )
}

/// The whole census as a ledger: a row for every file that needs one,
/// marked `legacy-names` when it uses a legacy name.
pub fn seeded(census: &Census) -> Baseline {
    Baseline::sorted(
        census
            .files()
            .filter(|(_, f)| f.needs_row())
            .map(|(path, f)| Row {
                path: path.to_string(),
                legacy_names: f.calls_legacy(),
            })
            .collect(),
    )
}

/// [`shrunk`] plus a row for every file that needs one and has none, never
/// marked `legacy-names` (a legacy name stays a violation).
pub fn admitted_new(census: &Census, baseline: &Baseline) -> Baseline {
    let mut rows = shrunk(census, baseline).rows;
    for (path, f) in census.files() {
        if f.needs_row() && baseline.row(path).is_none() {
            rows.push(Row {
                path: path.to_string(),
                legacy_names: false,
            });
        }
    }
    Baseline::sorted(rows)
}

/// The census subjects of the checkout at `repo_root`: every tracked file
/// under [`CENSUS_PATHSPECS`] outside [`DEFINING_DIR`], with its text. A
/// tracked file deleted from the working tree is absent.
pub fn tracked_sources(repo_root: &Path) -> Result<Vec<(String, String)>, String> {
    let out = reify_git_env::command(repo_root)
        .args(["ls-files", "-z", "--"])
        .args(CENSUS_PATHSPECS)
        .output()
        .map_err(|e| format!("git ls-files failed to start: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "git ls-files in {}: {}",
            repo_root.display(),
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    let mut files = Vec::new();
    for path in String::from_utf8_lossy(&out.stdout).split('\0') {
        if path.is_empty() || path.starts_with(DEFINING_DIR) {
            continue;
        }
        match std::fs::read_to_string(repo_root.join(path)) {
            Ok(text) => files.push((path.to_string(), text)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("cannot read {path}: {e}")),
        }
    }
    Ok(files)
}

/// The registry census of the checkout at `repo_root`.
pub fn tree_census(repo_root: &Path) -> Result<Census, String> {
    let files = tracked_sources(repo_root)?;
    let refs: Vec<(&str, &str)> = files
        .iter()
        .map(|(p, t)| (p.as_str(), t.as_str()))
        .collect();
    Ok(census(&refs, &Names::registry()))
}

/// Whether git tracks the ledger at `repo_root`.
pub fn baseline_is_tracked(repo_root: &Path) -> Result<bool, String> {
    let out = reify_git_env::command(repo_root)
        .args(["ls-files", "--", BASELINE_PATH])
        .output()
        .map_err(|e| format!("git ls-files failed to start: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "git ls-files in {}: {}",
            repo_root.display(),
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(!out.stdout.is_empty())
}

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
    const CALLS_NOTHING: &str = "use reify_test_support::check_faithful;\n\n#[test]\nfn t() {\n    let c = check_faithful::check_source_as(\"m\", \"module m\");\n    assert!(c.diagnostics.is_empty());\n}\n";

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
        let through =
            format!("{shadowing}fn u() {{ reify_test_support::compile_source(\"z\"); }}\n");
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
        // A grouped import from elsewhere shadows the bare uses too.
        let grouped =
            "use common::{make_engine, other};\n\nfn t() {\n    let e = make_engine();\n}\n";
        let c = census_of(&[(A, grouped)]);
        assert_eq!(legacy(&c, A, "make_engine"), 0);
    }

    #[test]
    fn a_bare_legacy_name_is_the_alias_even_beside_another_modules_same_named_item() {
        // `common::make_engine` is that one other item; the bare call reaches
        // the alias through the root glob.
        let text = "use reify_test_support::*;\nmod common;\n\nfn t() {\n    let e = make_engine();\n    let f = common::make_engine();\n}\n";
        let c = census_of(&[(A, text)]);
        assert_eq!(legacy(&c, A, "make_engine"), 1);
        let report = check(&c, &baseline(&format!("{A}\n")));
        assert_eq!(lanes(&report), [(Lane::LegacyName, A.to_string())]);
    }

    #[test]
    fn a_legacy_name_through_a_crate_alias_or_a_renamed_import_is_the_alias() {
        for text in [
            "use reify_test_support as ts;\n\nfn t() {\n    let e = ts::make_engine();\n}\n",
            "use reify_test_support::{self as rts};\n\nfn t() {\n    let e = rts::make_engine();\n}\n",
            "use reify_test_support::{make_engine as engine};\n\nfn t() {\n    let e = engine();\n}\n",
        ] {
            let c = census_of(&[(A, text)]);
            assert_eq!(legacy(&c, A, "make_engine"), 1, "{text}");
        }
        // Control: an alias of another crate is not the rung's path.
        let other = "use other_crate as ts;\n\nfn t() {\n    let e = ts::make_engine();\n}\n";
        assert_eq!(legacy(&census_of(&[(A, other)]), A, "make_engine"), 0);
    }

    #[test]
    fn a_loud_name_counts_whatever_path_alias_or_local_item_reaches_it() {
        for (text, n) in [
            (
                "use reify_test_support as ts;\n\nfn t() {\n    ts::bootstrap_compile_source(X);\n}\n",
                1,
            ),
            (
                "use reify_test_support::{self as rts};\n\nfn t() {\n    rts::bootstrap_compile_source(X);\n}\n",
                1,
            ),
            (
                "fn t() {\n    eval_helpers::bootstrap_compile_source(X);\n    common::bootstrap_compile_source(Y);\n}\n",
                2,
            ),
            (
                "use reify_test_support::compile::bootstrap_compile_source as quiet;\n\nfn t() {\n    quiet(X);\n}\n",
                1,
            ),
            // Its own definition is not a call; the call beside it is.
            (
                "fn bootstrap_compile_source(s: &str) -> M {\n    m(s)\n}\n\nfn t() {\n    bootstrap_compile_source(X);\n}\n",
                1,
            ),
        ] {
            let c = census_of(&[(A, text)]);
            assert_eq!(loud(&c, A, "bootstrap_compile_source"), n, "{text}");
            let report = check(&c, &baseline(""));
            assert_eq!(lanes(&report), [(Lane::NewFile, A.to_string())], "{text}");
        }
        // A method of that name on some other type is not the rung.
        let method = "fn t(x: X) {\n    x.bootstrap_compile_source();\n}\n";
        assert_eq!(
            loud(&census_of(&[(A, method)]), A, "bootstrap_compile_source"),
            0
        );
    }

    #[test]
    fn a_rung_reached_through_its_strict_compile_module_counts() {
        let names = Names::new(&["bootstrap_compile_entry_file"], &[]);
        for text in [
            "fn t(p: &Path) {\n    strict_compile::bootstrap_compile_entry_file(p);\n}\n",
            "fn t(p: &Path) {\n    reify_test_support::strict_compile::bootstrap_compile_entry_file(p);\n}\n",
        ] {
            let c = census(&[(A, text)], &names);
            assert_eq!(loud(&c, A, "bootstrap_compile_entry_file"), 1, "{text}");
        }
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
            report.violations[0]
                .why
                .contains("bootstrap_compile_source"),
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
        let report = check(
            &census_of(&[(B, CALLS_LOUD)]),
            &baseline(&format!("{A}\n{B}\n")),
        );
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
        let c = census_of(&[
            (A, CALLS_LOUD),
            (B, CALLS_NOTHING),
            ("crates/x/tests/new.rs", CALLS_LOUD),
        ]);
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
            assert!(
                text.contains(&format!("{}=", lane.label())),
                "{lane:?}: {text}"
            );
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
