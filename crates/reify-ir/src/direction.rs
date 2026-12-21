//! A finite, dimensionless, unit, signed 3-vector whose only minting path
//! normalises (docs/prds/v0_6/direction-typing.md §5 C2). The type is
//! Value-free: the `&Value` readers live in `direction_decode`, which keeps this
//! module a leaf of reify-ir's module graph (INV-ARCH-1).

use std::fmt;

use reify_core::direction::DIRECTION_DEGENERACY_FLOOR;
use reify_core::vecmath::{Parallel, unit_cross};

/// One divide leaves the magnitude within 1.5 ulp of 1, inside this band, so
/// `from_vector`'s output is a fixed point of `from_vector`.
const UNIT_FAST_PATH_TOLERANCE: f64 = 4.0 * f64::EPSILON;

/// A unit direction. The invariant — every component finite, magnitude 1 to
/// within 4 ulp, no `-0.0` — holds because `from_vector` is the only minting
/// path (`from_cross` judges a pair and then mints through it); under it,
/// derived numeric `==` coincides with bit identity.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UnitVec3([f64; 3]);

/// Why a vector has no unit direction.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DirectionFault {
    Degenerate {
        magnitude: f64,
    },
    NonFinite,
    /// `from_cross`'s operands are parallel: the sine of the angle between
    /// them is at or below `reify_core::vecmath::PARALLEL_SINE_TOLERANCE`.
    Parallel {
        sine: f64,
    },
}

impl fmt::Display for DirectionFault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DirectionFault::Degenerate { magnitude } => write!(
                f,
                "direction has magnitude {magnitude:e}, at or below the degeneracy floor \
                 {DIRECTION_DEGENERACY_FLOOR:e}"
            ),
            DirectionFault::NonFinite => write!(f, "direction has a non-finite component"),
            DirectionFault::Parallel { sine } => Parallel { sine: *sine }.fmt(f),
        }
    }
}

impl std::error::Error for DirectionFault {}

impl UnitVec3 {
    pub fn from_vector(v: [f64; 3]) -> Result<UnitVec3, DirectionFault> {
        if v.iter().any(|c| !c.is_finite()) {
            return Err(DirectionFault::NonFinite);
        }
        let mut v = v;
        let mut mag = magnitude(v);
        if mag.is_infinite() {
            let max_abs = v.iter().fold(0.0f64, |m, c| m.max(c.abs()));
            v = v.map(|c| c / max_abs);
            mag = magnitude(v);
        }
        if mag <= DIRECTION_DEGENERACY_FLOOR {
            return Err(DirectionFault::Degenerate { magnitude: mag });
        }
        if (mag - 1.0).abs() <= UNIT_FAST_PATH_TOLERANCE {
            return Ok(UnitVec3(canonical(v)));
        }
        Ok(UnitVec3(canonical(v.map(|c| c / mag))))
    }

    /// The unit direction of `a × b`, judged by the one degeneracy rule for a
    /// direction derived from two vectors (`reify_core::vecmath::unit_cross`):
    /// `Parallel` when the sine of the angle between them is at or below the
    /// parallel tolerance. The rule is dimensionless, with no absolute floor.
    pub fn from_cross(a: [f64; 3], b: [f64; 3]) -> Result<UnitVec3, DirectionFault> {
        if a.iter().chain(&b).any(|c| !c.is_finite()) {
            return Err(DirectionFault::NonFinite);
        }
        let c = unit_cross(a, b).map_err(|p| DirectionFault::Parallel { sine: p.sine })?;
        // `c` has magnitude 1, so `from_vector`'s floor cannot fire.
        UnitVec3::from_vector(c)
    }

    /// Exact: negation leaves every squared term bitwise unchanged.
    pub fn negated(&self) -> UnitVec3 {
        UnitVec3(canonical(self.0.map(|c| -c)))
    }

    pub fn components(&self) -> [f64; 3] {
        self.0
    }
}

fn magnitude([x, y, z]: [f64; 3]) -> f64 {
    (x * x + y * y + z * z).sqrt()
}

/// Maps `-0.0` to `+0.0` and leaves every other value unchanged.
fn canonical(v: [f64; 3]) -> [f64; 3] {
    v.map(|c| c + 0.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_rng::SplitMix64;
    use reify_core::direction::DIRECTION_DEGENERACY_FLOOR;
    use std::f64::consts::FRAC_1_SQRT_2;

    fn bits(u: UnitVec3) -> [u64; 3] {
        u.components().map(f64::to_bits)
    }

    fn unit(v: [f64; 3]) -> UnitVec3 {
        UnitVec3::from_vector(v).expect("test vector is non-degenerate")
    }

    fn assert_close(got: [f64; 3], want: [f64; 3], tol: f64) {
        for i in 0..3 {
            assert!(
                (got[i] - want[i]).abs() <= tol,
                "component {i}: got {got:?}, want {want:?} (tol {tol:e})"
            );
        }
    }

    fn norm(c: [f64; 3]) -> f64 {
        (c[0] * c[0] + c[1] * c[1] + c[2] * c[2]).sqrt()
    }

    const SAMPLE_SIZE: usize = 200_000;

    /// The first `size` of one fixed sequence of non-degenerate vectors with
    /// components uniform in [-1, 1]; every third one is rescaled by 10^k,
    /// k in [-10, 10].
    fn seeded_sample(size: usize) -> Vec<[f64; 3]> {
        let mut rng = SplitMix64(0x5EED_D1EC_7104_0001);
        let mut out = Vec::with_capacity(size);
        let mut i = 0usize;
        while out.len() < size {
            let mut v = [rng.symmetric(), rng.symmetric(), rng.symmetric()];
            if i.is_multiple_of(3) {
                let k = (rng.next_u64() % 21) as i32 - 10;
                let scale = 10f64.powi(k);
                v = v.map(|c| c * scale);
            }
            i += 1;
            if norm(v) > DIRECTION_DEGENERACY_FLOOR {
                out.push(v);
            }
        }
        out
    }

    #[test]
    fn normalises_a_non_unit_vector() {
        assert_eq!(unit([0.0, 0.0, 2.0]).components(), [0.0, 0.0, 1.0]);
        assert_close(unit([3.0, 0.0, 4.0]).components(), [0.6, 0.0, 0.8], 1e-15);
    }

    #[test]
    fn zero_vector_is_degenerate() {
        assert_eq!(
            UnitVec3::from_vector([0.0; 3]),
            Err(DirectionFault::Degenerate { magnitude: 0.0 })
        );
    }

    #[test]
    fn floor_boundary() {
        for v in [[1e-13, 0.0, 0.0], [DIRECTION_DEGENERACY_FLOOR, 0.0, 0.0]] {
            assert!(
                matches!(
                    UnitVec3::from_vector(v),
                    Err(DirectionFault::Degenerate { .. })
                ),
                "{v:?} is at or below the floor, so it must be Degenerate"
            );
        }
        assert_eq!(unit([2e-12, 0.0, 0.0]).components(), [1.0, 0.0, 0.0]);
    }

    #[test]
    fn non_finite_component_is_non_finite() {
        for v in [
            [f64::NAN, 0.0, 0.0],
            [f64::INFINITY, 0.0, 0.0],
            [0.0, f64::NEG_INFINITY, 1.0],
        ] {
            assert_eq!(
                UnitVec3::from_vector(v),
                Err(DirectionFault::NonFinite),
                "{v:?}"
            );
        }
    }

    #[test]
    fn huge_finite_vector_normalises() {
        let u = UnitVec3::from_vector([1e300, 1e300, 0.0])
            .expect("finite components overflow only in the squared sum");
        assert_close(u.components(), [FRAC_1_SQRT_2, FRAC_1_SQRT_2, 0.0], 1e-15);
    }

    #[test]
    fn from_vector_is_bit_idempotent() {
        let fixed = [
            [1.0, 0.0, 0.0],
            [-1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, -1.0, 0.0],
            [0.0, 0.0, 1.0],
            [0.0, 0.0, -1.0],
            [0.6, 0.8, 0.0],
            [1.0, 2.0, 3.0],
        ];
        for v in fixed {
            let u = unit(v);
            assert_eq!(bits(unit(u.components())), bits(u), "{v:?}");
        }

        let mut failures = 0usize;
        let mut first: Option<([f64; 3], [f64; 3], [f64; 3])> = None;
        for v in seeded_sample(SAMPLE_SIZE) {
            let u = unit(v);
            let again = unit(u.components());
            if bits(again) != bits(u) {
                failures += 1;
                first.get_or_insert((v, u.components(), again.components()));
            }
        }
        assert_eq!(
            failures, 0,
            "from_vector is not a fixed point on {failures} of {SAMPLE_SIZE} vectors; \
             first (input, once, twice): {first:?}"
        );
    }

    #[test]
    fn output_is_unit_to_four_ulp() {
        for v in seeded_sample(SAMPLE_SIZE) {
            let c = unit(v).components();
            assert!(
                (norm(c) - 1.0).abs() <= 4.0 * f64::EPSILON,
                "from_vector({v:?}) = {c:?} has magnitude {}",
                norm(c)
            );
        }
    }

    #[test]
    fn negative_zero_is_canonicalised() {
        assert_eq!(bits(unit([-0.0, -0.0, 1.0])), bits(unit([0.0, 0.0, 1.0])));
        assert_eq!(
            bits(unit([-0.0, 0.0, -2.0])),
            [0.0f64.to_bits(), 0.0f64.to_bits(), (-1.0f64).to_bits()]
        );
    }

    #[test]
    fn negated_is_exact_and_canonical() {
        let minus_z = unit([0.0, 0.0, 1.0]).negated();
        assert_eq!(bits(minus_z), bits(unit([0.0, 0.0, -1.0])));
        assert!(
            minus_z
                .components()
                .iter()
                .all(|c| c.to_bits() != (-0.0f64).to_bits()),
            "negated() must not leave a -0.0 slot: {:?}",
            minus_z.components()
        );

        assert_eq!(
            bits(unit([0.6, 0.8, 0.0]).negated()),
            [(-0.6f64).to_bits(), (-0.8f64).to_bits(), 0.0f64.to_bits()]
        );

        for v in seeded_sample(1000) {
            let u = unit(v);
            assert_eq!(bits(u.negated().negated()), bits(u), "{v:?}");
            assert_eq!(
                bits(unit(u.negated().components())),
                bits(u.negated()),
                "{v:?}"
            );
        }
    }

    #[test]
    fn degenerate_fault_reports_its_magnitude() {
        let fault = UnitVec3::from_vector([1e-13, 0.0, 0.0]).unwrap_err();
        let DirectionFault::Degenerate { magnitude } = fault else {
            panic!("expected Degenerate, got {fault:?}");
        };
        assert!(
            (magnitude - 1e-13).abs() <= 1e-25,
            "magnitude {magnitude:e}"
        );

        let message = fault.to_string();
        assert!(message.contains(&format!("{magnitude:e}")), "{message}");
        assert!(
            message.contains(&format!("{DIRECTION_DEGENERACY_FLOOR:e}")),
            "{message}"
        );
        assert!(DirectionFault::NonFinite.to_string().contains("non-finite"));
    }

    // ── from_cross: the one degeneracy rule for a pair of vectors ───────────

    /// A unit vector in the xz-plane, `angle` radians from +z towards +x.
    fn tilted_from_z(angle: f64) -> [f64; 3] {
        [angle.sin(), 0.0, angle.cos()]
    }

    #[test]
    fn from_cross_of_perpendicular_axes_is_the_minted_unit() {
        let u = UnitVec3::from_cross([0.0, 0.0, 1.0], [1.0, 0.0, 0.0])
            .expect("perpendicular axes span a direction");
        assert_eq!(bits(u), bits(unit([0.0, 1.0, 0.0])));
    }

    /// The raw cross product of the 1 µm edges has magnitude 1e-12, which
    /// `from_vector`'s absolute floor refuses; the pair rule has no floor.
    #[test]
    fn from_cross_accepts_the_one_micrometre_edge_pair() {
        let (a, b) = ([1e-6, 0.0, 0.0], [0.0, 1e-6, 0.0]);
        assert!(UnitVec3::from_vector(cross_raw(a, b)).is_err());
        let u = UnitVec3::from_cross(a, b).expect("the 1 um edges are perpendicular");
        assert_eq!(u.components(), [0.0, 0.0, 1.0]);
    }

    fn cross_raw(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    }

    #[test]
    fn from_cross_refuses_operands_1e_10_rad_apart_as_parallel() {
        let fault = UnitVec3::from_cross([0.0, 0.0, 1.0], tilted_from_z(1e-10)).unwrap_err();
        let DirectionFault::Parallel { sine } = fault else {
            panic!("expected Parallel, got {fault:?}");
        };
        assert!((sine - 1e-10).abs() <= 1e-20, "sine {sine:e}");

        let message = fault.to_string();
        assert!(message.contains(&format!("{sine:e}")), "{message}");
        assert!(
            message.contains(&format!(
                "{:e}",
                reify_core::vecmath::PARALLEL_SINE_TOLERANCE
            )),
            "{message}"
        );
    }

    #[test]
    fn from_cross_of_a_non_finite_operand_is_non_finite() {
        let good = [1.0, 0.0, 0.0];
        for bad in [
            [f64::NAN, 0.0, 0.0],
            [0.0, f64::INFINITY, 0.0],
            [0.0, 0.0, f64::NEG_INFINITY],
        ] {
            assert_eq!(
                UnitVec3::from_cross(bad, good),
                Err(DirectionFault::NonFinite),
                "{bad:?} first"
            );
            assert_eq!(
                UnitVec3::from_cross(good, bad),
                Err(DirectionFault::NonFinite),
                "{bad:?} second"
            );
        }
    }

    #[test]
    fn from_cross_is_a_fixed_point_of_from_vector() {
        let pairs = [
            ([0.0, 0.0, 1.0], [1.0, 0.0, 0.0]),
            ([1e-6, 0.0, 0.0], [0.0, 1e-6, 0.0]),
            ([0.0, 0.0, 1.0], tilted_from_z(1e-6)),
            ([1.0, 2.0, 3.0], [-4.0, 0.5, 2.0]),
            ([1e200, 1e200, 0.0], [-1e200, 1e200, 0.0]),
        ];
        let sampled = seeded_sample(2000);
        let sampled_pairs = sampled.chunks_exact(2).map(|p| (p[0], p[1]));
        for (a, b) in pairs.into_iter().chain(sampled_pairs) {
            let Ok(u) = UnitVec3::from_cross(a, b) else {
                continue;
            };
            assert_eq!(bits(unit(u.components())), bits(u), "{a:?} x {b:?}");
        }
    }
}
