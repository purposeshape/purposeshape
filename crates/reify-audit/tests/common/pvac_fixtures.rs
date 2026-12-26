//! The C1′ fixture tree the PVAC test binaries share: the stdlib result
//! structures, the CLEAN declaration and the C1′-2 registry entry PVAC reads,
//! the paths each is written at, and the one-edit helper every case builds
//! its variant with. A change to the fixture's shape is made here once, so
//! `tests/pvac.rs` (driving `pvac::check`) and `tests/pvac_cli.rs` (driving
//! the binary) cannot drift apart.
//!
//! # How it is wired in
//!
//! Declared by each consuming test binary as
//! `#[path = "common/pvac_fixtures.rs"] mod pvac_fixtures;` rather than
//! through `common/mod.rs`, matching `common/cli_fixture.rs`: a plain module
//! file in `tests/common/` compiles into its consumers and never becomes a
//! test binary of its own. It holds no test, and every item is used by both
//! consumers, so it needs no `dead_code` allowance; the line numbers only
//! `tests/pvac.rs` asserts stay there.

/// Where the one stdlib file is written.
pub const STDLIB_RES: &str = "crates/reify-compiler/stdlib/res.ri";
/// Where the C1′ declaration is written.
pub const DECL: &str = "crates/demo/src/decl.rs";
/// Where the C1′-2 registry file is written.
pub const REGISTRY: &str = "crates/demo/src/registry.rs";

/// The stdlib: `Res` (a, b, c) at line 1 and `Other` (x) at line 7.
pub const RES_RI: &str = "structure def Res {\n\
    \x20   param a : Int = 1\n\
    \x20   param b : Int = 2\n\
    \x20   param c : Int = 3\n\
    }\n\
    \n\
    structure def Other {\n\
    \x20   param x : Int = 1\n\
    }\n";

/// The CLEAN declaration of `demo::produce` for `Res`, its header at line 4:
/// `a` populated, `b` degraded (no upgrade), `c` allowlisted to #1.
pub const CLEAN_DECL: &str = r#"use reify_ir::field_disposition::{AllowlistedField, DegradedField, FieldDispositionDeclaration};

#[rustfmt::skip]
pub(crate) const DEMO_RES_DISPOSITIONS: FieldDispositionDeclaration = FieldDispositionDeclaration {
    producer: "demo::produce",
    structure: "Res",
    populated: &[
        "a",
    ],
    degraded: &[
        DegradedField { field: "b", reason: "the demo solve never computes it", upgrade: None },
    ],
    allowlisted: &[
        AllowlistedField { field: "c", owner: 1 },
    ],
};
"#;

/// A C1′-2 registry file admitting `Res.extra`, a field `Res` does not
/// declare, to #3; its header at line 4.
pub const REGISTRY_RS: &str = r#"use reify_ir::field_disposition::UndeclaredWrite;

#[rustfmt::skip]
pub(crate) const RES_EXTRA_UNDECLARED_WRITE: UndeclaredWrite = UndeclaredWrite { structure: "Res", field: "extra", owner: 3 };
"#;

/// `base` with `from` replaced by `to`; `from` must occur in it exactly once.
pub fn edited(base: &str, from: &str, to: &str) -> String {
    assert_eq!(
        base.matches(from).count(),
        1,
        "the fixture edit {from:?} must match exactly once"
    );
    base.replacen(from, to, 1)
}
