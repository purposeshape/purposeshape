//! A `forall` block over a set, as a host sees it
//! (docs/prds/instances-on-the-core.md section 5.4): one verdict per
//! element, each at `/constraint[k][@<key>]`, the element's key standing
//! where a list's index would (contract 7.5), the same answers whatever
//! order they are asked in; and the conjunction of the block's verdicts is
//! the verdict of the expression form over the same set (property I10).
//! A key is a content hash no one works by hand, so the scenarios name each
//! element through `Value::element_key`, the one key function.

use std::fs;

use reify_core::{InstancePath, PathElement, PathStep};
use reify_eval_instances::{Host, HostAnswer, MemberKinds, Settings, VerdictAnswer};
use reify_eval_source::DefinitionList;
use reify_ir::Value;

use crate::corpus_tree::corpus_root;
use crate::debug_mode::assert_quiet;
use crate::ordered_answers::{satisfied, violated};
use crate::scenario_builders::{compiled, in_entry, path};

/// The corpus entry whose block over a set of plates these scenarios ask.
const PLATES_ENTRY: &str = "collections/forall-block-over-a-set-gives-one-verdict-per-element.ri";

/// What a fresh host, loaded with `definitions` at `Asm`, answers at each
/// of `paths`, asked in that order.
fn asked(definitions: &DefinitionList, paths: &[InstancePath]) -> Vec<HostAnswer> {
    let mut host = Host::debugging();
    let loaded = host.load(
        definitions,
        &MemberKinds::built(),
        &[in_entry("Asm")],
        &Settings::default(),
    );
    let answers = paths
        .iter()
        .map(|at| {
            host.answer(&loaded, at)
                .unwrap_or_else(|error| panic!("`{at}` can be asked: {error}"))
        })
        .collect();
    assert_quiet(&mut host);
    answers
}

/// The path of the verdict of the block `block` about the set's member
/// `member`: the block's path, then the member by its element key. Its text
/// parses back to it.
fn verdict_about(block: &str, member: &Value) -> InstancePath {
    let at = path(block)
        .then(PathStep::Element(PathElement::SetMember(
            member.element_key(),
        )))
        .expect("an element may follow a constraint");
    assert_eq!(path(&at.to_string()), at, "`{at}` parses back");
    at
}

/// A plate's thickness `t`, in millimetres.
fn thickness_mm(plate: &Value) -> f64 {
    let Value::StructureInstance(data) = plate else {
        panic!("the set holds plates, not {plate:?}");
    };
    match data.fields.get("t") {
        Some(Value::Scalar { si_value, .. }) => si_value * 1000.0,
        other => panic!("a plate's `t` is a length, not {other:?}"),
    }
}

/// Each of the block's verdicts over a set of plates is addressed by its
/// plate's element key: the 1 mm plate's area, 10 mm^2, violates the block's
/// constraint and the 2 mm plate's, 20 mm^2, satisfies it, asked in either
/// order on a fresh host.
#[test]
fn a_forall_blocks_verdicts_over_a_set_are_addressed_by_their_elements() {
    let source = fs::read_to_string(corpus_root().join(PLATES_ENTRY))
        .unwrap_or_else(|error| panic!("`{PLATES_ENTRY}` is readable: {error}"));
    let definitions = compiled(&source);
    let [HostAnswer::Value(Value::Set(members))] = &asked(&definitions, &[path("Asm.s")])[..]
    else {
        panic!("`Asm.s` is a set of plates");
    };
    assert_eq!(members.len(), 2, "{members:?}");

    let expected: Vec<(InstancePath, HostAnswer)> = members
        .iter()
        .map(|plate| {
            let answer = match thickness_mm(plate).round() as i64 {
                1 => violated(),
                2 => satisfied(),
                other => panic!("the set holds the 1 mm and 2 mm plates, not {other} mm"),
            };
            (verdict_about("Asm/constraint[0]", plate), answer)
        })
        .collect();
    let in_order: Vec<InstancePath> = expected.iter().map(|(at, _)| at.clone()).collect();
    let reversed: Vec<InstancePath> = in_order.iter().rev().cloned().collect();
    let forward = asked(&definitions, &in_order);
    let backward = asked(&definitions, &reversed);
    for ((at, answer), (forward, backward)) in expected
        .iter()
        .zip(forward.iter().zip(backward.iter().rev()))
    {
        assert_eq!(forward, answer, "`{at}` asked in order");
        assert_eq!(backward, answer, "`{at}` asked in reverse");
    }
}

/// A verdict's state, an undetermined one whatever its class.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum State {
    Satisfied,
    Undetermined,
    Violated,
    Failed,
}

fn state(answer: &HostAnswer) -> State {
    match answer {
        HostAnswer::Verdict(VerdictAnswer::Satisfied) => State::Satisfied,
        HostAnswer::Verdict(VerdictAnswer::Violated) => State::Violated,
        HostAnswer::Verdict(VerdictAnswer::Undetermined(_)) => State::Undetermined,
        HostAnswer::Failed(_) => State::Failed,
        other => panic!("a verdict is asked, not {other:?}"),
    }
}

/// The conjunction of verdicts in `states`: failed if any failed, else
/// violated if any is, else undetermined if any is, else satisfied.
fn conjunction(states: &[State]) -> State {
    states.iter().copied().max().unwrap_or(State::Satisfied)
}

/// `Asm`, with a set of two `Int`s, a block over it whose constraint is
/// `predicate` and the expression form of the same quantifier, `before`
/// written first.
fn block_and_expression(before: &str, predicate: &str) -> String {
    format!(
        "{before}structure def Asm {{\n    param n : Int\n{subs}    let s = set{{1, 2}}\n    \
         forall x in s : constraint {predicate}\n    constraint forall x in s: {predicate}\n}}\n",
        subs = if before.is_empty() {
            ""
        } else {
            "    sub a : Node { inp = self.b.out }\n    sub b : Node { inp = self.a.out }\n"
        },
    )
}

/// Property I10: the conjunction of a block's per-element verdicts over a
/// set is the verdict of the expression form over the same set, when every
/// element holds, when one does not, when none can be decided because `n`
/// has no value, and when each reads a cycle.
#[test]
fn the_conjunction_of_a_forall_blocks_verdicts_over_a_set_is_the_expression_forms_verdict() {
    let ring = "structure def Node { param inp : Int = 0   pub let out : Int = inp }\n";
    let cases = [
        ("", "x > 0", State::Satisfied),
        ("", "x > 1", State::Violated),
        ("", "x > n", State::Undetermined),
        (ring, "x > a.out", State::Failed),
    ];
    let members = [Value::Int(1), Value::Int(2)];
    for (before, predicate, expected) in cases {
        let source = block_and_expression(before, predicate);
        let definitions = compiled(&source);
        let mut paths: Vec<InstancePath> = members
            .iter()
            .map(|member| verdict_about("Asm/constraint[0]", member))
            .collect();
        paths.push(path("Asm/constraint[1]"));
        let answers = asked(&definitions, &paths);
        let (expression, per_element) = answers.split_last().expect("the expression form's");
        let states: Vec<State> = per_element.iter().map(state).collect();
        assert_eq!(
            conjunction(&states),
            state(expression),
            "`{predicate}`: the block's verdicts {per_element:?}, the expression's {expression:?}"
        );
        assert_eq!(state(expression), expected, "`{predicate}`: {expression:?}");
    }
}
