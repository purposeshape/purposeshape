//! `reify check` never reports a design proven infeasible when a square root
//! sits in a conditional's branch that no fitting value takes
//! (`root_in_an_untaken_branch.ri`: every r from 2 to 4 fits). The solve's own
//! verdict on the auto, solved or not uniquely determined, is not this
//! member's subject; that the check reached the conditional constraint is, so
//! the absence below cannot pass on a fixture that stopped compiling.

use crate::common;

/// The conditional constraint's label, which the check's report names
/// whatever its status (OK, VIOLATED or INDETERMINATE).
const CONDITIONAL_CONSTRAINT: &str = "Asm#constraint[1]";

#[test]
fn check_does_not_prove_infeasible_a_root_in_a_branch_no_fitting_value_takes() {
    let (status, stdout, stderr) = common::run_subcommand(
        "check",
        &common::fixture_path("root_in_an_untaken_branch.ri"),
    );
    assert!(
        stdout.contains(CONDITIONAL_CONSTRAINT),
        "the check's report must name {CONDITIONAL_CONSTRAINT}, or the fixture never \
         reached the solve\nstatus: {status}\nstdout:\n{stdout}\nstderr:\n{stderr}"
    );
    assert!(
        !stdout.contains("proven infeasible") && !stderr.contains("proven infeasible"),
        "every r in [2, 4] fits, so no proof of infeasibility can hold\n\
         status: {status}\nstdout:\n{stdout}\nstderr:\n{stderr}"
    );
}
