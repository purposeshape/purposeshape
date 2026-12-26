//! `reify check` never reports a design proven infeasible when a square root
//! sits in a conditional's branch that no fitting value takes
//! (`root_in_an_untaken_branch.ri`: every r from 2 to 4 fits). The solve's own
//! verdict on the auto, solved or not uniquely determined, is not this
//! member's subject.

use crate::common;

#[test]
fn check_does_not_prove_infeasible_a_root_in_a_branch_no_fitting_value_takes() {
    let (status, stdout, stderr) = common::run_subcommand(
        "check",
        &common::fixture_path("root_in_an_untaken_branch.ri"),
    );
    assert!(
        !stdout.contains("proven infeasible") && !stderr.contains("proven infeasible"),
        "every r in [2, 4] fits, so no proof of infeasibility can hold\n\
         status: {status}\nstdout:\n{stdout}\nstderr:\n{stderr}"
    );
}
