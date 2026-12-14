use super::*;

// ── Keyed-member identity (step-5 RED / task 3930 β) ─────────────────────
// `MemberKey` + `keyed_member_cell` + `KeyedMember` encode the key-addressed
// NodeId path (`Widget.vents["intake"]`) — the stable replacement for the
// positional `[N]` member identity.

#[test]
fn member_key_path_segment_is_bracketed_debug_quoted() {
    // Rust `{:?}` Debug-formats a plain String as a double-quoted literal,
    // so the segment is provably `vents["intake"]`.
    let key = MemberKey::new("intake");
    assert_eq!(key.path_segment("vents"), r#"vents["intake"]"#);
}

#[test]
fn keyed_member_cell_carries_key_in_nodeid_path() {
    let cell = keyed_member_cell("Widget", "vents", &MemberKey::new("intake"));
    // The cell's member slot is the key-addressed segment …
    assert_eq!(cell.member, r#"vents["intake"]"#);
    // … and its Display (entity.member) is the full key-addressed NodeId path.
    assert_eq!(format!("{}", cell), r#"Widget.vents["intake"]"#);
}

#[test]
fn keyed_member_bundles_key_and_cell() {
    let km = KeyedMember::new("Widget", "vents", MemberKey::new("intake"));
    assert_eq!(km.key, MemberKey::new("intake"));
    assert_eq!(
        km.cell,
        keyed_member_cell("Widget", "vents", &MemberKey::new("intake"))
    );
    assert_eq!(format!("{}", km.cell), r#"Widget.vents["intake"]"#);
}
