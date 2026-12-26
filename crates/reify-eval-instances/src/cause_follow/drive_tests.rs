//! The one driver of the follower ([`super::drive`]) on its reads alone:
//! the reads a step asks of one kind go to the seam as one batch, in the
//! order first asked, and each answer goes back to the read that asked it.
//! What the follower asks is measured end to end by the walk tests and the
//! corpus runner's `gap` rows.

use reify_core::PathName;
use reify_eval_core::Step;

use super::{FollowerSeam, Got, ReadAs, Wanted, at_once, read_wanted};
use crate::core_seam::Read;
use crate::step_map;

fn member(name: &str) -> Step {
    step_map::member(&PathName::new(name).expect("an identifier"))
}

fn wanted(name: &str, read: ReadAs) -> Wanted {
    Wanted {
        at: vec![member(name)],
        read,
    }
}

/// A seam that records each batch it is asked, by the type read and the
/// first step of each node, and answers by that step's name: `absent`,
/// `undetermined`, else failed.
#[derive(Default)]
struct Recording {
    batches: Vec<(&'static str, Vec<Step>)>,
}

impl FollowerSeam for Recording {
    async fn read_each<T: reify_eval_core::Value>(&mut self, at: &[Vec<Step>]) -> Vec<Read<T>> {
        let firsts: Vec<Step> = at.iter().map(|steps| steps[0].clone()).collect();
        let read = firsts
            .iter()
            .map(|first| {
                if *first == member("absent") {
                    Read::Absent
                } else if *first == member("undetermined") {
                    Read::PresenceUndetermined(crate::cause::Class::Other)
                } else {
                    Read::Failed
                }
            })
            .collect();
        self.batches.push((std::any::type_name::<T>(), firsts));
        read
    }
}

/// Of four reads, two of a cell, one of a problem and one of a made list,
/// the seam is asked three batches, the cells' together, each kind in the
/// order first asked; each answer is the one its own read gave.
#[test]
fn the_reads_of_one_kind_are_one_batch_and_each_answer_goes_back_to_its_read() {
    let asked = [
        wanted("absent", ReadAs::Cell),
        wanted("undetermined", ReadAs::Problem),
        wanted("failed", ReadAs::Cell),
        wanted("undetermined", ReadAs::MadeList),
    ];
    let mut seam = Recording::default();
    let got = at_once(read_wanted(&asked, &mut seam));
    assert!(
        matches!(
            got[..],
            [
                Got::Absent,
                Got::PresenceUndetermined,
                Got::Failed,
                Got::PresenceUndetermined
            ]
        ),
        "{got:?}"
    );
    let kinds: Vec<(&str, Vec<Step>)> = seam
        .batches
        .into_iter()
        .map(|(kind, firsts)| (kind.rsplit("::").next().unwrap_or(kind), firsts))
        .collect();
    assert_eq!(
        kinds,
        [
            ("CellResult", vec![member("absent"), member("failed")]),
            ("Problem", vec![member("undetermined")]),
            ("MadeList", vec![member("undetermined")]),
        ]
    );
}

/// A future that is ready gives its output at once.
#[test]
fn a_ready_future_gives_its_output_at_once() {
    assert_eq!(at_once(async { 7 }), 7);
}

/// A future that waits is a defect of the seam that made it.
#[test]
#[should_panic(expected = "never waits")]
fn a_future_that_waits_panics() {
    at_once(std::future::pending::<()>());
}
