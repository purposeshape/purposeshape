//! The units a search reads under a trial (PRD solve-on-the-core 5.6, leaf
//! ε₁ #11838): a measure beside each constraint that has one, and a unit per
//! term of each objective, built after the affect pass and appended to the
//! definition whose units the table's units are.

use crate::definition_list::Definition;

/// Records the measure and term units of every table of `definitions`,
/// braces tables included; the definitions they write may be `stdlib`'s.
pub(crate) fn record(definitions: &mut [Definition], stdlib: &[Definition]) {
    let _ = (definitions, stdlib);
}

#[cfg(test)]
mod tests;
