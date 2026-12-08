//! The generator's on-trial feature.

mod tests {
    use std::any::type_name;
    use std::collections::BTreeSet;

    use reify_eval_core::Failure;

    use super::super::case::HostEvent;
    use super::super::design::{
        Bind, Decl, Inputs, Key, ModelPath, Part, Val, named, path, root, step,
    };
    use super::super::expected::Expect;
    use super::super::generator::{Features, GATE_EVENTS, gate_cases, generate};
    use super::super::reference::{Reference, first_invalid};
    use super::{AT_ROOT, ON_TRIAL_ROOT, PREFIX, is_on_trial_root};
    use crate::probe::Log;

    /// The probe of the on-trial root.
    fn the_probe() -> ModelPath {
        path(ON_TRIAL_ROOT, [step("probe")])
    }

    #[test]
    fn every_gate_case_declares_the_on_trial_root_and_unbudgeted_evaluations_demand_its_probe() {
        let mut demanding = 0;
        for (seed, case) in gate_cases() {
            assert!(
                case.inputs.contains_key(&root(ON_TRIAL_ROOT)),
                "seed {seed}: no on-trial root"
            );
            let demands = |event: &HostEvent| {
                matches!(event, HostEvent::Evaluate { paths, budget: None, .. }
                    if paths.contains(&the_probe()))
            };
            demanding += usize::from(case.events.iter().any(demands));
        }
        assert!(
            demanding > 0,
            "no gate case demands the on-trial probe in an unbudgeted Evaluate"
        );
    }

    /// The declaration of the on-trial probe in `snapshot`.
    fn probe_decl(snapshot: &Inputs) -> &Decl {
        let Some(Val::Members(held)) = snapshot.get(&named(AT_ROOT)) else {
            panic!("the on-trial root's members are an input")
        };
        &held[&step("probe")]
    }

    /// Every problem of the probe tries f false and f true, so that each
    /// case has a trial with the guard on f absent and one with it present;
    /// and each unknown is a place that reads the probe, its opener
    /// (contract 6): outside any view, a cell over the probe's log, read as
    /// an int.
    #[test]
    fn every_problem_of_the_on_trial_probe_tries_f_both_ways_over_unknowns_that_read_it() {
        let reads_the_probe = Expect::Failure(Failure::WrongType {
            expected: type_name::<i64>(),
            found: type_name::<Log>(),
        });
        for (seed, case) in gate_cases() {
            for snapshot in case.snapshots() {
                let probe = probe_decl(&snapshot);
                let Some(Bind::Input(problem)) = probe.bindings.get("problem") else {
                    panic!("seed {seed}: the problem is an input")
                };
                let Some(Val::Problem(problem)) = snapshot.get(&named(problem)) else {
                    panic!("seed {seed}: the problem input holds a problem")
                };
                let flags: BTreeSet<Part> = problem
                    .candidates
                    .iter()
                    .map(|candidate| candidate[1])
                    .collect();
                assert_eq!(
                    flags,
                    BTreeSet::from([Part::Flag(false), Part::Flag(true)]),
                    "seed {seed}: {problem:?}"
                );
                let unlimited: Inputs = snapshot
                    .iter()
                    .filter(|(key, _)| !matches!(key, Key::Limit(_)))
                    .map(|(key, value)| (key.clone(), value.clone()))
                    .collect();
                let mut reference = Reference::new(unlimited);
                for unknown in ["u0", "u1", "u2"] {
                    let Some(Bind::Declarer(steps)) = probe.bindings.get(unknown) else {
                        panic!("seed {seed}: the unknown {unknown} is a place")
                    };
                    let place = path(ON_TRIAL_ROOT, steps.iter().cloned());
                    let answered = reference.answer(&place).expect("the design is valid");
                    assert_eq!(answered.outcome, reads_the_probe, "seed {seed}: {place:?}");
                }
            }
        }
    }

    /// The on-trial feature draws from a stream of its own, under a root of
    /// its own, so a case drawn with it on, its draws taken out, is the
    /// case drawn with it off: turning it on shifts no other feature's
    /// draws.
    #[test]
    fn with_on_trial_on_the_other_features_draw_as_they_do_with_it_off() {
        let off = Features {
            on_trial: false,
            ..Features::every()
        };
        let drawn = |key: &Key| match key {
            Key::Named(name) => name.starts_with(PREFIX),
            Key::Root(name) => is_on_trial_root(name),
            Key::Limit(_) => false,
        };
        for (seed, case) in gate_cases() {
            let under_root = |path: &ModelPath| is_on_trial_root(&path.root);
            assert_eq!(
                case.without(drawn, under_root),
                generate(seed, off, GATE_EVENTS),
                "seed {seed}"
            );
        }
    }

    #[test]
    fn the_reference_finds_every_gate_case_valid() {
        for (seed, case) in gate_cases() {
            assert_eq!(first_invalid(&case), None, "seed {seed}");
        }
    }
}
