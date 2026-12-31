//! What an instance costs, measured on the core's counters (PRD υ): the
//! models of docs/notes/instances-cost-report.md, each loaded on a host of
//! its own and demanded together or one path after another. The gate claims
//! that N identical instances asked one after another cost the body runs of
//! one, and that equal values made at N sites are one stored result.
//! REIFY_INSTANCES_COST_SIZES widens the sizes measured outside the gate.
//! What one solve over many joined unknowns takes in time is printed by hand,
//! never in the gate (`wide_solve`).

mod measurement;
mod models;
mod sharing;
mod wide_solve;
