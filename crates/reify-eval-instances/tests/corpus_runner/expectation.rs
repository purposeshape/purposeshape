//! One `[[expect]]` row: what the host is answered at one path, in exactly
//! one of the forms of docs/prds/instances-on-the-core.md section 5.8 and
//! docs/prds/solve-on-the-core.md section 5.11; and the row keys that place
//! it in an entry's runs (row_placement.rs).
//!
//! A form of the solve plan requires the words an entry must need for the
//! row to wait for the leaf that compares it (section 12.1 rule 9), in one
//! table (`Form::required_words`): that leaf's word, or for a decision,
//! which ε₂ compares, any word built at or after the reference, and for a
//! decision word that is a written objective's reason
//! (`objectives-conflict`, `objective-undetermined`), `objective`, whose
//! leaf ζ compares it. A bare
//! `not-built-yet` requires none: β answers it, and owns no word. Which
//! leaf has written its comparison is answer_check.rs's.

use reify_core::{DiagnosticCode, InstancePath};
use serde::Deserialize;

use crate::decision_form::Decision;
use crate::display_forms::{ExpectedDrawn, RawDrawn};
use crate::expected_value::ExpectedValue;
use crate::needs::{Need, Owner};
use crate::objective_forms::{HintItem, PartRanks};
use crate::relation_forms::{
    Check, Counts, Duty, Gap, Measure, NotFailed, ProblemUnknowns, Report, Ties, Tolerance,
};
use crate::solve_settings::SolveSettings;

#[derive(Clone, Debug, Deserialize)]
#[serde(try_from = "RawExpectation")]
pub struct Expectation {
    pub path: Option<InstancePath>,
    pub after_edit: Option<u32>,
    pub form: Form,
    /// The key the row's form is written with, for a refusal to name.
    pub key: String,
    /// `run = "searches"`: compared only in the run with the searches.
    pub run: Option<RowRun>,
    /// Compared in the run with the searches only once, or only until, a
    /// word that gates rows is built.
    pub gate: Option<RowGate>,
    /// The solve settings this row is asked under, over the entry's.
    pub settings: Option<SolveSettings>,
    /// The tolerance a real value is compared within, which leaf λ's
    /// comparison reads.
    pub tolerance: Option<Tolerance>,
}

impl Expectation {
    pub fn is_uncoded_compile_error(&self) -> bool {
        matches!(self.form, Form::CompileError { code: None, .. })
    }

    /// What the entry must need for this row.
    pub fn required_words(&self) -> Vec<Requirement> {
        let mut required = self.form.required_words();
        if self.settings.is_some() {
            required.push(Requirement::word("a row-level `settings`", Need::Settings));
        }
        if self.tolerance.is_some() {
            required.push(Requirement::word(
                "a row-level `tolerance`",
                Need::RealSearch,
            ));
        }
        required
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RowRun {
    Searches,
}

/// Whether a gated row is compared once its word is built (`"built"`) or
/// until then (`"unbuilt"`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum GateState {
    Built,
    Unbuilt,
}

/// A row gated on a word that gates rows (`Need::gates_rows`), written
/// with that word's key in `ROW_GATES`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RowGate {
    pub word: Need,
    pub state: GateState,
}

/// One word that gates rows, and all the runner reads of it: the one table
/// that the loader, `RowGate` and the runs read
/// (docs/prds/solve-on-the-core.md section 5.11). A word marked
/// `gates_rows` in needs.rs has exactly one row here
/// (`tests::every_word_that_gates_rows_has_one_row_gate_read_by_its_key`).
pub struct RowGateRule {
    pub word: Need,
    /// The row key that writes a gate on the word.
    pub key: &'static str,
    /// The gate as a row writes it.
    read: fn(&RawExpectation) -> Option<GateState>,
    /// The one form an `"unbuilt"` row may pin, and its name: the one place
    /// the searches' pin may differ from the reference's.
    unbuilt_form: fn(&Form) -> bool,
    unbuilt_form_name: &'static str,
    /// Whether the reference, too, compares a `"built"` row only once the
    /// word is built: where the word's leaf builds the reference's side of
    /// the answer, rather than the reference finding it by listing
    /// candidates.
    reference_waits: bool,
}

pub const ROW_GATES: &[RowGateRule] = &[
    RowGateRule {
        word: Need::RoomsSearch,
        key: "rooms_search",
        read: |raw| raw.rooms_search,
        unbuilt_form: is_not_built_yet,
        unbuilt_form_name: "a `not-built-yet` failure",
        reference_waits: true,
    },
    RowGateRule {
        word: Need::NestedPoint,
        key: "nested_point",
        read: |raw| raw.nested_point,
        unbuilt_form: is_none_found,
        unbuilt_form_name: "a `none-found` decision",
        reference_waits: false,
    },
];

fn is_not_built_yet(form: &Form) -> bool {
    matches!(form, Form::Failure(failure) if failure.code == FailureCode::NotBuiltYet)
}

fn is_none_found(form: &Form) -> bool {
    matches!(form, Form::Decision(decision) if decision.is_none_found())
}

impl RowGate {
    /// The `ROW_GATES` row of `word`, which gates rows.
    fn rule(word: Need) -> &'static RowGateRule {
        ROW_GATES
            .iter()
            .find(|rule| rule.word == word)
            .unwrap_or_else(|| unreachable!("`{word}` gates no rows: ROW_GATES has no row for it"))
    }

    /// The row key that writes a gate on `word`.
    pub fn key(word: Need) -> &'static str {
        RowGate::rule(word).key
    }

    /// Whether the reference's `"built"` rows on `word` wait for it to be
    /// built: for `rooms-search`, whose leaf μ₂ builds the reference's side
    /// of the rooms answers; not for `nested-point`, whose nested point the
    /// reference finds by listing candidates.
    pub fn reference_waits_for(word: Need) -> bool {
        RowGate::rule(word).reference_waits
    }

    /// Whether the reference compares this row, where `built` says whether
    /// its word is built: never an `"unbuilt"` row, which pins the
    /// searches; a `"built"` row once its word is built, or before that
    /// where the reference does not wait for the word.
    pub fn compared_in_reference(self, built: bool) -> bool {
        self.state == GateState::Built && (built || !RowGate::reference_waits_for(self.word))
    }

    /// The rule for an `"unbuilt"` row, per word: the one place the
    /// searches' pin may differ from the reference's
    /// (docs/prds/solve-on-the-core.md section 5.11). For `nested-point` it
    /// is a `none-found` decision; for `rooms-search`, the failure
    /// `not-built-yet` that leaf μ₂ removes.
    fn check(self, form: &Form) -> Result<(), String> {
        let rule = RowGate::rule(self.word);
        if self.state == GateState::Built || (rule.unbuilt_form)(form) {
            return Ok(());
        }
        Err(format!(
            "`{} = \"unbuilt\"` is allowed only on {}: it is the one place the searches' \
             pin may differ from the reference's (docs/prds/solve-on-the-core.md section 5.11)",
            rule.key, rule.unbuilt_form_name
        ))
    }
}

/// A word an entry must need for a row, so that the row waits for the leaf
/// that compares it rather than failing on a form no one compares: what
/// requires it, and the words that meet it.
pub struct Requirement {
    pub what: String,
    pub met_by: RequiredWord,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RequiredWord {
    /// The word of the leaf that compares the form.
    Word(Need),
    /// Any word built at or after the reference (`Need::at_or_after_reference`). ε₂
    /// compares a decision, and builds `reference`; `counts`,
    /// `gap-origins`, `measure` and `groups` are built before it.
    AtOrAfterReference,
}

impl Requirement {
    pub fn word(what: &str, word: Need) -> Requirement {
        Requirement {
            what: what.to_string(),
            met_by: RequiredWord::Word(word),
        }
    }

    pub fn is_met_by(&self, needs: &[Need]) -> bool {
        match self.met_by {
            RequiredWord::Word(word) => needs.contains(&word),
            RequiredWord::AtOrAfterReference => {
                needs.iter().any(|need| need.at_or_after_reference())
            }
        }
    }

    /// The loader's refusal of an entry whose `needs` do not meet this.
    pub fn refusal(&self) -> String {
        let what = &self.what;
        match self.met_by {
            RequiredWord::Word(word) => format!(
                "{what} needs the word `{word}`, which `needs` does not list: the leaf that \
                 compares it owns that word"
            ),
            RequiredWord::AtOrAfterReference => {
                let words: Vec<&str> = Need::ALL
                    .iter()
                    .filter(|need| need.at_or_after_reference())
                    .map(|need| need.word())
                    .collect();
                format!(
                    "{what} needs a word built at or after the reference, one of `{}`, and \
                     `needs` lists none: the leaf that builds `{}` ({}) compares it, and an entry \
                     needing only words built before that would be ready, and fail, first",
                    words.join("`, `"),
                    Need::Reference,
                    Need::Reference.owner()
                )
            }
        }
    }
}

#[derive(Clone, Debug)]
#[expect(dead_code, reason = "read once entries run")] // debt: ticket tkt_0RXF3RZ3T23TSSXGWCWN0S20BF
pub enum Form {
    Value(ExpectedValue),
    Verdict(Verdict),
    Summary(SummaryCounts),
    Presence(Presence),
    Failure(Failure),
    UndeterminedBecause(UndeterminedClass),
    SameAs(InstancePath),
    /// A geometry description, by its printed form
    /// (docs/prds/geometry-on-the-core.md 5.4).
    Description(String),
    /// The names of an instance's members that are bodies, in declaration
    /// order (docs/prds/geometry-on-the-core.md 5.5), at its `/bodies`.
    Bodies(Vec<String>),
    /// An instance's display list, in order (docs/prds/geometry-on-the-core.md
    /// 5.8), at its `/display`.
    Display(Vec<ExpectedDrawn>),
    /// An instance's export set, each entry by its printed description, in
    /// order (docs/prds/geometry-on-the-core.md 5.8), at its `/export-set`.
    ExportSet(Vec<String>),
    Open {
        owner: Option<Owner>,
    },
    Roots(Vec<String>),
    Compile,
    CompileError {
        message: String,
        code: Option<DiagnosticCode>,
    },
    /// A warning of the second output, raised by the leaf that builds
    /// `raised_by`.
    CompileWarning {
        message: String,
        code: Option<DiagnosticCode>,
        raised_by: Need,
    },
    /// `compile = "no-warning"`: accepted with no error, and with no
    /// warning of the leaf that builds `raised_by`.
    CompileClean {
        raised_by: Need,
    },
    /// The entry file must not parse: the second output refuses it as not
    /// parsed.
    NotParsed(String),
    Decision(Box<Decision>),
    Counts(Counts),
    Ties(Ties),
    Gap(Gap),
    AffectedBy(Vec<InstancePath>),
    Groups(Vec<Vec<InstancePath>>),
    Measure(Measure),
    CountsFailure(InstancePath),
    Report(Report),
    Check(Check),
    NotFailed,
    Duty(Duty),
    Ranks(PartRanks),
    Hint(Vec<HintItem>),
    Problem(ProblemUnknowns),
    /// Whether the row's instance is one with `other`: written
    /// `identical_to` or `not_identical_to`.
    Identity {
        other: InstancePath,
        identical: bool,
    },
}

impl Form {
    /// What an entry must need for a row of this form: the words of the
    /// leaf that compares it. None for a form of the instance plan, which is
    /// compared today, or for a bare `not-built-yet`. This is the loader's
    /// rule, and holds after the leaf writes its comparison.
    pub fn required_words(&self) -> Vec<Requirement> {
        let by_word =
            |form: &str, word: Need| vec![Requirement::word(&format!("the `{form}` form"), word)];
        match self {
            Form::Decision(decision) => {
                let mut required: Vec<Requirement> = decision
                    .carried_keys()
                    .into_iter()
                    .map(|key| {
                        Requirement::word(
                            &format!("a decision carrying `{key}`"),
                            Need::SolveReport,
                        )
                    })
                    .collect();
                required.extend(decision.objective_reasons().into_iter().map(|word| {
                    Requirement::word(&format!("the decision word `{word}`"), Need::Objective)
                }));
                if decision.names_a_setting() {
                    required.push(Requirement::word(
                        "a `stopped_by` naming a setting or the range edge",
                        Need::Settings,
                    ));
                }
                required.push(Requirement {
                    what: "the `decision` form".to_string(),
                    met_by: RequiredWord::AtOrAfterReference,
                });
                required
            }
            Form::Failure(failure) => failure.required_words(),
            Form::Counts(_) => by_word("counts", Need::Counts),
            Form::Ties(_) => by_word("ties", Need::Counts),
            Form::Gap(_) => by_word("gap", Need::GapOrigins),
            Form::AffectedBy(_) => by_word("affected_by", Need::GapOrigins),
            Form::Groups(_) => by_word("groups", Need::Groups),
            Form::Measure(_) => by_word("measure", Need::Measure),
            Form::Report(_) => by_word("report", Need::SolveReport),
            Form::CountsFailure(_) => by_word("counts_failure", Need::SolveReport),
            Form::Check(_) => by_word("check", Need::SolveReport),
            Form::NotFailed => by_word("not_failed", Need::Objective),
            Form::Duty(_) => by_word("duty", Need::ResultInSolve),
            Form::Ranks(_) => by_word("ranks", Need::Objective),
            Form::Hint(_) => by_word("hint", Need::DecidedBelow),
            Form::Problem(_) => by_word("problem", Need::Claim),
            Form::Description(_) => by_word("description", Need::GeometryValue),
            Form::Bodies(_) => by_word("bodies", Need::GeometryValue),
            Form::Display(_) => by_word("display", Need::Display),
            Form::ExportSet(_) => by_word("export_set", Need::Display),
            Form::CompileWarning { raised_by, .. } => vec![Requirement::word(
                &format!("a `compile_warning` row raised by `{raised_by}`"),
                *raised_by,
            )],
            Form::CompileClean { raised_by } => vec![Requirement::word(
                &format!("a `compile = \"no-warning\"` row about `{raised_by}`'s warning"),
                *raised_by,
            )],
            Form::Identity { identical, .. } => by_word(
                if *identical {
                    "identical_to"
                } else {
                    "not_identical_to"
                },
                Need::PathArgument,
            ),
            Form::Value(_)
            | Form::Verdict(_)
            | Form::Summary(_)
            | Form::Presence(_)
            | Form::UndeterminedBecause(_)
            | Form::SameAs(_)
            | Form::Open { .. }
            | Form::Roots(_)
            | Form::Compile
            | Form::CompileError { .. }
            | Form::NotParsed(_) => Vec::new(),
        }
    }

    /// Whether the form pins a number: a value holding one, or a decision
    /// whose value part pins one.
    pub fn pins_a_number(&self) -> bool {
        match self {
            Form::Value(value) => value.holds_a_number(),
            Form::Decision(decision) => decision.pins_a_number(),
            _ => false,
        }
    }

    /// Whether the form is about a path. The file's roots and its compile
    /// outcome are about the whole entry.
    fn takes_path(&self) -> bool {
        !matches!(
            self,
            Form::Roots(_)
                | Form::Compile
                | Form::CompileError { .. }
                | Form::CompileWarning { .. }
                | Form::CompileClean { .. }
                | Form::NotParsed(_)
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Verdict {
    Satisfied,
    Violated,
    Undetermined,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Presence {
    Present,
    Absent,
    Undetermined,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum FailureCode {
    Cycle,
    Blocked,
    Limit,
    AmbiguousDeclaration,
    TypeArgumentUnresolved,
    NoKindSupplied,
    NotBuiltYet,
}

/// A failure: its code, and what the code carries where the row pins it.
/// Written as the bare code, or as `{ code, task?, kind?, objectives?,
/// blocked_by?, kernel? }`.
#[derive(Clone, Debug, PartialEq)]
pub struct Failure {
    pub code: FailureCode,
    /// The task a "not built yet" names.
    pub task: Option<Owner>,
    /// The kind of problem a "not built yet" names.
    pub kind: Option<String>,
    /// The objectives a refusal names, each as its source text.
    pub objectives: Vec<String>,
    /// What blocks a solve that answers "blocked".
    pub blocked_by: Option<InstancePath>,
    /// What a "no kind supplied" of the kernel slot names
    /// (docs/prds/geometry-on-the-core.md 5.5): `brep` or `mesh` of a
    /// geometry member, or else the name of the function a call's child
    /// kind would answer.
    pub kernel: Option<String>,
}

impl Failure {
    /// One required word per part the row pins beyond its code: the word of
    /// the leaf that compares that part.
    fn required_words(&self) -> Vec<Requirement> {
        let parts = [
            (!self.objectives.is_empty(), "objectives", Need::Objective),
            (self.task.is_some(), "task", Need::Groups),
            (self.kind.is_some(), "kind", Need::Groups),
            (self.blocked_by.is_some(), "blocked_by", Need::SolveReport),
            (self.kernel.is_some(), "kernel", Need::GeometryValue),
        ];
        parts
            .into_iter()
            .filter(|(pinned, _, _)| *pinned)
            .map(|(_, key, word)| Requirement::word(&format!("a failure naming `{key}`"), word))
            .collect()
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawFailure {
    code: FailureCode,
    task: Option<Owner>,
    kind: Option<String>,
    #[serde(default)]
    objectives: Vec<String>,
    #[serde(default, deserialize_with = "crate::path_text::optional_path")]
    blocked_by: Option<InstancePath>,
    kernel: Option<String>,
}

impl TryFrom<toml::Value> for Failure {
    type Error = String;

    fn try_from(written: toml::Value) -> Result<Self, String> {
        let raw: RawFailure = match written {
            toml::Value::String(_) => {
                let code: FailureCode = written
                    .try_into()
                    .map_err(|error| format!("`failure`: {error}"))?;
                return Ok(Failure {
                    code,
                    task: None,
                    kind: None,
                    objectives: Vec::new(),
                    blocked_by: None,
                    kernel: None,
                });
            }
            table => table
                .try_into()
                .map_err(|error| format!("`failure`: {error}"))?,
        };
        if !raw.objectives.is_empty() && raw.code != FailureCode::NotBuiltYet {
            return Err("`objectives` is carried only by the failure `not-built-yet`".to_string());
        }
        if (raw.task.is_some() || raw.kind.is_some()) && raw.code != FailureCode::NotBuiltYet {
            return Err(
                "`task` and `kind` are carried only by the failure `not-built-yet`".to_string(),
            );
        }
        if raw.blocked_by.is_some() && raw.code != FailureCode::Blocked {
            return Err("`blocked_by` is carried only by the failure `blocked`".to_string());
        }
        if raw.kernel.is_some() && raw.code != FailureCode::NoKindSupplied {
            return Err("`kernel` is carried only by the failure `no-kind-supplied`".to_string());
        }
        Ok(Failure {
            code: raw.code,
            task: raw.task,
            kind: raw.kind,
            objectives: raw.objectives,
            blocked_by: raw.blocked_by,
            kernel: raw.kernel,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum UndeterminedClass {
    Partial,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SummaryCounts {
    pub violated: u32,
    pub undetermined: u32,
    pub failed: u32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OpenRow {
    owner: Option<Owner>,
}

/// The values `compile` takes: the source is accepted (`"ok"`), or
/// accepted with no warning of the leaf `raised_by` names
/// (`"no-warning"`).
#[derive(Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Accepted {
    Ok,
    NoWarning,
}

/// A row as written: every form key optional, so the one-form rule is
/// checked here and reported in words.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawExpectation {
    #[serde(default, deserialize_with = "crate::path_text::optional_path")]
    path: Option<InstancePath>,
    after_edit: Option<u32>,
    value: Option<ExpectedValue>,
    verdict: Option<Verdict>,
    summary: Option<SummaryCounts>,
    presence: Option<Presence>,
    failure: Option<toml::Value>,
    undetermined_because: Option<UndeterminedClass>,
    #[serde(default, deserialize_with = "crate::path_text::optional_path")]
    same_as: Option<InstancePath>,
    description: Option<String>,
    bodies: Option<Vec<String>>,
    display: Option<Vec<RawDrawn>>,
    export_set: Option<Vec<String>>,
    open: Option<OpenRow>,
    roots: Option<Vec<String>>,
    compile: Option<Accepted>,
    compile_error: Option<String>,
    compile_warning: Option<String>,
    code: Option<DiagnosticCode>,
    raised_by: Option<Need>,
    not_parsed: Option<String>,
    decision: Option<Decision>,
    counts: Option<Counts>,
    ties: Option<Ties>,
    gap: Option<Gap>,
    #[serde(default, deserialize_with = "crate::path_text::optional_paths")]
    affected_by: Option<Vec<InstancePath>>,
    #[serde(default, deserialize_with = "optional_path_lists")]
    groups: Option<Vec<Vec<InstancePath>>>,
    measure: Option<Measure>,
    #[serde(default, deserialize_with = "crate::path_text::optional_path")]
    counts_failure: Option<InstancePath>,
    report: Option<Report>,
    check: Option<Check>,
    not_failed: Option<NotFailed>,
    duty: Option<Duty>,
    ranks: Option<PartRanks>,
    hint: Option<Vec<HintItem>>,
    problem: Option<ProblemUnknowns>,
    #[serde(default, deserialize_with = "crate::path_text::optional_path")]
    identical_to: Option<InstancePath>,
    #[serde(default, deserialize_with = "crate::path_text::optional_path")]
    not_identical_to: Option<InstancePath>,
    run: Option<RowRun>,
    nested_point: Option<GateState>,
    rooms_search: Option<GateState>,
    settings: Option<SolveSettings>,
    tolerance: Option<Tolerance>,
    /// The catalogue's cell, verbatim, where the form says less than it.
    as_written: Option<String>,
}

/// The word whose leaf raises the warning a row pins, where the row is a
/// `compile_warning` or `compile = "no-warning"` row (`pins_a_warning`):
/// required there, refused elsewhere, and one of the words whose leaves
/// raise compile warnings.
fn raised_by(written: Option<Need>, pins_a_warning: bool) -> Result<Option<Need>, String> {
    let warning_words = || {
        let words: Vec<&str> = Need::ALL
            .iter()
            .filter(|need| need.raises_compile_warnings())
            .map(|need| need.word())
            .collect();
        format!("`{}`", words.join("`, `"))
    };
    match (written, pins_a_warning) {
        (None, false) => Ok(None),
        (Some(_), false) => Err(
            "`raised_by` is allowed only beside `compile_warning` or `compile = \"no-warning\"`"
                .to_string(),
        ),
        (None, true) => Err(format!(
            "a `compile_warning` or `compile = \"no-warning\"` row needs `raised_by`: the word \
             of the leaf whose warning it pins, one of {}",
            warning_words()
        )),
        (Some(word), true) if !word.raises_compile_warnings() => Err(format!(
            "`raised_by = \"{word}\"`: the leaf that builds `{word}` raises no compile warning; \
             `raised_by` is one of {}",
            warning_words()
        )),
        (Some(word), true) => Ok(Some(word)),
    }
}

fn optional_path_lists<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Vec<Vec<InstancePath>>>, D::Error> {
    crate::path_text::path_lists(deserializer).map(Some)
}

impl TryFrom<RawExpectation> for Expectation {
    type Error = String;

    fn try_from(raw: RawExpectation) -> Result<Self, String> {
        // Read before the form keys are moved out of `raw`.
        let gates: Vec<RowGate> = ROW_GATES
            .iter()
            .filter_map(|rule| {
                (rule.read)(&raw).map(|state| RowGate {
                    word: rule.word,
                    state,
                })
            })
            .collect();
        if let (Some(edit), Some(_)) = (raw.after_edit, &raw.settings) {
            // The edited session keeps the inputs it was loaded with
            // (`Loaded::edit`), so the row could not be asked under its own.
            return Err(format!(
                "a row asked after an edit (`after_edit = {edit}`) cannot set `settings`: the \
                 edited session keeps the settings it was loaded with"
            ));
        }
        if raw.code.is_some() && raw.compile_error.is_none() && raw.compile_warning.is_none() {
            return Err(
                "`code` is allowed only beside `compile_error` or `compile_warning`".to_string(),
            );
        }
        let raised_by = raised_by(
            raw.raised_by,
            raw.compile_warning.is_some() || raw.compile == Some(Accepted::NoWarning),
        )?;
        if raw
            .as_written
            .as_deref()
            .is_some_and(|text| text.trim().is_empty())
        {
            return Err("`as_written` is blank".to_string());
        }
        let failure = raw.failure.map(Failure::try_from).transpose()?;
        let display = raw
            .display
            .map(crate::display_forms::drawn_items)
            .transpose()?;
        let code = raw.code;
        let candidates = [
            ("value", raw.value.map(Form::Value)),
            ("verdict", raw.verdict.map(Form::Verdict)),
            ("summary", raw.summary.map(Form::Summary)),
            ("presence", raw.presence.map(Form::Presence)),
            ("failure", failure.map(Form::Failure)),
            (
                "undetermined_because",
                raw.undetermined_because.map(Form::UndeterminedBecause),
            ),
            ("same_as", raw.same_as.map(Form::SameAs)),
            ("description", raw.description.map(Form::Description)),
            ("bodies", raw.bodies.map(Form::Bodies)),
            ("display", display.map(Form::Display)),
            ("export_set", raw.export_set.map(Form::ExportSet)),
            (
                "open",
                raw.open.map(|open| Form::Open { owner: open.owner }),
            ),
            ("roots", raw.roots.map(Form::Roots)),
            (
                "compile",
                raw.compile.and_then(|accepted| match accepted {
                    Accepted::Ok => Some(Form::Compile),
                    Accepted::NoWarning => {
                        raised_by.map(|raised_by| Form::CompileClean { raised_by })
                    }
                }),
            ),
            (
                "compile_error",
                raw.compile_error
                    .map(|message| Form::CompileError { message, code }),
            ),
            (
                "compile_warning",
                raw.compile_warning
                    .zip(raised_by)
                    .map(|(message, raised_by)| Form::CompileWarning {
                        message,
                        code,
                        raised_by,
                    }),
            ),
            ("not_parsed", raw.not_parsed.map(Form::NotParsed)),
            (
                "decision",
                raw.decision
                    .map(|decision| Form::Decision(Box::new(decision))),
            ),
            ("counts", raw.counts.map(Form::Counts)),
            ("ties", raw.ties.map(Form::Ties)),
            ("gap", raw.gap.map(Form::Gap)),
            ("affected_by", raw.affected_by.map(Form::AffectedBy)),
            ("groups", raw.groups.map(Form::Groups)),
            ("measure", raw.measure.map(Form::Measure)),
            (
                "counts_failure",
                raw.counts_failure.map(Form::CountsFailure),
            ),
            ("report", raw.report.map(Form::Report)),
            ("check", raw.check.map(Form::Check)),
            (
                "not_failed",
                raw.not_failed.map(|NotFailed {}| Form::NotFailed),
            ),
            ("duty", raw.duty.map(Form::Duty)),
            ("ranks", raw.ranks.map(Form::Ranks)),
            ("hint", raw.hint.map(Form::Hint)),
            ("problem", raw.problem.map(Form::Problem)),
            (
                "identical_to",
                raw.identical_to.map(|other| Form::Identity {
                    other,
                    identical: true,
                }),
            ),
            (
                "not_identical_to",
                raw.not_identical_to.map(|other| Form::Identity {
                    other,
                    identical: false,
                }),
            ),
        ];
        let keys: Vec<&str> = candidates.iter().map(|(key, _)| *key).collect();
        let mut present: Vec<(&str, Form)> = candidates
            .into_iter()
            .filter_map(|(key, form)| form.map(|form| (key, form)))
            .collect();
        let (key, form) = match present.len() {
            1 => present.remove(0),
            0 => {
                return Err(format!(
                    "an [[expect]] row needs exactly one form, one of `{}`; it has none",
                    keys.join("`, `")
                ));
            }
            _ => {
                let found: Vec<&str> = present.iter().map(|(key, _)| *key).collect();
                return Err(format!(
                    "an [[expect]] row needs exactly one form; it has `{}`",
                    found.join("`, `")
                ));
            }
        };
        match (form.takes_path(), &raw.path) {
            (true, None) => return Err(format!("the `{key}` form needs a `path`")),
            (false, Some(path)) => {
                return Err(format!("the `{key}` form takes no `path`, got `{path}`"));
            }
            _ => {}
        }
        let gate = match gates.as_slice() {
            [] => None,
            [gate] => Some(*gate),
            _ => {
                let keys: Vec<&str> = gates.iter().map(|gate| RowGate::key(gate.word)).collect();
                return Err(format!(
                    "a row is gated on one word at most; it writes `{}`",
                    keys.join("` and `")
                ));
            }
        };
        if let Some(gate) = gate {
            gate.check(&form)?;
        }
        Ok(Expectation {
            path: raw.path,
            after_edit: raw.after_edit,
            form,
            key: key.to_string(),
            run: raw.run,
            gate,
            settings: raw.settings,
            tolerance: raw.tolerance,
        })
    }
}

#[cfg(test)]
mod tests {
    use serde::Deserialize;

    use super::{Expectation, Form, GateState, ROW_GATES, RowGate};
    use crate::display_forms::ExpectedDrawn;
    use crate::needs::Need;

    #[derive(Deserialize)]
    struct Rows {
        expect: Vec<Expectation>,
    }

    fn read(row: &str) -> Result<Expectation, String> {
        toml::from_str::<Rows>(&format!("[[expect]]\npath = \"Asm.x\"\n{row}\n"))
            .map(|mut rows| rows.expect.remove(0))
            .map_err(|error| error.to_string())
    }

    /// Each word marked `gates_rows` in needs.rs has exactly one row of
    /// `ROW_GATES`, and no other word has one; each row's key is read into
    /// a gate on its word, and has a rule for `"unbuilt"`.
    /// A `description` row is the geometry plan's: an entry pinning one
    /// needs `geometry-value`, whose leaf γ (#12296) compares it.
    #[test]
    fn a_description_row_needs_geometry_value() {
        let row = |needs: &str| {
            format!(
                "tests = \"t\"\nrule = \"r\"\nprovenance = \"p\"\nneeds = {needs}\n\
                 answer_basis = \"stated\"\n\n[[expect]]\npath = \"Block.body\"\n\
                 description = \"box(1, 1, 1)\"\n"
            )
        };
        let loaded =
            crate::entry::EntryRecord::from_toml(&row(r#"["instance", "geometry-value"]"#))
                .unwrap_or_else(|error| {
                    panic!("a description row needing its word loads: {error}")
                });
        assert!(matches!(
            &loaded.expect[0].form,
            Form::Description(text) if text == "box(1, 1, 1)"
        ));
        let refused = crate::entry::EntryRecord::from_toml(&row(r#"["instance"]"#))
            .expect_err("a description row whose entry lacks `geometry-value` is refused");
        assert!(
            refused.to_string().contains("geometry-value"),
            "the refusal names the word, got: {refused}"
        );
    }

    /// An entry of one `[[expect]]` row at `path` written `form`, needing
    /// `needs`.
    fn entry(needs: &str, path: &str, form: &str) -> String {
        format!(
            "tests = \"t\"\nrule = \"r\"\nprovenance = \"p\"\nneeds = {needs}\n\
             answer_basis = \"stated\"\n\n[[expect]]\npath = \"{path}\"\n{form}\n"
        )
    }

    /// A `display` row is the geometry plan's (docs/prds/geometry-on-the-core.md
    /// 5.8): an entry pinning one needs `display`, whose leaf ι (#12303)
    /// compares it. Its items are read in order, `hidden` false where it is
    /// not written and a sub's `at` none where it is not.
    #[test]
    fn a_display_row_needs_display() {
        let form = r#"display = [{ body = "a" }, { sub = "b", at = "t", hidden = true }]"#;
        let loaded = crate::entry::EntryRecord::from_toml(&entry(
            r#"["instance", "geometry-value", "display"]"#,
            "Pair/display",
            form,
        ))
        .unwrap_or_else(|error| panic!("a display row needing its word loads: {error}"));
        let expected = [
            ExpectedDrawn::Body {
                name: "a".to_string(),
                hidden: false,
            },
            ExpectedDrawn::Sub {
                name: "b".to_string(),
                hidden: true,
                at: Some("t".to_string()),
            },
        ];
        assert!(
            matches!(&loaded.expect[0].form, Form::Display(items) if items[..] == expected[..]),
            "the two items, in order: {:?}",
            loaded.expect[0].form
        );
        let refused = crate::entry::EntryRecord::from_toml(&entry(
            r#"["instance", "geometry-value"]"#,
            "Pair/display",
            form,
        ))
        .expect_err("a display row whose entry lacks `display` is refused");
        assert!(
            refused.to_string().contains("`display`"),
            "the refusal names the word, got: {refused}"
        );
    }

    /// An `export_set` row is compared by leaf ι (#12303) too: an entry
    /// pinning one needs `display`. Its descriptions are read in order.
    #[test]
    fn an_export_set_row_needs_display() {
        let form = r#"export_set = ["box(1, 1, 1)"]"#;
        let loaded = crate::entry::EntryRecord::from_toml(&entry(
            r#"["instance", "geometry-value", "display"]"#,
            "Pair/export-set",
            form,
        ))
        .unwrap_or_else(|error| panic!("an export_set row needing its word loads: {error}"));
        assert!(
            matches!(&loaded.expect[0].form, Form::ExportSet(set) if set[..] == ["box(1, 1, 1)"]),
            "the one description: {:?}",
            loaded.expect[0].form
        );
        let refused = crate::entry::EntryRecord::from_toml(&entry(
            r#"["instance", "geometry-value"]"#,
            "Pair/export-set",
            form,
        ))
        .expect_err("an export_set row whose entry lacks `display` is refused");
        assert!(
            refused.to_string().contains("`display`"),
            "the refusal names the word, got: {refused}"
        );
    }

    /// A display item is a body or a sub, exactly one, and only a sub has a
    /// placement: an item writing both, neither, or `at` on a body is
    /// refused, naming the item.
    #[test]
    fn a_display_item_that_is_not_one_body_or_one_sub_is_refused_naming_it() {
        for (item, says) in [
            (r#"{ body = "a", sub = "b" }"#, "both"),
            (r#"{ hidden = true }"#, "neither"),
            (r#"{ body = "a", at = "t" }"#, "`at` on a body"),
        ] {
            match read(&format!("display = [{item}]")) {
                Ok(row) => panic!("a display item writing {says} is refused, got {row:?}"),
                Err(error) => assert!(
                    error.contains("display item 1"),
                    "the refusal of an item writing {says} names the item: {error}"
                ),
            }
        }
    }

    #[test]
    fn every_word_that_gates_rows_has_one_row_gate_read_by_its_key() {
        for word in Need::ALL.iter().copied() {
            let rows = ROW_GATES.iter().filter(|rule| rule.word == word).count();
            assert_eq!(
                rows,
                usize::from(word.gates_rows()),
                "`{word}`: one ROW_GATES row exactly when it is marked `gates_rows`"
            );
        }
        for rule in ROW_GATES {
            let decided = "decision = { word = \"decided\", value = \"1 mm\" }";
            let built = read(&format!("{decided}\n{} = \"built\"", rule.key))
                .unwrap_or_else(|error| panic!("`{}` reads: {error}", rule.key));
            assert_eq!(
                built.gate,
                Some(RowGate {
                    word: rule.word,
                    state: GateState::Built
                }),
                "`{}` writes a gate on `{}`",
                rule.key,
                rule.word
            );
            assert_eq!(RowGate::key(rule.word), rule.key);
            match read(&format!("{decided}\n{} = \"unbuilt\"", rule.key)) {
                Ok(_) => panic!("`{} = \"unbuilt\"` on a decided value is refused", rule.key),
                Err(error) => assert!(
                    error.contains(&format!("`{} = \"unbuilt\"`", rule.key)),
                    "the refusal names the key: {error}"
                ),
            }
        }
    }
}
