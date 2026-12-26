//! What a walk reached, counted, so that a family whose designs stopped
//! reaching what it is about fails (`Family::must_reach`), and the line a
//! design or a family prints.

use std::collections::HashMap;

use reify_eval_instances::flat_problem::NotPlainBecause;

/// Every reason a constraint is left out, in the order counts print.
pub const REASONS: [NotPlainBecause; 7] = [
    NotPlainBecause::InnerSolve,
    NotPlainBecause::Count,
    NotPlainBecause::MadeInstance,
    NotPlainBecause::NotAnExpression,
    NotPlainBecause::Guarded,
    NotPlainBecause::OverElements,
    NotPlainBecause::OtherUnknown,
];

#[derive(Debug, Default, Clone)]
pub struct Reach {
    /// Parts walked, and of them those short of a group.
    pub parts: usize,
    pub short_of_group: usize,
    /// Parts of three unknowns.
    pub parts_of_three: usize,
    /// Comparisons whose difference was compared to the bit.
    pub comparisons: usize,
    /// Verdict states compared with the solver's acceptance.
    pub verdicts: usize,
    /// (point, auto) pairs that fit the plain constraints lying exactly on
    /// a side `derive_domains` gives.
    pub fitting_on_a_side: usize,
    /// (point, auto) pairs that fit lying strictly inside every side it
    /// gives.
    pub fitting_inside: usize,
    /// (point, auto) pairs that do not fit lying outside a side it gives.
    pub not_fitting_outside: usize,
    /// (point, constraint) pairs where a point fits through a constraint
    /// the trial leaves out there.
    pub left_out_by_the_trial: usize,
    /// (point, auto) pairs that fit inside the auto's base box, held to
    /// its composed ranges; and of them those on an edge of one.
    pub held_to_composed: usize,
    pub on_a_composed_edge: usize,
    /// Sides `derive_domains` gives.
    pub sides: usize,
    /// Integer ranges `int_range` gives.
    pub int_ranges: usize,
    /// Finite sides of the contracted box, and of them those on a side
    /// `derive_domains` does not give.
    pub contracted_sides: usize,
    pub contracted_only: usize,
    /// Parts `derive_domains` refutes.
    pub refuted: usize,
    /// Constraints left out, by why.
    pub left_out: HashMap<NotPlainBecause, usize>,
    pub unentered: usize,
    pub dependent_cells: usize,
    pub value_places: usize,
    /// Functions a flat problem holds.
    pub functions: usize,
    /// Constraints that the trials show varying with an unknown of a part.
    pub varying: usize,
    /// Points at which the probe walked a part through a trial.
    pub trial_points: usize,
    /// Comparisons whose sides were compared to the bit with the trial's.
    pub trial_sides: usize,
    /// Verdicts compared between the trial and the literal form.
    pub judges_compared: usize,
}

impl Reach {
    pub fn add(&mut self, other: &Reach) {
        self.parts += other.parts;
        self.short_of_group += other.short_of_group;
        self.parts_of_three += other.parts_of_three;
        self.comparisons += other.comparisons;
        self.verdicts += other.verdicts;
        self.fitting_on_a_side += other.fitting_on_a_side;
        self.fitting_inside += other.fitting_inside;
        self.not_fitting_outside += other.not_fitting_outside;
        self.left_out_by_the_trial += other.left_out_by_the_trial;
        self.held_to_composed += other.held_to_composed;
        self.on_a_composed_edge += other.on_a_composed_edge;
        self.sides += other.sides;
        self.int_ranges += other.int_ranges;
        self.contracted_sides += other.contracted_sides;
        self.contracted_only += other.contracted_only;
        self.refuted += other.refuted;
        for (because, count) in &other.left_out {
            *self.left_out.entry(*because).or_default() += count;
        }
        self.unentered += other.unentered;
        self.dependent_cells += other.dependent_cells;
        self.value_places += other.value_places;
        self.functions += other.functions;
        self.varying += other.varying;
        self.trial_points += other.trial_points;
        self.trial_sides += other.trial_sides;
        self.judges_compared += other.judges_compared;
    }

    pub fn left_out_for(&self, because: NotPlainBecause) -> usize {
        self.left_out.get(&because).copied().unwrap_or(0)
    }

    /// The counts in words.
    pub fn line(&self) -> String {
        let left_out: Vec<String> = REASONS
            .iter()
            .map(|because| format!("{because:?} {}", self.left_out_for(*because)))
            .collect();
        format!(
            "parts {} (short of a group {}, of three unknowns {}), varying {}; compared: \
             comparisons {}, verdicts {}; fitting on a side {}, inside {}, not fitting outside {}, \
             fitting through a constraint the trial leaves out {}, held to the composed ranges {} \
             (on an edge of one {}); sides {}, int ranges {}, \
             contracted sides {} (only by the contraction {}), refuted {}; left out: {}; \
             unentered {}, dependent cells {}, value places {}, functions {}; trial points {}, \
             sides compared with the trial {}, verdicts compared between the judges {}",
            self.parts,
            self.short_of_group,
            self.parts_of_three,
            self.varying,
            self.comparisons,
            self.verdicts,
            self.fitting_on_a_side,
            self.fitting_inside,
            self.not_fitting_outside,
            self.left_out_by_the_trial,
            self.held_to_composed,
            self.on_a_composed_edge,
            self.sides,
            self.int_ranges,
            self.contracted_sides,
            self.contracted_only,
            self.refuted,
            left_out.join(", "),
            self.unentered,
            self.dependent_cells,
            self.value_places,
            self.functions,
            self.trial_points,
            self.trial_sides,
            self.judges_compared
        )
    }
}
