//! The two-places test applied to growth (contract 5.3): a result is stored
//! under its content and an identical instance finds it, so instances asked
//! one after another cost no more than one does. Asked together, they are
//! measured and printed, but their cost is not asserted: it waits on the
//! core's joining a run in flight (#10570). Every measurement prints its
//! row of the report's table.

use reify_eval_instances::HostAnswer;

use crate::measurement::{Asking, Measurement, TABLE_HEAD, measure, row, sizes};
use crate::models::Model;

fn assert_summarised(model: Model, n: usize, measurement: &Measurement) {
    assert!(
        matches!(measurement.summary, Ok(HostAnswer::Summary(_))),
        "{} at N={n}: the root's summary is a summary, not {:?}",
        model.name(),
        measurement.summary
    );
}

/// `model` at `n` asked one after another, after asking it together too
/// and checking the root's summary does not depend on how it was demanded;
/// both rows printed.
fn measured(model: Model, n: usize) -> Measurement {
    let one_after_another = measure(model, n, Asking::OneAfterAnother);
    let together = measure(model, n, Asking::Together);
    println!(
        "{}",
        row(model, n, Asking::OneAfterAnother, &one_after_another)
    );
    println!("{}", row(model, n, Asking::Together, &together));
    assert_summarised(model, n, &one_after_another);
    assert_eq!(
        together.summary,
        one_after_another.summary,
        "{} at N={n}: the root's summary asked together, against one after another",
        model.name()
    );
    one_after_another
}

/// N identical subs, and a collection of N identical elements, each
/// instance's summary asked in a request of its own and then the root's,
/// run the bodies of each kind as often as N = 1 does.
#[test]
fn n_identical_instances_asked_one_after_another_cost_the_body_runs_of_one() {
    println!("{TABLE_HEAD}");
    for model in [Model::IdenticalSubs, Model::Collection] {
        let one = measured(model, 1);
        for n in sizes() {
            let many = measured(model, n);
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

/// N equal values `Part(t: 3mm)`, each made at a site of its own, with each
/// one's area read and its made instance's summary asked in a request of
/// its own before the root's, store as many results of the made value's
/// kinds, and run as many of their bodies, as N = 1 does. Each area is read
/// from a different member, so the readers are N computations, and their
/// cells are not counted here.
#[test]
fn equal_values_made_at_n_sites_are_one_stored_result() {
    println!("{TABLE_HEAD}");
    let model = Model::MadeValues;
    let one = measured(model, 1);
    for n in sizes() {
        let many = measured(model, n);
        for kind in [
            "instances.instance",
            "instances.as-value",
            "instances.made-list",
        ] {
            assert_eq!(
                many.stored.of_kind(kind),
                one.stored.of_kind(kind),
                "{} at N={n}: stored results of {kind} {}, at N=1 {}",
                model.name(),
                many.stored.of_kind(kind),
                one.stored.of_kind(kind)
            );
            assert_eq!(
                many.counts.body_runs.of_kind(kind),
                one.counts.body_runs.of_kind(kind),
                "{} at N={n}: body runs of {kind} {}, at N=1 {}",
                model.name(),
                many.counts.body_runs.of_kind(kind),
                one.counts.body_runs.of_kind(kind)
            );
        }
    }
}
