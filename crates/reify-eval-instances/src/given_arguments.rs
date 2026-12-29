//! The arguments an instance's declarer gave it (PRD 5.4): written in its
//! declarer's text, a sub's or a keyed entry's, or, for an instance made by
//! an expression, the values it was made with (design 15.1, rule B). A root
//! is given none. The verdict on the instance's arguments is given each
//! parameter they give an argument, with the braces guard it is written
//! under, which only a written argument has, and, for one written by path,
//! the subs the path passes through below the instance.
//!
//! An instance opened from a structure value is given the values the value
//! carries by path ([`crate::made_arguments`], introduced by #13178) as one
//! its declarer writes is given the lines of path arguments: whoever asks
//! what a sub is handed, which arguments further in are replaced, or which
//! paths are handed in, asks it here, for both forms. The two differ in what
//! is handed on: a line keeps its writer's text and its bindings to it, a
//! value is a constant.

use reify_core::PathName;
use reify_eval_source::{HandedIn, HandedPath};

use crate::declarations::Given;
use crate::handed_arguments::{HandedLine, LineFrom};
use crate::made_arguments::{MadeArguments, ValuesByPath};
use crate::written_arguments::{WrittenArgument, WrittenArguments};

#[derive(Debug, Clone, Copy)]
pub(crate) enum GivenArguments<'a> {
    Written(&'a WrittenArguments),
    Made(&'a MadeArguments),
}

/// What an instance hands a sub of its own by path: the lines of written
/// arguments, outermost first, each with where its bindings come from
/// ([`crate::handed_arguments::handed_to`]), and the values.
#[derive(Debug, Default)]
pub(crate) struct HandedToSub {
    pub(crate) lines: Vec<(HandedLine, LineFrom)>,
    pub(crate) values: ValuesByPath,
}

impl<'a> GivenArguments<'a> {
    /// The arguments of an instance bound `written` and `made`; none where
    /// it is bound neither.
    ///
    /// # Panics
    ///
    /// Where it is bound both: a declaration gives an instance one or the
    /// other.
    pub(crate) fn of(
        written: Option<&'a WrittenArguments>,
        made: Option<&'a MadeArguments>,
    ) -> Option<Self> {
        match (written, made) {
            (Some(written), None) => Some(GivenArguments::Written(written)),
            (None, Some(made)) => Some(GivenArguments::Made(made)),
            (None, None) => None,
            (Some(written), Some(made)) => panic!(
                "an instance is given written arguments or made with arguments, never both: \
                 {written:?} and {made:?}"
            ),
        }
    }

    /// What the instance hands its sub `sub` by path.
    pub(crate) fn handed_to(self, sub: &PathName) -> HandedToSub {
        match self {
            GivenArguments::Written(written) => HandedToSub {
                lines: written.handed_to(sub),
                values: written.values_to(sub),
            },
            GivenArguments::Made(made) => HandedToSub {
                lines: Vec::new(),
                values: made.by_path().through(sub),
            },
        }
    }

    /// For each writer of `parameter` below the subs `below` (by name where
    /// `below` is empty) of the sub `sub` of the instance from further out
    /// than `sub`'s declarer, outermost first, whether it is guarded.
    pub(crate) fn handed_guards(
        self,
        sub: &PathName,
        below: &[PathName],
        parameter: &PathName,
    ) -> Vec<bool> {
        match self {
            GivenArguments::Written(written) => written.handed_guards(sub, below, parameter),
            GivenArguments::Made(made) => made
                .by_path()
                .reaches(sub, below, parameter)
                .then_some(false)
                .into_iter()
                .collect(),
        }
    }

    /// Each path handed into the instance that continues below it, once, in
    /// the order its problem lists them.
    pub(crate) fn handed_paths(self) -> Vec<HandedPath> {
        match self {
            GivenArguments::Written(written) => written.handed_paths(),
            GivenArguments::Made(made) => made.by_path().paths(),
        }
    }

    /// The paths of [`GivenArguments::handed_paths`], each with whether an
    /// argument written for it is under a guard, as a value never is: which
    /// of the records of a table the instance reads
    /// (`MemberTable::affects_by_handed`).
    pub(crate) fn handed_in(self) -> HandedIn {
        match self {
            GivenArguments::Written(written) => written.handed_in(),
            GivenArguments::Made(made) => {
                HandedIn::of(made.by_path().paths().into_iter().map(|path| (path, false)))
            }
        }
    }

    /// Each parameter given an argument, in the order given.
    pub(crate) fn parameters(self) -> Vec<PathName> {
        match self {
            GivenArguments::Written(written) => written.parameters(),
            GivenArguments::Made(made) => made.parameters().cloned().collect(),
        }
    }

    /// The arguments its declarer wrote; none for one made with.
    pub(crate) fn written(self) -> Option<&'a WrittenArguments> {
        match self {
            GivenArguments::Written(written) => Some(written),
            GivenArguments::Made(_) => None,
        }
    }

    /// Each parameter its declarer gave an argument, with that argument's
    /// braces guard, and whether the instance's table declares it, as
    /// `declared` says; then each argument its declarer wrote by path, with
    /// the subs it passes through and its own braces guard, declared since
    /// the second output checked the name it ends at (leaf ψ₃ #12085). A
    /// line or a value handed down by path is judged where it is given,
    /// never here. The values an opened instance is given by path are given
    /// so, under no guard.
    pub(crate) fn given(self, declared: impl Fn(&PathName) -> bool) -> Vec<Given> {
        match self {
            GivenArguments::Written(arguments) => {
                let by_name = arguments
                    .own_parameters()
                    .into_iter()
                    .map(|parameter| Given {
                        argument_guard: match arguments.own_for_parameter(&parameter) {
                            Some(WrittenArgument::Guarded { guard, .. }) => Some(guard.index),
                            _ => None,
                        },
                        declared: declared(&parameter),
                        through: Vec::new(),
                        parameter,
                    });
                let by_path = arguments.paths().iter().map(|path| Given {
                    parameter: path.argument.parameter.clone(),
                    argument_guard: path
                        .argument
                        .guard
                        .filter(|guard| guard.unit.is_some())
                        .map(|guard| guard.index),
                    declared: true,
                    through: path.through.clone(),
                });
                by_name.chain(by_path).collect()
            }
            GivenArguments::Made(made) => {
                let by_name = made.parameters().map(|parameter| Given {
                    through: Vec::new(),
                    argument_guard: None,
                    declared: declared(parameter),
                    parameter: parameter.clone(),
                });
                let by_path = made.by_path().paths().into_iter().map(|path| Given {
                    parameter: path.parameter().clone(),
                    argument_guard: None,
                    declared: true,
                    through: path.through().to_vec(),
                });
                by_name.chain(by_path).collect()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use reify_core::PathName;
    use reify_eval_source::DefinitionList;

    use super::GivenArguments;
    use crate::affect::Input;
    use crate::argument_unknowns;
    use crate::declarations::{self, CellSource, Given, UnitPlace};
    use crate::failure::{InstanceFailure, Unbuilt};
    use crate::handed_cells;
    use crate::made_arguments::MadeArgument;
    use crate::member_evaluation::{Evaluation, Scope, declared_members};
    use crate::member_kinds::MemberKinds;
    use crate::problem::Problem;
    use crate::step_map;
    use crate::subject_bindings::SubjectNames;
    use crate::table_site::TableSite;
    use crate::test_support::{
        compiled, handed_path, in_entry, length, opened_with, problem_in, written_by,
    };
    use crate::written_arguments::WrittenArguments;

    /// `Mid` writes its leaf's `t`, `MidG` under a guard, and `Out` claims it
    /// by path; `Given` writes an unguarded line for `Mid`'s leaf.
    const SOURCE: &str = "structure def Leaf { param t : Length = auto }\n\
                          structure def Mid { sub leaf : Leaf { t = 2mm } }\n\
                          structure def MidG { param on : Bool = true  sub leaf : Leaf { t = 2mm \
                          where self.on } }\n\
                          structure def Out { sub mid : Mid { leaf.t = auto } }\n\
                          structure def Given { sub m : Mid { leaf.t = 5mm } }\n";

    fn name(text: &str) -> PathName {
        PathName::new(text).expect("an identifier")
    }

    /// How the member `member` of `definition` is evaluated in an instance
    /// given `given`.
    fn evaluated(
        definitions: &DefinitionList,
        definition: &str,
        given: GivenArguments<'_>,
        member: &str,
    ) -> Evaluation {
        let at = in_entry(definition);
        let table = &definitions
            .get(&at)
            .unwrap_or_else(|| panic!("defines {definition}"))
            .members;
        let scope = Scope {
            site: TableSite::Definition(&at),
            arguments: Some(given),
        };
        declared_members(table, &MemberKinds::built(), &scope)
            .iter()
            .find(|declared| *declared.name() == name(member))
            .unwrap_or_else(|| panic!("{definition} declares {member}"))
            .evaluated_by()
            .clone()
    }

    /// The arguments the sub `sub` of an instance of `definition` given
    /// `given` is declared with.
    fn declared_with(
        definitions: &DefinitionList,
        definition: &str,
        given: GivenArguments<'_>,
        sub: &str,
    ) -> WrittenArguments {
        let Evaluation::Kind { subs, .. } = evaluated(definitions, definition, given, sub) else {
            panic!("`{sub}` is a sub");
        };
        let [sub] = subs.as_slice() else {
            panic!("`{sub}` is declared once: {subs:#?}");
        };
        sub.arguments.clone()
    }

    /// The cell of a parameter `t` held as the constant 5 mm.
    fn five_millimetres() -> CellSource {
        CellSource::Made(MadeArgument {
            parameter: name("t"),
            value: length(5.0),
            undefined: None,
        })
    }

    #[test]
    fn a_value_given_by_path_is_its_parameter_s_over_what_is_written_further_in() {
        let definitions = compiled(SOURCE);
        let given = opened_with(&[("leaf.t", length(5.0))]);
        let leaf = declared_with(&definitions, "Mid", GivenArguments::Made(&given), "leaf");
        assert_eq!(
            evaluated(&definitions, "Leaf", GivenArguments::Written(&leaf), "t"),
            Evaluation::Cell(five_millimetres()),
            "over `Mid`'s own `t = 2mm`"
        );
    }

    #[test]
    fn a_value_given_by_path_passes_through_each_sub_over_a_claim_further_in() {
        let definitions = compiled(SOURCE);
        let given = opened_with(&[("mid.leaf.t", length(5.0))]);
        let given = GivenArguments::Made(&given);
        let out = in_entry("Out");
        let table = &definitions.get(&out).expect("defines Out").members;
        assert_eq!(
            argument_unknowns::of_table(table, TableSite::Definition(&out), Some(given)),
            vec![],
            "`Out`'s claim is replaced"
        );
        let mid = declared_with(&definitions, "Out", given, "mid");
        let mid = GivenArguments::Written(&mid);
        assert_eq!(mid.handed_paths(), [handed_path("leaf.t")]);
        let leaf = declared_with(&definitions, "Mid", mid, "leaf");
        assert_eq!(
            evaluated(&definitions, "Leaf", GivenArguments::Written(&leaf), "t"),
            Evaluation::Cell(five_millimetres()),
            "over the claim and `Mid`'s own `t = 2mm`"
        );
    }

    /// The holding rule: of several writers, any guarded, none is chosen.
    #[test]
    fn over_a_guarded_argument_further_in_a_value_given_by_path_is_not_built() {
        let definitions = compiled(SOURCE);
        let given = opened_with(&[("leaf.t", length(5.0))]);
        let leaf = declared_with(&definitions, "MidG", GivenArguments::Made(&given), "leaf");
        assert_eq!(
            evaluated(&definitions, "Leaf", GivenArguments::Written(&leaf), "t"),
            Evaluation::Failure(InstanceFailure::NotBuilt(Unbuilt::SeveralGuardedArguments))
        );
    }

    #[test]
    fn each_value_handed_on_has_a_cell_of_it() {
        let definitions = compiled(SOURCE);
        let given = opened_with(&[("mid.leaf.t", length(5.0))]);
        let given = GivenArguments::Made(&given);
        let mid = declared_with(&definitions, "Out", given, "mid");
        for (given, path) in [
            (given, "mid.leaf.t"),
            (GivenArguments::Written(&mid), "leaf.t"),
        ] {
            let path = handed_path(path);
            let cells = handed_cells::declared(Some(given));
            let step = step_map::handed(&path);
            let steps: Vec<_> = handed_cells::steps(&cells).collect();
            assert_eq!(steps, std::slice::from_ref(&step));
            let place = UnitPlace {
                at_root: false,
                step: &step,
                subjects: SubjectNames::NONE,
                by_an_instance: true,
            };
            assert_eq!(
                handed_cells::declaration(&cells, &path, &place),
                Some(declarations::cell(&five_millimetres(), &place)),
                "{path:?}"
            );
        }
    }

    #[test]
    fn a_problem_lists_a_value_given_by_path_as_an_input_and_no_unknown() {
        let definitions = compiled(SOURCE);
        let inputs = |problem: &Problem| -> Vec<Input> {
            let inputs = &problem.relation.inputs;
            inputs.iter().map(|given| given.input.clone()).collect()
        };
        let given = opened_with(&[("mid.leaf.t", length(5.0))]);
        let given = GivenArguments::Made(&given);
        let out = problem_in(&definitions, "Out", Some(given), None);
        assert_eq!(out.unknowns, [], "the replaced claim is none");
        assert_eq!(inputs(&out), [Input::Handed(handed_path("mid.leaf.t"))]);

        let mid = declared_with(&definitions, "Out", given, "mid");
        let leaf = declared_with(&definitions, "Mid", GivenArguments::Written(&mid), "leaf");
        let leaf = GivenArguments::Written(&leaf);
        let leaf = problem_in(&definitions, "Leaf", Some(leaf), None);
        assert_eq!(leaf.unknowns, [], "`t` is given");
        assert_eq!(inputs(&leaf), [Input::Parameter(name("t"))]);
    }

    #[test]
    fn a_value_given_by_path_is_given_with_the_subs_it_passes_through() {
        let given = opened_with(&[("mid.leaf.t", length(5.0))]);
        assert_eq!(
            GivenArguments::Made(&given).given(|_| false),
            [Given {
                parameter: name("t"),
                argument_guard: None,
                declared: true,
                through: vec![name("mid"), name("leaf")],
            }],
            "the name a path ends at is one the second output checked"
        );
    }

    #[test]
    fn a_value_given_by_path_is_handed_in_as_an_unguarded_line_is() {
        let (line, _) = written_by(&compiled(SOURCE), "Given", "m");
        let value = opened_with(&[("leaf.t", length(5.0))]);
        assert_eq!(
            GivenArguments::Made(&value).handed_in(),
            GivenArguments::Written(&line).handed_in()
        );
        assert!(!GivenArguments::Made(&value).handed_in().is_empty());
    }
}
