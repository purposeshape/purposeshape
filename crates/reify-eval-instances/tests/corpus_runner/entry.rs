//! One entry's expectations file, `<name>.toml`, loaded with a closed set of
//! keys: a key no entry may carry fails the load, naming the key.

use std::collections::HashSet;
use std::fmt;

use reify_core::{DefinitionName, InstancePath};
use serde::Deserialize;

use crate::expectation::{Expectation, Form, Requirement, RowGate};
use crate::expected_value::ExpectedValue;
use crate::needs::Need;
use crate::row_placement;
use crate::solve_settings::{PATH_DEPTH, SolveSettings};

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EntryRecord {
    pub tests: String,
    pub rule: String,
    pub provenance: String,
    pub needs: Vec<Need>,
    pub answer_basis: String,
    pub today: Option<String>,
    pub note: Option<String>,
    pub not_pinned: Option<String>,
    /// The answers the options Leo turned down gave.
    pub options_not_picked: Option<String>,
    /// Whether the listed candidates prove the answer
    /// (docs/prds/solve-on-the-core.corpus.md, "How to read an entry").
    pub candidates_line: Option<CandidatesLine>,
    /// The entry file of a multi-file entry, whose sources sit in a
    /// directory named after the entry.
    pub entry_file: Option<String>,
    pub settings: Option<Settings>,
    pub candidates: Option<Candidates>,
    #[serde(default)]
    pub edits: Vec<Edit>,
    pub expect: Vec<Expectation>,
}

/// The limits that change answers: the instance layer's path depth, the
/// solve settings of docs/prds/solve-on-the-core.md section 5.10, and
/// whether the geometry member row is emptied
/// (docs/prds/geometry-on-the-core.md 5.1, D26).
#[derive(Clone, Debug, Deserialize)]
#[serde(try_from = "toml::Table")]
pub struct Settings {
    pub path_depth: Option<u32>,
    pub geometry_member_row: Option<GeometryMemberRow>,
    pub solve: SolveSettings,
}

/// The key of `[settings]` that empties the table of member kinds'
/// geometry member row for every run of the entry.
pub const GEOMETRY_MEMBER_ROW: &str = "geometry_member_row";

/// What an entry may set the geometry member row to: only `"empty"`, for
/// an entry that tests a member whose row is empty (the row is always
/// filled otherwise).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GeometryMemberRow {
    Empty,
}

impl TryFrom<toml::Value> for GeometryMemberRow {
    type Error = String;

    fn try_from(written: toml::Value) -> Result<Self, String> {
        match written.as_str() {
            Some("empty") => Ok(GeometryMemberRow::Empty),
            Some(other) => Err(format!(
                "`{GEOMETRY_MEMBER_ROW}`: unknown value `{other}`, expected `empty`"
            )),
            None => Err(format!(
                "`{GEOMETRY_MEMBER_ROW}`: expected the text `empty`, got `{written}`"
            )),
        }
    }
}

impl TryFrom<toml::Table> for Settings {
    type Error = String;

    fn try_from(mut table: toml::Table) -> Result<Self, String> {
        let path_depth = table
            .remove(PATH_DEPTH)
            .map(|written| {
                written
                    .try_into::<u32>()
                    .map_err(|error| format!("`{PATH_DEPTH}`: {error}"))
            })
            .transpose()?;
        let geometry_member_row = table
            .remove(GEOMETRY_MEMBER_ROW)
            .map(GeometryMemberRow::try_from)
            .transpose()?;
        let solve = SolveSettings::read_beside(table, &[PATH_DEPTH, GEOMETRY_MEMBER_ROW])?;
        Ok(Settings {
            path_depth,
            geometry_member_row,
            solve,
        })
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CandidatesLine {
    pub holds: Holds,
    /// The catalogue's line, verbatim.
    pub text: String,
    /// The roots whose lists prove the answer, where the line says partly.
    pub roots_yes: Option<Vec<String>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Holds {
    Yes,
    /// Yes, the default's real unknown by halving between listed values
    /// (docs/prds/solve-on-the-core.md section 5.6 step 1, decision D15).
    YesByHalving,
    Partly,
    NoRealValued,
    NoOtherReason,
}

/// The values the reference tries for each unknown, every combination of
/// a part's lists (docs/prds/solve-on-the-core.md 5.5).
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Candidates {
    pub note: Option<String>,
    pub unknown: Vec<CandidateList>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CandidateList {
    #[serde(deserialize_with = "crate::path_text::path")]
    pub path: InstancePath,
    pub values: Vec<ExpectedValue>,
    /// The catalogue's mark on the list of a real unknown the default
    /// chooses: the reference finds its stretch by halving between the
    /// listed values (section 5.6 step 1), and leaf ζ, which owns
    /// `objective`, compares the answer within that finder's tolerance.
    #[serde(default)]
    pub by_halving: bool,
}

/// One edit, applied to the text the edit before it left.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Edit {
    pub definition: String,
    pub replace: String,
    pub by: String,
}

#[derive(Clone, Debug)]
pub struct LoadError(String);

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl EntryRecord {
    pub fn from_toml(text: &str) -> Result<EntryRecord, LoadError> {
        let record: EntryRecord =
            toml::from_str(text).map_err(|error| LoadError(error.to_string()))?;
        record.check().map_err(LoadError)?;
        Ok(record)
    }

    /// The roots the entry lists candidates for.
    pub fn candidate_roots(&self) -> HashSet<DefinitionName> {
        self.candidates
            .iter()
            .flat_map(|candidates| &candidates.unknown)
            .map(|list| list.path.root().clone())
            .collect()
    }

    /// The roots of the candidate lists marked `by_halving`.
    pub fn halving_roots(&self) -> HashSet<DefinitionName> {
        self.halving_lists()
            .map(|list| list.path.root().clone())
            .collect()
    }

    fn halving_lists(&self) -> impl Iterator<Item = &CandidateList> {
        self.candidates
            .iter()
            .flat_map(|candidates| &candidates.unknown)
            .filter(|list| list.by_halving)
    }

    /// Every prose key the entry carries, by name. Prose is for the reader;
    /// the runner only checks that each says something.
    fn prose(&self) -> Vec<(&'static str, &str)> {
        let candidates_note = self.candidates.as_ref().and_then(|c| c.note.as_deref());
        let candidates_line = self.candidates_line.as_ref().map(|line| line.text.as_str());
        [
            ("tests", Some(self.tests.as_str())),
            ("rule", Some(self.rule.as_str())),
            ("provenance", Some(self.provenance.as_str())),
            ("answer_basis", Some(self.answer_basis.as_str())),
            ("today", self.today.as_deref()),
            ("note", self.note.as_deref()),
            ("not_pinned", self.not_pinned.as_deref()),
            ("options_not_picked", self.options_not_picked.as_deref()),
            ("candidates.note", candidates_note),
            ("candidates_line.text", candidates_line),
        ]
        .into_iter()
        .filter_map(|(key, text)| text.map(|text| (key, text)))
        .collect()
    }

    /// What the key set alone cannot say.
    fn check(&self) -> Result<(), String> {
        if let Some((key, _)) = self
            .prose()
            .into_iter()
            .find(|(_, text)| text.trim().is_empty())
        {
            return Err(format!("`{key}` is blank"));
        }
        if let Some(need) = self
            .needs
            .iter()
            .enumerate()
            .find_map(|(at, need)| self.needs[..at].contains(need).then_some(need))
        {
            return Err(format!("`needs` lists `{need}` more than once"));
        }
        if self.expect.is_empty() {
            return Err("an entry needs at least one [[expect]] row".to_string());
        }
        let uncoded = self
            .expect
            .iter()
            .any(Expectation::is_uncoded_compile_error);
        let owned_by_instance_plan = self.needs.iter().all(|need| need.owned_by_instance_plan());
        if uncoded && owned_by_instance_plan {
            return Err(
                "a `compile_error` row needs a `code`: every compile error the instance plan \
                 adds has a DiagnosticCode (crates/reify-core/src/diagnostics.rs); only an \
                 entry that needs a word owned outside that plan may leave it out"
                    .to_string(),
            );
        }
        self.check_not_parsed_row()?;
        self.check_solve_plan_rows()?;
        for row in &self.expect {
            if let Some(edit) = row.after_edit
                && !(1..=self.edits.len()).contains(&(edit as usize))
            {
                return Err(format!(
                    "`after_edit = {edit}` names no edit; the entry has {} edits",
                    self.edits.len()
                ));
            }
        }
        Ok(())
    }

    /// A `not_parsed` row is its entry's only row, about the entry file as
    /// written: a file that does not parse answers nothing else, so the
    /// compile step compares that row alone, and any row beside it would
    /// load and never be compared.
    fn check_not_parsed_row(&self) -> Result<(), String> {
        let Some(at) = self
            .expect
            .iter()
            .position(|row| matches!(row.form, Form::NotParsed(_)))
        else {
            return Ok(());
        };
        if let Some((_, other)) = self
            .expect
            .iter()
            .enumerate()
            .find(|(other_at, _)| *other_at != at)
        {
            return Err(format!(
                "a `not_parsed` row is its entry's only row: an entry file that does not parse \
                 answers nothing else, and the compile step compares that row alone; this entry \
                 has a `{}` row beside it",
                other.key
            ));
        }
        if let Some(edit) = self.expect[at].after_edit {
            return Err(format!(
                "a `not_parsed` row is about the entry file as written, which the compile step \
                 reads; it takes no `after_edit`, got `after_edit = {edit}`"
            ));
        }
        Ok(())
    }

    /// The solve plan's rules: each form, setting and gate the entry pins
    /// is one whose comparing leaf's word it needs, and each row is
    /// compared in some run.
    fn check_solve_plan_rows(&self) -> Result<(), String> {
        let entry_settings = self
            .settings
            .iter()
            .flat_map(|settings| settings.solve.keys())
            .map(|key| {
                Requirement::word(
                    &format!("the `[settings]` key `{}`", key.key()),
                    Need::Settings,
                )
            });
        let rows = self.expect.iter().flat_map(Expectation::required_words);
        let halving_lists = self.halving_lists().map(|list| {
            Requirement::word(
                &format!("the `by_halving` list of `{}`", list.path),
                Need::Objective,
            )
        });
        if let Some(unmet) = entry_settings
            .chain(rows)
            .chain(halving_lists)
            .find(|required| !required.is_met_by(&self.needs))
        {
            return Err(unmet.refusal());
        }
        if let Some(gate) = self
            .expect
            .iter()
            .filter_map(|row| row.gate)
            .find(|gate| !self.needs.contains(&gate.word))
        {
            return Err(format!(
                "a `{}` row is gated on the word `{}`, which `needs` does not list",
                RowGate::key(gate.word),
                gate.word
            ));
        }
        if let Some(line) = &self.candidates_line
            && line.roots_yes.is_some()
            && line.holds != Holds::Partly
        {
            return Err("`candidates_line.roots_yes` belongs to a line that holds `partly`".into());
        }
        let candidate_roots = self.candidate_roots();
        if let Some(row) = self
            .expect
            .iter()
            .find(|row| !row_placement::compared_in_some_run(row, &self.needs, &candidate_roots))
        {
            let path = row
                .path
                .as_ref()
                .map_or_else(String::new, |path| format!(" at `{path}`"));
            return Err(format!(
                "the row{path} is compared in no run: the reference compares only rows about \
                 a root that lists candidates, and not one marked for the searches, and the \
                 entry needs no search's word (docs/prds/solve-on-the-core.md section 5.11)"
            ));
        }
        Ok(())
    }
}

#[test]
fn a_needs_word_listed_twice_is_refused_by_name() {
    let text = r#"tests = "t"
rule = "r"
provenance = "p"
needs = ["roots", "instance", "roots"]
answer_basis = "stated"

[[expect]]
roots = ["Asm"]
"#;
    match EntryRecord::from_toml(text) {
        Ok(_) => panic!("an entry listing `roots` twice in `needs` must be refused"),
        Err(error) => assert_eq!(error.to_string(), "`needs` lists `roots` more than once"),
    }
}

/// The head of a one-row entry whose `[settings]` empties the geometry
/// member row with `value`, followed by its row.
fn emptied_row_entry(value: &str) -> String {
    format!(
        r#"tests = "t"
rule = "r"
provenance = "p"
needs = ["instance"]
answer_basis = "stated"

[settings]
geometry_member_row = {value}

[[expect]]
path = "Block.w"
presence = "present"
"#
    )
}

#[test]
fn an_entry_may_empty_the_geometry_member_row_and_no_other_value_is_read() {
    let loaded = crate::seeded::seeded(
        "geometry-member-row-emptied",
        &emptied_row_entry(r#""empty""#),
        "structure def Block { param w : Length = 1mm }\n",
    );
    let row = loaded
        .record
        .settings
        .as_ref()
        .and_then(|settings| settings.geometry_member_row);
    assert_eq!(row, Some(GeometryMemberRow::Empty));

    for refused in [r#""full""#, "1"] {
        match EntryRecord::from_toml(&emptied_row_entry(refused)) {
            Ok(_) => panic!("`geometry_member_row = {refused}` must be refused"),
            Err(error) => assert!(
                error.to_string().contains("geometry_member_row"),
                "the refusal must name the setting, got: {error}"
            ),
        }
    }
    let unknown = EntryRecord::from_toml(&emptied_row_entry(r#""full""#))
        .expect_err("an unknown value is refused");
    assert!(
        unknown.to_string().contains("`full`"),
        "the refusal must name the value, got: {unknown}"
    );
}
