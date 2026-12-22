#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use reify_core::{InstancePath, PathName};
    use reify_eval_core::Ref;
    use reify_ir::{GeometryDescription, Value};

    use super::{composed, placements};
    use crate::declarations::INSTANCE;
    use crate::host::{Host, HostAnswer, Settings};
    use crate::member_kinds::MemberKinds;
    use crate::step_map;
    use crate::test_support::{compiled, in_entry, member_step, member_unit};

    /// `Pair` reads a body through a sub with no `at` (`a`) and one with
    /// (`b`), a geometry parameter and a length through `b`; `Quad` reads a
    /// body two subs down, each written with `at`.
    const SOURCE: &str = "structure def Peg { param w : Length = 10mm  \
                          param p : Solid = box(w, w, 1mm)  pub let body = box(w, w, w) }\n\
                          structure def Pair { sub a : Peg  \
                          sub b : Peg at transform3(orient_identity(), vec3(50mm, 0mm, 0mm))  \
                          let ua = self.a.body  let ub = self.b.body  let up = self.b.p  \
                          let uw = self.b.w }\n\
                          structure def Quad { \
                          sub c : Pair at transform3(orient_identity(), vec3(0mm, 30mm, 0mm))  \
                          let ucb = self.c.b.body }\n";

    fn at(sub: &str) -> reify_eval_core::Step {
        step_map::at(&PathName::new(sub).expect("an identifier"))
    }

    /// The placement refs of each placed read of the unit of
    /// `definition.member`, in no particular order of reads.
    fn placed_in(definition: &str, member: &str) -> Vec<Vec<Ref>> {
        let definitions = compiled(SOURCE);
        placements(member_unit(&definitions, definition, member))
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
        assert_eq!(placed_in("Pair", "ub"), own_at("b"));
        assert_eq!(placed_in("Pair", "ua"), own_at("a"));
        assert_eq!(placed_in("Pair", "up"), own_at("b"));
    }

    /// A read through a sub that is no geometry is no placed read, so it
    /// asks no placement.
    #[test]
    fn a_read_through_a_sub_that_is_no_geometry_asks_no_placement() {
        assert_eq!(placed_in("Pair", "uw"), Vec::<Vec<Ref>>::new());
    }

    /// A read two subs down asks the placement of each, outermost first:
    /// `c`'s below the reading instance, then `b`'s below `c`.
    #[test]
    fn a_read_two_subs_down_asks_each_placement_outermost_first() {
        let instance = Ref::binding(INSTANCE);
        assert_eq!(
            placed_in("Quad", "ucb"),
            [vec![
                instance.clone().step(at("c")),
                instance.step(member_step("c")).step(at("b")),
            ]]
        );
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
    /// placement leaves it as it is, and what is no description is not
    /// placed.
    #[test]
    fn a_description_is_placed_by_each_placement_outermost_first() {
        let body = Value::Geometry(cube());
        let (outer, inner) = (transform(1.0), transform(2.0));
        assert_eq!(composed(&body, &[None]), body);
        assert_eq!(
            composed(&body, &[Some(&inner)]),
            Value::Geometry(placed(&inner, cube()))
        );
        assert_eq!(
            composed(&body, &[Some(&outer), None, Some(&inner)]),
            Value::Geometry(placed(&outer, placed(&inner, cube())))
        );
        assert_eq!(composed(&Value::Undef, &[Some(&outer)]), Value::Undef);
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
