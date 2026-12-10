//! Reify identifiers for vendor names (D7, Q1): sanitising a name into an
//! identifier base, and allocating unique identifiers within one scope.
//!
//! Identifiers match the grammar's `[a-zA-Z_][a-zA-Z0-9_]*`, never contain
//! `__` (the emitter joins nested occurrence identifiers with it), and never
//! collide with a keyword the language refuses as a binding name.

use std::collections::BTreeSet;

use reify_syntax::{Keyword, lookup_keyword};

pub const ASSEMBLY_STRUCTURE: &str = "Assembly";
pub const FLAT_STRUCTURE: &str = "Flat";
pub const STEP_INPUT: &str = "STEPInput";
pub const PROVENANCE: &str = "Provenance";
pub const SOLID: &str = "Solid";
pub const SOURCE_MEMBER: &str = "source";

/// The builtins the module text calls. The emitter spells every call with
/// these, and the scopes that call them reserve them, so no generated
/// identifier shadows one.
pub const TRANSFORM3: &str = "transform3";
pub const ORIENT_BASIS: &str = "orient_basis";
pub const DIR: &str = "dir";
pub const VEC3: &str = "vec3";
pub const STEP_SOLID: &str = "step_solid";
pub const STEP_BODY: &str = "step_body";

/// Names the generated module itself declares, imports or calls at module
/// scope.
pub const MODULE_RESERVED: &[&str] = &[
    ASSEMBLY_STRUCTURE,
    FLAT_STRUCTURE,
    STEP_INPUT,
    PROVENANCE,
    SOLID,
    TRANSFORM3,
    ORIENT_BASIS,
    DIR,
    VEC3,
    STEP_SOLID,
    STEP_BODY,
];

/// The builtins every placed member's pose calls, reserved in each scope of
/// placed members.
pub const MEMBER_RESERVED: &[&str] = &[TRANSFORM3, ORIENT_BASIS, DIR, VEC3];

/// `MEMBER_RESERVED`, plus the member `Assembly` declares beside the root
/// product's occurrences.
pub const ROOT_MEMBER_RESERVED: &[&str] = &[SOURCE_MEMBER, TRANSFORM3, ORIENT_BASIS, DIR, VEC3];

/// The snake-case identifier base of an occurrence's instance name: words
/// split at camel-case boundaries (`HTTPServer` → `http_server`), every run
/// of other characters (non-ASCII included) one `_`, a leading digit
/// prefixed `n_`. Empty when the name has no ASCII letter or digit.
pub fn occurrence_base(instance_name: &str) -> String {
    let characters: Vec<char> = instance_name.chars().collect();
    let mut spaced = String::with_capacity(characters.len() + 4);
    for (index, &character) in characters.iter().enumerate() {
        if !character.is_ascii_alphanumeric() {
            spaced.push('_');
            continue;
        }
        let starts_word = index > 0
            && character.is_ascii_uppercase()
            && camel_boundary(characters[index - 1], characters.get(index + 1).copied());
        if starts_word {
            spaced.push('_');
        }
        spaced.push(character.to_ascii_lowercase());
    }
    prefix_leading_digit(collapse_separators(&spaced), "n_")
}

/// An uppercase letter after `previous` starts a new word after a lowercase
/// letter or digit, or ends an acronym when the next letter is lowercase.
fn camel_boundary(previous: char, next: Option<char>) -> bool {
    previous.is_ascii_lowercase()
        || previous.is_ascii_digit()
        || (previous.is_ascii_uppercase() && next.is_some_and(|c| c.is_ascii_lowercase()))
}

/// The structure identifier base of a product name: case kept, every run of
/// other characters one `_`, a leading digit prefixed `P_`, `Product` when
/// nothing is left.
pub fn product_base(product_name: &str) -> String {
    let spaced: String = product_name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    let base = collapse_separators(&spaced);
    if base.is_empty() {
        "Product".to_string()
    } else {
        prefix_leading_digit(base, "P_")
    }
}

/// The base a positionally named occurrence of `product_name` takes when its
/// instance name sanitises to nothing: `bolt` → `bolt_1`, `bolt_2`, ….
pub fn positional_base(product_name: &str) -> String {
    let base = occurrence_base(product_name);
    if base.is_empty() {
        "part".to_string()
    } else {
        base
    }
}

fn collapse_separators(spaced: &str) -> String {
    spaced
        .split('_')
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join("_")
}

fn prefix_leading_digit(base: String, prefix: &str) -> String {
    if base.starts_with(|c: char| c.is_ascii_digit()) {
        format!("{prefix}{base}")
    } else {
        base
    }
}

/// The identifiers taken in one scope. Keywords the language refuses as
/// binding names are never free.
#[derive(Clone, Debug, Default)]
pub struct IdentifierAllocator {
    taken: BTreeSet<String>,
}

impl IdentifierAllocator {
    pub fn new(fixed_reserved: &[&str]) -> IdentifierAllocator {
        IdentifierAllocator {
            taken: fixed_reserved.iter().map(|name| name.to_string()).collect(),
        }
    }

    /// Takes `id` for good: a retired identifier is never handed out again.
    pub fn reserve(&mut self, id: &str) {
        self.taken.insert(id.to_string());
    }

    /// Keeps a previous generation's identifier; false when it is not free.
    pub fn claim(&mut self, id: &str) -> bool {
        let free = self.is_free(id);
        if free {
            self.taken.insert(id.to_string());
        }
        free
    }

    /// `base` when free, else `base_2`, `base_3`, … (smallest free). An empty
    /// base allocates positionally: `fallback_1`, `fallback_2`, ….
    pub fn allocate(&mut self, base: &str, positional_fallback: &str) -> String {
        let id = if base.is_empty() {
            self.first_free((1u32..).map(|k| format!("{positional_fallback}_{k}")))
        } else if self.is_free(base) {
            base.to_string()
        } else {
            self.first_free((2u32..).map(|k| format!("{base}_{k}")))
        };
        self.taken.insert(id.clone());
        id
    }

    fn first_free(&self, mut candidates: impl Iterator<Item = String>) -> String {
        candidates
            .find(|id| self.is_free(id))
            .expect("an unbounded suffix range holds a free identifier")
    }

    fn is_free(&self, id: &str) -> bool {
        !self.taken.contains(id) && !lookup_keyword(id).is_some_and(Keyword::rename_refused)
    }
}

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
        for reserved in [
            "Assembly",
            "Flat",
            "STEPInput",
            "Provenance",
            "Solid",
            "transform3",
            "orient_basis",
            "dir",
            "vec3",
            "step_solid",
            "step_body",
        ] {
            assert_eq!(
                names.allocate(reserved, "Product"),
                format!("{reserved}_2"),
                "{reserved}"
            );
        }
    }

    #[test]
    fn member_scopes_reserve_the_pose_builtins() {
        for reserved in [MEMBER_RESERVED, ROOT_MEMBER_RESERVED] {
            let mut names = IdentifierAllocator::new(reserved);
            for builtin in ["transform3", "orient_basis", "dir", "vec3"] {
                assert_eq!(names.allocate(builtin, "part"), format!("{builtin}_2"));
            }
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
