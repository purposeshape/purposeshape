//! The `/audit` skill (`.claude/skills/audit/`) is the consumer that runs
//! `reify-audit` detectors and routes their findings. A `--pattern` token
//! missing from one of its surfaces is a detector the skill cannot run or
//! route; PDSSENTINEL, PDOCCOVER, PDIAG and PDCHECK all landed that way (#6354).
//! A `Finding.pattern` value missing from its routing registry is a finding
//! the skill cannot map back to its token's routing notes, and a wrong
//! subject cell there misroutes its findings' escalations.

use reify_audit::kind::{Kind, Locus};
use reify_audit::{Pattern, Subject, pattern_flag};
use serde::Deserialize;
use serde::de::{self, Visitor};
use std::collections::BTreeSet;
use std::fmt;
use std::path::PathBuf;

fn skill_dir() -> PathBuf {
    reify_test_support::workspace_root::workspace_root().join(".claude/skills/audit")
}

enum Scope {
    Frontmatter,
    Section(&'static str),
}

struct Surface {
    file: &'static str,
    scope: Scope,
    role: &'static str,
}

const INVOCATION_SURFACES: &[Surface] = &[
    Surface {
        file: "SKILL.md",
        scope: Scope::Frontmatter,
        role: "skill trigger list",
    },
    Surface {
        file: "SKILL.md",
        scope: Scope::Section("## Modes"),
        role: "invocation-mode table",
    },
    Surface {
        file: "references/modes.md",
        scope: Scope::Section("## §4 "),
        role: "pattern-restricted argv",
    },
    Surface {
        file: "references/cli-invocation.md",
        scope: Scope::Section("## §2 "),
        role: "canonical argv template",
    },
];

const ROUTING_REGISTRY: Surface = Surface {
    file: "references/severity-routing.md",
    scope: Scope::Section("## §0 "),
    role: "pattern routing registry",
};

const TOKEN_COLUMN: &str = "Token";
const PATTERN_VALUES_COLUMN: &str = "`Finding.pattern` value(s)";
const SUBJECT_COLUMN: &str = "`Finding.subject`";

impl Scope {
    fn kind(&self) -> &'static str {
        match self {
            Scope::Frontmatter => "frontmatter",
            Scope::Section(_) => "section",
        }
    }

    fn extract(&self, text: &str) -> Option<String> {
        match self {
            Scope::Frontmatter => frontmatter(text),
            Scope::Section(heading_prefix) => section(text, heading_prefix),
        }
    }
}

impl fmt::Display for Scope {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Scope::Frontmatter => f.write_str("frontmatter"),
            Scope::Section(heading_prefix) => write!(f, "`{heading_prefix}`"),
        }
    }
}

impl fmt::Display for Surface {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {} ({})", self.file, self.scope, self.role)
    }
}

fn frontmatter(text: &str) -> Option<String> {
    let mut lines = text.lines();
    if lines.next()? != "---" {
        return None;
    }
    let mut body = Vec::new();
    for line in lines {
        if line == "---" {
            return Some(body.join("\n"));
        }
        body.push(line);
    }
    None
}

/// From the first line starting with `heading_prefix` up to the next `## `
/// heading. Lines inside ``` fences are never taken as headings.
fn section(text: &str, heading_prefix: &str) -> Option<String> {
    let mut in_fence = false;
    let mut body: Option<Vec<&str>> = None;
    for line in text.lines() {
        let is_fence_marker = line.trim_start().starts_with("```");
        if !in_fence && !is_fence_marker {
            match body {
                None if line.starts_with(heading_prefix) => body = Some(Vec::new()),
                Some(_) if line.starts_with("## ") => break,
                _ => {}
            }
        }
        if is_fence_marker {
            in_fence = !in_fence;
        }
        if let Some(lines) = body.as_mut() {
            lines.push(line);
        }
    }
    body.map(|lines| lines.join("\n"))
}

fn mentions_token(text: &str, token: &str) -> bool {
    let is_word_char = |c: char| c.is_ascii_alphanumeric() || c == '_';
    text.match_indices(token).any(|(start, _)| {
        let before = text[..start].chars().next_back();
        let after = text[start + token.len()..].chars().next();
        !before.is_some_and(is_word_char) && !after.is_some_and(is_word_char)
    })
}

/// The text of `surface`'s scope, or the gap that stops it being checked.
fn scope_text(surface: &Surface) -> Result<String, String> {
    let path = skill_dir().join(surface.file);
    let text = std::fs::read_to_string(&path)
        .map_err(|e| format!("{surface}: unreadable at {}: {e}", path.display()))?;
    surface
        .scope
        .extract(&text)
        .ok_or_else(|| format!("{surface}: {} not found", surface.scope.kind()))
}

fn registration_gaps<'a>(
    tokens: &[&str],
    surfaces: impl IntoIterator<Item = &'a Surface>,
) -> Vec<String> {
    let mut gaps = Vec::new();
    for surface in surfaces {
        match scope_text(surface) {
            Ok(text) => gaps.extend(
                tokens
                    .iter()
                    .filter(|token| !mentions_token(&text, token))
                    .map(|token| format!("{token} missing from {surface}")),
            ),
            Err(gap) => gaps.push(gap),
        }
    }
    gaps
}

/// The cells of the first markdown table in `text`, row by row, header row
/// first; the `|---|` separator row is dropped.
fn table_rows(text: &str) -> Vec<Vec<&str>> {
    text.lines()
        .skip_while(|line| !line.starts_with('|'))
        .take_while(|line| line.starts_with('|'))
        .filter(|line| !line.chars().all(|c| matches!(c, '|' | '-' | ':' | ' ')))
        .map(|line| {
            line.trim()
                .trim_matches('|')
                .split('|')
                .map(str::trim)
                .collect()
        })
        .collect()
}

/// Each data row's cell under the header cell `heading`, or `None` when no
/// header cell is `heading`.
fn table_column<'t>(text: &'t str, heading: &str) -> Option<Vec<&'t str>> {
    let rows = table_cells(text, &[heading]).ok()?;
    Some(rows.into_iter().map(|row| row[0]).collect())
}

/// Each data row of the first markdown table in `text`, as its cells under
/// `headings` in that order, or the heading no header cell carries.
fn table_cells<'t>(text: &'t str, headings: &[&str]) -> Result<Vec<Vec<&'t str>>, String> {
    let rows = table_rows(text);
    let Some((header, data)) = rows.split_first() else {
        return Err("no table".to_string());
    };
    let indexes = headings
        .iter()
        .map(|heading| {
            header
                .iter()
                .position(|cell| cell == heading)
                .ok_or_else(|| format!("no table column headed {heading}"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(data
        .iter()
        .map(|row| {
            indexes
                .iter()
                .map(|&index| row.get(index).copied().unwrap_or(""))
                .collect()
        })
        .collect())
}

/// The spans of `text` set in backticks.
fn backtick_spans(text: &str) -> impl Iterator<Item = &str> {
    text.split('`').skip(1).step_by(2)
}

/// The wire tag a finding's `subject` carries at `locus`: the tag serde gives
/// the [`Subject`] variant a kind of that locus is about.
fn subject_tag(locus: Locus) -> String {
    let subject = match locus {
        Locus::Line | Locus::Path => Subject::Path(String::new()),
        Locus::Task => Subject::Task(String::new()),
        Locus::Run => Subject::Run,
    };
    match serde_json::to_value(subject).expect("a Subject serialises") {
        serde_json::Value::String(tag) => tag,
        serde_json::Value::Object(map) if map.len() == 1 => {
            map.into_iter().next().expect("one key").0
        }
        other => panic!("a Subject serialised as neither a tag nor a tagged value: {other}"),
    }
}

/// Every subject tag on the wire.
fn subject_tags() -> BTreeSet<String> {
    [Locus::Line, Locus::Path, Locus::Task, Locus::Run]
        .into_iter()
        .map(subject_tag)
        .collect()
}

/// The subject tags `cell` names, each as a whole backtick span.
fn named_subject_tags(cell: &str) -> BTreeSet<String> {
    let tags = subject_tags();
    backtick_spans(cell)
        .filter(|span| tags.contains(*span))
        .map(str::to_string)
        .collect()
}

/// Whether `kind` is the dispatcher's record of a detector that examined
/// nothing, which the registry gives one row of its own for every pattern.
fn is_dispatcher_unexamined(kind: &Kind) -> bool {
    matches!(kind, Kind::Unexamined { .. })
}

fn dispatcher_unexamined() -> Kind {
    Kind::all()
        .find(is_dispatcher_unexamined)
        .expect("some pattern has a dispatcher unexamined kind")
}

/// Whether a registry row's Token cell keys it by the dispatcher's unexamined
/// kind, named as a whole backtick span, rather than by a `--pattern` token.
fn keys_dispatcher_unexamined(token_cell: &str) -> bool {
    let token = dispatcher_unexamined().token();
    backtick_spans(token_cell).any(|span| span == token)
}

/// The subject tags a registry row's findings take: the dispatcher's
/// unexamined kind's for the row it keys, otherwise those of the detector
/// kinds of the patterns `values` names.
fn row_subject_tags(token_cell: &str, values: &str) -> BTreeSet<String> {
    if keys_dispatcher_unexamined(token_cell) {
        BTreeSet::from([subject_tag(dispatcher_unexamined().locus())])
    } else {
        detector_subject_tags(values)
    }
}

/// The subject tags the detector kinds of the patterns `values` names take.
fn detector_subject_tags(values: &str) -> BTreeSet<String> {
    let patterns: Vec<&str> = serde_variant_names::<Pattern>()
        .iter()
        .copied()
        .filter(|name| mentions_token(values, name))
        .collect();
    Kind::all()
        .filter(|kind| !is_dispatcher_unexamined(kind))
        .filter(|kind| {
            let name = serde_json::to_value(kind.pattern()).expect("a Pattern serialises");
            name.as_str().is_some_and(|name| patterns.contains(&name))
        })
        .map(|kind| subject_tag(kind.locus()))
        .collect()
}

/// `names` not named in any cell of the routing registry's `heading` column.
fn registry_column_gaps(names: &[&str], heading: &str) -> Vec<String> {
    let surface = &ROUTING_REGISTRY;
    let text = match scope_text(surface) {
        Ok(text) => text,
        Err(gap) => return vec![gap],
    };
    let Some(cells) = table_column(&text, heading) else {
        return vec![format!("{surface}: no table column headed {heading}")];
    };
    names
        .iter()
        .filter(|name| !cells.iter().any(|cell| mentions_token(cell, name)))
        .map(|name| format!("{name} missing from the {heading} column of {surface}"))
        .collect()
}

/// The names serde gives `T`'s variants: every value a `T` field can carry in
/// JSON. serde's derived `Deserialize` hands them to
/// `Deserializer::deserialize_enum`, where [`VariantNameProbe`] keeps them and
/// stops, so an enum is enumerated without a hand-kept list.
fn serde_variant_names<T: de::DeserializeOwned>() -> &'static [&'static str] {
    let mut names = None;
    let _ = T::deserialize(VariantNameProbe(&mut names));
    let type_name = std::any::type_name::<T>();
    names.unwrap_or_else(|| panic!("{type_name} does not deserialize as an enum"))
}

struct VariantNameProbe<'a>(&'a mut Option<&'static [&'static str]>);

impl<'de> de::Deserializer<'de> for VariantNameProbe<'_> {
    type Error = de::value::Error;

    fn deserialize_enum<V: Visitor<'de>>(
        self,
        _name: &'static str,
        variants: &'static [&'static str],
        _visitor: V,
    ) -> Result<V::Value, Self::Error> {
        *self.0 = Some(variants);
        Err(de::Error::custom("variant names captured"))
    }

    fn deserialize_any<V: Visitor<'de>>(self, _visitor: V) -> Result<V::Value, Self::Error> {
        Err(de::Error::custom("not an enum"))
    }

    serde::forward_to_deserialize_any! {
        bool i8 i16 i32 i64 u8 u16 u32 u64 f32 f64 char str string bytes byte_buf
        option unit unit_struct newtype_struct seq tuple tuple_struct map struct
        identifier ignored_any
    }
}

#[test]
fn every_pattern_token_is_registered_where_the_skill_invokes_detectors() {
    assert!(
        !pattern_flag::TOKENS.is_empty(),
        "reify_audit::pattern_flag::TOKENS is empty, so this parity check would pass vacuously"
    );
    let gaps = registration_gaps(pattern_flag::TOKENS, INVOCATION_SURFACES);
    assert!(
        gaps.is_empty(),
        "every `reify-audit --pattern` token must be registered wherever the /audit skill \
         invokes detectors; a token is registered by naming it on each surface listed. \
         {} gap(s):\n  {}",
        gaps.len(),
        gaps.join("\n  ")
    );
}

#[test]
fn every_pattern_token_has_a_routing_registry_row() {
    let gaps = registry_column_gaps(pattern_flag::TOKENS, TOKEN_COLUMN);
    assert!(
        gaps.is_empty(),
        "every `reify-audit --pattern` token needs a row, keyed in the {TOKEN_COLUMN} column, \
         in the /audit skill's routing registry, which records the token's Finding.pattern \
         values, the subject its findings carry (`Finding.subject`) and its routing notes. \
         {} gap(s):\n  {}",
        gaps.len(),
        gaps.join("\n  ")
    );
}

#[test]
fn every_finding_pattern_value_is_in_a_routing_registry_row() {
    let gaps = registry_column_gaps(serde_variant_names::<Pattern>(), PATTERN_VALUES_COLUMN);
    assert!(
        gaps.is_empty(),
        "every `Finding.pattern` value (a `reify_audit::Pattern` variant) must be named in the \
         {PATTERN_VALUES_COLUMN} column of a row of the /audit skill's routing registry, which \
         is how the skill maps a finding back to its token's routing notes. {} gap(s):\n  {}",
        gaps.len(),
        gaps.join("\n  ")
    );
}

/// The skill routes a finding on its subject: a task subject mints an
/// escalation id, anything else files under "audit". So each registry row's
/// subject cell names exactly the subjects its kinds take: its patterns'
/// detector kinds, or the dispatcher's unexamined kind for the row keyed by
/// it, derived from `Kind::locus` and the wire's own `Subject` tags.
#[test]
fn every_registry_row_names_exactly_the_subjects_its_kinds_findings_take() {
    let surface = &ROUTING_REGISTRY;
    let text = scope_text(surface).unwrap_or_else(|gap| panic!("{gap}"));
    let rows = table_cells(
        &text,
        &[TOKEN_COLUMN, PATTERN_VALUES_COLUMN, SUBJECT_COLUMN],
    )
    .unwrap_or_else(|gap| panic!("{surface}: {gap}"));
    assert!(
        !rows.is_empty(),
        "{surface} has no data rows, so this check would pass vacuously"
    );
    let gaps: Vec<String> = rows
        .iter()
        .filter_map(|row| {
            let [token, values, subjects] = row[..] else {
                unreachable!("table_cells returns one cell per heading")
            };
            let expected = row_subject_tags(token, values);
            let named = named_subject_tags(subjects);
            (named != expected).then(|| {
                format!("{token}: names {named:?}, but its kinds' findings take {expected:?}")
            })
        })
        .collect();
    assert!(
        gaps.is_empty(),
        "each row of {surface} must name, as backticked tags in its {SUBJECT_COLUMN} column, \
         exactly the subjects its kinds take. {} gap(s):\n  {}",
        gaps.len(),
        gaps.join("\n  ")
    );
}

/// The dispatcher's record of an unexamined detector is one axis across every
/// pattern, so the registry gives it one row of its own, keyed by its kind,
/// rather than a subject in each detector's row.
#[test]
fn the_registry_has_one_row_keyed_by_the_dispatchers_unexamined_kind() {
    let surface = &ROUTING_REGISTRY;
    let text = scope_text(surface).unwrap_or_else(|gap| panic!("{gap}"));
    let tokens = table_column(&text, TOKEN_COLUMN)
        .unwrap_or_else(|| panic!("{surface}: no table column headed {TOKEN_COLUMN}"));
    let keyed: Vec<&str> = tokens
        .into_iter()
        .filter(|cell| keys_dispatcher_unexamined(cell))
        .collect();
    assert_eq!(
        keyed.len(),
        1,
        "{surface} must have exactly one row whose {TOKEN_COLUMN} cell names `{}` (the \
         dispatcher's unexamined kind) as a backticked span; rows keyed by it: {keyed:?}",
        dispatcher_unexamined().token()
    );
}

#[test]
fn the_row_keyed_by_the_dispatchers_kind_takes_its_subject_whatever_patterns_it_names() {
    let unexamined = dispatcher_unexamined();
    let token_cell = format!("none: kind `{}`", unexamined.token());
    assert_eq!(
        row_subject_tags(&token_cell, "`PTodo`, `P2ConsumerStub`"),
        BTreeSet::from([subject_tag(unexamined.locus())])
    );
    assert_eq!(
        row_subject_tags("`P2`", "`P2ConsumerStub`"),
        BTreeSet::from([subject_tag(Locus::Task)])
    );
}

#[test]
fn named_subject_tags_takes_whole_backtick_spans_only() {
    let cell = "`path` for X; `task` for the inverse lane (`task-cites-deleted-path`)";
    assert_eq!(
        named_subject_tags(cell),
        BTreeSet::from(["path".to_string(), "task".to_string()])
    );
}

#[test]
fn serde_variant_names_lists_every_variant_in_declaration_order() {
    #[derive(Deserialize)]
    enum Probe {
        First,
        Second,
    }
    assert_eq!(serde_variant_names::<Probe>(), ["First", "Second"]);
}

#[test]
fn mentions_token_matches_whole_tokens_only() {
    assert!(mentions_token("P1|P2", "P1"));
    assert!(mentions_token("P1|P2", "P2"));
    assert!(mentions_token("`PDEAD`", "PDEAD"));
    assert!(mentions_token("P1\\|P2", "P2"));
    assert!(!mentions_token("P10", "P1"));
    assert!(!mentions_token("P5PhantomDone", "P5"));
    assert!(!mentions_token("PDEADX", "PDEAD"));
}

#[test]
fn table_column_takes_only_the_named_column_of_the_first_table() {
    let text = "Intro naming PInProse.\n\
                \n\
                | Token | Values | Notes |\n\
                |---|:---:|---|\n\
                | `PTOK` | `PValue`, `POther` | see PInNotes |\n\
                \n\
                | Token | Values |\n\
                |---|---|\n\
                | `PLATER` | `PLaterValue` |\n";
    assert_eq!(table_column(text, "Token"), Some(vec!["`PTOK`"]));
    assert_eq!(
        table_column(text, "Values"),
        Some(vec!["`PValue`, `POther`"])
    );
    assert_eq!(table_column(text, "Missing"), None);
}

/// Each surface and each registry column reports a name nothing registers,
/// whether as missing or as unresolvable, so the parity checks above can fail
/// on every one of them.
#[test]
fn an_unregistered_name_is_reported_on_every_surface_and_registry_column() {
    let unregistered = ["PNOTAREALDETECTOR"];
    let invocation_gaps = registration_gaps(&unregistered, INVOCATION_SURFACES);
    assert_eq!(
        invocation_gaps.len(),
        INVOCATION_SURFACES.len(),
        "expected exactly one gap per invocation surface; got:\n  {}",
        invocation_gaps.join("\n  ")
    );
    for heading in [TOKEN_COLUMN, PATTERN_VALUES_COLUMN] {
        let gaps = registry_column_gaps(&unregistered, heading);
        assert_eq!(
            gaps.len(),
            1,
            "expected exactly one gap for the {heading} registry column; got:\n  {}",
            gaps.join("\n  ")
        );
    }
}
