//! The geometry member kind (docs/prds/geometry-on-the-core.md 5.5, 5.6): a
//! `param` or `let` whose value is geometry, evaluated from its unit as a
//! cell is, by the cell's own body ([`cell::body`]). Its result is a
//! cell's, so every reader of a cell reads it unchanged: the description
//! its unit evaluates to, or why it has none.
//!
//! A shape description, one that is no selector, declares two kernel
//! children below the member: `brep`, its realization, and `mesh`, its
//! tessellation. Each is of the kind the kernel slot names for it, bound
//! the description as a constant ([`declarations::kernel_child`]); where
//! the slot names none, it is the unsupplied kind's, answering
//! `no-kind-supplied` naming the child ([`KernelKind`]). The slot's kinds
//! reach the result through the member's declaration, a constant binding
//! it reads ([`declarations::KERNEL`]), since a kind declares its children
//! from its result alone. A member with no shape, undefined or a
//! selector, declares neither. Like a cell, a member holding a structure
//! value declares the instance opened from it at `/open`.
//!
//! `mesh` is also passed the member's tolerance class, its instance's
//! `/tolerance` ([`declarations::mesh_child`]), which the member itself
//! never reads, so it is not keyed by it.
//!
//! A member given a geometry value (a shape, or a list, set, keyed value or
//! option of shapes) as an argument handed down, by name or by path, into a
//! sub written with `at` holds that value with every shape re-expressed in
//! its own instance's frame, read after the unit's value ([`handed_down`]);
//! its kernel children are declared from that.

use reify_eval_core::{Cx, Declaration, Hash128, Kind, KindId, Produced, Ref, Step};
use reify_ir::{GeometryDescription, Value};

use crate::cell::{self, CellKind};
use crate::cell_result::CellResult;
use crate::core_seam;
use crate::declarations::{self, KERNEL};
use crate::failure::{InstanceFailure, KernelKind};
use crate::handed_down;
use crate::kernel_slot::KernelChildren;
use crate::kind_ids;
use crate::step_map;

pub(crate) struct GeometryMemberKind;

impl Kind for GeometryMemberKind {
    type Out = CellResult;
    const ID: KindId = kind_ids::GEOMETRY_MEMBER;
    const VERSION: u32 = 3;

    async fn run(cx: &Cx) -> Produced<CellResult> {
        let kernel = match core_seam::need::<KernelChildren, _>(cx, &Ref::binding(KERNEL)).await {
            Ok(kernel) => *kernel,
            Err(answered) => return answered,
        };
        let body = cell::body(cx, Self::ID).await;
        let body = handed_down::re_expressed(cx, Self::ID, body).await;
        core_seam::changed(body, |result| result.with_kernel(kernel))
    }

    fn content(out: &CellResult) -> Option<Hash128> {
        Some(out.content())
    }

    /// `/open`, as a cell's result declares it; and, for a shape
    /// description, `brep` and `mesh`, each of the kind the slot names, or
    /// unsupplied naming the child.
    fn declares(out: &CellResult, step: &Step) -> Option<Declaration> {
        if let Some(opened) = CellKind::declares(out, step) {
            return Some(opened);
        }
        let (description, kernel) = shape(out)?;
        if *step == step_map::brep() {
            Some(kernel_child(kernel.brep, KernelKind::Brep, description))
        } else if *step == step_map::mesh() {
            Some(match kernel.mesh {
                Some(kind) => declarations::mesh_child(kind, description),
                None => kernel_child(None, KernelKind::Mesh, description),
            })
        } else {
            None
        }
    }

    fn steps(out: &CellResult) -> impl Iterator<Item = Step> {
        let kernel = shape(out).map(|_| [step_map::brep(), step_map::mesh()]);
        CellKind::steps(out).chain(kernel.into_iter().flatten())
    }

    fn size(out: &CellResult) -> u64 {
        CellKind::size(out)
    }
}

/// The shape description `out` holds and the kinds of its kernel children,
/// where it holds one: a geometry member's description that is no
/// selector.
fn shape(out: &CellResult) -> Option<(&GeometryDescription, &KernelChildren)> {
    let kernel = out.kernel.as_ref()?;
    match &out.value {
        Value::Geometry(description) if description.selector_kind().is_none() => {
            Some((description, kernel))
        }
        _ => None,
    }
}

/// The kernel child `child` of a shape `description`: of `kind`, where the
/// slot names one, else unsupplied naming the child.
fn kernel_child(
    kind: Option<KindId>,
    child: KernelKind,
    description: &GeometryDescription,
) -> Declaration {
    match kind {
        Some(kind) => declarations::kernel_child(kind, description),
        None => declarations::unsupplied(&InstanceFailure::NoKernelKind { kernel: child }),
    }
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use reify_core::InstancePath;
    use reify_core::ty::SelectorKind;
    use reify_eval_core::{Cx, Hash128, Kind, KindId, Produced, Ref};
    use reify_eval_source::MemberKind;
    use reify_ir::{GeometryDescription, Value};

    use super::GeometryMemberKind;
    use crate::cause::Class;
    use crate::cell_result::CellResult;
    use crate::core_seam;
    use crate::failure::{InstanceFailure, KernelKind};
    use crate::host::{AnswerFailure, Host, HostAnswer, Loaded, Settings};
    use crate::kernel_slot::{CallAnswer, DESCRIPTION, KernelSlot, call_argument};
    use crate::member_kinds::MemberKinds;
    use crate::test_support::{compiled, in_entry};
    use crate::tolerance_class::{TOLERANCE, ToleranceClass};

    const SOURCE: &str = "structure def Block { param w : Length = 10mm  let body = box(w, w, w) }\n\
                          structure def Bare { param shell : Geometry }\n\
                          structure def Sel { param w : Length = 10mm  let b = box(w, w, w)  \
                          let f = face(b, \"root\")  let t = vertex(b, \"tip\") }\n\
                          structure def Vol { param w : Length = 10mm  let body = box(w, w, w)  \
                          let v = volume(body) }\n\
                          structure def Twice { sub a : Vol  sub b : Vol }\n\
                          structure def Hollow { param shell : Solid  let v = volume(shell) }\n";

    /// A realize kind that reads the description its declaration is bound
    /// and answers it back, so a test sees what the member handed down.
    struct StandInRealize;

    impl Kind for StandInRealize {
        type Out = CellResult;
        const ID: KindId = KindId("instances.test.stand-in-realize");
        const VERSION: u32 = 1;

        async fn run(cx: &Cx) -> Produced<CellResult> {
            match core_seam::need::<GeometryDescription, _>(cx, &Ref::binding(DESCRIPTION)).await {
                Ok(description) => core_seam::value(CellResult::new(
                    Value::Geometry((*description).clone()),
                    None,
                    &[],
                )),
                Err(answered) => answered,
            }
        }

        fn content(out: &CellResult) -> Option<Hash128> {
            Some(out.content())
        }

        fn size(out: &CellResult) -> u64 {
            let bytes =
                std::mem::size_of_val(out) + std::mem::size_of_val(out.diagnostics.as_slice());
            u64::try_from(bytes).unwrap_or(u64::MAX)
        }
    }

    /// A tessellate kind that reads the tolerance class its declaration is
    /// passed and answers it back, so a test sees which class a member's
    /// `mesh` is given.
    struct StandInMesh;

    impl Kind for StandInMesh {
        type Out = CellResult;
        const ID: KindId = KindId("instances.test.stand-in-mesh");
        const VERSION: u32 = 1;

        async fn run(cx: &Cx) -> Produced<CellResult> {
            match core_seam::need::<ToleranceClass, _>(cx, &Ref::binding(TOLERANCE)).await {
                Ok(class) => core_seam::value(CellResult::new(class.value(), None, &[])),
                Err(answered) => answered,
            }
        }

        fn content(out: &CellResult) -> Option<Hash128> {
            Some(out.content())
        }

        fn size(out: &CellResult) -> u64 {
            u64::try_from(std::mem::size_of_val(out)).unwrap_or(u64::MAX)
        }
    }

    /// A call kind that reads the name and the one argument its
    /// declaration is bound and answers a marker of both, so a test sees
    /// what the call child was handed.
    struct StandInVolume;

    impl Kind for StandInVolume {
        type Out = CallAnswer;
        const ID: KindId = KindId("instances.test.stand-in-volume");
        const VERSION: u32 = 1;

        async fn run(cx: &Cx) -> Produced<CallAnswer> {
            match core_seam::need::<Value, _>(cx, &Ref::binding(call_argument(0))).await {
                Ok(argument) => core_seam::value(CallAnswer::new(marker(&argument))),
                Err(answered) => answered,
            }
        }

        fn content(out: &CallAnswer) -> Option<Hash128> {
            Some(out.content())
        }

        fn size(out: &CallAnswer) -> u64 {
            u64::try_from(std::mem::size_of_val(out)).unwrap_or(u64::MAX)
        }
    }

    /// What [`StandInVolume`] answers for a call given `argument`.
    fn marker(argument: &Value) -> Value {
        Value::String(format!("volume of {argument}"))
    }

    /// The built table with [`StandInVolume`] in the kernel slot for
    /// `volume`, and a host that evaluates it.
    fn with_volume() -> (Host, MemberKinds) {
        let kinds = MemberKinds::built()
            .with_kernel(KernelSlot::empty().with_call("volume", StandInVolume::ID));
        (Host::with_kind::<StandInVolume>(), kinds)
    }

    fn path(at: &str) -> InstancePath {
        InstancePath::from_str(at).expect("a test path parses")
    }

    /// `SOURCE` loaded on `host` with a root at `root`, its members
    /// evaluated by `member_kinds`.
    fn loaded(host: &mut Host, member_kinds: &MemberKinds, root: &str) -> Loaded {
        host.load(
            &compiled(SOURCE),
            member_kinds,
            &[in_entry(root)],
            &Settings::default(),
        )
    }

    /// The answers at `paths` of `SOURCE` loaded with a root at `root` on
    /// `host`, its members evaluated by `member_kinds`, asked in order.
    fn answers(
        mut host: Host,
        member_kinds: &MemberKinds,
        root: &str,
        paths: &[&str],
    ) -> Vec<HostAnswer> {
        let loaded = loaded(&mut host, member_kinds, root);
        paths
            .iter()
            .map(|at| {
                host.answer(&loaded, &path(at))
                    .unwrap_or_else(|error| panic!("`{at}` can be asked: {error}"))
            })
            .collect()
    }

    fn no_kernel_kind(kernel: KernelKind) -> HostAnswer {
        HostAnswer::Failed(AnswerFailure::Instance(InstanceFailure::NoKernelKind {
            kernel,
        }))
    }

    /// On a host that supplies no kernel kind, a geometry member answers
    /// the description its unit evaluates to: `box` of `w`'s value three
    /// times, printed as `Display` prints that value (scenario G8, the
    /// member's half).
    #[test]
    fn a_geometry_member_answers_its_description_on_a_host_with_no_kernel() {
        let answered = answers(
            Host::new(),
            &MemberKinds::built(),
            "Block",
            &["Block.w", "Block.body"],
        );
        let HostAnswer::Value(w) = &answered[0] else {
            panic!("`Block.w` answers a value: {:?}", answered[0]);
        };
        let expected = GeometryDescription::operation("box", vec![w.clone(), w.clone(), w.clone()])
            .expect("`box` of three lengths is a description");
        assert_eq!(
            answered[1],
            HostAnswer::Value(Value::Geometry(expected)),
            "`Block.body`"
        );
        let HostAnswer::Value(Value::Geometry(body)) = &answered[1] else {
            unreachable!("asserted just above");
        };
        assert_eq!(body.to_string(), format!("box({w}, {w}, {w})"));
    }

    /// With no kind in the kernel slot, a shape member's `brep` and `mesh`
    /// are declared, and each answers `no-kind-supplied` naming the kernel
    /// child.
    #[test]
    fn a_shape_member_s_brep_and_mesh_answer_that_no_kernel_kind_is_supplied() {
        let answered = answers(
            Host::new(),
            &MemberKinds::built(),
            "Block",
            &["Block.body/brep", "Block.body/mesh"],
        );
        assert_eq!(
            answered,
            [
                no_kernel_kind(KernelKind::Brep),
                no_kernel_kind(KernelKind::Mesh)
            ]
        );
        assert_eq!(
            InstanceFailure::NoKernelKind {
                kernel: KernelKind::Mesh
            }
            .code(),
            "no-kind-supplied"
        );
    }

    /// A geometry member whose value is no shape description declares
    /// neither kernel child: here one with no value given, undefined.
    #[test]
    fn a_geometry_member_with_no_shape_declares_no_kernel_child() {
        let answered = answers(
            Host::new(),
            &MemberKinds::built(),
            "Bare",
            &["Bare.shell", "Bare.shell/brep", "Bare.shell/mesh"],
        );
        assert!(
            matches!(&answered[0], HostAnswer::Value(value) if value.is_undef()),
            "`Bare.shell` has no value given: {:?}",
            answered[0]
        );
        assert_eq!(answered[1..], [HostAnswer::Absent, HostAnswer::Absent]);
    }

    /// With a kind in the slot's `brep`, a shape member's `brep` is
    /// declared of that kind, bound the member's description as a
    /// constant; `mesh`, its slot empty, still answers that no kind is
    /// supplied.
    #[test]
    fn a_kind_in_the_slot_s_brep_is_declared_at_brep_bound_the_description() {
        let kinds =
            MemberKinds::built().with_kernel(KernelSlot::empty().with_brep(StandInRealize::ID));
        let answered = answers(
            Host::with_kind::<StandInRealize>(),
            &kinds,
            "Block",
            &["Block.body", "Block.body/brep", "Block.body/mesh"],
        );
        assert!(
            matches!(&answered[0], HostAnswer::Value(Value::Geometry(_))),
            "`Block.body` answers a description: {:?}",
            answered[0]
        );
        assert_eq!(answered[1], answered[0], "`Block.body/brep` is handed it");
        assert_eq!(answered[2], no_kernel_kind(KernelKind::Mesh));
    }

    /// On a host whose kernel slot is empty, a selector call over a shape
    /// answers the selector description of that call, printed as the call
    /// over the shape's printed description (plan 2's box-form FEA leaves
    /// rely on it); a selector declares no kernel child.
    #[test]
    fn a_selector_call_over_a_shape_answers_its_description_with_no_kernel() {
        let answered = answers(
            Host::new(),
            &MemberKinds::built(),
            "Sel",
            &["Sel.b", "Sel.f", "Sel.t", "Sel.f/brep", "Sel.t/mesh"],
        );
        let HostAnswer::Value(Value::Geometry(b)) = &answered[0] else {
            panic!("`Sel.b` answers a description: {:?}", answered[0]);
        };
        let calls = [
            ("Sel.f", SelectorKind::Face, "face", "root"),
            ("Sel.t", SelectorKind::Vertex, "vertex", "tip"),
        ];
        for ((at, kind, name, label), answer) in calls.into_iter().zip(&answered[1..3]) {
            let label = Value::String(label.to_string());
            let expected = GeometryDescription::selector_leaf(
                kind,
                name,
                vec![Value::Geometry(b.clone()), label.clone()],
            )
            .expect("a selector leaf over a shape is a description");
            assert_eq!(
                *answer,
                HostAnswer::Value(Value::Geometry(expected)),
                "`{at}`"
            );
            let HostAnswer::Value(Value::Geometry(answered)) = answer else {
                unreachable!("asserted just above");
            };
            assert_eq!(answered.to_string(), format!("{name}({b}, {label})"));
        }
        assert_eq!(answered[3..], [HostAnswer::Absent, HostAnswer::Absent]);
    }

    /// With a kind in the kernel slot for `volume`, `volume(body)` declares
    /// its call child below the cell at `/call[0]`, of that kind, bound the
    /// evaluated argument as a constant, and the cell answers what the
    /// child answers.
    #[test]
    fn a_call_the_slot_names_a_kind_for_is_answered_by_its_call_child() {
        let (host, kinds) = with_volume();
        let answered = answers(host, &kinds, "Vol", &["Vol.body", "Vol.v", "Vol.v/call[0]"]);
        let HostAnswer::Value(body) = &answered[0] else {
            panic!("`Vol.body` answers a description: {:?}", answered[0]);
        };
        assert!(matches!(body, Value::Geometry(_)), "`Vol.body`: {body:?}");
        assert_eq!(answered[1], HostAnswer::Value(marker(body)), "`Vol.v`");
        assert_eq!(answered[2], answered[1], "`Vol.v/call[0]`");
    }

    /// A shape member's `mesh` is passed its instance's tolerance class,
    /// which the member does not read: `Top.b.body`, of the module's
    /// 0.05 mm, and `Top.f.b.body`, below `Fine`'s 0.5 mm, share one run of
    /// the member's body, and each `mesh` is given its own instance's class.
    #[test]
    fn a_shape_member_s_mesh_is_passed_its_instance_s_class_which_the_member_does_not_read() {
        const CLASSES: &str = "#precision(0.05mm)\n\
                               structure def Block { let body = box(1mm, 1mm, 1mm) }\n\
                               structure def Fine { #precision(0.5mm)  sub b : Block }\n\
                               structure def Top { sub f : Fine  sub b : Block }\n";
        let kinds =
            MemberKinds::built().with_kernel(KernelSlot::empty().with_mesh(StandInMesh::ID));
        let mut host = Host::with_kind::<StandInMesh>();
        let loaded = host.load(
            &compiled(CLASSES),
            &kinds,
            &[in_entry("Top")],
            &Settings::default(),
        );
        let mut answer = |at: &str| {
            host.answer(&loaded, &path(at))
                .unwrap_or_else(|error| panic!("`{at}` can be asked: {error}"))
        };
        assert_eq!(answer("Top.b.body"), answer("Top.f.b.body"));
        assert_eq!(
            [answer("Top.b.body/mesh"), answer("Top.f.b.body/mesh")],
            [
                HostAnswer::Value(Value::length(5e-5)),
                HostAnswer::Value(Value::length(5e-4))
            ]
        );
        assert_eq!(host.body_runs().of_kind(GeometryMemberKind::ID.0), 1);
    }

    /// The call's answer does not depend on the order things are asked in.
    #[test]
    fn a_call_answers_alike_in_either_order_of_asking() {
        let (host, kinds) = with_volume();
        let call_first = answers(host, &kinds, "Vol", &["Vol.v", "Vol.body"]);
        let (host, kinds) = with_volume();
        let mut body_first = answers(host, &kinds, "Vol", &["Vol.body", "Vol.v"]);
        body_first.reverse();
        assert_eq!(call_first, body_first);
    }

    /// Two cells at two places whose calls are given equal arguments read
    /// call children of equal content: the child is declared by what the
    /// call is given alone (the two-places check, contract 5.4), so the
    /// core runs its body once for both.
    #[test]
    fn calls_given_equal_arguments_at_two_places_read_children_of_equal_content() {
        let (mut host, kinds) = with_volume();
        let loaded = loaded(&mut host, &kinds, "Twice");
        let a = host
            .value_at::<CallAnswer>(&loaded, &path("Twice.a.v/call[0]"))
            .expect("`Twice.a.v` declares its call child");
        let b = host
            .value_at::<CallAnswer>(&loaded, &path("Twice.b.v/call[0]"))
            .expect("`Twice.b.v` declares its call child");
        assert_eq!(a, b);
        assert_eq!(a.content(), b.content());
        assert_eq!(host.body_runs().of_kind(StandInVolume::ID.0), 1);
        assert_eq!(
            host.answer(&loaded, &path("Twice.a.v")),
            host.answer(&loaded, &path("Twice.b.v"))
        );
    }

    /// With the kernel slot empty, a call given a shape answers
    /// `no-kind-supplied`, naming the call, and declares no child: below the
    /// failed cell, its own failure is all there is to answer.
    #[test]
    fn a_call_the_slot_names_no_kind_for_answers_that_none_is_supplied() {
        let answered = answers(
            Host::new(),
            &MemberKinds::built(),
            "Vol",
            &["Vol.v", "Vol.v/call[0]"],
        );
        let unsupplied = no_kernel_kind(KernelKind::Call("volume".to_string()));
        assert_eq!(answered, [unsupplied.clone(), unsupplied]);
    }

    /// With the geometry member row emptied, the call's operand fails, so
    /// the cell is blocked by it: the call is never asked, and its kind
    /// never runs.
    #[test]
    fn a_call_whose_operand_fails_is_blocked_by_it_and_never_asked() {
        let (mut host, kinds) = with_volume();
        let kinds = kinds.without_row(MemberKind::GeometryMember);
        let loaded = loaded(&mut host, &kinds, "Vol");
        assert_eq!(
            host.answer(&loaded, &path("Vol.v")),
            Ok(HostAnswer::Failed(AnswerFailure::Blocked))
        );
        assert_eq!(host.body_runs().of_kind(StandInVolume::ID.0), 0);
    }

    /// A call whose operand is undefined declares no child, and the cell is
    /// undefined of the operand's class: a root's parameter with no value
    /// given, partial.
    #[test]
    fn a_call_whose_operand_is_undefined_is_undefined_of_its_class() {
        let (mut host, kinds) = with_volume();
        let loaded = loaded(&mut host, &kinds, "Hollow");
        let v = host
            .value_at::<CellResult>(&loaded, &path("Hollow.v"))
            .expect("`Hollow.v` answers a cell's result");
        assert!(v.value.is_undef(), "`Hollow.v`: {:?}", v.value);
        assert_eq!(
            v.undefined.as_ref().map(|undefined| undefined.class()),
            Some(Class::Partial)
        );
        assert_eq!(
            host.answer(&loaded, &path("Hollow.v/call[0]")),
            Ok(HostAnswer::Absent)
        );
        assert_eq!(host.body_runs().of_kind(StandInVolume::ID.0), 0);
    }
}
