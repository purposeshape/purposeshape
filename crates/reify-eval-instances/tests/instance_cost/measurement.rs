//! A model loaded on a host of its own, demanded in one of two shapes, and
//! what the host's core counted by the time the root's summary answered.

use std::env::{self, VarError};
use std::path::Path;

use reify_core::{DefinitionName, PathName};
use reify_eval_instances::{
    CoreCounts, DemandError, Host, HostAnswer, MemberKinds, Settings, StoredResults,
};
use reify_eval_source::compile_entry;

use crate::models::{Model, path};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Asking {
    /// Only the root's summary, in one request: what `check` asks.
    Together,
    /// Each of the model's `one_after_another` paths in a request of its
    /// own, then the root's summary.
    OneAfterAnother,
}

impl Asking {
    pub fn name(self) -> &'static str {
        match self {
            Asking::Together => "together",
            Asking::OneAfterAnother => "one after another",
        }
    }
}

pub struct Measurement {
    pub counts: CoreCounts,
    pub stored: StoredResults,
    pub summary: Result<HostAnswer, DemandError>,
}

pub fn measure(model: Model, n: usize, asking: Asking) -> Measurement {
    let text = model.source(n);
    let definitions = compile_entry(Path::new("/nonexistent/instance-cost.ri"), &text)
        .unwrap_or_else(|refusal| {
            panic!(
                "the second output lowers {} at N={n}: {refusal:?}",
                model.name()
            )
        })
        .definitions;
    let asm = DefinitionName::new(None, PathName::new("Asm").expect("an identifier"));
    let mut host = Host::new();
    let loaded = host.load(
        &definitions,
        &MemberKinds::built(),
        &[asm],
        &Settings::default(),
    );
    if asking == Asking::OneAfterAnother {
        for (at, expected) in model.one_after_another(n) {
            let answer = host.answer(&loaded, &at);
            assert!(
                expected.met_by(&answer),
                "{} at N={n}: `{at}` answers {answer:?}, not a {expected:?}",
                model.name()
            );
        }
    }
    let summary = host.answer(&loaded, &path("Asm/summary"));
    Measurement {
        counts: host.counts(),
        stored: host.stored_results(),
        summary,
    }
}

/// Widens the sizes measured outside the gate, to a comma-separated list.
const WIDEN: &str = "REIFY_INSTANCES_COST_SIZES";

/// The sizes N each model is measured at, besides N = 1: the gate's 100,
/// unless `WIDEN` names others.
// REIFY_INSTANCES_COST_SIZES=100,1000,10000 cargo test --release -p reify-eval-instances --test instance_cost -- --nocapture --test-threads=1
pub fn sizes() -> Vec<usize> {
    match env::var(WIDEN) {
        Err(VarError::NotPresent) => vec![100],
        Ok(text) => text
            .split(',')
            .map(|size| match size.trim().parse() {
                Ok(n) if n > 0 => n,
                _ => panic!("{WIDEN}={text:?} is not a comma-separated list of positive sizes"),
            })
            .collect(),
        Err(unreadable) => panic!("{WIDEN} cannot be read: {unreadable}"),
    }
}

/// The head of the table `row` gives rows of.
pub const TABLE_HEAD: &str = "| model | N | asking | body runs by kind | body runs | store lookups | paths resolved \
     | index entries touched | sections | answers re-derived | stored results \
     | stored results by kind |\n\
     |---|---:|---|---|---:|---:|---:|---:|---:|---:|---:|---|";

/// `measurement` of `model` at `n`, asked `asking`, as a row of the table
/// `TABLE_HEAD` heads. Each kind is named by its id text without the
/// `instances.` every kind of this crate shares, and only where non-zero.
pub fn row(model: Model, n: usize, asking: Asking, measurement: &Measurement) -> String {
    let counts = &measurement.counts;
    let stored = &measurement.stored;
    format!(
        "| {} | {n} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} |",
        model.name(),
        asking.name(),
        non_zero(counts.body_runs.by_kind()),
        counts.body_runs.total(),
        counts.store_lookups,
        counts.paths_resolved,
        counts.index_entries_touched,
        counts.sections,
        counts.answers_rederived,
        stored.total(),
        non_zero(stored.by_kind()),
    )
}

fn non_zero(by_kind: impl Iterator<Item = (&'static str, u64)>) -> String {
    by_kind
        .filter(|(_, count)| *count > 0)
        .map(|(kind, count)| {
            let short = kind.strip_prefix("instances.").unwrap_or(kind);
            format!("{short}={count}")
        })
        .collect::<Vec<_>>()
        .join(", ")
}
