//! The runner's cores run in the core's debug mode (contract 4.4,
//! docs/prds/instances-on-the-core.md section 12.2 φ): every final answer
//! is re-derived from its snapshot's index.

use reify_eval_instances::{Host, HostAnswer, MemberKinds, Settings};

use crate::scenario_builders::{compiled, in_entry, path};
use crate::solving::{load, solving_host_and_kinds};

const SOURCE: &str = "structure def A { param t : Length = 1mm  let u = t * 2 }\n";

/// Each way the runner builds a core, by what builds it: every corpus
/// flow's, and every scenario test's.
fn runners_hosts() -> [(&'static str, (Host, MemberKinds)); 2] {
    [
        ("solving_host_and_kinds", solving_host_and_kinds()),
        ("Host::debugging", (Host::debugging(), MemberKinds::built())),
    ]
}

#[test]
fn the_runners_cores_run_in_debug_mode() {
    let definitions = compiled(SOURCE);
    for (built_by, (mut host, kinds)) in runners_hosts() {
        let loaded = load(
            &mut host,
            &definitions,
            &kinds,
            &[in_entry("A")],
            &Settings::default(),
            None,
        );
        let answer = host
            .answer(&loaded, &path("A.u"))
            .unwrap_or_else(|error| panic!("`A.u` can be asked: {error}"));
        assert!(
            matches!(answer, HostAnswer::Value(_)),
            "`A.u` on the host {built_by} builds answers a value, not {answer:?}"
        );
        assert!(
            host.counts().answers_rederived > 0,
            "the core of the host {built_by} builds re-derives its final answers, as the \
             debug mode does; it re-derived none"
        );
    }
}
