//! Scenario I7 (docs/prds/solve-on-the-core.md section 5.6, leaf ε₁
//! #11838): a constraint's measure implies the state its verdict has.
//!
//! Over every entry a whole-corpus scenario compiles
//! (scenario_corpus.rs), on the solve crate's kinds with the entry's
//! candidates for the reference (solving.rs; leaf ε₃, #11841), every
//! constraint each declared root's `problem` lists,
//! recursively through each single sub, and each element constraint of a
//! forall block that answers, is asked its verdict and its measure
//! (`Host::measure`). A constraint that reads an unknown the reference
//! cannot decide, one of a kind of problem not built yet or one with no
//! list, is blocked, so its verdict has no state. Where the verdict has a
//! state, the measure's implied state, the Kleene fold of the language's
//! comparison table over the connectives as written, is that state; where
//! there is no measure, the constraint's compiled unit, its `let`s looked
//! through by this file's own walk of the tree, has a leaf that is no
//! comparison of numeric sides. A constraint that is not there has a
//! measure no more than a verdict.
//!
//! On a small model, an edit that moves only a measured value moves the
//! measure's difference and keeps the verdict. On a host that asks no
//! measure, answering the summary before and after the edit runs the
//! measure kind not once: nothing that reads a verdict reads a measure
//! (D9). The summary's own body runs are the same whether or not measures
//! are asked beside it, but that alone shows nothing, since the summary
//! reads the edited member and so re-runs on either host.

use std::str::FromStr;

use reify_core::{DefinitionName, DimensionVector, InstancePath, PathElement, PathStep, Type};
use reify_eval_instances::{
    ChildInstancesAnswer, Host, HostAnswer, ImpliedState, Loaded, MeasureAnswer, MemberKinds,
    Settings, VerdictAnswer,
};
use reify_eval_source::{
    Definition, DefinitionList, Member, MemberKind, MemberTable, ReferenceRead, ReferenceRoot,
    Unit, compile_entry, default_roots,
};
use reify_ir::{BinOp, CompiledExpr, CompiledExprKind, UnOp, Value};

use crate::compile_step::{compiled, entry_file};
use crate::corpus_tree::LoadedEntry;
use crate::declared_roots::declared_roots;
use crate::evaluate_step::{entry_kinds, path_rows, settings};
use crate::scenario_corpus::scenario_corpus;
use crate::solving::{entry_candidates, load, solve_host};

/// How deep a chain of single subs, or of `let`s looked through, is
/// followed: deeper than any corpus entry writes.
const DEEPEST: usize = 16;

/// How many elements of one forall block are asked.
const MOST_ELEMENTS: u64 = 64;

/// The fewest measures the scenario compares over the corpus. It compared
/// 622 on the test solver, which gave every listed unknown a value, at the
/// base of leaf ε₃ (#11841), and 284 on the reference once ε₃ moved it
/// there, since a constraint reading an unknown the reference cannot decide
/// is blocked and has no measure. The floor sits below 284 with room for
/// corpus edits; a later leaf that builds a kind of problem raises the
/// count, and a fall below the floor is a loss of the scenario's reach.
const FEWEST_MEASURES: usize = 250;

/// What the scenario met over the corpus: each problem, naming its entry
/// and path, and how many measures it compared.
#[derive(Default)]
struct Met {
    problems: Vec<String>,
    measures: usize,
}

/// Where a constraint's own unit stands: the instance's definition, whose
/// `let`s a bare name reads, and, for one written in a sub's braces, those
/// braces and their writer, whose units the braces' are.
#[derive(Clone, Copy)]
struct Frame<'d> {
    instance: &'d Definition,
    braces: Option<(&'d MemberTable, &'d Definition)>,
}

/// An instance the scenario visits: its path, its definition, and the
/// braces its declarer wrote for it, with that writer.
struct Visited<'d> {
    path: InstancePath,
    definition: &'d Definition,
    braces: Option<(MemberTable, &'d Definition)>,
}

#[test]
fn scenario_i7() {
    let (entries, problems) = scenario_corpus();
    assert!(problems.is_empty(), "the corpus loads: {problems:?}");
    let mut met = Met::default();
    for entry in &entries {
        entry_met(entry, &mut met);
    }
    assert!(
        met.problems.is_empty(),
        "{} problems:\n{}",
        met.problems.len(),
        met.problems.join("\n")
    );
    assert!(
        met.measures >= FEWEST_MEASURES,
        "the scenario compares at least {FEWEST_MEASURES} measures over the corpus, not {}",
        met.measures
    );
}

/// What `entry` adds to `met`, where its source compiles.
fn entry_met(entry: &LoadedEntry, met: &mut Met) {
    let Some(file) = entry_file(entry) else {
        return;
    };
    let Ok(output) = compiled(entry, file, &file.text) else {
        return;
    };
    let definitions = output.definitions;
    let Ok(candidates) = entry_candidates(entry) else {
        return;
    };
    let (rows, _) = path_rows(entry);
    let paths: Vec<&InstancePath> = rows.iter().map(|(path, _)| *path).collect();
    let mut roots = declared_roots(entry, &definitions, &paths);
    if roots.is_empty() {
        roots = default_roots(&definitions);
    }
    let (mut host, kinds) = (solve_host(), entry_kinds(entry));
    let loaded = load(
        &mut host,
        &definitions,
        &kinds,
        &roots,
        &settings(entry),
        candidates.as_ref(),
    );
    let id = entry.id.to_string();
    let mut asking = Asking {
        host: &mut host,
        loaded: &loaded,
        definitions: &definitions,
        entry: &id,
        met,
    };
    for root in &roots {
        let Some(definition) = definitions.get(root) else {
            continue;
        };
        asking.instance(
            &Visited {
                path: InstancePath::new(root.clone()),
                definition,
                braces: None,
            },
            0,
        );
    }
}

/// One entry's program, asked.
struct Asking<'a> {
    host: &'a mut Host,
    loaded: &'a Loaded,
    definitions: &'a DefinitionList,
    entry: &'a str,
    met: &'a mut Met,
}

impl Asking<'_> {
    fn problem(&mut self, at: &InstancePath, what: String) {
        self.met
            .problems
            .push(format!("{}: `{at}`: {what}", self.entry));
    }

    /// Every constraint the instance `visited`'s problem lists, and each
    /// of its single subs in turn.
    fn instance(&mut self, visited: &Visited<'_>, depth: usize) {
        if depth > DEEPEST {
            return;
        }
        let Ok(at) = visited.path.then(PathStep::Problem) else {
            return;
        };
        let Ok(HostAnswer::Problem(problem)) = self.host.answer(self.loaded, &at) else {
            return;
        };
        for constraint in &problem.constraints {
            let Some(path) = below(&visited.path, &constraint.at) else {
                continue;
            };
            let (table, frame) = match (constraint.at.first(), &visited.braces) {
                (Some(PathStep::Braces), Some((braces, writer))) => (
                    braces,
                    Frame {
                        instance: visited.definition,
                        braces: Some((braces, *writer)),
                    },
                ),
                (Some(PathStep::Braces), None) => continue,
                _ => (
                    &visited.definition.members,
                    Frame {
                        instance: visited.definition,
                        braces: None,
                    },
                ),
            };
            let member = match constraint.at.last() {
                Some(PathStep::Constraint(k)) => verdict_member(table, *k),
                _ => None,
            };
            self.constraint(&path, member, frame);
        }
        for child in &problem.children {
            let ChildInstancesAnswer::One { braces, .. } = &child.instances else {
                continue;
            };
            let (Some(path), Some(definition)) = (
                below(&visited.path, &child.at),
                self.definitions.get(&child.definition),
            ) else {
                continue;
            };
            self.instance(
                &Visited {
                    path,
                    definition,
                    braces: braces.clone().map(|table| (table, visited.definition)),
                },
                depth + 1,
            );
        }
    }

    /// The verdict and measure of the constraint at `path`, written as
    /// `member` in `frame`; and of each element constraint, where it is a
    /// forall block.
    fn constraint(&mut self, path: &InstancePath, member: Option<&Member>, frame: Frame<'_>) {
        let verdict = self.host.answer(self.loaded, path);
        let measure = self.host.measure(self.loaded, path);
        match verdict {
            Ok(HostAnswer::Verdict(state)) => {
                self.verdict_measured(path, state, measure, member, frame)
            }
            Ok(HostAnswer::Present) => {
                if measure != Ok(MeasureAnswer::NoVerdict) {
                    self.problem(path, format!("a forall block's own measure is {measure:?}"));
                }
                for index in 0..MOST_ELEMENTS {
                    let Ok(element) = path.then(PathStep::Element(PathElement::Index(index)))
                    else {
                        return;
                    };
                    let Ok(HostAnswer::Verdict(state)) = self.host.answer(self.loaded, &element)
                    else {
                        return;
                    };
                    let measure = self.host.measure(self.loaded, &element);
                    self.verdict_measured(&element, state, measure, member, frame);
                }
            }
            Ok(HostAnswer::Absent) if measure != Ok(MeasureAnswer::Absent) => {
                self.problem(
                    path,
                    format!("an absent constraint's measure is {measure:?}"),
                );
            }
            _ => {}
        }
    }

    /// Whether the measure of the verdict `state` at `path` implies it, or,
    /// where it has none, its unit is no combination of numeric
    /// comparisons.
    fn verdict_measured(
        &mut self,
        path: &InstancePath,
        state: VerdictAnswer,
        measure: Result<MeasureAnswer, reify_eval_instances::DemandError>,
        member: Option<&Member>,
        frame: Frame<'_>,
    ) {
        match measure {
            Ok(MeasureAnswer::Measure { implies, .. }) => {
                self.met.measures += 1;
                if !implies_state(implies, state) {
                    self.problem(
                        path,
                        format!("the measure implies {implies:?}, the verdict is {state:?}"),
                    );
                }
            }
            Ok(MeasureAnswer::None) => {
                let unit = member
                    .and_then(|member| member.unit)
                    .map(|unit| own_units(frame).get(unit));
                if let Some(unit) = unit
                    && numeric_comparisons(frame, unit, &unit.tree, Units::Own, 0)
                {
                    self.problem(
                        path,
                        "has no measure, yet its unit is a combination of numeric comparisons"
                            .to_owned(),
                    );
                }
            }
            other => self.problem(path, format!("a verdict's measure is {other:?}")),
        }
    }
}

/// `path` with the typed `steps` below it.
fn below(path: &InstancePath, steps: &[PathStep]) -> Option<InstancePath> {
    steps
        .iter()
        .try_fold(path.clone(), |at, step| at.then(step.clone()).ok())
}

/// Whether the measure's implied state is the verdict's.
fn implies_state(implies: ImpliedState, state: VerdictAnswer) -> bool {
    matches!(
        (implies, state),
        (ImpliedState::Satisfied, VerdictAnswer::Satisfied)
            | (ImpliedState::Violated, VerdictAnswer::Violated)
            | (ImpliedState::Undetermined, VerdictAnswer::Undetermined(_))
    )
}

/// The member at position `k` among the members of `table` that give a
/// verdict, in table order, the members inside branches included.
fn verdict_member(table: &MemberTable, k: u64) -> Option<&Member> {
    let mut found = Vec::new();
    each_member(table, &mut found);
    found
        .into_iter()
        .filter(|member| member.kind.gives_verdict())
        .nth(usize::try_from(k).ok()?)
}

/// Each member of `table`, each before the members of its branches.
fn each_member<'t>(table: &'t MemberTable, found: &mut Vec<&'t Member>) {
    for member in table.iter() {
        found.push(member);
        for branch in &member.branches {
            each_member(branch, found);
        }
    }
}

/// Whose units a unit is of.
#[derive(Clone, Copy)]
enum Units {
    /// Those its constraint's own unit is of.
    Own,
    /// The instance's definition's.
    Instance,
}

/// The units a constraint's own unit, written in `frame`, is of.
fn own_units<'d>(frame: Frame<'d>) -> &'d reify_eval_source::Units {
    match frame.braces {
        Some((_, writer)) => &writer.units,
        None => &frame.instance.units,
    }
}

/// Whether `expr`, of `unit`, is a combination by `and`, `or`, `implies`
/// and `not` of comparisons whose sides are numbers, an `Int` or a scalar,
/// looking through a read of a `let` written once, at the top level,
/// unguarded, with a value, of the instance or of the braces.
fn numeric_comparisons(
    frame: Frame<'_>,
    unit: &Unit,
    expr: &CompiledExpr,
    units: Units,
    depth: usize,
) -> bool {
    if depth > DEEPEST {
        return false;
    }
    let numeric = |ty: &Type| matches!(ty, Type::Int | Type::Scalar { .. });
    match &expr.kind {
        CompiledExprKind::BinOp {
            op: BinOp::And | BinOp::Or | BinOp::Implies,
            left,
            right,
        } => {
            numeric_comparisons(frame, unit, left, units, depth + 1)
                && numeric_comparisons(frame, unit, right, units, depth + 1)
        }
        CompiledExprKind::UnOp {
            op: UnOp::Not,
            operand,
        } => numeric_comparisons(frame, unit, operand, units, depth + 1),
        CompiledExprKind::BinOp {
            op: BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge | BinOp::Eq | BinOp::Ne,
            left,
            right,
        } => numeric(&left.result_type) && numeric(&right.result_type),
        CompiledExprKind::ValueRef(id) => {
            let Some(reference) = unit.references.get(id) else {
                return false;
            };
            if reference.root != ReferenceRoot::Instance || reference.read != ReferenceRead::Value {
                return false;
            }
            let read = match (reference.steps.as_slice(), units, frame.braces) {
                ([PathStep::Member(name)], _, _) => {
                    let_unit(&frame.instance.members, name.as_str())
                        .map(|at| (frame.instance.units.get(at), Units::Instance))
                }
                (
                    [PathStep::Braces, PathStep::Member(name)],
                    Units::Own,
                    Some((braces, writer)),
                ) => let_unit(braces, name.as_str()).map(|at| (writer.units.get(at), Units::Own)),
                _ => None,
            };
            read.is_some_and(|(read, units)| {
                numeric_comparisons(frame, read, &read.tree, units, depth + 1)
            })
        }
        _ => false,
    }
}

/// The unit of the `let` called `name` that `table` writes once, at its
/// top level, unguarded, with a value.
fn let_unit(table: &MemberTable, name: &str) -> Option<reify_eval_source::UnitId> {
    let mut found = Vec::new();
    each_member(table, &mut found);
    let named: Vec<&Member> = found
        .into_iter()
        .filter(|member| member.name.as_ref().is_some_and(|n| n.as_str() == name))
        .collect();
    match named.as_slice() {
        [member]
            if member.kind == MemberKind::Cell
                && !member.parameter
                && !member.unknown
                && member.guard.is_none()
                && table.iter().any(|top| std::ptr::eq(top, *member)) =>
        {
            member.unit
        }
        _ => None,
    }
}

fn path(text: &str) -> InstancePath {
    InstancePath::from_str(text).expect("a test path parses")
}

fn in_entry(name: &str) -> DefinitionName {
    DefinitionName::new(
        None,
        reify_core::PathName::new(name).expect("an identifier"),
    )
}

fn definitions(source: &str) -> DefinitionList {
    compile_entry(std::path::Path::new("/nonexistent/measure.ri"), source)
        .unwrap_or_else(|refusal| panic!("{source:?} compiles: {refusal:?}"))
        .definitions
}

/// The millimetres of each difference of the measure at `at`.
fn differences(host: &mut Host, loaded: &Loaded, at: &str) -> Vec<f64> {
    match host.measure(loaded, &path(at)) {
        Ok(MeasureAnswer::Measure { differences, .. }) => differences
            .iter()
            .map(|difference| match difference {
                Value::Scalar {
                    si_value,
                    dimension,
                } if *dimension == DimensionVector::LENGTH => si_value * 1000.0,
                other => panic!("a length, not {other:?}"),
            })
            .collect(),
        other => panic!("{at} has a measure, not {other:?}"),
    }
}

/// The body runs of the summary and of the measure kind across loading
/// `before`, asking `E`'s summary, editing to `after` and asking it again,
/// on a fresh host that asks the measure of `E/constraint[0]` beside each
/// summary where `measuring`, with the measure's differences in
/// millimetres before and after.
fn edited_runs(before: &str, after: &str, measuring: bool) -> (Runs, Vec<Vec<f64>>) {
    let kinds = MemberKinds::built();
    let roots = [in_entry("E")];
    let mut host = Host::debugging();
    let loaded = host.load(&definitions(before), &kinds, &roots, &Settings::default());
    let summary = path("E/summary");
    let first = host.answer(&loaded, &summary);
    let mut measured = Vec::new();
    if measuring {
        measured.push(differences(&mut host, &loaded, "E/constraint[0]"));
    }
    let edited = loaded.edit(&definitions(after), &kinds, &roots, &Settings::default());
    assert_eq!(host.answer(&edited, &summary), first);
    assert_eq!(
        host.answer(&edited, &path("E/constraint[0]")),
        Ok(HostAnswer::Verdict(VerdictAnswer::Satisfied))
    );
    if measuring {
        measured.push(differences(&mut host, &edited, "E/constraint[0]"));
    }
    assert!(host.take_reports().is_empty());
    let runs = Runs {
        summary: host.body_runs().of_kind("instances.summary"),
        measure: host.body_runs().of_kind("instances.measure"),
    };
    (runs, measured)
}

/// How many times the summary's body and the measure kind's ran.
struct Runs {
    summary: u64,
    measure: u64,
}

#[test]
fn scenario_i7_an_edit_moving_a_measured_value_moves_the_measure_and_not_the_summary() {
    let before = "structure def E { param x : Length = 5mm  constraint x >= 3mm }\n";
    let after = "structure def E { param x : Length = 6mm  constraint x >= 3mm }\n";
    let (unmeasured, _) = edited_runs(before, after, false);
    let (measuring, measured) = edited_runs(before, after, true);
    let [first, again] = measured.as_slice() else {
        panic!("the measure was asked twice: {measured:?}");
    };
    assert_eq!(first.len(), 1);
    assert!((first[0] - 2.0).abs() < 1e-9, "x − 3 mm is 2 mm: {first:?}");
    assert_eq!(again.len(), 1);
    assert!((again[0] - 3.0).abs() < 1e-9, "x − 3 mm is 3 mm: {again:?}");
    assert_eq!(
        unmeasured.measure, 0,
        "the summary reads no measure: answering it before and after the edit runs none"
    );
    assert_ne!(
        measuring.measure, 0,
        "asking a measure runs the measure kind, so the count above can tell"
    );
    assert_eq!(
        measuring.summary, unmeasured.summary,
        "asking measures beside the summary changes none of its runs"
    );
}
