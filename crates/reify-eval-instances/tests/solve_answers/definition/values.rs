//! Specification Part 3, "Real values": "Two real values within it are the
//! same value, for C3, for 'not unique'". The distinct values an unknown
//! takes among some candidates.

use super::{Answer, Chosen, Listed, Sort};

/// The distinct values among `positions` of one unknown, each reported by
/// its lowest position, ascending. For a real unknown the numbers are put in
/// order and a new value starts where the step to the previous number is
/// more than [`Listed::tolerance`]; for a discrete one each position is its
/// own value.
pub fn distinct(listed: &Listed, positions: impl Iterator<Item = usize>) -> Vec<usize> {
    let mut positions: Vec<usize> = positions.collect();
    positions.sort_unstable();
    positions.dedup();
    let mut values = match listed.sort {
        Sort::Discrete => positions,
        Sort::Real => lowest_of_each_value(listed, positions),
    };
    values.sort_unstable();
    values
}

fn lowest_of_each_value(listed: &Listed, mut positions: Vec<usize>) -> Vec<usize> {
    let number = |position: usize| listed.reals[position];
    positions.sort_by(|&a, &b| number(a).total_cmp(&number(b)));
    let mut values: Vec<usize> = Vec::new();
    let mut previous: Option<usize> = None;
    for position in positions {
        match (previous, values.last_mut()) {
            (Some(before), Some(lowest))
                if number(position) - number(before) <= listed.tolerance =>
            {
                *lowest = (*lowest).min(position)
            }
            _ => values.push(position),
        }
        previous = Some(position);
    }
    values
}

/// 2.3, "Decided": "an unknown that has the same value in every best
/// candidate has that value"; "Not unique": "An unknown whose value differs
/// among the best candidates has no value".
pub fn decided_or_not_unique(values: &[usize]) -> Answer {
    match values {
        [value] => Answer::Decided(Chosen::Listed(*value)),
        _ => Answer::NotUnique(values.iter().copied().map(Chosen::Listed).collect()),
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Listed, Sort};
    use super::distinct;

    fn real(reals: &[f64]) -> Listed {
        Listed {
            sort: Sort::Real,
            len: reals.len(),
            reals: reals.to_vec(),
            tolerance: 0.001,
        }
    }

    #[test]
    fn real_values_within_the_tolerance_are_one_value_reported_by_its_lowest_position() {
        let listed = real(&[0.0001, 5.0, 0.0]);
        assert_eq!(distinct(&listed, [0, 1, 2].into_iter()), vec![0, 1]);
        assert_eq!(distinct(&listed, [2, 0].into_iter()), vec![0]);
    }

    #[test]
    fn a_new_value_starts_where_the_step_is_more_than_the_tolerance() {
        let listed = real(&[0.0, 0.0008, 0.0016, 0.0030]);
        assert_eq!(distinct(&listed, 0..4), vec![0, 3]);
    }

    #[test]
    fn each_discrete_position_is_its_own_value() {
        let listed = Listed {
            sort: Sort::Discrete,
            len: 3,
            reals: vec![],
            tolerance: 0.0,
        };
        assert_eq!(distinct(&listed, [2, 0, 2].into_iter()), vec![0, 2]);
    }
}
