//! A single sub's placement, `sub b : T at pose` (PRD 5.2): the unit of
//! its pose, compiled in the sub's own scope with no expected type, as the
//! existing compile compiles it, or, written `at auto`, an unknown of the
//! declarer, which has no unit; the seed parameters of `at auto(..)` are
//! the solve's (#10610) and are not lowered here. A list or keyed sub is
//! placed per element, which is out of scope, so `at` on one is an error.

use reify_ast::SubDecl;
use reify_core::{Diagnostic, DiagnosticCode, DiagnosticLabel};

use crate::table_collections::list_or_keyed;
use crate::unit::{Reader, UnitScope, UnitSink};
use crate::unit_id::UnitId;
use crate::written_auto::is_auto;

/// Where a single sub is placed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum At {
    /// At the value of its pose, this unit; `None` where no unit is built,
    /// at or below an alternative.
    Pose(Option<UnitId>),
    /// Where the solve decides: an unknown of the declarer.
    Auto,
}

/// Where `sub` is placed, its pose compiled in `own` when there is one, in
/// the braces of the sub `braces_of` when given; `None` for a sub written
/// with no `at`, and for a list or keyed one, which is reported.
pub(crate) fn lower(
    sub: &SubDecl,
    own: Option<&UnitScope<'_, '_>>,
    braces_of: Option<&str>,
    diagnostics: &mut Vec<Diagnostic>,
    sink: &mut UnitSink,
) -> Option<At> {
    let pose = sub.pose_expr.as_ref()?;
    if list_or_keyed(sub).is_some() {
        diagnostics.push(
            Diagnostic::error(
                "'at' placement is not supported on collection subs; per-element placement is \
                 out of scope in v1",
            )
            .with_code(DiagnosticCode::AtOnCollectionSub)
            .with_label(DiagnosticLabel::new(
                pose.span,
                "'at' not allowed on collection sub",
            )),
        );
        return None;
    }
    if is_auto(pose) {
        return Some(At::Auto);
    }
    let reader = Reader::Placement(sub.name.clone()).written_in(braces_of);
    Some(At::Pose(
        own.map(|own| own.unit(pose, None, reader, diagnostics, sink)),
    ))
}
