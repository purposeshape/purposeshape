use super::*;

    #[test]
    fn topology_selector_helper_created_by_split_by_feature_arity_is_two() {
        assert_eq!(
            TopologySelectorHelper::CreatedByFeature.expected_arity(),
            2..=2,
            "created_by_feature(solid, f) is arity 2"
        );
        assert_eq!(
            TopologySelectorHelper::SplitByFeature.expected_arity(),
            2..=2,
            "split_by_feature(solid, f) is arity 2"
        );
    }
