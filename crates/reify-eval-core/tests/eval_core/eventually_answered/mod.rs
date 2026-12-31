//! Every demanded path is answered: for every design, every demand held
//! stable and every order ready work and finished sections are taken in,
//! each demanded path is told a final answer or an error within a bounded
//! number of rounds, and every ring of waits answers "cycle" on each of
//! its nodes, the same from every entry (contract 7.7, 9 and 10). Where
//! that breaks, a request hangs: the GUI shows nothing for a path, and no
//! error explains it.
//!
//! The walks run the real core on small designs of toy kinds, through its
//! public interface, under every order it can take ready work in and every
//! order the sections on two resources can be delivered in, or as many of
//! them as the walk's extent says.
//!
//! That is every order there is, one that passes over a ready entry for as
//! long as it can among them, where the promise is of every fair one. So a
//! run that fails only where a ready entry is starved breaks this stronger
//! statement and not the promise: read it before you call it a fault.
//!
//! One run's choices, the schedule that makes them and the walk of every
//! order are `reify_eval_kind_checks::choices` and `orders`, which the
//! instance layer's own check walks with too.
//!
//! Layout: held_sections.rs holds the two resources whose sections the test
//! lets finish one at a time, and the kinds that run one; kinds.rs holds the
//! kinds of the walks; family.rs says what a family of cases is, and
//! families.rs and families/ hold each, with what is due at each path it is
//! asked for; allowance.rs says what a request may spend; drive.rs drives
//! one core to rest, within bounds, on an empty store or on the one an
//! earlier core left; transcript.rs holds what each request of a run is told
//! to what may be told it, in order; judge.rs says how a run breaks that,
//! and holds each family to a fresh core; walk.rs walks the orders of every
//! way to ask a family's paths; ended.rs walks a request that its budget
//! ends, alone and beside one that is not ended; reached.rs counts what a
//! walk reached; gate_walk.rs says what a walk of each family must reach,
//! and gate.rs holds the tests, gate_edited.rs those of the families whose
//! snapshot is edited under a live request.

mod allowance;
mod drive;
mod ended;
pub(crate) mod families;
mod family;
mod gate;
mod gate_edited;
pub(crate) mod gate_walk;
mod held_sections;
mod judge;
mod kinds;
mod reached;
mod transcript;
mod walk;
