//! On-disk fixtures for a file-backed document that imports a sibling
//! module, shared by more than one module's tests. Single-text fixtures live
//! in `crate::test_fixtures`.

use std::path::Path;

use tower_lsp::lsp_types::Url;

/// `parts.ri`: a public `Pulley` whose `d` is 10mm.
pub(crate) const PULLEY_10MM: &str =
    "module parts\npub structure def Pulley {\n    param d : Length = 10mm\n}\n";

/// A `main.ri` whose `#cfg(feature = "pulleys")`-gated import of `parts` is
/// its only source of `Pulley`, referenced in type position. An import gated
/// out leaves `Pulley` an unknown type, a hard Error, as in reify-cli's
/// `cli_check_cfg.rs`: one under the host default, none under
/// `feature=pulleys`.
pub(crate) const FEATURE_GATED_ENTRY: &str = "module main\n#cfg(feature = \"pulleys\")\nimport parts\n\nstructure def Rig {\n    param marker : Pulley\n}\n";

/// Write [`PULLEY_10MM`] to `dir` as `parts.ri`, returning its path.
pub(crate) fn write_pulley_parts(dir: &Path) -> std::path::PathBuf {
    let parts = dir.join("parts.ri");
    std::fs::write(&parts, PULLEY_10MM).expect("write parts.ri");
    parts
}

/// Write [`PULLEY_10MM`] as `parts.ri` and [`FEATURE_GATED_ENTRY`] as
/// `main.ri` into `dir`, and return the entry's URI.
pub(crate) fn write_feature_gated_entry(dir: &Path) -> Url {
    write_pulley_parts(dir);
    let entry = dir.join("main.ri");
    std::fs::write(&entry, FEATURE_GATED_ENTRY).expect("write main.ri");
    Url::from_file_path(&entry).expect("file uri")
}

/// A `main.ri` with two `#cfg`-gated imports binding the same `Pulley`, the
/// platform-module pattern of `examples/conditional_compilation`: feature `a`
/// keeps `parts_a`'s import, feature `b` keeps `parts_b`'s. The last
/// `Pulley` in the text is its use in type position, `param marker : Pulley`.
pub(crate) const CFG_GATED_PAIR_ENTRY: &str = "module main\n#cfg(feature = \"a\")\nimport parts_a.{Pulley}\n#cfg(feature = \"b\")\nimport parts_b.{Pulley}\nstructure def Rig {\n    param marker : Pulley\n}\n";

/// `parts_a.ri`, the feature-`a` home of [`CFG_GATED_PAIR_ENTRY`]'s `Pulley`.
pub(crate) const PARTS_A_PULLEY: &str =
    "module parts_a\npub structure def Pulley {\n    param d : Length = 10mm\n}\n";

/// `parts_b.ri`, the feature-`b` home of [`CFG_GATED_PAIR_ENTRY`]'s `Pulley`.
pub(crate) const PARTS_B_PULLEY: &str =
    "module parts_b\npub structure def Pulley {\n    param d : Length = 20mm\n}\n";

/// The cfg under which [`CFG_GATED_PAIR_ENTRY`] keeps only `parts_b`'s import.
pub(crate) fn feature_b_cfg() -> reify_compiler::cfg::CfgSet {
    reify_compiler::cfg::CfgSet::from_args(["feature=b"]).expect("`feature=b` is a valid cfg")
}
