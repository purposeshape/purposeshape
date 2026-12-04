#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn occurrence_bases_are_snake_case_with_one_underscore_per_separator_run() {
        for (instance, expected) in [
            ("CornerCasting-1", "corner_casting_1"),
            ("SideWall-1", "side_wall_1"),
            ("Panel-1", "panel_1"),
            ("HTTPServer-2", "http_server_2"),
            ("Bracket2", "bracket2"),
            ("  Rail  #3 ", "rail_3"),
            ("Gehäuse-1", "geh_use_1"),
            ("1-Bolt", "n_1_bolt"),
            ("", ""),
            ("---", ""),
        ] {
            assert_eq!(occurrence_base(instance), expected, "{instance:?}");
        }
    }

    #[test]
    fn product_bases_keep_case_and_are_never_empty() {
        for (product, expected) in [
            ("CornerCasting", "CornerCasting"),
            ("Side Wall", "Side_Wall"),
            ("Side-Wall", "Side_Wall"),
            ("3D Part", "P_3D_Part"),
            ("Bolt \"M8\" {x}", "Bolt_M8_x"),
            ("", "Product"),
            ("---", "Product"),
        ] {
            assert_eq!(product_base(product), expected, "{product:?}");
        }
    }

    #[test]
    fn module_scope_never_hands_out_a_fixed_reserved_name() {
        let mut names = IdentifierAllocator::new(MODULE_RESERVED);
        for reserved in ["Assembly", "Flat", "STEPInput", "Provenance", "Solid"] {
            assert_eq!(
                names.allocate(reserved, "Product"),
                format!("{reserved}_2"),
                "{reserved}"
            );
        }
    }

    #[test]
    fn root_member_scope_reserves_source() {
        let mut names = IdentifierAllocator::new(ROOT_MEMBER_RESERVED);
        assert_eq!(names.allocate("source", "source"), "source_2");
    }

    #[test]
    fn keywords_the_rename_gate_refuses_are_never_handed_out() {
        let mut names = IdentifierAllocator::new(&[]);
        assert_eq!(names.allocate(&occurrence_base("match"), "part"), "match_2");
        assert_eq!(names.allocate("sub", "part"), "sub_2");
        assert!(!names.claim("structure"), "a keyword cannot be claimed");
    }

    #[test]
    fn collisions_take_the_smallest_free_suffix_from_2_in_request_order() {
        let mut names = IdentifierAllocator::new(&[]);
        assert_eq!(names.allocate("Side_Wall", "Product"), "Side_Wall");
        assert_eq!(names.allocate("Side_Wall", "Product"), "Side_Wall_2");
        assert_eq!(names.allocate("Side_Wall", "Product"), "Side_Wall_3");
    }

    #[test]
    fn an_empty_base_allocates_positionally_from_1() {
        let mut names = IdentifierAllocator::new(&[]);
        assert_eq!(names.allocate("", "bolt"), "bolt_1");
        assert_eq!(names.allocate("", "bolt"), "bolt_2");
        assert_eq!(names.allocate("bolt_3", "bolt"), "bolt_3");
        assert_eq!(names.allocate("", "bolt"), "bolt_4");
    }

    #[test]
    fn claimed_identifiers_are_reserved_before_fresh_allocation() {
        let mut names = IdentifierAllocator::new(&[]);
        assert!(names.claim("corner_casting_1"));
        assert!(!names.claim("corner_casting_1"), "a second claim fails");
        assert_eq!(
            names.allocate("corner_casting_1", "corner_casting"),
            "corner_casting_1_2"
        );
    }

    #[test]
    fn retired_identifiers_are_never_reused() {
        let mut names = IdentifierAllocator::new(&[]);
        names.reserve("corner_casting_4");
        assert_eq!(
            names.allocate(&occurrence_base("CornerCasting-4"), "corner_casting"),
            "corner_casting_4_2"
        );
        assert!(
            !names.claim("corner_casting_4"),
            "a retired id cannot be claimed"
        );
    }
}
