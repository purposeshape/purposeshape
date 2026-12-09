//! How the opener reads (design 5.3), as two values that vary apart: the
//! order the reads are made in, which is the order of the opener's
//! constraint bindings and so a change of the design; and which opener
//! reads them, which is the kind registered as the opener in the core
//! under test.

use reify_eval_core::{Core, Store};

use crate::probe::Probe;
use crate::sequences::design::ModelPath;
use crate::sequences::session::core_with_probe;

use super::template::shown;

/// The order the opener makes a family's reads in.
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

    /// `reads`, a family's in order, in this reading's order.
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

/// The kind registered as the opener in the core under test.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Opener {
    /// The probe (`crate::probe`): every read of every trial, logged.
    Probe,
}

impl Opener {
    /// The core under test: every honest toy kind and this opener, in the
    /// debug mode, on an ungated toy kernel and an empty store.
    pub fn core(self) -> Core {
        match self {
            Opener::Probe => core_with_probe::<Probe>(Store::default()),
        }
    }

    pub fn in_words(self) -> &'static str {
        match self {
            Opener::Probe => "the probe",
        }
    }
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
