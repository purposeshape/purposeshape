//! Specification 2.2, "First, an `==` is met as closely as possible": which
//! fitting candidates bring the sides of their `==` constraints closest.

use std::cmp::Ordering;

/// A miss smaller than this fraction of its own tolerance is no miss.
pub const NO_MISS_BELOW: f64 = 1e-6;

/// 2.2, "First": "Among fitting candidates, one that brings the two sides of
/// an `==` that counts closer together is better, before any objective";
/// PROPOSED: "the misses are compared largest first, then the next, each as
/// a fraction of its own tolerance". Each element of `misses` is one
/// candidate's misses ([`super::Trial::misses`]). A candidate with fewer
/// misses compares as if its missing ones were zero. Returns, ascending, the
/// positions of the candidates no other is closer than.
pub fn closest(misses: &[&[f64]]) -> Vec<usize> {
    let orders: Vec<Vec<f64>> = misses.iter().map(|m| largest_first(m)).collect();
    let Some(closest) = orders.iter().min_by(|a, b| compare(a, b)) else {
        return Vec::new();
    };
    (0..orders.len())
        .filter(|&i| compare(&orders[i], closest) == Ordering::Equal)
        .collect()
}

/// One candidate's misses, each under [`NO_MISS_BELOW`] made zero, largest
/// first.
fn largest_first(misses: &[f64]) -> Vec<f64> {
    let mut ordered: Vec<f64> = misses
        .iter()
        .map(|&miss| if miss < NO_MISS_BELOW { 0.0 } else { miss })
        .collect();
    ordered.sort_by(|a, b| b.total_cmp(a));
    ordered
}

/// `Less` where `a` is closer than `b`: the first place they differ decides,
/// a missing miss counting as zero.
fn compare(a: &[f64], b: &[f64]) -> Ordering {
    let at = |misses: &[f64], i: usize| misses.get(i).copied().unwrap_or(0.0);
    (0..a.len().max(b.len()))
        .map(|i| at(a, i).total_cmp(&at(b, i)))
        .find(|ordering| ordering.is_ne())
        .unwrap_or(Ordering::Equal)
}

#[cfg(test)]
mod tests {
    use super::closest;

    #[test]
    fn with_no_equalities_every_candidate_is_closest() {
        assert_eq!(closest(&[&[], &[]]), vec![0, 1]);
        assert_eq!(closest(&[]), Vec::<usize>::new());
    }

    #[test]
    fn the_largest_miss_is_compared_first() {
        assert_eq!(closest(&[&[0.6, 0.0], &[0.5, 0.5]]), vec![1]);
        assert_eq!(closest(&[&[0.0, 0.6], &[0.5, 0.5]]), vec![1]);
    }

    #[test]
    fn equal_largest_misses_fall_to_the_next() {
        assert_eq!(closest(&[&[0.5, 0.2], &[0.1, 0.5]]), vec![1]);
    }

    #[test]
    fn a_missing_miss_compares_as_zero() {
        assert_eq!(closest(&[&[0.5], &[0.5, 0.2]]), vec![0]);
        assert_eq!(closest(&[&[0.5], &[0.5, 0.0]]), vec![0, 1]);
    }

    #[test]
    fn a_miss_under_one_millionth_of_its_tolerance_is_no_miss() {
        assert_eq!(closest(&[&[5e-7], &[]]), vec![0, 1]);
        assert_eq!(closest(&[&[2e-6], &[]]), vec![1]);
    }

    /// `side * side == 1`: both roots meet the `==` exactly, so both stay.
    #[test]
    fn two_exact_roots_are_equally_close() {
        assert_eq!(closest(&[&[0.0], &[0.3], &[0.0]]), vec![0, 2]);
    }
}
