//! A session's account: the part of its history that a later verdict
//! (P1 to P8, nothing done, R0 to R7) or the moves offered next read, each
//! request and snapshot named canonically, so that two histories reaching
//! the same situation have the same account. Each part is reduced beside
//! the state it reduces (`Driver::account`, `WorkCheck::account`,
//! `RunsCheck::account`); what only counts read, `reached::Census` among
//! it, is left out. Two sessions whose cores are in one state and whose
//! accounts are equal show alike under every continuation, with requests
//! and snapshots named alike.

use std::collections::BTreeMap;
use std::hash::{Hash, Hasher};

use reify_eval_core::Hash128;

use super::driver::{Driver, DriverAccount, kinds_counted};
use super::family::SnapshotNo;
use super::moves::{Move, RequestNo};
use super::runs::{RunsAccount, RunsCheck};
use super::work::{WorkAccount, WorkCheck};
use crate::toy;

/// What a later verdict, or the moves offered next, read of a session.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Account {
    driver: DriverAccount,
    work: WorkAccount,
    runs: Option<RunsAccount>,
}

impl Account {
    /// The account of the session `driver` plays, judged by `work` and
    /// `runs`. None while a section may be running on a plain design, whose
    /// boxes the checks read, or while the kernel's thread may change what
    /// the driver's account holds (`Driver::kernel_thread_may_change_the_account`):
    /// what it holds by then is how far that thread has got, not the
    /// session's history. None too where the run checks have none.
    pub fn of(driver: &Driver, work: &WorkCheck, runs: &RunsCheck) -> Option<Self> {
        let boxes_may_be_made = driver.family().design.is_plain() && driver.sections_may_run();
        if boxes_may_be_made || driver.kernel_thread_may_change_the_account() {
            return None;
        }
        let names = Names::of(driver);
        let runs = match driver.logs_runs() {
            true => Some(runs.account(driver, &names)?),
            false => None,
        };
        Some(Self {
            driver: driver.account(&names),
            work: work.account(driver, &names),
            runs,
        })
    }

    /// The account in 16 bytes, as a record of states seen keeps it.
    pub fn digest(&self) -> u128 {
        let mut written = Written::default();
        self.hash(&mut written);
        Hash128::of_bytes(&written.0).as_u128()
    }
}

/// A snapshot as an account names it: by the place of its inputs among
/// those of every snapshot the session made, in their order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SnapshotName(usize);

/// A request as an account names it: by its place, in the order opened,
/// among the requests the host has not ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RequestName(usize);

/// The canonical names of one session's snapshots and of the requests its
/// host has not ended.
pub struct Names {
    snapshots: Vec<SnapshotName>,
    requests: BTreeMap<RequestNo, RequestName>,
}

impl Names {
    pub fn of(driver: &Driver) -> Self {
        let made = driver.made();
        let mut in_order: Vec<SnapshotNo> = (0..made.count()).map(SnapshotNo).collect();
        in_order.sort_by_key(|snapshot| made.inputs(*snapshot));
        let mut snapshots = vec![SnapshotName(0); made.count()];
        for (place, snapshot) in in_order.into_iter().enumerate() {
            snapshots[snapshot.0] = SnapshotName(place);
        }
        let unended = driver.unended().into_iter().enumerate();
        let requests = unended.map(|(place, request)| (request, RequestName(place)));
        Self {
            snapshots,
            requests: requests.collect(),
        }
    }

    pub fn snapshot(&self, snapshot: SnapshotNo) -> SnapshotName {
        self.snapshots[snapshot.0]
    }

    /// `step` with each request and snapshot it names numbered by its
    /// name, so that two sessions of one account name it alike.
    pub fn named(&self, step: Move) -> Move {
        let request = |request| RequestNo(self.request(request).0);
        step.renumbered(request, |snapshot| SnapshotNo(self.snapshot(snapshot).0))
    }

    /// The move `named` names, as `named` gives it, in this session's
    /// numbering.
    ///
    /// # Panics
    ///
    /// If it names a request or snapshot this session has no such name for.
    pub fn numbered(&self, named: Move) -> Move {
        let request = |name: RequestNo| {
            let found = self.requests.iter().find(|(_, of)| of.0 == name.0);
            let found = found.map(|(request, _)| *request);
            found.unwrap_or_else(|| panic!("no request is named {}", name.0))
        };
        let snapshot = |name: SnapshotNo| {
            let found = self.snapshots.iter().position(|of| of.0 == name.0);
            SnapshotNo(found.unwrap_or_else(|| panic!("no snapshot is named {}", name.0)))
        };
        named.renumbered(request, snapshot)
    }

    /// `request`'s name, unless the host has ended it.
    pub fn unended(&self, request: RequestNo) -> Option<RequestName> {
        self.requests.get(&request).copied()
    }

    /// # Panics
    ///
    /// If the host has ended `request`: an account names none such.
    pub fn request(&self, request: RequestNo) -> RequestName {
        let named = self.requests.get(&request).copied();
        named.unwrap_or_else(|| panic!("{request} is ended, and an account names it"))
    }
}

/// The work a core did since a reading of its work, as an account holds
/// it: the body runs of each kind counted, in the order `kinds_counted`
/// gives them, and of those the bodies dropped for want of a demanded
/// path, which R7 reads; the store lookups and the paths resolved. The
/// index entries touched are left out: only a measure reads them.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Spent {
    runs: Vec<u64>,
    set_aside: Vec<u64>,
    lookups: u64,
    resolved: u64,
}

impl Spent {
    /// What `driver`'s core did since `before`.
    pub fn since(driver: &Driver, before: &toy::Work) -> Self {
        let spent = driver.counts().work.since(before);
        let runs = kinds_counted().into_iter().map(|kind| spent.runs_of(kind));
        let set_aside = kinds_counted()
            .into_iter()
            .map(|kind| spent.set_aside_of(kind));
        Self {
            runs: runs.collect(),
            set_aside: set_aside.collect(),
            lookups: spent.lookups,
            resolved: spent.resolved,
        }
    }
}

/// The bytes a value writes through `Hash`, kept to be hashed whole.
#[derive(Default)]
struct Written(Vec<u8>);

impl Hasher for Written {
    fn write(&mut self, bytes: &[u8]) {
        self.0.extend_from_slice(bytes);
    }

    fn finish(&self) -> u64 {
        let whole = Hash128::of_bytes(&self.0).as_u128();
        u64::try_from(whole >> 64).expect("the upper half of 128 bits fits 64")
    }
}

mod tests {
    use super::Account;
    use crate::snapshot_function::driver::Driver;
    use crate::snapshot_function::families::{
        a_measure_over_a_shape, two_cells_one_reading_the_other,
    };
    use crate::snapshot_function::family::{Family, SnapshotNo};
    use crate::snapshot_function::judge::judged;
    use crate::snapshot_function::meaning::Meaning;
    use crate::snapshot_function::moves::{Allowed, LOWEST, Move, On, RequestNo, Step};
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
        let at_rest = "no section is running after the last move";
        Account::of(&driver, &work, &runs).expect(at_rest)
    }

    /// The open of a request for the demand under `label` on `on`, with
    /// `budget`.
    fn open_on(family: &Family, on: On, label: &str, budget: Allowed) -> Move {
        Move::Open {
            on,
            demand: family.demand_labelled(label),
            priority: LOWEST,
            budget,
        }
    }

    /// The open of a request for the demand under `label` on the initial
    /// snapshot, with no budget.
    fn open(family: &Family, label: &str) -> Move {
        open_on(family, On::Held(SnapshotNo(0)), label, Allowed::Unbounded)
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
        let on_a = open_on(&family, a_is_2, "[x]", Allowed::Unbounded);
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
        let x_within = open_on(&family, On::Held(SnapshotNo(0)), "[x]", Allowed::Paths(100));
        let [with, without] =
            assert_two_accounts(&family, &[x, x_within, Move::Run], &[x, x, Move::Run]);
        assert_eq!((with.work, with.runs), (without.work, without.runs));
    }

    /// The first request with a budget has been live beside another on its
    /// snapshot or never has: the first is held to its budget as the second
    /// is not (P4), though the request beside it is long ended.
    #[test]
    fn a_first_request_with_a_budget_that_shared_its_snapshot_has_another_account_than_one_that_did_not()
     {
        let family = two_cells_one_reading_the_other();
        let x = open(&family, "[x]");
        let x_within = open_on(&family, On::Held(SnapshotNo(0)), "[x]", Allowed::Paths(100));
        let [shared, alone] = assert_two_accounts(
            &family,
            &[x_within, x, Move::Run, end(1)],
            &[x_within, Move::Run],
        );
        assert_ne!(shared.driver, alone.driver);
    }

    /// Two requests for [x], one with a time budget the host's clock has
    /// passed or has not while it was owed x; and one owed nothing as the
    /// clock moved on, which spends nothing.
    #[test]
    fn the_ticks_a_request_waited_are_in_the_account_and_no_others() {
        let family = two_cells_one_reading_the_other();
        let within = |ticks| open_on(&family, On::Held(SnapshotNo(0)), "[x]", ticks);
        let (timed, x) = (within(Allowed::Ticks(5)), open(&family, "[x]"));
        let [waited, not] = assert_two_accounts(
            &family,
            &[timed, Move::Tick, Move::Run],
            &[timed, Move::Run],
        );
        assert_ne!(waited.driver, not.driver);
        assert_one_account(
            &family,
            &[timed, Move::Run, Move::Tick],
            &[timed, Move::Run],
        );
        assert_one_account(&family, &[x, Move::Tick, Move::Run], &[x, Move::Run]);
    }

    /// No `Wait` has taken the wake, so the next is to return at once.
    #[test]
    fn a_wake_no_wait_has_taken_is_in_the_account() {
        let family = two_cells_one_reading_the_other();
        let x = open(&family, "[x]");
        let [woken, not] =
            assert_two_accounts(&family, &[x, Move::Wake, Move::Run], &[x, Move::Run]);
        assert_ne!(woken.driver, not.driver);
    }

    #[test]
    fn a_session_that_took_demand_away_has_another_account_than_one_that_took_none() {
        let family = two_cells_one_reading_the_other();
        let x = open(&family, "[x]");
        let [ended, none_ended] =
            assert_two_accounts(&family, &[x, x, Move::Run, end(1)], &[x, Move::Run]);
        assert_eq!(ended.driver, none_ended.driver);
    }

    #[test]
    fn while_a_section_may_be_running_on_a_plain_design_there_is_no_account() {
        let family = a_measure_over_a_shape();
        let mut driver = Driver::logged(&family);
        let (work, runs) = (WorkCheck::default(), RunsCheck::default());
        driver.play(Step::Move(open(&family, "[m]")));
        assert!(Account::of(&driver, &work, &runs).is_some());
        driver.play(Step::Move(Move::Turn));
        assert!(driver.sections_may_run());
        assert!(Account::of(&driver, &work, &runs).is_none());
    }

    /// A box is made only over a turn, a wait or a run at which a demand
    /// that needs it is held, so no two sessions that pass differ in the
    /// boxes made alone: these differ in the run too, and the boxes are
    /// what tells their work checks' accounts apart. After a turn alone the
    /// sections that make the boxes are running, and there is no account.
    #[test]
    fn a_session_whose_kernel_made_a_box_has_another_account_than_one_whose_made_none() {
        let family = a_measure_over_a_shape();
        let m = open(&family, "[m]");
        let [made, none_made] = assert_two_accounts(&family, &[m, Move::Run], &[m]);
        assert_ne!(made.work, none_made.work);
    }
}
