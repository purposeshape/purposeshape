//! The scenarios of the reference facing the instance layer and the core
//! (docs/prds/solve-on-the-core.md section 10), written by leaf ε₂
//! (#11840): I3, I5, I9, K1, K4, K7 and K8. Each loads its model on the
//! solve crate's kinds, with the reference's candidates, on a host in the
//! core's debug mode; where a scenario compares answers, it asks them in
//! order and in reverse, each on a fresh host.
//!
//! V1, a proposal a trial turns down is never the answer, is the solve
//! crate's own (`reify-eval-solve`, `solve::tests::scenario_v1`). K2 and K6
//! are the runner's: every ready entry is asked in both orders and on a
//! core in debug mode (evaluate_step.rs, debug_mode.rs).

use reify_core::{InstancePath, Severity};
use reify_eval_instances::{AnswerFailure, DecisionAnswer, HostAnswer, Settings};
use reify_eval_solve::ReferenceCandidates;
use reify_eval_source::DefinitionList;
use reify_ir::Value;

use crate::compile_step::{compiled, entry_file};
use crate::corpus_tree::{self, LoadedEntry};
use crate::debug_mode::assert_quiet;
use crate::decision_nodes::{decision_node, summary_of};
use crate::declared_roots::declared_roots;
use crate::evaluate_step::{entry_kinds, settings};
use crate::ordered_answers::{answers_on, candidates, mm};
use crate::scenario_builders::{self, in_entry, path};
use crate::scenario_corpus::scenario_corpus;
use crate::solving::{SOLVE_KIND, Solving, host_and_kinds, load, solve_host, solve_kinds};

/// The text a trial builder's refusal starts with (reify-eval-solve's
/// trials.rs), which the core answers as the body's panic.
const K1_REFUSAL: &str = "K1:";

/// The text of each panic the core catches, as the host passes it on in
/// the Debug text of an answer or a report (host/core_calls.rs): one in a
/// kind's body (reify-eval-core's `OutsideFailure::BodyPanicked`), one in
/// a function the kind supplies beside its body
/// (`OutsideFailure::FunctionPanicked`, `Failure::FunctionPanicked`), and
/// one in a resource's work (`OutsideFailure::SectionPanicked` and the
/// three of `ResourceDeath`).
const CAUGHT_PANICS: &[&str] = &[
    "BodyPanicked",
    "FunctionPanicked",
    "SectionPanicked",
    "MakePanicked",
    "ReleasePanicked",
];

/// Whether `text` is a panic the core caught.
fn is_caught_panic(text: &str) -> bool {
    CAUGHT_PANICS.iter().any(|panic| text.contains(panic))
}

/// The whole corpus, disputed entries included: a scenario reads a model
/// by its entry, whatever a row of it is believed to pin.
fn corpus() -> Vec<LoadedEntry> {
    let (entries, problems) = corpus_tree::load_corpus(&corpus_tree::corpus_root());
    assert!(problems.is_empty(), "the corpus loads: {problems:#?}");
    entries
}

fn entry<'e>(entries: &'e [LoadedEntry], id: &str) -> &'e LoadedEntry {
    entries
        .iter()
        .find(|entry| entry.id.to_string() == id)
        .unwrap_or_else(|| panic!("the corpus has the entry `{id}`"))
}

/// The text of `entry`'s one entry file.
fn source_of(entry: &LoadedEntry) -> &str {
    &entry_file(entry)
        .unwrap_or_else(|| panic!("{} has one entry file", entry.id))
        .text
}

/// The candidates `entry` lists, as the reference takes them.
fn candidates_of(entry: &LoadedEntry) -> ReferenceCandidates {
    Solving::of_entry(entry)
        .unwrap_or_else(|problem| panic!("{problem}"))
        .candidates()
        .cloned()
        .unwrap_or_else(|| panic!("{} lists candidates", entry.id))
}

/// The decision node of the unknown at `unknown`, as path text.
fn node(unknown: &str) -> String {
    decision_node(&path(unknown))
        .unwrap_or_else(|| panic!("`{unknown}` names an unknown"))
        .to_string()
}

/// What `paths` answer for `source` loaded at `root` with `candidates`,
/// asked in order on a fresh host; asked in reverse on another, each path
/// answers the same (K2).
fn in_both_orders(
    source: &str,
    root: &str,
    candidates: &ReferenceCandidates,
    paths: &[&str],
) -> Vec<HostAnswer> {
    let kinds = solve_kinds();
    let forward = answers_on(solve_host(), source, root, &kinds, Some(candidates), paths);
    let reversed: Vec<&str> = paths.iter().rev().copied().collect();
    let mut backward = answers_on(
        solve_host(),
        source,
        root,
        &kinds,
        Some(candidates),
        &reversed,
    );
    backward.reverse();
    for ((at, forward), backward) in paths.iter().zip(&forward).zip(&backward) {
        assert_eq!(forward, backward, "`{at}` asked in order and in reverse");
    }
    forward
}

fn decided(answer: &HostAnswer) -> Option<&Value> {
    match answer {
        HostAnswer::Decision(DecisionAnswer::Decided { value, .. }) => Some(value),
        _ => None,
    }
}

/// The decision of `root`'s unknown `member` in the entry `id`, and what
/// the unknown's cell answers.
fn decision_and_cell(
    entries: &[LoadedEntry],
    (id, root): (&str, &str),
    member: &str,
) -> Vec<HostAnswer> {
    let entry = entry(entries, id);
    let unknown = format!("{root}.{member}");
    in_both_orders(
        source_of(entry),
        root,
        &candidates_of(entry),
        &[&node(&unknown), &unknown],
    )
}

/// I3: a sub and a value answer alike. For each pair of the catalogue's
/// first part that runs with the reference, the unknown `u`'s decision,
/// its word, value and reason, is the same in the sub form and the value
/// form, and so is what its cell answers. `instance-made-behind-named-
/// function` is read from its entry though a row of it is disputed
/// (esc-11840-1): the row names its plate's path, and this pair reads only
/// `AsmN.u`.
#[test]
fn scenario_i3() {
    let entries = corpus();
    let sub_and_value = "unknowns/sub-and-value-alike-when-a-constraint-fails-whatever-the-unknown";
    let owner_reads = "solve-counts/owner-constraint-reads-child-member-the-unknown-cannot-affect";
    let named = "solve-counts/instance-made-behind-named-function";
    let pairs = [
        ((sub_and_value, "AsmS"), (sub_and_value, "AsmV")),
        ((owner_reads, "AsmS"), (owner_reads, "AsmV")),
        ((named, "AsmN"), (sub_and_value, "AsmV")),
    ];
    for (sub, value) in pairs {
        let sub_answers = decision_and_cell(&entries, sub, "u");
        let value_answers = decision_and_cell(&entries, value, "u");
        assert!(
            decided(&sub_answers[0]).is_some(),
            "`{}.u` of {} is decided: {:?}",
            sub.1,
            sub.0,
            sub_answers[0]
        );
        assert_eq!(
            sub_answers, value_answers,
            "`{}.u` of {} and `{}.u` of {} answer alike",
            sub.1, sub.0, value.1, value.0
        );
    }
}

/// The instance plan's S4 model: the only value `Bracket`'s own
/// constraints allow, 2 mm, violates the purpose it applies.
const S4: &str = "purpose robust(subject : Structure) { constraint subject.t >= 3mm }\n\
                  structure def Bracket { param t : Length = auto   constraint t >= 1mm   \
                  constraint t <= 2mm   purpose robust(self) }\n";

/// S4's model without its purpose line.
const S4_NO_PURPOSE: &str = "purpose robust(subject : Structure) { constraint subject.t >= \
                             3mm }\n\
                             structure def Bracket { param t : Length = auto   constraint t \
                             >= 1mm   constraint t <= 2mm }\n";

/// I5: a purpose never counts. With the real kinds and 3 mm then 2 mm
/// listed, `Bracket.t` is decided 2 mm with its purpose and without it,
/// and the two decisions are equal.
#[test]
fn scenario_i5() {
    let listed = candidates(&[("Bracket.t", &[mm(3.0), mm(2.0)])]);
    let asked = [node("Bracket.t")];
    let asked: Vec<&str> = asked
        .iter()
        .map(String::as_str)
        .chain(["Bracket.t"])
        .collect();
    let with_purpose = in_both_orders(S4, "Bracket", &listed, &asked);
    let without = in_both_orders(S4_NO_PURPOSE, "Bracket", &listed, &asked);
    assert_eq!(
        decided(&with_purpose[0]),
        Some(&mm(2.0)),
        "`Bracket.t` is decided 2 mm: {with_purpose:?}"
    );
    assert_eq!(
        with_purpose, without,
        "`Bracket.t` is decided as without the purpose"
    );
}

/// A nested model of I9: an outer unknown, decided `outer_value`, and an
/// inner instance's unknown; and a twin of the inner instance given that
/// value as a literal.
struct Nested<'s> {
    source: &'s str,
    root: &'s str,
    candidates: ReferenceCandidates,
    outer: &'s str,
    outer_value: Value,
    inner: &'s str,
    twin_source: String,
    twin_root: &'s str,
    twin_candidates: ReferenceCandidates,
    twin_inner: &'s str,
}

/// Asserts that `nested`'s outer unknown is decided its value, and that
/// its inner unknown's decision is the twin's.
fn inner_answers_as_given_literals(nested: &Nested<'_>) {
    let (outer, inner) = (node(nested.outer), node(nested.inner));
    let answers = in_both_orders(
        nested.source,
        nested.root,
        &nested.candidates,
        &[&outer, &inner],
    );
    assert_eq!(
        decided(&answers[0]),
        Some(&nested.outer_value),
        "`{}` is decided as the twin is given: {:?}",
        nested.outer,
        answers[0]
    );
    let twin = in_both_orders(
        &nested.twin_source,
        nested.twin_root,
        &nested.twin_candidates,
        &[&node(nested.twin_inner)],
    );
    assert!(
        decided(&twin[0]).is_some(),
        "`{}` is decided: {:?}",
        nested.twin_inner,
        twin[0]
    );
    assert_eq!(
        answers[1], twin[0],
        "`{}` answers as `{}`, given the outer decision as a literal",
        nested.inner, nested.twin_inner
    );
}

/// I9: an inner instance answers as it would given literals. For each
/// nested model, the inner instance's decision equals that of a twin
/// written with the outer unknown's decision as a literal.
#[test]
fn scenario_i9() {
    let entries = corpus();

    // What a sub is given is read before its first trial: `Rig.w` is
    // decided 10 mm, and the braces constraint gives `m` 10 mm + 5 mm.
    let given = entry(
        &entries,
        "solve-braces/what-a-sub-is-given-is-read-before-its-first-trial",
    );
    inner_answers_as_given_literals(&Nested {
        source: source_of(given),
        root: "Rig",
        candidates: candidates_of(given),
        outer: "Rig.w",
        outer_value: mm(10.0),
        inner: "Rig.m.shaft_d",
        twin_source: format!(
            "{}\nstructure def RigT {{ sub m : Shaft {{ constraint shaft_d == 10mm + 5mm }} }}\n",
            source_of(given)
        ),
        twin_root: "RigT",
        twin_candidates: candidates(&[("RigT.m.shaft_d", &[mm(10.0), mm(15.0)])]),
        twin_inner: "RigT.m.shaft_d",
    });

    // The only fitting point, 48 mm listed for the outer unknown and 2 mm
    // for the inner one.
    let fitting = entry(&entries, "solve-nesting/nested-only-fitting-point");
    inner_answers_as_given_literals(&Nested {
        source: source_of(fitting),
        root: "Asm",
        candidates: candidates(&[("Asm/auto[a.len]", &[mm(48.0)]), ("Asm.a.k", &[mm(2.0)])]),
        outer: "Asm/auto[a.len]",
        outer_value: mm(48.0),
        inner: "Asm.a.k",
        twin_source: format!(
            "{}\nstructure def AsmT {{ sub a : Beam {{ len = 48mm }} }}\n",
            source_of(fitting)
        ),
        twin_root: "AsmT",
        twin_candidates: candidates(&[("AsmT.a.k", &[mm(2.0)])]),
        twin_inner: "AsmT.a.k",
    });

    // The owner's unknown is found where the child is feasible, with the
    // entry's own lists.
    let feasible = entry(
        &entries,
        "unknowns/owner-unknown-found-where-child-feasible",
    );
    inner_answers_as_given_literals(&Nested {
        source: source_of(feasible),
        root: "Asm",
        candidates: candidates_of(feasible),
        outer: "Asm/auto[a.len]",
        outer_value: mm(48.0),
        inner: "Asm.a.k",
        twin_source: format!(
            "{}\nstructure def AsmT {{ sub a : Beam {{ len = 48mm }} }}\n",
            source_of(feasible)
        ),
        twin_root: "AsmT",
        twin_candidates: candidates(&[("AsmT.a.k", &[mm(10.0), mm(2.0)])]),
        twin_inner: "AsmT.a.k",
    });
}

/// K1: only the places that take its answer are supposed. Over every
/// entry that compiles, each loaded on the solve kinds with its
/// candidates, each listed unknown's decision node and each root's summary
/// is asked, and no answer, and no report of the core, is a trial
/// builder's refusal (the K1 guard of reify-eval-solve's trials.rs, a
/// panic in the solve's body that the core answers with its message). The
/// guard covers any other panic the core caught as well, in a kind's body,
/// beside it, or in a resource's work.
#[test]
fn scenario_k1() {
    let (entries, _) = scenario_corpus();
    let mut loaded_entries = 0;
    let mut refused = Vec::new();
    let mut panicked = Vec::new();
    for entry in &entries {
        let Some(file) = entry_file(entry) else {
            continue;
        };
        let Ok(output) = compiled(entry, file, &file.text) else {
            continue;
        };
        if output
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.severity == Severity::Error)
        {
            continue;
        }
        let Ok(solving) = Solving::of_entry(entry) else {
            continue;
        };
        let unknowns: Vec<InstancePath> = entry
            .record
            .candidates
            .iter()
            .flat_map(|given| given.unknown.iter().map(|list| list.path.clone()))
            .collect();
        let rows: Vec<&InstancePath> = entry
            .record
            .expect
            .iter()
            .filter_map(|row| row.path.as_ref())
            .chain(&unknowns)
            .collect();
        let roots = declared_roots(entry, &output.definitions, &rows);
        let asked: Vec<InstancePath> = unknowns
            .iter()
            .filter_map(decision_node)
            .chain(roots.iter().map(summary_of))
            .collect();
        let (mut host, kinds) = (solve_host(), entry_kinds(entry));
        let loaded = load(
            &mut host,
            &output.definitions,
            &kinds,
            &roots,
            &settings(entry),
            &solving,
        );
        for at in &asked {
            let answer = format!("{:?}", host.answer(&loaded, at));
            let line = format!("{}: `{at}` answered {answer}", entry.id);
            if answer.contains(K1_REFUSAL) {
                refused.push(line);
            } else if is_caught_panic(&answer) {
                panicked.push(line);
            }
        }
        for report in host.take_reports() {
            let report = format!("{report:?}");
            let line = format!("{}: the core reported {report}", entry.id);
            if report.contains(K1_REFUSAL) {
                refused.push(line);
            } else if is_caught_panic(&report) {
                panicked.push(line);
            }
        }
        loaded_entries += 1;
    }
    println!("scenario K1: {loaded_entries} entries loaded on the solve kinds");
    assert!(
        loaded_entries > 0,
        "some entry loads on the solve kinds and compiles"
    );
    assert!(
        refused.is_empty(),
        "{} trials supposed a place that is not an unknown of their solve's group:\n{}",
        refused.len(),
        refused.join("\n")
    );
    assert!(
        panicked.is_empty(),
        "{} answers or reports were a panic the core caught:\n{}",
        panicked.len(),
        panicked.join("\n")
    );
}

/// A K4 model: its source, the two values of `{note}` and of `{bound}`,
/// its root and its unknown.
struct K4Model {
    source: &'static str,
    notes: [&'static str; 2],
    bounds: [&'static str; 2],
    root: &'static str,
    unknown: &'static str,
}

/// K4's models, each with its root and its unknown, of which one listed
/// value fits, between listed values that do not. `{note}` is a literal no
/// solve reads and `{bound}` one the solve reads, each edited from its
/// first value to its second, which leaves the same listed value fitting;
/// the default halves to the stretch's ends, so the edit of the bound moves
/// the value it takes. No solve is nested in either: `Beam` has no unknown
/// of its own.
const K4_MODELS: [K4Model; 2] = [
    K4Model {
        source: "structure def S { param t : Length = auto   constraint t >= {bound}   \
                 constraint t <= 9mm   let note : Length = {note} }\n",
        notes: ["1mm", "2mm"],
        bounds: ["3mm", "4mm"],
        root: "S",
        unknown: "S.t",
    },
    K4Model {
        source: "structure def Beam { param len : Length   constraint len <= {bound}   \
                 let label : Length = {note} }\n\
                 structure def Asm { let u : Length = auto   constraint u >= 10mm   \
                 constraint u <= 15mm   sub b : Beam { len = u } }\n",
        notes: ["1mm", "2mm"],
        bounds: ["30mm", "31mm"],
        root: "Asm",
        unknown: "Asm.u",
    },
];

/// A K4 model's source, with `note` and `bound` written in.
fn k4_source(model: &str, note: &str, bound: &str) -> DefinitionList {
    scenario_builders::compiled(&model.replace("{note}", note).replace("{bound}", bound))
}

/// K4: a solve's result is found again. After an edit of a literal no
/// solve reads, asking the unknown again answers as before and runs no
/// body of the solve. As a control that the count is live, an edit of a
/// literal the solve reads, from the same snapshot, runs its body again.
#[test]
fn scenario_k4() {
    let lists = [mm(2.0), mm(5.0), mm(12.0), mm(20.0), mm(40.0)];
    for K4Model {
        source: model,
        notes: [note, edited_note],
        bounds: [bound, edited_bound],
        root,
        unknown,
    } in K4_MODELS
    {
        let listed = candidates(&[(unknown, &lists)]);
        let (mut host, kinds) = host_and_kinds();
        let roots = [in_entry(root)];
        let settings = Settings::default();
        let loaded = load(
            &mut host,
            &k4_source(model, note, bound),
            &kinds,
            &roots,
            &settings,
            &Solving::listing(listed),
        );
        let asked = [path(unknown), path(&node(unknown))];
        let first: Vec<_> = asked.iter().map(|at| host.answer(&loaded, at)).collect();
        assert!(
            matches!(&first[0], Ok(HostAnswer::Value(_))),
            "`{unknown}` has a value: {first:?}"
        );
        let mut runs_after = |edit: (&str, &str)| {
            let edited = loaded.edit(&k4_source(model, edit.0, edit.1), &kinds, &roots, &settings);
            let counted = host.body_runs();
            let again: Vec<_> = asked.iter().map(|at| host.answer(&edited, at)).collect();
            (again, host.body_runs().since(&counted))
        };
        let (again, unread) = runs_after((edited_note, bound));
        assert_eq!(
            again, first,
            "`{unknown}` answers as before the edit of a literal no solve reads"
        );
        assert_eq!(
            unread.of_kind(SOLVE_KIND),
            0,
            "the edit of a literal no solve reads runs no body of `{root}`'s solve: {unread:?}"
        );
        let (again, read) = runs_after((note, edited_bound));
        assert!(
            matches!(&again[0], Ok(HostAnswer::Value(_))),
            "`{unknown}` still has a value after the edit of a literal the solve reads: {again:?}"
        );
        assert!(
            read.of_kind(SOLVE_KIND) > 0,
            "the edit of a literal `{root}`'s solve reads runs its body: {read:?}"
        );
        assert_quiet(&mut host);
    }
}

/// A K7 model: its source, its root, its candidates, its unknowns the
/// solve decides, those it decides nothing for, and the verdicts of its
/// counting constraints.
struct K7Model {
    source: &'static str,
    root: &'static str,
    candidates: ReferenceCandidates,
    unknowns: Vec<&'static str>,
    undecided: Vec<&'static str>,
    verdicts: Vec<&'static str>,
}

/// K7's models, each with its root, candidates, unknowns and the verdicts
/// of its counting constraints. Every constraint of every instance counts
/// for an unknown of a solve, so the last trial reads every verdict the
/// summary reads: for a decided unknown, under its value; for one the
/// solve decided nothing for, under its cell carrying the reason as its
/// cause, which the last trial supposes as the final state holds it (leaf
/// η #11843).
fn k7_models() -> Vec<K7Model> {
    vec![
        K7Model {
            source: "structure def S { param t : Length = auto   constraint t >= 3mm   \
                     constraint t <= 9mm }\n",
            root: "S",
            candidates: candidates(&[("S.t", &[mm(2.0), mm(5.0), mm(12.0)])]),
            unknowns: vec!["S.t"],
            undecided: Vec::new(),
            verdicts: vec!["S/constraint[0]", "S/constraint[1]"],
        },
        K7Model {
            source: "structure def Beam { param len : Length   constraint len <= 30mm }\n\
                     structure def Asm { let u : Length = auto   constraint u >= 10mm   \
                     sub b : Beam { len = u } }\n",
            root: "Asm",
            candidates: candidates(&[("Asm.u", &[mm(5.0), mm(20.0), mm(40.0)])]),
            unknowns: vec!["Asm.u"],
            undecided: Vec::new(),
            verdicts: vec!["Asm/constraint[0]", "Asm.b/constraint[0]"],
        },
        K7Model {
            source: "structure def P { let a : Length = auto   let b : Length = auto   \
                     constraint a >= 3mm   constraint b <= 4mm   constraint a <= 5mm }\n",
            root: "P",
            candidates: candidates(&[("P.a", &[mm(2.0), mm(4.0)]), ("P.b", &[mm(3.0), mm(6.0)])]),
            unknowns: vec!["P.a", "P.b"],
            undecided: Vec::new(),
            verdicts: vec!["P/constraint[0]", "P/constraint[1]", "P/constraint[2]"],
        },
        K7Model {
            source: "structure def L { param x : Length = auto   param y : Length = auto   \
                     constraint x >= 5mm   constraint x <= 3mm   constraint y >= 2mm   \
                     constraint y <= 2mm }\n",
            root: "L",
            candidates: candidates(&[
                ("L.x", &[mm(2.0), mm(4.0), mm(6.0)]),
                ("L.y", &[mm(2.0), mm(3.0)]),
            ]),
            unknowns: vec!["L.y"],
            undecided: vec!["L.x"],
            verdicts: vec![
                "L/constraint[0]",
                "L/constraint[1]",
                "L/constraint[2]",
                "L/constraint[3]",
            ],
        },
    ]
}

/// K7: the last trial is the final state. After each unknown is answered,
/// asking each counting constraint's verdict and the root's summary runs
/// no body of a kind of the instance crate that answering the unknowns
/// ran: the final state finds what the trials left, so only a kind no
/// trial ran (the summary's) runs. As a control, the verdicts did run
/// while solving, and each decided unknown is a defined value. One the
/// solve decided nothing for (`L.x`, beside the decided `L.y` in another
/// part of the same group) answers an undefined value whose cause is its
/// reason, built by the one `cell_result` the last trial's supposed
/// decision is built by, so the final state's verdicts that read it are the
/// last trial's (leaf η #11843). In the models with every unknown decided
/// each part's accepting trial already supposes what the final state holds
/// for every node a counting verdict reads, so the scenario holds by that
/// trial as well as by the last one.
#[test]
fn scenario_k7() {
    for K7Model {
        source,
        root,
        candidates,
        unknowns,
        undecided,
        verdicts,
    } in k7_models()
    {
        let (mut host, kinds) = host_and_kinds();
        let loaded = load(
            &mut host,
            &scenario_builders::compiled(source),
            &kinds,
            &[in_entry(root)],
            &Settings::default(),
            &Solving::listing(candidates.clone()),
        );
        let start = host.body_runs();
        for unknown in &unknowns {
            let answer = host.answer(&loaded, &path(unknown));
            assert!(
                matches!(&answer, Ok(HostAnswer::Value(value)) if !value.is_undef()),
                "`{unknown}` is decided, a defined value: {answer:?}"
            );
        }
        for unknown in &undecided {
            let answer = host.answer(&loaded, &path(unknown));
            assert!(
                matches!(&answer, Ok(HostAnswer::Value(value)) if value.is_undef()),
                "`{unknown}` is decided nothing for, an undefined value: {answer:?}"
            );
        }
        let solving = host.body_runs().since(&start);
        assert!(
            solving.of_kind("instances.constraint") > 0,
            "solving `{root}` ran the verdicts its trials read: {solving:?}"
        );
        let counted = host.body_runs();
        let summary = summary_of(&in_entry(root));
        for at in verdicts.iter().map(|at| path(at)).chain([summary]) {
            let answer = host.answer(&loaded, &at);
            assert!(
                matches!(&answer, Ok(HostAnswer::Verdict(_) | HostAnswer::Summary(_))),
                "`{at}` is answered: {answer:?}"
            );
        }
        let final_state = host.body_runs().since(&counted);
        let ran_again: Vec<(&str, u64)> = final_state
            .by_kind()
            .filter(|(kind, runs)| {
                kind.starts_with("instances.") && *runs > 0 && solving.of_kind(kind) > 0
            })
            .collect();
        assert!(
            ran_again.is_empty(),
            "`{root}`'s final state ran again bodies of kinds its solve ran: {ran_again:?} \
             (while solving: {solving:?})"
        );
        assert_quiet(&mut host);
    }
}

fn cycle() -> HostAnswer {
    HostAnswer::Failed(AnswerFailure::Cycle)
}

/// K8: a ring keeps its answers. On the two entries that pin a ring
/// between solves, with the reference, each pinned place answers "cycle",
/// whichever is asked first.
#[test]
fn scenario_k8() {
    let entries = corpus();
    let rings = [
        (
            "braces/braces-constraint-reads-sibling-solved-value",
            "Pair",
            ["Pair.a.shaft_d", "Pair.b.shaft_d"].as_slice(),
        ),
        (
            "unknowns/sibling-or-self-result-arguments-cycle",
            "Asm",
            ["Asm.a.k", "Asm.b.k"].as_slice(),
        ),
        (
            "unknowns/sibling-or-self-result-arguments-cycle",
            "Loop",
            ["Loop.a.k"].as_slice(),
        ),
    ];
    for (id, root, places) in rings {
        let ring = entry(&entries, id);
        let answers = in_both_orders(source_of(ring), root, &candidates_of(ring), places);
        for (at, answer) in places.iter().zip(&answers) {
            assert_eq!(answer, &cycle(), "`{at}` of {id} answers cycle");
        }
    }
}
