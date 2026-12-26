//! The counts-pass check's seven families' designs, as they are, at the
//! values they list: they state nothing of their flat problems, so only
//! what the trials show and the solver's arithmetic says is held.

#[path = "../../counts_pass/families/argument.rs"]
mod argument;
#[path = "../../counts_pass/families/existence.rs"]
mod existence;
#[path = "../../counts_pass/families/expression.rs"]
mod expression;
#[path = "../../counts_pass/families/function.rs"]
mod function;
#[path = "../../counts_pass/families/gaps.rs"]
mod gaps;
#[path = "../../counts_pass/families/inner_unknown.rs"]
mod inner_unknown;
#[path = "../../counts_pass/families/ties.rs"]
mod ties;

use crate::case::Case;

pub fn cases() -> Vec<Case> {
    [
        expression::designs,
        existence::designs,
        argument::designs,
        inner_unknown::designs,
        function::designs,
        gaps::designs,
        ties::designs,
    ]
    .into_iter()
    .flat_map(|designs| designs())
    .map(Case::unstated)
    .collect()
}
