//! The walk under a trial (PRD solve-on-the-core 5.1, β): built in step-8
//! of task #11835. Its tests come first.

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use reify_core::{InstancePath, PathElement, PathName, PathStep};
    use reify_eval_core::Ref;

    use super::{DecisionSeen, Reading, Seen, VerdictSeen};
    use crate::before_trial::{self, Presence};
    use crate::cause::{Cause, Class};
    use crate::cell_result::CellResult;
    use crate::constraint_name::UnknownName;
    use crate::decision::Decision;
    use crate::host::{Host, HostAnswer, Loaded, Registration, Settings};
    use crate::member_kinds::MemberKinds;
    use crate::solve_probe::{ProbeAnswer, ProbeSeen, Probed, WalkProbeKind, decision_for};
    use crate::solve_reason::{Reason, StoppedBy};
    use crate::test_solver::DecisionKind;
    use crate::test_support::{compiled, in_entry, member_step};

    use reify_eval_core::Kind;

    /// A definition with no unknown, so that an instance with a sub of it
    /// lists a child, and the probe walks it under a trial.
    const EMPTY: &str = "structure def E { param p : Int = 1 }\n";

    /// A host with the walk probe at every `solves`, and `source` loaded
    /// with `Asm` its root.
    fn loaded(source: &str) -> (Host, Loaded) {
        let mut host = Host::with_registration(
            Registration::new()
                .kind::<WalkProbeKind>()
                .kind::<DecisionKind>(),
        );
        let loaded = host.load(
            &compiled(source),
            &MemberKinds::built().with_solves(WalkProbeKind::ID),
            &[in_entry("Asm")],
            &Settings::default(),
        );
        (host, loaded)
    }

    fn path(at: &str) -> InstancePath {
        InstancePath::from_str(at).expect("a test path parses")
    }

    /// What the probe at `Asm/solves` answers over `source`.
    fn probed(source: &str) -> ProbeAnswer {
        let (mut host, loaded) = loaded(source);
        let solves = path("Asm/solves");
        match host.value_at::<ProbeAnswer>(&loaded, &solves) {
            Some(answer) => (*answer).clone(),
            None => panic!(
                "the probe answers at Asm/solves, not {:?}",
                host.answer(&loaded, &solves)
            ),
        }
    }

    /// What the probe saw under its trials over `source`, whose `Asm`
    /// lists a child.
    fn seen(source: &str) -> ProbeSeen {
        match probed(source).probed {
            Probed::Seen(seen) => seen,
            Probed::Decided(decided) => panic!("Asm lists a child, so it walks: {decided:?}"),
        }
    }

    fn member(name: &str) -> PathStep {
        PathStep::Member(PathName::new(name).expect("an identifier"))
    }

    fn named<'a, T>(named: &'a [(UnknownName, T)], unknown: &str) -> &'a T {
        named
            .iter()
            .find(|(name, _)| name.typed() == [member(unknown)])
            .map(|(_, value)| value)
            .unwrap_or_else(|| panic!("{unknown} is named"))
    }

    fn verdicts(readings: &[Reading]) -> Vec<&VerdictSeen> {
        readings
            .iter()
            .filter_map(|reading| match reading {
                Reading::Verdict(verdict) => Some(verdict),
                Reading::Structure(_) => None,
            })
            .collect()
    }

    /// Leo's ruling of 2026-12-15 (esc-11425-3), as behaviour: what a trial
    /// supposes of an own unknown is what its cell holds once its decision
    /// node holds that decision, decided or not.
    #[test]
    fn a_trial_supposes_exactly_what_the_unknown_s_cell_will_hold() {
        let in_trial = seen(&format!(
            "{EMPTY}structure def Asm {{ param n : Int = auto   param none_m : Int = auto   \
             sub e : E }}\n"
        ));
        let (mut host, loaded) =
            loaded("structure def Asm { param n : Int = auto   param none_m : Int = auto }\n");
        for unknown in ["n", "none_m"] {
            let supposed = named(&in_trial.own_cells, unknown);
            let held = host
                .value_at::<CellResult>(&loaded, &path(&format!("Asm.{unknown}")))
                .unwrap_or_else(|| panic!("Asm.{unknown} is a cell"));
            assert_eq!(*supposed, *held, "{unknown}");
            assert_eq!(supposed.content(), held.content(), "{unknown}");
            assert_eq!(*held, decision_for(unknown).cell_result(), "{unknown}");
        }
        assert!(!named(&in_trial.own_cells, "n").value.is_undef());
        assert!(named(&in_trial.own_cells, "none_m").value.is_undef());
    }

    #[test]
    fn an_unknown_supposed_not_assigned_is_undefined_with_that_cause() {
        let seen = seen(&format!(
            "{EMPTY}structure def Asm {{ param unassigned_n : Int = auto   sub e : E   \
             constraint unassigned_n > 0 }}\n"
        ));
        let cell = named(&seen.own_cells, "unassigned_n");
        assert!(cell.value.is_undef());
        let undefined = cell.undefined.as_ref().expect("an undefined cell has a cause");
        assert_eq!(*undefined.cause(), Cause::NotAssignedInTrial);
        assert_eq!(undefined.class(), Class::Other);
        let [verdict] = verdicts(&seen.readings)[..] else {
            panic!("one verdict: {:?}", seen.readings)
        };
        assert_eq!(verdict.constraint.typed(), [PathStep::Constraint(0)]);
        assert!(verdict.depended, "the verdict reads the supposed cell");
        assert_eq!(
            verdict.seen,
            Seen::Undetermined {
                class: Class::Other,
                cause: Cause::Read(vec![
                    Ref::binding(before_trial::INSTANCE).step(member_step("unassigned_n"))
                ]),
            }
        );
    }

    /// The trial refuses the second supposition of one unknown, naming it.
    /// The refusal is a panic in the solve's body, which the core answers
    /// as given up, with the panic's message.
    #[test]
    fn an_own_unknown_supposed_twice_in_one_trial_is_refused_naming_it() {
        let (mut host, loaded) = loaded(&format!(
            "{EMPTY}structure def Asm {{ param twice_n : Int = auto   sub e : E }}\n"
        ));
        let answer = host
            .answer(&loaded, &path("Asm/solves"))
            .expect("Asm/solves can be asked");
        let HostAnswer::Pending(given_up) = &answer else {
            panic!("the solve's body is refused, not {answer:?}")
        };
        assert!(given_up.contains("BodyPanicked"), "{given_up}");
        assert!(given_up.contains("twice_n"), "{given_up}");
    }

    #[test]
    fn the_walk_reads_every_verdict_past_one_that_fails() {
        let seen = seen(&format!(
            "{EMPTY}structure def Asm {{ param n : Int = auto   sub e : E   constraint n > n   \
             constraint n == n   constraint n < n }}\n"
        ));
        let read = verdicts(&seen.readings);
        let states: Vec<(Vec<PathStep>, &Seen)> = read
            .iter()
            .map(|verdict| (verdict.constraint.typed(), &verdict.seen))
            .collect();
        assert_eq!(
            states,
            [
                (vec![PathStep::Constraint(0)], &Seen::Violated),
                (vec![PathStep::Constraint(1)], &Seen::Satisfied),
                (vec![PathStep::Constraint(2)], &Seen::Violated),
            ]
        );
        assert!(read.iter().all(|verdict| verdict.measure.is_none()));
        assert!(read.iter().all(|verdict| verdict.depended));
        assert!(!seen.stopped);
        let [Reading::Verdict(first)] = &seen.to_first_violated[..] else {
            panic!("the walk stops at the first violated verdict: {:?}", seen.to_first_violated)
        };
        assert_eq!(first.constraint.typed(), [PathStep::Constraint(0)]);
        assert!(seen.stopped_at_violated);
    }

    #[test]
    fn the_walk_visits_children_and_each_forall_element() {
        let seen = seen(
            "structure def Vent { param w : Int = 2 }\nstructure def S { param q : Int = 3   \
             constraint q > 1 }\nstructure def Asm { param n : Int = auto   sub s : S   sub \
             vents : List<Vent>   constraint vents.count == 1   forall v in vents : constraint \
             v.w > 1 }\n",
        );
        let named: Vec<Vec<PathStep>> = verdicts(&seen.readings)
            .iter()
            .map(|verdict| verdict.constraint.typed())
            .collect();
        for expected in [
            vec![PathStep::Constraint(0)],
            vec![
                PathStep::Constraint(1),
                PathStep::Element(PathElement::Index(0)),
            ],
            vec![member("s"), PathStep::Constraint(0)],
        ] {
            assert!(named.contains(&expected), "{expected:?} in {named:?}");
        }
        assert!(
            verdicts(&seen.readings)
                .iter()
                .all(|verdict| verdict.seen == Seen::Satisfied && !verdict.depended),
            "{:?}",
            seen.readings
        );
    }

    #[test]
    fn inner_decisions_tell_none_found_from_no_value_fits() {
        let seen = seen(
            "structure def A { param none_a : Int = auto }\nstructure def B { param unfit_b : \
             Int = auto }\nstructure def Asm { param n : Int = auto   sub a : A   sub b : B }\n",
        );
        let inner: Vec<(Vec<PathStep>, &DecisionSeen)> = seen
            .inner
            .iter()
            .map(|decision| (decision.unknown.typed(), &decision.read))
            .collect();
        let of = |sub: &str, unknown: &str| {
            inner
                .iter()
                .find(|(name, _)| *name == [member(sub), member(unknown)])
                .map(|(_, read)| *read)
                .unwrap_or_else(|| panic!("{sub}.{unknown} in {inner:?}"))
        };
        assert_eq!(
            *of("a", "none_a"),
            DecisionSeen::Decision(Decision::NotDecided(Reason::NoneFound {
                stopped_by: StoppedBy::NoCandidates,
                tie: Vec::new(),
            }))
        );
        assert_eq!(
            *of("b", "unfit_b"),
            DecisionSeen::Decision(Decision::NotDecided(Reason::NoValueFits {
                turned_down: Vec::new(),
                inner: None,
            }))
        );
        assert_eq!(inner.len(), 2, "only the instances below the owner: {inner:?}");
    }

    #[test]
    fn presence_reads_an_unknown_s_guards_before_the_first_trial() {
        let answer = probed(
            "structure def Asm { param flag : Bool = false   param on : Bool   param n : Int = \
             auto   where flag { param hidden : Int = auto }   where on { param maybe : Int = \
             auto } }\n",
        );
        assert_eq!(*named(&answer.presences, "n"), Presence::Own);
        assert_eq!(*named(&answer.presences, "hidden"), Presence::NotOwn);
        let Presence::Undetermined { guard, class } = named(&answer.presences, "maybe") else {
            panic!("an undefined guard: {:?}", answer.presences)
        };
        assert_eq!(*class, Class::Partial, "a root's parameter with no value");
        assert!(
            matches!(guard[..], [PathStep::Guard(_)]),
            "the guard cell's own step: {guard:?}"
        );
    }
}
