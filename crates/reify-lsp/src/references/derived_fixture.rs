use reify_ast::ParsedModule;
use reify_core::ModulePath;

use crate::test_fixtures::find_sub;

/// Parse a derived-sub fixture, asserting that it parses clean and that
/// `sub <derived_sub_name>` lowered a derivation. A fixture that silently
/// lost its derivation would make every assertion on it pass vacuously.
pub(super) fn parse_derived_fixture(source: &str, derived_sub_name: &str) -> ParsedModule {
    let parsed = reify_syntax::parse(source, ModulePath::single("derived"));
    assert!(
        parsed.errors.is_empty(),
        "derived-sub fixture must parse clean: {:?}",
        parsed.errors
    );
    assert!(
        find_sub(&parsed, derived_sub_name).derivation.is_some(),
        "fixture must lower a derivation on `sub {derived_sub_name}`"
    );
    parsed
}
