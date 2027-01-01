//! The diagnostics every coordinate kind (`PointSupport`, `PointForce`,
//! `PointMass`) shares, each naming the kind it is about and labelled at the
//! target's construction site. What a kind does at its nodes is that kind's
//! own module's; semantics and limits: docs/notes/fea-point-supports.md.

use reify_compute_contract::PointTargetKind;
use reify_core::{Diagnostic, DiagnosticCode, DiagnosticLabel, SourceSpan};

use super::node_patch::{OffBody, PointTarget, check_on_body};

/// One `FeaPointOffBody` Error per target provably off the body (longest
/// tet edge `h_max`), labelled at the target's span.
pub(crate) fn off_body_errors<'a>(
    targets: impl IntoIterator<Item = (PointTargetKind, &'a PointTarget)>,
    coords: &[[f64; 3]],
    h_max: f64,
) -> Vec<Diagnostic> {
    targets
        .into_iter()
        .filter_map(|(kind, target)| {
            let OffBody {
                at,
                nearest_distance,
                h_max,
            } = check_on_body(target, coords, h_max).err()?;
            let message = format!(
                "{} at {at:?} m lies off the body: its nearest mesh node is \
                 {nearest_distance:.6} m away, farther than the longest element edge \
                 h_max = {h_max:.6} m",
                kind.stdlib_name()
            );
            Some(labelled(
                Diagnostic::error(message).with_code(DiagnosticCode::FeaPointOffBody),
                target.span,
            ))
        })
        .collect()
}

/// The distinct stdlib names of `kinds`, in their order of first appearance,
/// as a diagnostic lists them: `PointSupport, PointForce`.
pub(crate) fn kind_names(kinds: impl IntoIterator<Item = PointTargetKind>) -> String {
    let mut names: Vec<&str> = Vec::new();
    for kind in kinds {
        let name = kind.stdlib_name();
        if !names.contains(&name) {
            names.push(name);
        }
    }
    names.join(", ")
}

/// `diagnostic`, labelled with its own message at `span` when there is one.
pub(crate) fn labelled(diagnostic: Diagnostic, span: Option<SourceSpan>) -> Diagnostic {
    match span {
        Some(span) => {
            let message = diagnostic.message.clone();
            diagnostic.with_label(DiagnosticLabel::new(span, message))
        }
        None => diagnostic,
    }
}

#[cfg(test)]
mod tests {
    use reify_core::Severity;

    use super::*;
    use crate::compute_targets::node_patch::max_tet_edge_length;
    use crate::compute_targets::node_patch::test_mesh::freudenthal_row;

    fn target(at: [f64; 3], radius: f64, span: Option<SourceSpan>) -> PointTarget {
        PointTarget { at, radius, span }
    }

    #[test]
    fn off_body_errors_are_one_coded_error_per_off_body_point() {
        let (cube, tets) = freudenthal_row(1);
        let h_max = max_tet_edge_length(&cube, &tets);
        let span = SourceSpan::new(12, 48);
        let on_body = target([0.5, 0.5, 0.5], 0.0, None);
        let off_body = target([0.5, 0.5, 11.0], 0.0, Some(span));
        let errors = off_body_errors(
            [
                (PointTargetKind::Support, &on_body),
                (PointTargetKind::Support, &off_body),
            ],
            &cube,
            h_max,
        );
        let [error] = errors.as_slice() else {
            panic!("expected exactly one off-body Error, got {errors:?}");
        };
        assert_eq!(error.severity, Severity::Error, "{error:?}");
        assert_eq!(
            error.code,
            Some(DiagnosticCode::FeaPointOffBody),
            "{error:?}"
        );
        for needle in ["PointSupport", "[0.5, 0.5, 11.0]", "10.024969", "1.732051"] {
            assert!(
                error.message.contains(needle),
                "the message must name {needle:?}: {:?}",
                error.message
            );
        }
        assert!(
            error.labels.iter().any(|label| label.span == span),
            "the error is labelled at the off-body point's span: {error:?}"
        );
        assert!(off_body_errors([(PointTargetKind::Support, &on_body)], &cube, h_max).is_empty());
    }
}
