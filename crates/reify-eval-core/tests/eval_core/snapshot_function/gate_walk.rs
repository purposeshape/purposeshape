//! What the gate's walks share, and nothing else: `GateWalk`, a walk with
//! the counts it must reach and the rules it must see fail, and the first
//! snapshot, the first request and the moves and demands both gate files
//! (`gate`, `gate_runs`) build their walks from; and the two macros that
//! expand each gate file's one list of walks into its `WALKS` and into its
//! gate tests.

use std::collections::BTreeSet;

use super::family::{Asks, DemandId, Family, Rule, SnapshotNo};
use super::moves::{Allowed, LOWEST, Move, On, RequestNo, Step, in_words};
use super::reached::{Count, Reached};
use super::sessions::{Merging, Walk, walk_judging_runs};

/// A walk, the counts it must reach above zero, the rules counted on its
/// family that it must see fail, the most moves after the setup of a
/// session whose runs are logged and judged, which is the walk's longest
/// unless the walk says otherwise, and whether `one_longer` made it, so
/// that a gate walk shorter than it, its gate twin, is held to the same
/// counts and rules.
pub(crate) struct GateWalk {
    pub(crate) walk: Walk,
    required: Vec<Count>,
    failing: Vec<Rule>,
    runs_judged: usize,
    lengthened: bool,
}

/// Every gate walk's merging, and so every wider walk's: each merges the
/// sessions that reach a state it met before, unless its alphabet offers a
/// trim, which the fingerprint promises nothing of: such a walk names
/// `Merging::Never` itself (`Walk::refuse_merging_a_trim`;
/// .claude/skills/eval-core-snapshot-function/SKILL.md, "The limit").
pub(crate) const GATE_MERGING: Merging = Merging::States;

/// The counts every walk reaches.
const EVERY_WALK: [Count; 3] = [Count::Sessions, Count::Moves, Count::AnswersCompared];

/// The counts every walk of the gate files reaches beside those, and so
/// requires (`GateWalk::of_the_gate`): two requests for one path, the
/// second opened before the first was answered and after; an end that
/// mattered; a quiet turn; an exact session; an answer's reads compared;
/// a last final result given.
const EVERY_GATE_WALK: [Count; 7] = [
    Count::OnePathSecondBeforeFirstAnswered,
    Count::OnePathSecondAfterFirstAnswered,
    Count::EndThatMattered,
    Count::QuietTurn,
    Count::ExactSession,
    Count::ReadsCompared,
    Count::LastFinalGiven,
];

/// A gate file's list of its walks, `WALKS`, each walk by its function's
/// name, made from the one list of that file's list macro (`gate::gate_walks`,
/// `gate_runs::gate_runs_walks`): each entry a gate test's name and the
/// function that builds the walk it walks. `merging::every_gate_walk` builds
/// from `WALKS` what merging's soundness check and its policy test hold, and
/// `gate_walk_tests` makes the gate tests from the same list: so a walk a
/// gate test walks is one they hold.
macro_rules! gate_walk_list {
    ($($test:ident => $walk:ident;)*) => {
        /// The walk of each of this file's gate tests, by the name of the
        /// function that builds it.
        pub(crate) const WALKS: &[(
            &str,
            fn() -> $crate::snapshot_function::gate_walk::GateWalk,
        )] = &[$((stringify!($walk), $walk)),*];
    };
}
pub(crate) use gate_walk_list;

/// The gate test of each entry of a gate file's list macro, made in that
/// file's tests file (`gate_tests`, `gate_runs_tests`): each walks the walk
/// its entry names (`GateWalk::walked`).
macro_rules! gate_walk_tests {
    ($($test:ident => $walk:ident;)*) => {
        $(
            #[test]
            fn $test() {
                $walk().walked();
            }
        )*
    };
}
pub(crate) use gate_walk_tests;

impl GateWalk {
    /// `walk`, which must reach the counts every walk reaches and `required`.
    ///
    /// # Panics
    ///
    /// Where `walk` merges and offers a trim (`Walk::refuse_merging_a_trim`).
    pub(crate) fn new(walk: Walk, required: &[Count]) -> Self {
        walk.refuse_merging_a_trim();
        Self {
            runs_judged: walk.longest,
            walk,
            required: [&EVERY_WALK[..], required].concat(),
            failing: Vec::new(),
            lengthened: false,
        }
    }

    /// `walk`, a walk of a gate file, which must reach the counts every
    /// walk reaches, those every gate walk reaches, and `required`.
    ///
    /// # Panics
    ///
    /// As `new`.
    pub(crate) fn of_the_gate(walk: Walk, required: &[Count]) -> Self {
        Self::new(walk, &[&EVERY_GATE_WALK[..], required].concat())
    }

    /// The same walk, which must also see each of `rules` fail.
    pub(crate) fn failing(self, rules: &[Rule]) -> Self {
        Self {
            failing: rules.to_vec(),
            ..self
        }
    }

    /// The same walk, the runs of its longest sessions not judged: those
    /// sessions are played on cores whose runs are not logged, and the
    /// checks of `eval-core-snapshot-function` judge them as before.
    pub(crate) fn runs_judged_one_move_shorter(self) -> Self {
        Self {
            runs_judged: self.walk.longest - 1,
            ..self
        }
    }

    /// The same walk with sessions one move longer, its runs judged one
    /// move further, and the same counts.
    pub(crate) fn one_longer(self) -> Self {
        let walk = Walk {
            longest: self.walk.longest + 1,
            ..self.walk
        };
        Self {
            walk,
            runs_judged: self.runs_judged + 1,
            lengthened: true,
            ..self
        }
    }

    /// The parts of the walk whose first move after the setup opens a
    /// request for the demand under `label`, one per budget, each judging
    /// the runs as far as the walk. `tested` is the caller's list of the
    /// demands the walk's first move opens, the caller splitting the walk by
    /// each it has a test for: so a demand added to the family reds every
    /// split test rather than leaving the sessions it opens unwalked
    /// unnoticed. Each part is held only to the counts every walk reaches,
    /// and to no failing rule: it drops the walk's required counts and
    /// failing rules. That loses nothing only for a walk made longer, whose
    /// gate twin is held to them; why:
    /// .claude/skills/eval-core-snapshot-function/SKILL.md, "Run it".
    ///
    /// # Panics
    ///
    /// Unless `one_longer` made the walk; it judges the runs of a session
    /// that makes a move; every move offered first is an open; the demands
    /// those moves open are those under `tested`; and `tested` holds
    /// `label`. Only then can the caller's tests, by the demand opened
    /// first, cover the walk but its session of no move, and lose nothing.
    pub(crate) fn opening(self, label: &str, tested: &[&str]) -> Vec<GateWalk> {
        let named = self.label();
        assert!(
            self.lengthened,
            "{named}: not made longer, so no gate twin holds the counts and failing rules \
             its parts opening {label} would drop"
        );
        assert!(
            self.runs_judged >= 1,
            "{named}: its runs are judged only in the session of no move, which no part \
             opening {label} plays"
        );
        self.assert_opens_first(tested);
        assert!(
            tested.contains(&label),
            "{named}: {label} is not among the demands its tests open: {tested:?}"
        );
        let demand = self.walk.family.demand_labelled(label);
        let first = self.first_opens().into_iter();
        let opening = first.filter(|(_, opened)| *opened == demand);
        opening.map(|(step, _)| self.part_after(step)).collect()
    }

    /// Panics unless the demands the moves offered first open are those
    /// under `tested`, the caller's list of them, whatever their order or
    /// repeats; or, through `first_opens`, if a move offered first is not
    /// an open.
    pub(crate) fn assert_opens_first(&self, tested: &[&str]) {
        let opened = self.demands_opened_first();
        let listed: BTreeSet<&str> = tested.iter().copied().collect();
        let named = self.label();
        assert!(
            opened == listed,
            "{named}: the demands its first move opens are not the demands its tests open: \
             opened first {opened:?}, tested {tested:?}"
        );
    }

    /// The labels of the demands the moves offered first open.
    ///
    /// # Panics
    ///
    /// If a move offered first is not an open.
    fn demands_opened_first(&self) -> BTreeSet<&'static str> {
        let opens = self.first_opens().into_iter();
        let asked = |(_, demand)| self.walk.family.asked(Asks::Demand(demand));
        opens.map(asked).collect()
    }

    /// The moves offered first after the setup, each with the demand it
    /// opens.
    ///
    /// # Panics
    ///
    /// If one is not an open: then the parts by the demand opened first do
    /// not cover the walk.
    fn first_opens(&self) -> Vec<(Move, DemandId)> {
        let first = self.walk.offered_after_setup().into_iter();
        let opens = first.map(|step| match step {
            Move::Open { demand, .. } => Ok((step, demand)),
            not_open => Err(not_open),
        });
        let opens: Result<Vec<_>, Move> = opens.collect();
        opens.unwrap_or_else(|step| {
            let named = self.label();
            panic!(
                "{named}: a move offered first is not an open, so the parts by the demand \
                 opened first do not cover the walk: {step:?}"
            )
        })
    }

    /// The part of the walk whose sessions start with the setup and then
    /// `first`, its runs judged in the same sessions as the walk's: the
    /// part's runs are counted after its longer setup.
    fn part_after(&self, first: Move) -> GateWalk {
        let Walk {
            family,
            alphabet,
            setup,
            longest,
            merging,
        } = &self.walk;
        let walk = Walk {
            family: family.clone(),
            alphabet: alphabet.clone(),
            setup: [setup.as_slice(), &[first]].concat(),
            longest: longest - 1,
            merging: *merging,
        };
        GateWalk {
            walk,
            required: EVERY_WALK.to_vec(),
            failing: Vec::new(),
            runs_judged: self.runs_judged - 1,
            lengthened: false,
        }
    }

    /// Walks it, failing on a mismatch, or where a required count is zero:
    /// what it reached.
    pub(crate) fn walked(&self) -> Reached {
        let label = self.label();
        let reached = walk_judging_runs(&self.walk, self.runs_judged);
        let reached = reached.unwrap_or_else(|mismatch| panic!("{mismatch}"));
        println!("{label}: {reached}");
        let unreached = reached.unreached().into_iter();
        let missed: Vec<Count> = unreached
            .filter(|count| self.required.contains(count))
            .collect();
        assert!(
            missed.is_empty(),
            "{label}: the walk left these counts at zero: {missed:?}"
        );
        let failing = self.failing.iter().copied();
        let never: Vec<Rule> = failing.filter(|rule| reached.failed(*rule) == 0).collect();
        assert!(
            never.is_empty(),
            "{label}: the walk never saw these rules fail: {never:?}"
        );
        reached
    }

    /// The walk's family and alphabet, and its setup in words where it has
    /// one, which tells apart two walks of one family and alphabet; and how
    /// far its runs were judged, where not as far as its longest sessions.
    fn label(&self) -> String {
        let Walk {
            family,
            alphabet,
            setup,
            longest,
            merging: _,
        } = &self.walk;
        let mut label = format!("{}, {}", family.name, alphabet.name);
        if !setup.is_empty() {
            let steps: Vec<Step> = setup.iter().copied().map(Step::Move).collect();
            let words = in_words(family, &steps);
            label = format!("{label} (after {})", words.steps.join("; "));
        }
        if self.runs_judged < *longest {
            let judged = self.runs_judged;
            label = format!("{label} (the runs judged up to {judged} moves of {longest})");
        }
        label
    }
}

pub(crate) const FIRST: SnapshotNo = SnapshotNo(0);
pub(crate) const FIRST_REQUEST: RequestNo = RequestNo(0);

/// A request for `demand` on `on`, with no budget.
pub(crate) fn open(on: On, demand: DemandId) -> Move {
    Move::Open {
        on,
        demand,
        priority: LOWEST,
        budget: Allowed::Unbounded,
    }
}

/// `family`'s demands under `labels`.
pub(crate) fn demands(family: &Family, labels: &[&str]) -> Vec<DemandId> {
    let each = labels.iter().map(|label| family.demand_labelled(label));
    each.collect()
}

mod tests {
    use super::{FIRST, GateWalk, open};
    use crate::snapshot_function::families::two_cells_apart;
    use crate::snapshot_function::family::Rule;
    use crate::snapshot_function::moves::{Alphabet, On};
    use crate::snapshot_function::reached::{Count, Reached};
    use crate::snapshot_function::sessions::{Merging, Walk, walk, walk_judging_runs};

    /// The demands the first move of `two_cells_apart_with_budgets` opens.
    const BUDGETS_OPENED_FIRST: [&str; 3] = ["[x]", "[y]", "[x, y]"];

    /// The gate's budgets walk of two cells apart, at most two requests
    /// live, of sessions of up to `longest` moves.
    fn two_cells_apart_with_budgets(longest: usize) -> Walk {
        let family = two_cells_apart();
        let alphabet = Alphabet {
            most_live: 2,
            ..Alphabet::budgets(&family)
        };
        Walk {
            family,
            alphabet,
            setup: Vec::new(),
            longest,
            merging: Merging::Never,
        }
    }

    #[test]
    fn the_parts_opening_each_demand_reach_what_the_walk_reaches_but_its_session_of_no_move() {
        let whole = walk_judging_runs(&two_cells_apart_with_budgets(2), 1);
        let whole = whole.expect("the walk passes");
        let empty = walk(&two_cells_apart_with_budgets(0)).expect("the walk passes");
        let mut parts = Vec::new();
        for label in BUDGETS_OPENED_FIRST {
            let whole_walk = GateWalk::new(two_cells_apart_with_budgets(1), &[]).one_longer();
            let whole_walk = whole_walk.runs_judged_one_move_shorter();
            parts.extend(whole_walk.opening(label, &BUDGETS_OPENED_FIRST));
        }
        assert_eq!(parts.len(), 15, "three demands, five budgets each");
        let parts: Vec<Reached> = parts.iter().map(GateWalk::walked).collect();
        let split = |of: &dyn Fn(&Reached) -> u64| of(&empty) + parts.iter().map(of).sum::<u64>();
        for count in Count::ALL {
            let reached = split(&|part| part.of(count));
            assert_eq!(whole.of(count), reached, "{count:?}");
        }
        for rule in Rule::ALL.into_iter().filter(|rule| *rule != Rule::R0) {
            let judged = split(&|part| part.times_judged(rule));
            assert_eq!(whole.times_judged(rule), judged, "{rule:?} judged");
            let failed = split(&|part| part.failed(rule));
            assert_eq!(whole.failed(rule), failed, "{rule:?} failed");
        }
        r0_judged_in_the_split_as_in_the_walk(&whole, &empty, &parts);
    }

    /// R0 is judged once per walk for each distinct held pair of inputs and
    /// demand, not once per session, and its verdict depends on the pair
    /// alone: so the split judges each pair the walk judges at least once,
    /// and fails where the walk fails.
    fn r0_judged_in_the_split_as_in_the_walk(whole: &Reached, empty: &Reached, parts: &[Reached]) {
        let three = |of: fn(&Reached) -> u64| {
            let parts: u64 = parts.iter().map(of).sum();
            (of(whole), of(empty), parts)
        };
        let (in_walk, no_move, split) = three(|reached| reached.times_judged(Rule::R0));
        let judged = format!("whole {in_walk}, session of no move {no_move}, parts {split}");
        assert!(in_walk > 0, "R0 judged ({judged}): the walk holds requests");
        assert!(
            no_move + split >= in_walk,
            "R0 judged ({judged}): the split judged it less"
        );
        let (in_walk, no_move, split) = three(|reached| reached.failed(Rule::R0));
        let failed = format!("whole {in_walk}, session of no move {no_move}, parts {split}");
        assert_eq!(in_walk > 0, no_move + split > 0, "R0 failed ({failed})");
    }

    /// The fingerprint promises nothing of a trim, so a walk that offers
    /// one and merges is refused where it is built, and where it is walked.
    #[test]
    fn a_walk_that_offers_a_trim_and_merges_is_neither_built_nor_walked() {
        let trimming = |merging| {
            let walk = two_cells_apart_with_budgets(1);
            let alphabet = Alphabet {
                trim: true,
                ..walk.alphabet
            };
            Walk {
                alphabet,
                merging,
                ..walk
            }
        };
        let refused = "a walk whose alphabet offers a trim does not merge";
        let built = std::panic::catch_unwind(|| GateWalk::new(trimming(Merging::States), &[]));
        let message = built.err().and_then(|panic| panic.downcast::<String>().ok());
        assert!(message.is_some_and(|message| message.contains(refused)));
        let walked = std::panic::catch_unwind(|| walk(&trimming(Merging::States)));
        let message = walked.err().and_then(|panic| panic.downcast::<String>().ok());
        assert!(message.is_some_and(|message| message.contains(refused)));
        GateWalk::new(trimming(Merging::Never), &[]);
    }

    #[test]
    #[should_panic(expected = "a move offered first is not an open")]
    fn a_walk_whose_first_moves_are_not_all_opens_is_not_split_by_the_demand_opened() {
        let walk = two_cells_apart_with_budgets(1);
        let x = walk.family.demand_labelled("[x]");
        let walk = Walk {
            setup: vec![open(On::Held(FIRST), x)],
            ..walk
        };
        let wider = GateWalk::new(walk, &[]).one_longer();
        let _parts = wider.opening("[y]", &BUDGETS_OPENED_FIRST);
    }

    #[test]
    #[should_panic(expected = "not made longer, so no gate twin holds the counts")]
    fn a_gate_walk_is_not_split() {
        let gate = GateWalk::new(two_cells_apart_with_budgets(2), &[]);
        let _parts = gate.opening("[x]", &BUDGETS_OPENED_FIRST);
    }

    #[test]
    #[should_panic(expected = "its runs are judged only in the session of no move")]
    fn a_walk_judging_the_runs_of_no_move_alone_is_not_split() {
        let wider = GateWalk::new(two_cells_apart_with_budgets(0), &[]).one_longer();
        let wider = wider.runs_judged_one_move_shorter();
        let _parts = wider.opening("[x]", &BUDGETS_OPENED_FIRST);
    }

    #[test]
    #[should_panic(
        expected = "the demands its first move opens are not the demands its tests open"
    )]
    fn a_walk_is_not_split_unless_its_tests_open_every_demand_its_first_move_opens() {
        let wider = GateWalk::new(two_cells_apart_with_budgets(1), &[]).one_longer();
        let _parts = wider.opening("[x]", &["[x]", "[y]"]);
    }

    #[test]
    #[should_panic(expected = "[y] is not among the demands its tests open")]
    fn a_walk_is_not_split_by_a_demand_its_tests_do_not_open() {
        let walk = two_cells_apart_with_budgets(1);
        let x = walk.family.demand_labelled("[x]");
        let alphabet = Alphabet {
            demands: vec![x],
            ..walk.alphabet
        };
        let walk = Walk { alphabet, ..walk };
        let wider = GateWalk::new(walk, &[]).one_longer();
        let _parts = wider.opening("[y]", &["[x]"]);
    }
}
