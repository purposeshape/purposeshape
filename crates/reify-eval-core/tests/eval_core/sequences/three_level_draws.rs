//! The generator's three-level feature: a root of its own holding a probe
//! (`crate::probe`) over n, a cell over the probe, and a collection
//! counting n whose element is a scope over a nested group of solves
//! (`nested_draws`). Under each trial of the probe the group's outer solve
//! follows the trial, and the solve of each element of its own collection
//! follows the outer solve's trials in turn: a view opened inside two
//! views (contract 6). The solve of the group's scope that reads nothing of
//! the outer unknown follows the probe's trial only, so the outer solve's
//! trials defer it to the probe's: deferred from inside two views. Read
//! straight under the probe's trial, an element's solve takes the outer
//! solve's answer in before its own view. With cycles on, at times the
//! group also holds the pair of solves reading each other's unknowns,
//! which loop under the probe's trial. Every place a view of the feature
//! supposes reads its opener (`requirement`).
//!
//! It draws from a stream of its own, its group from another, and names
//! its inputs apart from every other input, so turning the feature on
//! leaves every other feature's draws as they were. An edit may redraw the
//! probe's problem or make the group's own edit.

mod tests {
    use super::super::case::HostEvent;
    use super::super::design::{Key, ModelPath, path, root, step};
    use super::super::generator::{Features, GATE_EVENTS, gate_cases, generate};
    use super::super::reference::{Reference, Trial, first_invalid};
    use super::super::requirement::obeys;
    use super::{THREE_LEVEL_ROOT, drew, is_three_level_root};

    /// The probe of the three-level root.
    fn the_probe() -> ModelPath {
        path(THREE_LEVEL_ROOT, [step("probe")])
    }

    #[test]
    fn every_gate_case_declares_the_three_level_root_and_unbudgeted_evaluations_demand_its_probe()
    {
        let mut demanding = 0;
        for (seed, case) in gate_cases() {
            assert!(
                case.inputs.contains_key(&root(THREE_LEVEL_ROOT)),
                "seed {seed}: no three-level root"
            );
            let demands = |event: &HostEvent| {
                matches!(event, HostEvent::Evaluate { paths, budget: None, .. }
                    if paths.contains(&the_probe()))
            };
            demanding += usize::from(case.events.iter().any(demands));
        }
        assert!(
            demanding > 0,
            "no gate case demands the three-level probe in an unbudgeted Evaluate"
        );
    }

    /// Calls `each` with every trial the view-opener at `opener` ran in
    /// `reference`, and every trial nested in one at any depth, each with
    /// its opener and how many views deep it is, `depth` being the first
    /// trials'.
    fn each_nested_trial(
        reference: &Reference,
        opener: &ModelPath,
        depth: usize,
        each: &mut dyn FnMut(&ModelPath, &Trial, usize),
    ) {
        for trial in reference.trials(opener) {
            each(opener, trial, depth);
            for (inner, _) in trial.reference().openers_tried() {
                each_nested_trial(trial.reference(), inner, depth + 1, each);
            }
        }
    }

    #[test]
    fn every_trial_under_the_probe_obeys_the_requirement_on_kinds_and_some_is_three_views_deep() {
        let mut deepest = 0;
        for (seed, case) in gate_cases() {
            for (at, snapshot) in case.snapshots().into_iter().enumerate() {
                let mut reference = Reference::new(snapshot);
                reference.answer(&the_probe()).expect("the case is valid");
                let mut check = |opener: &ModelPath, trial: &Trial, depth: usize| {
                    assert!(
                        obeys(trial, opener),
                        "seed {seed}, snapshot {at}: a trial of {opener:?}, {depth} views deep"
                    );
                    deepest = deepest.max(depth);
                };
                each_nested_trial(&reference, &the_probe(), 1, &mut check);
            }
        }
        assert!(
            deepest >= 3,
            "no gate case reaches a trial three views deep under the probe"
        );
    }

    /// The three-level feature draws from streams of its own, under a root
    /// of its own, so a case drawn with it on, its draws taken out, is the
    /// case drawn with it off: turning it on shifts no other feature's
    /// draws.
    #[test]
    fn with_three_levels_on_the_other_features_draw_as_they_do_with_it_off() {
        let off = Features {
            three_levels: false,
            ..Features::every()
        };
        for (seed, case) in gate_cases() {
            let under_root = |path: &ModelPath| is_three_level_root(&path.root);
            assert_eq!(
                case.without(|key: &Key| drew(key), under_root),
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
