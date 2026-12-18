//! A walk: every session of a setup followed by 0 to N
//! offered moves, shortest first, each played on a core of its own and
//! closed by the probe, every step judged (P1 to P6, the work checks and
//! the run checks) and counted, and each session's moves held against what
//! they showed when its prefix was walked (P0). The first mismatch ends the
//! walk, so it is one of the shortest.

use std::collections::BTreeMap;

use reify_eval_core::Builder;

use super::driver::{Driver, Played, Shown};
use super::family::Family;
use super::judge::{
    Fault, Mismatch, judged, last_finals_judged, readers_judged, replayed, store_size_judged,
};
use super::meaning::Meaning;
use super::moves::{Alphabet, Move, Step, in_words};
use super::reached::{Census, Count, Reached};
use super::released;
use super::runs::{Oracle, RunsCheck};
use super::work::WorkCheck;
use crate::toy;

/// A family, the alphabet a host's moves are drawn from, the moves every
/// session starts with, which the alphabet must offer, and the most moves
/// a session makes after them.
pub struct Walk {
    pub family: Family,
    pub alphabet: Alphabet,
    pub setup: Vec<Move>,
    pub longest: usize,
}

impl Walk {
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

/// The kinds each session's core registers beside the probe.
#[derive(Clone, Copy)]
enum Kinds {
    /// Every toy kind, each and the probe logged.
    Logged,
    /// Those the builder registers, and the probe, none logged.
    Given(fn() -> Builder),
}

fn walked(walk: &Walk, kinds: Kinds, runs_judged: usize) -> Result<Reached, Box<Mismatch>> {
    let mut walker = Walker {
        walk,
        kinds,
        runs_judged,
        meaning: Meaning::default(),
        oracle: Oracle::of(&walk.family),
        reached: Reached::default(),
        replays: Replays::default(),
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
}

impl Walker<'_> {
    /// Plays the session of `moves` and closes it: the moves offered after
    /// it, or the first mismatch.
    fn session(&mut self, moves: &[Move]) -> Result<Vec<Move>, Box<Mismatch>> {
        let Walk {
            family,
            alphabet,
            setup,
            ..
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
        let offered = session.driver.offered(alphabet);
        session.close(&mut self.meaning, &mut self.oracle, &mut self.reached)?;
        self.reached.add(Count::Sessions, 1);
        let moved = u64::try_from(moves.len()).expect("a count fits u64");
        self.reached.add(Count::Moves, moved);
        self.replays.keep(moves, shown);
        Ok(offered)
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

/// One session's core and what it has played.
struct Session<'f> {
    driver: Driver<'f>,
    census: Census,
    work: WorkCheck,
    runs: RunsCheck,
    steps: Vec<Step>,
    /// How many of the steps are the session's moves; those after are the
    /// closing probe's.
    moves: usize,
}

impl<'f> Session<'f> {
    fn new(family: &'f Family, kinds: Kinds, moves: usize) -> Self {
        let driver = match kinds {
            Kinds::Logged => Driver::logged(family),
            Kinds::Given(kinds) => Driver::new(family, kinds()),
        };
        Self {
            driver,
            census: Census::default(),
            work: WorkCheck::default(),
            runs: RunsCheck::default(),
            steps: Vec::new(),
            moves,
        }
    }

    fn play(
        &mut self,
        step: Step,
        meaning: &mut Meaning,
        reached: &mut Reached,
    ) -> Result<Played, Box<Mismatch>> {
        let played = self.driver.play(step);
        self.steps.push(step);
        judged(&played, &self.driver, meaning).map_err(|fault| self.mismatch(fault))?;
        let last = last_finals_judged(&played, &self.driver, meaning);
        let last = last.map_err(|fault| self.mismatch(fault))?;
        reached.add(Count::LastFinalGiven, last.given);
        reached.add(
            Count::LastFinalBesideAnIntermediate,
            last.beside_an_intermediate,
        );
        reached.add(Count::LastFinalBesideAPending, last.beside_a_pending);
        if matches!(step, Step::Move(Move::Trim)) {
            let held = store_size_judged(&self.driver).map_err(|fault| self.mismatch(fault))?;
            let trimmed = played.after.trimmed > played.before.trimmed;
            reached.add_if(Count::StoreSizeRecounted, trimmed && held);
        }
        self.census.count(&played, &self.driver, meaning, reached);
        let worked = self
            .work
            .step(&played, &self.driver, meaning, reached, &self.steps);
        worked.map_err(|fault| self.mismatch(fault))?;
        let ran = self
            .runs
            .step(&played, &self.driver, meaning, reached, &self.steps);
        ran.map_err(|fault| self.mismatch(fault))?;
        released::after(step, &self.driver).map_err(|fault| self.mismatch(fault))?;
        Ok(played)
    }

    fn mismatch(&self, fault: Fault) -> Box<Mismatch> {
        let family = self.driver.family();
        Box::new(Mismatch::new(family, &self.steps, self.moves, fault))
    }

    /// The closing probe (P6): the core run to rest, where the work checks
    /// judge the boxes made and the run checks what ran and was filed; on
    /// each snapshot the host still holds, in the order made, a request for
    /// every compared path, run to rest; every request ended; the core
    /// drained; then P9's readers judged on each snapshot the host holds,
    /// and P10's recount of the store's size; then T10's end, which lets go
    /// of the core.
    fn close(
        mut self,
        meaning: &mut Meaning,
        oracle: &mut Oracle,
        reached: &mut Reached,
    ) -> Result<(), Box<Mismatch>> {
        self.play(Step::Move(Move::Run), meaning, reached)?;
        let boxes = self
            .work
            .at_rest_before_the_probe(&self.driver, meaning, reached);
        boxes.map_err(|fault| self.mismatch(fault))?;
        let ran =
            self.runs
                .at_rest_before_the_probe(&self.driver, meaning, oracle, reached, &self.steps);
        ran.map_err(|fault| self.mismatch(fault))?;
        for snapshot in self.driver.held() {
            self.play(Step::Probe(snapshot), meaning, reached)?;
            self.play(Step::Move(Move::Run), meaning, reached)?;
        }
        for request in self.driver.unended() {
            self.play(Step::Move(Move::End { request }), meaning, reached)?;
        }
        self.play(Step::Drain, meaning, reached)?;
        let checked = readers_judged(&self.driver).map_err(|fault| self.mismatch(fault))?;
        reached.add(Count::ReadersChecked, checked);
        store_size_judged(&self.driver).map_err(|fault| self.mismatch(fault))?;
        let family = self.driver.family();
        let ended = released::in_the_end(self.driver);
        ended.map_err(|fault| Box::new(Mismatch::new(family, &self.steps, self.moves, fault)))
    }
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

    use super::{Walk, sessions, walk, walk_judging_runs, walk_on};
    use crate::sequences::seen::Seen;
    use crate::snapshot_function::driver::Driver;
    use crate::snapshot_function::families::{two_cells_apart, two_cells_one_reading_the_other};
    use crate::snapshot_function::family::{DemandId, EditId, Rule, SnapshotNo};
    use crate::snapshot_function::judge::{Check, Fault};
    use crate::snapshot_function::moves::{Alphabet, Move, On, RequestNo, Step};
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
                budget: None,
            },
            Move::Open {
                on: On::Edited {
                    from: SnapshotNo(0),
                    edit: EditId(0),
                },
                demand: y,
                budget: None,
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
                budget: *budget,
            })
        });
        let every_open: BTreeSet<Move> = each_demand.collect();
        let walk = Walk {
            family,
            alphabet,
            setup: Vec::new(),
            longest: 1,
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
        }
    }

    #[test]
    fn a_walk_whose_runs_are_judged_one_move_shorter_judges_them_in_the_shorter_walk_s_sessions() {
        let longest = 2;
        let walked = |longest| walk(&two_cells_as_a_chain(longest)).expect("the walk passes");
        let (whole, shorter) = (walked(longest), walked(longest - 1));
        let judged_shorter = walk_judging_runs(&two_cells_as_a_chain(longest), longest - 1);
        let judged_shorter = judged_shorter.expect("the walk passes");
        let sessions = Count::Sessions;
        assert!(shorter.of(sessions) < whole.of(sessions));
        assert_eq!(judged_shorter.of(sessions), whole.of(sessions));
        assert_eq!(judged_shorter.times_judged(Rule::R1), shorter.of(sessions));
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

    #[test]
    fn a_cell_one_more_than_its_sum_fails_at_the_move_that_tells_it() {
        let family = two_cells_one_reading_the_other();
        let y = Move::Open {
            on: On::Held(SnapshotNo(0)),
            demand: DemandId(1),
            budget: None,
        };
        let walk = Walk {
            alphabet: Alphabet::chain(&family),
            family,
            setup: vec![y, Move::Run],
            longest: 1,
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
