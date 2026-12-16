//! The check shown able to fail inside the test binary: the holders walk
//! judged against a model that leaves a holder out.

use super::breached::{Broken, When};
use super::held_by::{HeldBy, Holder, Move, Snap};
use super::holders;

/// Q7 fails where the model leaves out the store the host took, at the
/// first trim after every other holder has let go: the model says the
/// trim removes the box's result, and the record shows the box still held.
#[test]
fn q7_fails_after_the_trim_a_model_without_the_taken_store_says_lets_the_box_go() {
    let session = [
        Move::End(Snap::A),
        Move::DropValue(Snap::A),
        Move::End(Snap::B),
        Move::DropValue(Snap::B),
        Move::DropKeptAnswer,
        Move::TakeEvents,
        Move::Trim,
        Move::DropTakenStore,
        Move::Trim,
    ];
    let wrong = HeldBy::at_rest().without(Holder::TakenStore);

    let breached = holders::walk(&[session.to_vec()], wrong)
        .expect_err("Q7 fails against a model without the taken store");

    println!("{breached}");
    assert_eq!(breached.when, When::AfterMove(7), "after the first trim");
    let [Broken::HeldOtherwise(held)] = &breached.broken[..] else {
        panic!("only Q7 breaks: {breached}");
    };
    assert!(held.let_go.is_none(), "the box is still held: {breached}");
    assert_eq!(held.named, [], "the wrong model names no holder of it");
    assert!(
        breached
            .to_string()
            .contains("the model names no holder of it"),
        "the breach says so in words: {breached}"
    );
}
