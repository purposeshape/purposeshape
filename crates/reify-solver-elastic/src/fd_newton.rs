//! One Newton step on an anchored membrane's force balance `D(x)·x = 0`.
//!
//! The plain anchored fixed point (`crate::form_find`) solves that balance with
//! the force-density matrix `D` frozen at the current geometry. Its error
//! shrinks by `1 − μ` per iteration, for the eigenvalues `μ` of `D⁻¹·J`, where
//! `J` is the derivative of `D(x)·x` on the free rows. Sliding a node along a
//! membrane is barely resisted: a tube of 12 nodes around and 12 bands between
//! unit rings 1 apart has one mode per free node with `μ` near 0.002, so the
//! plain iteration needs thousands of solves. Newton's step solves with `J`
//! itself: `D`, plus how the stencil weights change with the geometry.

use faer::linalg::solvers::Solve;
use faer::sparse::{SparseColMat, Triplet};
use faer::{Mat, Side};

/// How far a corner coordinate moves each way to difference its triangle's
/// local matrix, as a fraction of the triangle's shortest altitude. The
/// tangent's relative error is then about the square of this, 1e-10. An error
/// there slows Newton's convergence and cannot move the form it converges to,
/// because the caller's stop test judges the exact force balance.
const DIFFERENCE_STEP: f64 = 1e-5;

/// How far two corners of a triangle may move relative to each other in a
/// trusted step, as a fraction of the triangle's shortest altitude before it.
///
/// Below 1, no triangle can flatten at any point of the step: a flattened
/// triangle has no extent across its line, so along some direction in the
/// original plane, where the corners were at least the shortest altitude apart,
/// two of them must have closed that whole distance. The margin below 1 keeps
/// the stepped triangles well away from flat, where the weights diverge.
const MAX_RELATIVE_CORNER_MOTION: f64 = 0.5;

/// The geometry one Newton step from `nodes` towards `D(x)·x = 0` on the rows of
/// `free_indices`, or `None` when the step is not to be trusted.
///
/// `d` is the force-density matrix assembled at `nodes`. `local_matrix(t, corners)`
/// is the contribution of `surfaces[t]` to it at the given corner positions,
/// rows and columns in corner order; it depends on their differences only, and
/// is `None` where the triangle has no such matrix.
///
/// A step is untrusted when:
/// - the tangent's symmetric part is not positive definite. Newton's step heads
///   for any equilibrium, the unstable neck of a tube as readily as its stable
///   form; where the tangent has a negative mode, the plain step would leave such
///   an equilibrium, so the plain step decides there;
/// - the tangent system has no solution;
/// - it distorts a triangle too far for its linearisation to hold
///   ([`MAX_RELATIVE_CORNER_MOTION`]).
pub(crate) fn newton_step(
    d: &Mat<f64>,
    surfaces: &[(usize, usize, usize)],
    local_matrix: impl Fn(usize, [[f64; 3]; 3]) -> Option<[[f64; 3]; 3]>,
    nodes: &[[f64; 3]],
    free_indices: &[usize],
) -> Option<Vec<[f64; 3]>> {
    // Unknown `3·f + axis` is a coordinate of the free node `free_indices[f]`.
    let unknowns = 3 * free_indices.len();
    let mut free_position = vec![None; nodes.len()];
    for (f, &node) in free_indices.iter().enumerate() {
        free_position[node] = Some(f);
    }

    // The plain step's part of the tangent, `D` on each axis, and the
    // right-hand side `−D·x`.
    let mut tangent = Vec::new();
    let mut shift = Mat::<f64>::zeros(unknowns, 1);
    for (row, &i) in free_indices.iter().enumerate() {
        for (j, x) in nodes.iter().enumerate() {
            let d_ij = d[(i, j)];
            if d_ij == 0.0 {
                continue;
            }
            for axis in 0..3 {
                shift[(3 * row + axis, 0)] -= d_ij * x[axis];
                if let Some(col) = free_position[j] {
                    tangent.push(Triplet::new(3 * row + axis, 3 * col + axis, d_ij));
                }
            }
        }
    }
    for (t, &(i, j, k)) in surfaces.iter().enumerate() {
        let corners = [i, j, k];
        push_weight_change(
            &mut tangent,
            |moved| local_matrix(t, moved),
            corners.map(|n| nodes[n]),
            corners.map(|n| free_position[n]),
        )?;
    }

    if !is_symmetric_part_positive_definite(&tangent, unknowns) {
        return None;
    }
    // LU, not that Cholesky factor: an anisotropic stencil's tangent is not
    // symmetric.
    SparseColMat::<usize, f64>::try_new_from_triplets(unknowns, unknowns, &tangent)
        .ok()?
        .sp_lu()
        .ok()?
        .solve_in_place(&mut shift);

    let shift_of = |node: usize| match free_position[node] {
        Some(f) => [
            shift[(3 * f, 0)],
            shift[(3 * f + 1, 0)],
            shift[(3 * f + 2, 0)],
        ],
        None => [0.0; 3],
    };
    // `all(.. <= ..)`, so that a NaN shift is untrusted.
    let trusted = surfaces.iter().all(|&(i, j, k)| {
        let room = MAX_RELATIVE_CORNER_MOTION * shortest_altitude([nodes[i], nodes[j], nodes[k]]);
        [(i, j), (j, k), (k, i)]
            .into_iter()
            .all(|(a, b)| norm(sub(shift_of(a), shift_of(b))) <= room)
    });
    trusted.then(|| {
        nodes
            .iter()
            .enumerate()
            .map(|(node, x)| {
                let s = shift_of(node);
                [x[0] + s[0], x[1] + s[1], x[2] + s[2]]
            })
            .collect()
    })
}

/// Push one triangle's `(∂L/∂x)·x`, the net force its changing weights add as its
/// free corners move, onto the tangent's triplets. `free_position` gives each
/// corner's place among the free nodes. `None` where a corner's difference step
/// leaves the triangle without a local matrix.
fn push_weight_change(
    tangent: &mut Vec<Triplet<usize, usize, f64>>,
    local_matrix: impl Fn([[f64; 3]; 3]) -> Option<[[f64; 3]; 3]>,
    corners: [[f64; 3]; 3],
    free_position: [Option<usize>; 3],
) -> Option<()> {
    // The rows of a local matrix sum to zero, so the origin is free: at corner 0
    // the coordinates are of the triangle's own size, and so are their roundings.
    let x = corners.map(|corner| sub(corner, corners[0]));
    let h = DIFFERENCE_STEP * shortest_altitude(x);
    let free_corners = || (0..3).filter_map(|a| free_position[a].map(|f| (a, f)));
    for (b, col) in free_corners() {
        for c in 0..3 {
            let moved_by = |offset: f64| {
                let mut moved = x;
                moved[b][c] += offset;
                local_matrix(moved).map(|l| (moved[b][c], l))
            };
            let (above, l_above) = moved_by(h)?;
            let (below, l_below) = moved_by(-h)?;
            let width = above - below;
            for (a, row) in free_corners() {
                let mut force_change = [0.0; 3];
                for (m, corner) in x.iter().enumerate() {
                    let weight_change = (l_above[a][m] - l_below[a][m]) / width;
                    for (force, coordinate) in force_change.iter_mut().zip(corner) {
                        *force += weight_change * coordinate;
                    }
                }
                for (r, force) in force_change.into_iter().enumerate() {
                    tangent.push(Triplet::new(3 * row + r, 3 * col + c, force));
                }
            }
        }
    }
    Some(())
}

/// Whether `J + Jᵀ` is positive definite, for the `n×n` matrix `J` whose entries
/// are the sums of `triplets`: exactly when its Cholesky factorization exists.
fn is_symmetric_part_positive_definite(triplets: &[Triplet<usize, usize, f64>], n: usize) -> bool {
    let twice_symmetric_part: Vec<_> = triplets
        .iter()
        .flat_map(|t| {
            [
                Triplet::new(t.row, t.col, t.val),
                Triplet::new(t.col, t.row, t.val),
            ]
        })
        .collect();
    SparseColMat::<usize, f64>::try_new_from_triplets(n, n, &twice_symmetric_part)
        .is_ok_and(|m| m.sp_cholesky(Side::Lower).is_ok())
}

/// The shortest altitude of a triangle, `2·Area` over its longest edge.
fn shortest_altitude([a, b, c]: [[f64; 3]; 3]) -> f64 {
    let (ab, ac) = (sub(b, a), sub(c, a));
    let two_area = norm([
        ab[1] * ac[2] - ab[2] * ac[1],
        ab[2] * ac[0] - ab[0] * ac[2],
        ab[0] * ac[1] - ab[1] * ac[0],
    ]);
    two_area / norm(ab).max(norm(ac)).max(norm(sub(c, b)))
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn norm(v: [f64; 3]) -> f64 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;
    use reify_test_support::tensegrity_fixtures::catenoid_tube;

    fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
        a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
    }

    /// A unit-stress membrane triangle's local matrix: each edge pulls its ends
    /// together with half the cotangent of the angle facing it.
    fn cotangent_matrix(corners: [[f64; 3]; 3]) -> [[f64; 3]; 3] {
        let mut l = [[0.0; 3]; 3];
        for apex in 0..3 {
            let (a, b) = ((apex + 1) % 3, (apex + 2) % 3);
            let u = sub(corners[a], corners[apex]);
            let v = sub(corners[b], corners[apex]);
            let two_area = (dot(u, u) * dot(v, v) - dot(u, v) * dot(u, v)).sqrt();
            let weight = 0.5 * dot(u, v) / two_area;
            l[a][a] += weight;
            l[b][b] += weight;
            l[a][b] -= weight;
            l[b][a] -= weight;
        }
        l
    }

    /// Newton's step squares a small error, and only a right tangent makes it do
    /// so: one that is 10 % off leaves an error of the displacement's own order.
    ///
    /// The membrane is a square tube: two anchored squares `2h` apart with their
    /// corners 1 from the axis, and a free square midway with its corners `r` from
    /// it. The area is proportional to `(1 + r)·√(h² + (1 − r)²/2)`, stationary
    /// where `r·(1 − r) = h²`, so `h² = 3/16` puts the stable form at `r = 3/4`.
    /// Each triangle's stress grows with its first edge and is 1 at that form,
    /// which leaves the form alone but makes the tangent unsymmetric, as an
    /// anisotropic stencil's is.
    #[test]
    fn a_step_from_beside_an_equilibrium_squares_the_error() {
        let tube = catenoid_tube(4, 2, 0.0);
        let half_height = 3.0_f64.sqrt() / 4.0;
        let equilibrium: Vec<[f64; 3]> = (0..3)
            .flat_map(|ring| {
                let r = if ring == 1 { 0.75 } else { 1.0 };
                let z = half_height * (ring as f64 - 1.0);
                [[r, 0.0, z], [0.0, r, z], [-r, 0.0, z], [0.0, -r, z]]
            })
            .collect();
        let local_matrix = |t: usize, corners: [[f64; 3]; 3]| {
            let (i, j, _) = tube.surfaces[t];
            let edge = sub(corners[1], corners[0]);
            let edge_at_equilibrium = sub(equilibrium[j], equilibrium[i]);
            let stress = dot(edge, edge) / dot(edge_at_equilibrium, edge_at_equilibrium);
            Some(cotangent_matrix(corners).map(|row| row.map(|entry| stress * entry)))
        };

        let displacement = 1e-3;
        let mut beside = equilibrium.clone();
        for (n, &node) in tube.free.iter().enumerate() {
            for (axis, coordinate) in beside[node].iter_mut().enumerate() {
                *coordinate += displacement * (1.0 + (3 * n + axis) as f64).sin();
            }
        }
        let mut d = Mat::zeros(beside.len(), beside.len());
        for (t, &(i, j, k)) in tube.surfaces.iter().enumerate() {
            let corners = [i, j, k];
            let l = local_matrix(t, corners.map(|n| beside[n])).expect("a sound triangle");
            for (a, &row) in corners.iter().enumerate() {
                for (b, &col) in corners.iter().enumerate() {
                    d[(row, col)] += l[a][b];
                }
            }
        }

        let stepped = newton_step(&d, &tube.surfaces, local_matrix, &beside, &tube.free)
            .expect("the tangent of a stable form is positive definite");

        let error = stepped
            .iter()
            .zip(&equilibrium)
            .map(|(x, form)| norm(sub(*x, *form)))
            .fold(0.0, f64::max);
        assert!(
            error < 10.0 * displacement * displacement,
            "a node is still {error:e} from equilibrium after one step from {displacement:e} away",
        );
    }
}
