//! Which placements a shape handed down to a sub is re-expressed by
//! (docs/prds/geometry-on-the-core.md 5.5, Q22). A geometry argument is
//! written in the frame of its writer and read in the frame of the instance
//! whose parameter it is for, so it is placed by the inverse of the `at` of
//! each sub in between: of the sub whose braces it is written in, then, for
//! one written by path ([`crate::handed_arguments`], introduced by #13204),
//! of each sub the path passes through. They are listed outermost first, the
//! order they are taken off in, which leaves the innermost's inverse
//! outermost.
//!
//! Which subs are written with `at` is known from the declarations alone,
//! and each placement is a cell, so a way down ([`WayDown`]) holds names and
//! no value: a [`HandedPlacement`] says where the cell is from the two
//! places the argument itself is read through, the instance its braces are
//! written on and that instance's writer. A sub with no `at` adds no
//! placement, but the way records it, since a placed sub below it is reached
//! through its name.
//!
//! [`crate::handed_down`] reads the cells and places the value.

use reify_core::PathName;
use reify_eval_source::{Argument, is_geometry_type};

/// Where the placement cell of one sub on an argument's way down is.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum HandedPlacement {
    /// The placement of this sub, whose braces the argument is written in,
    /// a cell of the writer.
    AtWriter(PathName),
    /// The placement of the sub `sub`, reached from the instance the
    /// argument's braces are written on through the subs `through`,
    /// outermost first: a cell of the last of them, or of that instance
    /// where there is none.
    BelowBraces {
        through: Vec<PathName>,
        sub: PathName,
    },
}

/// How far an argument has been handed down: the subs it has entered below
/// the instance its braces are written on, and the placements on its way,
/// each outermost first.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct WayDown {
    entered: Vec<PathName>,
    placements: Vec<HandedPlacement>,
}

impl WayDown {
    /// The way of an argument at the instance its braces are written on,
    /// whose sub's name is `placed` where that sub is written with `at`.
    pub(crate) fn from_braces_of(placed: Option<&PathName>) -> Self {
        Self {
            entered: Vec::new(),
            placements: placed
                .cloned()
                .map(HandedPlacement::AtWriter)
                .into_iter()
                .collect(),
        }
    }

    /// The way on into `sub`, a sub of the instance this one has reached.
    pub(crate) fn entering(&self, sub: &PathName) -> Self {
        let mut way = self.clone();
        way.entered.push(sub.clone());
        way
    }

    /// The same way, the sub it entered last being written with `at`.
    ///
    /// # Panics
    ///
    /// If it has entered none.
    pub(crate) fn sub_is_placed(mut self) -> Self {
        let (sub, through) = self
            .entered
            .split_last()
            .expect("a way is told of the sub it has just entered");
        self.placements.push(HandedPlacement::BelowBraces {
            through: through.to_vec(),
            sub: sub.clone(),
        });
        self
    }

    /// The placements on the way, outermost first.
    pub(crate) fn placements(&self) -> &[HandedPlacement] {
        &self.placements
    }
}

/// Whether `argument` may give a shape, or a list, set, keyed value or
/// option of them: its parameter's declared type is geometry, or is not
/// known, as for a path through a sub of a generic definition. What such an
/// argument is re-expressed as is decided by its value.
pub(crate) fn may_be_a_shape(argument: &Argument) -> bool {
    argument
        .parameter_type
        .as_ref()
        .is_none_or(is_geometry_type)
}

#[cfg(test)]
mod tests {
    use reify_core::PathName;

    use super::{HandedPlacement, WayDown};

    fn name(text: &str) -> PathName {
        PathName::new(text).expect("an identifier")
    }

    /// The placements on the way from the braces of the sub `h`, through
    /// `m`, written with no `at`, into `leaf`; `h` and `leaf` each written
    /// with one where `h` and `leaf` say.
    fn placements(h: bool, leaf: bool) -> Vec<HandedPlacement> {
        let braces = name("h");
        let way = WayDown::from_braces_of(h.then_some(&braces))
            .entering(&name("m"))
            .entering(&name("leaf"));
        let way = if leaf { way.sub_is_placed() } else { way };
        way.placements().to_vec()
    }

    /// Outermost first, a sub below the braces reached through each sub in
    /// between, placed or not.
    #[test]
    fn a_way_lists_the_placement_of_each_placed_sub_it_enters() {
        let at_h = HandedPlacement::AtWriter(name("h"));
        let at_leaf = HandedPlacement::BelowBraces {
            through: vec![name("m")],
            sub: name("leaf"),
        };
        assert_eq!(placements(true, true), [at_h.clone(), at_leaf.clone()]);
        assert_eq!(placements(false, true), [at_leaf]);
        assert_eq!(placements(true, false), [at_h]);
        assert_eq!(placements(false, false), []);
    }
}
