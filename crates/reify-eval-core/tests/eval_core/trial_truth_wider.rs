//! The wider walk of the trial-truth check (`trial_truth`): each family
//! walked as each kind of family over every filling, every problem read
//! every way and, in a solve family, every deciding list. It costs too
//! much for the task and merge gates, so it runs by hand with `--ignored`.
//! It is a module of its own at the top of the binary so that one
//! test-scoped filter names it. What it covers:
//! .claude/skills/eval-core-trial-truth/SKILL.md.

use crate::trial_truth::families::cells_over_the_unknowns;
use crate::trial_truth::gate::{
    CELLS_AS_A_PROBE_FAMILY, CELLS_AS_A_SOLVE_FAMILY, probe_wider, solve_wider, walked,
};
use crate::trial_truth::template::KindOfFamily;

#[test]
#[ignore = "wider trial-truth walk, minutes of CPU: run it with --ignored"]
fn a_probe_s_reads_over_cells_over_the_unknowns_are_the_truth_about_the_supposed_design() {
    walked(
        &cells_over_the_unknowns(),
        KindOfFamily::Probe,
        &probe_wider(),
        &CELLS_AS_A_PROBE_FAMILY,
    );
}

#[test]
#[ignore = "wider trial-truth walk, minutes of CPU: run it with --ignored"]
fn a_solve_s_trials_over_cells_over_the_unknowns_are_the_truth_about_the_decided_design() {
    walked(
        &cells_over_the_unknowns(),
        KindOfFamily::Solve,
        &solve_wider(),
        &CELLS_AS_A_SOLVE_FAMILY,
    );
}
