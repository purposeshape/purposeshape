//! OCCT boolean-operation tests, split from harness_occt by #11293. A member's subject is a boolean (BRepAlgoAPI
//! fuse/cut/common, the n-ary single-pass fuse that pattern realization runs on, the splitter) or a guard on how boolean
//! builds run; a boolean test that uses `tests/common/` belongs in harness_occt_measurement. Layout: docs/contributor/harness-layout-contract.md.

mod boolean_op_history_integration;
mod boolean_parallel_determinism;
mod boolean_single_build_guard;
mod fuse_all_integration;
mod pattern_differential_integration;
mod pattern_single_pass_counter;
mod split_integration;
