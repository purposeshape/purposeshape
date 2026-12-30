#[cfg(test)]
mod tests {
    use reify_core::PathName;

    use super::{HandedPlacement, WayDown};

    fn name(text: &str) -> PathName {
        PathName::new(text).expect("an identifier")
    }

    /// The placements on the way from the braces of the sub `h`, through
    /// `m`, written with no `at`, into `leaf`; `h` and `leaf` each written
    /// with one where `h` and `leaf` say.
    fn placements(h: bool, leaf: bool) -> Vec<HandedPlacement> {
        let braces = name("h");
        let way = WayDown::from_braces_of(h.then_some(&braces))
            .entering(&name("m"))
            .entering(&name("leaf"));
        let way = if leaf { way.sub_is_placed() } else { way };
        way.placements().to_vec()
    }

    /// Outermost first, a sub below the braces reached through each sub in
    /// between, placed or not.
    #[test]
    fn a_way_lists_the_placement_of_each_placed_sub_it_enters() {
        let at_h = HandedPlacement::AtWriter(name("h"));
        let at_leaf = HandedPlacement::BelowBraces {
            through: vec![name("m")],
            sub: name("leaf"),
        };
        assert_eq!(placements(true, true), [at_h.clone(), at_leaf.clone()]);
        assert_eq!(placements(false, true), [at_leaf]);
        assert_eq!(placements(true, false), [at_h]);
        assert_eq!(placements(false, false), []);
    }
}
