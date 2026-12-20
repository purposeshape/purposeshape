//! The corpus runner of docs/prds/instances-on-the-core.md section 5.8: it
//! loads every entry under tests/corpus/ and checks the corpus is valid,
//! then compiles and evaluates each ready entry and compares the answers
//! with its rows. It also holds the host's scenarios (section 10).

mod answer_check;
mod bookkeeping;
mod children_limit;
mod compile_step;
mod connection_scenarios;
mod corpus_tree;
mod counts_relation;
mod debug_mode;
mod decision_form;
mod declared_roots;
mod edit_sequence;
mod entry;
mod evaluate_step;
mod expectation;
mod expected_value;
mod forall_set_scenarios;
mod gap_check;
mod gap_relation;
mod host_scenarios;
mod loader_refusal;
mod measure_check;
mod measure_scenarios;
mod member_table_coverage;
mod needs;
mod objective_forms;
mod ordered_answers;
mod parse_check;
mod path_text;
mod placement_scenarios;
mod plan;
mod planning_scenarios;
mod port_scenarios;
mod problem_scenarios;
mod ready;
mod relation_check;
mod relation_forms;
mod row_placement;
mod runs;
mod scenario_builders;
mod scenario_corpus;
mod scenario_inventory;
mod seeded;
mod solve_scenarios;
mod solve_seam_scenarios;
mod solve_settings;
mod solving;
mod state_test_scenarios;
mod two_places;
mod unit_content_scenarios;
mod validity;
mod value_match;
mod whole_corpus;
mod written_units;
