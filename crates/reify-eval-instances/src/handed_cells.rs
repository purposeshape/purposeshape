//! The values handed into an instance by path that continue below it
//! (docs/prds/solve-on-the-core.md leaf ψ₄, introduced by #12087): one cell
//! at `/handed[leaf.t]` ([`step_map::handed`]) per path handed on through
//! the instance ([`GivenArguments::handed_paths`]), its declarer's own
//! and those of the lines it is handed ([`crate::handed_arguments`]). A
//! value given by path to an instance opened from a structure value, or
//! handed down from one ([`crate::made_arguments`]), has a cell alike, which
//! answers that constant: it reads no argument's names and stands under no
//! guard.
//!
//! The cell is the value given: it evaluates the argument that holds for
//! the path ([`crate::member_evaluation::handed_evaluation`]), its names
//! read where its braces' rule reads them, as the parameter the path ends at
//! does. That parameter's own cell is there only where every sub on the path
//! is, which an unknown of the instance can decide, so a solve that read it
//! before its first trial would wait on itself; it reads this one instead
//! ([`crate::before_trial::given_to`]), and nests inside the trial of an
//! outer solve the value reads (contract section 6, "A view inside a
//! view").
//!
//! A shape is answered in this instance's own frame (geometry-on-the-core
//! 5.5, Q22; introduced by #13204): re-expressed, as the parameter's is
//! ([`crate::handed_down`]), by the placements on its way down to this
//! instance, and by no other. So a read of the cell takes in the placements
//! further out, which an outer trial may decide, as a read of a shape given
//! by name does; and it never waits on the `at` of a sub below, which this
//! instance's own unknowns may decide. The parameter it goes on to is
//! re-expressed by those too. A value given by path to an instance opened
//! from a structure value, or handed down from one, is the exception: it is
//! answered as the value carries it, re-expressed by nothing here, so a
//! shape among them is in the frame of the leaf it is for, not in this
//! instance's.
//!
//! The cell is undefined as given no value ([`Cause::NoValueGiven`]) exactly
//! where its argument is under a braces guard that is false: an argument
//! with no value is undefined of its own cause. So its instance read as a
//! value reads the cell of a guarded argument to learn that nothing is given
//! there: whatever the parameter's own cell answers then, a failure
//! included, it does not say so ([`crate::as_value`], introduced by #13178).
//!
//! [`Cause::NoValueGiven`]: crate::cause::Cause::NoValueGiven
//!
//! The cell of a plain value is there whatever the subs on the path are. A
//! claim's is not: it reads its writer's unknown at `/auto[site]`, as the
//! parameter does, and that unknown is there only where every sub on the
//! path is ([`crate::unknown`]). So a solve that decides whether one is
//! there waits on itself where it reads the claim: it reads one only where
//! something it uses can (`OwnProblem::inputs_given_to`), and then what it
//! is given depends on its own answer, a cycle.
//!
//! The cell decides nothing and is no unknown. The parameter reads the
//! argument itself, never this cell; the instance's summary does not read
//! it, and no typed step names it.

use reify_eval_core::{Declaration, Step};
use reify_eval_source::HandedPath;

use crate::declarations::{CellSource, HandedOn, UnitPlace};
use crate::given_arguments::GivenArguments;
use crate::kernel_slot::KernelChildren;
use crate::member_evaluation::{Evaluation, handed_evaluation};
use crate::step_map;

/// The cell of the value handed by `path`, and how it is evaluated.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct DeclaredHandedValue {
    path: HandedPath,
    evaluated_by: Evaluation,
}

/// The cell of each value handed by path through an instance given
/// `arguments`, one per path, in the order its problem lists them, the
/// kernel children of a shape's of the kinds `kernel` names; none for an
/// instance given nothing.
pub(crate) fn declared(
    arguments: Option<GivenArguments<'_>>,
    kernel: KernelChildren,
) -> Vec<DeclaredHandedValue> {
    let Some(arguments) = arguments else {
        return Vec::new();
    };
    arguments
        .handed_paths()
        .into_iter()
        .map(|path| DeclaredHandedValue {
            evaluated_by: handed_evaluation(&path, arguments, kernel),
            path,
        })
        .collect()
}

/// Each of `values`, in order, as its instance's value reads it
/// ([`crate::as_value`]).
pub(crate) fn handed_on(values: &[DeclaredHandedValue]) -> impl Iterator<Item = HandedOn> + '_ {
    values.iter().map(|value| HandedOn {
        path: value.path.clone(),
        guarded: matches!(
            value.evaluated_by.source(),
            Some(CellSource::GuardedBraces { .. })
        ),
    })
}

/// The step of each of `values`, in order.
pub(crate) fn steps(values: &[DeclaredHandedValue]) -> impl Iterator<Item = Step> + '_ {
    paths(values).map(step_map::handed)
}

/// The path of each of `values`, in order.
pub(crate) fn paths(values: &[DeclaredHandedValue]) -> impl Iterator<Item = &HandedPath> {
    values.iter().map(|value| &value.path)
}

/// The cell of the value handed by `path` among `values`, at `place`, under
/// no guard but its argument's own.
pub(crate) fn declaration(
    values: &[DeclaredHandedValue],
    path: &HandedPath,
    place: &UnitPlace<'_>,
) -> Option<Declaration> {
    let value = values.iter().find(|value| value.path == *path)?;
    Some(value.evaluated_by.declaration(place))
}

#[cfg(test)]
mod tests {
    use reify_core::{AutoAnchor, AutoSite, AutoSiteSegment, PathName};
    use reify_eval_source::HandedPath;

    use super::{DeclaredHandedValue, declared, handed_on};
    use crate::declarations::{CellSource, GuardedArgument, GuardedDefault};
    use crate::given_arguments::GivenArguments;
    use crate::handed_placements::HandedPlacement;
    use crate::member_evaluation::Evaluation;
    use crate::member_kinds::MemberKinds;
    use crate::test_support::{compiled, declared_with, written_by};
    use crate::written_arguments::{WrittenArguments, WrittenFor};

    /// `TopD` hands `Mid` a length, a claim and a guarded length by path,
    /// and a length by name; `Root` hands `TopD` one of those again.
    const SOURCE: &str = "structure def Leaf { param t : Length = 1mm  param u : Length = 1mm  \
                          param v : Length = 1mm }\n\
                          structure def Mid { param on : Bool = true  sub leaf : Leaf }\n\
                          structure def TopD { sub m : Mid { on = false  leaf.t = 4mm  leaf.u = \
                          auto  leaf.v = 5mm where on } }\n\
                          structure def Root { sub top : TopD { m.leaf.t = 7mm } }\n";

    fn name(text: &str) -> PathName {
        PathName::new(text).expect("an identifier")
    }

    fn handed_path(through: &[&str], parameter: &str) -> HandedPath {
        HandedPath::new(
            through.iter().map(|hop| name(hop)).collect(),
            name(parameter),
        )
        .expect("a handed path passes through a sub")
    }

    /// The cell of each value handed by path through an instance given
    /// `arguments`.
    fn values(arguments: &WrittenArguments) -> Vec<DeclaredHandedValue> {
        let kernel = MemberKinds::built().kernel().member_children();
        declared(Some(GivenArguments::Written(arguments)), kernel)
    }

    /// Each path whose value has a cell, with how it is evaluated, for an
    /// instance given `arguments`.
    fn evaluated(arguments: &WrittenArguments) -> Vec<(HandedPath, Evaluation)> {
        values(arguments)
            .into_iter()
            .map(|DeclaredHandedValue { path, evaluated_by }| (path, evaluated_by))
            .collect()
    }

    #[test]
    fn each_path_handed_on_is_the_value_its_declarer_wrote() {
        let (arguments, _) = written_by(&compiled(SOURCE), "TopD", "m");
        let evaluated = evaluated(&arguments);
        let paths: Vec<&HandedPath> = evaluated.iter().map(|(path, _)| path).collect();
        assert_eq!(
            paths,
            [
                &handed_path(&["leaf"], "t"),
                &handed_path(&["leaf"], "u"),
                &handed_path(&["leaf"], "v")
            ],
            "`on`, written by name, is an argument of the instance itself"
        );
        assert!(
            matches!(&evaluated[0].1, Evaluation::Cell(CellSource::Braces { .. })),
            "a length by path is a braces assignment: {:?}",
            evaluated[0].1
        );
        let claim = AutoSite::new(
            AutoAnchor::Member {
                name: name("m"),
                key: None,
            },
            vec![
                AutoSiteSegment::Argument(name("leaf")),
                AutoSiteSegment::Argument(name("u")),
            ],
        )
        .expect("argument segments are a whole site");
        assert_eq!(
            evaluated[1].1,
            Evaluation::Cell(CellSource::WritersUnknown { site: claim }),
            "a claim's reads its writer's unknown"
        );
        let Evaluation::Cell(CellSource::GuardedBraces {
            argument: GuardedArgument::Unit(_),
            guard: 0,
            defaults,
        }) = &evaluated[2].1
        else {
            panic!("`where on` is a braces guard: {:?}", evaluated[2].1);
        };
        assert_eq!(
            defaults,
            &[GuardedDefault::Nothing],
            "while its guard is false nothing is given"
        );
    }

    #[test]
    fn a_value_is_handed_on_under_a_guard_where_its_argument_is() {
        let (arguments, _) = written_by(&compiled(SOURCE), "TopD", "m");
        let values = values(&arguments);
        let guarded: Vec<(String, bool)> = handed_on(&values)
            .map(|handed| (handed.path.text(), handed.guarded))
            .collect();
        assert_eq!(
            guarded,
            [("leaf.t", false), ("leaf.u", false), ("leaf.v", true)]
                .map(|(path, guarded)| (path.to_owned(), guarded))
        );
    }

    #[test]
    fn a_line_from_further_out_holds_over_the_declarer_s_own() {
        let definitions = compiled(SOURCE);
        let (top, _) = written_by(&definitions, "Root", "top");
        let paths: Vec<HandedPath> = evaluated(&top).into_iter().map(|(path, _)| path).collect();
        assert_eq!(paths, [handed_path(&["m", "leaf"], "t")]);

        let (own, _) = written_by(&definitions, "TopD", "m");
        let lines = top
            .handed_to(&name("m"))
            .into_iter()
            .map(|(line, _)| line)
            .collect();
        let through = evaluated(&own.handed(lines));
        assert_eq!(through.len(), 3, "each path once: {through:?}");
        assert_eq!(through[0].0, handed_path(&["leaf"], "t"));
        assert!(
            matches!(
                &through[0].1,
                Evaluation::Cell(CellSource::Handed { line: 0, .. })
            ),
            "`Root`'s line for `leaf.t` holds over `TopD`'s own: {:?}",
            through[0].1
        );
    }

    #[test]
    fn an_instance_given_only_arguments_by_name_declares_none() {
        let arguments = WrittenArguments::new(
            crate::test_support::in_entry("Mid"),
            WrittenFor::member(name("leaf"), None),
            Vec::new(),
            Vec::new(),
        );
        assert_eq!(values(&arguments), vec![]);
        let kernel = MemberKinds::built().kernel().member_children();
        assert_eq!(declared(None, kernel), vec![], "a root is given nothing");
    }

    /// `TopS` hands `MidS`, which writes its leaf with `at`, a shape, one
    /// under a guard and a length by path: `m` written with `at`, `n` with
    /// none.
    const SHAPES: &str = "structure def LeafS { param b : Solid = box(1mm, 1mm, 1mm)  param c : \
                          Solid = box(1mm, 1mm, 1mm)  param w : Length = 1mm }\n\
                          structure def MidS { sub leaf : LeafS at transform3(orient_identity(), \
                          vec3(10mm, 0mm, 0mm)) }\n\
                          structure def TopS { param g : Bool = true  \
                          sub m : MidS { leaf.b = box(5mm, 5mm, 5mm)  leaf.c = box(5mm, 5mm, \
                          5mm) where self.g  leaf.w = 2mm } at transform3(orient_identity(), \
                          vec3(10mm, 0mm, 0mm))  \
                          sub n : MidS { leaf.b = box(5mm, 5mm, 5mm) } }\n";

    /// The shape is handed on in the frame of the instance it is handed on
    /// from, by the placement above that instance and never by the leaf's,
    /// which the instance's own unknowns may decide.
    #[test]
    fn a_shape_is_handed_on_re_expressed_by_the_placements_above_alone() {
        let definitions = compiled(SHAPES);
        let m = declared_with(&definitions, "TopS", None, "m");
        let evaluated_for_m = evaluated(&m);
        let [(_, b), (_, c), (_, w)] = evaluated_for_m.as_slice() else {
            panic!("three paths are handed on: {evaluated_for_m:#?}");
        };
        let at_m = [HandedPlacement::AtWriter(name("m"))];
        assert!(
            matches!(
                b,
                Evaluation::Geometry { source: CellSource::Braces { .. }, placements, .. }
                    if *placements == at_m
            ),
            "{b:?}"
        );
        assert!(
            matches!(
                c,
                Evaluation::Geometry { source: CellSource::GuardedBraces { .. }, placements, .. }
                    if *placements == at_m
            ),
            "{c:?}"
        );
        assert!(
            matches!(w, Evaluation::Cell(CellSource::Braces { .. })),
            "a length: {w:?}"
        );

        let n = declared_with(&definitions, "TopS", None, "n");
        let evaluated_for_n = evaluated(&n);
        assert!(
            matches!(
                evaluated_for_n.as_slice(),
                [(_, Evaluation::Cell(CellSource::Braces { .. }))]
            ),
            "no placement is above `n`: {evaluated_for_n:?}"
        );
    }

    /// So the value of the sub leaves out a shape a false guard does not
    /// give, as it does a length ([`crate::as_value`]).
    #[test]
    fn a_shape_written_under_a_guard_on_a_placed_sub_is_handed_on_guarded() {
        let m = declared_with(&compiled(SHAPES), "TopS", None, "m");
        let values = values(&m);
        let guarded: Vec<(String, bool)> = handed_on(&values)
            .map(|handed| (handed.path.text(), handed.guarded))
            .collect();
        assert_eq!(
            guarded,
            [("leaf.b", false), ("leaf.c", true), ("leaf.w", false)]
                .map(|(path, guarded)| (path.to_owned(), guarded))
        );
    }
}
