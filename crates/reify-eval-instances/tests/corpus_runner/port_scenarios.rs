//! A port, `port p : in T { .. } where g`, as a host sees it
//! (docs/prds/instances-on-the-core.md section 5.2): a group present under
//! its guards whose cells are read through it and compiled in its
//! declarer's scope, whose other forms answer no-kind-supplied and are
//! counted, and which is neither a parameter of its declarer's value nor
//! one of its children.

use reify_eval_instances::{
    AnswerFailure, HostAnswer, InstanceFailure, MemberKinds, Totals, Unbuilt,
};
use reify_eval_source::MemberKind;
use reify_ir::Value;

use crate::expected_value;
use crate::ordered_answers::{answers, assert_in_both_orders, mm, summary_totals};
use crate::scenario_builders::failed;
use crate::value_match::value_mismatch;

/// `Vent`, whose port `inlet` holds `body` and is present where
/// `has_inlet`, and `Asm`, whose `v` leaves it absent and whose `x` makes
/// it present.
fn vent_with_port(body: &str) -> String {
    format!(
        "trait Flow {{}}\nstructure def Seal {{ param t : Length = 1mm }}\nstructure def Vent \
         {{\n    param has_inlet : Bool = false\n    param w : Length = 4mm\n    sub s : \
         Seal\n    let kids = self.children.count\n    port inlet : in Flow {{ {body} }} where \
         has_inlet\n}}\nstructure def Asm {{\n    sub v : Vent\n    sub x : Vent {{ has_inlet = \
         true }}\n}}\n"
    )
}

/// A port's cells are read through the port, present under its guard, and
/// a cell's unit reads the declaring instance's members.
#[test]
fn a_ports_cells_are_read_through_the_port_under_its_guard() {
    let source = vent_with_port("param d : Length = 1mm  let half = w / 2");
    assert_in_both_orders(
        &source,
        "Asm",
        &MemberKinds::built(),
        None,
        &[
            ("Asm.v.inlet", HostAnswer::Absent),
            ("Asm.v.inlet.d", HostAnswer::Absent),
            ("Asm.x.inlet", HostAnswer::Present),
            ("Asm.x.inlet.d", HostAnswer::Value(mm(1.0))),
            ("Asm.x.inlet.half", HostAnswer::Value(mm(2.0))),
        ],
    );
}

fn no_kind_supplied(member: MemberKind) -> HostAnswer {
    failed(AnswerFailure::Instance(InstanceFailure::NoKindSupplied {
        member,
        under_guard: false,
    }))
}

/// A form a port body holds that is no unguarded cell with a unit answers
/// no-kind-supplied, its declarer's summary counts it as failed, and its
/// declarer's problem is refused rather than listed in part, since a port's
/// own `auto` is an unknown no problem lists.
#[test]
fn a_port_form_not_built_answers_no_kind_supplied_and_is_counted() {
    let source =
        vent_with_port("param d : Length = 1mm  constraint d > 0mm  param e : Length = auto");
    assert_in_both_orders(
        &source,
        "Asm",
        &MemberKinds::built(),
        None,
        &[
            ("Asm.x.inlet.d", HostAnswer::Value(mm(1.0))),
            (
                "Asm.x.inlet/constraint[0]",
                no_kind_supplied(MemberKind::Constraint),
            ),
            ("Asm.x.inlet.e", no_kind_supplied(MemberKind::Cell)),
            (
                "Asm.x/problem",
                failed(AnswerFailure::Instance(InstanceFailure::NotBuilt(
                    Unbuilt::Unknown,
                ))),
            ),
        ],
    );
    for asked in [
        &["Asm.x/summary"][..],
        &["Asm.x.inlet.e", "Asm.x/summary"][..],
    ] {
        let answered = answers(&source, "Asm", &MemberKinds::built(), None, asked);
        assert_eq!(
            summary_totals(answered.last().expect("the summary is asked")),
            Totals {
                violated: 0,
                undetermined: 0,
                failed: 2,
            },
            "asked {asked:?}"
        );
    }
}

/// A verdict a port's body writes, with no unknown beside it, still
/// refuses its declarer's problem, with what the verdict itself answers,
/// rather than leaving it out of the list.
#[test]
fn a_verdict_in_a_port_body_refuses_its_declarers_problem() {
    let source = vent_with_port("param d : Length = 1mm  constraint d > 0mm");
    assert_in_both_orders(
        &source,
        "Asm",
        &MemberKinds::built(),
        None,
        &[
            (
                "Asm.x.inlet/constraint[0]",
                no_kind_supplied(MemberKind::Constraint),
            ),
            ("Asm.x/problem", no_kind_supplied(MemberKind::Constraint)),
        ],
    );
}

/// A port is no parameter, so its declarer's value has no field for it,
/// and no sub, so its declarer's children list leaves it out.
#[test]
fn a_port_is_neither_a_parameter_nor_a_child() {
    let source = vent_with_port("param d : Length = 1mm");
    let asked = ["Asm.x/as-value", "Asm.x.kids"];
    let reversed = ["Asm.x.kids", "Asm.x/as-value"];
    for paths in [&asked[..], &reversed[..]] {
        let answered = answers(&source, "Asm", &MemberKinds::built(), None, paths);
        let answer_at = |at: &str| {
            let position = paths
                .iter()
                .position(|path| *path == at)
                .expect("the path is asked");
            &answered[position]
        };
        let HostAnswer::Value(Value::StructureInstance(value)) = answer_at("Asm.x/as-value") else {
            panic!(
                "`Asm.x` is read as a structure value, asked {paths:?}: {:?}",
                answer_at("Asm.x/as-value")
            );
        };
        assert!(
            value.fields.get("inlet").is_none(),
            "asked {paths:?}: {value:?}"
        );
        for parameter in ["has_inlet", "w"] {
            assert!(
                value.fields.get(parameter).is_some(),
                "asked {paths:?}: {value:?}"
            );
        }
        let HostAnswer::Value(kids) = answer_at("Asm.x.kids") else {
            panic!(
                "`Asm.x.kids` has a value, asked {paths:?}: {:?}",
                answer_at("Asm.x.kids")
            );
        };
        let one = expected_value::parse("1").expect("a number");
        assert_eq!(value_mismatch(&one, kids), None, "asked {paths:?}");
    }
}
