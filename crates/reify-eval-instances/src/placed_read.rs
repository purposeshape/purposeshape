//! Placed reads (docs/prds/geometry-on-the-core.md 5.5, Q5): inside a
//! parent, `self.b.body` is `b`'s geometry member under `b`'s `at`, the
//! placed node of the two, so a body is read in the frame of the instance
//! reading it.
//!
//! Which reads are placed is found from the unit's tree, before any round:
//! a reference read by a `CrossSubGeometryRef`, or by a `ValueRef` typed
//! geometry (`reify_eval_source::is_geometry_type`: a shape, a selector, or
//! a list, set, keyed value or option of them), as a value, whose steps
//! pass through a sub: a member's step followed by a member's or a braces
//! step. Each such read asks, beside its member, the placement cell of
//! every sub on its way, `<holder>/at[name]` below the reference's own
//! root, in the same round (rule A), so a placement costs no round, and a
//! read through a sub that is no geometry (`self.b.w`) asks none and does
//! not re-run when the sub moves. A sub's placement cell is declared only
//! for a sub written with `at` (`crate::at_cells`), so one written with
//! none reads absent and leaves the description as it is.
//!
//! A sub below an opened value is on the way as any other is: with
//! `let v = self.m`, `v.leaf.body` asks `v/open/at[leaf]`, since that `at`
//! is written inside the value. `m`'s own `at` is no part of the value, so
//! the read is in the value's own frame. A member followed by an open step
//! (`v`) is a cell holding a value and no sub, so it asks none. A sub
//! before an open step is asked too; which frame a value's own geometry
//! fields have, read through a placed sub, is open in #12728.
//!
//! A value met in mid-expression has one member read, at `/open[chain]`,
//! in the value's own frame. No read on through a sub below it answers a
//! body yet, so nothing is placed there. `Mid().leaf.body` is a compile
//! error. Inside a function body, `m.leaf.body` of a parameter `m` compiles
//! and answers undefined, with no report, until #13205 lands. A change that
//! makes such a read answer must also place it by that sub's `at`.
//!
//! The value read is placed by each placement there is, the outermost
//! sub's outermost, with no normalisation ([`composed`]), every shape it
//! holds placed by [`crate::placing`], which refuses a selector, which only
//! leaf θ (#12302) routes, and any value that is no shape. The rounds give
//! an undefined placement's read the placement's class, block on a failed
//! one, and end unsupplied on a refusal.

use std::collections::HashMap;

use reify_core::{PathStep, ValueCellId};
use reify_eval_core::Ref;
use reify_eval_source::{Reference, ReferenceRead, ReferenceRoot, Unit, is_geometry_type};
use reify_ir::{CompiledExprKind, Value};

use crate::failure::Unbuilt;
use crate::placing;
use crate::step_map;

/// The core ref path steps reach from a reference's root's binding: the
/// adapter's `walked`, which its one caller hands in, so this module reads
/// nothing of the adapter, which reads it.
pub(crate) type Walked = fn(&ReferenceRoot, &[PathStep]) -> Ref;

/// The placement refs of each placed read of `unit`, by the reference it
/// reads, outermost first, each reached by `walked`.
pub(crate) fn placements(unit: &Unit, walked: Walked) -> HashMap<ValueCellId, Vec<Ref>> {
    let mut placed = HashMap::new();
    unit.tree.walk(&mut |node| {
        let id = match &node.kind {
            CompiledExprKind::CrossSubGeometryRef(id) => id,
            CompiledExprKind::ValueRef(id) if is_geometry_type(&node.result_type) => id,
            _ => return,
        };
        if placed.contains_key(id) {
            return;
        }
        let Some(reference) = unit.references.get(id) else {
            return;
        };
        let on_the_way = through_subs(reference, walked);
        if !on_the_way.is_empty() {
            placed.insert(id.clone(), on_the_way);
        }
    });
    placed
}

/// The placement ref of each sub a value read `reference` passes through,
/// below an opened value too, outermost first; none for any other read.
fn through_subs(reference: &Reference, walked: Walked) -> Vec<Ref> {
    if reference.read != ReferenceRead::Value {
        return Vec::new();
    }
    let steps = &reference.steps;
    steps
        .windows(2)
        .enumerate()
        .filter_map(|(at, pair)| match pair {
            [
                PathStep::Member(sub),
                PathStep::Member(_) | PathStep::Braces,
            ] => Some(walked(&reference.root, &steps[..at]).step(step_map::at(sub))),
            _ => None,
        })
        .collect()
}

/// `member`, a geometry value read through subs placed by `placements`,
/// outermost first, each none where its sub is written with no `at`:
/// placed by each there is ([`placing::placed`]), innermost first, so the
/// outermost ends outermost. With no placement it is as it is, never
/// walked; under one, what holds a selector or a value that is no shape is
/// refused.
///
/// # Panics
///
/// If a placement is no transform, which a placement cell always answers.
pub(crate) fn composed(member: &Value, placements: &[Option<&Value>]) -> Result<Value, Unbuilt> {
    placements
        .iter()
        .rev()
        .flatten()
        .try_fold(member.clone(), |value, at| placing::placed(at, &value))
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use reify_core::{InstancePath, PathName};
    use reify_eval_core::Ref;
    use reify_ir::{GeometryDescription, Value};

    use super::{composed, placements};
    use crate::adapter::walked;
    use crate::declarations::INSTANCE;
    use crate::failure::{InstanceFailure, Unbuilt};
    use crate::host::{AnswerFailure, Host, HostAnswer, Settings};
    use crate::member_kinds::MemberKinds;
    use crate::step_map;
    use crate::test_support::{compiled, in_entry, member_step, member_unit};

    /// `Pair` reads a body through a sub with no `at` (`a`) and one with
    /// (`b`), a geometry parameter and a length through `b`, and a list and
    /// an option of shapes through each; `Quad` reads a body two subs down,
    /// each written with `at`.
    const SOURCE: &str = "structure def Peg { param w : Length = 10mm  \
                          param p : Solid = box(w, w, 1mm)  pub let body = box(w, w, w)  \
                          pub let parts = [box(w, w, w)]  \
                          param o : Option<Solid> = some(box(w, w, 1mm)) }\n\
                          structure def Pair { sub a : Peg  \
                          sub b : Peg at transform3(orient_identity(), vec3(50mm, 0mm, 0mm))  \
                          let ua = self.a.body  let ub = self.b.body  let up = self.b.p  \
                          let uw = self.b.w  let ups = self.b.parts  let uo = self.b.o  \
                          let uas = self.a.parts }\n\
                          structure def Quad { \
                          sub c : Pair at transform3(orient_identity(), vec3(0mm, 30mm, 0mm))  \
                          let ucb = self.c.b.body }\n";

    /// `Opens`, given after [`SOURCE`], whose `Peg` it reads: bodies and a
    /// length read below the opened value of a `let` naming a sub of its
    /// own, one sub down (`vb`), two (`omb`), and in a value held by that
    /// value (`ovb`).
    const OPENED: &str = "structure def Mid { \
                          sub b : Peg at transform3(orient_identity(), vec3(50mm, 0mm, 0mm)) }\n\
                          structure def Outer { \
                          sub m : Mid at transform3(orient_identity(), vec3(0mm, 30mm, 0mm))  \
                          pub let val = self.m }\n\
                          structure def Opens { sub s : Mid  sub r : Outer  \
                          let v = self.s  let o = self.r  let vb = v.b.body  \
                          let omb = o.m.b.body  let ovb = o.val.b.body  let vw = v.b.w }\n";

    fn at(sub: &str) -> reify_eval_core::Step {
        step_map::at(&PathName::new(sub).expect("an identifier"))
    }

    /// The placement refs of each placed read of the unit of
    /// `definition.member` in `source`, in no particular order of reads.
    fn placed_in(source: &str, definition: &str, member: &str) -> Vec<Vec<Ref>> {
        let definitions = compiled(source);
        placements(member_unit(&definitions, definition, member), walked)
            .into_values()
            .collect()
    }

    /// A geometry member read through a sub is a placed read: it asks the
    /// placement of that sub, below the instance holding it, whether or not
    /// the sub is written with `at`; a geometry parameter read through it
    /// is one too.
    #[test]
    fn a_geometry_read_through_a_sub_asks_that_sub_s_placement() {
        let own_at = |sub| vec![vec![Ref::binding(INSTANCE).step(at(sub))]];
        assert_eq!(placed_in(SOURCE, "Pair", "ub"), own_at("b"));
        assert_eq!(placed_in(SOURCE, "Pair", "ua"), own_at("a"));
        assert_eq!(placed_in(SOURCE, "Pair", "up"), own_at("b"));
    }

    /// A read typed a list or an option of shapes through a sub is a placed
    /// read too: detection is by geometry type, not by `Solid` alone.
    #[test]
    fn a_list_or_an_option_of_shapes_read_through_a_sub_asks_that_sub_s_placement() {
        let own_at = |sub| vec![vec![Ref::binding(INSTANCE).step(at(sub))]];
        assert_eq!(placed_in(SOURCE, "Pair", "ups"), own_at("b"));
        assert_eq!(placed_in(SOURCE, "Pair", "uo"), own_at("b"));
    }

    /// A read through a sub that is no geometry is no placed read, so it
    /// asks no placement.
    #[test]
    fn a_read_through_a_sub_that_is_no_geometry_asks_no_placement() {
        assert_eq!(placed_in(SOURCE, "Pair", "uw"), Vec::<Vec<Ref>>::new());
    }

    /// A read two subs down asks the placement of each, outermost first:
    /// `c`'s below the reading instance, then `b`'s below `c`.
    #[test]
    fn a_read_two_subs_down_asks_each_placement_outermost_first() {
        let instance = Ref::binding(INSTANCE);
        assert_eq!(
            placed_in(SOURCE, "Quad", "ucb"),
            [vec![
                instance.clone().step(at("c")),
                instance.step(member_step("c")).step(at("b")),
            ]]
        );
    }

    /// A geometry read through a sub below an opened value asks that sub's
    /// placement in the opened instance, each sub's after the open step,
    /// outermost first. The member opened is a value and no sub, so it asks
    /// none, also where it is itself a member of an opened value.
    #[test]
    fn a_geometry_read_below_an_opened_value_asks_each_sub_s_placement_there() {
        let source = format!("{SOURCE}{OPENED}");
        let opened =
            |holder: Ref, name: &str| holder.step(member_step(name)).step(step_map::open());
        let instance = Ref::binding(INSTANCE);
        let v = opened(instance.clone(), "v");
        let o = opened(instance, "o");
        assert_eq!(placed_in(&source, "Opens", "vb"), [vec![v.step(at("b"))]]);
        assert_eq!(
            placed_in(&source, "Opens", "omb"),
            [vec![
                o.clone().step(at("m")),
                o.clone().step(member_step("m")).step(at("b")),
            ]]
        );
        assert_eq!(
            placed_in(&source, "Opens", "ovb"),
            [vec![opened(o, "val").step(at("b"))]]
        );
        assert_eq!(placed_in(&source, "Opens", "vw"), Vec::<Vec<Ref>>::new());
    }

    fn transform(x: f64) -> Value {
        Value::Transform {
            rotation: Box::new(Value::Real(0.0)),
            translation: Box::new(Value::Real(x)),
        }
    }

    fn cube() -> GeometryDescription {
        let side = Value::Real(1.0);
        GeometryDescription::operation("box", vec![side.clone(), side.clone(), side])
            .expect("`box` of three numbers is a description")
    }

    fn placed(at: &Value, operand: GeometryDescription) -> GeometryDescription {
        GeometryDescription::placed(at.clone(), operand).expect("a transform places a shape")
    }

    /// The description read is placed by each placement there is, the
    /// outermost one outermost, with no normalisation; a sub with no
    /// placement leaves it as it is, and `undef` is not placed.
    #[test]
    fn a_description_is_placed_by_each_placement_outermost_first() {
        let body = Value::Geometry(cube());
        let (outer, inner) = (transform(1.0), transform(2.0));
        assert_eq!(composed(&body, &[None]), Ok(body.clone()));
        assert_eq!(
            composed(&body, &[Some(&inner)]),
            Ok(Value::Geometry(placed(&inner, cube())))
        );
        assert_eq!(
            composed(&body, &[Some(&outer), None, Some(&inner)]),
            Ok(Value::Geometry(placed(&outer, placed(&inner, cube()))))
        );
        assert_eq!(composed(&Value::Undef, &[Some(&outer)]), Ok(Value::Undef));
    }

    /// The answers at `paths` of `SOURCE` loaded with a root at `root`.
    fn answers(root: &str, paths: &[&str]) -> Vec<Value> {
        let mut host = Host::debugging();
        let loaded = host.load(
            &compiled(SOURCE),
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

    /// `self.b.body` reads `b`'s body placed by `b`'s `at`, printed as the
    /// placement over the box; `self.a.body`, `a` written with no `at`,
    /// reads `a`'s body unchanged; `self.b.p`, a geometry parameter, is
    /// placed as the body is (Q5, scenario G2).
    #[test]
    fn a_body_read_through_a_placed_sub_is_placed_and_through_an_unplaced_one_is_not() {
        let answered = answers(
            "Pair",
            &[
                "Pair.ub",
                "Pair/at[b]",
                "Pair.b.body",
                "Pair.ua",
                "Pair.a.body",
                "Pair.up",
                "Pair.b.p",
            ],
        );
        let (at_b, b_body) = (&answered[1], description(&answered[2]));
        assert_eq!(
            answered[0],
            Value::Geometry(placed(at_b, b_body.clone())),
            "`Pair.ub`"
        );
        assert_eq!(answered[0].to_string(), format!("placed({at_b}, {b_body})"));
        assert_eq!(answered[3], answered[4], "`Pair.ua` is `Pair.a.body`");
        assert_eq!(
            answered[5],
            Value::Geometry(placed(at_b, description(&answered[6]))),
            "`Pair.up`"
        );
    }

    /// A list of shapes read through a placed sub has each shape placed by
    /// the sub's `at`, and an option of a shape has its shape placed; read
    /// through a sub with no `at`, the list is as it is (Q5).
    #[test]
    fn a_list_or_an_option_of_shapes_read_through_a_placed_sub_is_placed() {
        let answered = answers(
            "Pair",
            &[
                "Pair.ups",
                "Pair/at[b]",
                "Pair.b.parts",
                "Pair.uo",
                "Pair.b.o",
                "Pair.uas",
                "Pair.a.parts",
            ],
        );
        let at_b = &answered[1];
        let Value::List(parts) = &answered[2] else {
            panic!("`Pair.b.parts` is a list, not {:?}", answered[2]);
        };
        let [part] = parts.as_slice() else {
            panic!("`Pair.b.parts` holds one shape, not {parts:?}");
        };
        assert_eq!(
            answered[0],
            Value::List(vec![Value::Geometry(placed(at_b, description(part)))]),
            "`Pair.ups`"
        );
        let Value::Option(Some(inner)) = &answered[4] else {
            panic!("`Pair.b.o` is some shape, not {:?}", answered[4]);
        };
        assert_eq!(
            answered[3],
            Value::Option(Some(Box::new(Value::Geometry(placed(
                at_b,
                description(inner)
            ))))),
            "`Pair.uo`"
        );
        assert_eq!(answered[5], answered[6], "`Pair.uas` is `Pair.a.parts`");
    }

    /// `Labelled` reads a selector over a body through a sub written with
    /// `at`, which only leaf θ (#12302) places.
    const SELECTOR: &str = "structure def Peg { pub let body = box(10mm, 10mm, 10mm)  \
                            pub let f = face(body, \"root\") }\n\
                            structure def Labelled { \
                            sub b : Peg at transform3(orient_identity(), vec3(50mm, 0mm, 0mm))  \
                            let uf = self.b.f }\n";

    /// A selector read through a placed sub is refused, not built.
    #[test]
    fn a_selector_read_through_a_placed_sub_is_refused() {
        let mut host = Host::debugging();
        let loaded = host.load(
            &compiled(SELECTOR),
            &MemberKinds::built(),
            &[in_entry("Labelled")],
            &Settings::default(),
        );
        let path = InstancePath::from_str("Labelled.uf").expect("a test path parses");
        assert_eq!(
            host.answer(&loaded, &path),
            Ok(HostAnswer::Failed(AnswerFailure::Instance(
                InstanceFailure::NotBuilt(Unbuilt::SelectorOrGeometry)
            )))
        );
    }

    /// Two subs down, the body is placed by `b`'s `at` inside `c`'s.
    #[test]
    fn a_body_two_placed_subs_down_is_placed_outermost_first() {
        let answered = answers(
            "Quad",
            &["Quad.ucb", "Quad/at[c]", "Quad.c/at[b]", "Quad.c.b.body"],
        );
        let body = description(&answered[3]);
        assert_eq!(
            answered[0],
            Value::Geometry(placed(&answered[1], placed(&answered[2], body)))
        );
    }
}
