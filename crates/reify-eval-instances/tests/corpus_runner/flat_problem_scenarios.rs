//! Scenario V6 (docs/prds/solve-on-the-core.md 12.2, leaf κ₁ #11846): a
//! part's plain formulas as one flat problem. `scenario_v6_marks_not_plain`
//! holds that a counting constraint the part reaches other than through
//! plain formulas is left out of the flat problem, named with why, for each
//! reason; that a link read absent before the first trial is neither taken
//! nor left out; that an instance whose constraints cannot be listed makes
//! the problem not whole; and that a part reached only through plain
//! formulas gives a whole one. `scenario_v6` holds, over every entry a
//! whole-corpus scenario compiles (scenario_corpus.rs), that each flat
//! problem the module builds is the instance's problem: at each point its
//! own derived domains give, every comparison of every constraint it takes
//! has, by the solver's arithmetic, the two sides the engine's measure has
//! under a trial of that point, every verdict the solver gives is the
//! engine's, and no constraint it takes is one the engine reads absent
//! (the probe, v6_probe.rs). A group's flat problem leaves nothing out for
//! an unknown outside the group, and the module has no defect on a part
//! short of its group either.

use std::collections::BTreeMap;

use reify_core::{InstancePath, PathStep};
use reify_eval_instances::flat_problem::NotPlainBecause;
use reify_eval_instances::{
    ChildInstancesAnswer, ConstraintName, Host, HostAnswer, Loaded, MemberKinds, PlaceName,
    Settings,
};
use reify_eval_source::{MemberKind, default_roots};

use crate::compile_step::{compiled, entry_file};
use crate::corpus_tree::{self, LoadedEntry};
use crate::declared_roots::declared_roots;
use crate::entry::GeometryMemberRow;
use crate::evaluate_step::{path_rows, settings};
use crate::scenario_builders::{in_entry, path};
use crate::scenario_corpus::scenario_corpus;
use crate::v6_probe::{Compared, FailedClass, FlatSeen, GroupReport, V6Report, v6_host_and_kinds};

/// The entry `id` of the whole corpus, a disputed one included.
fn whole_corpus_entry(all: &[LoadedEntry], id: &str) -> LoadedEntry {
    all.iter()
        .find(|entry| entry.id.to_string() == id)
        .cloned()
        .unwrap_or_else(|| panic!("the corpus has the entry `{id}`"))
}

/// What the probe at `root`'s `solves` answered, `entry`'s entry file
/// compiled and loaded with that one root on the V6 host; the host holds
/// no report of its core.
fn probed(entry: &LoadedEntry, root: &str) -> V6Report {
    let file = entry_file(entry).unwrap_or_else(|| panic!("{} has one entry file", entry.id));
    let definitions = compiled(entry, file, &file.text)
        .unwrap_or_else(|problem| panic!("{problem}"))
        .definitions;
    let (mut host, kinds) = v6_host_and_kinds();
    let loaded = host.load(
        &definitions,
        &kinds,
        &[in_entry(root)],
        &Settings::default(),
    );
    let solves = path(&format!("{root}/solves"));
    let report = host
        .value_at::<V6Report>(&loaded, &solves)
        .unwrap_or_else(|| panic!("{}: `{solves}` answers the probe's report", entry.id));
    let reports = host.take_reports();
    assert!(
        reports.is_empty(),
        "{}: the host holds no report: {reports:#?}",
        entry.id
    );
    (*report).clone()
}

/// The flat problem of the one part of `reports` (a report's groups, or
/// its parts short of a group), whose unknowns are the paths `unknowns`.
fn the_part<'r>(
    reports: &'r [GroupReport],
    entry: &str,
    root: &str,
    unknowns: &[&str],
) -> &'r FlatSeen {
    let [report] = reports else {
        panic!("{entry}: `{root}` has one such part: {reports:#?}");
    };
    let names: Vec<Vec<PathStep>> = report.unknowns.iter().map(|name| name.typed()).collect();
    let expected: Vec<Vec<PathStep>> = unknowns.iter().map(|text| steps(text)).collect();
    assert_eq!(
        names,
        expected,
        "{entry}: `{root}`'s part is {{{}}}",
        unknowns.join(", ")
    );
    report.flat.as_ref().unwrap_or_else(|failed| {
        panic!(
            "{entry}: `{root}`'s part {{{}}}: {failed:?}",
            unknowns.join(", ")
        )
    })
}

/// The steps below its root of the path `text`.
fn steps(text: &str) -> Vec<PathStep> {
    path(text).steps().to_vec()
}

/// The steps of the root's own constraints `ks`.
fn own(ks: &[u64]) -> Vec<Vec<PathStep>> {
    ks.iter().map(|&k| vec![PathStep::Constraint(k)]).collect()
}

/// The steps of the root's own constraint `k`.
fn constraint(k: u64) -> Vec<PathStep> {
    vec![PathStep::Constraint(k)]
}

fn typed(names: &[ConstraintName]) -> Vec<Vec<PathStep>> {
    names.iter().map(ConstraintName::typed).collect()
}

/// `flat` takes exactly the constraints `plain`, leaves out exactly
/// `not_plain`, each with its reason, and could not list the constraints of
/// exactly the instances `unentered`, each by its steps below `root`; it is
/// whole exactly where it leaves out nothing and misses no instance.
fn assert_split(
    flat: &FlatSeen,
    entry: &str,
    root: &str,
    plain: &[Vec<PathStep>],
    not_plain: &[(Vec<PathStep>, NotPlainBecause)],
    unentered: &[Vec<PathStep>],
) {
    assert_eq!(
        typed(&flat.plain),
        plain,
        "{entry}: `{root}`'s plain constraints: {flat:#?}"
    );
    let left_out: Vec<(Vec<PathStep>, NotPlainBecause)> = flat
        .not_plain
        .iter()
        .map(|not| (not.constraint.typed(), not.because))
        .collect();
    assert_eq!(
        left_out, not_plain,
        "{entry}: `{root}`'s constraints not plain, with why: {flat:#?}"
    );
    let missed: Vec<Vec<PathStep>> = flat.unentered.iter().map(PlaceName::typed).collect();
    assert_eq!(
        missed, unentered,
        "{entry}: `{root}`'s instances whose constraints were not listed: {flat:#?}"
    );
    assert_eq!(
        flat.whole,
        not_plain.is_empty() && unentered.is_empty(),
        "{entry}: `{root}`'s flat problem is whole exactly where nothing is left out or missed"
    );
}

/// Scenario V6, its not-plain half: a constraint reaching an element read
/// by index past a count the part moves is not plain for `Count`; one
/// reaching a member of an instance a named function makes, for
/// `MadeInstance`; one reaching what a child's own solve decides, for
/// `InnerSolve`; one reaching a braces argument under a guard the part
/// moves, for `Guarded`, as is a link whose guard is undefined before the
/// first trial; a forall block's, for `OverElements`; one that answers a
/// failure, for `NotAnExpression`; the constraints reaching the unknown
/// alone are plain. A part reached only through plain formulas gives a
/// whole flat problem. A part made of a constructor `auto` is typed by the
/// parameter that `auto` fills, and the constraint reading it through the
/// instance the call makes is left out for `MadeInstance`. A link read
/// absent before the first trial is neither taken nor left out; an
/// instance whose constraints cannot be listed makes the problem not whole
/// even where nothing is left out. A part short of its group leaves out
/// each constraint that also counts for an unknown outside it, for
/// `OtherUnknown`, and never reads that unknown as a value.
#[test]
fn scenario_v6_marks_not_plain() {
    let (all, problems) = corpus_tree::load_corpus(&corpus_tree::corpus_root());
    assert!(problems.is_empty(), "the corpus loads: {problems:#?}");

    // M: `n >= 3`, `n <= 6`, `vents[2].area >= 1mm` (`vents.count == n`
    // has no `constraint[k]`). The part moves the count, so no element's
    // constraints can be listed before the first trial: `vents` is
    // unentered.
    let id = "trial-infeasibility/index-past-end-under-trial-infeasible";
    let report = probed(&whole_corpus_entry(&all, id), "M");
    let flat = the_part(&report.groups, id, "M", &["M.n"]);
    assert_split(
        flat,
        id,
        "M",
        &own(&[0, 1]),
        &[(constraint(2), NotPlainBecause::Count)],
        &[steps("M.vents")],
    );

    // AsmN: `u == 20mm`, `d.t <= 30mm` with `let d = mk(u)`. Disputed
    // (esc-11840-1), so read from the whole corpus: its source stands. The
    // plate `mk(u)` makes, `AsmN.d/made[0,0]`, is made by a formula the
    // part moves: unentered.
    let id = "solve-counts/instance-made-behind-named-function";
    let report = probed(&whole_corpus_entry(&all, id), "AsmN");
    let flat = the_part(&report.groups, id, "AsmN", &["AsmN.u"]);
    assert_split(
        flat,
        id,
        "AsmN",
        &own(&[0]),
        &[(constraint(1), NotPlainBecause::MadeInstance)],
        &[steps("AsmN.d/made[0,0]")],
    );

    // Asm: `u >= 1mm`, `u <= 99mm`, `self.a.k <= 40mm` with `a`'s `k`
    // decided by `a`'s own solve; `a`'s own `k == 100mm - len` counts for
    // `u` too (`len = u`), as the walk of the part reads it, and reaches
    // that same `k`.
    let id = "solve-counts/owner-constraint-on-child-decision-counts";
    let report = probed(&whole_corpus_entry(&all, id), "Asm");
    let flat = the_part(&report.groups, id, "Asm", &["Asm.u"]);
    assert_split(
        flat,
        id,
        "Asm",
        &own(&[0, 1]),
        &[
            (constraint(2), NotPlainBecause::InnerSolve),
            (steps("Asm.a/constraint[0]"), NotPlainBecause::InnerSolve),
        ],
        &[],
    );

    // S: `n >= 1`, `n <= 3`, `6 / (n - 2) >= 3`, every one plain.
    let id = "solve-answers/candidate-that-makes-the-gap-is-turned-down";
    let report = probed(&whole_corpus_entry(&all, id), "S");
    let flat = the_part(&report.groups, id, "S", &["S.n"]);
    assert_split(flat, id, "S", &own(&[0, 1, 2]), &[], &[]);

    // Asm: `d.t <= 8mm` with `let d = Plate(t: auto)`, its one unknown the
    // constructor `auto` at `Asm/auto[d#0.t]`, typed by `Plate`'s
    // `t : Length`. `d.t <= 8mm` reads a member of the instance the call
    // makes; that instance's own `t >= 3mm` cannot be listed before the
    // first trial, so it is not in `not_plain`: the made instance is
    // unentered.
    let id = "unknowns/auto-in-constructor-argument-is-holders-unknown";
    let report = probed(&whole_corpus_entry(&all, id), "Asm");
    let flat = the_part(&report.groups, id, "Asm", &["Asm/auto[d#0.t]"]);
    assert_split(
        flat,
        id,
        "Asm",
        &[],
        &[(constraint(0), NotPlainBecause::MadeInstance)],
        &[steps("Asm.d/made[0]")],
    );

    // Asm: `n >= 3mm`, `n <= 5mm`, `self.a.t == 6mm` with `a`'s braces
    // `t = 6mm where n > 4mm`: the formula of `a.t` is chosen by a guard
    // the part moves.
    let id = "braces/braces-guard-reads-writer-unknown";
    let report = probed(&whole_corpus_entry(&all, id), "Asm");
    let flat = the_part(&report.groups, id, "Asm", &["Asm.n"]);
    assert_split(
        flat,
        id,
        "Asm",
        &own(&[0, 1]),
        &[(constraint(2), NotPlainBecause::Guarded)],
        &[],
    );

    // Asm: `forall b in bs: constraint b.length == t`, a verdict per
    // element (`bs.count == 2` has no `constraint[k]`).
    let id = "collections/forall-constraints-bear-on-owner-auto";
    let report = probed(&whole_corpus_entry(&all, id), "Asm");
    let flat = the_part(&report.groups, id, "Asm", &["Asm.t"]);
    assert_split(
        flat,
        id,
        "Asm",
        &[],
        &[(constraint(0), NotPlainBecause::OverElements)],
        &[],
    );

    // S: `x >= 3mm`, `x <= 9mm`, `x * 100mm * 1mm <= volume(blank)`, the
    // last answering a failure: no formula evaluates it.
    let id = "solve-left-out/counting-constraint-that-fails-blocks-the-solve";
    let report = probed(&whole_corpus_entry(&all, id), "S");
    let flat = the_part(&report.groups, id, "S", &["S.x"]);
    assert_split(
        flat,
        id,
        "S",
        &own(&[0, 1]),
        &[(constraint(2), NotPlainBecause::NotAnExpression)],
        &[],
    );

    // S: `a >= 5mm`, `a <= 3mm`, `b == 7mm`, and `a + b <= 100mm where
    // link` with `link = false`, which no unknown can affect: read absent
    // before the first trial, it ties nothing and the engine does not
    // enforce it, so the flat problem of {a, b} neither takes it nor
    // leaves it out, and is whole.
    let id = "solve-nesting/absent-link-splits-unknowns-into-parts";
    let report = probed(&whole_corpus_entry(&all, id), "S");
    let flat = the_part(&report.groups, id, "S", &["S.a", "S.b"]);
    assert_split(flat, id, "S", &own(&[0, 1, 2]), &[], &[]);

    // Asm: `x == 20mm`, and `self.b.len == x / 2 where use_b` with
    // `use_b = false`: that link is read absent, so neither taken nor left
    // out. The sub `b`, declared `where use_b`, cannot be entered, so the
    // problem is not whole though nothing is left out.
    let id = "unknowns/absent-sub-unknown-left-out-of-solve";
    let report = probed(&whole_corpus_entry(&all, id), "Asm");
    let flat = the_part(&report.groups, id, "Asm", &["Asm.x", "Asm/auto[b.len]"]);
    assert_split(flat, id, "Asm", &own(&[0]), &[], &[steps("Asm.b")]);

    // The same model with `use_b` given no value: the link's guard is
    // undefined before the first trial, so it is left out for `Guarded`.
    let id = "unknowns/undetermined-presence-in-solve-left-open";
    let report = probed(&whole_corpus_entry(&all, id), "Asm");
    let flat = the_part(&report.groups, id, "Asm", &["Asm.x", "Asm/auto[b.len]"]);
    assert_split(
        flat,
        id,
        "Asm",
        &own(&[0]),
        &[(constraint(1), NotPlainBecause::Guarded)],
        &[steps("Asm.b")],
    );

    // Asm: `self.a.len + self.b.len == 120mm` and `self.a.len - self.b.len
    // == 20mm`, `a` and `b` each given `len = auto`, each child bounding
    // its own `len`. The part of `a`'s `auto` alone, short of its group:
    // both of the owner's constraints count for `b`'s `auto` too, so are
    // left out for `OtherUnknown`, never reading it as a value; `a`'s own
    // two bounds are plain.
    let id = "unknowns/use-site-autos-solved-with-child-bounds";
    let report = probed(&whole_corpus_entry(&all, id), "Asm");
    let flat = the_part(&report.alone, id, "Asm", &["Asm/auto[a.len]"]);
    assert_split(
        flat,
        id,
        "Asm",
        &[steps("Asm.a/constraint[0]"), steps("Asm.a/constraint[1]")],
        &[
            (constraint(0), NotPlainBecause::OtherUnknown),
            (constraint(1), NotPlainBecause::OtherUnknown),
        ],
        &[],
    );
}

/// How deep a chain of single subs is followed: deeper than any corpus
/// entry writes.
const DEEPEST: usize = 16;

/// The fewest plain parts the scenario compares at a point over the
/// corpus. It compared 166 when leaf κ₁ (#11846) built the flat problem
/// (at 457 points, 1170 verdicts and 1182 comparisons); the floor sits
/// just below with room for corpus edits, and a fall below it is a loss of
/// the scenario's reach.
const FEWEST_COMPARED_PARTS: usize = 160;

/// The parts, each by its entry and the path of its instance, whose flat
/// problem holds a dependent cell (a cell between an unknown and a
/// constraint that a measure's sides do not inline) and which the scenario
/// compares at a point: the two the corpus offered when leaf κ₁ (#11846)
/// built the flat problem, read from the tally the scenario prints
/// (`TopTree` with one cell, `N2` with six).
const COMPARED_WITH_CELLS: [(&str, &str); 2] = [
    ("solve-default/default-stretch-a-limit-ends", "TopTree"),
    ("solve-sources/discrete-balance-lets", "N2"),
];

/// What the scenario met over the corpus.
#[derive(Default)]
struct Met {
    /// Each disagreement and each defect of the module: the scenario fails
    /// on any.
    problems: Vec<String>,
    /// Each part compared at a point, with how many dependent cells its
    /// flat problem holds.
    compared: Vec<(String, usize)>,
    points: usize,
    verdicts: usize,
    comparisons: usize,
    /// How many verdicts of a flat problem's constraints the engine read
    /// absent at a point: each is a problem too.
    absent: usize,
    /// Each constraint left out, counted by why.
    not_plain: BTreeMap<String, usize>,
    untyped: Vec<String>,
    read_failed: Vec<String>,
    refuted: Vec<String>,
    no_point: Vec<String>,
    /// Each instance whose problem lists unknowns but whose `solves`
    /// answered no report.
    unanswered: Vec<String>,
}

#[test]
fn scenario_v6() {
    let (entries, problems) = scenario_corpus();
    assert!(problems.is_empty(), "the corpus loads: {problems:?}");
    let mut met = Met::default();
    for entry in &entries {
        entry_met(entry, &mut met);
    }
    println!(
        "scenario V6: {} parts compared at {} points ({} verdicts, {} comparisons, {} read \
         absent)",
        met.compared.len(),
        met.points,
        met.verdicts,
        met.comparisons,
        met.absent
    );
    for (part, cells) in &met.compared {
        println!("  compared: {part} ({cells} dependent cells)");
    }
    println!("  not plain, by why: {:?}", met.not_plain);
    for (what, parts) in [
        ("untyped", &met.untyped),
        ("read before the first trial failed", &met.read_failed),
        ("refuted", &met.refuted),
        ("no derivable point", &met.no_point),
        ("solves answered no report", &met.unanswered),
    ] {
        println!("  {what}: {}", parts.len());
        for part in parts {
            println!("    {part}");
        }
    }
    assert!(
        met.problems.is_empty(),
        "{} problems:\n{}",
        met.problems.len(),
        met.problems.join("\n")
    );
    assert!(
        met.compared.len() >= FEWEST_COMPARED_PARTS,
        "the scenario compares at least {FEWEST_COMPARED_PARTS} plain parts at a point, not {}",
        met.compared.len()
    );
    assert!(
        met.compared.iter().any(|(_, cells)| *cells > 0),
        "some part compared at a point has a dependent cell in its flat problem"
    );
    for (entry, at) in COMPARED_WITH_CELLS {
        let part = format!("{entry}: `{at}`");
        assert!(
            met.compared
                .iter()
                .any(|(compared, cells)| compared.starts_with(&part) && *cells > 0),
            "{part} is compared at a point with a dependent cell in its flat problem"
        );
    }
}

/// What `entry` adds to `met`, where its source compiles.
fn entry_met(entry: &LoadedEntry, met: &mut Met) {
    let Some(file) = entry_file(entry) else {
        return;
    };
    let Ok(output) = compiled(entry, file, &file.text) else {
        return;
    };
    let definitions = output.definitions;
    let (rows, _) = path_rows(entry);
    let paths: Vec<&InstancePath> = rows.iter().map(|(path, _)| *path).collect();
    let mut roots = declared_roots(entry, &definitions, &paths);
    if roots.is_empty() {
        roots = default_roots(&definitions);
    }
    let (mut host, kinds) = v6_host_and_kinds();
    let kinds = entry_kinds(entry, kinds);
    let loaded = host.load(&definitions, &kinds, &roots, &settings(entry));
    let id = entry.id.to_string();
    for root in &roots {
        let at = InstancePath::new(root.clone());
        instance_met(&mut host, &loaded, &id, &at, 0, met);
    }
    let reports = host.take_reports();
    if !reports.is_empty() {
        met.problems
            .push(format!("{id}: the host holds reports: {reports:?}"));
    }
}

/// `kinds` with the geometry member row emptied where `entry`'s
/// `[settings]` empties it, as every run of the entry loads it.
fn entry_kinds(entry: &LoadedEntry, kinds: MemberKinds) -> MemberKinds {
    let row = entry
        .record
        .settings
        .as_ref()
        .and_then(|settings| settings.geometry_member_row);
    match row {
        Some(GeometryMemberRow::Empty) => kinds.without_row(MemberKind::GeometryMember),
        None => kinds,
    }
}

/// What the probe at the instance `at`'s `solves` answered, where its
/// problem lists unknowns, added to `met`; then each of its single subs.
fn instance_met(
    host: &mut Host,
    loaded: &Loaded,
    entry: &str,
    at: &InstancePath,
    depth: usize,
    met: &mut Met,
) {
    if depth > DEEPEST {
        return;
    }
    let Ok(problem_at) = at.then(PathStep::Problem) else {
        return;
    };
    let Ok(HostAnswer::Problem(problem)) = host.answer(loaded, &problem_at) else {
        return;
    };
    if !problem.unknowns.is_empty()
        && let Ok(solves) = at.then(PathStep::Solves)
    {
        match host.value_at::<V6Report>(loaded, &solves) {
            Some(report) => report_met(&report, entry, at, met),
            None => met.unanswered.push(format!("{entry}: `{at}`")),
        }
    }
    for child in &problem.children {
        let ChildInstancesAnswer::One { .. } = &child.instances else {
            continue;
        };
        let below = child
            .at
            .iter()
            .try_fold(at.clone(), |path, step| path.then(step.clone()).ok());
        if let Some(below) = below {
            instance_met(host, loaded, entry, &below, depth + 1, met);
        }
    }
}

/// What one report of the probe adds to `met`.
fn report_met(report: &V6Report, entry: &str, at: &InstancePath, met: &mut Met) {
    for group in &report.groups {
        let unknowns: Vec<String> = group
            .unknowns
            .iter()
            .map(|name| format!("{:?}", name.typed()))
            .collect();
        let part = format!("{entry}: `{at}` part {}", unknowns.join(", "));
        let flat = match &group.flat {
            Ok(flat) => flat,
            Err(failed) => {
                let list = match failed.class {
                    FailedClass::Read => &mut met.read_failed,
                    FailedClass::Untyped => &mut met.untyped,
                    FailedClass::Defect => &mut met.problems,
                };
                list.push(format!("{part}: {}", failed.text));
                continue;
            }
        };
        for not in &flat.not_plain {
            *met.not_plain
                .entry(format!("{:?}", not.because))
                .or_default() += 1;
            if not.because == NotPlainBecause::OtherUnknown {
                met.problems.push(format!(
                    "{part}: a group's `{:?}` is left out for an unknown outside the group",
                    not.constraint.typed()
                ));
            }
        }
        match &flat.compared {
            Compared::Refuted(by) => met.refuted.push(format!("{part}: by {by}")),
            Compared::NoPoint => met.no_point.push(part),
            Compared::Skipped => met
                .problems
                .push(format!("{part}: a group's flat problem was not compared")),
            Compared::At(agreement) => {
                met.points += agreement.points;
                met.verdicts += agreement.verdicts;
                met.comparisons += agreement.comparisons;
                met.absent += agreement.absent;
                for disagreement in &agreement.disagreements {
                    met.problems.push(format!("{part}: {disagreement}"));
                }
                if agreement.verdicts > 0 {
                    met.compared.push((part, flat.cells));
                }
            }
        }
    }
    for alone in &report.alone {
        if let Err(failed) = &alone.flat
            && failed.class == FailedClass::Defect
        {
            met.problems.push(format!(
                "{entry}: `{at}` part {:?}, short of its group: {}",
                alone
                    .unknowns
                    .iter()
                    .map(|name| name.typed())
                    .collect::<Vec<_>>(),
                failed.text
            ));
        }
    }
}
