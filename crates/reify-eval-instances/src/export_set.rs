#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use reify_core::InstancePath;
    use reify_ir::{GeometryDescription, Value};

    use crate::host::{ExportedAnswer, Host, HostAnswer, Settings};
    use crate::member_kinds::MemberKinds;
    use crate::test_support::{compiled, in_entry};

    const PEG: &str =
        "structure def Peg { param w : Length = 10mm  pub let body = box(w, w, w) }\n";

    /// Three bodies, the last the union of the other two.
    const TWO: &str = "structure def Two { let a = box(1mm, 1mm, 1mm)  \
                       let b = box(2mm, 2mm, 2mm)  let r = union(a, b) }\n";

    fn path(at: &str) -> InstancePath {
        InstancePath::from_str(at).expect("a test path parses")
    }

    /// The answers at `paths` of `source` loaded at the root `root`, asked
    /// in order on a fresh host.
    fn answers<const N: usize>(source: &str, root: &str, paths: [&str; N]) -> [HostAnswer; N] {
        let mut host = Host::new();
        let loaded = host.load(
            &compiled(source),
            &MemberKinds::built(),
            &[in_entry(root)],
            &Settings::default(),
        );
        paths.map(|at| {
            host.answer(&loaded, &path(at))
                .unwrap_or_else(|error| panic!("`{at}` can be asked: {error}"))
        })
    }

    /// The description a geometry member answered.
    fn shape(answer: &HostAnswer) -> GeometryDescription {
        match answer {
            HostAnswer::Value(Value::Geometry(description)) => description.clone(),
            other => panic!("a geometry member answers a description: {other:?}"),
        }
    }

    /// The value a placement cell answered.
    fn placement(answer: &HostAnswer) -> Value {
        match answer {
            HostAnswer::Value(value) => value.clone(),
            other => panic!("a placement cell answers a value: {other:?}"),
        }
    }

    /// `operand` placed by `at`, as a parent's read of a sub's body is.
    fn placed(at: &Value, operand: GeometryDescription) -> GeometryDescription {
        GeometryDescription::placed(at.clone(), operand).expect("a transform places a shape")
    }

    fn exported(descriptions: Vec<GeometryDescription>) -> HostAnswer {
        HostAnswer::ExportSet(
            descriptions
                .into_iter()
                .map(ExportedAnswer::Shape)
                .collect(),
        )
    }

    /// PRD 5.8 bullet 2: an instance exports its final body alone, the last
    /// in declaration order, as the old engine exports its last realization
    /// (`geometry_ops.rs::non_final_realization_indices`, esc-3905-277).
    #[test]
    fn the_export_set_holds_the_final_body_alone() {
        let [set, r] = answers(TWO, "Two", ["Two/export-set", "Two.r"]);
        assert_eq!(set, exported(vec![shape(&r)]));
    }

    /// The final body is taken aux ones included, then dropped if it is
    /// aux: the instance adds nothing of its own, and its subs still add
    /// theirs, placed.
    #[test]
    fn a_final_body_written_aux_leaves_nothing_of_the_instance_s_own() {
        let source = format!(
            "{PEG}structure def Scaffold {{ \
             sub p : Peg at transform3(orient_identity(), vec3(30mm, 0mm, 0mm))  \
             let a = box(1mm, 1mm, 1mm)  aux let b = union(a, box(2mm, 2mm, 2mm)) }}\n"
        );
        let [set, at_p, body] = answers(
            &source,
            "Scaffold",
            ["Scaffold/export-set", "Scaffold/at[p]", "Scaffold.p.body"],
        );
        assert_eq!(set, exported(vec![placed(&placement(&at_p), shape(&body))]));
    }

    /// An aux sub and a collection sub add nothing; a plain sub adds its
    /// own set.
    #[test]
    fn an_aux_sub_and_a_collection_sub_add_nothing() {
        let source = format!(
            "{PEG}structure def Rack {{ aux sub jig : Peg  sub pegs : List<Peg>  \
             constraint pegs.count == 2  sub one : Peg }}\n"
        );
        let [set, body] = answers(&source, "Rack", ["Rack/export-set", "Rack.one.body"]);
        assert_eq!(set, exported(vec![shape(&body)]));
    }

    /// A set two subs down is placed by each placement, the outermost one
    /// outermost, as a read of `self.c.b.body` is; the middle instance's own
    /// set is placed by the inner placement alone.
    #[test]
    fn a_set_two_subs_down_is_placed_by_each_placement_outermost_first() {
        let source = format!(
            "{PEG}structure def Pair {{ \
             sub b : Peg at transform3(orient_identity(), vec3(50mm, 0mm, 0mm)) }}\n\
             structure def Quad {{ \
             sub c : Pair at transform3(orient_identity(), vec3(0mm, 30mm, 0mm)) }}\n"
        );
        let [set, inner_set, at_c, at_b, body] = answers(
            &source,
            "Quad",
            [
                "Quad/export-set",
                "Quad.c/export-set",
                "Quad/at[c]",
                "Quad.c/at[b]",
                "Quad.c.b.body",
            ],
        );
        let inner = placed(&placement(&at_b), shape(&body));
        assert_eq!(inner_set, exported(vec![inner.clone()]));
        assert_eq!(set, exported(vec![placed(&placement(&at_c), inner)]));
    }

    /// The old engine picks the last realization that made a shape: a last
    /// body its guard leaves out is not the final one.
    #[test]
    fn a_last_body_its_guard_leaves_out_is_not_the_final_one() {
        let source = "structure def G { param shown : Bool = false  \
                      let first = box(1mm, 1mm, 1mm)  \
                      let last = box(2mm, 2mm, 2mm) where shown }\n";
        let [set, first] = answers(source, "G", ["G/export-set", "G.first"]);
        assert_eq!(set, exported(vec![shape(&first)]));
    }

    /// A final body that answers undefined, here of a root parameter given
    /// no value, is an undefined entry, never left out: an export answers
    /// undefined rather than write a file missing a solid.
    #[test]
    fn an_undefined_final_body_is_an_undefined_entry() {
        let source = "structure def U { param w : Length  let body = box(w, w, w) }\n";
        let [body, set] = answers(source, "U", ["U.body", "U/export-set"]);
        assert_eq!(
            body,
            HostAnswer::Value(Value::Undef),
            "the body is undefined"
        );
        match set {
            HostAnswer::ExportSet(entries) => assert!(
                matches!(entries.as_slice(), [ExportedAnswer::Undefined(_)]),
                "one undefined entry: {entries:?}"
            ),
            other => panic!("an export set: {other:?}"),
        }
    }

    /// Rule 3: an instance's set answers the same wherever the instance is,
    /// as a root and as an unplaced sub.
    #[test]
    fn the_export_set_answers_the_same_at_a_second_place() {
        let source = format!("{TWO}structure def Holder {{ sub r : Two }}\n");
        let [as_root] = answers(&source, "Two", ["Two/export-set"]);
        let [as_sub] = answers(&source, "Holder", ["Holder.r/export-set"]);
        assert_eq!(as_root, as_sub);
    }
}
