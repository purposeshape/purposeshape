//! A walk: every session of a setup followed by 0 to N
//! offered moves, shortest first, each played on a core of its own and
//! closed by the probe, every step judged (P1 to P6, the work checks and
//! the run checks) and counted, and each session's moves held against what
//! they showed when its prefix was walked (P0). The first mismatch ends the
//! walk, so it is one of the shortest. A session whose state, its core's
//! fingerprint with its account, the walk met before with at least as many
//! moves left is played and judged but neither closed nor walked on: by
//! `merging`'s soundness test, it would show what that one showed.

use std::collections::{BTreeMap, BTreeSet};

use reify_eval_core::Builder;

use super::account::Account;
use super::driver::{Driver, Shown};
use super::family::Family;
use super::judge::{Mismatch, replayed};
use super::meaning::Meaning;
use super::moves::{Alphabet, Move, Step, in_words};
use super::reached::{Count, Reached};
use super::runs::Oracle;
use super::session::{Kinds, Session, State};
use crate::toy;

/// A family, the alphabet a host's moves are drawn from, the moves every
/// session starts with, which the alphabet must offer, the most moves a
/// session makes after them, and whether sessions of one state merge.
pub struct Walk {
    pub family: Family,
    pub alphabet: Alphabet,
    pub setup: Vec<Move>,
    pub longest: usize,
    pub merging: Merging,
}

/// Whether a walk merges the sessions that reach a state it met before.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Merging {
    /// A session whose state (`Session::state`) was met with at least as
    /// many moves left is played and judged, but neither closed nor walked
    /// on: every gate and wider walk whose alphabet offers no `Trim`
    /// (`gate_walk::GATE_MERGING`). Never where the alphabet offers `Trim`
    /// (`Walk::refuse_merging_a_trim`).
    States,
    /// Every session is closed and walked on: a walk whose alphabet offers
    /// `Trim`, and a test whose subject is the sessions themselves.
    Never,
}

/// The most moves left each state was met with.
pub struct StatesSeen<K> {
    most_left: BTreeMap<K, usize>,
}

impl<K> Default for StatesSeen<K> {
    fn default() -> Self {
        Self {
            most_left: BTreeMap::new(),
        }
    }
}

impl<K: Ord> StatesSeen<K> {
    /// Whether a session in state `state` with `left` moves left is walked
    /// on: unless the state was met with as many moves left or more. A
    /// state walked on is recorded with `left`.
    pub fn walks_on(&mut self, state: K, left: usize) -> bool {
        let seen = self.most_left.get(&state);
        if seen.is_some_and(|most| *most >= left) {
            return false;
        }
        self.most_left.insert(state, left);
        true
    }
}

impl Walk {
    /// # Panics
    ///
    /// Where the walk merges and its alphabet offers `Trim`: what a trim
    /// keeps turns on which allocation backs a value and who still holds
    /// it, which the fingerprint does not describe, so it promises nothing
    /// of a trim, and two sessions of one state may part at one.
    pub fn refuse_merging_a_trim(&self) {
        assert!(
            !(self.merging == Merging::States && self.alphabet.trim),
            "{}, {}: a walk whose alphabet offers a trim does not merge, since the \
             fingerprint promises nothing of a trim",
            self.family.name,
            self.alphabet.name
        );
    }

    /// Whether the walk plays the session of `moves`: it starts with the
    /// setup, has at most the longest number of moves after it, and each
    /// move after it is one the alphabet offers there.
    pub fn enumerates(&self, moves: &[Move]) -> bool {
        let (setup, longest) = (self.setup.as_slice(), self.longest);
        let Some(after) = moves.strip_prefix(setup) else {
            return false;
        };
        let mut driver = self.setup_played();
        for step in after {
            if !driver.offered(&self.alphabet).contains(step) {
                return false;
            }
            driver.play(Step::Move(*step));
        }
        after.len() <= longest
    }

    /// The moves the alphabet offers once the setup is played: the first
    /// move of each session but the setup alone.
    pub fn offered_after_setup(&self) -> Vec<Move> {
        self.setup_played().offered(&self.alphabet)
    }

    /// A core with every toy kind on which the setup has been played.
    fn setup_played(&self) -> Driver<'_> {
        let mut driver = Driver::new(&self.family, toy::with_every_kind());
        for step in &self.setup {
            driver.play(Step::Move(*step));
        }
        driver
    }
}

/// Walks `walk` on cores with every toy kind, their runs logged: what it
/// reached, or the first mismatch.
pub fn walk(walk: &Walk) -> Result<Reached, Box<Mismatch>> {
    walk_judging_runs(walk, walk.longest)
}

/// Walks `walk` as `walk` does, but logs and judges the runs only of the
/// sessions of at most `runs_judged` moves after the setup: a longer one is
/// played on cores with every toy kind, not logged, as `walk_on` plays it.
pub fn walk_judging_runs(walk: &Walk, runs_judged: usize) -> Result<Reached, Box<Mismatch>> {
    walked(walk, Kinds::Logged, runs_judged)
}

/// Walks `walk` on cores with the kinds `kinds` registers, their runs not
/// logged.
pub fn walk_on(walk: &Walk, kinds: fn() -> Builder) -> Result<Reached, Box<Mismatch>> {
    walked(walk, Kinds::Given(kinds), walk.longest)
}

fn walked(walk: &Walk, kinds: Kinds, runs_judged: usize) -> Result<Reached, Box<Mismatch>> {
    walk.refuse_merging_a_trim();
    let mut walker = Walker {
        walk,
        kinds,
        runs_judged,
        meaning: Meaning::default(),
        oracle: Oracle::of(&walk.family),
        reached: Reached::default(),
        replays: Replays::default(),
        seen: StatesSeen::default(),
    };
    sessions(&walk.setup, walk.longest, |moves| walker.session(moves))?;
    Ok(walker.reached)
}

/// Every session of `setup` followed by 0 to `longest` moves, shortest
/// first, each given to `visit`, which plays it and gives back the moves
/// offered after it.
pub fn sessions<E>(
    setup: &[Move],
    longest: usize,
    mut visit: impl FnMut(&[Move]) -> Result<Vec<Move>, E>,
) -> Result<(), E> {
    let mut of_this_length = vec![setup.to_vec()];
    for length in 0..=longest {
        let mut longer = Vec::new();
        for session in &of_this_length {
            let offered = visit(session)?;
            if length < longest {
                let each = offered.into_iter();
                longer.extend(each.map(|next| [session.as_slice(), &[next]].concat()));
            }
        }
        of_this_length = longer;
    }
    Ok(())
}

/// What a walk plays at one number of moves after its setup: its sessions,
/// and their distinct accounts, a session with no account counted as one
/// of its own.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Depth {
    pub sessions: u64,
    pub accounts: u64,
}

/// What a walk that merged the sessions of equal accounts could save:
/// for each number of moves after the setup, up to the walk's longest,
/// the sessions `walk` plays and their distinct accounts. Each session is
/// played and judged as the walk plays it, on cores with every toy kind,
/// their runs logged, but not closed, and no session is merged.
///
/// # Panics
///
/// On the first mismatch, which it prints: the walk itself fails there.
pub fn by_depth(walk: &Walk) -> Vec<Depth> {
    let mut accounts = vec![Accounts::default(); walk.longest + 1];
    let mut moves = walk.setup.clone();
    let (mut meaning, mut reached) = (Meaning::default(), Reached::default());
    let mut visit = |moves: &[Move]| {
        let _printed = PrintedIfPanicking {
            family: &walk.family,
            moves,
        };
        let mut session = Session::new(&walk.family, Kinds::Logged, moves.len());
        for step in moves {
            let played = session.play(Step::Move(*step), &mut meaning, &mut reached);
            played.unwrap_or_else(|mismatch| panic!("{mismatch}"));
        }
        let account = Account::of(&session.driver, &session.work, &session.runs);
        accounts[moves.len() - walk.setup.len()].note(account.map(|account| account.digest()));
        session.driver.offered(&walk.alphabet)
    };
    deeper(&mut moves, walk.setup.len() + walk.longest, &mut visit);
    accounts.iter().map(Accounts::depth).collect()
}

/// Visits the session of `moves` and every session it extends by offered
/// moves to at most `most` moves, depth first.
fn deeper(moves: &mut Vec<Move>, most: usize, visit: &mut impl FnMut(&[Move]) -> Vec<Move>) {
    let offered = visit(moves);
    if moves.len() == most {
        return;
    }
    for next in offered {
        moves.push(next);
        deeper(moves, most, visit);
        moves.pop();
    }
}

/// The accounts of the sessions at one depth.
#[derive(Clone, Default)]
struct Accounts {
    sessions: u64,
    digests: BTreeSet<u128>,
    with_none: u64,
}

impl Accounts {
    fn note(&mut self, digest: Option<u128>) {
        self.sessions += 1;
        match digest {
            Some(digest) => {
                self.digests.insert(digest);
            }
            None => self.with_none += 1,
        }
    }

    fn depth(&self) -> Depth {
        let distinct = u64::try_from(self.digests.len()).expect("a count fits u64");
        Depth {
            sessions: self.sessions,
            accounts: distinct + self.with_none,
        }
    }
}

struct Walker<'w> {
    walk: &'w Walk,
    kinds: Kinds,
    /// The most moves after the setup of a session played on `kinds`; a
    /// longer one is played on every toy kind, not logged.
    runs_judged: usize,
    meaning: Meaning,
    oracle: Oracle,
    reached: Reached,
    replays: Replays,
    seen: StatesSeen<State>,
}

impl Walker<'_> {
    /// Plays the session of `moves` and, unless it merges, closes it: the
    /// moves offered after it, none for a session merged, or the first
    /// mismatch.
    fn session(&mut self, moves: &[Move]) -> Result<Vec<Move>, Box<Mismatch>> {
        let Walk {
            family,
            alphabet,
            setup,
            longest,
            merging,
        } = self.walk;
        let _printed = PrintedIfPanicking { family, moves };
        let kinds = if moves.len() - setup.len() > self.runs_judged {
            Kinds::Given(toy::with_every_kind)
        } else {
            self.kinds
        };
        let mut session = Session::new(family, kinds, moves.len());
        let first = self.replays.of_prefix(moves, setup.len());
        let mut shown = Vec::new();
        for (at, step) in moves.iter().enumerate() {
            if at < setup.len() {
                offered_in_setup(&session.driver, alphabet, *step, at);
            }
            let played = session.play(Step::Move(*step), &mut self.meaning, &mut self.reached)?;
            if let Some(first) = first.and_then(|first| first.get(at)) {
                replayed(first, &played.shown()).map_err(|fault| session.mismatch(fault))?;
            }
            shown.push(played.shown());
        }
        self.reached.add(Count::Sessions, 1);
        let moved = u64::try_from(moves.len()).expect("a count fits u64");
        self.reached.add(Count::Moves, moved);
        let left = setup.len() + longest - moves.len();
        if *merging == Merging::States && !self.walks_on(&session, left) {
            self.reached.add(Count::StatesMerged, 1);
            return Ok(Vec::new());
        }
        let offered = session.driver.offered(alphabet);
        session.close(&mut self.meaning, &mut self.oracle, &mut self.reached)?;
        self.replays.keep(moves, shown);
        Ok(offered)
    }

    /// Whether `session`, with `left` moves left, is closed and walked on:
    /// unless its state was met with as many moves left or more. A session
    /// with no state always is.
    fn walks_on(&mut self, session: &Session, left: usize) -> bool {
        session
            .state()
            .is_none_or(|state| self.seen.walks_on(state, left))
    }
}

/// Panics unless `alphabet` offers `step`, the setup's move `at`, where
/// the setup makes it.
fn offered_in_setup(driver: &Driver, alphabet: &Alphabet, step: Move, at: usize) {
    assert!(
        driver.offered(alphabet).contains(&step),
        "the setup's move {} is not one the {} alphabet offers there: {step:?}",
        at + 1,
        alphabet.name
    );
}

/// What each session walked so far showed at each of its moves, kept while
/// a longer session can start with it (P0).
#[derive(Default)]
struct Replays {
    shown: BTreeMap<Vec<Move>, Vec<Shown>>,
    /// The length of the longest session kept.
    longest: usize,
}

impl Replays {
    /// What the session of `moves` less its last move showed, unless
    /// `moves` is the setup of `setup` moves alone.
    ///
    /// # Panics
    ///
    /// If that session was not walked: a walk is shortest first.
    fn of_prefix(&self, moves: &[Move], setup: usize) -> Option<&[Shown]> {
        let (_, prefix) = moves.split_last().filter(|_| moves.len() > setup)?;
        let shown = self.shown.get(prefix);
        Some(shown.expect("a session's prefix was walked before it"))
    }

    fn keep(&mut self, moves: &[Move], shown: Vec<Shown>) {
        if moves.len() > self.longest {
            self.longest = moves.len();
            let longest = self.longest;
            self.shown.retain(|kept, _| kept.len() + 1 >= longest);
        }
        self.shown.insert(moves.to_vec(), shown);
    }
}

/// Prints a session's moves if the thread panics while it is played, so
/// that a panic of the core, or of a check, names its session.
struct PrintedIfPanicking<'a> {
    family: &'a Family,
    moves: &'a [Move],
}

impl Drop for PrintedIfPanicking<'_> {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            return;
        }
        let steps: Vec<Step> = self.moves.iter().map(|step| Step::Move(*step)).collect();
        eprintln!("panicked in a session of {}:", self.family.name);
        for (at, step) in in_words(self.family, &steps).steps.iter().enumerate() {
            eprintln!("  {}. {step}", at + 1);
        }
    }
}

mod tests {
    use std::collections::BTreeSet;

    use reify_eval_core::{Builder, Cx, Kind, KindId, Outcome, Produced};

    use super::{
        Depth, Merging, StatesSeen, Walk, by_depth, sessions, walk, walk_judging_runs, walk_on,
    };
    use crate::sequences::seen::Seen;
    use crate::snapshot_function::driver::Driver;
    use crate::snapshot_function::families::{two_cells_apart, two_cells_one_reading_the_other};
    use crate::snapshot_function::gate;
    use crate::snapshot_function::family::{DemandId, EditId, Rule, SnapshotNo};
    use crate::snapshot_function::judge::{Check, Fault};
    use crate::snapshot_function::moves::{Allowed, Alphabet, LOWEST, Move, On, RequestNo, Step};
    use crate::snapshot_function::reached::Count;
    use crate::toy;

    #[test]
    fn the_sessions_of_a_length_are_every_sequence_of_that_many_offered_moves_shortest_first() {
        let (setup, offered) = ([Move::Run], [Move::Turn, Move::Wait]);
        let mut walked = Vec::new();
        let visit = |moves: &[Move]| {
            walked.push(moves.to_vec());
            Ok::<_, ()>(offered.to_vec())
        };
        sessions(&setup, 3, visit).expect("the visit never fails");
        assert_eq!(walked.len(), 1 + 2 + 4 + 8);
        let lengths: Vec<_> = walked.iter().map(Vec::len).collect();
        assert!(lengths.is_sorted(), "{lengths:?}");
        assert!(walked.iter().all(|session| session[..1] == setup));
        let of_three: BTreeSet<_> = walked.iter().filter(|session| session.len() == 4).collect();
        assert_eq!(of_three.len(), 8);
    }

    #[test]
    fn a_session_of_offered_moves_is_among_those_a_walk_enumerates() {
        let family = two_cells_one_reading_the_other();
        let alphabet = Alphabet::chain(&family);
        let [x, y] = [DemandId(0), DemandId(1)];
        let named = [
            Move::Open {
                on: On::Held(SnapshotNo(0)),
                demand: x,
                priority: LOWEST,
                budget: Allowed::Unbounded,
            },
            Move::Open {
                on: On::Edited {
                    from: SnapshotNo(0),
                    edit: EditId(0),
                },
                demand: y,
                priority: LOWEST,
                budget: Allowed::Unbounded,
            },
            Move::End {
                request: RequestNo(0),
            },
        ];
        let mut found = false;
        let visit = |moves: &[Move]| {
            found |= moves == named;
            let mut driver = Driver::new(&family, toy::with_every_kind());
            for step in moves {
                driver.play(Step::Move(*step));
            }
            Ok::<_, ()>(driver.offered(&alphabet))
        };
        sessions(&[], named.len(), visit).expect("the visit never fails");
        assert!(found);
        let walk = Walk {
            alphabet,
            family,
            setup: named[..1].to_vec(),
            longest: 2,
            merging: Merging::States,
        };
        assert!(walk.enumerates(&named));
        assert!(!walk.enumerates(&named[1..]), "no setup");
        let too_long = [&named[..], &[Move::Run]].concat();
        assert!(!walk.enumerates(&too_long), "too long");
        let ended_twice = [named[0], named[2], named[2]];
        assert!(!walk.enumerates(&ended_twice), "an end not offered");
    }

    #[test]
    fn after_an_empty_setup_the_opens_on_the_first_snapshot_are_offered_and_after_one_a_run() {
        let family = two_cells_apart();
        let alphabet = Alphabet {
            most_live: 2,
            ..Alphabet::budgets(&family)
        };
        let budgets = &alphabet.budgets;
        let each_demand = family.demand_ids().flat_map(|demand| {
            budgets.iter().map(move |budget| Move::Open {
                on: On::Held(SnapshotNo(0)),
                demand,
                priority: LOWEST,
                budget: *budget,
            })
        });
        let every_open: BTreeSet<Move> = each_demand.collect();
        let walk = Walk {
            family,
            alphabet,
            setup: Vec::new(),
            longest: 1,
            merging: Merging::States,
        };
        let first = walk.offered_after_setup();
        assert_eq!(
            first.len(),
            15,
            "three demands, five budgets each: {first:?}"
        );
        assert_eq!(first.iter().copied().collect::<BTreeSet<_>>(), every_open);
        let opened = Walk {
            setup: vec![first[0]],
            ..walk
        };
        let then = opened.offered_after_setup();
        assert!(then.contains(&Move::Run), "after {:?}: {then:?}", first[0]);
    }

    /// The chain walk of two cells, one reading the other, of sessions of
    /// up to `longest` moves.
    fn two_cells_as_a_chain(longest: usize) -> Walk {
        let family = two_cells_one_reading_the_other();
        Walk {
            alphabet: Alphabet::chain(&family),
            family,
            setup: Vec::new(),
            longest,
            merging: Merging::States,
        }
    }

    #[test]
    fn by_depth_counts_every_session_of_each_length_and_no_more_accounts_than_sessions() {
        let walk = two_cells_as_a_chain(2);
        let depths = by_depth(&walk);
        let mut enumerated = vec![0_u64; walk.longest + 1];
        let visit = |moves: &[Move]| {
            enumerated[moves.len() - walk.setup.len()] += 1;
            let mut driver = Driver::new(&walk.family, toy::with_every_kind());
            for step in moves {
                driver.play(Step::Move(*step));
            }
            Ok::<_, ()>(driver.offered(&walk.alphabet))
        };
        sessions(&walk.setup, walk.longest, visit).expect("the visit never fails");
        let played: Vec<u64> = depths.iter().map(|depth| depth.sessions).collect();
        assert_eq!(played, enumerated);
        assert_eq!(
            (depths[0].sessions, depths[0].accounts),
            (1, 1),
            "the session of no move"
        );
        for (at, depth) in depths.iter().enumerate() {
            assert!(depth.accounts >= 1, "at {at} moves: {depths:?}");
            assert!(depth.accounts <= depth.sessions, "at {at} moves: {depths:?}");
        }
    }

    /// For the three gate walks whose sessions grow fastest with length,
    /// at each number of moves up to two past the gate's: the sessions
    /// played, their distinct accounts, and how many sessions each account
    /// stands for, the most a walk that merged equal states could save
    /// (.claude/skills/eval-core-snapshot-function/SKILL.md, "What merging
    /// can save").
    #[test]
    #[ignore = "a measurement, tens of minutes of CPU: run it by hand in release with --ignored --nocapture"]
    fn what_merging_can_save_on_three_gate_walks() {
        let walks = [
            ("two cells, chain", gate::two_cells_one_reading_the_other_as_a_chain()),
            ("two cells, requests", gate::two_cells_one_reading_the_other_as_requests()),
            ("two cells apart, budgets", gate::two_cells_apart_with_budgets()),
        ];
        for (name, gate_walk) in walks {
            let gate = gate_walk.walk.longest;
            let walk = Walk {
                longest: gate + 2,
                ..gate_walk.walk
            };
            println!("{name} (the gate walks {gate} moves):");
            println!("  moves  sessions  accounts  sessions per account");
            for (moves, depth) in by_depth(&walk).iter().enumerate() {
                let per = depth.sessions as f64 / depth.accounts as f64;
                let Depth { sessions, accounts } = depth;
                println!("  {moves:>5}  {sessions:>8}  {accounts:>8}  {per:>20.1}");
            }
        }
    }

    /// The requests walk of two cells, one reading the other, of sessions
    /// of up to `longest` moves: two of its sessions of two moves merge,
    /// where no two of the chain walk's do until its last.
    fn two_cells_as_requests(longest: usize) -> Walk {
        let family = two_cells_one_reading_the_other();
        Walk {
            alphabet: Alphabet::requests(&family),
            family,
            setup: Vec::new(),
            longest,
            merging: Merging::States,
        }
    }

    #[test]
    fn a_state_seen_with_as_many_moves_left_is_not_walked_on_and_one_seen_with_more_is() {
        let mut seen = StatesSeen::default();
        assert!(seen.walks_on(7, 2), "a state not seen");
        assert!(!seen.walks_on(7, 2), "as many moves left");
        assert!(!seen.walks_on(7, 1), "fewer");
        assert!(seen.walks_on(7, 3), "more");
        assert!(!seen.walks_on(7, 3), "the record raised");
        assert!(seen.walks_on(8, 0), "another state");
    }

    #[test]
    fn a_merged_walk_plays_fewer_sessions_and_reaches_every_count_the_unmerged_walk_does() {
        let merged = walk(&two_cells_as_requests(3)).expect("the walk passes");
        let never = Walk {
            merging: Merging::Never,
            ..two_cells_as_requests(3)
        };
        let never = walk(&never).expect("the walk passes");
        assert!(merged.of(Count::Sessions) < never.of(Count::Sessions));
        assert!(merged.of(Count::StatesMerged) > 0);
        assert_eq!(never.of(Count::StatesMerged), 0);
        for count in Count::ALL.into_iter().filter(|count| never.of(*count) > 0) {
            assert!(merged.of(count) > 0, "{count:?}");
        }
    }

    /// A session merged is played and judged, but neither closed nor walked
    /// on: the run checks judge R1 at each session closed.
    #[test]
    fn a_walk_whose_runs_are_judged_one_move_shorter_judges_them_in_the_shorter_walk_s_sessions() {
        let longest = 3;
        let walked = |longest| walk(&two_cells_as_requests(longest)).expect("the walk passes");
        let (whole, shorter) = (walked(longest), walked(longest - 1));
        let judged_shorter = walk_judging_runs(&two_cells_as_requests(longest), longest - 1);
        let judged_shorter = judged_shorter.expect("the walk passes");
        let sessions = Count::Sessions;
        assert!(shorter.of(sessions) < whole.of(sessions));
        assert_eq!(judged_shorter.of(sessions), whole.of(sessions));
        let merged = shorter.of(Count::StatesMerged);
        assert!(merged > 0, "the shorter walk merges");
        let closed = shorter.of(sessions) - merged;
        assert_eq!(judged_shorter.times_judged(Rule::R1), closed);
        for rule in Rule::ALL {
            let times = judged_shorter.times_judged(rule);
            assert_eq!(times, shorter.times_judged(rule), "{rule:?}");
        }
    }

    /// The toy cell, answering one more than the sum of its terms.
    struct OneMoreCell;

    impl Kind for OneMoreCell {
        type Out = i64;
        const ID: KindId = toy::Cell::ID;
        const VERSION: u32 = toy::Cell::VERSION;

        async fn run(cx: &Cx) -> Produced<i64> {
            match <toy::Cell as Kind>::run(cx).await {
                Produced::Deterministic(Outcome::Value(sum)) => {
                    Produced::Deterministic(Outcome::of(*sum + 1))
                }
                other => other,
            }
        }

        fn size(_out: &Self::Out) -> u64 {
            1
        }
    }

    fn with_one_more_cell() -> Builder {
        toy::with_every_kind_but(toy::Cell::ID, Builder::kind::<OneMoreCell>)
    }

    #[test]
    fn a_cell_one_more_than_its_sum_fails_the_closing_probe_of_a_session_of_no_move() {
        let family = two_cells_one_reading_the_other();
        let walk = Walk {
            alphabet: Alphabet::chain(&family),
            family,
            setup: Vec::new(),
            longest: 2,
            merging: Merging::States,
        };
        let mismatch = walk_on(&walk, with_one_more_cell).expect_err("the cell is caught");
        println!("{mismatch}");
        let expected = Fault::Answer {
            request: RequestNo(0),
            on: SnapshotNo(0),
            path: String::from("top/x"),
            told: Box::new(Seen::Int(2)),
            meaning: Box::new(Seen::Int(1)),
        };
        assert_eq!(mismatch.check(), Check::RightAnswers);
        assert_eq!(*mismatch.fault(), expected);
        assert_eq!(
            mismatch.at(),
            3,
            "run to rest, open, run to rest: {mismatch}"
        );
    }

    /// The two walks below, on which a cell one more than its sum is
    /// caught, merging as `merging` says.
    fn walks_catching_one_more(merging: Merging) -> [Walk; 2] {
        let family = two_cells_one_reading_the_other;
        let y = Move::Open {
            on: On::Held(SnapshotNo(0)),
            demand: DemandId(1),
            priority: LOWEST,
            budget: Allowed::Unbounded,
        };
        let walk = |setup: Vec<Move>, longest| Walk {
            alphabet: Alphabet::chain(&family()),
            family: family(),
            setup,
            longest,
            merging,
        };
        [walk(Vec::new(), 2), walk(vec![y, Move::Run], 1)]
    }

    #[test]
    fn a_cell_one_more_than_its_sum_is_caught_alike_by_a_merged_walk() {
        let pairs = walks_catching_one_more(Merging::States)
            .into_iter()
            .zip(walks_catching_one_more(Merging::Never));
        for (merged, never) in pairs {
            let caught = |walk: &Walk| {
                let mismatch = walk_on(walk, with_one_more_cell).expect_err("the cell is caught");
                (mismatch.check(), mismatch.fault().clone(), mismatch.at())
            };
            assert_eq!(caught(&merged), caught(&never));
        }
    }

    #[test]
    fn a_cell_one_more_than_its_sum_fails_at_the_move_that_tells_it() {
        let family = two_cells_one_reading_the_other();
        let y = Move::Open {
            on: On::Held(SnapshotNo(0)),
            demand: DemandId(1),
            priority: LOWEST,
            budget: Allowed::Unbounded,
        };
        let walk = Walk {
            alphabet: Alphabet::chain(&family),
            family,
            setup: vec![y, Move::Run],
            longest: 1,
            merging: Merging::States,
        };
        let mismatch = walk_on(&walk, with_one_more_cell).expect_err("the cell is caught");
        println!("{mismatch}");
        let expected = Fault::Answer {
            request: RequestNo(0),
            on: SnapshotNo(0),
            path: String::from("top/y"),
            told: Box::new(Seen::Int(13)),
            meaning: Box::new(Seen::Int(11)),
        };
        assert_eq!(*mismatch.fault(), expected);
        assert_eq!(mismatch.at(), 2, "{mismatch}");
    }
}
