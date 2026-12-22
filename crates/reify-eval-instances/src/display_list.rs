#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use reify_core::InstancePath;

    use crate::host::{DrawnAnswer, Host, HostAnswer, PlacementAnswer, Settings};
    use crate::member_kinds::MemberKinds;
    use crate::test_support::{compiled, in_entry};

    const PEG: &str =
        "structure def Peg { param w : Length = 10mm  pub let body = box(w, w, w) }\n";

    /// A placed sub `a`, an unplaced sub `b`, an aux sub `c`, a collection
    /// sub `pegs`, a body `own`, an aux body `helper` and a lift `lifted`,
    /// with `a` placed `x` along the x axis.
    fn pair(x: &str) -> String {
        format!(
            "{PEG}structure def Pair {{ sub a : Peg at transform3(orient_identity(), vec3({x}, 0mm, 0mm))  \
             sub b : Peg  aux sub c : Peg  sub pegs : List<Peg>  constraint pegs.count == 2  \
             let own = box(1mm, 1mm, 1mm)  aux let helper = box(2mm, 2mm, 2mm)  \
             let lifted = self.a.body }}\n"
        )
    }

    fn path(at: &str) -> InstancePath {
        InstancePath::from_str(at).expect("a test path parses")
    }

    /// The answers at `paths` of `source` loaded at the root `root`, asked
    /// in order on a fresh host.
    fn answers(source: &str, root: &str, paths: &[&str]) -> Vec<HostAnswer> {
        let mut host = Host::new();
        let loaded = host.load(
            &compiled(source),
            &MemberKinds::built(),
            &[in_entry(root)],
            &Settings::default(),
        );
        paths
            .iter()
            .map(|at| {
                host.answer(&loaded, &path(at))
                    .unwrap_or_else(|error| panic!("`{at}` can be asked: {error}"))
            })
            .collect()
    }

    fn body(name: &str, hidden: bool) -> DrawnAnswer {
        DrawnAnswer::Body {
            name: name.to_string(),
            hidden,
        }
    }

    fn sub(name: &str, hidden: bool, at: PlacementAnswer) -> DrawnAnswer {
        DrawnAnswer::Sub {
            name: name.to_string(),
            hidden,
            at,
        }
    }

    /// The value a placement cell answered.
    fn placement(answer: &HostAnswer) -> PlacementAnswer {
        match answer {
            HostAnswer::Value(value) => PlacementAnswer::At(value.clone()),
            other => panic!("a placement cell answers a value: {other:?}"),
        }
    }

    /// PRD 5.8 bullet 1 and contract Example 6: the instance's bodies in
    /// declaration order, then its single subs in declaration order, each
    /// with its own aux mark, a sub with its placement. A collection sub
    /// (`pegs`) and a lift (`lifted`, no body of `Pair`) are in neither.
    #[test]
    fn the_display_list_lists_each_body_then_each_single_sub_in_declaration_order_with_its_mark_and_placement()
     {
        let [display, at_a] = answers(&pair("50mm"), "Pair", &["Pair/display", "Pair/at[a]"])
            .try_into()
            .expect("two answers");
        assert_eq!(
            display,
            HostAnswer::DisplayList(vec![
                body("own", false),
                body("helper", true),
                sub("a", false, placement(&at_a)),
                sub("b", false, PlacementAnswer::Unplaced),
                sub("c", true, PlacementAnswer::Unplaced),
            ])
        );
    }

    /// An item's mark is its own: the body of the aux sub `c` is listed
    /// unhidden in `c`'s own list, and a drawer hides everything below a
    /// hidden sub.
    #[test]
    fn a_sub_s_display_list_holds_its_own_bodies_and_its_own_marks() {
        assert_eq!(
            answers(&pair("50mm"), "Pair", &["Pair.c/display"]),
            [HostAnswer::DisplayList(vec![body("body", false)])]
        );
    }

    /// Only places are listed: a body or a sub its guard leaves out is not
    /// in the list.
    #[test]
    fn a_body_or_a_sub_its_guard_leaves_out_is_not_listed() {
        let source = format!(
            "{PEG}structure def G {{ param shown : Bool = false  let kept = box(1mm, 1mm, 1mm)  \
             let gone = box(2mm, 2mm, 2mm) where shown  sub s : Peg where shown }}\n"
        );
        assert_eq!(
            answers(&source, "G", &["G/display"]),
            [HostAnswer::DisplayList(vec![body("kept", false)])]
        );
    }

    /// A placement that answers undefined, here read from a root parameter
    /// given no value, lists its sub with an undefined placement, never
    /// leaves it out.
    #[test]
    fn an_undefined_placement_is_listed_undefined() {
        let source = format!(
            "{PEG}structure def U {{ param x : Length  \
             sub u : Peg at transform3(orient_identity(), vec3(x, 0mm, 0mm)) }}\n"
        );
        let [display] = answers(&source, "U", &["U/display"])
            .try_into()
            .expect("one answer");
        match display {
            HostAnswer::DisplayList(items) => match items.as_slice() {
                [
                    DrawnAnswer::Sub {
                        name,
                        hidden: false,
                        at: PlacementAnswer::Undefined(_),
                    },
                ] if name == "u" => {}
                other => panic!("one unhidden sub `u`, placed undefined: {other:?}"),
            },
            other => panic!("a display list: {other:?}"),
        }
    }

    /// Contract Example 6: moving a sub changes its declarer's list, which
    /// holds its placement, and not the sub's own list.
    #[test]
    fn moving_a_sub_changes_its_declarer_s_display_list_and_not_the_sub_s() {
        let at = ["Pair/display", "Pair.a/display"];
        let fifty = answers(&pair("50mm"), "Pair", &at);
        let sixty = answers(&pair("60mm"), "Pair", &at);
        assert_ne!(
            fifty[0], sixty[0],
            "the declarer's list holds a's placement"
        );
        assert_eq!(fifty[1], sixty[1], "a's own list holds no placement of a");
    }
}
