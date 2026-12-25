//! What a coordinate-addressed `PointSupport` (task 7189) restrains and how
//! its failures read: the DOFs its patch pins, the rigid-body modes the point
//! supports leave free, and the coded diagnostics that name the kind.
//! Resolving its `at` to mesh nodes is the kind-agnostic
//! [`node_patch`](super::node_patch)'s job; both the static and modal solve
//! paths share this definition. Semantics and limits:
//! docs/notes/fea-point-supports.md.

use std::collections::BTreeSet;

use reify_core::{Diagnostic, DiagnosticCode, DiagnosticLabel, SourceSpan};
use reify_solver_elastic::{FeaDiagnosticDetail, PointTargetKind};

use super::node_patch::{OffBody, PointTarget, check_on_body, distance2, patch_nodes};

/// The stdlib structure a [`PointTarget`] is decoded from, as its
/// diagnostics name it. Derived from the contract's
/// [`reify_compute_contract::PointTargetKind::stdlib_name`], so the name has
/// one home for the decoder, the diagnostics and the structured payload a
/// front end reads.
pub(crate) const POINT_SUPPORT: &str =
    reify_compute_contract::PointTargetKind::Support.stdlib_name();

/// The three translational DOFs of every node in the union of the targets'
/// patches, sorted and duplicate-free (Dirichlet elimination requires both).
pub(crate) fn point_support_dofs(targets: &[PointTarget], coords: &[[f64; 3]]) -> Vec<usize> {
    let nodes: BTreeSet<usize> = targets
        .iter()
        .flat_map(|target| patch_nodes(target, coords))
        .collect();
    nodes
        .into_iter()
        .flat_map(|n| [3 * n, 3 * n + 1, 3 * n + 2])
        .collect()
}

/// Where each `PointSupport` resolved on the solved mesh `coords`
/// (coordinate-target-fea ζ #8252): one `FeaPointTargetResolved` Info, labelled
/// at the target's span, and the matching solver-neutral
/// [`FeaDiagnosticDetail::PointTargetResolved`] payload per `(index, target)`,
/// in the order given. `index` is the target's 0-based position in its solve's
/// supports list. The patch is [`patch_nodes`]'s, over the order-correct node
/// set the Dirichlet BCs use, and the centroid is the arithmetic mean of its
/// nodes: the resolved node itself for a radius-0 target. The Info prints
/// both points through [`millimetres`]; the payload keeps full SI precision.
pub(crate) fn resolution_reports(
    points: &[(usize, PointTarget)],
    coords: &[[f64; 3]],
) -> Vec<(Diagnostic, FeaDiagnosticDetail)> {
    points
        .iter()
        .map(|(index, target)| {
            let index = *index;
            let nodes = patch_nodes(target, coords);
            let node_count = nodes.len();
            let centroid: [f64; 3] = std::array::from_fn(|k| {
                nodes.iter().map(|&n| coords[n][k]).sum::<f64>() / node_count as f64
            });
            let noun = if node_count == 1 {
                "mesh node"
            } else {
                "mesh nodes"
            };
            let message = format!(
                "{POINT_SUPPORT} #{index} at {at} resolved to {node_count} {noun}, \
                 centroid {centroid}",
                at = millimetres(target.at),
                centroid = millimetres(centroid),
            );
            let info = labelled(
                Diagnostic::info(message).with_code(DiagnosticCode::FeaPointTargetResolved),
                target.span,
            );
            let detail = FeaDiagnosticDetail::PointTargetResolved {
                kind: PointTargetKind::Support,
                index,
                node_count,
                centroid,
            };
            (info, detail)
        })
        .collect()
}

/// The SI point `p` as a user reads it in a diagnostic: millimetres at a
/// fixed 3 decimals, e.g. `[250.000, 148.148, 6.000] mm`, so a computed
/// lattice coordinate prints without its full binary expansion. A negative
/// zero prints as `0.000`.
fn millimetres(p: [f64; 3]) -> String {
    let [x, y, z] = p.map(|metres| metres * 1e3 + 0.0);
    format!("[{x:.3}, {y:.3}, {z:.3}] mm")
}

/// One `FeaPointOffBody` Error per target provably off the body (longest
/// tet edge `h_max`), labelled at the target's span.
pub(crate) fn off_body_errors(
    targets: &[PointTarget],
    coords: &[[f64; 3]],
    h_max: f64,
) -> Vec<Diagnostic> {
    targets
        .iter()
        .filter_map(|target| {
            let OffBody {
                at,
                nearest_distance,
                h_max,
            } = check_on_body(target, coords, h_max).err()?;
            let message = format!(
                "{POINT_SUPPORT} at {at:?} m lies off the body: its nearest mesh node is \
                 {nearest_distance:.6} m away, farther than the longest element edge \
                 h_max = {h_max:.6} m"
            );
            Some(labelled(
                Diagnostic::error(message).with_code(DiagnosticCode::FeaPointOffBody),
                target.span,
            ))
        })
        .collect()
}

/// The `FeaPointSupportsUnderRestrained` Error when the targets alone leave
/// rigid-body modes of the body free (a singular stiffness the solver cannot
/// take), labelled at the first target's span; `None` when they hold it.
pub(crate) fn rigid_restraint_error(
    targets: &[PointTarget],
    coords: &[[f64; 3]],
) -> Option<Diagnostic> {
    let free = unrestrained_rigid_body_modes(coords, &point_support_dofs(targets, coords));
    if free == 0 {
        return None;
    }
    let message = format!(
        "{POINT_SUPPORT}s alone leave {free} rigid-body mode(s) of the body unrestrained, \
         so its stiffness is singular: pin at least 3 non-collinear points or add a face \
         support"
    );
    Some(labelled(
        Diagnostic::error(message).with_code(DiagnosticCode::FeaPointSupportsUnderRestrained),
        targets.first().and_then(|target| target.span),
    ))
}

/// `diagnostic`, labelled with its own message at `span` when there is one.
fn labelled(diagnostic: Diagnostic, span: Option<SourceSpan>) -> Diagnostic {
    match span {
        Some(span) => {
            let message = diagnostic.message.clone();
            diagnostic.with_label(DiagnosticLabel::new(span, message))
        }
        None => diagnostic,
    }
}

/// How many of the 6 rigid-body motions leave every DOF in `dofs` (node
/// `dof / 3`, axis `dof % 3`) at zero: 6 − rank of the rigid-mode Gram matrix
/// over those DOFs, computed in centred, length-normalised coordinates.
pub(crate) fn unrestrained_rigid_body_modes(coords: &[[f64; 3]], dofs: &[usize]) -> usize {
    if dofs.is_empty() {
        return 6;
    }
    let (centre, scale) = centre_and_scale(coords, dofs);
    let mut gram = faer::Mat::<f64>::zeros(6, 6);
    for &dof in dofs {
        let (node, axis) = (dof / 3, dof % 3);
        let q: [f64; 3] = std::array::from_fn(|k| (coords[node][k] - centre[k]) / scale);
        let row = rigid_mode_row(q, axis);
        for i in 0..6 {
            for j in 0..6 {
                gram[(i, j)] += row[i] * row[j];
            }
        }
    }
    let Ok(eigenvalues) = gram.self_adjoint_eigenvalues(faer::Side::Lower) else {
        return 6; // fail closed: an unsolvable Gram establishes no restraint
    };
    let largest = eigenvalues
        .iter()
        .copied()
        .fold(f64::MIN_POSITIVE, f64::max);
    eigenvalues.iter().filter(|&&l| l < 1e-10 * largest).count()
}

/// Component `axis` of the displacement each rigid mode (3 translations, then
/// rotations about x, y, z) produces at the normalised position `q`.
fn rigid_mode_row(q: [f64; 3], axis: usize) -> [f64; 6] {
    let mut row = [0.0; 6];
    row[axis] = 1.0;
    for k in 0..3 {
        let mut e = [0.0; 3];
        e[k] = 1.0;
        row[3 + k] = cross(e, q)[axis];
    }
    row
}

fn centre_and_scale(coords: &[[f64; 3]], dofs: &[usize]) -> ([f64; 3], f64) {
    let nodes: BTreeSet<usize> = dofs.iter().map(|dof| dof / 3).collect();
    let count = nodes.len() as f64;
    let centre: [f64; 3] =
        std::array::from_fn(|k| nodes.iter().map(|&n| coords[n][k]).sum::<f64>() / count);
    let scale = nodes
        .iter()
        .map(|&n| distance2(&coords[n], &centre).sqrt())
        .fold(0.0, f64::max);
    (centre, if scale > 0.0 { scale } else { 1.0 })
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

#[cfg(test)]
mod tests {
    use reify_core::{Diagnostic, DiagnosticCode, Severity, SourceSpan};

    use super::*;
    use crate::compute_targets::node_patch::max_tet_edge_length;
    use crate::compute_targets::node_patch::test_mesh::freudenthal_row;

    fn target(at: [f64; 3], radius: f64) -> PointTarget {
        PointTarget {
            at,
            radius,
            span: None,
        }
    }

    fn spanned(at: [f64; 3], span: SourceSpan) -> PointTarget {
        PointTarget {
            at,
            radius: 0.0,
            span: Some(span),
        }
    }

    fn xyz(nodes: &[usize]) -> Vec<usize> {
        nodes
            .iter()
            .flat_map(|&n| [3 * n, 3 * n + 1, 3 * n + 2])
            .collect()
    }

    /// `diagnostic` is an Error carrying `code`, whose message names every
    /// one of `needles`.
    fn assert_coded_error(diagnostic: &Diagnostic, code: DiagnosticCode, needles: &[&str]) {
        assert_eq!(diagnostic.severity, Severity::Error, "{diagnostic:?}");
        assert_eq!(diagnostic.code, Some(code), "{diagnostic:?}");
        for needle in needles {
            assert!(
                diagnostic.message.contains(needle),
                "the message must name {needle:?}: {:?}",
                diagnostic.message
            );
        }
    }

    // ── point_support_dofs ──────────────────────────────────────────────────

    #[test]
    fn point_support_dofs_are_the_sorted_union_of_patch_nodes_times_three() {
        let (row, _) = freudenthal_row(2);
        let targets = [target([0.0, 0.0, 0.0], 1.0), target([1.0, 0.0, 0.0], 0.0)];
        assert_eq!(point_support_dofs(&targets, &row), xyz(&[0, 1, 3, 6]));
    }

    // ── off_body_errors ─────────────────────────────────────────────────────

    #[test]
    fn off_body_errors_are_one_coded_error_per_off_body_point() {
        let (cube, tets) = freudenthal_row(1);
        let h_max = max_tet_edge_length(&cube, &tets);
        let span = SourceSpan::new(12, 48);
        let errors = off_body_errors(
            &[
                target([0.5, 0.5, 0.5], 0.0),
                spanned([0.5, 0.5, 11.0], span),
            ],
            &cube,
            h_max,
        );
        let [error] = errors.as_slice() else {
            panic!("expected exactly one off-body Error, got {errors:?}");
        };
        assert_coded_error(
            error,
            DiagnosticCode::FeaPointOffBody,
            &["PointSupport", "[0.5, 0.5, 11.0]", "10.024969", "1.732051"],
        );
        assert!(
            error.labels.iter().any(|label| label.span == span),
            "the error is labelled at the off-body point's span: {error:?}"
        );
        assert!(off_body_errors(&[target([0.5, 0.5, 0.5], 0.0)], &cube, h_max).is_empty());
    }

    // ── unrestrained_rigid_body_modes / rigid_restraint_error ───────────────

    #[test]
    fn rigid_body_modes_left_by_pinned_node_sets_are_exact() {
        let (cube, _) = freudenthal_row(1);
        let (row, _) = freudenthal_row(2);
        assert_eq!(unrestrained_rigid_body_modes(&cube, &[]), 6);
        assert_eq!(unrestrained_rigid_body_modes(&cube, &xyz(&[0])), 3);
        assert_eq!(unrestrained_rigid_body_modes(&cube, &xyz(&[0, 7])), 1);
        assert_eq!(unrestrained_rigid_body_modes(&row, &xyz(&[0, 1, 2])), 1);
        assert_eq!(unrestrained_rigid_body_modes(&cube, &xyz(&[0, 1, 3])), 0);
        assert_eq!(unrestrained_rigid_body_modes(&cube, &xyz(&[0, 1, 2, 3])), 0);
    }

    #[test]
    fn z_only_pins_leave_both_in_plane_translations_and_the_spin() {
        let (cube, _) = freudenthal_row(1);
        let z_dofs: Vec<usize> = [0, 1, 3].iter().map(|&n| 3 * n + 2).collect();
        assert_eq!(unrestrained_rigid_body_modes(&cube, &z_dofs), 3);
    }

    #[test]
    fn three_non_collinear_points_restrain_every_rigid_body_mode() {
        let (cube, _) = freudenthal_row(1);
        let points = [
            target([0.0, 0.0, 0.0], 0.0),
            target([1.0, 0.0, 0.0], 0.0),
            target([0.0, 1.0, 0.0], 0.0),
        ];
        let error = rigid_restraint_error(&points, &cube);
        assert!(error.is_none(), "{error:?}");
    }

    #[test]
    fn two_collinear_points_are_a_coded_under_restraint_error() {
        let (cube, _) = freudenthal_row(1);
        let first = SourceSpan::new(3, 30);
        let points = [
            spanned([0.0, 0.0, 0.0], first),
            target([1.0, 1.0, 1.0], 0.0),
        ];
        let error = rigid_restraint_error(&points, &cube)
            .expect("two points leave the spin about their axis free");
        assert_coded_error(
            &error,
            DiagnosticCode::FeaPointSupportsUnderRestrained,
            &["1 rigid-body"],
        );
        assert!(
            error.labels.iter().any(|label| label.span == first),
            "the error is labelled at the first point's span: {error:?}"
        );
    }

    // ── resolution_reports (coordinate-target-fea ζ #8252) ──────────────────

    use reify_solver_elastic::{FeaDiagnosticDetail, PointTargetKind};

    /// The `(Info, payload)` pair's Info is coded `FeaPointTargetResolved`
    /// and its message names every one of `needles`.
    fn assert_coded_info(diagnostic: &Diagnostic, needles: &[&str]) {
        assert_eq!(diagnostic.severity, Severity::Info, "{diagnostic:?}");
        assert_eq!(
            diagnostic.code,
            Some(DiagnosticCode::FeaPointTargetResolved),
            "{diagnostic:?}"
        );
        for needle in needles {
            assert!(
                diagnostic.message.contains(needle),
                "the message must name {needle:?}: {:?}",
                diagnostic.message
            );
        }
    }

    #[test]
    fn resolution_reports_are_one_coded_info_and_payload_per_target_in_order() {
        let (row, _) = freudenthal_row(2);
        let span = SourceSpan::new(5, 40);
        let on_node = spanned([1.0, 0.0, 0.0], span);
        let off_node = target([1.9, 0.9, 0.2], 0.0);
        let reports = resolution_reports(&[(1, on_node), (3, off_node)], &row);
        let [(first_info, first), (second_info, second)] = reports.as_slice() else {
            panic!("expected one report per target, got {reports:?}");
        };

        assert_coded_info(
            first_info,
            &[
                "PointSupport #1",
                "[1000.000, 0.000, 0.000] mm",
                "1 mesh node",
            ],
        );
        assert!(
            first_info.labels.iter().any(|label| label.span == span),
            "the Info is labelled at the target's span: {first_info:?}"
        );
        assert_eq!(
            *first,
            FeaDiagnosticDetail::PointTargetResolved {
                kind: PointTargetKind::Support,
                index: 1,
                node_count: 1,
                centroid: [1.0, 0.0, 0.0],
            }
        );

        // Radius 0 off a node: the patch is the nearest node, (2, 1, 0).
        assert_coded_info(
            second_info,
            &[
                "PointSupport #3",
                "at [1900.000, 900.000, 200.000] mm",
                "1 mesh node",
                "centroid [2000.000, 1000.000, 0.000] mm",
            ],
        );
        assert_eq!(
            *second,
            FeaDiagnosticDetail::PointTargetResolved {
                kind: PointTargetKind::Support,
                index: 3,
                node_count: 1,
                centroid: [2.0, 1.0, 0.0],
            }
        );
    }

    #[test]
    fn a_radius_patch_reports_its_node_count_and_the_mean_of_its_coordinates() {
        let (row, _) = freudenthal_row(2);
        let patch = target([0.0, 0.0, 0.0], 1.0);
        let expected_nodes = patch_nodes(&patch, &row);
        assert_eq!(
            expected_nodes,
            vec![0, 1, 3, 6],
            "the origin's unit-radius patch"
        );
        let reports = resolution_reports(&[(0, patch)], &row);
        let [(info, detail)] = reports.as_slice() else {
            panic!("expected one report, got {reports:?}");
        };
        assert_coded_info(
            info,
            &[
                "PointSupport #0",
                "4 mesh nodes",
                "centroid [250.000, 250.000, 250.000] mm",
            ],
        );
        assert_eq!(
            *detail,
            FeaDiagnosticDetail::PointTargetResolved {
                kind: PointTargetKind::Support,
                index: 0,
                node_count: expected_nodes.len(),
                centroid: [0.25, 0.25, 0.25],
            }
        );
    }

    #[test]
    fn no_targets_report_nothing() {
        let (row, _) = freudenthal_row(1);
        assert!(resolution_reports(&[], &row).is_empty());
    }

    #[test]
    fn millimetres_prints_fixed_three_decimals_and_no_negative_zero() {
        // A P2 lattice coordinate, 0.8·5/27 m, and a negative zero.
        assert_eq!(
            millimetres([0.25, 0.8 * 5.0 / 27.0, -0.0]),
            "[250.000, 148.148, 0.000] mm"
        );
        assert_eq!(
            millimetres([-0.0125, 1.0, 0.006]),
            "[-12.500, 1000.000, 6.000] mm"
        );
    }
}
