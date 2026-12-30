//! Bodies handed down (docs/prds/geometry-on-the-core.md 5.5, Q22): a
//! geometry argument written for a sub is re-expressed in the frame of the
//! instance whose parameter it is for, placed by the inverse of the
//! placement of each sub written with `at` on its way there, so the body
//! stays put. An argument by name has one sub on its way, an argument by
//! path each sub it passes through ([`crate::handed_placements`]).
//!
//! A geometry member evaluated from such an argument is bound the
//! placements on its way ([`crate::declarations::PLACEMENTS`]). After the
//! unit's value, its body reads their cells in one round, each through the
//! places it reads the argument through ([`Roots::of_argument`]), and every
//! shape description the value it evaluated holds becomes the placed node of
//! it under the inverse of each
//! ([`reify_expr::transform_inverse::inverse_transform`]), by
//! [`crate::placing`]: the outermost sub's first, so the innermost's inverse
//! ends outermost. With no sub on the way written with `at` it binds
//! nothing. Each placement it binds is there wherever its body runs: the
//! placement is of a sub the member is below, and is declared under that
//! sub's guards ([`crate::at_cells`]). So one that reads absent was read at
//! the wrong place, a defect of this crate, and the body panics naming it
//! rather than leave the shape short of a placement. The rest are judged as
//! those of a read through placed subs are ([`crate::placed_read`]): a
//! failed one blocks the member at its ref; else the outermost undefined
//! one, an `at auto` whose unknown is undefined among them, makes the member
//! undefined of its class.
//!
//! Under a braces guard, only the argument is re-expressed, where the guard
//! holds; the member's own default is in its own instance's frame. A
//! geometry value handed down so (a shape, a selector, or a list, set, keyed
//! value or option of them) is placed throughout or refused: one holding a
//! selector is not built (`Unbuilt::SelectorOrGeometry`), and one holding
//! any other value that is no shape is refused
//! (`Unbuilt::NotAShapeUnderPlacement`), as it is read through one. A value
//! that holds no geometry is no body, so it is as given, and reads no
//! placement: `undef`, an empty list, and a length given by path to a
//! parameter whose type is not known where the path is written. A made or an
//! opened instance's argument has no placement on its way, so it is the
//! argument as given.
//!
//! The value an instance hands on by path is re-expressed so too, into that
//! instance's own frame ([`crate::handed_cells`]), but for one an opened
//! instance is given or hands down: that is as carried, in the frame of the
//! leaf it is for.

use reify_eval_core::{Cx, KindId, Outcome, Produced, Ref};
use reify_expr::transform_inverse::inverse_transform;
use reify_ir::Value;

use crate::adapter::roots::Roots;
use crate::cause::Undefined;
use crate::cell_result::CellResult;
use crate::core_seam::{self, Answered};
use crate::declarations::{ARGUMENT_GUARD, INSTANCE, PLACEMENTS, WRITER};
use crate::failure::{InstanceFailure, Unbuilt};
use crate::guards::{self, GuardReading};
use crate::handed_placements::HandedPlacement;
use crate::placing;
use crate::step_map;

/// `produced`, what a geometry member's body of the kind `kind` answered,
/// re-expressed where it is a geometry value handed down to a placed sub,
/// as this module says.
///
/// # Panics
///
/// If a placement on the way is absent, or is no cell.
pub(crate) async fn re_expressed(
    cx: &Cx,
    kind: KindId,
    produced: Produced<CellResult>,
) -> Produced<CellResult> {
    let Some(handed) = geometry_value(&produced) else {
        return produced;
    };
    let at = match placements(cx).await {
        Ok(at) if at.is_empty() => return produced,
        Ok(at) => at,
        Err(answered) => return answered,
    };
    let read = core_seam::read_cells(cx, &at).await;
    if let Some((failed, _)) = at
        .iter()
        .zip(&read)
        .find(|(_, answered)| **answered == Answered::Failed)
    {
        return core_seam::blocked_by(failed.clone());
    }
    let mut placed_at = Vec::new();
    for (at, answered) in at.into_iter().zip(read) {
        let class = match answered {
            Answered::Value(placement, _) => {
                placed_at.push(placement);
                continue;
            }
            Answered::Absent => panic!(
                "the placement at {at:?} is of a sub written with `at`, so it is there wherever \
                 this member is"
            ),
            Answered::Undefined(why) => why.class(),
            Answered::PresenceUndetermined(class) => class,
            Answered::Failed => unreachable!("a failed placement blocked the member above"),
            Answered::NotACell => panic!("a sub's placement at {at:?} is declared a cell"),
        };
        return core_seam::value(CellResult::new(
            Value::Undef,
            Undefined::read(vec![(at, class)]),
            &[],
        ));
    }
    let placed = placed_at
        .iter()
        .try_fold(handed, |value, at| in_the_sub_s_frame(at, &value));
    match placed {
        Ok(value) => core_seam::changed(produced, |result| CellResult { value, ..result }),
        Err(unbuilt) => core_seam::failed(kind, &InstanceFailure::NotBuilt(unbuilt)),
    }
}

/// The value `produced` holds, where it holds geometry, so any other
/// member, an undefined one among them, reads no placement.
fn geometry_value(produced: &Produced<CellResult>) -> Option<Value> {
    let (Produced::Deterministic(Outcome::Value(result))
    | Produced::NotDeterministic(Outcome::Value(result))) = produced
    else {
        return None;
    };
    placing::holds_geometry(&result.value).then(|| result.value.clone())
}

/// The placement cells the member's value is re-expressed by, outermost
/// first: none where it is bound none, or evaluated its own default.
async fn placements(cx: &Cx) -> Result<Vec<Ref>, Produced<CellResult>> {
    let bound =
        core_seam::optional::<Vec<HandedPlacement>, _>(cx, &Ref::binding(PLACEMENTS)).await?;
    let Some(placements) = bound else {
        return Ok(Vec::new());
    };
    let roots = Roots::of_argument(cx).await?;
    if !argument_taken(cx, roots).await? {
        return Ok(Vec::new());
    }
    Ok(placements
        .iter()
        .map(|placement| roots.rebased(cell_of(placement)))
        .collect())
}

/// The placement cell `placement` names, from the instance an argument's
/// braces are written on and its writer.
fn cell_of(placement: &HandedPlacement) -> Ref {
    match placement {
        HandedPlacement::AtWriter(sub) => Ref::binding(WRITER).step(step_map::at(sub)),
        HandedPlacement::BelowBraces { through, sub } => through
            .iter()
            .map(step_map::member)
            .fold(Ref::binding(INSTANCE), Ref::step)
            .step(step_map::at(sub)),
    }
}

/// Whether the member evaluated the argument its writer gave it, read
/// through `roots`: always, unless it is given one under a braces guard,
/// whose cell its body has read already, and that guard does not hold.
async fn argument_taken(cx: &Cx, roots: Roots) -> Result<bool, Produced<CellResult>> {
    let Some(k) = core_seam::optional::<u64, _>(cx, &Ref::binding(ARGUMENT_GUARD)).await? else {
        return Ok(true);
    };
    let at = roots.rebased(Ref::binding(INSTANCE).step(step_map::braces_guard(*k)));
    Ok(matches!(
        guards::reading(&at, *k, guards::read(cx, &at).await),
        GuardReading::Holds
    ))
}

/// `value`, a geometry value handed down to a sub placed at `placement`,
/// expressed in the sub's frame: every shape it holds placed under the
/// placement's inverse, or refused where it holds what is no shape.
///
/// # Panics
///
/// If `placement` is no rigid transform, which a sub's placement cell
/// answers, as [`crate::placed_read::composed`] relies on too.
fn in_the_sub_s_frame(placement: &Value, value: &Value) -> Result<Value, Unbuilt> {
    let inverse = inverse_transform(placement)
        .unwrap_or_else(|| panic!("a sub's placement is a rigid transform: {placement}"));
    placing::placed(&inverse, value)
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use reify_core::InstancePath;
    use reify_expr::transform_inverse::inverse_transform;
    use reify_ir::{GeometryDescription, Value};

    use crate::host::{Host, HostAnswer, Settings};
    use crate::member_kinds::MemberKinds;
    use crate::test_support::{compiled, in_entry};

    /// `Rig` hands the plate's body, read in its own frame, down to `b`,
    /// written with `at`, and to `c`, written with none, and makes a
    /// `Bracket` given it; `P` and `T` are pure translations.
    const SOURCE: &str = "structure def Plate { pub let body = box(100mm, 100mm, 5mm) }\n\
                          structure def Bracket { param mate : Solid  \
                          let block = box(40mm, 40mm, 10mm)  let cut = difference(block, mate) }\n\
                          structure def Rig { \
                          sub plate : Plate at transform3(orient_identity(), vec3(0mm, 0mm, 20mm))  \
                          sub b : Bracket { mate = self.plate.body } \
                          at transform3(orient_identity(), vec3(30mm, 0mm, 0mm))  \
                          sub c : Bracket { mate = self.plate.body }  \
                          let pb = self.plate.body  \
                          let made = Bracket(mate: self.plate.body)  \
                          let made_mate = self.made.mate }\n";

    /// The values at `paths` of `SOURCE` loaded with a root at `Rig`.
    fn answers(paths: &[&str]) -> Vec<Value> {
        answers_of(SOURCE, "Rig", paths)
    }

    /// The values at `paths` of `source` loaded with a root at `root`.
    fn answers_of(source: &str, root: &str, paths: &[&str]) -> Vec<Value> {
        let mut host = Host::debugging();
        let loaded = host.load(
            &compiled(source),
            &MemberKinds::built(),
            &[in_entry(root)],
            &Settings::default(),
        );
        let answered = paths
            .iter()
            .map(|at| {
                let path = InstancePath::from_str(at).expect("a test path parses");
                match host.answer(&loaded, &path) {
                    Ok(HostAnswer::Value(value)) => value,
                    other => panic!("`{at}` answers a value, not {other:?}"),
                }
            })
            .collect();
        assert!(host.take_reports().is_empty(), "the core reports nothing");
        answered
    }

    fn description(value: &Value) -> GeometryDescription {
        match value {
            Value::Geometry(description) => description.clone(),
            other => panic!("a description, not {other:?}"),
        }
    }

    /// `Rig.b.mate` is the body `Rig` read, placed by the inverse of `b`'s
    /// `at`, so in `b`'s frame it stays where `Rig` sees it (Q22).
    #[test]
    fn a_body_handed_down_to_a_placed_sub_is_placed_by_the_inverse_of_its_at() {
        let answered = answers(&["Rig.b.mate", "Rig/at[b]", "Rig.pb"]);
        let inverse = inverse_transform(&answered[1]).expect("`b`'s `at` has an inverse");
        let expected = GeometryDescription::placed(inverse, description(&answered[2]))
            .expect("a transform places a shape");
        assert_eq!(answered[0], Value::Geometry(expected));
    }

    /// The sub's own shapes read the body handed down as re-expressed:
    /// `Rig.b.cut`'s second input is `Rig.b.mate`.
    #[test]
    fn a_sub_s_shape_over_the_body_handed_down_reads_it_re_expressed() {
        let answered = answers(&["Rig.b.cut", "Rig.b.block", "Rig.b.mate", "Rig.pb"]);
        let expected = GeometryDescription::operation(
            "difference",
            vec![answered[1].clone(), answered[2].clone()],
        )
        .expect("`difference` of two shapes is a description");
        assert_eq!(answered[0], Value::Geometry(expected));
        assert_ne!(answered[2], answered[3], "`Rig.b.mate` is re-expressed");
    }

    /// A sub written with no `at` sees the body handed down as it is given.
    #[test]
    fn a_sub_with_no_at_sees_the_body_handed_down_unchanged() {
        let answered = answers(&["Rig.c.mate", "Rig.pb"]);
        assert_eq!(answered[0], answered[1]);
    }

    /// A made instance's argument is never re-expressed: the made
    /// `Bracket`'s `mate`, read through its value, is the argument as given.
    #[test]
    fn a_made_instance_s_argument_is_the_argument_as_given() {
        let answered = answers(&["Rig.made_mate", "Rig.pb"]);
        assert_eq!(answered[0], answered[1]);
    }

    /// `Pick` hands the plate's body to two placed `Holder`s under a braces
    /// guard, holding for `on` and not for `off`; `Loose` places `b` at a
    /// transform it is given no value for.
    const GUARDED: &str = "structure def Plate { pub let body = box(100mm, 100mm, 5mm) }\n\
                           structure def Holder { param mate : Solid = box(1mm, 1mm, 1mm) }\n\
                           structure def Pick { param yes : Bool = true  param no : Bool = false  \
                           sub plate : Plate  \
                           sub on : Holder { mate = self.plate.body where yes } \
                           at transform3(orient_identity(), vec3(30mm, 0mm, 0mm))  \
                           sub off : Holder { mate = self.plate.body where no } \
                           at transform3(orient_identity(), vec3(30mm, 0mm, 0mm))  \
                           let pb = self.plate.body }\n\
                           structure def Loose { param t : Transform  sub plate : Plate  \
                           sub b : Holder { mate = self.plate.body } at t }\n";

    /// Under a braces guard, the argument is re-expressed where the guard
    /// holds; where it does not, the member's own default, written in the
    /// sub's own frame, is as it is.
    #[test]
    fn under_a_braces_guard_only_the_argument_taken_is_re_expressed() {
        let answered = answers_of(
            GUARDED,
            "Pick",
            &["Pick.on.mate", "Pick/at[on]", "Pick.pb", "Pick.off.mate"],
        );
        let inverse = inverse_transform(&answered[1]).expect("`on`'s `at` has an inverse");
        let expected = GeometryDescription::placed(inverse, description(&answered[2]))
            .expect("a transform places a shape");
        assert_eq!(answered[0], Value::Geometry(expected));
        let own_default = GeometryDescription::operation(
            "box",
            vec![
                answered_length(1.0),
                answered_length(1.0),
                answered_length(1.0),
            ],
        )
        .expect("`box` of three lengths is a description");
        assert_eq!(answered[3], Value::Geometry(own_default));
    }

    /// A body handed down to a sub whose placement is undefined is
    /// undefined.
    #[test]
    fn a_body_handed_down_to_a_sub_placed_at_an_undefined_transform_is_undefined() {
        let answered = answers_of(GUARDED, "Loose", &["Loose.b.mate", "Loose/at[b]"]);
        assert_eq!(answered, [Value::Undef, Value::Undef]);
    }

    /// `Stack` hands the plate's body, in a list and in an option, down to
    /// `l` and `s`, written with `at`, and the list to `n`, written with
    /// none.
    const COLLECTIONS: &str = "structure def Plate { pub let body = box(100mm, 100mm, 5mm) }\n\
                               structure def Carrier { param parts : List<Solid>  \
                               param o : Option<Solid> = none }\n\
                               structure def Stack { sub plate : Plate  \
                               sub l : Carrier { parts = [self.plate.body] } \
                               at transform3(orient_identity(), vec3(30mm, 0mm, 0mm))  \
                               sub s : Carrier { parts = [self.plate.body]  \
                               o = some(self.plate.body) } \
                               at transform3(orient_identity(), vec3(30mm, 0mm, 0mm))  \
                               sub n : Carrier { parts = [self.plate.body] }  \
                               let pb = self.plate.body }\n";

    /// A list or an option of shapes handed down to a placed sub has each
    /// shape placed by the inverse of the sub's `at` (Q22); handed to a sub
    /// with no `at`, the list is as given.
    #[test]
    fn a_list_or_an_option_of_shapes_handed_down_to_a_placed_sub_is_re_expressed() {
        let answered = answers_of(
            COLLECTIONS,
            "Stack",
            &[
                "Stack.l.parts",
                "Stack/at[l]",
                "Stack.pb",
                "Stack.s.o",
                "Stack/at[s]",
                "Stack.n.parts",
            ],
        );
        let re_expressed = |at: &Value| {
            let inverse = inverse_transform(at).expect("a sub's `at` has an inverse");
            Value::Geometry(
                GeometryDescription::placed(inverse, description(&answered[2]))
                    .expect("a transform places a shape"),
            )
        };
        assert_eq!(
            answered[0],
            Value::List(vec![re_expressed(&answered[1])]),
            "`Stack.l.parts`"
        );
        assert_eq!(
            answered[3],
            Value::Option(Some(Box::new(re_expressed(&answered[4])))),
            "`Stack.s.o`"
        );
        assert_eq!(
            answered[5],
            Value::List(vec![answered[2].clone()]),
            "`Stack.n.parts`"
        );
    }

    fn answered_length(millimetres: f64) -> Value {
        Value::Scalar {
            si_value: millimetres / 1000.0,
            dimension: reify_core::DimensionVector::LENGTH,
        }
    }
}
