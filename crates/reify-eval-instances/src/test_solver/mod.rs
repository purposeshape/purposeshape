//! The solver of decision D8 (docs/prds/instances-on-the-core.md 5.6),
//! compiled for tests only: under `cfg(test)` and under the `test-solver`
//! feature, which only this crate's own dev-dependency turns on so that the
//! corpus runner can load its entries with it.

mod candidates;
