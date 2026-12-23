//! The reference (docs/prds/solve-on-the-core.md section 5.6, step 1): for a
//! part with a finite list of candidates for each unknown, it proposes
//! every combination, each once. The part's unknowns stand in problem
//! order, the first varying slowest, and each list in listed order. What
//! fits, and which fitting candidate is best, is the body's (acceptance,
//! closeness, answers).
//!
//! It reads one setting, "combinations tried by a discrete search"
//! (`discrete_combinations`, section 5.10): where a part has more
//! combinations than that, it proposes the first so many, in its order,
//! and stops, naming the setting and its value, so the part answers "none
//! found" (5.5 step 3) rather than a best among the combinations it tried.
//! The combinations are made one at a time, so a product far past the
//! limit is never built whole.

use reify_eval_instances::StoppedBy;
use reify_ir::Value;

use crate::search::{Proposals, Search};
use crate::setting_inputs::ReadSettings;
use crate::settings::Setting;

pub(crate) struct Reference;

impl Search for Reference {
    const SETTINGS: &'static [Setting] = &[Setting::DiscreteCombinations];

    fn proposals(lists: &[Vec<Value>], settings: &ReadSettings) -> Proposals {
        let limit = settings.count(Setting::DiscreteCombinations);
        let past_the_limit = lists
            .iter()
            .try_fold(1_u64, |product, list| {
                product.checked_mul(u64::try_from(list.len()).ok()?)
            })
            .is_none_or(|product| product > limit);
        Proposals {
            candidates: Combinations::of(lists)
                .take(usize::try_from(limit).unwrap_or(usize::MAX))
                .collect(),
            stopped: past_the_limit.then_some(StoppedBy::Setting {
                key: Setting::DiscreteCombinations.key(),
                value: limit,
            }),
        }
    }
}

/// The combinations of `lists`, one value from each, the first list
/// varying slowest, made one at a time.
struct Combinations<'a> {
    lists: &'a [Vec<Value>],
    /// The position in each list of the next combination; none once every
    /// combination is made.
    next: Option<Vec<usize>>,
}

impl<'a> Combinations<'a> {
    fn of(lists: &'a [Vec<Value>]) -> Self {
        let next = (!lists.iter().any(Vec::is_empty)).then(|| vec![0; lists.len()]);
        Self { lists, next }
    }
}

impl Iterator for Combinations<'_> {
    type Item = Vec<Value>;

    fn next(&mut self) -> Option<Vec<Value>> {
        let at = self.next.as_mut()?;
        let combination = at
            .iter()
            .zip(self.lists)
            .map(|(position, list)| list[*position].clone())
            .collect();
        // The last list varies fastest: step it, carrying into the one
        // before where it wraps; every list wrapping ends the combinations.
        let mut stepped = false;
        for (position, list) in at.iter_mut().zip(self.lists).rev() {
            *position += 1;
            if *position < list.len() {
                stepped = true;
                break;
            }
            *position = 0;
        }
        if !stepped {
            self.next = None;
        }
        Some(combination)
    }
}

#[cfg(test)]
mod tests {
    use reify_eval_instances::StoppedBy;
    use reify_ir::Value;

    use super::Reference;
    use crate::search::{Proposals, Search};
    use crate::setting_inputs::ReadSettings;
    use crate::setting_value::SettingValue;

    fn ints(values: &[i64]) -> Vec<Value> {
        values.iter().copied().map(Value::Int).collect()
    }

    /// The reference's settings, `discrete_combinations` set to `limit`,
    /// or its default where none.
    fn under(limit: Option<u64>) -> ReadSettings {
        ReadSettings::of(Reference::SETTINGS, [limit.map(SettingValue::Count)])
    }

    fn proposed(lists: &[Vec<Value>]) -> Vec<Vec<Value>> {
        let proposals = Reference::proposals(lists, &under(None));
        assert_eq!(proposals.stopped, None, "under the default");
        proposals.candidates
    }

    fn stopped_at(limit: u64) -> Option<StoppedBy> {
        Some(StoppedBy::Setting {
            key: "discrete_combinations",
            value: limit,
        })
    }

    #[test]
    fn every_combination_is_proposed_once_the_first_unknown_slowest() {
        assert_eq!(
            proposed(&[ints(&[1, 2]), ints(&[10, 20, 30])]),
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
        assert!(proposed(&[ints(&[1]), ints(&[])]).is_empty());
    }

    #[test]
    fn past_the_limit_the_first_combinations_are_proposed_and_the_search_stops_naming_it() {
        assert_eq!(
            Reference::proposals(&[ints(&[1, 2]), ints(&[10, 20, 30])], &under(Some(4))),
            Proposals {
                candidates: vec![
                    ints(&[1, 10]),
                    ints(&[1, 20]),
                    ints(&[1, 30]),
                    ints(&[2, 10]),
                ],
                stopped: stopped_at(4),
            }
        );
    }

    #[test]
    fn at_the_limit_every_combination_is_proposed_and_nothing_stops() {
        let lists = [ints(&[1, 2]), ints(&[10, 20, 30])];
        let proposals = Reference::proposals(&lists, &under(Some(6)));
        assert_eq!(proposals.stopped, None);
        assert_eq!(proposals.candidates, proposed(&lists));
    }

    /// A product of a billion combinations under a limit of ten: the
    /// reference makes the ten it proposes, never the billion.
    #[test]
    fn a_product_far_past_the_limit_is_not_built_whole() {
        let thousand: Vec<i64> = (0..1_000).collect();
        let lists = [ints(&thousand), ints(&thousand), ints(&thousand)];
        let proposals = Reference::proposals(&lists, &under(Some(10)));
        assert_eq!(proposals.stopped, stopped_at(10));
        assert_eq!(
            proposals.candidates,
            (0..10).map(|last| ints(&[0, 0, last])).collect::<Vec<_>>()
        );
    }
}
