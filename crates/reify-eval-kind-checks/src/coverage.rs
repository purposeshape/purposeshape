#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use reify_eval_core::KindId;

    use super::{Coverage, every_kind_has_one_entry};

    const A: KindId = KindId("test.a");
    const B: KindId = KindId("test.b");
    const C: KindId = KindId("test.c");
    const D: KindId = KindId("test.d");

    #[test]
    fn one_entry_per_registered_kind_passes() {
        assert_eq!(every_kind_has_one_entry([A, B, C], [C, A, B]), Ok(()));
    }

    #[test]
    fn a_registered_kind_with_no_entry_is_named() {
        assert_eq!(
            every_kind_has_one_entry([A, B, C], [A, C]),
            Err(Coverage {
                without_entry: BTreeSet::from([B]),
                not_registered: BTreeSet::new(),
                repeated: BTreeSet::new(),
            })
        );
    }

    #[test]
    fn an_entry_whose_kind_is_not_registered_is_named() {
        assert_eq!(
            every_kind_has_one_entry([A, B], [A, B, D]),
            Err(Coverage {
                without_entry: BTreeSet::new(),
                not_registered: BTreeSet::from([D]),
                repeated: BTreeSet::new(),
            })
        );
    }

    #[test]
    fn a_kind_with_two_entries_is_named() {
        assert_eq!(
            every_kind_has_one_entry([A, B], [A, B, A]),
            Err(Coverage {
                without_entry: BTreeSet::new(),
                not_registered: BTreeSet::new(),
                repeated: BTreeSet::from([A]),
            })
        );
    }

    #[test]
    fn every_gap_is_named_in_one_failure() {
        assert_eq!(
            every_kind_has_one_entry([A, B, C], [A, A, D]),
            Err(Coverage {
                without_entry: BTreeSet::from([B, C]),
                not_registered: BTreeSet::from([D]),
                repeated: BTreeSet::from([A]),
            })
        );
    }
}
