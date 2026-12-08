//! The two-places test applied to growth (contract 5.3): a result is stored
//! under its content and an identical instance finds it, so instances asked
//! one after another cost no more than one does.

use reify_eval_instances::HostAnswer;

use crate::measurement::{Asking, Measurement, measure, sizes};
use crate::models::Model;

fn assert_summarised(model: Model, n: usize, measurement: &Measurement) {
    assert!(
        matches!(measurement.summary, Ok(HostAnswer::Summary(_))),
        "{} at N={n}: the root's summary is a summary, not {:?}",
        model.name(),
        measurement.summary
    );
}

/// N identical subs, and a collection of N identical elements, each
/// instance's summary asked in a request of its own and then the root's,
/// run the bodies of each kind as often as N = 1 does.
#[test]
fn n_identical_instances_cost_the_body_runs_of_one() {
    for model in [Model::IdenticalSubs, Model::Collection] {
        let one = measure(model, 1, Asking::OneAfterAnother);
        assert_summarised(model, 1, &one);
        for n in sizes() {
            let many = measure(model, n, Asking::OneAfterAnother);
            assert_summarised(model, n, &many);
            assert_eq!(
                many.counts.body_runs,
                one.counts.body_runs,
                "{} at N={n}: body runs {:?}, at N=1 {:?}",
                model.name(),
                many.counts.body_runs,
                one.counts.body_runs
            );
        }
    }
}
