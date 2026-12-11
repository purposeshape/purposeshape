//! The lowering's grammar-facing contract, read from the same statics the
//! dispatch iterates, so the contract test
//! (tests/harness_syntax_grammar/grammar_contract_tests.rs) and the dispatch
//! cannot drift. docs/prds/v0_6/syntax-lowering-contract.md §6.4.

/// Every CST kind `lower_expr` dispatches on.
// G-allow: contract surface (PRD syntax-lowering-contract D8, §6.4); its consumer is harness_syntax_grammar::grammar_contract_tests, which cannot name ts_parser's private EXPR_LOWERERS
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
// G-allow: contract surface (PRD syntax-lowering-contract D8, §6.4); its consumer is harness_syntax_grammar::grammar_contract_tests, which cannot name ts_parser's private DECLARATION_LOWERERS
pub fn declaration_kinds() -> Vec<&'static str> {
    crate::ts_parser::declaration_kinds()
}

/// The pending attachments (annotation, pragma) the source-file loop and every member-list
/// loop handle by policy rather than by a dispatch row.
pub const SHARED_CHILD_KINDS: &[&str] = &crate::ts_parser::SHARED_CHILD_KINDS;

/// One handled container: its CST kind, the kind each body item is wrapped in (if any),
/// and every child kind its loop dispatches, `SHARED_CHILD_KINDS` aside.
pub struct HandledChildKinds {
    pub container: &'static str,
    pub wrapper: Option<&'static str>,
    pub kinds: Vec<&'static str>,
}

/// Every container a member-list spec lowers, and `source_file`.
// G-allow: contract surface (PRD syntax-lowering-contract D8, §6.4); its consumer is harness_syntax_grammar::grammar_contract_tests, and S9 γ #8732's B2 matrix is its planned second reader
pub fn handled_child_kinds() -> Vec<HandledChildKinds> {
    crate::ts_parser::handled_container_rows()
        .into_iter()
        .map(|(container, wrapper, kinds)| HandledChildKinds {
            container,
            wrapper,
            kinds,
        })
        .collect()
}

/// Child kinds a handled container's member loop does not dispatch, as
/// (container, kind, what lowers it instead).
pub const EXCLUDED_CHILD_KINDS: &[(&str, &str, &str)] = &[
    (
        "structure_definition",
        "type_parameters",
        "header: lower_type_parameters",
    ),
    (
        "occurrence_definition",
        "type_parameters",
        "header: lower_type_parameters",
    ),
    (
        "trait_declaration",
        "type_parameters",
        "header: lower_type_parameters",
    ),
    (
        "structure_definition",
        "trait_bound_list",
        "header: find_trait_bound_refs",
    ),
    (
        "occurrence_definition",
        "trait_bound_list",
        "header: find_trait_bound_refs",
    ),
    (
        "trait_declaration",
        "trait_bound_list",
        "header: the trait refinement list, find_trait_refinement_list",
    ),
    (
        "purpose_declaration",
        "purpose_param",
        "header: each param a leaf lowered by lower_purpose_params",
    ),
    (
        "purpose_declaration",
        "type_parameters",
        "header: lower_type_parameters",
    ),
    (
        "constraint_definition",
        "type_parameters",
        "header: lower_type_parameters",
    ),
];

/// Grammar rules with an item repeat that no member-list spec lowers, each with the reason
/// it runs its own loop (docs/prds/v0_6/syntax-lowering-contract.md §6.3).
pub const EXCLUDED_CONTAINERS: &[(&str, &str)] = &[
    ("connect_body", "comma-separated mappings, no member kinds"),
    ("relate_block", "relation_member expression lists"),
    ("sub_relate_block", "relation_member expression lists"),
    ("joint_body", "relation_member expression lists"),
    (
        "keyed_member_block",
        "entries; each override body is a specialization_body, lowered through \
         SPECIALIZATION_BODY",
    ),
    (
        "field_source_sampled",
        "`key = value` config entries, each a leaf lowered by lower_field_config (η #9350)",
    ),
    (
        "field_source_imported",
        "`key = value` config entries, each a leaf lowered by lower_field_config (η #9350)",
    ),
    ("meta_block", "its own item kind, meta_entry"),
    (
        "match_arm_decl_block",
        "its own item kind, match_arm_decl_arm",
    ),
    ("fn_body", "its own item kind, fn_let_binding"),
    ("interpolated_string", "string content, not members"),
];
