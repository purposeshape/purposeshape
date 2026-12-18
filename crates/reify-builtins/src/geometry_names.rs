//! The geometry builtins' names, held here so both the compiler and the
//! evaluator can read them (`docs/prds/geometry-on-the-core.md` 5.1:
//! reify-expr may not depend on reify-compiler, rule `expr-compiler-independent`).

/// The complete set of stdlib geometry constructor names recognised by the
/// compiler. This is the **source of truth** for both [`is_geometry_function`]
/// (derived via `.contains(&name)`) and the dispatch coverage test in
/// `crates/reify-compiler/tests/harness_geometry_solver/geometry_traits_inference_tests.rs`.
///
/// # Maintenance contract
///
/// When adding a new geometry function name here, you **must** also add an
/// explicit arm for it in `infer_traits_for_function_call` (or its `try_*`
/// companion) in `crates/reify-compiler/src/geometry_traits_inference.rs`.
/// The test `every_geometry_function_name_has_explicit_dispatch_arm` will
/// fail loudly if a name is added here without a matching dispatch arm —
/// turning the previously-silent `_ => InferredTraits::all()` fallback into
/// a compile-time-traceable assertion failure.
///
/// Order matches the original `matches!` in the pre-refactor `is_geometry_function`
/// for diff readability. Case-sensitive: Reify function names are snake_case.
pub const GEOMETRY_FUNCTION_NAMES: &[&str] = &[
    "box",
    "cylinder",
    "sphere",
    "linear_pattern",
    "linear_pattern_2d",
    "circular_pattern",
    "mirror",
    "arbitrary_pattern",
    "loft",
    "loft_guided",
    "extrude",
    "revolve",
    "revolve_full",
    "shell",
    "shell_open",
    "thicken",
    "thicken_asymmetric",
    "offset_solid",
    "offset_surface",
    "offset_curve",
    "draft",
    "chamfer",
    "chamfer_asymmetric",
    "fillet",
    "fillet_all",
    "union",
    "intersection",
    "difference",
    "union_all",
    "intersection_all",
    "sweep",
    "sweep_guided",
    "extrude_symmetric",
    "extrude_infinite",
    "extrude_infinite_symmetric",
    "translate",
    "rotate",
    "scale",
    "rotate_around",
    "apply_transform",
    "affine_apply",
    "line_segment",
    "arc",
    "helix",
    "interp",
    "bezier",
    "nurbs",
    "tube",
    "torus",
    "pipe",
    "box_centered",
    "cylinder_centered",
    "cone",
    "wedge",
    "rectangle",
    "circle",
    "polygon",
    "ellipse",
    "zone_slab",
    "zone_cylinder",
    "zone_annulus",
    "zone_profile",
    "half_space",
    "nurbs_surface",
    "isosurface",
    "rounded_box",
    "rounded_rect",
];

/// Is `name` a geometry constructor? Membership of [`GEOMETRY_FUNCTION_NAMES`].
pub fn is_geometry_function(name: &str) -> bool {
    GEOMETRY_FUNCTION_NAMES.contains(&name)
}

/// The complete set of **selector-composition** builtin names — the single
/// source of truth for `reify_compiler`'s `selector_composition_result_type`
/// and for [`SelectorComposition`].
///
/// **Maintenance contract**: adding a name here REQUIRES a parallel arm in
/// `selector_composition_result_type` (crates/reify-compiler/src/builtin_families.rs)
/// and a variant of [`SelectorComposition`]. Pinned in BOTH directions, so the
/// slice and the resolver cannot drift: the resolver *reads* this slice as its
/// membership gate (forward — a name cannot reach the resolver without being
/// here), and
/// `unresolved_function::tests::resolver_only_family_slices_match_their_resolvers`
/// iterates this slice directly — not a hand-maintained fixture — asserting
/// every entry is claimed for two `Selector`-typed operands (reverse). Without
/// the reverse test a stale entry could linger here after its resolver arm was
/// removed, and `is_known_builtin` would keep vouching for a name the compiler
/// no longer understands — suppressing the very `UnresolvedFunction` warning
/// the compiler's `unresolved_function` module exists to emit.
///
/// **Deliberate overlap with [`GEOMETRY_FUNCTION_NAMES`]**: `union` and
/// `difference` are ALSO CSG geometry functions. The collision is resolved by
/// operand shape, not by name — `selector_composition_result_type` returns
/// `None` when no operand is `Type::Selector(_)`, so the CSG forms fall
/// through to the `is_geometry_function` arm. `intersect` is
/// selector-composition-only (the CSG spelling is `intersection`).
///
/// Case-sensitive: Reify function names are snake_case.
pub const SELECTOR_COMPOSITION_NAMES: &[&str] = &["union", "intersect", "difference"];

/// The combination a selector-composition builtin names, one variant per entry
/// of [`SELECTOR_COMPOSITION_NAMES`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SelectorComposition {
    Union,
    Intersect,
    Difference,
}

impl SelectorComposition {
    /// Every combination, in [`SELECTOR_COMPOSITION_NAMES`] order.
    const ALL: [Self; 3] = [Self::Union, Self::Intersect, Self::Difference];

    /// The combination `name` names, or `None` for a name outside
    /// [`SELECTOR_COMPOSITION_NAMES`]. Read off [`name`](Self::name), the
    /// enum's one spelling of each combination.
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.name() == name)
    }

    /// The builtin name of this combination.
    pub fn name(self) -> &'static str {
        match self {
            Self::Union => "union",
            Self::Intersect => "intersect",
            Self::Difference => "difference",
        }
    }
}

/// Is `name(..)` with `argc` arguments the kinematic
/// `sweep(mechanism, joint, range, steps)` of crates/reify-stdlib/src/sweep.rs
/// rather than the CSG `sweep(profile, path)`? The two share a name and are
/// told apart by arity alone; this is that rule's one home.
pub fn is_kinematic_sweep(name: &str, argc: usize) -> bool {
    name == "sweep" && argc == 4
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_geometry_function_is_exactly_membership_of_the_list() {
        for name in GEOMETRY_FUNCTION_NAMES {
            assert!(is_geometry_function(name), "{name} is listed");
        }
        for name in ["volume", "faces", "intersect", "Box", ""] {
            assert!(!is_geometry_function(name), "{name:?} is not listed");
        }
    }

    #[test]
    fn selector_composition_names_and_the_enum_agree_entry_for_entry() {
        let from_list: Vec<SelectorComposition> = SELECTOR_COMPOSITION_NAMES
            .iter()
            .map(|name| {
                SelectorComposition::named(name)
                    .unwrap_or_else(|| panic!("{name} is a listed composition name"))
            })
            .collect();
        assert_eq!(
            from_list,
            vec![
                SelectorComposition::Union,
                SelectorComposition::Intersect,
                SelectorComposition::Difference,
            ],
            "every combination has exactly one listed name, in list order"
        );
        for (name, composition) in SELECTOR_COMPOSITION_NAMES.iter().zip(&from_list) {
            assert_eq!(composition.name(), *name, "name() round-trips");
        }
    }

    #[test]
    fn a_name_outside_the_list_is_no_composition() {
        // `intersection` is the CSG spelling; selector intersection is `intersect`.
        for name in ["intersection", "union_all", "box", ""] {
            assert_eq!(SelectorComposition::named(name), None, "{name:?}");
        }
    }

    #[test]
    fn only_the_four_argument_sweep_is_kinematic() {
        assert!(is_kinematic_sweep("sweep", 4));
        for (name, argc) in [
            ("sweep", 2),
            ("sweep", 3),
            ("sweep", 5),
            ("sweep_guided", 4),
            ("box", 4),
        ] {
            assert!(!is_kinematic_sweep(name, argc), "{name}/{argc}");
        }
    }
}
