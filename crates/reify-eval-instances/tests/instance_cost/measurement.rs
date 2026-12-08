//! A model loaded on a host of its own, demanded in one of two shapes, and
//! what the host's core counted by the time the root's summary answered.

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

pub struct Measurement {
    pub counts: CoreCounts,
    pub stored: StoredResults,
    pub summary: Result<HostAnswer, DemandError>,
}

pub fn measure(model: Model, n: usize, asking: Asking) -> Measurement {
    let text = model.source(n);
    let definitions = compile_entry(Path::new("/nonexistent/instance-cost.ri"), &text)
        .unwrap_or_else(|refusal| {
            panic!("the second output lowers {} at N={n}: {refusal:?}", model.name())
        })
        .definitions;
    let asm = DefinitionName::new(None, PathName::new("Asm").expect("an identifier"));
    let mut host = Host::new();
    let loaded = host.load(&definitions, &MemberKinds::built(), &[asm], &Settings::default());
    if asking == Asking::OneAfterAnother {
        for at in model.one_after_another(n) {
            host.answer(&loaded, &at)
                .unwrap_or_else(|error| panic!("`{at}` names a node: {error}"));
        }
    }
    let summary = host.answer(&loaded, &path("Asm/summary"));
    Measurement {
        counts: host.counts(),
        stored: host.stored_results(),
        summary,
    }
}

/// The sizes N each model is measured at, besides N = 1.
pub fn sizes() -> Vec<usize> {
    vec![100]
}
