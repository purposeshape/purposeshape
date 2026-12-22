//! The tolerance class (docs/prds/geometry-on-the-core.md 5.5, Q6; D9,
//! D10): each instance is given its class as a binding, and answers it at
//! its fixed child `/tolerance`.

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use reify_core::InstancePath;
    use reify_ir::Value;

    use crate::host::{Host, HostAnswer, Loaded, Settings};
    use crate::kind_ids;
    use crate::member_kinds::MemberKinds;
    use crate::test_support::{compiled, in_entry};

    /// Scenario G4's source: a module class, a definition writing its own,
    /// a sub below it, and a made instance in it.
    const SOURCE: &str = "#precision(0.05mm)\n\
                          structure def Fine { #precision(0.5mm)  sub leaf : Leaf  \
                          let made = Leaf() }\n\
                          structure def Leaf { let body = box(1mm, 1mm, 1mm) }\n\
                          structure def Top { sub f : Fine  sub l : Leaf }\n";

    fn path(at: &str) -> InstancePath {
        InstancePath::from_str(at).expect("a test path parses")
    }

    /// `source` loaded on `host` with a root at each of `roots`.
    fn loaded(host: &mut Host, source: &str, roots: &[&str]) -> Loaded {
        let roots: Vec<_> = roots.iter().map(|root| in_entry(root)).collect();
        host.load(
            &compiled(source),
            &MemberKinds::built(),
            &roots,
            &Settings::default(),
        )
    }

    /// The answers at `paths` of `source` loaded with a root at each of
    /// `roots`, asked in order on a fresh host.
    fn answers(source: &str, roots: &[&str], paths: &[&str]) -> Vec<HostAnswer> {
        let mut host = Host::new();
        let loaded = loaded(&mut host, source, roots);
        paths
            .iter()
            .map(|at| {
                host.answer(&loaded, &path(at))
                    .unwrap_or_else(|error| panic!("`{at}` can be asked: {error}"))
            })
            .collect()
    }

    /// The answer of a class of `metres` SI metres.
    fn class(metres: f64) -> HostAnswer {
        HostAnswer::Value(Value::length(metres))
    }

    /// A root takes its module's class, and an instance below with no
    /// `#precision` of its own takes its declarer's: `Top`, `Top.l` and the
    /// root `Leaf` answer the module's 0.05 mm.
    #[test]
    fn a_root_takes_its_module_s_class_and_a_sub_its_declarer_s() {
        let answered = answers(
            SOURCE,
            &["Top", "Leaf"],
            &["Top/tolerance", "Top.l/tolerance", "Leaf/tolerance"],
        );
        assert_eq!(answered, [class(5e-5), class(5e-5), class(5e-5)]);
    }

    /// A definition writing its own `#precision` sets the class of its
    /// instances and of every instance below: `Top.f` and `Top.f.leaf`
    /// answer 0.5 mm.
    #[test]
    fn a_definition_s_own_precision_overrides_and_flows_below() {
        let answered = answers(
            SOURCE,
            &["Top"],
            &["Top.f/tolerance", "Top.f.leaf/tolerance"],
        );
        assert_eq!(answered, [class(5e-4), class(5e-4)]);
    }

    /// A made instance takes the class of the instance whose text makes
    /// it, and an opened one the class of the place it is opened at: `Fine`'s
    /// `made`, in `Top.f`, makes and opens a `Leaf` at 0.5 mm.
    #[test]
    fn a_made_or_opened_instance_takes_its_maker_s_class() {
        let answered = answers(
            SOURCE,
            &["Top"],
            &["Top.f.made/made[0]/tolerance", "Top.f.made/open/tolerance"],
        );
        assert_eq!(answered, [class(5e-4), class(5e-4)]);
    }

    /// A root of a module with no `#precision` takes the default, 0.1 mm,
    /// and so does every instance below it.
    #[test]
    fn a_root_of_a_module_with_no_precision_takes_the_default() {
        let answered = answers(
            "structure def Leaf { let body = box(1mm, 1mm, 1mm) }\n\
             structure def Top { sub l : Leaf }\n",
            &["Top"],
            &["Top/tolerance", "Top.l/tolerance"],
        );
        assert_eq!(answered, [class(1e-4), class(1e-4)]);
    }

    /// The answer does not depend on the order things are asked in.
    #[test]
    fn the_class_answers_alike_in_either_order_of_asking() {
        let paths = [
            "Top/tolerance",
            "Top.f/tolerance",
            "Top.f.leaf/tolerance",
            "Top.f.made/made[0]/tolerance",
            "Top.l/tolerance",
        ];
        let in_order = answers(SOURCE, &["Top"], &paths);
        let mut reversed: Vec<&str> = paths.to_vec();
        reversed.reverse();
        let mut backwards = answers(SOURCE, &["Top"], &reversed);
        backwards.reverse();
        assert_eq!(in_order, backwards);
    }

    /// A cell's declaration holds no class value: only kinds that read the
    /// class are keyed by it. `Leaf`'s cell `w` at `Top.l`, of the module's
    /// class, and at `Top.f.leaf`, of `Fine`'s, is declared alike and reads
    /// alike, so the core runs its body once for both; each instance still
    /// answers its own class.
    #[test]
    fn a_cell_holds_no_class_so_two_classes_share_its_body() {
        const SOURCE: &str = "#precision(0.05mm)\n\
                              structure def Leaf { param w : Length = 1mm }\n\
                              structure def Fine { #precision(0.5mm)  sub leaf : Leaf }\n\
                              structure def Top { sub f : Fine  sub l : Leaf }\n";
        let mut host = Host::new();
        let loaded = loaded(&mut host, SOURCE, &["Top"]);
        let before = host.body_runs();
        let l = host.answer(&loaded, &path("Top.l.w"));
        let leaf = host.answer(&loaded, &path("Top.f.leaf.w"));
        assert_eq!(l, leaf, "`Top.l.w` and `Top.f.leaf.w`");
        assert!(
            matches!(&l, Ok(HostAnswer::Value(Value::Scalar { .. }))),
            "`Top.l.w` answers its default: {l:?}"
        );
        assert_eq!(
            host.body_runs().since(&before).of_kind(kind_ids::CELL.0),
            1,
            "the cell's body runs once for both places"
        );
        assert_eq!(
            [
                host.answer(&loaded, &path("Top.l/tolerance")),
                host.answer(&loaded, &path("Top.f.leaf/tolerance")),
            ],
            [Ok(class(5e-5)), Ok(class(5e-4))]
        );
    }
}
