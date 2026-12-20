//! Every entry is loaded on a host whose core evaluates its solver, in the
//! core's debug mode, its table of member kinds naming that solver at
//! `solves` ([`Solver`]). An entry that needs a word of
//! docs/prds/solve-on-the-core.md loads on the solve crate's kinds (that
//! PRD's 12.5, since leaf δ, #11839), which take no candidates until leaf
//! ε₂ (#11840) gives them to the reference, so an entry giving any is a
//! problem. Every other entry loads on the test solver of decision D8,
//! with the entry's `[candidates]` for the solver to try, or none.
//!
//! A candidate is written in the catalogue's notation and tried as the
//! evaluator's value: a number with a unit as its SI scalar, through the
//! unit table value_match.rs compares with; a unitless integral number as
//! an integer, any other unitless number as a real; a bool as a bool.
//! Nothing else can be tried, a text included, and an entry giving it is a
//! problem.

use reify_core::DefinitionName;
use reify_eval_instances::{Host, Loaded, MemberKinds, Registration, Settings, TestCandidates};
use reify_eval_source::DefinitionList;
use reify_ir::Value;

use crate::corpus_tree::{LoadedEntry, Problem};
use crate::expected_value::ExpectedValue;
use crate::needs::Need;
use crate::plan::Plan;
use crate::value_match::in_si;

/// The id text of the test solver's solve kind, whose body runs a host
/// counts.
pub const SOLVE_KIND: &str = "instances.test.solve";

/// What evaluates an entry's solves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Solver {
    /// The test solver of decision D8, over the entry's candidates.
    TestSolver,
    /// The kinds of the crate reify-eval-solve.
    SolveCrate,
}

impl Solver {
    /// The solver of an entry needing `needs`: the solve crate where some
    /// need is a word of solve-on-the-core, by its owning plan.
    pub fn for_needs(needs: &[Need]) -> Self {
        if needs
            .iter()
            .any(|need| need.owning_plan() == Some(Plan::Solve))
        {
            Solver::SolveCrate
        } else {
            Solver::TestSolver
        }
    }

    /// The solver of `entry`.
    pub fn of(entry: &LoadedEntry) -> Self {
        Self::for_needs(&entry.record.needs)
    }

    /// A fresh host whose core evaluates the solver's kinds, in the core's
    /// debug mode, and the table of member kinds this crate builds with the
    /// solver at `solves`.
    pub fn host_and_kinds(self) -> (Host, MemberKinds) {
        match self {
            Solver::TestSolver => (
                Host::debugging_with_test_solver(),
                MemberKinds::built().with_test_solver(),
            ),
            Solver::SolveCrate => (
                Host::debugging_with(reify_eval_solve::kinds(Registration::new())),
                reify_eval_solve::with_solves(MemberKinds::built()),
            ),
        }
    }

    /// The id text of the solver's solve kind, whose body runs are a
    /// solve's own.
    pub fn solve_kind(self) -> &'static str {
        match self {
            Solver::TestSolver => SOLVE_KIND,
            Solver::SolveCrate => reify_eval_solve::kind_ids::SOLVE.0,
        }
    }

    /// Why the solver cannot be given `candidates`; none where it can.
    pub fn candidates_refused(self, candidates: Option<&TestCandidates>) -> Option<String> {
        match (self, candidates) {
            (Solver::SolveCrate, Some(_)) => Some(
                "gives candidates, but it needs a word of solve-on-the-core and so loads on the \
                 solve crate's kinds, which take none until leaf ε₂ (#11840) gives them to the \
                 reference"
                    .to_owned(),
            ),
            _ => None,
        }
    }
}

/// The program of `definitions` loaded on `host`, with `candidates` for
/// the test solver to try where there are any.
pub fn load(
    host: &mut Host,
    definitions: &DefinitionList,
    member_kinds: &MemberKinds,
    roots: &[DefinitionName],
    settings: &Settings,
    candidates: Option<&TestCandidates>,
) -> Loaded {
    match candidates {
        None => host.load(definitions, member_kinds, roots, settings),
        Some(candidates) => {
            host.load_solving(definitions, member_kinds, roots, settings, candidates)
        }
    }
}

/// The candidates `entry` gives the test solver, none where it gives
/// none; or the problem, naming the entry, that keeps them from being
/// tried, `solver` refusing any included.
pub fn entry_candidates(
    entry: &LoadedEntry,
    solver: Solver,
) -> Result<Option<TestCandidates>, Problem> {
    let Some(given) = &entry.record.candidates else {
        return Ok(None);
    };

    let lists = given
        .unknown
        .iter()
        .map(|list| {
            let values = list
                .values
                .iter()
                .map(tried_value)
                .collect::<Result<Vec<_>, _>>()
                .map_err(|why| {
                    Problem::new(&entry.id, format!("a candidate of `{}` {why}", list.path))
                })?;
            Ok((list.path.clone(), values))
        })
        .collect::<Result<Vec<_>, Problem>>()?;
    let candidates = TestCandidates::new(lists).map_err(|refusal| {
        Problem::new(
            &entry.id,
            format!("the test solver refuses the candidates: {refusal:?}"),
        )
    })?;
    match solver.candidates_refused(Some(&candidates)) {
        Some(why) => Err(Problem::new(&entry.id, why)),
        None => Ok(Some(candidates)),
    }
}

/// The value the test solver tries for `candidate`, or why it cannot be
/// tried.
fn tried_value(candidate: &ExpectedValue) -> Result<Value, String> {
    match candidate {
        ExpectedValue::Bool(value) => Ok(Value::Bool(*value)),
        ExpectedValue::Number {
            magnitude,
            unit: Some(unit),
        } => in_si(unit)
            .map(|(factor, dimension)| Value::Scalar {
                si_value: magnitude * factor,
                dimension,
            })
            .ok_or_else(|| format!("names the unit `{unit}`, which the unit table lacks")),
        ExpectedValue::Number {
            magnitude,
            unit: None,
        } => Ok(integral(*magnitude).map_or(Value::Real(*magnitude), Value::Int)),
        ExpectedValue::Text(text) => Err(format!(
            "is the text `\"{text}\"`, which the test solver cannot try"
        )),
        other => Err(format!("is {other:?}, which the test solver cannot try")),
    }
}

/// `magnitude` as an integer, where it is one.
fn integral(magnitude: f64) -> Option<i64> {
    let in_range = (i64::MIN as f64..=i64::MAX as f64).contains(&magnitude);
    (magnitude.fract() == 0.0 && in_range).then_some(magnitude as i64)
}

#[cfg(test)]
mod tests {
    use reify_core::DimensionVector;
    use reify_ir::Value;

    use reify_eval_solve::ReferenceCandidates;

    use super::{Candidates, Solver, entry_candidates, tried_value};
    use crate::expected_value::parse;
    use crate::needs::Need;
    use crate::ordered_answers::{candidates, mm};
    use crate::scenario_builders::path;
    use crate::seeded::seeded;

    fn needs(words: &[&str]) -> Vec<Need> {
        words
            .iter()
            .map(|word| {
                Need::try_from((*word).to_owned())
                    .unwrap_or_else(|error| panic!("`{word}` is a word: {error}"))
            })
            .collect()
    }

    /// An entry needing a word of solve-on-the-core loads on the solve
    /// crate's kinds (PRD 12.5); every other on the test solver.
    #[test]
    fn an_entry_needing_a_word_of_the_solve_plan_loads_on_the_solve_crate() {
        for (words, solver) in [
            (&["unknown", "groups"][..], Solver::SolveCrate),
            (&["unknown", "solve-forced"][..], Solver::TestSolver),
            (&["counts", "reference"][..], Solver::SolveCrate),
            (&["unknown"][..], Solver::TestSolver),
        ] {
            assert_eq!(Solver::for_needs(&needs(words)), solver, "{words:?}");
        }
    }

    /// An entry needing a word of solve-on-the-core gives its candidates
    /// to the reference (leaf ε₂, #11840), as `ReferenceCandidates` built
    /// from the same lists; the test solver still takes them as its own.
    #[test]
    fn the_solve_crate_takes_candidates_for_the_reference() {
        let entry = seeded(
            "seeded-listed-for-either-solver",
            r#"tests = "seeded"
rule = "seeded"
provenance = "PRD 12.1 rule 10"
needs = ["unknown", "reference"]
answer_basis = "seeded"

[[candidates.unknown]]
path = "Asm.x"
values = ["3 mm", "4 mm"]

[[candidates.unknown]]
path = "Asm.n"
values = ["2"]
"#,
            "structure def Asm { let x : Length = auto   let n : Int = auto }\n",
        );
        let lists = [("Asm.x", vec![mm(3.0), mm(4.0)]), ("Asm.n", vec![Value::Int(2)])];
        let reference = ReferenceCandidates::new(
            lists
                .iter()
                .map(|(at, values)| (path(at), values.clone())),
        )
        .unwrap_or_else(|refused| panic!("the lists are taken: {refused:?}"));
        let given = |solver: Solver| {
            entry_candidates(&entry, solver)
                .unwrap_or_else(|problem| panic!("{solver:?} takes the candidates: {problem}"))
        };
        assert_eq!(
            given(Solver::SolveCrate),
            Some(Candidates::Reference(reference))
        );
        assert_eq!(
            given(Solver::TestSolver),
            Some(Candidates::Test(candidates(&[
                ("Asm.x", &[mm(3.0), mm(4.0)]),
                ("Asm.n", &[Value::Int(2)]),
            ])))
        );
    }

    fn tried(text: &str) -> Result<Value, String> {
        tried_value(&parse(text).unwrap_or_else(|error| panic!("`{text}` parses: {error}")))
    }

    #[test]
    fn a_candidate_is_tried_as_the_value_the_evaluator_gives() {
        assert_eq!(
            tried("20mm"),
            Ok(Value::Scalar {
                si_value: 0.02,
                dimension: DimensionVector::LENGTH,
            })
        );
        assert_eq!(tried("3"), Ok(Value::Int(3)));
        assert_eq!(tried("2.5"), Ok(Value::Real(2.5)));
        assert_eq!(tried("true"), Ok(Value::Bool(true)));
    }

    #[test]
    fn a_candidate_that_cannot_be_tried_says_why() {
        assert!(tried("undefined").is_err());
        assert!(tried("[1, 2]").is_err());
        assert!(tried("3 zorks").is_err());
    }

    #[test]
    fn a_text_candidate_cannot_be_tried_and_says_why() {
        match tried("\"acme\"") {
            Ok(value) => panic!("a text candidate must not be tried, yet it read as {value:?}"),
            Err(why) => assert!(
                why.contains("`\"acme\"`") && why.contains("text"),
                "the refusal must name the text and say it is one: {why}"
            ),
        }
    }
}
