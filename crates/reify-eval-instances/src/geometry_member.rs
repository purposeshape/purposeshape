#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use reify_core::InstancePath;
    use reify_eval_core::{Cx, Hash128, Kind, KindId, Produced, Ref};
    use reify_ir::{GeometryDescription, Value};

    use crate::cell_result::CellResult;
    use crate::core_seam;
    use crate::failure::{InstanceFailure, KernelKind};
    use crate::host::{AnswerFailure, Host, HostAnswer, Settings};
    use crate::kernel_slot::{DESCRIPTION, KernelSlot};
    use crate::member_kinds::MemberKinds;
    use crate::test_support::{compiled, in_entry};

    const SOURCE: &str = "structure def Block { param w : Length = 10mm  let body = box(w, w, w) }\n\
                          structure def Bare { param shell : Geometry }\n";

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

    /// The answers at `paths` of `SOURCE` loaded with a root at `root` on
    /// `host`, its members evaluated by `member_kinds`, asked in order.
    fn answers(
        mut host: Host,
        member_kinds: &MemberKinds,
        root: &str,
        paths: &[&str],
    ) -> Vec<HostAnswer> {
        let loaded = host.load(
            &compiled(SOURCE),
            member_kinds,
            &[in_entry(root)],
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
}
