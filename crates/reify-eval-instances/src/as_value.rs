//! The as-value kind (PRD 5.4): its instance read as a value. It is handed
//! its instance's definition and parameters as a constant, and reads each
//! parameter's cell in one batch. A parameter with a value gives its field
//! that value; one that is undefined, or whose presence is undetermined,
//! gives its field undefined, since the value still exists (D13 item 16);
//! an absent one is left out; a failed one blocks the value.
//!
//! What the instance was given by path for a parameter further down
//! (`leaf.t`, a value or a claim) is no parameter of its own, so the value
//! carries it beside its fields, by that path
//! ([`StructureValue::with_settled`], introduced by #13178). It carries what
//! the parameter's own cell answers there, read in the same batch and by the
//! same rule, so the same parameter of an instance opened from the value
//! answers it alike. That cell is absent where a sub on the path is, and
//! fails where the argument given is not built, which blocks the value
//! rather than let what is written further in answer.
//!
//! Where the argument is under a braces guard that is false, nothing is
//! given, so the value carries nothing there and equals that of an instance
//! given nothing. The parameter then answers what it has without the
//! argument: its own default, which may fail, or what the part between
//! writes, which is not built beside a guarded argument. None of that is
//! part of the value, so none of it blocks the value either. The
//! parameter's cell does not say that nothing was given, so a second batch
//! asks before any answer is judged. For each guarded argument whose
//! parameter is there or failed, and for no other, it reads the cell of the
//! value handed on, which has no value given exactly then
//! ([`crate::handed_cells`]).
//!
//! An argument by path that reads the instance it is written on as a value
//! is a cycle, as the same argument by name is.
//!
//! A geometry parameter is a cell's result too, its geometry member's
//! (docs/prds/geometry-on-the-core.md 5.5), so the value carries it as its
//! description, in the frame of the instance that made the value: that
//! instance's own. A placed sub's value holds its body unplaced by its
//! `at`, which only a read of the member through the sub places
//! ([`crate::placed_read`]). A made value holds the body its maker gave,
//! never re-expressed ([`crate::handed_down`]), or the one its default
//! makes. Where a test's setup empties the geometry member row (that
//! plan's D26), a geometry parameter fails and blocks the value. A
//! parameter of an instance's type is a cell holding that instance's
//! value.
//!
//! A shape given by path is carried likewise, in the frame of the instance
//! whose parameter it is, unplaced by the `at` of any sub on the path. A
//! read through the opened value does not place it by that `at` either, so
//! where a sub on the path is written with one the two reads of the shape
//! differ: `self.m.leaf.b` is placed and `v.leaf.b`, with `let v = self.m`,
//! is not. That is so of every body of a sub below an opened value, given
//! by path or not, until #13200 lands.
//!
//! What is left is a parameter whose node answers no cell's result. None of
//! this crate's rows evaluates a parameter so: a `param` is a cell or a
//! geometry member. Only a member kind supplied from outside this crate,
//! in a row that only a test sets, could be one. It leaves the value not
//! built, and nothing panics.
//!
//! Its result is a cell's, so whatever reads a cell reads it. The summary
//! never reads it.

use reify_core::PathName;
use reify_eval_core::{Cx, Hash128, Kind, KindId, Produced, Ref};
use reify_ir::Value;

use crate::cause::Cause;
use crate::cell_result::CellResult;
use crate::core_seam::{self, Answered};
use crate::declarations::{AsValueReads, HandedOn, INSTANCE, PARAMETERS};
use crate::failure::{InstanceFailure, Unbuilt};
use crate::kind_ids;
use crate::step_map;
use crate::structure_value::StructureValue;

pub(crate) struct AsValueKind;

impl Kind for AsValueKind {
    type Out = CellResult;
    const ID: KindId = kind_ids::AS_VALUE;
    const VERSION: u32 = 3;

    async fn run(cx: &Cx) -> Produced<CellResult> {
        let reads = match core_seam::need::<AsValueReads, _>(cx, &Ref::binding(PARAMETERS)).await {
            Ok(reads) => reads,
            Err(answered) => return answered,
        };
        let held: Vec<(Held<'_>, Ref)> = reads
            .parameters
            .iter()
            .map(Held::Field)
            .chain(reads.handed.iter().map(Held::ByPath))
            .map(|held| (held, held.cell()))
            .collect();
        let cells: Vec<Ref> = held.iter().map(|(_, at)| at.clone()).collect();
        let answers = core_seam::read_cells(cx, &cells).await;
        let guarded = held
            .iter()
            .zip(&answers)
            .filter(|(_, answered)| !matches!(answered, Answered::Absent))
            .filter_map(|((held, _), _)| held.guarded());
        let not_given = not_given(cx, guarded).await;
        let mut value = StructureValue::new(reads.definition.clone());
        for ((held, at), answered) in held.into_iter().zip(answers) {
            if held
                .guarded()
                .is_some_and(|handed| not_given.contains(&handed))
            {
                continue;
            }
            value = match (carried(answered), held) {
                (Ok(None), _) => value,
                (Ok(Some(carried)), Held::Field(parameter)) => {
                    value.with_field(parameter.clone(), carried)
                }
                (Ok(Some(carried)), Held::ByPath(handed)) => {
                    value.with_settled(handed.path.clone(), carried)
                }
                (Err(Unmade::Blocked), _) => return core_seam::blocked_by(at),
                (Err(Unmade::NotBuilt(unbuilt)), _) => {
                    return core_seam::failed(Self::ID, &InstanceFailure::NotBuilt(unbuilt));
                }
            };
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

/// Where the value holds what a parameter answers.
#[derive(Clone, Copy)]
enum Held<'a> {
    /// The instance's own parameter: a field.
    Field(&'a PathName),
    /// The parameter at the end of a path something was handed on by.
    ByPath(&'a HandedOn),
}

impl<'a> Held<'a> {
    /// What was handed on, where its argument is under a guard.
    fn guarded(self) -> Option<&'a HandedOn> {
        match self {
            Held::ByPath(handed) if handed.guarded => Some(handed),
            Held::ByPath(_) | Held::Field(_) => None,
        }
    }

    /// The parameter's cell, as a read of it through the instance reaches
    /// it.
    fn cell(self) -> Ref {
        let (through, parameter) = match self {
            Held::Field(parameter) => (&[][..], parameter),
            Held::ByPath(HandedOn { path, .. }) => (path.through(), path.parameter()),
        };
        through
            .iter()
            .chain([parameter])
            .map(step_map::member)
            .fold(Ref::binding(INSTANCE), Ref::step)
    }
}

/// Those of `guarded`, each handed on by an argument under a guard, that
/// are not given, since that guard is false: read at the instance's cell of
/// each, in one batch, where there is any.
async fn not_given<'a>(cx: &Cx, guarded: impl Iterator<Item = &'a HandedOn>) -> Vec<&'a HandedOn> {
    let guarded: Vec<&HandedOn> = guarded.collect();
    if guarded.is_empty() {
        return guarded;
    }
    let cells: Vec<Ref> = guarded
        .iter()
        .map(|handed| Ref::binding(INSTANCE).step(step_map::handed(&handed.path)))
        .collect();
    let answers = core_seam::read_cells(cx, &cells).await;
    guarded
        .into_iter()
        .zip(answers)
        .filter(|(_, answered)| {
            matches!(
                answered,
                Answered::Undefined(why) if *why.cause() == Cause::NoValueGiven
            )
        })
        .map(|(handed, _)| handed)
        .collect()
}

/// Why the value is not made.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Unmade {
    /// A parameter failed.
    Blocked,
    /// A parameter's node answers no cell's result: only a member kind
    /// supplied from outside this crate could.
    NotBuilt(Unbuilt),
}

/// What a parameter answering `answered` gives the value to carry for it, or
/// none where it is left out; `Err` where the value is not made.
fn carried(answered: Answered) -> Result<Option<Value>, Unmade> {
    match answered {
        Answered::Value(value, _) => Ok(Some(value)),
        Answered::Undefined(_) | Answered::PresenceUndetermined(_) => Ok(Some(Value::Undef)),
        Answered::Absent => Ok(None),
        Answered::Failed => Err(Unmade::Blocked),
        Answered::NotACell => Err(Unmade::NotBuilt(Unbuilt::ParameterAnswersNoCell)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cause::Class;

    #[test]
    fn each_answer_of_a_parameter_gives_what_is_carried_or_leaves_it_out() {
        assert_eq!(
            carried(Answered::Value(Value::Int(3), None)),
            Ok(Some(Value::Int(3)))
        );
        assert_eq!(
            carried(Answered::PresenceUndetermined(Class::Other)),
            Ok(Some(Value::Undef))
        );
        assert_eq!(carried(Answered::Absent), Ok(None));
        assert_eq!(carried(Answered::Failed), Err(Unmade::Blocked));
    }

    /// A parameter whose node answers no cell's result, which only a member
    /// kind supplied from outside this crate could be (a geometry parameter
    /// is its geometry member's cell result), leaves the value not built,
    /// and nothing panics.
    #[test]
    fn a_parameter_whose_node_answers_no_cell_result_leaves_the_value_not_built() {
        assert_eq!(
            carried(Answered::NotACell),
            Err(Unmade::NotBuilt(Unbuilt::ParameterAnswersNoCell))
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
        shop_answers_with(&crate::member_kinds::MemberKinds::built(), paths)
    }

    /// The answers at `paths` of `SHOP` with a root at `Shop` under
    /// `kinds`, asked in order.
    fn shop_answers_with(
        kinds: &crate::member_kinds::MemberKinds,
        paths: &[&str],
    ) -> Vec<crate::host::HostAnswer> {
        use std::str::FromStr;

        use crate::host::{Host, Settings};
        use crate::test_support::{compiled, in_entry};

        let mut host = Host::debugging();
        let loaded = host.load(
            &compiled(SHOP),
            kinds,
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

    /// Where a test's setup empties the geometry member row, a geometry
    /// parameter fails, and the value reading it is blocked.
    #[test]
    fn with_the_geometry_row_emptied_a_geometry_parameter_blocks_the_value() {
        use crate::host::{AnswerFailure, HostAnswer};

        let emptied = crate::member_kinds::MemberKinds::built()
            .without_row(reify_eval_source::MemberKind::GeometryMember);
        let answered = shop_answers_with(&emptied, &["Shop.s/as-value", "Shop.s.r"]);
        assert_eq!(answered[0], HostAnswer::Failed(AnswerFailure::Blocked));
        assert_eq!(answered[1], HostAnswer::Value(millimetres(2.0)));
    }

    /// A parameter of an instance's type is a cell holding that instance's
    /// value, so the value of its holder carries it as a field.
    #[test]
    fn a_parameter_of_an_instance_s_type_is_a_cell_holding_its_value() {
        use std::str::FromStr;

        use crate::host::{Host, Settings};
        use crate::member_kinds::MemberKinds;
        use crate::test_support::{compiled, in_entry};

        let source = "structure def Tool { param r : Length = 2mm }\n\
                      structure def Holder { param t : Tool = Tool() }\n\
                      structure def Bench { sub h : Holder { t = Tool(r: 5mm) } }\n";
        let mut host = Host::debugging();
        let loaded = host.load(
            &compiled(source),
            &MemberKinds::built(),
            &[in_entry("Bench")],
            &Settings::default(),
        );
        let mut answer = |at: &str| {
            let path = reify_core::InstancePath::from_str(at).expect("a test path parses");
            let answered = host
                .answer(&loaded, &path)
                .unwrap_or_else(|error| panic!("`{at}` can be asked: {error}"));
            value_of(at, &answered)
        };
        let t = answer("Bench.h.t");
        let Value::StructureInstance(tool) = &t else {
            panic!("`Bench.h.t` is a structure value: {t:?}");
        };
        assert_eq!(tool.fields.get("r"), Some(&millimetres(5.0)));
        let holder = answer("Bench.h/as-value");
        let Value::StructureInstance(holder) = &holder else {
            panic!("`Bench.h/as-value` is a structure value: {holder:?}");
        };
        assert_eq!(holder.fields.get("t"), Some(&t));
        assert!(host.take_reports().is_empty(), "the core reports nothing");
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
