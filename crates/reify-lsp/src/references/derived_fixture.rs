use reify_ast::{ParsedModule, SubDerivation, SubForm};
use reify_core::ModulePath;

use crate::test_fixtures::find_sub;

/// The derivation `sub <derived_sub_name>` of `parsed` lowered.
pub(super) fn derivation_of<'a>(
    parsed: &'a ParsedModule,
    derived_sub_name: &str,
) -> &'a SubDerivation {
    match &find_sub(parsed, derived_sub_name).form {
        SubForm::Derived(derivation) => derivation,
        other => {
            panic!("fixture must lower a derivation on `sub {derived_sub_name}`, got {other:?}")
        }
    }
}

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
    derivation_of(&parsed, derived_sub_name);
    parsed
}
