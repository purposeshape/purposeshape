//! How an opener makes its reads, in two ways that vary apart from each
//! other and from which opener reads (`openers`): the order of its
//! constraint bindings, which is a change of the design; and how its kind
//! walks them through its views, which is not.

use std::future::Future;

use reify_eval_core::{Cx, Ref, View};

use crate::probe::{Log, logged_trials, saw};
use crate::sequences::design::ModelPath;
use crate::toy::{self, Problem};

use super::template::shown;

/// The order the opener makes its reads in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Reading {
    InOrder,
    /// The reads last first.
    Reversed,
    /// Each read twice in a row: the second of each pair is replied to at
    /// once.
    Twice,
}

impl Reading {
    pub const EVERY: [Reading; 3] = [Reading::InOrder, Reading::Reversed, Reading::Twice];

    /// `reads`, in the family's order, in this reading's order.
    pub fn of(self, reads: &[ModelPath]) -> Vec<ModelPath> {
        match self {
            Reading::InOrder => reads.to_vec(),
            Reading::Reversed => reads.iter().rev().cloned().collect(),
            Reading::Twice => reads
                .iter()
                .flat_map(|read| [read.clone(), read.clone()])
                .collect(),
        }
    }

    pub fn in_words(self, reads: &[ModelPath]) -> String {
        let order = match self {
            Reading::InOrder => "every read in order",
            Reading::Reversed => "every read, last first",
            Reading::Twice => "every read twice in a row",
        };
        let reads: Vec<_> = self
            .of(reads)
            .iter()
            .enumerate()
            .map(|(at, read)| format!("c{at} = {}", shown(read)))
            .collect();
        format!("{order}: {}", reads.join(", "))
    }
}

/// How an opener's kind walks its reads through its views. Either way it
/// logs, per candidate in order and per constraint in order, what each
/// read gave, so that each view's reads are judged as the trial of its
/// candidate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Views {
    /// The probe's walk (`OneViewAtATime`).
    OneAtATime,
    /// `ViewsHeldTogether`.
    HeldTogether,
}

impl Views {
    pub fn in_words(self) -> &'static str {
        match self {
            Views::OneAtATime => {
                "one view at a time: each candidate's view opened, every constraint read \
                 through it, and closed before the next opens"
            }
            Views::HeldTogether => {
                "views held together: every candidate's view opened first, then the first \
                 constraint read through each view in turn, then the second through each"
            }
        }
    }
}

/// A walk of reads an opener's kind makes, as a type its kind takes.
pub trait WalkOfReads: 'static {
    /// Every constraint "c0", "c1", … up to `problem`'s number, read
    /// through the view of each of its candidates, which supposes the
    /// unknowns "u0", "u1", … to be the candidate's parts; logged per
    /// candidate, per constraint.
    fn logged(cx: &Cx, problem: &Problem) -> impl Future<Output = Log> + Send;
}

/// The probe's walk: each view closed before the next opens.
pub struct OneViewAtATime;

impl WalkOfReads for OneViewAtATime {
    async fn logged(cx: &Cx, problem: &Problem) -> Log {
        logged_trials(cx, problem).await
    }
}

/// Every candidate's view opened first; then the first constraint read
/// through each view in turn, then the second through each.
pub struct ViewsHeldTogether;

impl WalkOfReads for ViewsHeldTogether {
    async fn logged(cx: &Cx, problem: &Problem) -> Log {
        let views: Vec<View> = problem
            .candidates
            .iter()
            .map(|candidate| cx.suppose(toy::supposing(candidate)))
            .collect();
        read_through_each(&views, problem.constraints).await
    }
}

/// The constraints "c0", "c1", … up to `constraints`, the first read
/// through each of `views` in turn, then the second through each; logged
/// per view, per constraint.
pub async fn read_through_each(views: &[View<'_>], constraints: u64) -> Log {
    let mut log = vec![Vec::new(); views.len()];
    for index in 0..constraints {
        let constraint = Ref::binding(format!("c{index}"));
        for (row, view) in log.iter_mut().zip(views) {
            row.push(saw(view, &constraint).await);
        }
    }
    Log(log)
}

mod tests {
    use super::Reading;
    use crate::sequences::under_r::at;

    #[test]
    fn each_reading_orders_the_reads_of_a_family() {
        let reads = [at(&["x"]), at(&["y"])];
        let names = |reading: Reading| -> Vec<String> {
            reading.of(&reads).iter().map(super::shown).collect()
        };
        assert_eq!(names(Reading::InOrder), ["r/x", "r/y"]);
        assert_eq!(names(Reading::Reversed), ["r/y", "r/x"]);
        assert_eq!(names(Reading::Twice), ["r/x", "r/x", "r/y", "r/y"]);
    }
}
