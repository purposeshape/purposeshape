use std::collections::HashSet;
use std::str::FromStr;

use reify_core::{InstancePath, PathElement, PathKey, PathName, PathStep};
use reify_eval_core::Ref;
use reify_eval_source::MemberKind;
use reify_ir::Value;

use super::{DecisionSeen, Fate, Measure, Reading, Seen, Structure, VerdictCause, VerdictSeen};
use crate::before_trial::{self, Presence};
use crate::cause::{Cause, Class};
use crate::cell_result::CellResult;
use crate::constraint_name::{Located, PlaceName, TermValue, UnknownName};
use crate::decision::Decision;
use crate::host::{Host, HostAnswer, Loaded, Registration, Settings};
use crate::member_kinds::MemberKinds;
use crate::objective_line::{ObjectiveLine, Writer};
use crate::solve_failure::{SolveFailure, UnbuiltSolve};
use crate::solve_probe::{
    GapProbeAnswer, GapProbeKind, GapStructure, GapTrial, GapVerdict, ProbeAnswer,
    ProbeDecisionKind, ProbeSeen, Probed, TermProbeAnswer, TermProbeKind, WalkProbeKind,
    decision_for,
};
use crate::solve_reason::{Reason, StoppedBy};
use crate::test_support::{compiled, in_entry, member_step};
use crate::trial_verdict::TrialState;

use reify_eval_core::Kind;
use reify_eval_source::Sense;
use reify_expr::kleene::KBool;

/// A definition with no unknown, so that an instance with a sub of it
/// lists a child, and the probe walks it under a trial.
const EMPTY: &str = "structure def E { param p : Int = 1 }\n";

/// A host with the walk probe at every `solves`, and `source` loaded
/// with `Asm` its root.
fn loaded(source: &str) -> (Host, Loaded) {
    let mut host = Host::with_registration(
        Registration::new()
            .kind::<WalkProbeKind>()
            .kind::<ProbeDecisionKind>(),
    );
    let loaded = host.load(
        &compiled(source),
        &MemberKinds::built().with_solves(WalkProbeKind::ID),
        &[in_entry("Asm")],
        &Settings::default(),
    );
    (host, loaded)
}

fn path(at: &str) -> InstancePath {
    InstancePath::from_str(at).expect("a test path parses")
}

/// What the probe at `Asm/solves` answers over `source`.
fn probed(source: &str) -> ProbeAnswer {
    let (mut host, loaded) = loaded(source);
    let solves = path("Asm/solves");
    match host.value_at::<ProbeAnswer>(&loaded, &solves) {
        Some(answer) => (*answer).clone(),
        None => panic!(
            "the probe answers at Asm/solves, not {:?}",
            host.answer(&loaded, &solves)
        ),
    }
}

/// What the probe saw under its trials over `source`, whose `Asm`
/// lists a child.
fn seen(source: &str) -> ProbeSeen {
    match probed(source).probed {
        Probed::Seen(seen) => seen,
        Probed::Decided(decided) => panic!("Asm lists a child, so it walks: {decided:?}"),
    }
}

fn member(name: &str) -> PathStep {
    PathStep::Member(PathName::new(name).expect("an identifier"))
}

fn named<'a, T>(named: &'a [(UnknownName, T)], unknown: &str) -> &'a T {
    named
        .iter()
        .find(|(name, _)| name.typed() == [member(unknown)])
        .map(|(_, value)| value)
        .unwrap_or_else(|| panic!("{unknown} is named"))
}

fn verdicts(readings: &[Reading]) -> Vec<&VerdictSeen> {
    readings
        .iter()
        .filter_map(|reading| match reading {
            Reading::Verdict(verdict) => Some(verdict),
            Reading::Structure(_) => None,
        })
        .collect()
}

/// Leo's ruling of 2026-12-15 (esc-11425-3), as behaviour: what a trial
/// supposes of an own unknown is what its cell holds once its decision
/// node holds that decision, decided or not.
#[test]
fn a_trial_supposes_exactly_what_the_unknown_s_cell_will_hold() {
    let in_trial = seen(&format!(
        "{EMPTY}structure def Asm {{ param n : Int = auto   param none_m : Int = auto   \
         sub e : E }}\n"
    ));
    let (mut host, loaded) =
        loaded("structure def Asm { param n : Int = auto   param none_m : Int = auto }\n");
    for unknown in ["n", "none_m"] {
        let supposed = named(&in_trial.own_cells, unknown);
        let held = host
            .value_at::<CellResult>(&loaded, &path(&format!("Asm.{unknown}")))
            .unwrap_or_else(|| panic!("Asm.{unknown} is a cell"));
        assert_eq!(*supposed, *held, "{unknown}");
        assert_eq!(supposed.content(), held.content(), "{unknown}");
        assert_eq!(*held, decision_for(unknown).cell_result(), "{unknown}");
    }
    assert!(!named(&in_trial.own_cells, "n").value.is_undef());
    assert!(named(&in_trial.own_cells, "none_m").value.is_undef());
}

#[test]
fn an_unknown_supposed_not_assigned_is_undefined_with_that_cause() {
    let seen = seen(&format!(
        "{EMPTY}structure def Asm {{ param unassigned_n : Int = auto   sub e : E   \
         constraint unassigned_n > 0 }}\n"
    ));
    let cell = named(&seen.own_cells, "unassigned_n");
    assert!(cell.value.is_undef());
    let undefined = cell
        .undefined
        .as_ref()
        .expect("an undefined cell has a cause");
    assert_eq!(*undefined.cause(), Cause::NotAssignedInTrial);
    assert_eq!(undefined.class(), Class::Other);
    let [verdict] = verdicts(&seen.readings)[..] else {
        panic!("one verdict: {:?}", seen.readings)
    };
    assert_eq!(verdict.constraint.typed(), [PathStep::Constraint(0)]);
    assert!(verdict.depended, "the verdict reads the supposed cell");
    assert_eq!(
        verdict.seen,
        Seen::Undetermined {
            class: Class::Other,
            cause: VerdictCause(Cause::Read(vec![
                Ref::binding(before_trial::INSTANCE).step(member_step("unassigned_n"))
            ])),
        }
    );
}

/// The trial refuses the second supposition of one unknown, naming it.
/// The refusal is a panic in the solve's body, which the core answers
/// as given up, with the panic's message.
#[test]
fn an_own_unknown_supposed_twice_in_one_trial_is_refused_naming_it() {
    let (mut host, loaded) = loaded(&format!(
        "{EMPTY}structure def Asm {{ param twice_n : Int = auto   sub e : E }}\n"
    ));
    let answer = host
        .answer(&loaded, &path("Asm/solves"))
        .expect("Asm/solves can be asked");
    let HostAnswer::Pending(given_up) = &answer else {
        panic!("the solve's body is refused, not {answer:?}")
    };
    assert!(given_up.contains("BodyPanicked"), "{given_up}");
    assert!(given_up.contains("twice_n"), "{given_up}");
}

#[test]
fn the_walk_reads_every_verdict_past_one_that_fails() {
    let seen = seen(&format!(
        "{EMPTY}structure def Asm {{ param n : Int = auto   sub e : E   constraint n > n   \
         constraint n == n   constraint n < n }}\n"
    ));
    let read = verdicts(&seen.readings);
    let states: Vec<(Vec<PathStep>, &Seen)> = read
        .iter()
        .map(|verdict| (verdict.constraint.typed(), &verdict.seen))
        .collect();
    assert_eq!(
        states,
        [
            (vec![PathStep::Constraint(0)], &Seen::Violated),
            (vec![PathStep::Constraint(1)], &Seen::Satisfied),
            (vec![PathStep::Constraint(2)], &Seen::Violated),
        ]
    );
    assert!(read.iter().all(|verdict| verdict.measure.is_none()));
    assert!(read.iter().all(|verdict| verdict.depended));
    assert!(!seen.stopped);
    let [Reading::Verdict(first)] = &seen.to_first_violated[..] else {
        panic!(
            "the walk stops at the first violated verdict: {:?}",
            seen.to_first_violated
        )
    };
    assert_eq!(first.constraint.typed(), [PathStep::Constraint(0)]);
    assert!(seen.stopped_at_violated);
}

#[test]
fn the_walk_visits_children_and_each_forall_element() {
    let seen = seen(
        "structure def Vent { param w : Int = 2 }\nstructure def S { param q : Int = 3   \
         constraint q > 1 }\nstructure def Asm { param n : Int = auto   sub s : S   sub \
         vents : List<Vent>   constraint vents.count == 1   forall v in vents : constraint \
         v.w > 1 }\n",
    );
    let named: Vec<Vec<PathStep>> = verdicts(&seen.readings)
        .iter()
        .map(|verdict| verdict.constraint.typed())
        .collect();
    // The count's constraint sets the count and gives no verdict, so
    // the forall block is the owner's first constraint.
    assert_eq!(
        named,
        [
            vec![
                PathStep::Constraint(0),
                PathStep::Element(PathElement::Index(0)),
            ],
            vec![member("s"), PathStep::Constraint(0)],
        ]
    );
    assert!(
        verdicts(&seen.readings)
            .iter()
            .all(|verdict| verdict.seen == Seen::Satisfied && !verdict.depended),
        "{:?}",
        seen.readings
    );
}

#[test]
fn inner_decisions_tell_none_found_from_no_value_fits() {
    let seen = seen(
        "structure def A { param none_a : Int = auto }\nstructure def B { param unfit_b : \
         Int = auto }\nstructure def Asm { param n : Int = auto   sub a : A   sub b : B }\n",
    );
    let inner: Vec<(Vec<PathStep>, &DecisionSeen)> = seen
        .inner
        .iter()
        .map(|decision| (decision.unknown.typed(), &decision.read))
        .collect();
    let of = |sub: &str, unknown: &str| {
        inner
            .iter()
            .find(|(name, _)| *name == [member(sub), member(unknown)])
            .map(|(_, read)| *read)
            .unwrap_or_else(|| panic!("{sub}.{unknown} in {inner:?}"))
    };
    assert_eq!(
        *of("a", "none_a"),
        DecisionSeen::Decision(Decision::NotDecided(Reason::NoneFound {
            stopped_by: StoppedBy::NoCandidates,
            tie: Vec::new(),
            best: None,
        }))
    );
    assert_eq!(
        *of("b", "unfit_b"),
        DecisionSeen::Decision(Decision::NotDecided(Reason::NoValueFits {
            turned_down: Vec::new(),
            inner: None,
        }))
    );
    assert_eq!(
        inner.len(),
        2,
        "only the instances below the owner: {inner:?}"
    );
}

#[test]
fn presence_reads_an_unknown_s_guards_before_the_first_trial() {
    let answer = probed(
        "structure def Asm { param flag : Bool = false   param on : Bool   param n : Int = \
         auto   where flag { param hidden : Int = auto }   where on { param maybe : Int = \
         auto } }\n",
    );
    assert_eq!(*named(&answer.presences, "n"), Presence::Own);
    assert_eq!(*named(&answer.presences, "hidden"), Presence::NotOwn);
    let Presence::Undetermined {
        guard,
        class,
        cause,
    } = named(&answer.presences, "maybe")
    else {
        panic!("an undefined guard: {:?}", answer.presences)
    };
    assert_eq!(*class, Class::Partial, "a root's parameter with no value");
    assert!(
        matches!(guard.typed()[..], [PathStep::Guard(_)]),
        "the guard cell's own step: {guard:?}"
    );
    let starts: Vec<Vec<PathStep>> = cause.iter().map(PlaceName::typed).collect();
    assert_eq!(
        starts,
        [vec![member("on")]],
        "the guard's cause starts at `on` (leaf η #11843)"
    );
}

/// The corpus entry `unknowns/undetermined-presence-in-solve-left-open`:
/// `sub b : Beam where use_b { len = auto }`, `use_b` a root's parameter
/// with no value.
const PRESENCE_ENTRY: &str =
    include_str!("../../tests/corpus/unknowns/undetermined-presence-in-solve-left-open.ri");

/// Leaf η (#11843; PRD 5.8): an unknown whose guard is undefined is of
/// undetermined presence with the guard, and with where the guard's cause
/// starts, followed before the first trial as a gap is: `Asm/auto[b.len]`
/// under `where use_b` starts at `use_b`. `x`, under no guard, is the
/// solve's own.
#[test]
fn an_unknown_of_undetermined_presence_carries_where_its_guard_s_cause_starts() {
    let answer = probed(PRESENCE_ENTRY);
    assert_eq!(*named(&answer.presences, "x"), Presence::Own);
    let undetermined: Vec<_> = answer
        .presences
        .iter()
        .filter_map(|(unknown, presence)| match presence {
            Presence::Undetermined {
                guard,
                class,
                cause,
            } => Some((unknown.typed(), guard.typed(), *class, cause.clone())),
            _ => None,
        })
        .collect();
    let [(unknown, guard, class, cause)] = undetermined.as_slice() else {
        panic!(
            "one unknown of undetermined presence, `auto[b.len]`: {:?}",
            answer.presences
        )
    };
    assert!(
        matches!(unknown[..], [PathStep::Auto(_)]),
        "the sub's `auto` site: {unknown:?}"
    );
    assert!(
        matches!(guard[..], [PathStep::Guard(_)]),
        "the guard cell's own step: {guard:?}"
    );
    assert_eq!(*class, Class::Partial, "a root's parameter with no value");
    let starts: Vec<Vec<PathStep>> = cause.iter().map(PlaceName::typed).collect();
    assert_eq!(starts, [vec![member("use_b")]], "it starts at `use_b`");
}

/// The corpus entry `gap-cause-followed-through-let`, whose four roots
/// the gap probe walks: each own unknown at each candidate the entry
/// lists.
const GAP_ENTRY: &str =
    include_str!("../../tests/corpus/solve-answers/gap-cause-followed-through-let.ri");

/// What the gap probe at `<root>/solves` answers over `source`, loaded
/// with `roots` its roots, for each of `roots`.
fn gap_probed(source: &str, roots: &[&str]) -> Vec<(String, GapProbeAnswer)> {
    gap_probed_with(source, roots, MemberKinds::built())
}

/// What [`gap_probed`] answers, its members evaluated by `member_kinds`
/// with the gap probe at `solves`.
fn gap_probed_with(
    source: &str,
    roots: &[&str],
    member_kinds: MemberKinds,
) -> Vec<(String, GapProbeAnswer)> {
    let mut host = Host::with_registration(
        Registration::new()
            .kind::<GapProbeKind>()
            .kind::<ProbeDecisionKind>(),
    );
    let loaded = host.load(
        &compiled(source),
        &member_kinds.with_solves(GapProbeKind::ID),
        &roots.iter().map(|root| in_entry(root)).collect::<Vec<_>>(),
        &Settings::default(),
    );
    let answers = roots
        .iter()
        .map(|root| {
            let solves = path(&format!("{root}/solves"));
            match host.value_at::<GapProbeAnswer>(&loaded, &solves) {
                Some(answer) => ((*root).to_owned(), (*answer).clone()),
                None => panic!(
                    "the gap probe answers at {root}/solves, not {:?}",
                    host.answer(&loaded, &solves)
                ),
            }
        })
        .collect();
    assert!(host.take_reports().is_empty());
    answers
}

/// The trials of `root` among `answers`, each with no place the walk
/// reached that the relation does not list: such a place is a defect of
/// the relation, named here.
fn trials<'a>(answers: &'a [(String, GapProbeAnswer)], root: &str) -> &'a [GapTrial] {
    let (_, answer) = answers
        .iter()
        .find(|(probed, _)| probed == root)
        .unwrap_or_else(|| panic!("{root} is probed"));
    for trial in &answer.trials {
        assert!(
            trial.unlisted.is_empty(),
            "{root} at {:?}: the walk reached places the relation does not list: {:?}",
            trial.candidate,
            trial.unlisted
        );
    }
    &answer.trials
}

/// The verdict of the constraint at `constraint` in the trial of `root`
/// at `candidate`.
fn verdict<'a>(
    trials: &'a [GapTrial],
    candidate: &Value,
    constraint: &[PathStep],
) -> &'a GapVerdict {
    let trial = trials
        .iter()
        .find(|trial| trial.candidate == *candidate)
        .unwrap_or_else(|| panic!("a trial at {candidate:?}"));
    trial
        .verdicts
        .iter()
        .find(|verdict| verdict.constraint == constraint)
        .unwrap_or_else(|| {
            panic!(
                "the trial at {candidate:?} reads {constraint:?}: {:?}",
                trial.verdicts
            )
        })
}

fn starts_of(verdict: &GapVerdict) -> Vec<Vec<PathStep>> {
    verdict.starts.iter().map(|(at, _)| at.clone()).collect()
}

/// The leaf's signal (PRD solve-on-the-core 12.2): under a trial, the
/// walk follows an undetermined verdict's cause past its first hop to
/// where its gap starts, and the part is asked whether it can affect it.
#[test]
fn gap_followed_through_let() {
    let answers = gap_probed(
        GAP_ENTRY,
        &["LetForm", "InlineForm", "BracketLet", "BracketInline"],
    );
    let load = vec![member("load")];
    let stress = vec![PathStep::Constraint(1)];
    let five = Value::length(0.005);
    for root in ["BracketLet", "BracketInline"] {
        let at = verdict(trials(&answers, root), &five, &stress);
        assert!(
            matches!(at.seen, Seen::Undetermined { .. }),
            "{root}/constraint[1] at t = 5 mm is undetermined: {at:?}"
        );
        assert_eq!(
            at.starts,
            vec![(load.clone(), false)],
            "{root}: the gap starts at `load`, which `t` cannot affect"
        );
    }
    let through_let = verdict(trials(&answers, "BracketLet"), &five, &stress);
    assert_eq!(
        through_let.first_hop,
        vec![(vec![member("stress")], true)],
        "BracketLet's first hop is the cell `stress`, which `t` can affect"
    );
    for (let_form, inline_form) in [("BracketLet", "BracketInline"), ("LetForm", "InlineForm")] {
        let constraint = if let_form == "BracketLet" {
            stress.clone()
        } else {
            vec![PathStep::Constraint(2)]
        };
        for trial in trials(&answers, let_form) {
            assert_eq!(
                starts_of(verdict(
                    trials(&answers, let_form),
                    &trial.candidate,
                    &constraint
                )),
                starts_of(verdict(
                    trials(&answers, inline_form),
                    &trial.candidate,
                    &constraint
                )),
                "{let_form} and {inline_form} at {:?}",
                trial.candidate
            );
        }
    }
    let missing = vec![member("xs"), PathStep::Element(PathElement::Index(3))];
    let count = vec![PathStep::Constraint(2)];
    for root in ["LetForm", "InlineForm"] {
        let trials = trials(&answers, root);
        for n in 1..=3 {
            let at = verdict(trials, &Value::Int(n), &count);
            assert!(
                at.starts.contains(&(missing.clone(), true)),
                "{root} at n = {n}: the gap starts at xs[3], which `n` can affect: {at:?}"
            );
        }
        let at = verdict(trials, &Value::Int(4), &count);
        assert_eq!(
            at.starts,
            vec![(vec![member("p")], false)],
            "{root} at n = 4: the gap starts at `p` alone, which `n` cannot affect"
        );
    }
}

/// The built table with its geometry member row emptied, so `blank`'s cell
/// fails: the premise of the two tests below, emptied in their own setup
/// (geometry-on-the-core 5.1, D26), as their corpus entry empties it.
fn geometry_row_emptied() -> MemberKinds {
    MemberKinds::built().without_row(MemberKind::GeometryMember)
}

/// A counting constraint that fails under a trial is followed to where its
/// failure starts (solve-left-out/counting-constraint-that-fails-blocks-
/// the-solve, D10): `S/constraint[2]` reads `blank`, whose cell failed, so
/// it starts at `S.blank`, which `x` cannot affect, and it is no solve's
/// own failure.
#[test]
fn a_failed_verdict_is_followed_to_where_its_failure_starts() {
    let answers = gap_probed_with(
        "structure def S { param x : Length = auto   let blank = box(10mm, 10mm, 10mm)   \
         constraint x >= 3mm   constraint x <= 9mm   constraint x * 100mm * 1mm <= \
         volume(blank) }\n",
        &["S"],
        geometry_row_emptied(),
    );
    let at = verdict(
        trials(&answers, "S"),
        &Value::length(0.005),
        &[PathStep::Constraint(2)],
    );
    let Seen::Failed(failed) = &at.seen else {
        panic!("S/constraint[2] fails: {at:?}");
    };
    let blank = PlaceName::new(vec![member_step("blank")], Located::Below);
    assert_eq!(failed.starts(), [blank]);
    assert_eq!(failed.solves_own(), None);
    assert_eq!(at.starts, vec![(vec![member("blank")], false)]);
}

/// A failure that reaches the verdict through a `let` is followed past it
/// to the cell it starts at: `S/constraint[2]` reads `v`, a `let` that
/// reads `blank`, whose cell failed, so it starts at `S.blank`, never at
/// `v`. Whether the part can affect the start is the start's own: `x`
/// cannot affect `blank` built from constants, and can one built from
/// `x`.
#[test]
fn a_failure_reaching_a_verdict_through_a_let_starts_where_it_failed() {
    let model = |blank: &str| {
        format!(
            "structure def S {{ param x : Length = auto   let blank = {blank}   \
             let v = volume(blank)   constraint x >= 3mm   constraint x <= 9mm   \
             constraint x * 100mm * 1mm <= v }}\n"
        )
    };
    let blank = PlaceName::new(vec![member_step("blank")], Located::Below);
    for (written, affected) in [
        ("box(10mm, 10mm, 10mm)", false),
        ("box(x, 10mm, 10mm)", true),
    ] {
        let answers = gap_probed_with(&model(written), &["S"], geometry_row_emptied());
        let at = verdict(
            trials(&answers, "S"),
            &Value::length(0.005),
            &[PathStep::Constraint(2)],
        );
        let Seen::Failed(failed) = &at.seen else {
            panic!("S/constraint[2] fails with blank = {written}: {at:?}");
        };
        assert_eq!(
            failed.starts(),
            std::slice::from_ref(&blank),
            "blank = {written}"
        );
        assert_eq!(failed.solves_own(), None, "blank = {written}");
        assert_eq!(
            at.starts,
            vec![(vec![member("blank")], affected)],
            "blank = {written}"
        );
    }
}

/// A counting constraint whose guard reads a root parameter with no value
/// is of undetermined presence, and its gap starts at that parameter,
/// which the part cannot affect.
#[test]
fn a_verdict_of_undetermined_presence_has_its_gap() {
    let answers = gap_probed(
        "structure def S { param p : Length   param x : Length = auto   constraint x >= 3mm   \
         constraint x <= 9mm where p > 1mm }\n",
        &["S"],
    );
    let at = verdict(
        trials(&answers, "S"),
        &Value::length(0.005),
        &[PathStep::Constraint(1)],
    );
    assert!(
        matches!(at.seen, Seen::PresenceUndetermined(_)),
        "S/constraint[1] is of undetermined presence: {at:?}"
    );
    assert_eq!(at.starts, vec![(vec![member("p")], false)]);
}

/// What a solve reports of a verdict at a trial (PRD 5.8, leaf η #11843)
/// is what the walk read of it: [`TrialVerdict::of`] names the verdict's
/// constraint, and gives a violated verdict as violated, an undetermined
/// one with the starts of its gap, and a failed one with where its failure
/// starts. A structure read names no constraint, so it gives no verdict:
/// the probe records one for each verdict reading alone.
#[test]
fn a_trial_verdict_is_what_the_walk_read_of_the_verdict() {
    let five = Value::length(0.005);
    let violated = gap_probed(
        "structure def S { param x : Length = auto   constraint x >= 9mm }\n",
        &["S"],
    );
    let at = verdict(trials(&violated, "S"), &five, &[PathStep::Constraint(0)]);
    assert_eq!(
        at.trial_verdict.constraint.typed(),
        [PathStep::Constraint(0)]
    );
    assert_eq!(at.trial_verdict.state, TrialState::Violated);

    let gaps = gap_probed(GAP_ENTRY, &["BracketLet"]);
    let at = verdict(
        trials(&gaps, "BracketLet"),
        &five,
        &[PathStep::Constraint(1)],
    );
    let load = PlaceName::new(vec![member_step("load")], Located::Below);
    assert_eq!(
        at.trial_verdict.constraint.typed(),
        [PathStep::Constraint(1)]
    );
    assert!(
        matches!(
            &at.trial_verdict.state,
            TrialState::Undetermined { starts, .. } if *starts == [load.clone()]
        ),
        "undetermined, its gap starting at `load`: {:?}",
        at.trial_verdict
    );

    let failed = gap_probed_with(
        "structure def S { param x : Length = auto   let blank = box(10mm, 10mm, 10mm)   \
         constraint x >= 3mm   constraint x <= 9mm   constraint x * 100mm * 1mm <= \
         volume(blank) }\n",
        &["S"],
        geometry_row_emptied(),
    );
    let trial = &trials(&failed, "S")[0];
    let at = verdict(trials(&failed, "S"), &five, &[PathStep::Constraint(2)]);
    let blank = PlaceName::new(vec![member_step("blank")], Located::Below);
    assert_eq!(
        at.trial_verdict.state,
        TrialState::Failed {
            starts: vec![blank]
        }
    );
    assert_eq!(
        trial
            .verdicts
            .iter()
            .map(|verdict| verdict.trial_verdict.state.clone())
            .collect::<Vec<_>>()[..2],
        [TrialState::Satisfied, TrialState::Satisfied]
    );
}

/// A guarded sub whose own constraint counts for no unknown.
const CHILD: &str = "structure def Child { param len : Length = 1mm   constraint len >= 0mm }\n";

/// The read of `s`'s problem in the trial of `root` among `answers` whose
/// candidate is 2, a structure read that gave no value.
fn s_problem_read<'a>(answers: &'a [(String, GapProbeAnswer)], root: &str) -> &'a GapStructure {
    let trial = trials(answers, root)
        .iter()
        .find(|trial| trial.candidate == Value::Int(2))
        .unwrap_or_else(|| panic!("{root} has a trial at 2"));
    trial
        .structures
        .iter()
        .find(|read| read.read == Structure::Problem && read.at == [member("s")])
        .unwrap_or_else(|| {
            panic!(
                "{root}'s trial at 2 reads s's problem to no value: {:?}",
                trial.structures
            )
        })
}

/// A walk of a part follows a structure read that gave no value to where
/// it starts, as it does a verdict. Reading `s`'s problem reports `s`'s
/// presence, decided by its guard: undefined where `g`, a root parameter
/// with no value, is read, so the read's gap starts at `g`; failed where
/// `blank`, whose cell fails, is read, so its failure starts at `blank`.
/// `n` can affect neither, though the guard reads `n`.
#[test]
fn a_structure_read_that_gave_no_value_is_followed_to_where_it_starts() {
    let undetermined = gap_probed(
        &format!(
            "{CHILD}structure def Top {{ param g : Length   let n : Int = auto   \
             constraint n >= 2   sub s : Child where n * 1mm > g }}\n"
        ),
        &["Top"],
    );
    let read = s_problem_read(&undetermined, "Top");
    assert!(
        matches!(read.fate, Fate::PresenceUndetermined(_)),
        "s's presence is undetermined: {read:?}"
    );
    assert_eq!(read.starts, vec![(vec![member("g")], false)]);
    let failed = gap_probed_with(
        &format!(
            "{CHILD}structure def Blocked {{ let blank = box(10mm, 10mm, 10mm)   \
             let n : Int = auto   constraint n >= 2   \
             sub s : Child where n * 1mm * 1mm * 1mm > volume(blank) }}\n"
        ),
        &["Blocked"],
        geometry_row_emptied(),
    );
    let read = s_problem_read(&failed, "Blocked");
    assert!(
        matches!(read.fate, Fate::Failed(_)),
        "s's presence fails: {read:?}"
    );
    assert_eq!(read.starts, vec![(vec![member("blank")], false)]);
}

/// A walk of a part follows an elements read of a counted collection to
/// where its count's gap starts. `xs`'s count is `n + g`, `g` a root
/// parameter with no value: reading `xs`'s elements reports its count cell
/// undefined, by the binding `count`, which is the counted child's count
/// cell in the instance the walk read from; that cell's gap starts at `g`,
/// which `n` cannot affect, under every candidate.
#[test]
fn an_elements_read_whose_count_is_undefined_is_followed_to_where_it_starts() {
    let answers = gap_probed(
        "structure def Vent { param w : Int = 2 }\nstructure def Top { param g : Int   \
         let n : Int = auto   sub xs : List<Vent>   constraint xs.count == n + g }\n",
        &["Top"],
    );
    let trials = trials(&answers, "Top");
    assert!(!trials.is_empty(), "the probe tries n");
    for trial in trials {
        let read = trial
            .structures
            .iter()
            .find(|read| read.read == Structure::Elements && read.at == [member("xs")])
            .unwrap_or_else(|| {
                panic!(
                    "the trial at {:?} reads xs's elements to no value: {:?}",
                    trial.candidate, trial.structures
                )
            });
        assert!(
            matches!(read.fate, Fate::PresenceUndetermined(_)),
            "xs's elements are of undetermined presence at {:?}: {read:?}",
            trial.candidate
        );
        assert_eq!(
            read.starts,
            vec![(vec![member("g")], false)],
            "at {:?}",
            trial.candidate
        );
    }
}

/// An inner unknown whose solve failed as its own is read as that failure,
/// not as a failed read: acceptance shows nothing for it (C4).
#[test]
fn an_inner_decision_shares_its_solve_s_own_failure() {
    let answers = gap_probed(
        "structure def Inner { param fails : Length = auto   param len : Length = 1mm   \
         constraint fails >= len }\n\
         structure def Asm { param t : Length = auto   sub b : Inner { len = t }   \
         constraint t >= 1mm }\n",
        &["Asm"],
    );
    let trial = &trials(&answers, "Asm")[0];
    let inner: Vec<(Vec<PathStep>, &DecisionSeen)> = trial
        .inner
        .iter()
        .map(|decision| (decision.unknown.typed(), &decision.read))
        .collect();
    assert_eq!(
        inner,
        [(
            vec![member("b"), member("fails")],
            &DecisionSeen::SolvesOwn(SolveFailure::NotBuiltYet {
                kind: UnbuiltSolve::DiscreteSearch,
            }),
        )]
    );
}

/// The constraints each of `source`'s `Asm` trials read, by the unknown
/// it supposed.
fn read_by_part(source: &str) -> Vec<(Vec<PathStep>, Vec<Vec<PathStep>>)> {
    let answers = gap_probed(source, &["Asm"]);
    trials(&answers, "Asm")
        .iter()
        .map(|trial| {
            (
                trial.unknown.clone(),
                trial
                    .verdicts
                    .iter()
                    .map(|verdict| verdict.constraint.clone())
                    .collect(),
            )
        })
        .collect()
}

/// The constraints the trials supposing `unknown` read.
fn read_for(read: &[(Vec<PathStep>, Vec<Vec<PathStep>>)], unknown: &str) -> Vec<Vec<PathStep>> {
    read.iter()
        .filter(|(supposed, _)| *supposed == [member(unknown)])
        .flat_map(|(_, constraints)| constraints.iter().cloned())
        .collect()
}

#[test]
fn the_part_walk_reads_no_constraint_the_part_cannot_affect() {
    let read = read_by_part(
        "structure def Asm { param u : Length = auto   param v : Length = auto   constraint u \
         >= 1mm   constraint v >= 1mm }\n",
    );
    for (unknown, own) in [("u", 0), ("v", 1)] {
        let constraints = read_for(&read, unknown);
        assert!(
            !constraints.is_empty()
                && constraints
                    .iter()
                    .all(|at| *at == [PathStep::Constraint(own)]),
            "{unknown}'s trials read its own constraint alone: {constraints:?}"
        );
    }
}

/// Of a block over a keyed collection, the walk of a part reads the verdict
/// on each entry the part can affect, and on every one where the block's body
/// reads what the part can affect.
#[test]
fn the_part_walk_reads_a_block_s_verdicts_on_the_entries_the_part_can_affect() {
    for (given, bound, on) in [("u", "7mm", &["a"][..]), ("5mm", "u", &["a", "b"])] {
        let read = read_by_part(&format!(
            "structure def Leaf {{ param t : Length = 1mm }}\nstructure def Asm {{ param u : \
             Length = auto   sub xs : Keyed<Leaf> {{ \"a\" => {{ t = {given} }}   \"b\" => {{ t = \
             9mm }} }}   forall e in self.xs: constraint e.t <= {bound} }}\n"
        ));
        let read: HashSet<Vec<PathStep>> = read_for(&read, "u").into_iter().collect();
        let expected = on.iter().map(|key| {
            let entry = PathElement::Key(PathKey::new(*key));
            vec![PathStep::Constraint(0), PathStep::Element(entry)]
        });
        assert_eq!(
            read,
            expected.collect(),
            "`a` is given {given}, bound by {bound}"
        );
    }
}

#[test]
fn the_part_walk_visits_an_instance_a_let_makes_that_no_constraint_reads() {
    let read = read_by_part(
        "structure def Plate { param t : Length   constraint t >= 2mm }\nstructure def Asm { \
         param u : Length = auto   let d = Plate(t: u) }\n",
    );
    let for_u = read_for(&read, "u");
    assert!(
        for_u.iter().any(|at| matches!(
            at.as_slice(),
            [PathStep::Member(d), PathStep::Made(_), PathStep::Constraint(0)] if d.as_str() == "d"
        )),
        "u's trials read the constraint of the instance `d` makes: {for_u:?}"
    );
}

/// Reproduces defect `review:11837:19d830ff9f60`: below an instance the
/// part reaches whole, the walk visits the instance a `let` makes, though
/// no source reaches it. Each element of `xs` exists only by `n`'s count,
/// so the constraint of the Plate each element's `d` makes counts for
/// `n`, and is violated (t = w = 2 mm < 3 mm).
#[test]
fn the_part_walk_visits_a_let_made_instance_below_an_instance_reached_whole() {
    let answers = gap_probed(
        "structure def Plate { param t : Length   constraint t >= 3mm }\nstructure def Vent { \
         param w : Length = 2mm   let d = Plate(t: w) }\nstructure def Asm { param n : Int = \
         auto   sub xs : List<Vent>   constraint xs.count == n }\n",
        &["Asm"],
    );
    let trials = trials(&answers, "Asm");
    assert!(!trials.is_empty(), "the probe tries n");
    for trial in trials {
        let Value::Int(n) = trial.candidate else {
            panic!("n's candidates are integers: {:?}", trial.candidate)
        };
        let made: Vec<(u64, &Seen)> = trial
            .verdicts
            .iter()
            .filter_map(|verdict| match verdict.constraint.as_slice() {
                [
                    PathStep::Member(xs),
                    PathStep::Element(PathElement::Index(i)),
                    PathStep::Member(d),
                    PathStep::Made(_),
                    PathStep::Constraint(0),
                ] if xs.as_str() == "xs" && d.as_str() == "d" => Some((*i, &verdict.seen)),
                _ => None,
            })
            .collect();
        let read: Vec<(&Vec<PathStep>, &Seen)> = trial
            .verdicts
            .iter()
            .map(|verdict| (&verdict.constraint, &verdict.seen))
            .collect();
        // The walk visits what it found last first: compare as a set.
        let mut indices: Vec<u64> = made.iter().map(|(i, _)| *i).collect();
        indices.sort_unstable();
        let expected: Vec<u64> = (0..u64::try_from(n).expect("a count")).collect();
        assert_eq!(
            indices, expected,
            "the trial at n = {n} reads the constraint of each element's `d`; it read {read:?}"
        );
        assert!(
            made.iter().all(|(_, seen)| **seen == Seen::Violated),
            "at n = {n} each element's `d` is a Plate with t = 2 mm < 3 mm; it read {read:?}"
        );
    }
}

#[test]
fn the_part_walk_visits_no_sub_the_part_does_not_reach() {
    let read = read_by_part(
        "structure def Beam { param len : Length   constraint len >= 1mm }\nstructure def Asm { \
         param u : Length = auto   param v : Length = auto   sub b = Beam(len: u)   sub c = \
         Beam(len: v) }\n",
    );
    let for_u = read_for(&read, "u");
    assert!(
        for_u.contains(&vec![member("b"), PathStep::Constraint(0)]),
        "u's trials read b's constraint: {for_u:?}"
    );
    assert!(
        !for_u.iter().any(|at| at.first() == Some(&member("c"))),
        "u's trials visit nothing of c, which u cannot reach: {for_u:?}"
    );
}

#[test]
fn the_part_walk_reads_the_decisions_of_the_instances_it_visits() {
    let answers = gap_probed(
        "structure def Inner { param len : Length   param decided_k : Length = auto   \
         constraint decided_k >= len }\nstructure def Asm { param u : Length = auto   sub b = \
         Inner(len: u) }\n",
        &["Asm"],
    );
    for trial in trials(&answers, "Asm") {
        let inner: Vec<Vec<PathStep>> = trial
            .inner
            .iter()
            .map(|decision| decision.unknown.typed())
            .collect();
        assert_eq!(
            inner,
            [vec![member("b"), member("decided_k")]],
            "the trial at {:?} reads the decision of b's unknown",
            trial.candidate
        );
    }
}

/// When `stop_at` stops a walk of a part before it enters an instance
/// below, the walk still answers, for a place of a gap inside that
/// instance, whether the part can affect it, and does not report it as a
/// place the relation fails to list. `r` divides by zero, so `b.r` and
/// `c.r` are undefined at their own cells; the part reaches `b` through its
/// input `len` and nothing of `c`. Asm's walk stops at its first verdict,
/// before it enters `b`; Full's reads on. Stopping changes how the walk
/// knows, not what the part can affect.
#[test]
fn a_stopped_part_walk_answers_for_a_place_in_an_instance_it_never_entered() {
    let answers = gap_probed(
        "structure def Beam { param len : Length   param q : Length = 0mm   let r = len / q }\n\
         structure def Asm { param stopped_u : Length = auto   sub b = Beam(len: stopped_u)   sub \
         c = Beam(len: 2mm)   constraint b.r + c.r > stopped_u / 1mm }\nstructure def Full { \
         param u : Length = auto   sub b = Beam(len: u)   sub c = Beam(len: 2mm)   constraint b.r \
         + c.r > u / 1mm }\n",
        &["Asm", "Full"],
    );
    let constraint = vec![PathStep::Constraint(0)];
    let expected = [
        (vec![member("b"), member("r")], true),
        (vec![member("c"), member("r")], false),
    ];
    for (root, stopped) in [("Asm", true), ("Full", false)] {
        let trials = trials(&answers, root);
        assert!(!trials.is_empty(), "the probe tries {root}'s unknown");
        for trial in trials {
            let read: Vec<&GapVerdict> = trial.verdicts.iter().collect();
            assert_eq!(
                trial.stopped, stopped,
                "{root} at {:?}: whether stop_at stopped the walk; it read {read:?}",
                trial.candidate
            );
            if stopped {
                assert_eq!(
                    trial
                        .verdicts
                        .iter()
                        .map(|verdict| &verdict.constraint)
                        .collect::<Vec<_>>(),
                    [&constraint],
                    "{root} at {:?}: the walk stopped at its first verdict; it read {read:?}",
                    trial.candidate
                );
            }
            let at = verdict(trials, &trial.candidate, &constraint);
            assert!(
                matches!(at.seen, Seen::Undetermined { .. }),
                "{root}/constraint[0] at {:?} is undetermined; it read {read:?}",
                trial.candidate
            );
            // Compare as a set: the follower gives each place once.
            for (what, places) in [("starts", &at.starts), ("first hop", &at.first_hop)] {
                assert!(
                    places.len() == expected.len()
                        && expected.iter().all(|place| places.contains(place)),
                    "{root} at {:?}: its gap's {what}, each with whether the part can affect \
                     it, are {expected:?}; it read {read:?}",
                    trial.candidate
                );
            }
        }
    }
}

/// The corpus entry scenario I8 reads (leaf ε₁ #11838): one objective
/// written as a sum, through a `let`, and as two objectives.
const TERM_ENTRY: &str =
    include_str!("../../tests/corpus/solve-objectives/objective-term-links-only-what-it-reads.ri");

/// A model with a conjunction of numeric comparisons, and a disjunction
/// with an enum comparison, which has no measure; both read `x`.
const MEASURED: &str = "enum Mode { A, B }\nstructure def Asm { param x : Length = auto  param \
                        mode : Mode = Mode.A  constraint x >= 3mm and x <= 9mm  constraint x > \
                        1mm or mode == Mode.A }\n";

const MEASURE_KIND: &str = "instances.measure";

/// What the term probe at `<root>/solves` answers over `source`, loaded
/// with `roots` its roots, for each of `roots`.
fn term_probed(source: &str, roots: &[&str]) -> Vec<(String, TermProbeAnswer)> {
    let mut host = Host::with_registration(Registration::new().kind::<TermProbeKind>());
    let loaded = host.load(
        &compiled(source),
        &MemberKinds::built().with_solves(TermProbeKind::ID),
        &roots.iter().map(|root| in_entry(root)).collect::<Vec<_>>(),
        &Settings::default(),
    );
    let answers = roots
        .iter()
        .map(|root| {
            let solves = path(&format!("{root}/solves"));
            match host.value_at::<TermProbeAnswer>(&loaded, &solves) {
                Some(answer) => ((*root).to_owned(), (*answer).clone()),
                None => panic!(
                    "the term probe answers at {root}/solves, not {:?}",
                    host.answer(&loaded, &solves)
                ),
            }
        })
        .collect();
    assert!(host.take_reports().is_empty());
    answers
}

fn millimetres(value: f64) -> Value {
    Value::length(value / 1000.0)
}

/// Whether a verdict seen as `seen` is in the state `state` implies.
fn state_is(seen: &Seen, state: KBool) -> bool {
    matches!(
        (seen, state),
        (Seen::Satisfied, KBool::True)
            | (Seen::Violated, KBool::False)
            | (Seen::Undetermined { .. }, KBool::Undef)
    )
}

#[test]
fn a_part_walk_asked_for_measures_reads_one_beside_each_verdict_with_a_value() {
    let answers = term_probed(MEASURED, &["Asm"]);
    let [(_, answer)] = answers.as_slice() else {
        unreachable!("one root")
    };
    for trial in &answer.trials {
        let constraints: Vec<&Vec<PathStep>> = trial.verdicts.iter().map(|(at, ..)| at).collect();
        assert_eq!(
            constraints,
            [
                &vec![PathStep::Constraint(0)],
                &vec![PathStep::Constraint(1)]
            ],
            "the part of `x` reads both constraints"
        );
        let (_, seen, measure) = &trial.verdicts[0];
        match measure {
            Some(Measure::Of(tree)) => {
                assert_eq!(tree.comparisons().len(), 2);
                assert!(
                    state_is(seen, tree.state()),
                    "{seen:?} is {:?}",
                    tree.state()
                );
            }
            other => panic!("x >= 3mm and x <= 9mm has a measure, not {other:?}"),
        }
        assert_eq!(
            trial.verdicts[1].2,
            Some(Measure::None),
            "a disjunction with an enum comparison is no combination of numeric comparisons"
        );
    }
}

#[test]
fn a_part_walk_asked_nothing_reads_no_measure() {
    let mut host = Host::with_registration(
        Registration::new()
            .kind::<GapProbeKind>()
            .kind::<ProbeDecisionKind>(),
    );
    let loaded = host.load(
        &compiled(MEASURED),
        &MemberKinds::built().with_solves(GapProbeKind::ID),
        &[in_entry("Asm")],
        &Settings::default(),
    );
    let answer = host
        .value_at::<GapProbeAnswer>(&loaded, &path("Asm/solves"))
        .expect("the gap probe answers at Asm/solves");
    let verdicts: Vec<&GapVerdict> = answer
        .trials
        .iter()
        .flat_map(|trial| &trial.verdicts)
        .collect();
    assert!(!verdicts.is_empty(), "the walk reads verdicts");
    assert!(
        verdicts.iter().all(|verdict| !verdict.measured),
        "a walk not asked for measures leaves every slot empty: {verdicts:?}"
    );
    assert_eq!(host.body_runs().of_kind(MEASURE_KIND), 0);
    assert!(host.take_reports().is_empty());
}

/// Scenario I8 (PRD solve-on-the-core 5.6, leaf ε₁ #11838): a term is one
/// cell whatever form its objective is written in, its value under a trial
/// the term's own, and an unassigned unknown leaves undefined only the
/// terms that read it.
#[test]
fn scenario_i8() {
    let answers = term_probed(TERM_ENTRY, &["Frame", "FrameLet", "FrameTwo"]);
    for (root, answer) in &answers {
        let [first, second] = answer.trials.as_slice() else {
            panic!("{root}: the probe opens two trials: {answer:?}")
        };
        let positions: Vec<(usize, usize)> = first
            .terms
            .iter()
            .map(|seen| (seen.term.objective(), seen.term.term()))
            .collect();
        let expected = if root == "FrameTwo" {
            vec![(0, 0), (1, 0)]
        } else {
            vec![(0, 0), (0, 1)]
        };
        assert_eq!(positions, expected, "{root}: each term by its positions");
        for seen in first.terms.iter().chain(&second.terms) {
            assert!(
                seen.term.typed().is_empty(),
                "{root}: a term of the owner's own"
            );
        }
        let values: Vec<&TermValue> = first.terms.iter().map(|seen| &seen.value).collect();
        assert_eq!(
            values,
            [
                &TermValue::Value(millimetres(4.0)),
                &TermValue::Value(millimetres(6.0))
            ],
            "{root}: rail 4 mm, post 6 mm"
        );
        assert_eq!(second.terms.len(), 2, "{root}: {:?}", second.terms);
        assert!(
            matches!(
                second.terms[0].value,
                TermValue::Undefined {
                    class: Class::Other,
                    ..
                }
            ),
            "{root}: rail's term, rail not assigned, is undefined of class other: {:?}",
            second.terms[0]
        );
        assert_eq!(
            second.terms[1].value,
            TermValue::Value(millimetres(2.0)),
            "{root}: post's term has its value"
        );
        for trial in [first, second] {
            for (constraint, seen, measure) in &trial.verdicts {
                match measure {
                    Some(Measure::Of(tree)) => assert!(
                        state_is(seen, tree.state()),
                        "{root} {constraint:?}: {seen:?} is {:?}",
                        tree.state()
                    ),
                    other => panic!("{root} {constraint:?} has a measure, not {other:?}"),
                }
            }
        }
    }
    let (_, frame_let) = answers
        .iter()
        .find(|(root, _)| root == "FrameLet")
        .expect("FrameLet is probed");
    assert!(
        matches!(frame_let.trials[1].total, TermValue::Undefined { .. }),
        "FrameLet's `total` reads the unassigned rail: {:?}",
        frame_let.trials[1].total
    );
}

/// The models of each term's objective line (leaf ζ #11842): scenario R1's
/// `AsmBP` (corpus entry `solve-ranks/two-parts-of-opposite-sense-in-one-rank`),
/// a braces line over a parameter its writer gives `auto` (`Asm`), and a
/// braces line over a sub's own unknown (`AsmOwn`, solved at `AsmOwn.p`).
const LINES: &str = "structure def BeamL { param len : Length   constraint len >= 10mm   \
                     constraint len <= 100mm   minimize len }\n\
                     structure def Peg   { param h : Length     constraint h >= 0mm      \
                     constraint h <= 50mm      maximize h }\n\
                     structure def AsmBP     { sub a : BeamL { len = auto }   \
                     sub p : Peg { h = auto }\n                          \
                     constraint self.p.h <= self.a.len\n                          \
                     maximize self.p.h }\n\
                     structure def Plate { param t : Length   minimize t }\n\
                     structure def Asm { sub p : Plate { t = auto   maximize t } }\n\
                     structure def PlateOwn { param t : Length = auto   constraint t >= 3mm   \
                     minimize t }\n\
                     structure def AsmOwn { sub p : PlateOwn { maximize t } }\n";

/// What the term probe at each of `solves` answers over `source`, loaded
/// with `roots` its roots.
fn term_probed_at(source: &str, roots: &[&str], solves: &[&str]) -> Vec<TermProbeAnswer> {
    let mut host = Host::with_registration(Registration::new().kind::<TermProbeKind>());
    let loaded = host.load(
        &compiled(source),
        &MemberKinds::built().with_solves(TermProbeKind::ID),
        &roots.iter().map(|root| in_entry(root)).collect::<Vec<_>>(),
        &Settings::default(),
    );
    let answers = solves
        .iter()
        .map(
            |at| match host.value_at::<TermProbeAnswer>(&loaded, &path(at)) {
                Some(answer) => (*answer).clone(),
                None => panic!(
                    "the term probe answers at {at}, not {:?}",
                    host.answer(&loaded, &path(at))
                ),
            },
        )
        .collect();
    assert!(host.take_reports().is_empty());
    answers
}

/// Each term the probe's trials read, as its objective's line, sense,
/// writer and braces instance, ordered by line; the same in both trials.
fn lines_of(answer: &TermProbeAnswer) -> Vec<(String, Sense, Writer, Option<Vec<PathStep>>)> {
    let in_trial = |index: usize| {
        let mut lines: Vec<_> = answer.trials[index]
            .terms
            .iter()
            .map(|seen| {
                let ObjectiveLine {
                    writer,
                    line,
                    sense,
                    in_braces_of,
                } = seen.objective.clone();
                (line.to_string(), sense, writer, in_braces_of)
            })
            .collect();
        lines.sort_by(|a, b| a.0.cmp(&b.0));
        lines
    };
    let first = in_trial(0);
    assert_eq!(first, in_trial(1), "both trials read the same terms");
    first
}

/// Each term the walk reads names its objective's line, sense, writer and
/// the instance whose braces hold it (spec 2.2, "Writer"; leaf ζ #11842).
/// A line's writer is the instance whose definition's text holds it, typed
/// below the solve's owner; a braces line's is the instance that wrote the
/// braces, and where that is the owner's own declarer it is outside the
/// owner.
#[test]
fn each_term_names_its_objective_line_and_writer() {
    let answers = term_probed_at(
        LINES,
        &["AsmBP", "Asm", "AsmOwn"],
        &["AsmBP/solves", "Asm/solves", "AsmOwn.p/solves"],
    );
    let [asm_bp, asm, asm_own] = answers.as_slice() else {
        unreachable!("three solves")
    };
    let line =
        |text: &str, sense, writer, in_braces_of| (text.to_owned(), sense, writer, in_braces_of);
    let below = |steps: &[&str]| Writer::Below(steps.iter().map(|step| member(step)).collect());
    assert_eq!(
        lines_of(asm_bp),
        [
            line("maximize h", Sense::Maximize, below(&["p"]), None),
            line("maximize self.p.h", Sense::Maximize, below(&[]), None),
            line("minimize len", Sense::Minimize, below(&["a"]), None),
        ],
        "AsmBP's own line is the owner's; BeamL's is `.a`'s and Peg's `.p`'s"
    );
    assert_eq!(
        lines_of(asm),
        [
            line(
                "maximize t",
                Sense::Maximize,
                below(&[]),
                Some(vec![member("p")])
            ),
            line("minimize t", Sense::Minimize, below(&["p"]), None),
        ],
        "the braces line in `Asm.p` is written by `Asm`"
    );
    assert_eq!(
        lines_of(asm_own),
        [
            line(
                "maximize t",
                Sense::Maximize,
                Writer::OwnersWriter,
                Some(vec![])
            ),
            line("minimize t", Sense::Minimize, below(&[]), None),
        ],
        "solved at `AsmOwn.p`, its braces line's writer is the owner's writer, outside it"
    );
}

/// A term undefined for a cause the part cannot affect (`load` given no
/// value) and one undefined for the part's own unknown (`rail`, which the
/// term probe's second trial assigns nothing); `AsmY`, `AsmK` and `AsmKX`
/// for what reads an objective directly (leaf ζ #11842).
const TERM_GAPS: &str = "structure def Bracket { param t : Length = auto   param load : Force   \
                         constraint t >= 3mm   constraint t <= 12mm   minimize t * load }\n\
                         structure def RailPost { param rail : Length = auto   \
                         param post : Length = auto   minimize rail + post }\n\
                         structure def BeamL { param len : Length   constraint len >= 10mm   \
                         constraint len <= 100mm   minimize len }\n\
                         structure def Beam { param len : Length   param k : Length = auto   \
                         constraint k >= len / 2   constraint k <= len   minimize k }\n\
                         structure def Thing { param x : Length   minimize x }\n\
                         structure def AsmY { sub a : BeamL { len = auto }   \
                         let y : Length = auto   constraint y <= self.a.len }\n\
                         structure def AsmK { sub a : Beam { len = auto } }\n\
                         structure def AsmKX { sub a : Beam { len = auto }   \
                         sub b : Thing { x = self.a.k } }\n";

/// An undefined term's gap is followed through the trial as an
/// undetermined verdict's is, and the part is asked of each start: `t * load`
/// under t = 5 mm starts at `load`, which the part {t} cannot affect; `rail`'s
/// term with `rail` assigned nothing starts where the part can. A term with
/// a value has no gap.
#[test]
fn an_undefined_terms_gap_is_followed_and_the_part_asked_of_each_start() {
    let answers = term_probed_at(
        TERM_GAPS,
        &["Bracket", "RailPost"],
        &["Bracket/solves", "RailPost/solves"],
    );
    let [bracket, rail_post] = answers.as_slice() else {
        unreachable!("two solves")
    };
    let trial = &bracket.trials[0];
    let [term] = trial.terms.as_slice() else {
        panic!("`minimize t * load` is one term: {:?}", trial.terms)
    };
    assert!(
        matches!(term.value, TermValue::Undefined { .. }),
        "t * load with load given no value: {:?}",
        term.value
    );
    let gap = term.gap.as_ref().expect("an undefined term has its gap");
    let starts: Vec<Vec<PathStep>> = gap.starts().iter().map(PlaceName::typed).collect();
    assert_eq!(starts, [vec![member("load")]], "the gap starts at `load`");
    assert_eq!(
        trial.term_affects,
        [vec![false]],
        "the part {{t}} cannot affect `load`"
    );

    let trial = &rail_post.trials[1];
    let [rail, post] = trial.terms.as_slice() else {
        panic!("`minimize rail + post` is two terms: {:?}", trial.terms)
    };
    assert!(matches!(rail.value, TermValue::Undefined { .. }));
    let rail_starts = rail.gap.as_ref().expect("rail's term has its gap").starts();
    assert!(!rail_starts.is_empty());
    assert!(
        trial.term_affects[0].iter().all(|affects| *affects),
        "the part can affect where an unassigned own unknown's gap starts: {:?}",
        trial.term_affects
    );
    assert_eq!(post.gap, None, "a term with a value has no gap");
    assert_eq!(trial.term_affects[1], Vec::<bool>::new());
}

/// Leaf η (#11843; PRD 5.8): a term that is its objective's whole
/// expression, its objective's only term, carries its text, the
/// objective's line after its sense word: `minimize t * load` gives `t *
/// load` (the term `t` scaled by the constant `load`, whose cell holds `t *
/// load`), and a line in braces is read alike (`maximize t`, written by
/// `Asm` in `Asm.p`'s braces; `maximize self.p.h`, `AsmBP`'s own). A term's
/// cell carries its constant factors and its sign, and a `let` changes no
/// answer, so `minimize 2 * k`, `maximize -k` and `minimize total` are each
/// one term with their line's text. A term that is part of a sum
/// (`minimize rail + post`) has no text of its own: nothing re-renders an
/// expression.
#[test]
fn a_term_that_is_its_objective_s_whole_expression_carries_its_text() {
    let texts = |answer: &TermProbeAnswer| -> Vec<(String, Option<String>)> {
        let mut texts: Vec<_> = answer.trials[0]
            .terms
            .iter()
            .map(|seen| {
                (
                    seen.objective.line.to_string(),
                    seen.text.as_deref().map(str::to_owned),
                )
            })
            .collect();
        texts.sort();
        texts
    };
    let text = |line: &str, text: Option<&str>| (line.to_owned(), text.map(str::to_owned));
    let answers = term_probed_at(
        TERM_GAPS,
        &["Bracket", "RailPost"],
        &["Bracket/solves", "RailPost/solves"],
    );
    assert_eq!(
        texts(&answers[0]),
        [text("minimize t * load", Some("t * load"))]
    );
    assert_eq!(
        texts(&answers[1]),
        [
            text("minimize rail + post", None),
            text("minimize rail + post", None),
        ]
    );
    let answers = term_probed_at(LINES, &["AsmBP", "Asm"], &["AsmBP/solves", "Asm/solves"]);
    assert_eq!(
        texts(&answers[0]),
        [
            text("maximize h", Some("h")),
            text("maximize self.p.h", Some("self.p.h")),
            text("minimize len", Some("len")),
        ]
    );
    assert_eq!(
        texts(&answers[1]),
        [text("maximize t", Some("t")), text("minimize t", Some("t"))]
    );
    let shapes = "structure def Shapes { param k : Length = auto   param j : Length = auto   \
                  let total = k * j   constraint k >= 1mm   constraint j >= 1mm   \
                  minimize 2 * k   maximize -k   minimize total }\n";
    let answers = term_probed_at(shapes, &["Shapes"], &["Shapes/solves"]);
    assert_eq!(
        texts(&answers[0]),
        [
            text("maximize -k", Some("-k")),
            text("minimize 2 * k", Some("2 * k")),
            text("minimize total", Some("total")),
        ]
    );
}

/// Each term names the part's unknowns that read its objective directly,
/// composed down to the term's instance as the part's reach is: `BeamL`'s
/// `minimize len` under `AsmY.a` is read directly by `AsmY`'s unknown of
/// `a.len` and not by `y`; `Beam`'s `minimize k` under `AsmK.a` is used for
/// `a.len` but read directly by no unknown of the part, reaching `k` only
/// through Beam's own solve (specification 1, "Reads directly"); and
/// under `AsmKX`, `Thing`'s `minimize x`, whose argument `x = self.a.k`
/// reads `a.len` only through the beam's answer, is used for `a.len` and
/// read directly by no unknown of the part: the direct reach goes down by
/// the routes an argument reads directly, not by every route a part can
/// affect.
#[test]
fn each_term_names_the_parts_unknowns_that_read_its_objective_directly() {
    let answers = term_probed_at(
        TERM_GAPS,
        &["AsmY", "AsmK", "AsmKX"],
        &["AsmY/solves", "AsmK/solves", "AsmKX/solves"],
    );
    let [asm_y, asm_k, asm_kx] = answers.as_slice() else {
        unreachable!("three solves")
    };
    let trial = &asm_y.trials[0];
    let y = vec![member("y")];
    let len: Vec<&Vec<PathStep>> = trial.part.iter().filter(|unknown| **unknown != y).collect();
    let [len] = len.as_slice() else {
        panic!("AsmY's part is `a.len` and `y`: {:?}", trial.part)
    };
    let [term] = trial.terms.as_slice() else {
        panic!(
            "AsmY's part uses BeamL's `minimize len` alone: {:?}",
            trial.terms
        )
    };
    assert_eq!(&*term.objective.line, "minimize len");
    let readers: Vec<Vec<PathStep>> = term
        .read_directly_by
        .iter()
        .map(UnknownName::typed)
        .collect();
    assert_eq!(
        readers,
        [(*len).clone()],
        "read directly by `a.len`, not `y`"
    );

    let trial = &asm_k.trials[0];
    let [term] = trial.terms.as_slice() else {
        panic!("AsmK's part uses Beam's `minimize k`: {:?}", trial.terms)
    };
    assert_eq!(&*term.objective.line, "minimize k");
    assert!(
        term.read_directly_by.is_empty(),
        "read directly by no unknown of the part: {:?}",
        term.read_directly_by
    );

    let trial = &asm_kx.trials[0];
    let lines: Vec<&str> = trial
        .terms
        .iter()
        .map(|term| &*term.objective.line)
        .collect();
    assert!(
        lines.contains(&"minimize x"),
        "`minimize x` is used for `a.len` through the beam's answer: {lines:?}"
    );
    for term in &trial.terms {
        assert!(
            term.read_directly_by.is_empty(),
            "`{}` is read directly by no unknown of AsmKX's part: {:?}",
            term.objective.line,
            term.read_directly_by
        );
    }
}
