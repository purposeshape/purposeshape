//! Whether one host answer meets one row's form, in the runner's own types
//! (docs/prds/instances-on-the-core.md section 5.8, step 3). A form whose
//! answer no kind gives yet is a mismatch, never a skip. A value row is
//! compared in SI by the value matcher; `no-kind-supplied` is met by either
//! of this crate's failures under that code, `type-argument-unresolved`
//! by the failure of that code, and a bare `not-built-yet` by a solve's
//! failure "not built yet", whatever it names (leaf β, #11835, compares
//! the bare code); one pinning its `task` or `kind` only by the kind whose
//! task and text, through `UnbuiltSolve::task` and `text`, are the row's
//! (leaf δ, #11839). A `groups` row is met by the planning node's groups
//! as a set of sets, each unknown below the row's instance, which
//! `groups_mismatch` compares where the row's path is known. A verdict row is met by the
//! verdict's state, `undetermined` by either class; a `presence =
//! "undetermined"` row by a member whose presence is undetermined, of
//! either class; an `undetermined_because` row by an undetermined verdict
//! of that class, or by a member whose presence is undetermined of that
//! class; a summary row by a summary whose three counts, summed over its
//! groups, are the row's. Leaf η (#11843) compares the rest of a summary:
//! a `check` row, asked at its instance's summary, by what the summary's
//! `check` answers; a `counts_failure` row by a summary whose `failed` list
//! holds the row's place below the summary's instance. A failure row
//! pinning `blocked_by` is met by its code and by where the host finds the
//! failure starts, asked beside the answer (`Host::blocked_by`, each place
//! below the root), holding the row's place.
//!
//! A decision row is met by the decision the host answers at its
//! unknown's decision node (leaf ε₂, #11840): by a decision whose word is
//! one of the row's, any reason whatever it carries; a decided value must
//! also meet the row's value part, where it pins one: `value` as a value
//! row, `one_of` by any, `range` within its bounds, `near` within its
//! distance. The two reasons a written objective leaves, `objectives-conflict`
//! and `objective-undetermined` (leaf ζ, #11842), are met by their word as
//! any reason is. What a decision carries, where the row pins it, must also
//! meet the row, as carried_check.rs compares it (leaf η, #11843). A
//! `not_failed` row is met by any answer that is no failure (leaf ζ).
//!
//! A form of docs/prds/solve-on-the-core.md is a mismatch naming the leaf
//! that compares it (section 12.1 rule 9) until that leaf writes the
//! comparison: the leaf that builds an answer compares it. Each such form
//! has its own arm below, answered by `not_compared_yet`; the leaf replaces
//! its form's arm with the comparison in the change that builds the
//! answer. The words an entry must need for the form are the loader's
//! (expectation.rs, `Form::required_words`), and that leaf leaves them be.
//! A form a leaf compares against more than one answer is not one answer's
//! to meet: `counts` and `ties` rows are compared in `relation_check`
//! (leaf γ₁, #11836), `gap` and `affected_by` rows in `gap_check` (leaf
//! γ₂, #11837), `measure` rows in `measure_check` (leaf ε₁, #11838), and
//! `ranks` rows in `ranks_check`, against the solve `Host::solve` answers
//! (leaf ζ, #11842), and `report` rows in `report_check`, against the
//! report node of each group of each solve the row names (leaf η,
//! #11843). A `display` or `export_set` row is met as
//! display_forms.rs compares it (geometry-on-the-core 5.8, leaf ι, #12303).
//! A `problem` row, asked at its instance's `problem`, is met by a problem
//! listing exactly the row's unknowns, each by its path, in any order
//! ([`listed_unknowns`]; leaf ψ₄, #12087).

use std::collections::HashSet;

use reify_core::{DimensionVector, InstancePath, PathStep};
use reify_eval_instances::{
    AnswerFailure, Class, DecisionAnswer, DemandError, GroupAnswer, HostAnswer, InstanceFailure,
    KernelKind, ProblemAnswer, SolveFailure, Totals, VerdictAnswer,
};
use reify_ir::Value;

use crate::carried_check;
use crate::decision_form::{Bound, Decision, DecisionWord, Near, ValuePart};
use crate::decision_nodes::owner_of;
use crate::display_forms;
use crate::expectation::{Failure, FailureCode, Form, Presence, UndeterminedClass, Verdict};
use crate::expected_value::ExpectedValue;
use crate::needs::{Need, Owner};
use crate::relation_forms::{Check, ProblemUnknowns};
use crate::value_match::{Closeness, in_si, value_mismatch_by};

/// Where the failure of a blocked answer starts, as the host answers it
/// beside the row's own answer (`Host::blocked_by`): each place typed below
/// the root; none where the answer is no blocked failure.
pub type Blocked = Result<Option<Vec<Vec<PathStep>>>, DemandError>;

/// How `answer` misses `form`, the row's at `at`, as text; none where it
/// meets it. `asked` is the node the row was asked at
/// (decision_nodes::asked_in), `blocked` is where the failure of the answer starts, asked
/// beside it for a failure row pinning `blocked_by`. An `open` row is never
/// missed: its answer is not pinned.
pub fn mismatch(
    at: &InstancePath,
    asked: &InstancePath,
    form: &Form,
    answer: &HostAnswer,
    blocked: Option<&Blocked>,
) -> Option<String> {
    mismatch_by(at, asked, form, answer, blocked, Closeness::Exact)
}

/// As [`mismatch`], each number a value or a decided value's row pins met
/// within the tolerance the reference's stretch finder halves to as well
/// (leaf ζ, #11842): how the reference run compares a row about a root
/// whose candidate list is marked `by_halving`.
pub fn halved_mismatch(
    at: &InstancePath,
    asked: &InstancePath,
    form: &Form,
    answer: &HostAnswer,
) -> Option<String> {
    let closeness = Closeness::WithinStatedTolerance;
    mismatch_by(at, asked, form, answer, None, closeness)
}

fn mismatch_by(
    at: &InstancePath,
    asked: &InstancePath,
    form: &Form,
    answer: &HostAnswer,
    blocked: Option<&Blocked>,
    closeness: Closeness,
) -> Option<String> {
    let not_yet = |leaf: Owner| not_compared_yet(form, answer, leaf);
    let met = match form {
        Form::Presence(Presence::Present) => matches!(answer, HostAnswer::Present),
        Form::Presence(Presence::Absent) => matches!(answer, HostAnswer::Absent),
        Form::Failure(failure) => match failure_not_compared_by(failure) {
            Some(leaf) => return not_yet(leaf),
            None => match &failure.blocked_by {
                Some(expected) if failure_met(failure, answer) => {
                    return blocked_by_mismatch(at, expected, blocked);
                }
                _ => failure_met(failure, answer),
            },
        },
        Form::Open { .. } => true,
        Form::Value(expected) => match answer {
            HostAnswer::Value(answered) => {
                return value_mismatch_by(expected, answered, closeness);
            }
            _ => false,
        },
        Form::Description(expected) => return description_mismatch(expected, answer),
        Form::Bodies(expected) => match answer {
            HostAnswer::Bodies(answered) => answered == expected,
            _ => false,
        },
        Form::Display(expected) => return display_forms::display_mismatch(expected, answer),
        Form::ExportSet(expected) => return display_forms::export_set_mismatch(expected, answer),
        Form::Verdict(expected) => match answer {
            HostAnswer::Verdict(answered) => verdict_met(*expected, *answered),
            _ => false,
        },
        Form::UndeterminedBecause(class) => {
            let class = host_class(*class);
            *answer == HostAnswer::Verdict(VerdictAnswer::Undetermined(class))
                || *answer == HostAnswer::Failed(AnswerFailure::PresenceUndetermined(class))
        }
        Form::Summary(expected) => match answer {
            HostAnswer::Summary(answered) => {
                answered.totals()
                    == Totals {
                        violated: expected.violated,
                        undetermined: expected.undetermined,
                        failed: expected.failed,
                    }
            }
            _ => false,
        },
        Form::Check(expected) => match answer {
            HostAnswer::Summary(answered) => answered.check() == host_check(*expected),
            _ => false,
        },
        Form::CountsFailure(expected) => match answer {
            HostAnswer::Summary(answered) => {
                let instance = at.steps().split_last().map_or(&[][..], |(_, above)| above);
                below(at, instance, expected).is_some_and(|steps| answered.failed.contains(&steps))
            }
            _ => false,
        },
        Form::Presence(Presence::Undetermined) => matches!(
            answer,
            HostAnswer::Failed(AnswerFailure::PresenceUndetermined(_))
        ),
        Form::SameAs(_)
        | Form::Roots(_)
        | Form::Compile
        | Form::CompileError { .. }
        | Form::CompileWarning { .. }
        | Form::CompileClean { .. }
        | Form::NotParsed(_) => {
            return Some(format!(
                "a {form:?} row is not one answer's to meet: the runner compares it elsewhere"
            ));
        }
        Form::Decision(decision) => match answer {
            HostAnswer::Decision(answered) => {
                return decision_mismatch(asked, decision, answered, closeness);
            }
            _ => false,
        },
        Form::Counts(_) | Form::Ties(_) => {
            return Some(format!(
                "a {form:?} row is not one answer's to meet: relation_check compares it against \
                 the relation its owner's `problem` carries"
            ));
        }
        Form::Gap(_) | Form::AffectedBy(_) => {
            return Some(format!(
                "a {form:?} row is not one answer's to meet: gap_check compares it against \
                 where the host finds the gap starts, or the relation of the instance holding \
                 its place"
            ));
        }
        Form::Groups(_) => {
            return Some(format!(
                "a {form:?} row is not one answer's to meet without its path: groups_mismatch \
                 compares it below the row's instance"
            ));
        }
        Form::Measure(_) => {
            return Some(format!(
                "a {form:?} row is not one answer's to meet: measure_check compares it against \
                 the measure the host finds beside the constraint's verdict"
            ));
        }
        Form::Report(_) => {
            return Some(format!(
                "a {form:?} row is not one answer's to meet: report_check compares it against \
                 the report node of each group of each solve it names"
            ));
        }
        Form::NotFailed => !matches!(answer, HostAnswer::Failed(_)),
        Form::Duty(_) => return not_yet(Need::ResultInSolve.owner()),
        Form::Ranks(_) => {
            return Some(format!(
                "a {form:?} row is not one answer's to meet: ranks_check compares it against \
                 the solve of the group holding its first unknown"
            ));
        }
        Form::Hint(_) => return not_yet(Need::DecidedBelow.owner()),
        Form::Problem(expected) => match answer {
            HostAnswer::Problem(answered) => return problem_mismatch(at, expected, answered),
            _ => false,
        },
        Form::Identity { .. } => {
            return Some(format!(
                "a {form:?} row is not one answer's to meet: identity_check compares it by the \
                 instance bodies asking the path it names runs"
            ));
        }
    };
    (!met).then(|| format!("expected {form:?}, answered {answer:?}"))
}

/// Each unknown `problem`, the problem of the instance at `at`, lists, by
/// its path: `at` joined with the unknown's steps below it (`Top` and
/// `/auto[m.leaf.t]` give `Top/auto[m.leaf.t]`), in the problem's order.
/// What a `problem` row is compared with, and what scenario P2 reads (leaf
/// ψ₄, #12087), so the two read a listing alike.
pub fn listed_unknowns(at: &InstancePath, problem: &ProblemAnswer) -> Vec<InstancePath> {
    problem
        .unknowns
        .iter()
        .map(|unknown| {
            let steps = at.steps().iter().chain(&unknown.at).cloned().collect();
            InstancePath::from_steps(at.root().clone(), steps)
                .unwrap_or_else(|error| panic!("an unknown below `{at}` is a path: {error}"))
        })
        .collect()
}

/// How `answered`, the problem of the instance at `at`, misses a `problem`
/// row listing `expected`: the unknowns it lists, by path
/// ([`listed_unknowns`]), must be the row's, as a set.
fn problem_mismatch(
    at: &InstancePath,
    expected: &ProblemUnknowns,
    answered: &ProblemAnswer,
) -> Option<String> {
    let listed = listed_unknowns(at, answered);
    let as_set =
        |paths: &[InstancePath]| -> HashSet<InstancePath> { paths.iter().cloned().collect() };
    (as_set(&listed) != as_set(&expected.unknowns)).then(|| {
        let shown = |paths: &[InstancePath]| {
            paths
                .iter()
                .map(|path| format!("`{path}`"))
                .collect::<Vec<_>>()
                .join(", ")
        };
        format!(
            "expected `{at}`'s problem to list the unknowns [{}], it lists [{}]",
            shown(&expected.unknowns),
            shown(&listed)
        )
    })
}

/// How `answer` misses a `description` row: a description printed other
/// than as `expected`, or an answer that is no description.
fn description_mismatch(expected: &str, answer: &HostAnswer) -> Option<String> {
    match answer {
        HostAnswer::Value(Value::Geometry(answered)) => {
            let printed = answered.to_string();
            (printed != expected).then(|| {
                format!("expected the description `{expected}`, got the description `{printed}`")
            })
        }
        other => Some(format!(
            "expected the description `{expected}`, got {other:?}"
        )),
    }
}

/// How the decision `answered` at the decision node `asked` misses the row
/// `row`, as text; none where its word is one of the row's, decided, its
/// value meets the row's value part where it pins one, and what it carries
/// meets what the row pins of it (carried_check.rs), typed below the
/// instance that node decides for.
fn decision_mismatch(
    asked: &InstancePath,
    row: &Decision,
    answered: &DecisionAnswer,
    closeness: Closeness,
) -> Option<String> {
    let word = word_of(answered);
    if !row.words.contains(&word) {
        let words: Vec<String> = row.words.iter().map(ToString::to_string).collect();
        return Some(format!(
            "expected a decision {}, answered {answered:?}",
            words.join(" or ")
        ));
    }
    if let (DecisionAnswer::Decided { value, .. }, Some(part)) = (answered, &row.value)
        && let Some(why) = value_part_mismatch(part, value, closeness)
    {
        return Some(format!("decided {value:?}: {why}"));
    }
    if row.carried_keys().is_empty() {
        return None;
    }
    let Some(owner) = owner_of(asked) else {
        return Some(format!(
            "a decision row asked at `{asked}`, which is no decision node"
        ));
    };
    carried_check::carried_mismatch(&owner, &row.carried, answered, closeness)
}

/// The word that names `answered`.
fn word_of(answered: &DecisionAnswer) -> DecisionWord {
    match answered {
        DecisionAnswer::Decided { .. } => DecisionWord::Decided,
        DecisionAnswer::NotDecided(reason) => carried_check::reason_word(reason),
    }
}

/// How the decided `value` misses `part`, as text; none where it meets it.
/// Where `closeness` says, a value within the stated tolerance of a value
/// or a bound the row pins is that value, and is within a `near` row's
/// distance.
fn value_part_mismatch(part: &ValuePart, value: &Value, closeness: Closeness) -> Option<String> {
    match part {
        ValuePart::Value(expected) => value_mismatch_by(expected, value, closeness),
        ValuePart::OneOf(expected) => expected
            .iter()
            .all(|one| value_mismatch_by(one, value, closeness).is_some())
            .then(|| format!("expected one of {expected:?}")),
        ValuePart::Range(range) => [(&range.lower, Side::Lower), (&range.upper, Side::Upper)]
            .into_iter()
            .filter_map(|(bound, side)| bound.as_ref().map(|bound| (bound, side)))
            .find_map(|(bound, side)| bound_missed(bound, side, value, closeness)),
        ValuePart::Near(near) => near_missed(near, value, closeness),
    }
}

/// Which side of a range a bound is on.
#[derive(Clone, Copy)]
enum Side {
    Lower,
    Upper,
}

/// How `value` falls outside `bound` on `side`; none where it is inside.
/// A value equal to the bound, as a value row compares, is inside an
/// inclusive bound and outside a strict one.
fn bound_missed(bound: &Bound, side: Side, value: &Value, closeness: Closeness) -> Option<String> {
    let (limit, got) = match same_dimension(&bound.value, value) {
        Ok(both) => both,
        Err(why) => return Some(why),
    };
    let equal = value_mismatch_by(&bound.value, value, closeness).is_none();
    let beyond = match side {
        Side::Lower => got > limit,
        Side::Upper => got < limit,
    };
    let inside = if bound.inclusive {
        beyond || equal
    } else {
        beyond && !equal
    };
    let (word, strict) = match side {
        Side::Lower => ("lower", "above"),
        Side::Upper => ("upper", "below"),
    };
    (!inside).then(|| {
        let how = if bound.inclusive { "at or " } else { "" };
        format!(
            "outside the {word} bound: expected {how}{strict} {:?}",
            bound.value
        )
    })
}

/// How `value` is farther from `near`'s value than its distance; none
/// where it is within it.
fn near_missed(near: &Near, value: &Value, closeness: Closeness) -> Option<String> {
    let (centre, got) = match same_dimension(&near.value, value) {
        Ok(both) => both,
        Err(why) => return Some(why),
    };
    let (within, _) = match same_dimension(&near.within, value) {
        Ok(both) => both,
        Err(why) => return Some(format!("its distance: {why}")),
    };
    let met = (got - centre).abs() <= within
        || value_mismatch_by(&near.value, value, closeness).is_none();
    (!met).then(|| format!("not within {:?} of {:?}", near.within, near.value))
}

/// The SI magnitudes of `expected` and `value`, where both are numbers of
/// one dimension; else why not.
fn same_dimension(expected: &ExpectedValue, value: &Value) -> Result<(f64, f64), String> {
    let (limit, dimension) = match expected {
        ExpectedValue::Number {
            magnitude,
            unit: None,
        } => (*magnitude, DimensionVector::DIMENSIONLESS),
        ExpectedValue::Number {
            magnitude,
            unit: Some(unit),
        } => match in_si(unit) {
            Some((factor, dimension)) => (magnitude * factor, dimension),
            None => {
                return Err(format!(
                    "the unit `{unit}` is not in the built-in unit table"
                ));
            }
        },
        other => return Err(format!("{other:?} bounds no number")),
    };
    let (got, got_dimension) = match value {
        Value::Scalar {
            si_value,
            dimension,
        } => (*si_value, *dimension),
        Value::Int(got) => (*got as f64, DimensionVector::DIMENSIONLESS),
        Value::Real(got) => (*got, DimensionVector::DIMENSIONLESS),
        _ => return Err("the decided value is not a number".to_owned()),
    };
    if got_dimension != dimension {
        return Err(format!(
            "the dimension differs: expected {dimension}, answered {got_dimension}"
        ));
    }
    Ok((limit, got))
}

/// The mismatch of a row whose form `leaf` compares, until it writes the
/// comparison.
fn not_compared_yet(form: &Form, answer: &HostAnswer, leaf: Owner) -> Option<String> {
    Some(format!(
        "expected {form:?}, answered {answer:?}: leaf {leaf} compares this form, and has not \
         written its comparison yet"
    ))
}

/// The leaf that compares what a failure pins beyond what is compared
/// today, until it writes that comparison: objective's, where the row pins
/// objectives. None for a code, a task, a kind and `blocked_by`, each of
/// which is compared today.
fn failure_not_compared_by(failure: &Failure) -> Option<Owner> {
    (!failure.objectives.is_empty()).then(|| Need::Objective.owner())
}

/// How where the failure of the answer at `at` starts, as the host found
/// it beside the answer (`blocked`), misses the row's `expected`: the
/// places must hold it, each typed below the root (leaf η, #11843).
fn blocked_by_mismatch(
    at: &InstancePath,
    expected: &InstancePath,
    blocked: Option<&Blocked>,
) -> Option<String> {
    let want = format!("expected the failure to start at `{expected}`");
    let places = match blocked {
        None => {
            return Some(format!(
                "{want}, but its run asked the host no `blocked_by`"
            ));
        }
        Some(Err(refused)) => {
            return Some(format!(
                "{want}, but the host refuses where it starts: {refused}"
            ));
        }
        Some(Ok(None)) => {
            return Some(format!(
                "{want}, but the host finds no blocked failure at `{at}`"
            ));
        }
        Some(Ok(Some(places))) => places,
    };
    let met = expected.root() == at.root() && places.iter().any(|place| place == expected.steps());
    (!met).then(|| {
        let found: Vec<String> = places
            .iter()
            .map(|steps| {
                InstancePath::from_steps(at.root().clone(), steps.clone())
                    .map_or_else(|_| format!("{steps:?}"), |place| place.to_string())
            })
            .collect();
        format!("{want}, the host finds it starts at {found:?}")
    })
}

fn failure_met(row: &Failure, answer: &HostAnswer) -> bool {
    code_met(row.code, answer) && unbuilt_kind_met(row, answer) && kernel_met(row, answer)
}

/// Whether the kernel child or call `row` pins, where it pins one, is what
/// the "no kind supplied" of the kernel slot `answer` names. `brep` and
/// `mesh` name a geometry member's kernel children, never a call (no
/// built-in has either name); any other text names a call by its function.
fn kernel_met(row: &Failure, answer: &HostAnswer) -> bool {
    let Some(expected) = row.kernel.as_deref() else {
        return true;
    };
    let HostAnswer::Failed(AnswerFailure::Instance(InstanceFailure::NoKernelKind { kernel })) =
        answer
    else {
        return false;
    };
    match kernel {
        KernelKind::Brep => expected == "brep",
        KernelKind::Mesh => expected == "mesh",
        KernelKind::Call(name) => expected == name && !matches!(expected, "brep" | "mesh"),
    }
}

/// Whether the task and kind `row` pins, where it pins either, are those
/// of the kind of "not built yet" `answer` names.
fn unbuilt_kind_met(row: &Failure, answer: &HostAnswer) -> bool {
    if row.task.is_none() && row.kind.is_none() {
        return true;
    }
    let HostAnswer::Failed(AnswerFailure::Solve(SolveFailure::NotBuiltYet { kind })) = answer
    else {
        return false;
    };
    row.task.is_none_or(|task| task.0 == kind.task())
        && row.kind.as_deref().is_none_or(|text| text == kind.text())
}

fn code_met(code: FailureCode, answer: &HostAnswer) -> bool {
    let HostAnswer::Failed(failure) = answer else {
        return false;
    };
    match code {
        FailureCode::NoKindSupplied => matches!(
            failure,
            AnswerFailure::Instance(
                InstanceFailure::NoKindSupplied { .. }
                    | InstanceFailure::NotBuilt(_)
                    | InstanceFailure::NoKernelKind { .. }
            )
        ),
        FailureCode::Cycle => matches!(failure, AnswerFailure::Cycle),
        // A solve's own "blocked", which its unknowns answer as theirs
        // (PRD solve-on-the-core 5.8), is the code too.
        FailureCode::Blocked => matches!(
            failure,
            AnswerFailure::Blocked | AnswerFailure::Solve(SolveFailure::Blocked { .. })
        ),
        FailureCode::Limit => matches!(failure, AnswerFailure::Limit),
        FailureCode::TypeArgumentUnresolved => matches!(
            failure,
            AnswerFailure::Instance(InstanceFailure::TypeArgumentUnresolved(_))
        ),
        FailureCode::AmbiguousDeclaration => {
            matches!(failure, AnswerFailure::AmbiguousDeclaration { .. })
        }
        FailureCode::NotBuiltYet => {
            matches!(
                failure,
                AnswerFailure::Solve(SolveFailure::NotBuiltYet { .. })
            )
        }
    }
}

/// How `answer` misses the `groups` row at `at`, the path of an
/// instance's `solves`; none where it meets it. Each unknown of the row is
/// taken below the row's instance, `at` without its last step, as the
/// planning node's answer names them; the groups are compared as a set of
/// sets, since no row was written against the order of either.
pub fn groups_mismatch(
    at: &InstancePath,
    groups: &[Vec<InstancePath>],
    answer: &HostAnswer,
) -> Option<String> {
    let missed = || {
        Some(format!(
            "expected the groups {groups:?}, answered {answer:?}"
        ))
    };
    let HostAnswer::Planning(planning) = answer else {
        return missed();
    };
    let instance = at.steps().split_last().map_or(&[][..], |(_, above)| above);
    let expected: Option<Vec<Vec<Vec<PathStep>>>> = groups
        .iter()
        .map(|group| {
            group
                .iter()
                .map(|unknown| below(at, instance, unknown))
                .collect()
        })
        .collect();
    let Some(expected) = expected else {
        return Some(format!(
            "an unknown of the groups {groups:?} is not below `{at}`'s instance"
        ));
    };
    let answered: Vec<&[Vec<PathStep>]> = planning
        .groups
        .iter()
        .map(|GroupAnswer { unknowns }| unknowns.as_slice())
        .collect();
    let met = expected.len() == answered.len()
        && expected
            .iter()
            .all(|group| answered.iter().any(|other| same_members(group, other)))
        && answered
            .iter()
            .all(|group| expected.iter().any(|other| same_members(group, other)));
    if met { None } else { missed() }
}

/// The steps of `unknown` below the instance at `instance` below `at`'s
/// root; none where it is not below it.
fn below(
    at: &InstancePath,
    instance: &[PathStep],
    unknown: &InstancePath,
) -> Option<Vec<PathStep>> {
    if unknown.root() != at.root() {
        return None;
    }
    unknown
        .steps()
        .strip_prefix(instance)
        .map(<[PathStep]>::to_vec)
}

fn same_members(one: &[Vec<PathStep>], other: &[Vec<PathStep>]) -> bool {
    one.len() == other.len() && one.iter().all(|unknown| other.contains(unknown))
}

fn verdict_met(expected: Verdict, answered: VerdictAnswer) -> bool {
    match expected {
        Verdict::Satisfied => answered == VerdictAnswer::Satisfied,
        Verdict::Violated => answered == VerdictAnswer::Violated,
        Verdict::Undetermined => matches!(answered, VerdictAnswer::Undetermined(_)),
    }
}

fn host_check(check: Check) -> reify_eval_instances::Check {
    match check {
        Check::Fails => reify_eval_instances::Check::Fails,
        Check::Passes => reify_eval_instances::Check::Passes,
        Check::PassesWithPartialFlag => reify_eval_instances::Check::PassesWithPartialFlag,
    }
}

fn host_class(class: UndeterminedClass) -> Class {
    match class {
        UndeterminedClass::Partial => Class::Partial,
        UndeterminedClass::Other => Class::Other,
    }
}

#[cfg(test)]
mod tests {
    use reify_core::{InstancePath, PathName, PathStep};
    use reify_eval_instances::{
        AnswerFailure, BlockedAt, Class, DecisionAnswer, GroupAnswer, GroupCounts, HostAnswer,
        InstanceFailure, KernelKind, ObjectiveLine, OutsideReadsAnswer, PlanningAnswer,
        ProblemAnswer, ProblemRelation, ReasonAnswer, SettledBy, SolveFailure, StoppedBy,
        SummaryAnswer, TrialStateAnswer, TrialVerdictAnswer, UnbuiltSolve, UnknownAnswer, Writer,
    };
    use reify_eval_source::{MemberKind, Sense};
    use reify_ir::Value;
    use serde::Deserialize;

    use super::{Blocked, groups_mismatch};
    use crate::decision_nodes::asked_at;
    use crate::expectation::{Expectation, Form};
    use crate::ordered_answers::mm;
    use crate::scenario_builders::path;

    /// How `answer` misses `form`, a row about `Asm.x`, with nothing asked
    /// beside it.
    fn mismatch(form: &Form, answer: &HostAnswer) -> Option<String> {
        let at = path("Asm.x");
        super::mismatch(&at, &asked_at(&at, form), form, answer, None)
    }

    #[derive(Deserialize)]
    struct Rows {
        expect: Vec<Expectation>,
    }

    /// The form of one row about `Asm.x`, written `body`.
    fn form(body: &str) -> Form {
        let text = format!("[[expect]]\npath = \"Asm.x\"\n{body}\n");
        toml::from_str::<Rows>(&text)
            .unwrap_or_else(|error| panic!("the row loads: {error}"))
            .expect
            .remove(0)
            .form
    }

    /// The form of one decision row about `Asm.x`.
    fn decision(decision: &str) -> Form {
        form(&format!("decision = {decision}"))
    }

    /// The mismatch of `form` against any answer, which must name `leaf`.
    fn names_leaf(form: &Form, leaf: &str) {
        let message = mismatch(form, &HostAnswer::Present).unwrap_or_else(|| {
            panic!("a row of the solve plan is never met before its leaf compares it")
        });
        assert!(
            message.contains(&format!("leaf {leaf} compares this form")),
            "the mismatch must name leaf {leaf}, got: {message}"
        );
    }

    /// A decision row carrying keys is compared by carried_check (leaf η,
    /// #11843) after its word: each reason of `reasons()` meets a row
    /// pinning what it carries, and a row pinning something else is missed
    /// naming the key, the two reasons a written objective leaves among
    /// them.
    #[test]
    fn a_decision_row_carrying_keys_is_compared_by_what_the_decision_carries() {
        let [
            (_, no_value_fits),
            _,
            _,
            _,
            (_, objectives_conflict),
            (_, objective_undetermined),
        ] = reasons();
        for (body, met, key, missing) in [
            (
                r#"{ word = "no-value-fits", named = ["Asm/constraint[0]"] }"#,
                &no_value_fits,
                "named",
                r#"{ word = "no-value-fits", named = ["Asm/constraint[1]"] }"#,
            ),
            (
                r#"{ word = "objectives-conflict", conflict = { rank = 0, objectives = [{ writer = "Asm.a", line = "minimize len" }, { writer = "Asm.p", line = "maximize h" }] } }"#,
                &objectives_conflict,
                "conflict",
                r#"{ word = "objectives-conflict", conflict = { rank = 1, objectives = [{ writer = "Asm.a", line = "minimize len" }, { writer = "Asm.p", line = "maximize h" }] } }"#,
            ),
            (
                r#"{ word = "objective-undetermined", undetermined_term = { rank = 0, term = "t * load", cause = "Asm.load" } }"#,
                &objective_undetermined,
                "undetermined_term",
                r#"{ word = "objective-undetermined", undetermined_term = { rank = 0, term = "t", cause = "Asm.load" } }"#,
            ),
        ] {
            assert_eq!(mismatch(&decision(body), met), None, "{body}");
            let found = mismatch(&decision(missing), met)
                .unwrap_or_else(|| panic!("{missing} is missed by {met:?}"));
            assert!(found.contains(&format!("`{key}`")), "{found}");
            assert!(!found.contains("compares this form"), "{found}");
        }
        let pinned = decision(r#"{ word = "decided", settled_by = { by = "pinned" } }"#);
        assert_eq!(mismatch(&pinned, &decided(mm(3.0))), None);
        let by_rank =
            decision(r#"{ word = "decided", settled_by = { by = "objective", rank = 0 } }"#);
        let found = mismatch(&by_rank, &decided(mm(3.0))).expect("a pinned value misses");
        assert!(found.contains("`settled_by`"), "{found}");
    }

    fn summary(violated: u32, partial: u32, other: u32, failed: Vec<Vec<PathStep>>) -> HostAnswer {
        let none = GroupCounts {
            violated: 0,
            undetermined_partial: 0,
            undetermined_other: 0,
            failed: 0,
        };
        HostAnswer::Summary(SummaryAnswer {
            constraints: GroupCounts {
                violated,
                undetermined_partial: partial,
                undetermined_other: other,
                failed: 0,
            },
            purposes: none,
            arguments: none,
            members: GroupCounts {
                failed: u32::try_from(failed.len()).expect("a few"),
                ..none
            },
            undecided: Vec::new(),
            failed,
        })
    }

    /// A `check` row is met by what the summary's `check` answers (leaf
    /// η, #11843), and missed by any other answer.
    #[test]
    fn a_check_row_is_met_by_what_the_summary_s_check_answers() {
        let fails = summary(1, 0, 0, Vec::new());
        let flagged = summary(0, 1, 0, Vec::new());
        let passes = summary(0, 0, 0, Vec::new());
        for (row, met, missed) in [
            ("fails", &fails, [&flagged, &passes]),
            ("passes-with-partial-flag", &flagged, [&fails, &passes]),
            ("passes", &passes, [&fails, &flagged]),
        ] {
            let row = form(&format!("check = \"{row}\""));
            assert_eq!(mismatch(&row, met), None, "{row:?}");
            for missed in missed {
                assert!(mismatch(&row, missed).is_some(), "{row:?}: {missed:?}");
            }
            let found = mismatch(&row, &HostAnswer::Present).expect("no summary misses");
            assert!(!found.contains("compares this form"), "{found}");
        }
    }

    /// A `counts_failure` row is met by a summary whose `failed` list holds
    /// the row's path below the summary's instance (leaf η, #11843).
    #[test]
    fn a_counts_failure_row_is_met_by_the_summary_listing_it_failed() {
        let at = path("S/summary");
        let text = "[[expect]]\npath = \"S/summary\"\ncounts_failure = \"S.x\"\n";
        let row = toml::from_str::<Rows>(text)
            .unwrap_or_else(|error| panic!("the row loads: {error}"))
            .expect
            .remove(0)
            .form;
        let x = || vec![PathStep::Member(PathName::new("x").expect("an identifier"))];
        let y = || vec![PathStep::Member(PathName::new("y").expect("an identifier"))];
        assert_eq!(
            super::mismatch(&at, &at, &row, &summary(0, 0, 0, vec![y(), x()]), None),
            None
        );
        for missed in [
            summary(0, 0, 0, Vec::new()),
            summary(0, 0, 0, vec![y()]),
            HostAnswer::Present,
        ] {
            let found = super::mismatch(&at, &at, &row, &missed, None)
                .unwrap_or_else(|| panic!("{missed:?} misses the row"));
            assert!(!found.contains("compares this form"), "{found}");
        }
    }

    /// A failure row pinning `blocked_by` is met by its code and by the
    /// places the host finds the failure starts at, beside the answer,
    /// holding the row's place (leaf η, #11843).
    #[test]
    fn a_blocked_by_row_is_met_by_where_the_failure_starts() {
        let row = form(r#"failure = { code = "blocked", blocked_by = "Asm.y" }"#);
        let at = path("Asm.x");
        let blocked = HostAnswer::Failed(AnswerFailure::Blocked);
        let starts = |names: &[&str]| -> Blocked {
            Ok(Some(
                names
                    .iter()
                    .map(|name| vec![PathStep::Member(PathName::new(*name).expect("a name"))])
                    .collect(),
            ))
        };
        assert_eq!(
            super::mismatch(&at, &at, &row, &blocked, Some(&starts(&["y"]))),
            None
        );
        for (answer, beside) in [
            (&blocked, Some(starts(&["z"]))),
            (&blocked, Some(Ok(None))),
            (&blocked, None),
            (
                &HostAnswer::Failed(AnswerFailure::Cycle),
                Some(starts(&["y"])),
            ),
        ] {
            let found = super::mismatch(&at, &at, &row, answer, beside.as_ref())
                .unwrap_or_else(|| panic!("{answer:?} beside {beside:?} misses the row"));
            assert!(!found.contains("compares this form"), "{found}");
        }
        let found = super::mismatch(&at, &at, &row, &blocked, Some(&starts(&["z"])))
            .expect("another place misses");
        assert!(
            found.contains("Asm.y") && found.contains("Asm.z"),
            "{found}"
        );
    }

    /// An unknown whose solve is blocked answers the solve's own "blocked"
    /// as its own (PRD solve-on-the-core 5.8): it meets the code `blocked`,
    /// and its `blocked_by` is compared as any other's (leaf η, #11843).
    #[test]
    fn a_solves_own_blocked_meets_the_code_blocked() {
        let row = form(r#"failure = { code = "blocked", blocked_by = "Asm.y" }"#);
        let at = path("Asm.x");
        let own = HostAnswer::Failed(AnswerFailure::Solve(SolveFailure::Blocked {
            by: BlockedAt::Below(vec![PathStep::Member(PathName::new("y").expect("a name"))]),
            constraints: Vec::new(),
        }));
        let at_y: Blocked = Ok(Some(vec![vec![PathStep::Member(
            PathName::new("y").expect("a name"),
        )]]));
        assert_eq!(super::mismatch(&at, &at, &row, &own, Some(&at_y)), None);
        let code_only = form(r#"failure = "blocked""#);
        assert_eq!(super::mismatch(&at, &at, &code_only, &own, None), None);
    }

    fn decided(value: Value) -> HostAnswer {
        HostAnswer::Decision(DecisionAnswer::Decided {
            value,
            notes: Vec::new(),
            settled_by: SettledBy::Pinned,
        })
    }

    fn not_decided(reason: ReasonAnswer) -> HostAnswer {
        HostAnswer::Decision(DecisionAnswer::NotDecided(reason))
    }

    /// An objective line written by `writer`, typed below the solve's
    /// instance.
    fn objective(writer: &str, line: &str, sense: Sense) -> ObjectiveLine {
        ObjectiveLine {
            writer: Writer::Below(vec![PathStep::Member(
                PathName::new(writer).expect("an identifier"),
            )]),
            line: line.into(),
            sense,
            in_braces_of: None,
        }
    }

    /// One answer of each reason a decision row's words name, whatever it
    /// carries, with the word that names it.
    fn reasons() -> [(&'static str, HostAnswer); 6] {
        [
            (
                "no-value-fits",
                not_decided(ReasonAnswer::NoValueFits {
                    turned_down: vec![TrialVerdictAnswer {
                        constraint: vec![PathStep::Constraint(0)],
                        state: TrialStateAnswer::Violated,
                    }],
                    inner: None,
                }),
            ),
            (
                "not-unique",
                not_decided(ReasonAnswer::NotUnique {
                    shown: Box::new([Value::Int(1), Value::Int(2)]),
                }),
            ),
            (
                "none-found",
                not_decided(ReasonAnswer::NoneFound {
                    stopped_by: StoppedBy::LastTrialDisagrees,
                    tie: Vec::new(),
                    best: None,
                }),
            ),
            (
                "presence-undetermined",
                not_decided(ReasonAnswer::PresenceUndetermined {
                    guard: vec![PathStep::Member(
                        PathName::new("on").expect("an identifier"),
                    )],
                    class: Class::Other,
                    cause: Vec::new(),
                }),
            ),
            (
                "objectives-conflict",
                not_decided(ReasonAnswer::ObjectivesConflict {
                    rank: 0,
                    objectives: vec![
                        objective("a", "minimize len", Sense::Minimize),
                        objective("p", "maximize h", Sense::Maximize),
                    ],
                }),
            ),
            (
                "objective-undetermined",
                not_decided(ReasonAnswer::ObjectiveUndetermined {
                    rank: 0,
                    objective: objective("a", "minimize t * load", Sense::Minimize),
                    term: 0,
                    text: Some("t * load".into()),
                    cause: vec![vec![PathStep::Member(
                        PathName::new("load").expect("an identifier"),
                    )]],
                }),
            ),
        ]
    }

    /// The reference compares a decision row (leaf ε₂, #11840): a bare
    /// `decided` with its value is met by that value decided, and missed
    /// by another value, by a decision not made, and by a plain value.
    #[test]
    fn a_bare_decided_row_is_met_by_that_value_decided() {
        let row = decision(r#"{ word = "decided", value = "3 mm" }"#);
        assert_eq!(mismatch(&row, &decided(mm(3.0))), None);
        let [(_, no_value_fits), ..] = reasons();
        for missed in [decided(mm(4.0)), no_value_fits, HostAnswer::Value(mm(3.0))] {
            assert!(mismatch(&row, &missed).is_some(), "{missed:?}");
        }
        let bare = decision(r#"{ word = "decided" }"#);
        assert_eq!(mismatch(&bare, &decided(mm(4.0))), None);
    }

    /// `one_of`, `range` and `near` are met by a value decided inside and
    /// missed by one outside.
    #[test]
    fn a_decided_value_part_is_met_inside_and_missed_outside() {
        for (part, inside, outside) in [
            (
                r#"one_of = ["2 mm", "3 mm"]"#,
                vec![mm(2.0), mm(3.0)],
                vec![mm(2.5), mm(4.0), Value::Int(2)],
            ),
            (
                r#"range = { above = "1 mm", at_most = "1.001 mm" }"#,
                vec![mm(1.0005), mm(1.001)],
                vec![mm(1.0), mm(1.002), Value::Real(0.0010005)],
            ),
            (
                r#"range = { at_least = "1 mm" }"#,
                vec![mm(1.0), mm(50.0)],
                vec![mm(0.999)],
            ),
            (
                r#"range = { below = "5", at_least = "2" }"#,
                vec![Value::Int(2), Value::Real(4.5)],
                vec![Value::Int(5), Value::Int(1)],
            ),
            (
                r#"near = { value = "3 mm", within = "0.01 mm" }"#,
                vec![mm(3.0), mm(3.009), mm(2.991)],
                vec![mm(3.02), mm(2.98), Value::Real(0.003)],
            ),
        ] {
            let row = decision(&format!(r#"{{ word = "decided", {part} }}"#));
            for value in inside {
                assert_eq!(
                    mismatch(&row, &decided(value.clone())),
                    None,
                    "{part}: {value:?}"
                );
            }
            for value in outside {
                assert!(
                    mismatch(&row, &decided(value.clone())).is_some(),
                    "{part}: {value:?}"
                );
            }
        }
    }

    /// A reason's word is met by that reason whatever it carries, and by
    /// no other reason and no decided value: the two reasons a written
    /// objective leaves (leaf ζ, #11842) among them.
    #[test]
    fn a_reason_word_is_met_by_that_reason_whatever_it_carries() {
        for (word, answer) in reasons() {
            let row = decision(&format!(r#"{{ word = "{word}" }}"#));
            assert_eq!(mismatch(&row, &answer), None, "{word}");
            for (other, missed) in reasons() {
                if other != word {
                    assert!(mismatch(&row, &missed).is_some(), "{word} met by {other}");
                }
            }
            assert!(mismatch(&row, &decided(mm(3.0))).is_some(), "{word}");
        }
    }

    /// What a decision carries is typed below the instance whose solve
    /// decided the unknown, which the node the row was asked at names: for
    /// an unknown a writer claimed (`AsmB9/auto[p.t]`), the claimer, never
    /// the instance holding the value.
    #[test]
    fn what_a_claimed_unknowns_decision_carries_is_compared_below_its_claimer() {
        let row = decision(
            r#"{ word = "objectives-conflict", conflict = { rank = 0, objectives = [{ writer = "AsmB9", line = "maximize t" }, { writer = "AsmB9", line = "minimize self.p.t" }] } }"#,
        );
        let line = |text: &str, sense| ObjectiveLine {
            writer: Writer::Below(Vec::new()),
            line: text.into(),
            sense,
            in_braces_of: None,
        };
        let answer = not_decided(ReasonAnswer::ObjectivesConflict {
            rank: 0,
            objectives: vec![
                line("maximize t", Sense::Maximize),
                line("minimize self.p.t", Sense::Minimize),
            ],
        });
        let at = path("AsmB9.p.t");
        let asked_at_node =
            |node: &str| super::mismatch(&at, &path(node), &row, &answer, None);
        assert_eq!(asked_at_node("AsmB9/solves/auto[p.t]"), None);
        let missed = asked_at_node("AsmB9.p/solves.t")
            .expect("below the holder, the writers are other instances");
        assert!(missed.contains("conflict"), "{missed}");
    }

    /// A list of words is met by an answer any of them names.
    #[test]
    fn a_list_of_words_is_met_by_any_of_them() {
        let row = decision(r#"{ word = ["decided", "not-unique"] }"#);
        let [_, (_, not_unique), (_, none_found), ..] = reasons();
        assert_eq!(mismatch(&row, &decided(mm(3.0))), None);
        assert_eq!(mismatch(&row, &not_unique), None);
        assert!(mismatch(&row, &none_found).is_some());
    }

    /// A `not_failed` row is met by any answer that is no failure (leaf
    /// ζ, #11842), and missed by every failure.
    #[test]
    fn a_not_failed_row_is_met_by_any_answer_but_a_failure() {
        let row = form("not_failed = {}");
        for met in [
            HostAnswer::Present,
            HostAnswer::Absent,
            HostAnswer::Value(mm(3.0)),
            HostAnswer::Value(Value::Undef),
            decided(mm(3.0)),
            not_decided(ReasonAnswer::NotUnique {
                shown: Box::new([Value::Int(1), Value::Int(2)]),
            }),
        ] {
            assert_eq!(mismatch(&row, &met), None, "{met:?}");
        }
        for missed in [
            HostAnswer::Failed(AnswerFailure::Blocked),
            HostAnswer::Failed(AnswerFailure::Cycle),
            HostAnswer::Failed(AnswerFailure::Limit),
            not_built_yet(UnbuiltSolve::RealSearch),
        ] {
            let found = mismatch(&row, &missed)
                .unwrap_or_else(|| panic!("a failure misses a `not_failed` row: {missed:?}"));
            assert!(
                !found.contains("compares this form"),
                "the row is compared, not left to a leaf: {found}"
            );
        }
    }

    #[test]
    fn each_form_of_the_objectives_rulings_names_the_leaf_that_compares_it() {
        names_leaf(
            &form(r#"hint = [{ unknown = "Asm.a.t", claim_line = "sub a : Wall { t = auto }" }]"#),
            "#12089",
        );
    }

    /// A problem answer listing an unknown at each of `at`, written as a
    /// path's steps below the instance (`/auto[m.leaf.t]`, `.t`), and
    /// nothing else.
    fn problem_listing(at: &[&str]) -> HostAnswer {
        HostAnswer::Problem(ProblemAnswer {
            unknowns: at
                .iter()
                .map(|text| UnknownAnswer {
                    at: path(&format!("Asm{text}")).steps().to_vec(),
                    guards: Vec::new(),
                    given_under: None,
                    placement: None,
                })
                .collect(),
            constraints: Vec::new(),
            objectives: Vec::new(),
            outside: OutsideReadsAnswer {
                arguments: Vec::new(),
                writer: Vec::new(),
            },
            children: Vec::new(),
            relation: ProblemRelation::default(),
        })
    }

    /// A `problem` row (leaf ψ₄ #12087) is asked at its instance's
    /// `problem`, and met by a problem listing exactly the unknowns it
    /// names, each by its path, in any order: missed by one listing none,
    /// another or one more, and by a failure, each compared, not left to a
    /// leaf. A row listing none is met by a problem listing none.
    #[test]
    fn a_problem_row_is_met_by_a_problem_listing_exactly_its_unknowns() {
        let claim = form(r#"problem = { unknowns = ["Asm.x/auto[m.leaf.t]"] }"#);
        assert_eq!(asked_at(&path("Asm.x"), &claim), path("Asm.x/problem"));
        assert_eq!(
            mismatch(&claim, &problem_listing(&["/auto[m.leaf.t]"])),
            None
        );
        for missed in [
            problem_listing(&[]),
            problem_listing(&["/auto[m.leaf.w]"]),
            problem_listing(&["/auto[m.leaf.t]", ".t"]),
            HostAnswer::Failed(AnswerFailure::Blocked),
        ] {
            let found = mismatch(&claim, &missed)
                .unwrap_or_else(|| panic!("{missed:?} misses the `problem` row"));
            assert!(
                !found.contains("compares this form"),
                "the row is compared, not left to a leaf: {found}"
            );
        }
        let two = form(r#"problem = { unknowns = ["Asm.x.t", "Asm.x/auto[m.leaf.t]"] }"#);
        assert_eq!(
            mismatch(&two, &problem_listing(&["/auto[m.leaf.t]", ".t"])),
            None
        );
        let none = form("problem = { unknowns = [] }");
        assert_eq!(mismatch(&none, &problem_listing(&[])), None);
        assert!(mismatch(&none, &problem_listing(&["/auto[m.leaf.t]"])).is_some());
    }

    /// Leaf γ₂ (#11837) compares a `gap` row against `Host::gap` and an
    /// `affected_by` row against the relation, in `gap_check`, as
    /// `relation_check` compares `counts` and `ties`: neither is one
    /// answer's to meet. Nor is a `measure` row, which leaf ε₁ (#11838)
    /// compares against `Host::measure` in `measure_check`, nor a `ranks`
    /// row, which leaf ζ (#11842) compares against `Host::solve` in
    /// `ranks_check`; nor a `report` row, which leaf η (#11843) compares
    /// against `Host::report` of each group it names, in `report_check`;
    /// nor an `identical_to` or `not_identical_to` row, which leaf ψ₃
    /// (#12085) compares by the instance bodies the core runs, in
    /// `identity_check`.
    #[test]
    fn a_gap_or_affected_by_row_is_compared_elsewhere_not_by_one_answer() {
        for body in [
            r#"gap = { starts_at = ["Asm.load"] }"#,
            r#"affected_by = ["Asm.t"]"#,
            r#"measure = "none""#,
            r#"ranks = { part = ["Asm.t"], ranks = [{ did = "narrowed", terms = [{ writer = "Asm", line = "minimize self.t", sense = "minimize" }] }] }"#,
            r#"report = { solves = ["Asm.a/solves", "Asm.b/solves"], closing_reads = ["len = self.b.k"], auto_at = ["Asm.a.k"] }"#,
            r#"identical_to = "Asm.d""#,
            r#"not_identical_to = "Asm.d""#,
        ] {
            let message = mismatch(&form(body), &HostAnswer::Present)
                .unwrap_or_else(|| panic!("one answer never meets {body}"));
            assert!(
                message.contains("not one answer's to meet"),
                "{body}: {message}"
            );
            assert!(!message.contains("compares this form"), "{body}: {message}");
        }
    }

    #[test]
    fn a_bare_not_built_yet_row_is_met_by_a_solve_s_not_built_yet() {
        let row = form(r#"failure = "not-built-yet""#);
        let not_built_yet = HostAnswer::Failed(AnswerFailure::Solve(SolveFailure::NotBuiltYet {
            kind: UnbuiltSolve::RealSearch,
        }));
        assert_eq!(mismatch(&row, &not_built_yet), None);
        for missed in [
            HostAnswer::Failed(AnswerFailure::Instance(InstanceFailure::NoKindSupplied {
                member: MemberKind::Constraint,
                under_guard: false,
            })),
            HostAnswer::Failed(AnswerFailure::Blocked),
        ] {
            assert!(
                mismatch(&row, &missed).is_some(),
                "a bare not-built-yet is not met by {missed:?}"
            );
        }
    }

    fn not_built_yet(kind: UnbuiltSolve) -> HostAnswer {
        HostAnswer::Failed(AnswerFailure::Solve(SolveFailure::NotBuiltYet { kind }))
    }

    /// A row pinning the task and kind of a "not built yet" is met only by
    /// the failure of that kind, its task and text both compared through
    /// the one home of who owns a kind, `UnbuiltSolve::task` and `text`.
    #[test]
    fn a_not_built_yet_row_pinning_its_task_and_kind_is_met_by_that_kind_alone() {
        let structure = form(
            r#"failure = { code = "not-built-yet", task = 11864, kind = "an unknown inside structure that another unknown of the same solve controls" }"#,
        );
        assert_eq!(
            mismatch(
                &structure,
                &not_built_yet(UnbuiltSolve::StructureControlledBySameSolve)
            ),
            None
        );
        for missed in [
            UnbuiltSolve::RealSearch,
            UnbuiltSolve::PresenceAffectedInGroup,
        ] {
            assert!(
                mismatch(&structure, &not_built_yet(missed)).is_some(),
                "the row is not met by {missed:?}"
            );
        }
        let task_only = form(r#"failure = { code = "not-built-yet", task = 11848 }"#);
        assert_eq!(
            mismatch(&task_only, &not_built_yet(UnbuiltSolve::RealSearch)),
            None
        );
        for missed in [
            UnbuiltSolve::StructureControlledBySameSolve,
            UnbuiltSolve::PresenceAffectedInGroup,
            UnbuiltSolve::PoseAndRealInOnePart,
        ] {
            assert!(
                mismatch(&task_only, &not_built_yet(missed)).is_some(),
                "a row pinning #11848 is not met by {missed:?}"
            );
        }
    }

    fn planning(groups: &[&[&str]]) -> HostAnswer {
        HostAnswer::Planning(PlanningAnswer {
            groups: groups
                .iter()
                .map(|unknowns| GroupAnswer {
                    unknowns: unknowns
                        .iter()
                        .map(|name| {
                            vec![PathStep::Member(
                                PathName::new(*name).expect("a test name is an identifier"),
                            )]
                        })
                        .collect(),
                })
                .collect(),
        })
    }

    fn groups_row(groups: &[&[&str]]) -> Vec<Vec<InstancePath>> {
        groups
            .iter()
            .map(|unknowns| unknowns.iter().map(|at| path(at)).collect())
            .collect()
    }

    /// A `groups` row is met by the planning node's groups as a set of
    /// sets, each unknown taken below the row's instance, the row's path
    /// without its last step.
    #[test]
    fn a_groups_row_is_met_by_the_same_groups_in_any_order() {
        let at = path("S/solves");
        let row = groups_row(&[&["S.a", "S.b"], &["S.c"]]);
        for met in [
            planning(&[&["a", "b"], &["c"]]),
            planning(&[&["b", "a"], &["c"]]),
            planning(&[&["c"], &["b", "a"]]),
        ] {
            assert_eq!(groups_mismatch(&at, &row, &met), None, "{met:?}");
        }
        for missed in [
            planning(&[&["a"], &["b", "c"]]),
            planning(&[&["a", "b", "c"]]),
            planning(&[&["a", "b"]]),
            HostAnswer::Present,
        ] {
            assert!(groups_mismatch(&at, &row, &missed).is_some(), "{missed:?}");
        }
        let below = path("S.k/solves");
        let row = groups_row(&[&["S.k.a"]]);
        assert_eq!(groups_mismatch(&below, &row, &planning(&[&["a"]])), None);
        assert!(groups_mismatch(&below, &row, &planning(&[&["k"]])).is_some());
    }

    /// The description of a cube of side `si` metres, `box(<v>, <v>, <v>)`.
    fn cube(si: f64) -> reify_ir::GeometryDescription {
        let side = Value::Scalar {
            si_value: si,
            dimension: reify_core::DimensionVector::LENGTH,
        };
        reify_ir::GeometryDescription::operation("box", vec![side.clone(), side.clone(), side])
            .expect("a box of three lengths")
    }

    /// A `description` row is met by a description whose printed form is
    /// the row's text, and missed by any other answer, naming both.
    #[test]
    fn a_description_row_is_met_by_the_description_its_text_prints() {
        let written = cube(0.001);
        let row = form(&format!("description = {:?}", written.to_string()));
        assert_eq!(
            mismatch(&row, &HostAnswer::Value(Value::Geometry(written.clone()))),
            None
        );
        let other = cube(0.002);
        let missed = mismatch(&row, &HostAnswer::Value(Value::Geometry(other.clone())))
            .expect("another description misses the row");
        assert!(
            missed.contains(&written.to_string()) && missed.contains(&other.to_string()),
            "the mismatch must name both descriptions, got: {missed}"
        );
        for not_a_description in [
            HostAnswer::Value(Value::Scalar {
                si_value: 0.001,
                dimension: reify_core::DimensionVector::LENGTH,
            }),
            HostAnswer::Present,
        ] {
            let missed = mismatch(&row, &not_a_description)
                .unwrap_or_else(|| panic!("{not_a_description:?} misses a description row"));
            assert!(
                missed.contains(&written.to_string()),
                "the mismatch must name the expected description, got: {missed}"
            );
        }
    }

    fn no_kernel_kind(kernel: KernelKind) -> HostAnswer {
        HostAnswer::Failed(AnswerFailure::Instance(InstanceFailure::NoKernelKind {
            kernel,
        }))
    }

    /// A `no-kind-supplied` row is met by the kernel slot's "no kind
    /// supplied" as by an empty row's; one pinning `kernel` only by the
    /// slot's naming that kernel child or call.
    #[test]
    fn a_no_kind_supplied_row_pinning_a_kernel_is_met_by_the_slot_naming_it() {
        let volume = no_kernel_kind(KernelKind::Call("volume".to_string()));
        assert_eq!(
            mismatch(&form(r#"failure = "no-kind-supplied""#), &volume),
            None
        );
        let brep = form(r#"failure = { code = "no-kind-supplied", kernel = "brep" }"#);
        assert_eq!(mismatch(&brep, &no_kernel_kind(KernelKind::Brep)), None);
        let call = form(r#"failure = { code = "no-kind-supplied", kernel = "volume" }"#);
        assert_eq!(mismatch(&call, &volume), None);
        for missed in [
            no_kernel_kind(KernelKind::Mesh),
            no_kernel_kind(KernelKind::Call("brep".to_string())),
            HostAnswer::Failed(AnswerFailure::Instance(InstanceFailure::NoKindSupplied {
                member: MemberKind::GeometryMember,
                under_guard: false,
            })),
        ] {
            assert!(mismatch(&brep, &missed).is_some(), "{missed:?}");
        }
        assert!(mismatch(&call, &no_kernel_kind(KernelKind::Brep)).is_some());
        let refused = toml::from_str::<Rows>(
            "[[expect]]\npath = \"Asm.x\"\nfailure = { code = \"blocked\", kernel = \"brep\" }\n",
        )
        .err()
        .expect("`kernel` beside another code is refused");
        assert!(
            refused.to_string().contains("`kernel` is carried only by"),
            "got: {refused}"
        );
    }

    #[test]
    fn a_failure_row_pinning_more_than_its_code_names_the_leaf_that_compares_it() {
        names_leaf(
            &form(r#"failure = { code = "not-built-yet", objectives = ["minimize self.t"] }"#),
            "#11842",
        );
    }
}
