//! The order an opener makes its reads in, which is the order of its
//! constraint bindings and so a change of the design. It varies apart
//! from which opener reads them (`openers`).

use crate::sequences::design::ModelPath;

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
