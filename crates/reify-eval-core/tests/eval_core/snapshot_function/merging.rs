//! Whether merging the sessions of one key is sound: two sessions of a
//! walk whose keys are equal show alike under every continuation of up to
//! k moves offered, each followed by the closing probe. Alike is the same
//! events, requests named canonically, an answer's reads and the
//! intermediate answers among them; the same turns; the same work,
//! sections and runs counted, and the faults spent where the core rests;
//! the same last final results, store size and readers the core gives,
//! which rules P10 and P11 pass on answers that differ; the same moves
//! offered; and the same check failing, or none. The counts a session adds
//! are not compared: what only counts read is left out of the account
//! (`account`), so merging may lose a count, which the gate's required
//! counts show, but never a verdict.

use std::collections::BTreeMap;
use std::fmt;

use reify_eval_core::{Answer, Fingerprint, Path, Read, RequestError, Turn};

use super::account::{Account, Names, RequestName, SnapshotName};
use super::driver::{Counts, Driver, Played, Told};
use super::family::SnapshotNo;
use super::gate_walk::{FIRST, GateWalk, demands, open};
use super::judge::Check;
use super::meaning::Meaning;
use super::moves::{Allowed, Alphabet, Ends, LOWEST, Move, On, RequestNo, Step, in_words};
use super::reached::Reached;
use super::runs::Oracle;
use super::session::{Kinds, Session};
use super::sessions::{Merging, Walk, sessions};
use super::{gate, gate_runs};
use crate::sequences::seen::Seen;

/// What two sessions must agree on to be merged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    /// The fingerprint of the core's state and the account: the walk's.
    StateAndAccount,
    /// The account alone, which leaves the core's state out.
    AccountAlone,
}

type Keyed = (Option<Fingerprint>, u128);

impl Key {
    /// The key of `session`; none where it has no account, or, for a key
    /// of the core's state, where that has no fingerprint.
    fn of(self, session: &Session) -> Option<Keyed> {
        match self {
            Key::StateAndAccount => {
                let (state, account) = session.state()?;
                Some((Some(state), account))
            }
            Key::AccountAlone => {
                let account = Account::of(&session.driver, &session.work, &session.runs)?;
                Some((None, account.digest()))
            }
        }
    }
}

/// Two sessions of one key that showed otherwise after one continuation.
pub struct Unsound {
    family: &'static str,
    kept: Observed,
    merged: Observed,
}

impl Unsound {
    /// Each session, then the continuation, in words: the kept one's,
    /// then the merged one's.
    pub fn in_words(&self) -> [Vec<String>; 2] {
        [&self.kept, &self.merged].map(|side| side.words.clone())
    }
}

impl fmt::Display for Unsound {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (kept, merged) = (&self.kept, &self.merged);
        writeln!(f, "two sessions of {} with one key show otherwise:", self.family)?;
        for (name, side) in [("kept", kept), ("merged", merged)] {
            writeln!(f, "{name}, its last {} moves the continuation:", side.continued)?;
            for (at, step) in side.words.iter().enumerate() {
                writeln!(f, "  {}. {step}", at + 1)?;
            }
        }
        let steps = kept.saw.steps.iter().zip(&merged.saw.steps);
        match steps.enumerate().find(|(_, (kept, merged))| kept != merged) {
            Some((at, (kept, merged))) => writeln!(
                f,
                "at the continuation's or the close's step {}:\n  kept: {kept:?}\n  merged: {merged:?}",
                at + 1
            ),
            None => writeln!(
                f,
                "kept: {} steps, offered {:?}, failed {:?}\nmerged: {} steps, offered {:?}, failed {:?}",
                kept.saw.steps.len(),
                kept.saw.offered,
                kept.saw.failed,
                merged.saw.steps.len(),
                merged.saw.offered,
                merged.saw.failed
            ),
        }
    }
}

/// What holding each merge of a walk to the session it merges into found:
/// the sessions walked, those a merge would skip, the continuations each
/// such two were held alike under, and the first two that showed
/// otherwise, if two did.
pub struct Held {
    pub sessions: usize,
    pub merged: usize,
    pub continuations: usize,
    pub unsound: Option<Box<Unsound>>,
}

impl fmt::Display for Held {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Held {
            sessions,
            merged,
            continuations,
            unsound,
        } = self;
        write!(
            f,
            "{sessions} sessions, {merged} merged, held alike under {continuations} continuations"
        )?;
        match unsound {
            Some(unsound) => write!(f, "; unsound:\n{unsound}"),
            None => Ok(()),
        }
    }
}

/// Walks `walk` with no merging, groups its sessions by the key `key`
/// takes, and holds each session of a group to the group's first under
/// every continuation of up to `k` moves offered and the close, stopping
/// at the first two that show otherwise.
///
/// # Panics
///
/// If a session of the walk fails a check: the walk itself fails there.
pub fn held(walk: &Walk, key: Key, k: usize) -> Held {
    let mut judging = Judging {
        meaning: Meaning::default(),
        oracle: Oracle::of(&walk.family),
    };
    let (sessions, groups) = grouped(walk, key, &mut judging);
    let mut held = Held {
        sessions,
        merged: 0,
        continuations: 0,
        unsound: None,
    };
    for members in groups.values() {
        let Some((kept, others)) = members.split_first() else {
            continue;
        };
        for merged in others {
            held.merged += 1;
            let compared = compared(walk, [kept, merged], k, &mut judging);
            held.continuations += compared.continuations;
            if compared.unsound.is_some() {
                held.unsound = compared.unsound;
                return held;
            }
        }
    }
    held
}

/// What judging shares between sessions: the reference's answers and the
/// fresh runs of the run checks, each worked out once.
struct Judging {
    meaning: Meaning,
    oracle: Oracle,
}

/// How many sessions `walk` has, and its sessions by their keys, each in
/// the order walked; a session with no key is in no group.
fn grouped(
    walk: &Walk,
    key: Key,
    judging: &mut Judging,
) -> (usize, BTreeMap<Keyed, Vec<Vec<Move>>>) {
    let mut groups: BTreeMap<Keyed, Vec<Vec<Move>>> = BTreeMap::new();
    let mut walked = 0;
    let visit = |moves: &[Move]| {
        walked += 1;
        let session = played(walk, moves, judging);
        if let Some(keyed) = key.of(&session) {
            groups.entry(keyed).or_default().push(moves.to_vec());
        }
        Ok::<_, ()>(session.driver.offered(&walk.alphabet))
    };
    sessions(&walk.setup, walk.longest, visit).expect("the visit never fails");
    (walked, groups)
}

/// The session of `moves` on a fresh core whose runs are logged, each step
/// judged.
///
/// # Panics
///
/// On a mismatch, which it prints.
fn played<'w>(walk: &'w Walk, moves: &[Move], judging: &mut Judging) -> Session<'w> {
    let mut session = Session::new(&walk.family, Kinds::Logged, moves.len());
    for step in moves {
        let played = session.play(Step::Move(*step), &mut judging.meaning, &mut Reached::default());
        played.unwrap_or_else(|mismatch| panic!("{mismatch}"));
    }
    session
}

/// How many continuations two sessions were held alike under, and the
/// one under which they showed otherwise, if one did.
struct Compared {
    continuations: usize,
    unsound: Option<Box<Unsound>>,
}

/// Holds `merged` to `kept` under every continuation of up to `k` moves
/// offered after `kept`, each named canonically, so that it is the same
/// continuation in both.
fn compared(walk: &Walk, [kept, merged]: [&Vec<Move>; 2], k: usize, judging: &mut Judging) -> Compared {
    let mut pending: Vec<Vec<Move>> = vec![Vec::new()];
    let mut continuations = 0;
    while let Some(continuation) = pending.pop() {
        continuations += 1;
        let kept = observed(walk, kept, &continuation, judging);
        let merged = observed(walk, merged, &continuation, judging);
        if kept.saw != merged.saw {
            let family = walk.family.name;
            let unsound = Unsound {
                family,
                kept,
                merged,
            };
            return Compared {
                continuations,
                unsound: Some(Box::new(unsound)),
            };
        }
        if continuation.len() < k && kept.saw.failed.is_none() {
            let longer = kept.saw.offered.iter().map(|next| {
                let mut longer = continuation.clone();
                longer.push(*next);
                longer
            });
            pending.extend(longer);
        }
    }
    Compared {
        continuations,
        unsound: None,
    }
}

/// One side of a comparison: what it showed, and its session and
/// continuation in words.
struct Observed {
    saw: Saw,
    words: Vec<String>,
    continued: usize,
}

/// What a session showed after it: each step of the continuation and of
/// the close, the moves offered after the continuation, named
/// canonically, and the check that failed, if one did.
#[derive(Debug, Default, PartialEq)]
struct Saw {
    steps: Vec<Showed>,
    offered: Vec<Move>,
    failed: Option<Check>,
}

/// What one step showed: what the core told, with requests named
/// canonically, what a turn returned, what was counted over it but the
/// faults spent, those spent by the step's end where it leaves the core at
/// rest, and what the core gave the host after it. A slow section spends a
/// fault on the kernel's thread, at a moment no host call fixes, so the
/// faults spent are compared only where the core rests.
#[derive(Debug, PartialEq)]
struct Showed {
    told: Vec<Named>,
    turned: Option<Turn>,
    counted: Counts,
    faults_spent_at_rest: Option<u64>,
    given: Given,
}

/// What the core gives a host that asks after a step: the last final
/// result at each compared path, the store's size, and, on each snapshot
/// the host holds, by its canonical name, the readers of each compared
/// path.
#[derive(Debug, PartialEq)]
struct Given {
    last_finals: Vec<Option<Seen>>,
    store_size: u64,
    readers: BTreeMap<SnapshotName, Vec<Vec<Path>>>,
}

impl Given {
    fn of(driver: &Driver, names: &Names) -> Self {
        let core = driver.core();
        let compared = driver.family().compared.iter();
        let compared: Vec<Path> = compared.map(|path| path.to_core()).collect();
        let last_final = |path: &Path| {
            let last = core.last_final(path);
            last.map(|last| Seen::of_answer(Answer::Final(last)))
        };
        let readers = driver.values().map(|(snapshot, value)| {
            let each = compared.iter().map(|path| core.readers(value, path));
            (names.snapshot(snapshot), each.collect())
        });
        Self {
            last_finals: compared.iter().map(last_final).collect(),
            store_size: core.store_size(),
            readers: readers.collect(),
        }
    }
}

/// A thing told, its request named canonically: by its place among the
/// requests the host had not ended after the step, none for one it had.
#[derive(Debug, PartialEq)]
enum Named {
    Answered {
        request: Option<RequestName>,
        path: Path,
        seen: Seen,
        reads: Option<Vec<Read>>,
    },
    Shown {
        request: Option<RequestName>,
        path: Path,
    },
    Ended {
        request: Option<RequestName>,
        error: RequestError,
    },
}

impl Showed {
    fn of(played: &Played, driver: &Driver) -> Self {
        let names = Names::of(driver);
        let told = played.told.iter().map(|told| match told {
            Told::Answered {
                request,
                path,
                seen,
                reads,
            } => Named::Answered {
                request: names.unended(*request),
                path: path.clone(),
                seen: seen.clone(),
                reads: reads.clone(),
            },
            Told::Shown { request, path } => Named::Shown {
                request: names.unended(*request),
                path: path.clone(),
            },
            Told::Ended { request, error } => Named::Ended {
                request: names.unended(*request),
                error: error.clone(),
            },
        });
        let counted = Counts {
            faults_spent: 0,
            ..played.after.since(&played.before)
        };
        let at_rest = played.leaves_idle();
        Self {
            told: told.collect(),
            turned: played.turned,
            counted,
            faults_spent_at_rest: at_rest.then_some(played.after.faults_spent),
            given: Given::of(driver, &names),
        }
    }
}

/// The session of `moves`, then the continuation `named` names, then the
/// close, on a fresh core whose runs are logged.
fn observed(walk: &Walk, moves: &[Move], named: &[Move], judging: &mut Judging) -> Observed {
    let session = played(walk, moves, judging);
    let mut saw = Saw::default();
    let mut steps: Vec<Step> = moves.iter().map(|step| Step::Move(*step)).collect();
    let continued = continue_and_close(walk, session, named, &mut saw, &mut steps, judging);
    if let Err(check) = continued {
        saw.failed = Some(check);
    }
    Observed {
        saw,
        words: in_words(&walk.family, &steps).steps,
        continued: named.len(),
    }
}

/// Plays the continuation `named` names and the close on `session`,
/// noting in `saw` what each step showed and in `steps` the moves made:
/// the check that failed, if one did.
fn continue_and_close(
    walk: &Walk,
    mut session: Session,
    named: &[Move],
    saw: &mut Saw,
    steps: &mut Vec<Step>,
    judging: &mut Judging,
) -> Result<(), Check> {
    let reached = &mut Reached::default();
    for next in named {
        let step = Names::of(&session.driver).numbered(*next);
        steps.push(Step::Move(step));
        let played = session.play(Step::Move(step), &mut judging.meaning, reached);
        let played = played.map_err(|mismatch| mismatch.check())?;
        saw.steps.push(Showed::of(&played, &session.driver));
    }
    let names = Names::of(&session.driver);
    let offered = session.driver.offered(&walk.alphabet).into_iter();
    saw.offered = offered.map(|step| names.named(step)).collect();
    saw.offered.sort();
    let Judging { meaning, oracle } = judging;
    let observe = |played: &Played, driver: &Driver| saw.steps.push(Showed::of(played, driver));
    let closed = session.close_observed(meaning, oracle, reached, observe);
    closed.map_err(|mismatch| mismatch.check())
}

/// Holds merging sound over every gate walk whose alphabet offers no trim,
/// its sessions of at most the moves listed after its setup, each session
/// continued by up to two moves and closed. The lengths keep the dev test
/// to a small share of the gate's time: those of the costliest walks are
/// shorter than the gate's, and a walk too short to merge any two sessions
/// is listed all the same, so that a walk lengthened later is held here
/// too. The dev test of that name (`tests`) and its release twin in
/// `snapshot_function_wider` both run this check, so they cannot drift
/// apart.
///
/// # Panics
///
/// Where two sessions of one of those walks with one state show otherwise.
pub(crate) fn assert_sound_over_every_gate_walk() {
    let gate = every_gate_walk().into_iter();
    let promised = gate.filter(|(walk, _)| !walk.walk.alphabet.trim);
    for walk in promised.map(|(walk, longest)| at_most(walk, longest)) {
        assert_held(&walk);
    }
}

/// Holds merging sound over the narrowed walks, as the check above holds
/// the gate walks: a test of its own in each build, so that neither nears
/// a test's time limit on a loaded host.
///
/// # Panics
///
/// Where two sessions of a narrowed walk with one state show otherwise.
pub(crate) fn assert_sound_over_the_narrowed_walks() {
    for walk in narrowed() {
        assert_held(&walk);
    }
}

/// Fails where two sessions of `walk` with one state show otherwise
/// under a continuation of up to two moves and the close.
fn assert_held(walk: &Walk) {
    let started = std::time::Instant::now();
    let held = held(walk, Key::StateAndAccount, 2);
    let name = walk.family.name;
    println!("{name}, {}: {held} ({:?})", walk.alphabet.name, started.elapsed());
    assert!(held.unsound.is_none(), "{held}");
}

/// `walk` with sessions of at most `longest` moves after its setup.
fn at_most(walk: GateWalk, longest: usize) -> Walk {
    Walk {
        longest,
        ..walk.walk
    }
}

/// Walks narrowed to reach, in few moves, two sessions whose cores
/// differ in one part of the fingerprint alone: they were narrowed so
/// that the test failed where that part was left out, and they hold
/// merging sound over those sessions. Each pair is the first the test
/// found with that part left out:
/// - what is left of a budget: [x] and [x] again, each with a budget of
///   2, the first ended; against [x] with a budget of 2, ended, run,
///   then [x] with a budget of 2. The second request spent two paths in
///   the one and none in the other, which its demand replaced by [x, y]
///   shows: its budget ends it in the one alone;
/// - a section in flight whose body was dropped: [b] and [b] again, the
///   first ended, a turn; against [b], a turn, the first ended, [b], a
///   turn. The first request's section is still in flight in the other
///   alone, which ending the second and waiting shows;
/// - a confirmation under way: on two cells, the branches walk's setup,
///   [x] on its edit by u := 1, the second request ended, then [x] on
///   a = 1 and u = 1, edited from the first snapshot by u := 1 or from
///   the third by a := 1. One index, two confirmations: the one walks
///   from u, the other from a too, which the close shows.
///
/// The test found each pair on 2026-12-13. Since then the account has
/// come to name the snapshot each index inherited from and each held
/// value was edited from, and the boxes the toy kernel has made. So the
/// confirmation's two sessions no longer share a key: the snapshot of
/// a = 1 and u = 1 is edited from the first in one and from the third in
/// the other. The two sessions of the section in flight share one only
/// where the ungated kernel's thread has not made the first section's box
/// when they are keyed, so whether the test fails without that part
/// depends on how far the thread has got (what each run saw: the
/// snapshot-function skill's rows under "The fingerprint, a part left
/// out"). Of the three, only the budgets pair still fails the test
/// wherever its part is left out. The walks stay, and hold merging sound
/// over those sessions. The two other parts are shown by
/// `fingerprint::a_confirmation_under_way_from_another_source_is_in_the_fingerprint`
/// and `fingerprint::a_section_in_flight_whose_body_was_dropped_is_in_the_fingerprint`.
fn narrowed() -> Vec<Walk> {
    let budgets = gate::two_cells_apart_with_budgets().walk;
    let family = budgets.family;
    let x = family.demand_labelled("[x]");
    let alphabet = Alphabet {
        demands: demands(&family, &["[x]", "[x, y]"]),
        edits: Vec::new(),
        budgets: vec![Allowed::Paths(2)],
        ends: Ends::Oldest,
        most_live: 2,
        ..budgets.alphabet
    };
    let first_with_two = Move::Open {
        on: On::Held(FIRST),
        demand: x,
        priority: LOWEST,
        budget: Allowed::Paths(2),
    };
    let budgets = Walk {
        family,
        alphabet,
        setup: vec![first_with_two],
        longest: 3,
        merging: Merging::States,
    };
    let family = gate_runs::a_trial_that_makes_a_box_as_a_chain().walk.family;
    let b = family.demand_labelled("[b]");
    let alphabet = Alphabet {
        demands: vec![b],
        most_live: 2,
        ..Alphabet::chain(&family)
    };
    let in_flight = Walk {
        family,
        alphabet,
        setup: vec![open(On::Held(FIRST), b)],
        longest: 4,
        merging: Merging::States,
    };
    let mut confirming = gate::two_cells_one_reading_the_other_branching().walk;
    let x = confirming.family.demand_labelled("[x]");
    let on_u = On::Edited {
        from: SnapshotNo(1),
        edit: confirming.family.edit_labelled("u := 1"),
    };
    let second = RequestNo(1);
    let more = [open(on_u, x), Move::End { request: second }];
    confirming.setup.extend(more);
    confirming.longest = 1;
    vec![budgets, in_flight, confirming]
}

/// The most moves after its setup the soundness check holds each gate
/// walk to, by the name of the function that builds it (`gate::WALKS`,
/// `gate_runs::WALKS`).
const LONGEST: [(&str, usize); 43] = [
    ("two_cells_one_reading_the_other_as_a_chain", 2),
    ("two_cells_one_reading_the_other_four_snapshots_deep", 2),
    ("two_cells_one_reading_the_other_as_requests", 2),
    ("two_cells_apart_with_budgets", 1),
    ("a_picker_leaving_a_costly_arm_as_a_chain", 2),
    ("a_picker_leaving_an_arm_over_a_shape_as_a_chain", 3),
    (
        "a_picker_leaving_an_arm_two_reads_over_a_shape_as_a_chain",
        3,
    ),
    (
        "a_picker_leaving_an_arm_three_reads_over_a_shape_as_a_chain",
        3,
    ),
    ("a_picker_beside_a_held_shape_after_a_held_edit", 1),
    ("two_cells_one_reading_the_other_branching", 1),
    ("two_cells_one_reading_the_other_edited_alone", 1),
    ("two_cells_one_reading_the_other_narrowed_on_siblings", 1),
    ("a_reader_deferred_behind_an_earlier_read_as_a_chain", 3),
    ("a_measure_over_a_shape_as_a_chain", 3),
    ("a_measure_over_a_shape_asked_after_its_shape", 2),
    ("a_measure_over_a_shape_drained", 2),
    ("a_measure_over_a_shape_as_requests", 2),
    ("a_measure_over_a_shape_joined", 2),
    ("a_measure_over_a_shape_scheduled", 2),
    (
        "a_call_past_a_children_setting_and_its_reader_as_a_chain",
        2,
    ),
    (
        "a_grandchild_under_a_call_declaring_its_child_only_when_on_as_a_chain",
        2,
    ),
    (
        "a_solve_whose_trials_read_a_member_past_a_depth_setting_as_a_chain",
        2,
    ),
    ("two_solves_on_a_ring_while_g_is_present_as_a_chain", 2),
    ("a_call_reading_another_call_s_child_as_a_chain", 2),
    ("a_member_reading_through_its_scope_s_binding_as_a_chain", 2),
    ("a_cell_past_a_depth_setting_as_a_chain", 3),
    ("a_cell_past_a_children_setting_as_a_chain", 3),
    ("a_cell_an_edit_leaves_as_it_was_as_a_chain", 3),
    ("a_call_declaring_its_child_as_a_chain", 2),
    ("a_solve_its_solved_part_and_a_probe_as_a_chain", 3),
    ("a_ring_that_an_input_opens_as_a_chain", 3),
    ("a_ring_that_an_input_opens_as_requests", 2),
    ("a_slow_node_read_by_a_cell_as_a_chain", 2),
    ("a_slow_node_read_by_a_cell_with_a_fault", 2),
    ("two_shapes_of_one_side_as_a_chain", 2),
    ("two_shapes_of_one_side_as_requests", 1),
    ("two_shapes_of_one_side_with_budgets", 1),
    ("a_sibling_no_demand_reaches_as_a_chain", 2),
    ("twins_asked_reader_first_as_a_chain", 3),
    (
        "a_solve_beside_a_cell_an_edit_leaves_as_it_was_as_a_chain",
        2,
    ),
    ("two_instances_of_one_solve_as_a_chain", 2),
    ("two_instances_of_one_solve_as_requests", 2),
    ("a_trial_that_makes_a_box_as_a_chain", 2),
];

/// Every gate walk, each with the most moves after its setup the test
/// holds it to: the walk of every gate test, from the one list each gate
/// file makes its `WALKS` and its tests from (`gate::gate_walks`,
/// `gate_runs::gate_runs_walks`, expanded by `gate_walk::gate_walk_list`
/// and `gate_walk::gate_walk_tests`), so that a walk a gate test walks is
/// held here. A walk whose alphabet offers a trim is listed,
/// but is left out of the soundness claim and never merges
/// (`Walk::refuse_merging_a_trim`): the fingerprint promises nothing of
/// a trim.
///
/// # Panics
///
/// Where a gate walk has no length in `LONGEST`, or `LONGEST` names a
/// walk no gate test walks.
fn every_gate_walk() -> Vec<(GateWalk, usize)> {
    let walks: Vec<_> = gate::WALKS.iter().chain(gate_runs::WALKS).collect();
    for (named, _) in LONGEST {
        let walked = walks.iter().any(|(name, _)| *name == named);
        assert!(
            walked,
            "merging::LONGEST names {named}, which no gate test walks"
        );
    }
    let longest = |name: &str| {
        let listed = LONGEST.iter().find(|(named, _)| *named == name);
        let longest = listed.map(|(_, longest)| *longest);
        longest.unwrap_or_else(|| panic!("the gate walk {name} has no length in merging::LONGEST"))
    };
    let each = walks.into_iter();
    each.map(|(name, walk)| (walk(), longest(name))).collect()
}

mod tests {
    use super::{
        Key, assert_sound_over_every_gate_walk, assert_sound_over_the_narrowed_walks, at_most,
        every_gate_walk, held,
    };
    use crate::snapshot_function::gate::two_cells_one_reading_the_other_as_a_chain;
    use crate::snapshot_function::sessions::Merging;

    /// Two sessions of one account can hold different states of the core:
    /// what the store holds, which no verdict of the account reads until a
    /// later request finds it there or runs it afresh.
    #[test]
    fn a_key_that_leaves_out_the_core_s_state_is_found_unsound() {
        let walk = at_most(two_cells_one_reading_the_other_as_a_chain(), 3);
        let held = held(&walk, Key::AccountAlone, 2);
        let found = held.unsound.expect("an unsound merge is found");
        println!("{found}");
        let [kept, merged] = found.in_words();
        assert_ne!(kept, merged);
        let printed = found.to_string();
        for step in kept.iter().chain(&merged) {
            assert!(printed.contains(step.as_str()), "{step} in\n{printed}");
        }
    }

    /// Every gate walk whose alphabet offers no trim, its sessions of at
    /// most the moves listed after its setup, each continued by up to two
    /// moves and closed (`assert_sound_over_every_gate_walk`).
    #[test]
    fn merging_is_sound_over_every_gate_walk() {
        assert_sound_over_every_gate_walk();
    }

    /// The narrowed walks, as the gate walks above
    /// (`assert_sound_over_the_narrowed_walks`).
    #[test]
    fn merging_is_sound_over_the_narrowed_walks() {
        assert_sound_over_the_narrowed_walks();
    }

    /// Merging is on in every gate walk whose alphabet offers no trim, and
    /// in the wider walk `one_longer` builds from it, and off in a walk
    /// whose alphabet offers one (Leo, esc-11516-3 and esc-11516-6). It
    /// builds the walks and walks none.
    #[test]
    fn every_gate_walk_merges_unless_its_alphabet_offers_a_trim() {
        for (gate, _) in every_gate_walk() {
            let named = format!("{}, {}", gate.walk.family.name, gate.walk.alphabet.name);
            let expected = match gate.walk.alphabet.trim {
                true => Merging::Never,
                false => Merging::States,
            };
            assert_eq!(gate.walk.merging, expected, "{named}");
            let wider = gate.one_longer();
            assert_eq!(wider.walk.merging, expected, "{named}, one move longer");
        }
    }
}
