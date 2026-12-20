//! The reference (docs/prds/solve-on-the-core.md section 5.6, step 1): for a
//! part with a finite list of candidates for each unknown, it proposes
//! every combination, each once. The part's unknowns stand in problem
//! order, the first varying slowest, and each list in listed order. What
//! fits, and which fitting candidate is best, is the body's (acceptance,
//! closeness, answers).

use reify_ir::Value;

use crate::search::Search;

pub(crate) struct Reference;

impl Search for Reference {
    fn proposals(lists: &[Vec<Value>]) -> Vec<Vec<Value>> {
        lists.iter().fold(vec![Vec::new()], |combinations, list| {
            combinations
                .iter()
                .flat_map(|prefix| {
                    list.iter().map(move |value| {
                        let mut combination = prefix.clone();
                        combination.push(value.clone());
                        combination
                    })
                })
                .collect()
        })
    }
}

#[cfg(test)]
mod tests {
    use reify_ir::Value;

    use super::Reference;
    use crate::search::Search;

    fn ints(values: &[i64]) -> Vec<Value> {
        values.iter().copied().map(Value::Int).collect()
    }

    #[test]
    fn every_combination_is_proposed_once_the_first_unknown_slowest() {
        assert_eq!(
            Reference::proposals(&[ints(&[1, 2]), ints(&[10, 20, 30])]),
            vec![
                ints(&[1, 10]),
                ints(&[1, 20]),
                ints(&[1, 30]),
                ints(&[2, 10]),
                ints(&[2, 20]),
                ints(&[2, 30]),
            ]
        );
    }

    #[test]
    fn an_empty_list_leaves_nothing_to_propose() {
        assert!(Reference::proposals(&[ints(&[1]), ints(&[])]).is_empty());
    }
}
