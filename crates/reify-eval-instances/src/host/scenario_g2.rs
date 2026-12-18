//! Scenario G2 (PRD section 10): a geometry member is declared with its
//! unit of source and its scope bound, as a cell is. A stand-in kind fills
//! the table of member kinds' geometry row and answers what it was bound:
//! a geometry `let` of a definition reads its own unit at its own instance,
//! and one written in a sub's braces reads its writer's unit, a bare name
//! of it at the sub's instance, in either order. The braces' `let` is typed
//! `Geometry`: an untyped one is typed by its value's compile, which types
//! a geometry builtin's call as a dimensionless placeholder, so the second
//! output makes it a cell.
//!
//! The stand-in must build its result through `core_seam` and be registered
//! on the core, both of which only this crate reaches, so the scenario is a
//! module of the crate rather than of the corpus runner.

use std::str::FromStr;

use reify_core::{DimensionVector, InstancePath};
use reify_eval_core::{Cx, Hash128, Kind, KindId, Produced, Ref};
use reify_eval_source::{MemberKind, ReferenceRoot, Unit};
use reify_ir::Value;

use crate::cell_result::CellResult;
use crate::core_seam::{self, Answered};
use crate::declarations::{INSTANCE, UNIT};
use crate::host::{Host, HostAnswer, Settings};
use crate::instance::PresentInstance;
use crate::member_kinds::MemberKinds;
use crate::step_map;
use crate::test_support::{compiled, in_entry, member_of, member_unit};

/// A geometry member's kind that answers what it was bound: the value of
/// each reference of its unit rooted at its instance, read there as a cell,
/// a reference whose read gave no value as `false`; or [`unbound`] where
/// its unit or its instance is not bound, or not there.
struct StandInGeometryKind;

impl Kind for StandInGeometryKind {
    type Out = CellResult;
    const ID: KindId = KindId("instances.test.stand-in-geometry-g2");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<CellResult> {
        let unit = match core_seam::optional::<Unit, _>(cx, &Ref::binding(UNIT)).await {
            Ok(unit) => unit,
            Err(answered) => return answered,
        };
        let instance =
            match core_seam::optional::<PresentInstance, _>(cx, &Ref::binding(INSTANCE)).await {
                Ok(instance) => instance,
                Err(answered) => return answered,
            };
        let (Some(unit), Some(_)) = (unit, instance) else {
            return core_seam::value(CellResult::new(unbound(), None, &[]));
        };
        let at: Vec<Ref> = unit
            .references
            .iter()
            .filter(|reference| reference.root == ReferenceRoot::Instance)
            .map(|reference| {
                let steps = step_map::core_steps(&reference.steps)
                    .expect("a geometry unit's reference has core steps");
                steps.into_iter().fold(Ref::binding(INSTANCE), Ref::step)
            })
            .collect();
        let read = core_seam::read_cells(cx, &at).await;
        let values = read
            .into_iter()
            .map(|answered| match answered {
                Answered::Value(value, _) => value,
                _ => Value::Bool(false),
            })
            .collect();
        core_seam::value(CellResult::new(Value::List(values), None, &[]))
    }

    fn content(out: &CellResult) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(out: &CellResult) -> u64 {
        let bytes = std::mem::size_of_val(out) + std::mem::size_of_val(out.diagnostics.as_slice());
        u64::try_from(bytes).unwrap_or(u64::MAX)
    }
}

/// What the stand-in answers where its unit or its instance is not bound.
fn unbound() -> Value {
    Value::String("unbound".to_string())
}

/// What the stand-in answers for a unit with `references` rooted at its
/// instance, each reading `w` there, which is 10 mm.
fn bound(references: usize) -> Value {
    let w = Value::Scalar {
        si_value: 0.01,
        dimension: DimensionVector::LENGTH,
    };
    Value::List(vec![w; references])
}

const SOURCE: &str = "structure def Block { param w : Length = 10mm  let body = box(w, w, w) }\n\
                      structure def Rig { sub b : Block { let shell : Geometry = box(w, w, w) } }\n";

const BODY: &str = "Block.body";
const SHELL: &str = "Rig.b/braces.shell";

/// The number of `unit`'s references rooted at the instance it is about.
fn at_instance(unit: &Unit) -> usize {
    unit.references
        .iter()
        .filter(|reference| reference.root == ReferenceRoot::Instance)
        .count()
}

#[test]
fn scenario_g2() {
    let definitions = compiled(SOURCE);
    assert_eq!(
        member_of(&definitions, "Block", "body").kind,
        MemberKind::GeometryMember
    );
    let body = at_instance(member_unit(&definitions, "Block", "body"));
    let shell = member_of(&definitions, "Rig", "b")
        .braces
        .as_ref()
        .expect("Rig.b is written with braces")
        .iter()
        .find(|member| member.name.as_ref().map(|name| name.as_str()) == Some("shell"))
        .expect("Rig.b's braces write shell");
    assert_eq!(shell.kind, MemberKind::GeometryMember);
    let rig = definitions
        .get(&in_entry("Rig"))
        .expect("SOURCE defines Rig");
    let shell = at_instance(
        rig.units
            .get(shell.unit.expect("shell has a unit of Rig's")),
    );
    assert!(body > 0 && shell > 0, "each unit reads `w` at its instance");

    let with_stand_in =
        MemberKinds::built().with_row(MemberKind::GeometryMember, StandInGeometryKind::ID);
    for order in [[BODY, SHELL], [SHELL, BODY]] {
        let mut host = Host::with_kind::<StandInGeometryKind>();
        let loaded = host.load(
            &definitions,
            &with_stand_in,
            &[in_entry("Block"), in_entry("Rig")],
            &Settings::default(),
        );
        for at in order {
            let path = InstancePath::from_str(at).expect("a test path parses");
            let answer = host
                .answer(&loaded, &path)
                .unwrap_or_else(|error| panic!("`{at}` can be asked: {error}"));
            let expected = if at == BODY { body } else { shell };
            assert_eq!(
                answer,
                HostAnswer::Value(bound(expected)),
                "`{at}`, asked in the order {order:?}"
            );
        }
    }
}
