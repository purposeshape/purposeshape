//! Why a unit's rounds end ([`super::rounds`]).

#[cfg(test)]
mod tests {
    use reify_eval_source::UnitContent;

    use super::{Progress, take_most_rounds};
    use crate::test_support::{compiled, member_unit};

    fn unit() -> UnitContent {
        let definitions = compiled("structure def S { param w : Length = 1mm  let v = w * 2 }\n");
        member_unit(&definitions, "S", "v").content
    }

    #[test]
    #[should_panic(expected = "asks again")]
    fn a_round_that_asks_holding_no_more_than_the_last_that_asked_is_refused() {
        let unit = unit();
        let mut progress = Progress::default();
        progress.begin();
        progress.ask(&unit, 1);
        progress.begin();
        progress.ask(&unit, 1);
    }

    #[test]
    fn rounds_that_hold_more_each_time_they_ask_go_on() {
        let unit = unit();
        let mut progress = Progress::default();
        for held in [0, 1, 4] {
            progress.begin();
            progress.ask(&unit, held);
        }
        progress.begin();
    }

    #[test]
    fn the_most_rounds_one_unit_took_are_kept_until_they_are_taken() {
        take_most_rounds();
        for rounds in [3, 2] {
            let mut progress = Progress::default();
            for _ in 0..rounds {
                progress.begin();
            }
        }
        assert_eq!(take_most_rounds(), 3);
        assert_eq!(take_most_rounds(), 0);
    }
}
