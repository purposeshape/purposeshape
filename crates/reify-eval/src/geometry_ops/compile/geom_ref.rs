//! `GeomRef` resolution for the sweep family's profile and path references,
//! and the interim refusal for a let-constructed instance's geometry member,
//! which `compile_geometry_op_in`'s own resolver shares.

use std::collections::HashMap;

use reify_ir::GeometryHandleId;

pub(super) fn resolve_geom_ref_impl(
    r: &reify_compiler::GeomRef,
    step_handles: &[GeometryHandleId],
    named_steps: &HashMap<String, reify_ir::KernelHandle>,
) -> Result<GeometryHandleId, String> {
    match r {
        reify_compiler::GeomRef::Step(idx) => step_handles
            .get(*idx)
            .copied()
            .filter(|h| *h != GeometryHandleId::INVALID)
            .ok_or_else(|| {
                format!(
                    "unresolvable GeomRef::Step({}) — index out of bounds or INVALID handle",
                    idx
                )
            }),
        reify_compiler::GeomRef::Sub(name) => {
            debug_assert!(
                name.matches('.').count() <= 1
                    && !name.starts_with('.')
                    && !name.ends_with('.'),
                "GeomRef::Sub key '{}' is malformed: must be bare (0 dots, \
                 sibling realization) or compound (exactly 1 dot 'sub.member', \
                 cross-sub reference)",
                name
            );
            named_steps
                .get(name)
                .map(|kh| kh.id)
                .filter(|h| *h != GeometryHandleId::INVALID)
                .ok_or_else(|| {
                    format!(
                        "unresolvable GeomRef::Sub('{}') — no such named sub-reference in scope",
                        name
                    )
                })
        }
        // TODO(#5426): per-instance lazy realization (PRD uniform-member-access M3) resolves this endpoint.
        reify_compiler::GeomRef::InstanceMember(m) => Err(instance_member_not_yet_realized(m)),
    }
}

/// The loud interim refusal for an instance geometry member: the compiler
/// accepts it in geometry position, but nothing realizes it yet. An `Err`, so
/// the caller reports exactly one Error — never a panic or a fabricated handle.
pub(super) fn instance_member_not_yet_realized(m: &reify_compiler::InstanceMemberRef) -> String {
    format!(
        "geometry member '{}' of let-constructed instance '{}' cannot be realized yet — \
         instance geometry members are accepted in geometry position but not yet realized",
        m.member,
        m.instance_path.join(".")
    )
}
