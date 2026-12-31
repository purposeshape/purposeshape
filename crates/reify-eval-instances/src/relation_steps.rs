//! A count, in unit tests only, of the steps taken over a problem's
//! relation: one for each entry of one of its lists looked at, filed or
//! looked up. What M joined unknowns list is M squared big, so a scan of
//! such a list for each of its entries is a defect no test of one look-up
//! shows; a new loop over a relation's lists counts its steps here. Outside
//! unit tests a step is nothing.

#[cfg(test)]
use std::cell::Cell;

#[cfg(test)]
thread_local! {
    /// The steps this thread has taken.
    static TAKEN: Cell<u64> = const { Cell::new(0) };
}

/// Counts one step.
#[inline]
pub(crate) fn step() {
    #[cfg(test)]
    TAKEN.with(|taken| taken.set(taken.get() + 1));
}

/// Whether `list` holds `item`, one step for each entry looked at.
pub(crate) fn holds<T: PartialEq>(list: &[T], item: &T) -> bool {
    list.iter().inspect(|_| step()).any(|held| held == item)
}

/// What `run` gives, and the steps it took.
#[cfg(test)]
pub(crate) fn taken_by<T>(run: impl FnOnce() -> T) -> (T, u64) {
    let before = TAKEN.with(Cell::get);
    let given = run();
    (given, TAKEN.with(Cell::get) - before)
}

/// Asserts that `what`, which takes `steps(m)` steps over the relation of m
/// joined unknowns, costs what that relation lists. What it lists grows 16
/// times from m = 8 to m = 32, and a scan of a list for each of its entries
/// was measured to grow the steps 40 times or more; 24 lies between (the
/// sizes and the bound of reify-eval-source's
/// `listing_every_place_of_a_chain_costs_what_it_lists`). A path that takes
/// no step at all fails too, since nothing would be measured.
#[cfg(test)]
pub(crate) fn assert_costs_what_is_listed(what: &str, steps: impl Fn(usize) -> u64) {
    let [small, middle, large] = [8, 16, 32].map(steps);
    assert!(
        small > 0 && large <= 24 * small,
        "{what} takes {small}, {middle} and {large} steps for 8, 16 and 32 unknowns"
    );
}
