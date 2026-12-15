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
use crate::expected_value::ExpectedValue;
use crate::needs::{Need, Owner};
use crate::objective_forms::{HintItem, PartRanks};
use crate::relation_forms::{
    Check, Counts, DiffersFrom, Duty, Gap, Measure, NearPath, NotFailed, ProblemUnknowns, Report,
    Ties, Tolerance,
};
use crate::solve_settings::SolveSettings;

#[derive(Clone, Debug, Deserialize)]
#[serde(try_from = "RawExpectation")]
pub struct Expectation {
    pub path: Option<InstancePath>,
    pub after_edit: Option<u32>,
    pub form: Form,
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

/// A row gated on a word that gates rows (`Need::gates_rows`): written
/// `nested_point = "..."` for `nested-point` or `rooms_search = "..."` for
/// `rooms-search`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RowGate {
    pub word: Need,
    pub state: GateState,
}

impl RowGate {
    /// The row key that writes a gate on `word`.
    pub fn key(word: Need) -> &'static str {
        match word {
            Need::NestedPoint => "nested_point",
            Need::RoomsSearch => "rooms_search",
            other => unreachable!("`{other}` gates no rows"),
        }
    }

    /// The rule for an `"unbuilt"` row, per word: the one place the
    /// searches' pin may differ from the reference's
    /// (docs/prds/solve-on-the-core.md section 5.11). For `nested-point` it
    /// is a `none-found` decision; for `rooms-search`, the failure
    /// `not-built-yet` that leaf μ₂ removes.
    fn check(self, form: &Form) -> Result<(), String> {
        if self.state == GateState::Built {
            return Ok(());
        }
        let (allowed, on) = match self.word {
            Need::NestedPoint => (
                matches!(form, Form::Decision(decision) if decision.is_none_found()),
                "a `none-found` decision",
            ),
            Need::RoomsSearch => (
                matches!(form, Form::Failure(failure) if failure.code == FailureCode::NotBuiltYet),
                "a `not-built-yet` failure",
            ),
            other => unreachable!("`{other}` gates no rows"),
        };
        if allowed {
            return Ok(());
        }
        Err(format!(
            "`{} = \"unbuilt\"` is allowed only on {on}: it is the one place the searches' \
             pin may differ from the reference's (docs/prds/solve-on-the-core.md section 5.11)",
            RowGate::key(self.word)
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
    DiffersFrom(DiffersFrom),
    NearPath(NearPath),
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
            Form::DiffersFrom(_) => by_word("differs_from", Need::CostForms),
            Form::NearPath(_) => by_word("near_path", Need::CostForms),
            Form::NotFailed => by_word("not_failed", Need::Objective),
            Form::Duty(_) => by_word("duty", Need::ResultInSolve),
            Form::Ranks(_) => by_word("ranks", Need::Objective),
            Form::Hint(_) => by_word("hint", Need::DecidedBelow),
            Form::Problem(_) => by_word("problem", Need::Claim),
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
/// blocked_by? }`.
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
        Ok(Failure {
            code: raw.code,
            task: raw.task,
            kind: raw.kind,
            objectives: raw.objectives,
            blocked_by: raw.blocked_by,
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
    differs_from: Option<DiffersFrom>,
    near_path: Option<NearPath>,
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
            ("differs_from", raw.differs_from.map(Form::DiffersFrom)),
            ("near_path", raw.near_path.map(Form::NearPath)),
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
        let gates: Vec<RowGate> = [
            (Need::NestedPoint, raw.nested_point),
            (Need::RoomsSearch, raw.rooms_search),
        ]
        .into_iter()
        .filter_map(|(word, state)| state.map(|state| RowGate { word, state }))
        .collect();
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
            run: raw.run,
            gate,
            settings: raw.settings,
            tolerance: raw.tolerance,
        })
    }
}
