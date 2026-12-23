//! Every entry, and every runner scenario that gives candidates, is loaded
//! on a host whose core evaluates the solve crate's kinds
//! (docs/prds/solve-on-the-core.md 12.5), in the core's debug mode, its
//! table of member kinds naming the solve crate's solve at `solves`
//! ([`host_and_kinds`]). The reference (leaf ε₂, #11840) tries the entry's
//! `[candidates]`, given as a snapshot input (`ReferenceCandidates`), and
//! an entry with no list loads with none. Its `[settings]` solve settings,
//! with a row's own over them where the row sets some, are given as the
//! settings table's inputs (`SettingInputs`, leaf ι #11845). What an entry
//! gives the solve is one value, [`Solving`], so every flow loading an
//! entry gives it the same, through [`load`]. Nothing is loaded on another
//! solver: leaf ε₃ (#11841) deleted the test solver of decision D8, on
//! which an entry needing no word of the solve plan used to load.
//!
//! A candidate is written in the catalogue's notation and tried as the
//! evaluator's value: a number with a unit as its SI scalar, through the
//! unit table value_match.rs compares with; a unitless integral number as
//! an integer, any other unitless number as a real; a bool as a bool.
//! Nothing else can be tried, a text included, and an entry giving it is a
//! problem.

use reify_core::DefinitionName;
use reify_eval_instances::{Host, Loaded, MemberKinds, Registration, Settings, SnapshotInputs};
use reify_eval_solve::{ReferenceCandidates, SettingInputs};
use reify_eval_source::DefinitionList;
use reify_ir::Value;

use crate::corpus_tree::{LoadedEntry, Problem};
use crate::expected_value::ExpectedValue;
use crate::geometry_host::with_kernel;
use crate::solve_settings::SolveSettings;
use crate::value_match::in_si;

/// The id text of the solve crate's solve kind, whose body runs are a
/// solve's own.
pub const SOLVE_KIND: &str = reify_eval_solve::kind_ids::SOLVE.0;

/// A fresh host whose core evaluates the solve crate's kinds and the
/// kernel kinds of the geometry host, in the core's debug mode. Every host
/// the runner builds for a solve is this one.
pub fn solve_host() -> Host {
    Host::debugging_with(filled().0)
}

/// The table of member kinds this crate builds, with the solve crate's
/// solve at `solves` and the geometry host's kernel slot. Every table the
/// runner builds for a solve is this one.
pub fn solve_kinds() -> MemberKinds {
    filled().1
}

/// The registration and the table, each with the solve crate's kinds, as
/// the geometry host fills them (geometry_host.rs).
fn filled() -> (Registration, MemberKinds) {
    with_kernel(
        reify_eval_solve::kinds(Registration::new()),
        reify_eval_solve::with_solves(MemberKinds::built()),
    )
}

/// A fresh [`solve_host`] and the [`solve_kinds`] table, as a corpus flow
/// loads every entry.
pub fn host_and_kinds() -> (Host, MemberKinds) {
    (solve_host(), solve_kinds())
}

/// The program of `definitions` loaded on `host`, given what `solving`
/// gives the solve: the reference's candidates, where there are any, and
/// the settings, each a snapshot input.
pub fn load(
    host: &mut Host,
    definitions: &DefinitionList,
    member_kinds: &MemberKinds,
    roots: &[DefinitionName],
    settings: &Settings,
    solving: &Solving,
) -> Loaded {
    let beside = solving
        .candidates
        .as_ref()
        .map_or_else(SnapshotInputs::new, ReferenceCandidates::snapshot_inputs);
    host.load_with_inputs(
        definitions,
        member_kinds,
        roots,
        settings,
        &solving.settings.snapshot_inputs(beside),
    )
}

/// What an entry gives the solve: the candidates the reference tries, and
/// the settings, as written and as the table's inputs. A runner scenario
/// that builds its own lists gives them alone ([`Solving::listing`]).
#[derive(Debug, Clone, Default)]
pub struct Solving {
    candidates: Option<ReferenceCandidates>,
    written: SolveSettings,
    settings: SettingInputs,
}

impl Solving {
    /// What `entry` gives the solve, from its `[candidates]` and its
    /// `[settings]`; or the problem, naming the entry, that keeps it from
    /// being given.
    pub fn of_entry(entry: &LoadedEntry) -> Result<Solving, Problem> {
        let written = entry
            .record
            .settings
            .as_ref()
            .map(|settings| settings.solve.clone())
            .unwrap_or_default();
        let settings = written
            .inputs()
            .map_err(|refused| Problem::new(&entry.id, refused))?;
        Ok(Solving {
            candidates: entry_candidates(entry)?,
            written,
            settings,
        })
    }

    /// The candidates the reference tries, none where there are none.
    pub fn candidates(&self) -> Option<&ReferenceCandidates> {
        self.candidates.as_ref()
    }

    /// The candidates `candidates`, and no setting.
    pub fn listing(candidates: ReferenceCandidates) -> Solving {
        Solving {
            candidates: Some(candidates),
            ..Solving::default()
        }
    }

    /// The candidates `candidates`, where there are any, and no setting.
    pub fn listing_any(candidates: Option<&ReferenceCandidates>) -> Solving {
        candidates
            .cloned()
            .map_or_else(Solving::default, Solving::listing)
    }

    /// These candidates, under these settings with each of `row`'s in
    /// place of its own; or why `row`'s cannot be given.
    pub fn under(&self, row: &SolveSettings) -> Result<Solving, String> {
        let written = self.written.overlaid(row);
        let settings = written.inputs()?;
        Ok(Solving {
            candidates: self.candidates.clone(),
            written,
            settings,
        })
    }
}

/// The candidates `entry` gives the reference, none where it gives none;
/// or the problem, naming the entry, that keeps them from being tried.
fn entry_candidates(entry: &LoadedEntry) -> Result<Option<ReferenceCandidates>, Problem> {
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
    ReferenceCandidates::new(lists)
        .map(Some)
        .map_err(|refused| {
            Problem::new(
                &entry.id,
                format!("the reference refuses the candidates: {refused:?}"),
            )
        })
}

/// The value the reference tries for `candidate`, or why it cannot be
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
            "is the text `\"{text}\"`, which the reference cannot try"
        )),
        other => Err(format!("is {other:?}, which the reference cannot try")),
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

    use reify_eval_solve::{ReferenceCandidates, Setting, SettingValue};

    use super::{Solving, tried_value};
    use crate::expected_value::parse;
    use crate::ordered_answers::mm;
    use crate::scenario_builders::path;
    use crate::seeded::seeded;

    /// An entry gives its candidates to the reference (leaf ε₂, #11840), as
    /// `ReferenceCandidates` built from the same lists, and its settings to
    /// the solve as the table's inputs (leaf ι, #11845).
    #[test]
    fn an_entry_gives_the_solve_its_candidates_and_its_settings() {
        let entry = seeded(
            "seeded-listed-for-the-reference",
            r#"tests = "seeded"
rule = "seeded"
provenance = "PRD 12.1 rule 10"
needs = ["unknown", "reference", "settings"]
answer_basis = "seeded"

[settings]
discrete_combinations = 5

[[candidates.unknown]]
path = "Asm.x"
values = ["3 mm", "4 mm"]

[[candidates.unknown]]
path = "Asm.n"
values = ["2", "5"]

[[expect]]
path = "Asm.x"
decision = { word = "decided" }
"#,
            "structure def Asm { let x : Length = auto   let n : Int = auto }\n",
        );
        let lists = [
            ("Asm.x", vec![mm(3.0), mm(4.0)]),
            ("Asm.n", vec![Value::Int(2), Value::Int(5)]),
        ];
        let reference =
            ReferenceCandidates::new(lists.iter().map(|(at, values)| (path(at), values.clone())))
                .unwrap_or_else(|refused| panic!("the lists are taken: {refused:?}"));
        let given = Solving::of_entry(&entry)
            .unwrap_or_else(|problem| panic!("the solve takes the entry's inputs: {problem}"));
        assert_eq!(given.candidates, Some(reference));
        assert_eq!(
            given.settings.value(Setting::DiscreteCombinations),
            Some(SettingValue::Count(5))
        );
        assert_eq!(given.settings.value(Setting::IntegerDomainValues), None);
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
