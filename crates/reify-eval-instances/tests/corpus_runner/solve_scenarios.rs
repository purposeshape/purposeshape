//! The solve's scenarios (docs/prds/instances-on-the-core.md section 10):
//! an unknown's cell, the `solves` seam it reads its decision from, and the
//! test solver of decision D8, driven through `Host` over sources the second
//! output compiles.

use std::path::Path;

use reify_core::{DefinitionName, InstancePath, PathName, Severity};
use reify_eval_instances::{
    AnswerFailure, Host, HostAnswer, InstanceFailure, MemberKinds, Settings, Totals, Unbuilt,
};
use reify_eval_source::{DefinitionList, compile_entry};

/// The definition list of `source`, compiled as an entry file with no
/// error.
fn compiled(source: &str) -> DefinitionList {
    let output = compile_entry(Path::new("/nonexistent/solve-scenario.ri"), source)
        .unwrap_or_else(|refusal| panic!("the second output lowers {source:?}: {refusal:?}"));
    let errors: Vec<_> = output
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.severity == Severity::Error)
        .collect();
    assert!(
        errors.is_empty(),
        "{source:?} compiles with no error, but gives {errors:?}"
    );
    output.definitions
}

fn in_entry(name: &str) -> DefinitionName {
    DefinitionName::new(None, PathName::new(name).expect("an identifier"))
}

fn path(text: &str) -> InstancePath {
    text.parse()
        .unwrap_or_else(|error| panic!("`{text}` is a path: {error}"))
}

/// What a fresh host, loaded with `source` and `member_kinds` at `root`,
/// answers at each of `paths`, asked in that order.
fn answers(
    source: &str,
    root: &str,
    member_kinds: &MemberKinds,
    paths: &[&str],
) -> Vec<HostAnswer> {
    let definitions = compiled(source);
    let mut host = Host::new();
    let loaded = host.load(
        &definitions,
        member_kinds,
        &[in_entry(root)],
        &Settings::default(),
    );
    paths
        .iter()
        .map(|at| {
            host.answer(&loaded, &path(at))
                .unwrap_or_else(|error| panic!("`{at}` can be asked: {error}"))
        })
        .collect()
}

/// Asserts that `expected[i]` is what `paths[i]` answers, asked in order and
/// asked in reverse, each on a fresh host.
fn assert_in_both_orders(
    source: &str,
    root: &str,
    member_kinds: &MemberKinds,
    expected: &[(&str, HostAnswer)],
) {
    let in_order: Vec<&str> = expected.iter().map(|(at, _)| *at).collect();
    let reversed: Vec<&str> = in_order.iter().rev().copied().collect();
    let forward = answers(source, root, member_kinds, &in_order);
    let backward = answers(source, root, member_kinds, &reversed);
    for ((at, answer), (forward, backward)) in expected
        .iter()
        .zip(forward.iter().zip(backward.iter().rev()))
    {
        assert_eq!(forward, answer, "`{at}` asked in order");
        assert_eq!(backward, answer, "`{at}` asked in reverse");
    }
}

fn failed(failure: AnswerFailure) -> HostAnswer {
    HostAnswer::Failed(failure)
}

/// Scenario S7: with no solve supplied, `solves` answers no-kind-supplied,
/// naming the solve; a named unknown that reads its decision there is
/// blocked, and so is the constraint that reads the unknown.
#[test]
fn scenario_s7() {
    const SOURCE: &str = "structure def Asm { let x : Length = auto   constraint x == 20mm }\n";
    let no_solve = InstanceFailure::NotBuilt(Unbuilt::Solve);
    assert_eq!(no_solve.code(), "no-kind-supplied");

    assert_in_both_orders(
        SOURCE,
        "Asm",
        &MemberKinds::built(),
        &[
            ("Asm/solves", failed(AnswerFailure::Instance(no_solve))),
            ("Asm.x", failed(AnswerFailure::Blocked)),
            ("Asm/constraint[0]", failed(AnswerFailure::Blocked)),
        ],
    );
}

/// Scenario S7 on unknowns with no name of their own: an `auto` written as
/// a sub's argument, in braces or a call, or as a keyed entry's, is a cell
/// of the instance that wrote it, at `/auto[site]`, blocked with no solve
/// supplied; the parameter it is written for reads it there and is blocked
/// too. The summary counts each failure once, where it is: the three
/// unknowns at `Asm`, and in each Beam its `len`, its constraint and the
/// verdict on its arguments, which read `len`.
#[test]
fn scenario_s7_unnamed() {
    const SOURCE: &str = "structure def Beam { param len : Length = 50mm   constraint len <= \
                          100mm }\nstructure def Asm { sub a : Beam { len = auto }   sub b = \
                          Beam(len: auto)   sub vents : Keyed<Beam> { \"k\" => { len = auto } \
                          } }\n";
    let blocked = failed(AnswerFailure::Blocked);
    let summary = |answer: &HostAnswer| match answer {
        HostAnswer::Summary(summary) => summary.totals(),
        other => panic!("`Asm/summary` answers a summary, not {other:?}"),
    };

    assert_in_both_orders(
        SOURCE,
        "Asm",
        &MemberKinds::built(),
        &[
            ("Asm/auto[a.len]", blocked.clone()),
            ("Asm/auto[b.len]", blocked.clone()),
            ("Asm/auto[vents[\"k\"].len]", blocked.clone()),
            ("Asm.a.len", blocked.clone()),
            ("Asm.b.len", blocked.clone()),
            ("Asm.vents[\"k\"].len", blocked.clone()),
        ],
    );
    for asked in [&["Asm/summary"][..], &["Asm.a.len", "Asm/summary"][..]] {
        let answers = answers(SOURCE, "Asm", &MemberKinds::built(), asked);
        assert_eq!(
            summary(answers.last().expect("the summary is asked")),
            Totals {
                violated: 0,
                undetermined: 0,
                failed: 12,
            },
            "asked {asked:?}"
        );
    }
}
