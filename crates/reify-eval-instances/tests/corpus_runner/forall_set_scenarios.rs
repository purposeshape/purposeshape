//! A `forall` block over a set, as a host sees it
//! (docs/prds/instances-on-the-core.md section 5.4): one verdict per
//! element, each at `/constraint[k][@<key>]`, the element's key standing
//! where a list's index would (contract 7.5), the same answers whatever
//! order they are asked in; and the conjunction of the block's verdicts is
//! the verdict of the expression form over the same set (property I10).
//! A key is a content hash no one works by hand, so the scenarios name each
//! element through `Value::element_key`, the one key function.

use std::fs;

use reify_core::{PathElement, PathStep};
use reify_eval_instances::{HostAnswer, MemberKinds, VerdictAnswer};
use reify_ir::Value;

use crate::corpus_tree::corpus_root;
use crate::ordered_answers::{answers, assert_in_both_orders, satisfied, violated};
use crate::scenario_builders::path;

/// The corpus entry whose block over a set of plates these scenarios ask.
const PLATES_ENTRY: &str = "collections/forall-block-over-a-set-gives-one-verdict-per-element.ri";

/// The text of the path of the verdict of the block `block` about the set's
/// member `member`: the block's path, then the member by its element key.
/// The text parses back to that path.
fn verdict_about(block: &str, member: &Value) -> String {
    let at = path(block)
        .then(PathStep::Element(PathElement::SetMember(
            member.element_key(),
        )))
        .expect("an element may follow a constraint");
    let text = at.to_string();
    assert_eq!(path(&text), at, "`{text}` parses back");
    text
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
    let built = MemberKinds::built();
    let [HostAnswer::Value(Value::Set(members))] =
        &answers(&source, "Asm", &built, None, &["Asm.s"])[..]
    else {
        panic!("`Asm.s` is a set of plates");
    };
    assert_eq!(members.len(), 2, "{members:?}");

    let paths: Vec<String> = members
        .iter()
        .map(|plate| verdict_about("Asm/constraint[0]", plate))
        .collect();
    let expected: Vec<(&str, HostAnswer)> = members
        .iter()
        .zip(&paths)
        .map(|(plate, at)| {
            let answer = match thickness_mm(plate).round() as i64 {
                1 => violated(),
                2 => satisfied(),
                other => panic!("the set holds the 1 mm and 2 mm plates, not {other} mm"),
            };
            (at.as_str(), answer)
        })
        .collect();
    assert_in_both_orders(&source, "Asm", &built, None, &expected);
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

/// Text spliced into `Asm`'s source besides its set and its two forms of
/// the quantifier.
#[derive(Clone, Copy)]
struct Splice {
    /// Definitions written before `Asm`.
    before: &'static str,
    /// Subs declared in `Asm`, before its set.
    subs: &'static str,
}

/// Nothing besides the set and the two forms.
const PLAIN: Splice = Splice {
    before: "",
    subs: "",
};

/// A ring of two `Node`s, each one's `inp` the other's `out`, so a read of
/// `a.out` reads a cycle.
const RING: Splice = Splice {
    before: "structure def Node { param inp : Int = 0   pub let out : Int = inp }\n",
    subs: "    sub a : Node { inp = self.b.out }\n    sub b : Node { inp = self.a.out }\n",
};

/// `Asm`, with a param `n` and no value for it, a set of two `Int`s, a
/// block over the set whose constraint is `predicate` and the expression
/// form of the same quantifier, `splice` spliced in.
fn block_and_expression(splice: Splice, predicate: &str) -> String {
    let Splice { before, subs } = splice;
    format!(
        "{before}structure def Asm {{\n    param n : Int\n{subs}    let s = set{{1, 2}}\n    \
         forall x in s : constraint {predicate}\n    constraint forall x in s: {predicate}\n}}\n"
    )
}

/// Property I10: the conjunction of a block's per-element verdicts over a
/// set is the verdict of the expression form over the same set: when every
/// element holds, when one does not, when none can be decided because `n`
/// has no value, when each reads a cycle, when one does not hold and the
/// other cannot be decided, and when one cannot be decided and the other
/// holds. Each case gives the block's verdicts about `1` and `2`, then the
/// expression form's.
#[test]
fn the_conjunction_of_a_forall_blocks_verdicts_over_a_set_is_the_expression_forms_verdict() {
    use State::{Failed, Satisfied, Undetermined, Violated};
    let cases = [
        (PLAIN, "x > 0", [Satisfied, Satisfied], Satisfied),
        (PLAIN, "x > 1", [Violated, Satisfied], Violated),
        (PLAIN, "x > n", [Undetermined, Undetermined], Undetermined),
        (RING, "x > a.out", [Failed, Failed], Failed),
        (PLAIN, "x > 1 and x > n", [Violated, Undetermined], Violated),
        (
            PLAIN,
            "x > 1 or x > n",
            [Undetermined, Satisfied],
            Undetermined,
        ),
    ];
    let members = [Value::Int(1), Value::Int(2)];
    let built = MemberKinds::built();
    for (splice, predicate, block_states, expected) in cases {
        let source = block_and_expression(splice, predicate);
        let mut texts: Vec<String> = members
            .iter()
            .map(|member| verdict_about("Asm/constraint[0]", member))
            .collect();
        texts.push("Asm/constraint[1]".to_owned());
        let paths: Vec<&str> = texts.iter().map(String::as_str).collect();
        let answers = answers(&source, "Asm", &built, None, &paths);
        let (expression, per_element) = answers.split_last().expect("the expression form's");
        let states: Vec<State> = per_element.iter().map(state).collect();
        assert_eq!(states, block_states, "`{predicate}`: {per_element:?}");
        assert_eq!(
            conjunction(&states),
            state(expression),
            "`{predicate}`: the block's verdicts {per_element:?}, the expression's {expression:?}"
        );
        assert_eq!(state(expression), expected, "`{predicate}`: {expression:?}");
    }
}
