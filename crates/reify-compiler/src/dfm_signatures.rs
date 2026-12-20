//! The static result type of the DFM predicate builtin (#11885):
//! `fits_build_volume(part_bbox, envelope_bbox[, severity_or_rule])` is a
//! `Bool`.
//!
//! Without this, the call falls through to the first-arg fallback and types
//! as its first argument, a `BoundingBox`, so the stdlib `FitsBuildVolume`
//! constraint def's predicate is not a `Bool`. Its eval body,
//! `fits_build_volume` in `reify-stdlib/src/dfm.rs`, answers `Value::Bool`, or
//! `Value::Undef` for a malformed input; the ruling is
//! docs/prds/v0_6/process-dfm-completion.md §2.1,
//! `fits_build_volume(part, envelope) -> Bool`.
//!
//! This slice is retired by the builtin-signature registry. #6006 (registry
//! τ4) registers the row and removes the name from this family in the same
//! diff, since `registry_rows_are_disjoint_from_every_family` reds while both
//! claim it; #6014 (registry ω), which deletes every `BUILTIN_NAME_FAMILIES`
//! slice, removes it at the latest.

use reify_core::Type;

pub(crate) const DFM_PREDICATE_NAMES: &[&str] = &["fits_build_volume"];

/// The result type of a DFM predicate builtin, by exact name; `None` for any
/// other name.
pub(crate) fn dfm_predicate_result_type(name: &str) -> Option<Type> {
    // The slice, not a `match`, decides membership: it is what every
    // `BUILTIN_NAME_FAMILIES` guard sees, so the typing cannot reach a name
    // outside those guards.
    DFM_PREDICATE_NAMES.contains(&name).then_some(Type::Bool)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_family_name_resolves_to_bool_and_the_slice_holds_exactly_them() {
        let fixture = ["fits_build_volume"];

        for name in fixture {
            assert_eq!(dfm_predicate_result_type(name), Some(Type::Bool), "{name}");
            assert!(
                DFM_PREDICATE_NAMES.contains(&name),
                "{name} missing from DFM_PREDICATE_NAMES"
            );
        }
        assert_eq!(
            DFM_PREDICATE_NAMES.len(),
            fixture.len(),
            "DFM_PREDICATE_NAMES holds a name the fixture does not: {DFM_PREDICATE_NAMES:?}"
        );
    }

    #[test]
    fn non_family_names_resolve_to_none() {
        let outsiders = [
            "bounding_box",
            "iso_it_tolerance",
            "gravity",
            "FitsBuildVolume",
            "",
            "not_a_dfm_predicate",
        ];

        for name in outsiders {
            assert_eq!(dfm_predicate_result_type(name), None, "{name}");
            assert!(
                !DFM_PREDICATE_NAMES.contains(&name),
                "{name} must not be in DFM_PREDICATE_NAMES"
            );
        }
    }
}
