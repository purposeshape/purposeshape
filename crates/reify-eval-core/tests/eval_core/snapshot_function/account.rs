//! A session's account: the part of its history that a later verdict
//! (P1 to P8, nothing done, R0 to R7) or the moves offered next read, each
//! request and snapshot named canonically, so that two histories reaching
//! the same situation have the same account. Each part is reduced beside
//! the state it reduces (`Driver::account`, `WorkCheck::account`,
//! `RunsCheck::account`); what only counts read, `reached::Census` among
//! it, is left out. Two sessions whose cores are in one state and whose
//! accounts are equal show alike under every continuation, with requests
//! and snapshots named alike.


mod tests {
    use super::Account;
    use crate::snapshot_function::driver::Driver;
    use crate::snapshot_function::families::{
        a_measure_over_a_shape, two_cells_one_reading_the_other,
    };
    use crate::snapshot_function::family::{Family, SnapshotNo};
    use crate::snapshot_function::judge::judged;
    use crate::snapshot_function::meaning::Meaning;
    use crate::snapshot_function::moves::{Move, On, RequestNo, Step};
    use crate::snapshot_function::reached::Reached;
    use crate::snapshot_function::runs::RunsCheck;
    use crate::snapshot_function::work::WorkCheck;

    /// The account after `moves`, played on a logged core of `family` as
    /// a walk plays them, each step judged, the session not closed.
    fn account_after(family: &Family, moves: &[Move]) -> Account {
        let mut driver = Driver::logged(family);
        let (mut meaning, mut reached) = (Meaning::default(), Reached::default());
        let (mut work, mut runs) = (WorkCheck::default(), RunsCheck::default());
        let mut steps = Vec::new();
        for step in moves.iter().map(|played| Step::Move(*played)) {
            let played = driver.play(step);
            steps.push(step);
            let passes = "the session passes every check";
            judged(&played, &driver, &mut meaning).expect(passes);
            let worked = work.step(&played, &driver, &mut meaning, &mut reached, &steps);
            worked.expect(passes);
            let ran = runs.step(&played, &driver, &mut meaning, &mut reached, &steps);
            ran.expect(passes);
        }
        Account::of(&driver, &work, &runs)
    }

    /// The open of a request for the demand under `label` on `on`, with
    /// `budget`.
    fn open_on(family: &Family, on: On, label: &str, budget: Option<u64>) -> Move {
        Move::Open {
            on,
            demand: family.demand_labelled(label),
            budget,
        }
    }

    /// The open of a request for the demand under `label` on the initial
    /// snapshot, with no budget.
    fn open(family: &Family, label: &str) -> Move {
        open_on(family, On::Held(SnapshotNo(0)), label, None)
    }

    fn end(request: usize) -> Move {
        Move::End {
            request: RequestNo(request),
        }
    }

    /// Asserts that the sessions of `first` and `second` have one account,
    /// and one digest.
    fn assert_one_account(family: &Family, first: &[Move], second: &[Move]) {
        let (first, second) = (account_after(family, first), account_after(family, second));
        assert_eq!(first, second);
        assert_eq!(first.digest(), second.digest());
    }

    /// Asserts that the sessions of `first` and `second` have different
    /// accounts and digests; their accounts.
    fn assert_two_accounts(family: &Family, first: &[Move], second: &[Move]) -> [Account; 2] {
        let (first, second) = (account_after(family, first), account_after(family, second));
        assert_ne!(first, second);
        assert_ne!(first.digest(), second.digest());
        [first, second]
    }

    #[test]
    fn a_turn_that_left_the_core_idle_before_a_run_leaves_the_account_a_run_alone_leaves() {
        let family = two_cells_one_reading_the_other();
        let x = open(&family, "[x]");
        assert_one_account(&family, &[x, Move::Turn, Move::Run], &[x, Move::Run]);
    }

    #[test]
    fn requests_are_named_by_their_place_among_those_not_ended_so_which_was_ended_is_not_kept() {
        let family = two_cells_one_reading_the_other();
        let x = open(&family, "[x]");
        assert_one_account(
            &family,
            &[x, x, Move::Run, end(0)],
            &[x, x, Move::Run, end(1)],
        );
    }

    /// A request for [x] on the edit of a, run to rest and ended, a turn,
    /// and a request for [x] on that edit again: told x at once from the
    /// index the snapshot kept, or, where the host dropped the snapshot
    /// before the turn, which then dropped its index, not told it until a
    /// turn.
    #[test]
    fn a_live_request_told_x_has_another_account_than_one_not_told_it() {
        let family = two_cells_one_reading_the_other();
        let a_is_2 = On::Edited {
            from: SnapshotNo(0),
            edit: family.edit_labelled("a := 2"),
        };
        let on_a = open_on(&family, a_is_2, "[x]", None);
        let forget = Move::Forget {
            snapshot: SnapshotNo(1),
        };
        let [told, untold] = assert_two_accounts(
            &family,
            &[on_a, Move::Run, end(0), Move::Turn, on_a],
            &[on_a, Move::Run, end(0), forget, Move::Turn, on_a],
        );
        assert_ne!(told.driver, untold.driver);
        assert_eq!(told.work, untold.work);
    }

    #[test]
    fn a_request_with_a_paths_budget_has_another_account_than_one_without() {
        let family = two_cells_one_reading_the_other();
        let x = open(&family, "[x]");
        let x_within = open_on(&family, On::Held(SnapshotNo(0)), "[x]", Some(100));
        let [with, without] =
            assert_two_accounts(&family, &[x, x_within, Move::Run], &[x, x, Move::Run]);
        assert_eq!((with.work, with.runs), (without.work, without.runs));
    }

    #[test]
    fn a_session_that_took_demand_away_has_another_account_than_one_that_took_none() {
        let family = two_cells_one_reading_the_other();
        let x = open(&family, "[x]");
        let [ended, none_ended] =
            assert_two_accounts(&family, &[x, x, Move::Run, end(1)], &[x, Move::Run]);
        assert_eq!(ended.driver, none_ended.driver);
    }

    /// A box is made only over a turn, a wait or a run at which a demand
    /// that needs it is held, so no two sessions that pass differ in the
    /// boxes made alone: these differ in the turn too, and the boxes are
    /// what tells their work checks' accounts apart.
    #[test]
    fn a_session_whose_kernel_made_a_box_has_another_account_than_one_whose_made_none() {
        let family = a_measure_over_a_shape();
        let m = open(&family, "[m]");
        let [made, none_made] = assert_two_accounts(&family, &[m, Move::Turn], &[m]);
        assert_ne!(made.work, none_made.work);
    }
}
