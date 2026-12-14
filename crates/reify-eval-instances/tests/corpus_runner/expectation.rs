//! One `[[expect]]` row: what the host is answered at one path, in exactly
//! one of the forms of docs/prds/instances-on-the-core.md section 5.8 and
//! docs/prds/solve-on-the-core.md section 5.11; and the row keys that place
//! it in an entry's runs (row_placement.rs).
//!
//! A form of the solve plan names the leaf that writes its comparison
//! (section 12.1 rule 9) and the words an entry must need for the row to
//! wait for that leaf, in one table (`Form::comparer`). Every such form
//! requires its leaf's word, but for the two whose comparing leaf an entry
//! cannot wait on: a bare decision and a bare `not-built-yet`.

use reify_core::{DiagnosticCode, InstancePath};
use serde::Deserialize;

use crate::decision_form::Decision;
use crate::expected_value::ExpectedValue;
use crate::needs::{Need, Owner};
use crate::relation_forms::{
    Check, Counts, DiffersFrom, Duty, Gap, Measure, NearPath, NotFailed, Report, Ties, Tolerance,
};
use crate::solve_settings::SolveSettings;

/// Leaf β of docs/prds/solve-on-the-core.md, whose seam answers the failure
/// "not built yet" at `solves`. It builds no word.
const SEAM_LEAF: Owner = Owner(11835);

#[derive(Clone, Debug, Deserialize)]
#[serde(try_from = "RawExpectation")]
pub struct Expectation {
    pub path: Option<InstancePath>,
    pub after_edit: Option<u32>,
    pub form: Form,
    /// `run = "searches"`: compared only in the run with the searches.
    pub run: Option<RowRun>,
    /// Compared in the run with the searches only once, or only until,
    /// `nested-point` is built.
    pub nested_point: Option<NestedPointGate>,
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

    /// Each word the entry must need for this row, with what requires it.
    pub fn required_words(&self) -> Vec<(String, Need)> {
        let mut required = self
            .form
            .comparer()
            .map(|comparer| comparer.required)
            .unwrap_or_default();
        if self.settings.is_some() {
            required.push(("a row-level `settings`".to_string(), Need::Settings));
        }
        if self.tolerance.is_some() {
            required.push(("a row-level `tolerance`".to_string(), Need::RealSearch));
        }
        required
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RowRun {
    Searches,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum NestedPointGate {
    Built,
    Unbuilt,
}

/// Who compares a form of the solve plan: the leaf that writes the
/// comparison, and each word the entry must need, so that the row waits
/// for that leaf rather than failing on a form no one compares.
pub struct Comparer {
    pub leaf: Owner,
    pub required: Vec<(String, Need)>,
}

impl Comparer {
    fn by_word(form: &str, word: Need) -> Comparer {
        Comparer {
            leaf: word.owner(),
            required: vec![(format!("the `{form}` form"), word)],
        }
    }

    /// A form whose comparing leaf an entry cannot wait on by a word: leaf
    /// β's bare `not-built-yet`, since β owns no word.
    fn with_no_word(leaf: Owner) -> Comparer {
        Comparer {
            leaf,
            required: Vec::new(),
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
}

impl Form {
    /// The leaf that compares a form of the solve plan, and the words it
    /// requires; none for a form of the instance plan, which is compared
    /// today.
    pub fn comparer(&self) -> Option<Comparer> {
        let comparer = match self {
            Form::Decision(decision) => {
                let mut required: Vec<(String, Need)> = decision
                    .carried_keys()
                    .into_iter()
                    .map(|key| (format!("a decision carrying `{key}`"), Need::SolveReport))
                    .collect();
                // A bare decision requires no word: ε₂, which compares it,
                // precedes every leaf an entry can wait on.
                let leaf = if required.is_empty() {
                    Need::Reference.owner()
                } else {
                    Need::SolveReport.owner()
                };
                if decision.names_a_setting() {
                    required.push((
                        "a `stopped_by` naming a setting or the range edge".to_string(),
                        Need::Settings,
                    ));
                }
                Comparer { leaf, required }
            }
            Form::Failure(failure) => failure.comparer()?,
            Form::Counts(_) => Comparer::by_word("counts", Need::Counts),
            Form::Ties(_) => Comparer::by_word("ties", Need::Counts),
            Form::Gap(_) => Comparer::by_word("gap", Need::GapOrigins),
            Form::AffectedBy(_) => Comparer::by_word("affected_by", Need::GapOrigins),
            Form::Groups(_) => Comparer::by_word("groups", Need::Groups),
            Form::Measure(_) => Comparer::by_word("measure", Need::Measure),
            Form::Report(_) => Comparer::by_word("report", Need::SolveReport),
            Form::CountsFailure(_) => Comparer::by_word("counts_failure", Need::SolveReport),
            Form::Check(_) => Comparer::by_word("check", Need::SolveReport),
            Form::DiffersFrom(_) => Comparer::by_word("differs_from", Need::CostForms),
            Form::NearPath(_) => Comparer::by_word("near_path", Need::CostForms),
            Form::NotFailed => Comparer::by_word("not_failed", Need::Objective),
            Form::Duty(_) => Comparer::by_word("duty", Need::ResultInSolve),
            Form::Value(_)
            | Form::Verdict(_)
            | Form::Summary(_)
            | Form::Presence(_)
            | Form::UndeterminedBecause(_)
            | Form::SameAs(_)
            | Form::Open { .. }
            | Form::Roots(_)
            | Form::Compile
            | Form::CompileError { .. } => return None,
        };
        Some(comparer)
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
            Form::Roots(_) | Form::Compile | Form::CompileError { .. }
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
    /// Who compares what the row pins beyond a code compared today: one
    /// required word per part pinned, the named leaf being the first of
    /// objective, groups and solve-report that a part requires. A bare
    /// `not-built-yet` is leaf β's, with no word; a bare code compared
    /// today has none.
    fn comparer(&self) -> Option<Comparer> {
        let parts = [
            (!self.objectives.is_empty(), "objectives", Need::Objective),
            (self.task.is_some(), "task", Need::Groups),
            (self.kind.is_some(), "kind", Need::Groups),
            (self.blocked_by.is_some(), "blocked_by", Need::SolveReport),
        ];
        let required: Vec<(String, Need)> = parts
            .into_iter()
            .filter(|(pinned, _, _)| *pinned)
            .map(|(_, key, word)| (format!("a failure naming `{key}`"), word))
            .collect();
        match required.first() {
            Some(&(_, first)) => Some(Comparer {
                leaf: first.owner(),
                required,
            }),
            None if self.code == FailureCode::NotBuiltYet => {
                Some(Comparer::with_no_word(SEAM_LEAF))
            }
            None => None,
        }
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

/// The one value `compile` takes: the source is accepted.
#[derive(Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Accepted {
    Ok,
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
    code: Option<DiagnosticCode>,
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
    run: Option<RowRun>,
    nested_point: Option<NestedPointGate>,
    settings: Option<SolveSettings>,
    tolerance: Option<Tolerance>,
    /// The catalogue's cell, verbatim, where the form says less than it.
    as_written: Option<String>,
}

fn optional_path_lists<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Vec<Vec<InstancePath>>>, D::Error> {
    crate::path_text::path_lists(deserializer).map(Some)
}

impl TryFrom<RawExpectation> for Expectation {
    type Error = String;

    fn try_from(raw: RawExpectation) -> Result<Self, String> {
        if raw.code.is_some() && raw.compile_error.is_none() {
            return Err("`code` is allowed only beside `compile_error`".to_string());
        }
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
            ("compile", raw.compile.map(|Accepted::Ok| Form::Compile)),
            (
                "compile_error",
                raw.compile_error
                    .map(|message| Form::CompileError { message, code }),
            ),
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
        let none_found = matches!(&form, Form::Decision(decision) if decision.is_none_found());
        if raw.nested_point == Some(NestedPointGate::Unbuilt) && !none_found {
            return Err(
                "`nested_point = \"unbuilt\"` is allowed only on a `none-found` decision: it is \
                 the one place the searches' pin may differ from the reference's \
                 (docs/prds/solve-on-the-core.md section 5.11)"
                    .to_string(),
            );
        }
        Ok(Expectation {
            path: raw.path,
            after_edit: raw.after_edit,
            form,
            run: raw.run,
            nested_point: raw.nested_point,
            settings: raw.settings,
            tolerance: raw.tolerance,
        })
    }
}
