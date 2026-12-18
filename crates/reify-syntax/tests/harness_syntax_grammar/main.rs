//! Harness layout, membership and placement: docs/contributor/harness-layout-contract.md.

#[path = "../common/mod.rs"]
mod common;

mod affine_map_spec_example_parses;
mod auto_binding_sites_grammar_tests;
mod auto_type_arg_tests;
mod fn_body_separator_ambiguity_tests;
mod fn_param_default_tests;
mod grammar_contract_tests;
mod indexed_sub_instantiation_parser_tests;
mod keyed_sub_member_block_parser_tests;
mod match_decl_block_parser_tests;
mod member_continuation_ambiguity_tests;
mod numeric_separators_grammar_tests;
mod radix_literals_grammar_tests;
mod sub_decl_specialization_body_parser_tests;
mod sub_placement_spec_example_parses;
mod tracked_ri_parse_guard;
mod undef_literal_tests;
