//! The list of PRD docs/prds/instances-on-the-core.md task τ (#10663),
//! docs/notes/instances-sources-that-stop-compiling.md: every tracked `.ri`
//! file the existing compile accepts and the second output refuses, and every
//! one whose meaning a stated syntactic test says may change.
//!
//! In the gate, `the_list` sweeps a fixture repository. The workspace run is
//! `REIFY_SOURCES_SWEEP_OUT=<file> cargo test --release -p reify-eval-source
//! --test sources_that_stop_compiling -- --nocapture the_list`.
//! `old_compile_untouched` (scenario S1 of docs/prds/solve-on-the-core.md) is
//! the one test of this target that reads the workspace's tracked files in
//! the gate.

mod both_refuse_tests;
mod compiles;
mod definitions;
mod fixture_sources;
mod fixture_tree;
mod lines;
mod meaning;
mod old_compile_untouched;
mod own_diagnostics;
mod part_one_tests;
mod part_two_tests;
mod report;
mod rulings;
mod sweep;
mod the_list;
mod tracked;
mod unexplained_tests;
