//! The evaluation core driven through its public interface, as a host and
//! as a kind author see it (docs/evaluation-core-contract.md, Part A).
//! Layout: toy.rs holds what several tests share (the toy kinds, the toy
//! kernel, host-side helpers); probe.rs holds the probe, the logging
//! view-opener several tests share; fold.rs holds the fold several tests
//! share; logged.rs holds the wrapper kind that logs runs; constant.rs
//! holds the constant kind the edited snapshots share; warm.rs holds the
//! toy kinds that start from what was there last time, among them the
//! drifting kinds of Q-C12 that the tests of that ruling and of the debug
//! mode's tolerance check share, and the host-side helpers the tests of
//! that subject share; trim_kinds.rs holds the kinds
//! and the census the tests of trimming, of the store's budget and of what
//! the store charges share;
//! adverse_designs.rs holds the bench of adverse designs, every design of
//! the PRD evaluation-core-one-cheap-look's designs file, with the toy
//! kinds only the bench uses;
//! kernels.rs holds the three resource kernels and the kind that makes a
//! value on each, which the tests of children and of what an answer read
//! share; answer_reads.rs holds the tests of what an answer read and what
//! read it; slow.rs holds the toy kind that works long, does its last step
//! on the toy kernel and may meet a transient fault there; tally.rs holds
//! the resource that counts the sections run on it, which the sectioned
//! kinds of several modules share; every_order.rs holds the permutations
//! several tests ask in; held_record.rs holds the record a world keeps of
//! what happens to the things its resources make, which the toy kernel
//! notes and the rules of released_once judge; kernel_notes.rs holds the
//! tests of what the toy kernel notes in that record through a real core;
//! versioned.rs holds the resource whose outside engine states a version
//! and the kind that runs a section on it, which engines.rs, the
//! fingerprint's tests and the store-validity family share; engines.rs
//! holds the tests of an outside engine's version in the key;
//! scheduling.rs holds the tests of the order ready work starts in;
//! ticking.rs holds the clock the tests of time budgets advance, and
//! time_budget.rs those tests; eventually_answered/ walks small designs
//! under every order of ready work and of delivered sections;
//! each other module holds the tests of one subject, with any kind only
//! one of its tests uses.

mod adverse_designs;
mod answer_reads;
mod belonging;
mod bindings;
mod bodies;
mod budgets;
mod building;
mod changed_from_above;
mod cheap_look;
mod children;
mod constant;
mod contents;
mod cycles;
mod debug_mode;
mod declared_child_flags;
mod demand_changes;
mod determinism;
mod ending;
mod engines;
mod eventually_answered;
mod eventually_answered_wider;
mod every_order;
mod failures;
mod fingerprint;
mod fold;
mod freshness;
mod freshness_questions;
mod growth;
mod hash;
mod held_record;
mod how_groups_are_formed;
mod inheritance;
mod inherited_children;
mod inherited_unfinished;
mod inherited_view_openers;
mod joining;
mod kernel_notes;
mod kernels;
mod last_waiter;
mod limit_changes;
mod limits;
mod logged;
mod must_not_compile;
mod narrowing;
mod narrowing_host;
mod narrowing_timing;
mod nested_views;
mod outside;
mod outside_kinds;
mod panics_beside_the_body;
mod past_the_core;
mod path_in_a_result;
mod previous;
mod previous_questions;
mod probe;
mod reading;
mod released_once;
mod reordered_reads;
mod rested_on;
mod rested_on_check;
mod rested_on_frame;
mod rested_on_not_filed;
mod roots;
mod scheduling;
mod sections;
mod sections_started_again;
mod seeding;
mod sequences;
mod shown_now;
mod shown_while_joined;
mod slow;
mod snapshot_function;
mod snapshot_function_wider;
mod snapshots;
mod store;
mod store_budget;
mod store_charge;
mod store_validity;
mod store_validity_wider;
mod structure;
mod t_model;
mod tally;
mod ticking;
mod time_budget;
mod tolerance_check;
mod told_for_a_node;
mod toy;
mod trial_truth;
mod trial_truth_wider;
mod trim_kinds;
mod trimming;
mod two_places;
mod unassigned_parts;
mod versioned;
mod views;
mod warm;
