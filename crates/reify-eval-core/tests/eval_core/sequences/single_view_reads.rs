//! Which reads of a trial its edited snapshot speaks for.

mod tests {
    use std::collections::BTreeSet;

    use reify_eval_core::Step;

    use super::super::design::*;
    use super::super::edited_snapshot::EditedSnapshot;
    use super::super::reference::Reference;
    use super::{Compared, Shape, compared};

    /// The root scope r over "r.m" holding `held`, beside `others`.
    fn r<'a>(
        held: impl IntoIterator<Item = (&'a str, Decl)>,
        others: impl IntoIterator<Item = (Key, Val)>,
    ) -> Inputs {
        let held = members(held.into_iter().map(|(name, decl)| (step(name), decl)));
        let mut all = inputs([(root("r"), declaration(scope("r.m"))), (named("r.m"), held)]);
        all.extend(others);
        all
    }

    /// The path `steps` down from r, each step named.
    fn at(steps: &[&str]) -> ModelPath {
        path("r", steps.iter().map(|name| step(name)))
    }

    /// A binding to the place `steps` down from the declarer, each named.
    fn read(steps: &[&str]) -> Bind {
        declarer(steps.iter().map(|name| step(name)))
    }

    /// What is compared in each trial of the probe r/p of `design`.
    fn compared_per_trial(design: &Inputs) -> Vec<Compared> {
        let p = at(&["p"]);
        let mut reference = Reference::new(design.clone());
        reference.answer(&p).expect("the design is valid");
        let trials = reference.trials(&p);
        assert!(!trials.is_empty(), "the probe ran trials");
        let compare = |trial| {
            let edited = EditedSnapshot::of(design, trial).expect("the edit is made");
            compared(trial, &p, &edited)
        };
        trials.iter().map(compare).collect()
    }

    /// The constraints whose reads are compared, by index.
    fn indices(compared: &Compared) -> Vec<usize> {
        compared.reads.iter().map(|read| read.constraint).collect()
    }

    /// The problem of the candidates `candidates`, with `constraints`
    /// constraints.
    fn trying(candidates: impl IntoIterator<Item = Vec<Part>>, constraints: u64) -> (Key, Val) {
        (named("problem"), problem(candidates, constraints))
    }

    #[test]
    fn a_read_of_the_opener_or_of_a_cell_over_it_is_not_compared() {
        let base = [
            ("n", cell([input("n0")])),
            ("over_input", cell([input("i0")])),
            ("over_p", cell([read(&["p"])])),
        ];
        let others = || {
            [
                (named("n0"), int(1)),
                (named("i0"), int(7)),
                trying([vec![Part::Int(2)]], 2),
            ]
        };
        let over_p = r(
            base.clone().into_iter().chain([(
                "p",
                probe(
                    input("problem"),
                    [read(&["n"])],
                    [read(&["over_input"]), read(&["over_p"])],
                ),
            )]),
            others(),
        );
        let itself = r(
            base.into_iter().chain([(
                "p",
                probe(
                    input("problem"),
                    [read(&["n"])],
                    [read(&["over_input"]), read(&["p"])],
                ),
            )]),
            others(),
        );
        for design in [over_p, itself] {
            for compared in compared_per_trial(&design) {
                assert_eq!(
                    indices(&compared),
                    [0],
                    "under the view the opener is a ring"
                );
            }
        }
    }

    /// Root scope r: n, a cell over "n0" = 1; elems, a collection of n
    /// scopes over "elem.m", each holding the probe q over its own k, a cell
    /// over "k0", reading own, a cell over k; d, a scope over "d.m" holding
    /// the probe dq over its own dk, a cell over "dk0", reading dc, a cell
    /// over dk; over_n, a cell over n; and the probe p over n, trying 1 and
    /// 2, reading elems/[0]/q, d/dq and over_n.
    fn probes_inside_a_probe() -> Inputs {
        let q = probe(input("q.problem"), [read(&["k"])], [read(&["own"])]);
        let dq = probe(input("dq.problem"), [read(&["dk"])], [read(&["dc"])]);
        let elem = members([
            (step("q"), q),
            (step("k"), cell([input("k0")])),
            (step("own"), cell([read(&["k"])])),
        ]);
        let d = members([
            (step("dq"), dq),
            (step("dk"), cell([input("dk0")])),
            (step("dc"), cell([read(&["dk"])])),
        ]);
        let constraints = [
            declarer([step("elems"), index(0), step("q")]),
            read(&["d", "dq"]),
            read(&["over_n"]),
        ];
        r(
            [
                ("n", cell([input("n0")])),
                ("elems", collection(read(&["n"]), input("elem"))),
                ("d", scope("d.m")),
                ("over_n", cell([read(&["n"])])),
                ("p", probe(input("problem"), [read(&["n"])], constraints)),
            ],
            [
                (named("n0"), int(1)),
                (named("k0"), int(0)),
                (named("dk0"), int(0)),
                (named("elem"), declaration(scope("elem.m"))),
                (named("elem.m"), elem),
                (named("d.m"), d),
                (named("q.problem"), problem([vec![Part::Int(10)]], 1)),
                (named("dq.problem"), problem([vec![Part::Int(5)]], 1)),
                trying([1, 2].map(|n| vec![Part::Int(n)]), 3),
            ],
        )
    }

    #[test]
    fn a_read_of_a_probe_that_follows_the_trial_or_one_it_defers_is_not_compared() {
        for compared in compared_per_trial(&probes_inside_a_probe()) {
            assert_eq!(
                indices(&compared),
                [2],
                "elems/[0]/q is a view inside the view and d/dq is deferred to the snapshot"
            );
        }
    }

    /// Root scope r: elems, a collection of two scopes over "elem.m", each
    /// holding `held`; and the probe p over elems/[0]/k, trying 5, reading
    /// `constraints`.
    fn sibling_instances<'a>(
        held: impl IntoIterator<Item = (&'a str, Decl)>,
        constraints: &[&[Step]],
        others: impl IntoIterator<Item = (Key, Val)>,
    ) -> Inputs {
        let held = members(held.into_iter().map(|(name, decl)| (step(name), decl)));
        let k = declarer([step("elems"), index(0), step("k")]);
        let constraints = constraints.iter().map(|steps| declarer(steps.to_vec()));
        let mut design = r(
            [
                ("elems", collection(constant(int(2)), input("elem"))),
                ("p", probe(input("problem"), [k], constraints)),
            ],
            [
                (named("elem"), declaration(scope("elem.m"))),
                (named("elem.m"), held),
                trying([vec![Part::Int(5)]], 3),
            ],
        );
        design.extend(others);
        design
    }

    #[test]
    fn a_read_of_the_sibling_instance_of_a_supposed_place_is_not_compared() {
        let element = |at: u64, name: &str| vec![step("elems"), index(at), step(name)];
        let design = sibling_instances(
            [("k", cell([constant(int(1))])), ("c", cell([read(&["k"])]))],
            &[&element(1, "k"), &element(1, "c"), &element(0, "c")],
            [],
        );
        for compared in compared_per_trial(&design) {
            assert_eq!(
                indices(&compared),
                [2],
                "the edit replaced elems/[1]/k, which the trial did not suppose"
            );
        }
    }

    #[test]
    fn a_read_of_the_scope_whose_members_the_edit_replaced_is_not_compared() {
        let design = r(
            [
                ("s", scope("s.m")),
                (
                    "p",
                    probe(
                        input("problem"),
                        [read(&["s", "k"])],
                        [read(&["s"]), read(&["s", "k"])],
                    ),
                ),
            ],
            [
                (
                    named("s.m"),
                    members([(step("k"), cell([constant(int(1))]))]),
                ),
                trying([vec![Part::Int(5)]], 2),
            ],
        );
        for compared in compared_per_trial(&design) {
            assert_eq!(
                indices(&compared),
                [1],
                "s read the members the edit replaced"
            );
        }
    }

    #[test]
    fn a_cell_whose_passed_binding_walks_through_a_replaced_declaration_is_not_compared() {
        let k = decl(
            ToyKind::Scope,
            [("members", input("k.m")), ("arg", constant(int(4)))],
        );
        let c = vec![step("elems"), index(1), step("k"), step("c")];
        let design = sibling_instances(
            [("k", k)],
            &[&c],
            [(
                named("k.m"),
                members([(step("c"), cell([passed("arg", [])]))]),
            )],
        );
        for compared in compared_per_trial(&design) {
            assert!(
                compared.reads.is_empty(),
                "elems/[1]/k is replaced by a constant, which binds no arg"
            );
        }
    }

    /// Root scope r: n, a cell over "n0" = 1; f, a cell over "f0" = 0;
    /// over_input, a cell over "i0" = 7; over_n, a cell over n; list, a
    /// collection of n cells over the constant 1; g, a guard on f over
    /// "g.m" holding m and x, cells over the constants 3 and 9; w, a cell
    /// over f; and the probe p over n, f and g/x, trying (2, true, 5) and
    /// (2, false, 5), reading over_input, n, over_n, list/[1], g/m, g/x and
    /// w.
    fn on_trial() -> Inputs {
        let constraints = [
            &["over_input"][..],
            &["n"],
            &["over_n"],
            &["g", "m"],
            &["g", "x"],
            &["w"],
        ]
        .map(read);
        let mut constraints = constraints.to_vec();
        constraints.insert(3, declarer([step("list"), index(1)]));
        let unknowns = [read(&["n"]), read(&["f"]), read(&["g", "x"])];
        let g = members([
            (step("m"), cell([constant(int(3))])),
            (step("x"), cell([constant(int(9))])),
        ]);
        let candidates = [true, false].map(|f| vec![Part::Int(2), Part::Flag(f), Part::Int(5)]);
        r(
            [
                ("n", cell([input("n0")])),
                ("f", cell([input("f0")])),
                ("over_input", cell([input("i0")])),
                ("over_n", cell([read(&["n"])])),
                ("list", collection(read(&["n"]), input("elem"))),
                ("g", guard(read(&["f"]), "g.m")),
                ("w", cell([read(&["f"])])),
                ("p", probe(input("problem"), unknowns, constraints)),
            ],
            [
                (named("n0"), int(1)),
                (named("f0"), int(0)),
                (named("i0"), int(7)),
                (named("elem"), declaration(cell([constant(int(1))]))),
                (named("g.m"), g),
                trying(candidates, 7),
            ],
        )
    }

    #[test]
    fn a_read_of_an_input_the_supposed_place_and_a_sibling_over_it_are_compared_at_their_places() {
        for compared in compared_per_trial(&on_trial()) {
            let reads: Vec<(usize, ModelPath)> = compared
                .reads
                .iter()
                .map(|read| (read.constraint, read.place.clone()))
                .collect();
            assert_eq!(
                reads[..3],
                [
                    (0, at(&["over_input"])),
                    (1, at(&["n"])),
                    (2, at(&["over_n"]))
                ]
            );
        }
    }

    #[test]
    fn every_read_of_the_on_trial_design_is_compared_and_reaches_its_shapes() {
        let [present, absent]: [Compared; 2] = compared_per_trial(&on_trial())
            .try_into()
            .unwrap_or_else(|_| panic!("two trials"));
        assert_eq!(indices(&present), (0..7).collect::<Vec<_>>());
        assert_eq!(indices(&absent), (0..7).collect::<Vec<_>>());
        let on_trial = [
            Shape::EditedTrialCountOnTrial,
            Shape::EditedTrialGuardOnTrial,
            Shape::EditedTrialSupposedOtherType,
        ];
        assert_eq!(present.shapes, BTreeSet::from(on_trial));
        let mut below_absent = BTreeSet::from(on_trial);
        below_absent.insert(Shape::EditedTrialSupposedBelowAbsentParent);
        assert_eq!(
            absent.shapes, below_absent,
            "f is supposed false: g/x is supposed below the guard it makes absent"
        );
    }

    #[test]
    fn a_read_of_a_supposed_count_or_flag_reaches_only_its_own_shapes() {
        let only = |constraint: Bind| {
            let mut design = on_trial();
            let Some(Val::Members(held)) = design.get_mut(&named("r.m")) else {
                unreachable!("r holds members")
            };
            let p = held.get_mut(&step("p")).expect("r holds the probe");
            p.bindings.retain(|name, _| !name.starts_with('c'));
            p.bindings.insert(String::from("c0"), constraint);
            design.insert(
                named("problem"),
                problem([vec![Part::Int(2), Part::Flag(true), Part::Int(5)]], 1),
            );
            let [compared]: [Compared; 1] = compared_per_trial(&design)
                .try_into()
                .unwrap_or_else(|_| panic!("one trial"));
            compared.shapes
        };
        assert_eq!(
            only(declarer([step("list"), index(1)])),
            BTreeSet::from([Shape::EditedTrialCountOnTrial])
        );
        assert_eq!(
            only(read(&["w"])),
            BTreeSet::from([Shape::EditedTrialSupposedOtherType]),
            "w reads f, an int cell supposed a flag"
        );
        assert_eq!(only(read(&["over_n"])), BTreeSet::new());
    }
}
