//! The written objectives, rank by rank (specification 2.2, "Second";
//! docs/prds/solve-on-the-core.md section 5.7, leaf ζ #11842): which of
//! the candidates the `==` comparison left best the objectives a part uses
//! leave, what each rank did, and what settled each unknown so far. Pure,
//! over each candidate's used terms as acceptance read them.

#[cfg(test)]
mod tests {
    use reify_core::{DimensionVector, PathName, PathStep};
    use reify_eval_instances::{ObjectiveLine, RankDid, Reason, SettledBy, Writer};
    use reify_eval_source::Sense;
    use reify_ir::Value;

    use super::{Candidate, Ranked, TermRead, TermReading, UsedTerm, rank};

    const MIN: Sense = Sense::Minimize;
    const MAX: Sense = Sense::Maximize;

    fn below(steps: &[&str]) -> Writer {
        Writer::Below(
            steps
                .iter()
                .map(|step| PathStep::Member(PathName::new(*step).expect("an identifier")))
                .collect(),
        )
    }

    /// The line `text` of `writer`'s own definition.
    fn line(writer: Writer, text: &str, sense: Sense) -> ObjectiveLine {
        ObjectiveLine {
            writer,
            line: text.into(),
            sense,
            in_braces_of: None,
        }
    }

    /// The first term of the first objective of the instance holding
    /// `objective`.
    fn used(objective: &ObjectiveLine) -> UsedTerm {
        UsedTerm {
            objective: objective.clone(),
            objective_at: 0,
            term: 0,
        }
    }

    fn reading(objective: &ObjectiveLine, read: TermRead) -> TermReading<&'static str> {
        TermReading {
            used: used(objective),
            read,
            read_directly_by: Vec::new(),
        }
    }

    /// `objective`'s term with the value `value`.
    fn reads(objective: &ObjectiveLine, value: Value) -> TermReading<&'static str> {
        reading(objective, TermRead::Value(value))
    }

    fn candidate(
        values: Vec<Value>,
        terms: Vec<TermReading<&'static str>>,
    ) -> Candidate<&'static str> {
        Candidate { values, terms }
    }

    fn m(meters: f64) -> Value {
        Value::length(meters)
    }

    fn kg(kilograms: f64) -> Value {
        Value::Scalar {
            si_value: kilograms,
            dimension: DimensionVector::MASS,
        }
    }

    /// Each rank's lines, in order.
    fn lines(ranked: &Ranked) -> Vec<Vec<ObjectiveLine>> {
        ranked.ranks.iter().map(|rank| rank.terms.clone()).collect()
    }

    fn did(ranked: &Ranked) -> Vec<RankDid> {
        ranked.ranks.iter().map(|rank| rank.did).collect()
    }

    /// The values of each candidate left.
    fn left(ranked: &Ranked, given: &[Candidate<&'static str>]) -> Vec<Vec<Value>> {
        ranked
            .left
            .iter()
            .map(|&at| given[at].values.clone())
            .collect()
    }

    // ---- (1) the rank of a line ----

    /// AsmBP's shape: the owner's line comes before the lines of the two
    /// parts it uses, which sit at one rank, each inside one writer.
    #[test]
    fn the_owners_line_ranks_before_its_parts_lines_which_share_a_rank() {
        let owner = line(below(&[]), "maximize self.p.h", MAX);
        let len = line(below(&["a"]), "minimize len", MIN);
        let h = line(below(&["p"]), "maximize h", MAX);
        let given = vec![
            candidate(
                vec![m(0.05), m(0.05)],
                vec![reads(&owner, m(0.05)), reads(&len, m(0.05)), reads(&h, m(0.05))],
            ),
            candidate(
                vec![m(0.04), m(0.04)],
                vec![reads(&owner, m(0.04)), reads(&len, m(0.04)), reads(&h, m(0.04))],
            ),
        ];
        let ranked = rank(&given);
        assert_eq!(lines(&ranked), vec![vec![owner], vec![len, h]]);
    }

    /// AsmBPBare's shape: with no line of the owner's, both parts' lines
    /// are of rank 0.
    #[test]
    fn with_no_line_of_the_owners_the_parts_lines_are_of_rank_zero() {
        let len = line(below(&["a"]), "minimize len", MIN);
        let h = line(below(&["p"]), "maximize h", MAX);
        let given = vec![candidate(
            vec![m(0.05), m(0.05)],
            vec![reads(&len, m(0.05)), reads(&h, m(0.05))],
        )];
        assert_eq!(lines(&rank(&given)), vec![vec![len, h]]);
    }

    /// AsmR's shape (PROPOSED, Part 5 point 15): a wrapper that writes no
    /// used line adds no rank, so a line under it shares a rank with a
    /// line of the wrapper's sibling.
    #[test]
    fn a_pass_through_wrapper_that_writes_no_used_line_adds_no_rank() {
        let a = line(below(&["a"]), "minimize t * rho", MIN);
        let wrapped = line(below(&["c", "w"]), "minimize t * rho", MIN);
        let given = vec![candidate(
            vec![m(0.003), m(0.003)],
            vec![reads(&a, kg(1.0)), reads(&wrapped, kg(1.0))],
        )];
        assert_eq!(lines(&rank(&given)), vec![vec![a.clone(), wrapped.clone()]]);

        let owner = line(below(&[]), "minimize mass", MIN);
        let given = vec![candidate(
            vec![m(0.003), m(0.003)],
            vec![
                reads(&a, kg(1.0)),
                reads(&wrapped, kg(1.0)),
                reads(&owner, kg(2.0)),
            ],
        )];
        assert_eq!(lines(&rank(&given)), vec![vec![owner], vec![a, wrapped]]);
    }

    /// `sub p : Plate { maximize t }` over Plate's own `minimize t`: the
    /// braces line's writer wrote the owner's braces, so it is before the
    /// owner's own line (ruled answer 9 mm).
    #[test]
    fn a_line_of_the_owners_writer_ranks_before_the_owners_own() {
        let braces = ObjectiveLine {
            writer: Writer::OwnersWriter,
            line: "maximize t".into(),
            sense: MAX,
            in_braces_of: Some(Vec::new()),
        };
        let own = line(below(&[]), "minimize t", MIN);
        let given = vec![candidate(
            vec![m(0.009)],
            vec![reads(&own, m(0.009)), reads(&braces, m(0.009))],
        )];
        assert_eq!(lines(&rank(&given)), vec![vec![braces], vec![own]]);
    }

    // ---- (2) within a rank ----

    /// Two `minimize` lines of one dimension at one rank are one sum: the
    /// candidate whose total is least is best, though it is best for
    /// neither line alone.
    #[test]
    fn lines_of_one_sense_and_one_dimension_at_one_rank_are_added() {
        let a = line(below(&["a"]), "minimize len", MIN);
        let b = line(below(&["b"]), "minimize len", MIN);
        let given = vec![
            candidate(vec![m(1.0), m(5.0)], vec![reads(&a, m(1.0)), reads(&b, m(5.0))]),
            candidate(vec![m(2.0), m(3.0)], vec![reads(&a, m(2.0)), reads(&b, m(3.0))]),
            candidate(vec![m(4.0), m(4.0)], vec![reads(&a, m(4.0)), reads(&b, m(4.0))]),
        ];
        let ranked = rank(&given);
        assert_eq!(left(&ranked, &given), vec![vec![m(2.0), m(3.0)]]);
        assert_eq!(did(&ranked), vec![RankDid::Narrowed]);
        assert_eq!(ranked.stop, None);
    }

    /// An absent term adds nothing to its sum.
    #[test]
    fn an_absent_term_adds_nothing_to_its_sum() {
        let a = line(below(&["a"]), "minimize len", MIN);
        let b = line(below(&["b"]), "minimize len", MIN);
        let given = vec![
            candidate(
                vec![Value::Int(1)],
                vec![reads(&a, m(3.0)), reading(&b, TermRead::Absent)],
            ),
            candidate(vec![Value::Int(2)], vec![reads(&a, m(1.0)), reads(&b, m(4.0))]),
        ];
        let ranked = rank(&given);
        assert_eq!(left(&ranked, &given), vec![vec![Value::Int(1)]]);
    }

    /// `minimize len` beside `maximize h` are two sums: the rank leaves
    /// the candidates best for both at once.
    #[test]
    fn lines_of_opposite_sense_are_two_sums_and_the_rank_leaves_what_is_best_for_both() {
        let len = line(below(&["a"]), "minimize len", MIN);
        let h = line(below(&["p"]), "maximize h", MAX);
        let row = |len_value: f64, h_value: f64| {
            candidate(
                vec![m(len_value), m(h_value)],
                vec![reads(&len, m(len_value)), reads(&h, m(h_value))],
            )
        };
        let given = vec![row(10.0, 50.0), row(10.0, 40.0), row(20.0, 50.0)];
        let ranked = rank(&given);
        assert_eq!(left(&ranked, &given), vec![vec![m(10.0), m(50.0)]]);
        assert_eq!(did(&ranked), vec![RankDid::Narrowed]);
        assert_eq!(
            ranked.settled,
            vec![Some(SettledBy::Objective { rank: 0 }), Some(SettledBy::Objective { rank: 0 })]
        );
    }

    /// Two dimensions are two sums, never added: a candidate best for the
    /// mass and another best for the length conflict.
    #[test]
    fn lines_of_two_dimensions_are_two_sums() {
        let mass = line(below(&["a"]), "minimize mass", MIN);
        let len = line(below(&["b"]), "minimize len", MIN);
        let given = vec![
            candidate(
                vec![Value::Int(1)],
                vec![reads(&mass, kg(1.0)), reads(&len, m(3.0))],
            ),
            candidate(
                vec![Value::Int(2)],
                vec![reads(&mass, kg(3.0)), reads(&len, m(0.5))],
            ),
        ];
        let ranked = rank(&given);
        assert_eq!(did(&ranked), vec![RankDid::Conflict]);
    }

    // ---- (3) between ranks ----

    /// "Exact": a later rank sees only the candidates with exactly the
    /// earlier sums' values; one a single ulp worse is not among them,
    /// however much better the later rank would find it.
    #[test]
    fn a_later_rank_sees_only_candidates_exactly_equal_under_every_earlier_sum() {
        let owner = line(below(&[]), "minimize len", MIN);
        let part = line(below(&["a"]), "minimize k", MIN);
        let worse = f64::from_bits(1.0_f64.to_bits() + 1);
        let given = vec![
            candidate(
                vec![Value::Int(1)],
                vec![reads(&owner, m(1.0)), reads(&part, Value::Real(5.0))],
            ),
            candidate(
                vec![Value::Int(2)],
                vec![reads(&owner, m(worse)), reads(&part, Value::Real(1.0))],
            ),
        ];
        let ranked = rank(&given);
        assert_eq!(left(&ranked, &given), vec![vec![Value::Int(1)]]);
        assert_eq!(did(&ranked), vec![RankDid::Narrowed, RankDid::NotReached]);
        assert_eq!(ranked.settled, vec![Some(SettledBy::Objective { rank: 0 })]);
    }

    // ---- (4) a conflict ----

    /// AsmBPBare's shape: no candidate is best for both sums, so the rank
    /// conflicts. An unknown with one value among the candidates left keeps
    /// it, every other has the reason naming the rank and each of its
    /// lines, and the ranks after it are not reached.
    #[test]
    fn no_candidate_best_for_every_sum_is_a_conflict_naming_every_line_of_the_rank() {
        let len = line(below(&["a"]), "minimize len", MIN);
        let h = line(below(&["p"]), "maximize h", MAX);
        let inner = line(below(&["a", "x"]), "minimize q", MIN);
        let row = |len_value: f64, h_value: f64| {
            candidate(
                vec![m(len_value), m(h_value), Value::Int(7)],
                vec![
                    reads(&len, m(len_value)),
                    reads(&h, m(h_value)),
                    reads(&inner, Value::Real(len_value)),
                ],
            )
        };
        let given = vec![row(10.0, 40.0), row(20.0, 50.0)];
        let ranked = rank(&given);
        assert_eq!(
            lines(&ranked),
            vec![vec![len.clone(), h.clone()], vec![inner]]
        );
        assert_eq!(did(&ranked), vec![RankDid::Conflict, RankDid::NotReached]);
        assert_eq!(
            ranked.stop,
            Some(Reason::ObjectivesConflict {
                rank: 0,
                objectives: vec![len, h],
            })
        );
        assert_eq!(ranked.settled, vec![None, None, Some(SettledBy::Pinned)]);
        assert_eq!(ranked.left, vec![0, 1]);
    }

    /// A conflict at a later rank leaves what an earlier rank settled.
    #[test]
    fn a_conflict_keeps_what_an_earlier_rank_settled() {
        let owner = line(below(&[]), "maximize y", MAX);
        let len = line(below(&["a"]), "minimize len", MIN);
        let h = line(below(&["p"]), "maximize h", MAX);
        let row = |y: f64, len_value: f64, h_value: f64| {
            candidate(
                vec![m(y), m(len_value), m(h_value)],
                vec![
                    reads(&owner, m(y)),
                    reads(&len, m(len_value)),
                    reads(&h, m(h_value)),
                ],
            )
        };
        let given = vec![row(2.0, 10.0, 40.0), row(2.0, 20.0, 50.0), row(1.0, 5.0, 60.0)];
        let ranked = rank(&given);
        assert_eq!(did(&ranked), vec![RankDid::Narrowed, RankDid::Conflict]);
        assert_eq!(
            ranked.settled,
            vec![Some(SettledBy::Objective { rank: 0 }), None, None]
        );
        assert_eq!(
            ranked.stop,
            Some(Reason::ObjectivesConflict {
                rank: 1,
                objectives: vec![len, h],
            })
        );
        assert_eq!(ranked.left, vec![0, 1]);
    }

    // ---- (5) a rank that cannot evaluate a term ----

    /// `minimize t * load` with `load` missing: the term's cause is one the
    /// part cannot affect, so the rank is undetermined, naming the term.
    #[test]
    fn a_term_undefined_for_a_cause_the_part_cannot_affect_makes_the_rank_undetermined() {
        let objective = line(below(&[]), "minimize t * load", MIN);
        let undetermined = || {
            reading(
                &objective,
                TermRead::Undetermined { cause: Vec::new() },
            )
        };
        let given = vec![
            candidate(vec![m(0.003)], vec![undetermined()]),
            candidate(vec![m(0.005)], vec![undetermined()]),
        ];
        let ranked = rank(&given);
        assert_eq!(did(&ranked), vec![RankDid::Undetermined]);
        assert_eq!(
            ranked.stop,
            Some(Reason::ObjectiveUndetermined {
                rank: 0,
                objective,
                term: 0,
                cause: Vec::new(),
            })
        );
        assert_eq!(ranked.settled, vec![None]);
        assert_eq!(ranked.left, vec![0, 1]);
    }

    /// AsmRate's shape: an earlier rank settles `y`; the later one is
    /// undetermined, and stops only what is still open.
    #[test]
    fn an_undetermined_rank_keeps_what_an_earlier_rank_settled() {
        let owner = line(below(&[]), "maximize y", MAX);
        let rate = line(below(&["a"]), "minimize len * rate", MIN);
        let row = |len: f64, y: f64| {
            candidate(
                vec![m(len), m(y)],
                vec![
                    reads(&owner, m(y)),
                    reading(&rate, TermRead::Undetermined { cause: Vec::new() }),
                ],
            )
        };
        let given = vec![row(1.0, 2.0), row(2.0, 2.0), row(3.0, 1.0)];
        let ranked = rank(&given);
        assert_eq!(did(&ranked), vec![RankDid::Narrowed, RankDid::Undetermined]);
        assert_eq!(
            ranked.settled,
            vec![None, Some(SettledBy::Objective { rank: 0 })]
        );
        assert!(matches!(
            ranked.stop,
            Some(Reason::ObjectiveUndetermined { rank: 1, .. })
        ));
    }

    /// A term undefined only under a candidate an earlier rank removed does
    /// not make its rank undetermined: the rank compares the candidates left.
    #[test]
    fn a_term_undefined_only_under_a_removed_candidate_does_not_stop_the_rank() {
        let owner = line(below(&[]), "maximize y", MAX);
        let rate = line(below(&["a"]), "minimize len * rate", MIN);
        let given = vec![
            candidate(
                vec![m(1.0), m(2.0)],
                vec![reads(&owner, m(2.0)), reads(&rate, Value::Real(3.0))],
            ),
            candidate(
                vec![m(2.0), m(2.0)],
                vec![reads(&owner, m(2.0)), reads(&rate, Value::Real(1.0))],
            ),
            candidate(
                vec![m(3.0), m(1.0)],
                vec![
                    reads(&owner, m(1.0)),
                    reading(&rate, TermRead::Undetermined { cause: Vec::new() }),
                ],
            ),
        ];
        let ranked = rank(&given);
        assert_eq!(did(&ranked), vec![RankDid::Narrowed, RankDid::Narrowed]);
        assert_eq!(ranked.stop, None);
        assert_eq!(left(&ranked, &given), vec![vec![m(2.0), m(2.0)]]);
    }

    /// A term whose value is no number cannot be added: its rank is
    /// undetermined, naming it.
    #[test]
    fn a_term_whose_value_is_no_number_makes_the_rank_undetermined() {
        let objective = line(below(&[]), "minimize flag", MIN);
        let given = vec![
            candidate(vec![Value::Int(1)], vec![reads(&objective, Value::Bool(true))]),
            candidate(vec![Value::Int(2)], vec![reads(&objective, Value::Bool(false))]),
        ];
        let ranked = rank(&given);
        assert_eq!(did(&ranked), vec![RankDid::Undetermined]);
        assert_eq!(
            ranked.stop,
            Some(Reason::ObjectiveUndetermined {
                rank: 0,
                objective,
                term: 0,
                cause: Vec::new(),
            })
        );
    }

    /// PROPOSED, Part 5 point 4: a term undefined under some candidates
    /// for a cause the part can affect turns none down, and such a candidate
    /// is never better than one under which the term has a value.
    #[test]
    fn a_candidate_with_a_term_the_part_can_affect_undefined_is_never_better_than_one_with_a_value()
     {
        let objective = line(below(&[]), "minimize len", MIN);
        let given = vec![
            candidate(vec![Value::Int(1)], vec![reading(&objective, TermRead::Affectable)]),
            candidate(vec![Value::Int(2)], vec![reads(&objective, m(5.0))]),
            candidate(vec![Value::Int(3)], vec![reads(&objective, m(3.0))]),
        ];
        let ranked = rank(&given);
        assert_eq!(left(&ranked, &given), vec![vec![Value::Int(3)]]);
        assert_eq!(ranked.stop, None);

        let given = vec![
            candidate(vec![Value::Int(1)], vec![reading(&objective, TermRead::Affectable)]),
            candidate(vec![Value::Int(2)], vec![reading(&objective, TermRead::Affectable)]),
        ];
        let ranked = rank(&given);
        assert_eq!(ranked.left, vec![0, 1]);
        assert_eq!(did(&ranked), vec![RankDid::Flat]);
        assert_eq!(ranked.stop, None);
    }

    // ---- (6) what each rank did, and what settled each unknown ----

    /// With one candidate given, no rank is reached, and every unknown was
    /// settled by fit and the `==` comparison.
    #[test]
    fn with_one_candidate_no_rank_is_reached_and_every_unknown_is_pinned() {
        let objective = line(below(&[]), "minimize t", MIN);
        let given = vec![candidate(
            vec![m(0.003), Value::Int(2)],
            vec![reads(&objective, m(0.003))],
        )];
        let ranked = rank(&given);
        assert_eq!(did(&ranked), vec![RankDid::NotReached]);
        assert_eq!(
            ranked.settled,
            vec![Some(SettledBy::Pinned), Some(SettledBy::Pinned)]
        );
        assert_eq!(ranked.left, vec![0]);
    }

    /// A rank given several candidates that removes none is flat, and
    /// leaves an unknown that differs among them open.
    #[test]
    fn a_rank_that_removes_none_is_flat() {
        let objective = line(below(&["a"]), "minimize k", MIN);
        let given = vec![
            candidate(vec![m(0.04)], vec![reads(&objective, Value::Real(2.0))]),
            candidate(vec![m(0.06)], vec![reads(&objective, Value::Real(2.0))]),
        ];
        let ranked = rank(&given);
        assert_eq!(did(&ranked), vec![RankDid::Flat]);
        assert_eq!(ranked.settled, vec![None]);
        assert_eq!(ranked.left, vec![0, 1]);
        assert_eq!(ranked.stop, None);
    }

    /// Each unknown is settled by the first rank after which it has one
    /// value; one the `==` comparison left one value is pinned.
    #[test]
    fn each_unknown_is_settled_by_the_first_rank_after_which_it_has_one_value() {
        let owner = line(below(&[]), "maximize self.p.h", MAX);
        let len = line(below(&["a"]), "minimize len", MIN);
        let h = line(below(&["p"]), "maximize h", MAX);
        let row = |len_value: f64, h_value: f64| {
            candidate(
                vec![m(len_value), m(h_value), Value::Int(1)],
                vec![
                    reads(&owner, m(h_value)),
                    reads(&len, m(len_value)),
                    reads(&h, m(h_value)),
                ],
            )
        };
        let given = vec![
            row(0.05, 0.05),
            row(0.06, 0.05),
            row(0.04, 0.04),
            row(0.05, 0.04),
        ];
        let ranked = rank(&given);
        assert_eq!(did(&ranked), vec![RankDid::Narrowed, RankDid::Narrowed]);
        assert_eq!(left(&ranked, &given), vec![vec![m(0.05), m(0.05), Value::Int(1)]]);
        assert_eq!(
            ranked.settled,
            vec![
                Some(SettledBy::Objective { rank: 1 }),
                Some(SettledBy::Objective { rank: 0 }),
                Some(SettledBy::Pinned),
            ]
        );
    }

    /// The same candidates give the same record and the same choice in
    /// either order (R1, K2).
    #[test]
    fn the_order_the_candidates_come_in_changes_nothing() {
        let owner = line(below(&[]), "maximize y", MAX);
        let a = line(below(&["a"]), "minimize len", MIN);
        let b = line(below(&["b"]), "minimize len", MIN);
        let row = |y: f64, first: f64, second: f64| {
            candidate(
                vec![m(y), m(first), m(second)],
                vec![reads(&owner, m(y)), reads(&a, m(first)), reads(&b, m(second))],
            )
        };
        let given = vec![row(2.0, 0.1, 0.2), row(2.0, 0.2, 0.05), row(1.0, 0.0, 0.0)];
        let reversed: Vec<_> = given.iter().rev().cloned().collect();
        let (forward, backward) = (rank(&given), rank(&reversed));
        assert_eq!(forward.ranks, backward.ranks);
        assert_eq!(forward.settled, backward.settled);
        assert_eq!(left(&forward, &given), left(&backward, &reversed));
        assert_eq!(left(&forward, &given), vec![vec![m(2.0), m(0.2), m(0.05)]]);
    }
}
