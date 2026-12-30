//! The evaluation core: runs node bodies against snapshots of inputs, as
//! Part A of docs/evaluation-core-contract.md specifies.

mod answer;
mod budget;
mod builder;
mod cancel;
mod charge;
mod clock;
mod confirm;
mod confirming;
mod content;
mod core_id;
mod counters;
mod cx;
mod cycle;
mod declaration;
mod declared_children;
mod demand;
mod dependence;
mod description;
mod display;
mod dropped_sections;
mod engine;
mod entry;
mod erased_kind;
mod event;
mod executor;
mod failure;
mod fingerprint;
mod finish;
mod hash;
mod held;
mod host;
mod in_progress;
mod index;
mod input;
mod intermediate;
mod job;
mod kept;
mod kept_race;
mod kept_set;
mod key;
mod kind;
mod kind_id;
mod kinds;
mod limit_check;
mod limits;
mod lookup;
mod mailbox;
mod nonce;
mod outcome;
mod past_core;
mod path;
mod path_table;
mod previous;
mod priority;
mod produced;
mod progress;
mod reach;
mod read;
mod read_answers;
mod ready;
mod recipe;
mod record;
mod recorder;
mod rederive;
mod reference;
mod requests;
mod rerun;
mod resolve;
mod resource;
mod rested_on;
mod schedule;
mod section;
mod serve;
mod snapshot;
mod step;
mod store;
mod substitution;
mod task;
mod trim;
mod unrepeatable;
mod view;
mod waits;
mod wake;
mod wanted;

pub use answer::Answer;
pub use budget::Budget;
pub use builder::Builder;
pub use clock::Clock;
pub use counters::{Counters, DisplayRuns};
pub use cx::Cx;
pub use declaration::{Binding, Declaration};
pub use demand::Demand;
pub use description::Description;
pub use engine::OutsideEngine;
pub use event::{ClaimFailure, Event, Rederived, RequestError, RequestId};
pub use executor::Turn;
pub use failure::{BesideBody, Failure, OutsideFailure, ResourceDeath};
pub use fingerprint::Fingerprint;
pub use hash::Hash128;
pub use held::{Held, Release};
pub use host::Core;
pub use input::{Input, InputKey, Limit};
pub use kind::Kind;
pub use kind_id::KindId;
pub use kinds::DuplicateKind;
pub use outcome::{Erased, Outcome, Value};
pub use past_core::resources_waiting_past_their_core;
pub use path::{Path, Root};
pub use previous::Previous;
pub use priority::Priority;
pub use produced::Produced;
pub use reach::ResourceReach;
pub use read::Read;
pub use read_answers::ReadAnswers;
pub use reference::Ref;
pub use requests::Request;
pub use schedule::Schedule;
pub use section::Section;
pub use snapshot::{Snapshot, SnapshotId};
pub use step::{Link, Space, Step, StepKey};
pub use store::{Store, StoredResult};
pub use substitution::Substitution;
pub use view::{View, Viewed};
pub use wake::WakeHandle;
pub use wanted::Wanted;

/// Whether the scratch break `name` is switched on, by the environment
/// variable T4_BREAK.
pub(crate) fn scratch(name: &str) -> bool {
    static ON: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    ON.get_or_init(|| std::env::var("T4_BREAK").ok()).as_deref() == Some(name)
}

/// `scratch`, where the break is about to act otherwise than the core does.
/// Counts it, writing the count to the file the environment variable
/// T4_ACTED names, if any, each time it is a power of two.
pub(crate) fn scratch_acts(name: &str) -> bool {
    use std::sync::atomic::{AtomicU64, Ordering};
    static ACTED: AtomicU64 = AtomicU64::new(0);
    if !scratch(name) {
        return false;
    }
    let acted = ACTED.fetch_add(1, Ordering::Relaxed) + 1;
    if acted.is_power_of_two()
        && let Some(file) = std::env::var_os("T4_ACTED")
    {
        std::fs::write(file, format!("{name} acted at least {acted} times\n"))
            .expect("the file T4_ACTED names can be written");
    }
    true
}

/// Counts how often a run comes to a place, printed at each power of two.
pub(crate) fn scratch_reached(name: &str) {
    static REACHED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let reached = REACHED.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    if reached.is_power_of_two() {
        eprintln!("REACH {name} {reached}");
    }
}

/// `scratch_reached`, of a second place.
pub(crate) fn scratch_reached_closed(name: &str) {
    static REACHED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let reached = REACHED.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    if reached.is_power_of_two() {
        eprintln!("REACH {name} {reached}");
    }
}
