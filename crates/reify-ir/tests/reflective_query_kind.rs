//! `ReflectiveQueryKind` is the closed set of reflective schema queries a
//! purpose can name as `purpose_param.<member>`. These tests pin its source
//! spellings, the member-name parse that must never drift from them, and the
//! `Display` rendering the GUI and the engine's tracing rely on.

use reify_ir::ReflectiveQueryKind;
use strum::IntoEnumIterator;

/// Every kind with the source spelling it carries today. Written by hand, so
/// `as_str` is pinned by something other than itself.
const SPELLINGS: [(ReflectiveQueryKind, &str); 3] = [
    (ReflectiveQueryKind::Params, "params"),
    (ReflectiveQueryKind::GeometricParams, "geometric_params"),
    (ReflectiveQueryKind::MaterialParams, "material_params"),
];

#[test]
fn as_str_keeps_todays_spellings() {
    for (kind, spelling) in SPELLINGS {
        assert_eq!(kind.as_str(), spelling, "spelling of {kind:?}");
    }
    for kind in ReflectiveQueryKind::iter() {
        assert!(
            SPELLINGS.iter().any(|(k, _)| *k == kind),
            "{kind:?} has no row in the spelling table"
        );
    }
    assert_eq!(SPELLINGS.len(), ReflectiveQueryKind::iter().count());
}

#[test]
fn from_member_name_round_trips_every_kind() {
    for kind in ReflectiveQueryKind::iter() {
        assert_eq!(
            ReflectiveQueryKind::from_member_name(kind.as_str()),
            Some(kind)
        );
    }
}

#[test]
fn from_member_name_rejects_unhandled_members() {
    for member in [
        "ports",
        "sub_entities",
        "constraints",
        "",
        "Params",
        "params ",
    ] {
        assert_eq!(
            ReflectiveQueryKind::from_member_name(member),
            None,
            "{member:?} must not name a reflective query"
        );
    }
}

#[test]
fn display_matches_as_str() {
    for kind in ReflectiveQueryKind::iter() {
        assert_eq!(format!("{kind}"), kind.as_str());
    }
}
