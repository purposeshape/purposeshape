//! The reference (docs/prds/solve-on-the-core.md section 5.6, step 1): for a
//! part with a finite list of candidates for each unknown, it proposes
//! every combination, each once. The part's unknowns stand in problem
//! order, the first varying slowest, and each list in listed order. What
//! fits, and which fitting candidate is best, is the body's (acceptance,
//! closeness, answers).

use reify_ir::Value;

use crate::search::{Proposals, Search};
use crate::setting_inputs::ReadSettings;
use crate::settings::Setting;

pub(crate) struct Reference;

impl Search for Reference {
    const SETTINGS: &'static [Setting] = &[Setting::DiscreteCombinations];

    fn proposals(lists: &[Vec<Value>], _settings: &ReadSettings) -> Proposals {
        let candidates = lists.iter().fold(vec![Vec::new()], |combinations, list| {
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
        });
        Proposals {
            candidates,
            stopped: None,
        }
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
