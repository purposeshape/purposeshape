//! The lowering's grammar-facing contract, read from the same statics the
//! dispatch iterates, so the contract test
//! (tests/harness_syntax_grammar/grammar_contract_tests.rs) and the dispatch
//! cannot drift. docs/prds/v0_6/syntax-lowering-contract.md §6.4.

/// Every CST kind `lower_expr` dispatches on.
pub fn expression_kinds() -> Vec<&'static str> {
    crate::ts_parser::expression_kinds()
}

/// Kinds `lower_expr` lowers that are not `_expression` subtypes, each with
/// the reason it reaches expression lowering anyway.
pub const EXCLUDED_EXPRESSION_KINDS: &[(&str, &str)] = &[(
    "auto_seed",
    "positional auto(<expr>) in call-argument position (constrained-2d-sketch α, \
     task 5506); reached through argument lowering, not an _expression alternative",
)];

/// Every CST kind `lower_source_file`'s declaration table dispatches on.
pub fn declaration_kinds() -> Vec<&'static str> {
    crate::ts_parser::declaration_kinds()
}

/// The pending attachments (annotation, pragma) the source-file loop and every member-list
/// loop handle by policy rather than by a dispatch row.
pub const SHARED_CHILD_KINDS: &[&str] = &crate::ts_parser::SHARED_CHILD_KINDS;
