//! Scenario G3: a geometry member read through a value. A stand-in kind
//! fills the table of member kinds' geometry row, so the opened value's
//! geometry member answers what that kind answers, read at the opened
//! instance and through the cell that reads it, in either order. Without
//! the row it answers `no-kind-supplied`, as scenario G1's does.
//!
//! The stand-in must build its result through `core_seam` and be registered
//! on the core, both of which only this crate reaches, so the scenario is a
//! module of the crate rather than of the corpus runner.

use std::str::FromStr;

use reify_core::{DimensionVector, InstancePath, PathName};
use reify_eval_core::{Cx, Hash128, Kind, KindId, Produced};
use reify_eval_source::MemberKind;
use reify_ir::Value;

use crate::cell_result::CellResult;
use crate::core_seam;
use crate::failure::InstanceFailure;
use crate::host::{AnswerFailure, Host, HostAnswer, Settings};
use crate::member_kinds::MemberKinds;
use crate::test_support::{compiled, in_entry};

/// A geometry member's kind that reads nothing and answers a marker. A
/// geometry member has a unit, which its kind is bound as a cell is
/// (scenario G2); this one reads none of it, since G3 is about where the
/// member is read from.
struct StandInGeometryKind;

impl Kind for StandInGeometryKind {
    type Out = CellResult;
    const ID: KindId = KindId("instances.test.stand-in-geometry");
    const VERSION: u32 = 1;

    async fn run(_cx: &Cx) -> Produced<CellResult> {
        core_seam::value(CellResult::new(marker(), None, &[]))
    }

    fn content(out: &CellResult) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(out: &CellResult) -> u64 {
        let bytes = std::mem::size_of_val(out) + std::mem::size_of_val(out.diagnostics.as_slice());
        u64::try_from(bytes).unwrap_or(u64::MAX)
    }
}

/// What the stand-in answers: 7 mm.
fn marker() -> Value {
    Value::Scalar {
        si_value: 0.007,
        dimension: DimensionVector::LENGTH,
    }
}

const SOURCE: &str = "structure def Tool { param r : Length = 2mm  let body = box(r, r, r) }\n\
                      structure def Shop { let tool = Tool()  let b = tool.body }\n";

const OPENED_BODY: &str = "Shop.tool/open.body";

/// The answers at `paths` of `SOURCE` loaded with a root at `Shop` on
/// `host`, its members evaluated by `member_kinds`, asked in order.
fn answers(mut host: Host, member_kinds: &MemberKinds, paths: &[&str]) -> Vec<HostAnswer> {
    let loaded = host.load(
        &compiled(SOURCE),
        member_kinds,
        &[in_entry("Shop")],
        &Settings::default(),
    );
    paths
        .iter()
        .map(|at| {
            let path = InstancePath::from_str(at).expect("a test path parses");
            host.answer(&loaded, &path)
                .unwrap_or_else(|error| panic!("`{at}` can be asked: {error}"))
        })
        .collect()
}

#[test]
fn scenario_g3() {
    let definitions = compiled(SOURCE);
    let tool = definitions
        .get(&in_entry("Tool"))
        .expect("SOURCE defines Tool");
    let body = tool
        .members
        .iter()
        .find(|member| member.name.as_ref().map(PathName::as_str) == Some("body"))
        .map(|member| member.kind);
    assert_eq!(body, Some(MemberKind::GeometryMember));

    let with_stand_in =
        MemberKinds::built().with_row(MemberKind::GeometryMember, StandInGeometryKind::ID);
    for order in [[OPENED_BODY, "Shop.b"], ["Shop.b", OPENED_BODY]] {
        let host = Host::with_kind::<StandInGeometryKind>();
        for (at, answer) in order.iter().zip(answers(host, &with_stand_in, &order)) {
            assert_eq!(
                answer,
                HostAnswer::Value(marker()),
                "`{at}`, asked in the order {order:?}"
            );
        }
    }

    // The geometry member row is emptied in this test's own setup
    // (geometry-on-the-core 5.1, D26).
    let emptied = MemberKinds::built().without_row(MemberKind::GeometryMember);
    let unsupplied = answers(Host::new(), &emptied, &[OPENED_BODY]);
    let no_kind_supplied = InstanceFailure::NoKindSupplied {
        member: MemberKind::GeometryMember,
        under_guard: false,
    };
    assert_eq!(
        unsupplied,
        [HostAnswer::Failed(AnswerFailure::Instance(
            no_kind_supplied
        ))]
    );
}
