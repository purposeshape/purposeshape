//! The reference interpreter's way of finding a loop has no order in it
//! (the note of 2026-12-07, item 3(a)): asked a loop's paths in any order,
//! it answers each alike, and a probe reading a loop's paths in either
//! order through one view logs what each read saw alike. The edited-snapshot
//! comparison takes the reference's nested trials as what a trial saw, so
//! an order in its loop finding would be an order in the comparison.

mod tests {
    use std::collections::BTreeMap;

    use super::super::design::*;
    use super::super::expected::{Expect, Out};
    use super::super::reference::Reference;
    use super::super::under_probe::{au, group_inputs, in_pair, p, three_views};
    use super::super::under_r::{at, r, read};
    use crate::probe::{Saw, Sight};

    /// Every order of `items`.
    fn orders<T: Clone>(items: &[T]) -> Vec<Vec<T>> {
        if items.is_empty() {
            return vec![Vec::new()];
        }
        let mut all = Vec::new();
        for (at, first) in items.iter().enumerate() {
            let mut rest = items.to_vec();
            rest.remove(at);
            for mut order in orders(&rest) {
                order.insert(0, first.clone());
                all.push(order);
            }
        }
        all
    }

    /// What a fresh reference of `design` answers at each of `paths`,
    /// asserting that, asked them in every order, it answers each alike.
    fn alike_in_every_order(design: &Inputs, paths: &[ModelPath]) -> BTreeMap<ModelPath, Expect> {
        let mut first: Option<BTreeMap<ModelPath, Expect>> = None;
        for order in orders(paths) {
            let mut reference = Reference::new(design.clone());
            let answers: BTreeMap<ModelPath, Expect> = order
                .iter()
                .map(|path| {
                    let answer = reference.answer(path).expect("the design is valid");
                    (path.clone(), answer.outcome)
                })
                .collect();
            match &first {
                None => first = Some(answers),
                Some(first) => assert_eq!(&answers, first, "asked in the order {order:?}"),
            }
        }
        first.expect("paths are asked in one order at least")
    }

    /// Whether `outcome` is a failure: a loop's paths fail.
    fn failed(outcome: &Expect) -> bool {
        matches!(outcome, Expect::Failure(_))
    }

    /// The root r holding the mutual pair: the solves a and b of au and
    /// bu, each trying 1 and 2, constrained by ka = bu - 2 and kb = au - 2.
    fn mutual_pair() -> Inputs {
        let mut held = Vec::new();
        let mut problems = Vec::new();
        for (own, unknown, constraint, other, problem_name) in [
            ("a", "au", "ka", "bu", "a.problem"),
            ("b", "bu", "kb", "au", "b.problem"),
        ] {
            held.extend([
                (
                    own,
                    solve(
                        input(problem_name),
                        [read(&[unknown])],
                        [read(&[constraint])],
                    ),
                ),
                (unknown, solved_int(read(&[own]), 0)),
                (constraint, cell([read(&[other]), constant(int(-2))])),
            ]);
            let tries = [1, 2].map(|value| vec![Part::Int(value)]);
            problems.push((named(problem_name), problem(tries, 1)));
        }
        r(held, problems)
    }

    #[test]
    fn the_mutual_pair_answers_alike_in_every_order_of_demand() {
        let paths = [at(&["a"]), at(&["b"]), at(&["au"]), at(&["bu"])];
        let answers = alike_in_every_order(&mutual_pair(), &paths);
        assert!(answers.values().all(failed), "a loop: {answers:?}");
    }

    #[test]
    fn under_the_probe_the_pair_answers_alike_in_every_order_of_demand() {
        let paths = [p(), in_pair("a"), in_pair("b"), au(), in_pair("bu")];
        let answers = alike_in_every_order(&three_views(true), &paths);
        assert!(failed(&answers[&in_pair("a")]), "a loop: {answers:?}");
    }

    /// The root r holding the probe p over n, trying n = 1 and reading
    /// `reads`, below elems/[0]/pair, in order; n, a cell over p; and
    /// elems, a collection counting n whose element holds the mutual pair.
    fn probe_over_the_pair(reads: [&str; 2]) -> Inputs {
        let pair = |name: &str| declarer([step("elems"), index(0), step("pair"), step(name)]);
        let mut others = vec![
            (named("problem"), problem([vec![Part::Int(1)]], 2)),
            (named("group"), declaration(scope("group.m"))),
            (named("group.m"), members([(step("pair"), scope("pair.m"))])),
        ];
        others.extend(group_inputs(true));
        r(
            [
                (
                    "p",
                    probe(input("problem"), [read(&["n"])], reads.map(pair)),
                ),
                ("n", cell([read(&["p"])])),
                ("elems", collection(read(&["n"]), input("group"))),
            ],
            others,
        )
    }

    /// The probe's log on `design`.
    fn log_of(design: &Inputs) -> Vec<Vec<Saw>> {
        let mut reference = Reference::new(design.clone());
        let answer = reference.answer(&p()).expect("the design is valid");
        let Expect::Value(Out::Log(log)) = answer.outcome else {
            panic!("the probe logs its reads: {:?}", answer.outcome);
        };
        log.0
    }

    #[test]
    fn a_probe_reading_the_pair_in_either_order_logs_the_same_reads_permuted() {
        let forth = log_of(&probe_over_the_pair(["au", "bu"]));
        let back = log_of(&probe_over_the_pair(["bu", "au"]));
        assert_eq!(forth.len(), back.len(), "{forth:?} against {back:?}");
        let ring = |saw: &Saw| matches!(saw.sight, Sight::Failed(_));
        assert!(forth.iter().flatten().all(ring), "a loop: {forth:?}");
        for (forth, back) in forth.iter().zip(&back) {
            let unpermuted: Vec<_> = back.iter().rev().cloned().collect();
            assert_eq!(forth, &unpermuted, "au then bu against bu then au");
        }
    }
}
