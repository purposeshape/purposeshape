//! The as-value kind (PRD 5.4): its instance read as a value. It is handed
//! its instance's definition and parameters as a constant, and reads each
//! parameter's cell in one batch. A parameter with a value gives its field
//! that value; one that is undefined, or whose presence is undetermined,
//! gives its field undefined, since the value still exists (D13 item 16);
//! an absent one is left out; a failed one blocks the value. A parameter
//! whose node is no cell leaves the value not built, naming selectors and
//! geometry: only a geometry parameter can be one, once a kind evaluates
//! it, and how a structure value carries it is the geometry design's
//! (#10611). Until then a geometry parameter's row is empty, so it fails and
//! blocks the value. Its result is a cell's, so whatever reads a cell reads
//! it. The summary never reads it.

use reify_eval_core::{Cx, Hash128, Kind, KindId, Produced, Ref};
use reify_ir::Value;

use crate::cell_result::CellResult;
use crate::core_seam::{self, Answered};
use crate::declarations::{AsValueReads, INSTANCE, PARAMETERS};
use crate::failure::{InstanceFailure, Unbuilt};
use crate::kind_ids;
use crate::step_map;
use crate::structure_value::StructureValue;

pub(crate) struct AsValueKind;

impl Kind for AsValueKind {
    type Out = CellResult;
    const ID: KindId = kind_ids::AS_VALUE;
    const VERSION: u32 = 2;

    async fn run(cx: &Cx) -> Produced<CellResult> {
        let reads = match core_seam::need::<AsValueReads, _>(cx, &Ref::binding(PARAMETERS)).await {
            Ok(reads) => reads,
            Err(answered) => return answered,
        };
        let cells: Vec<Ref> = reads
            .parameters
            .iter()
            .map(|parameter| Ref::binding(INSTANCE).step(step_map::member(parameter)))
            .collect();
        let answers = core_seam::read_cells(cx, &cells).await;
        let mut value = StructureValue::new(reads.definition.clone());
        for ((parameter, at), answered) in reads.parameters.iter().zip(cells).zip(answers) {
            match field(answered) {
                Ok(Some(field)) => value = value.with_field(parameter.clone(), field),
                Ok(None) => {}
                Err(Unmade::Blocked) => return core_seam::blocked_by(at),
                Err(Unmade::NotBuilt(unbuilt)) => {
                    return core_seam::failed(Self::ID, &InstanceFailure::NotBuilt(unbuilt));
                }
            }
        }
        core_seam::value(CellResult::new(value.into_value(), None, &[]))
    }

    fn content(out: &CellResult) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(out: &CellResult) -> u64 {
        let bytes = std::mem::size_of_val(out) + std::mem::size_of_val(out.diagnostics.as_slice());
        u64::try_from(bytes).unwrap_or(u64::MAX)
    }
}

/// Why the value is not made.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Unmade {
    /// A parameter failed.
    Blocked,
    /// A parameter's node is no cell.
    NotBuilt(Unbuilt),
}

/// What a parameter answering `answered` gives the value: its field, or
/// none where it is left out; `Err` where the value is not made.
fn field(answered: Answered) -> Result<Option<Value>, Unmade> {
    match answered {
        Answered::Value(field, _) => Ok(Some(field)),
        Answered::Undefined(_) | Answered::PresenceUndetermined(_) => Ok(Some(Value::Undef)),
        Answered::Absent => Ok(None),
        Answered::Failed => Err(Unmade::Blocked),
        Answered::NotACell => Err(Unmade::NotBuilt(Unbuilt::SelectorOrGeometry)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cause::Class;

    #[test]
    fn each_answer_of_a_parameter_gives_its_field_or_leaves_it_out() {
        assert_eq!(
            field(Answered::Value(Value::Int(3), None)),
            Ok(Some(Value::Int(3)))
        );
        assert_eq!(
            field(Answered::PresenceUndetermined(Class::Other)),
            Ok(Some(Value::Undef))
        );
        assert_eq!(field(Answered::Absent), Ok(None));
        assert_eq!(field(Answered::Failed), Err(Unmade::Blocked));
    }

    /// Only a geometry parameter's node can be no cell, once a kind
    /// evaluates one (#10611): the value is then not built, and nothing
    /// panics.
    #[test]
    fn a_parameter_whose_node_is_no_cell_leaves_the_value_not_built() {
        assert_eq!(
            field(Answered::NotACell),
            Err(Unmade::NotBuilt(Unbuilt::SelectorOrGeometry))
        );
    }

    /// `Shop` makes a `Tool` given `r`, reads the made value's body, and
    /// reads its placed sub `s` as a value (scenario G3).
    const SHOP: &str = "structure def Tool { param r : Length = 2mm  \
                        param body : Solid = box(r, r, r) }\n\
                        structure def Shop { \
                        sub s : Tool at transform3(orient_identity(), vec3(5mm, 0mm, 0mm))  \
                        let tool = Tool(r: 3mm)  let d = tool.body  let e = self.s }\n";

    /// The answers at `paths` of `SHOP` with a root at `Shop`, asked in
    /// order.
    fn shop_answers(paths: &[&str]) -> Vec<crate::host::HostAnswer> {
        use std::str::FromStr;

        use crate::host::{Host, Settings};
        use crate::member_kinds::MemberKinds;
        use crate::test_support::{compiled, in_entry};

        let mut host = Host::debugging();
        let loaded = host.load(
            &compiled(SHOP),
            &MemberKinds::built(),
            &[in_entry("Shop")],
            &Settings::default(),
        );
        let answered = paths
            .iter()
            .map(|at| {
                let path = reify_core::InstancePath::from_str(at).expect("a test path parses");
                host.answer(&loaded, &path)
                    .unwrap_or_else(|error| panic!("`{at}` can be asked: {error}"))
            })
            .collect();
        assert!(host.take_reports().is_empty(), "the core reports nothing");
        answered
    }

    /// The value `answer` holds.
    fn value_of(at: &str, answer: &crate::host::HostAnswer) -> Value {
        match answer {
            crate::host::HostAnswer::Value(value) => value.clone(),
            other => panic!("`{at}` answers a value, not {other:?}"),
        }
    }

    fn millimetres(length: f64) -> Value {
        Value::Scalar {
            si_value: length / 1000.0,
            dimension: reify_core::DimensionVector::LENGTH,
        }
    }

    /// A made value carries its geometry parameter as the description in
    /// the frame of the instance that made it: `tool.body` is the made
    /// `Tool`'s `box(3 mm, 3 mm, 3 mm)`, unplaced.
    #[test]
    fn a_made_value_carries_its_body_in_its_own_frame() {
        let d = value_of("Shop.d", &shop_answers(&["Shop.d"])[0]);
        let expected = reify_ir::GeometryDescription::operation(
            "box",
            vec![millimetres(3.0), millimetres(3.0), millimetres(3.0)],
        )
        .expect("`box` of three lengths is a description");
        assert_eq!(d, Value::Geometry(expected));
    }

    /// A sub read as a value carries its geometry parameter as the sub's
    /// own description, in its own frame, unplaced by its `at`; and its
    /// as-value is built, the value `self.s` reads.
    #[test]
    fn a_sub_read_as_a_value_carries_its_body_unplaced() {
        let answered = shop_answers(&["Shop.e", "Shop.s.body", "Shop.s/as-value"]);
        let e = value_of("Shop.e", &answered[0]);
        let body = value_of("Shop.s.body", &answered[1]);
        let own_frame = reify_ir::GeometryDescription::operation(
            "box",
            vec![millimetres(2.0), millimetres(2.0), millimetres(2.0)],
        )
        .expect("`box` of three lengths is a description");
        assert_eq!(
            body,
            Value::Geometry(own_frame),
            "`Shop.s.body` is the sub's own box, unplaced"
        );
        let Value::StructureInstance(data) = &e else {
            panic!("`Shop.e` is a structure value: {e:?}");
        };
        assert_eq!(data.fields.get("body"), Some(&body));
        assert_eq!(value_of("Shop.s/as-value", &answered[2]), e);
    }
}
