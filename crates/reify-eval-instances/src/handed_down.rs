//! Bodies handed down (docs/prds/geometry-on-the-core.md 5.5, Q22): a
//! geometry argument its declarer writes for a sub written with `at` is
//! re-expressed in the sub's frame, placed by the inverse of the sub's
//! placement, so the body stays put.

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
        let mut host = Host::debugging();
        let loaded = host.load(
            &compiled(SOURCE),
            &MemberKinds::built(),
            &[in_entry("Rig")],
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
}
