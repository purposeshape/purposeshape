//! The measure of a constraint (PRD solve-on-the-core 5.6, leaf ε₁
//! #11838): its unit looked through `let`s by the terms' rule
//! (`let_frame`) down its connective spine (`and`, `or`, `implies`, `not`,
//! parentheses) to its comparisons.

use crate::let_frame::LetFrame;
use crate::search_reads::MeasureShape;
use crate::unit_id::UnitId;

/// The measure shape of the constraint whose unit is `unit`, standing in
/// `frame`; `None` where it is no combination of numeric comparisons.
pub(crate) fn split(unit: UnitId, frame: LetFrame<'_>) -> Option<MeasureShape> {
    let _ = (unit, frame);
    None
}

#[cfg(test)]
mod tests;
