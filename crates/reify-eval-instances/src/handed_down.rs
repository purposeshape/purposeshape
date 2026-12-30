//! Bodies handed down (docs/prds/geometry-on-the-core.md 5.5, Q22): a
//! geometry argument its declarer writes for a sub written with `at` is
//! re-expressed in the sub's frame, placed by the inverse of the sub's
//! placement, so the body stays put.
//!
//! A geometry member evaluated from the argument its writer gave it is
//! passed its sub's name where the sub is written with `at` and given a
//! shape ([`crate::declarations::PLACED_SUB`]). After the unit's value, its body
//! reads that sub's placement cell in the writer, `/at[name]` below
//! `writer`, and every shape description the value it evaluated holds
//! becomes the placed node of it under the placement's inverse
//! ([`reify_expr::transform_inverse::inverse_transform`]), by
//! [`crate::placing`]. A sub with no
//! `at` binds no name, and a placement that reads nothing there leaves the
//! description as it is. An undefined placement, an `at auto` whose
//! unknown is undefined, makes the member undefined of its class, and a
//! failed one blocks it there. Under a braces guard, only the argument is
//! re-expressed, where the guard holds; the member's own default is in the
//! sub's own frame. A geometry value handed down to a placed sub (a shape,
//! a selector, or a list, set, keyed value or option of them) is placed
//! throughout or refused: one holding a selector is not built
//! (`Unbuilt::SelectorOrGeometry`), and one holding any other value that is
//! no shape is refused (`Unbuilt::NotAShapeUnderPlacement`), as it is read
//! through one ([`crate::placed_read`]); `undef` is never placed. A made or
//! an opened instance's argument binds no name, so it is the argument as
//! given.

use reify_core::PathName;
use reify_eval_core::{Cx, KindId, Outcome, Produced, Ref};
use reify_expr::transform_inverse::inverse_transform;
use reify_ir::Value;

use crate::adapter::roots::Roots;
use crate::cause::{Class, Undefined};
use crate::cell_result::CellResult;
use crate::core_seam::{self, Answered};
use crate::declarations::{ARGUMENT_GUARD, INSTANCE, PLACED_SUB, WRITER};
use crate::failure::{InstanceFailure, Unbuilt};
use crate::guards::{self, GuardReading};
use crate::placing;
use crate::step_map;

/// `produced`, what a geometry member's body of the kind `kind` answered,
/// re-expressed where it is a geometry value handed down to a placed sub,
/// as this module says.
pub(crate) async fn re_expressed(
    cx: &Cx,
    kind: KindId,
    produced: Produced<CellResult>,
) -> Produced<CellResult> {
    let Some(handed) = handed_value(&produced) else {
        return produced;
    };
    let sub = match core_seam::optional::<PathName, _>(cx, &Ref::binding(PLACED_SUB)).await {
        Ok(Some(sub)) => sub,
        Ok(None) => return produced,
        Err(answered) => return answered,
    };
    match argument_taken(cx).await {
        Ok(true) => {}
        Ok(false) => return produced,
        Err(answered) => return answered,
    }
    let at = Ref::binding(WRITER).step(step_map::at(&sub));
    let undefined = |class: Class| {
        core_seam::value(CellResult::new(
            Value::Undef,
            Undefined::read(vec![(at.clone(), class)]),
            &[],
        ))
    };
    let read = core_seam::read_cells(cx, std::slice::from_ref(&at))
        .await
        .pop()
        .expect("one read gives one answer");
    match read {
        Answered::Value(placement, _) => match in_the_sub_s_frame(&placement, &handed) {
            Ok(placed) => core_seam::changed(produced, |result| CellResult {
                value: placed,
                ..result
            }),
            Err(unbuilt) => core_seam::failed(kind, &InstanceFailure::NotBuilt(unbuilt)),
        },
        Answered::Absent => produced,
        Answered::Undefined(why) => undefined(why.class()),
        Answered::PresenceUndetermined(class) => undefined(class),
        Answered::Failed => core_seam::blocked_by(at),
        Answered::NotACell => panic!("a sub's placement at {at:?} is declared a cell"),
    }
}

/// The value `produced` holds, where it holds one other than `undef`, so
/// an undefined member reads no placement.
fn handed_value(produced: &Produced<CellResult>) -> Option<Value> {
    let (Produced::Deterministic(Outcome::Value(result))
    | Produced::NotDeterministic(Outcome::Value(result))) = produced
    else {
        return None;
    };
    (!result.value.is_undef()).then(|| result.value.clone())
}

/// Whether the member evaluated the argument its writer gave it: always,
/// unless it is given one under a braces guard, whose cell its body has
/// read already, and that guard does not hold. The guard of one handed down
/// by path is a cell of the instance its line's braces are written on.
async fn argument_taken(cx: &Cx) -> Result<bool, Produced<CellResult>> {
    let Some(k) = core_seam::optional::<u64, _>(cx, &Ref::binding(ARGUMENT_GUARD)).await? else {
        return Ok(true);
    };
    let roots = Roots::of_argument(cx).await?;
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
