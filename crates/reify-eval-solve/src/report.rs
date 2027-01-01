//! A group's report node (docs/prds/solve-on-the-core.md sections 5.4 and
//! 5.8), declared by the planning node, bound its instance and writer,
//! passed on, and its group as a constant, as the solve is. It reads its
//! group's solve with a plain read, so it is never on a ring its solve is
//! on (PRD 8): where the solve answers a result, there is no loop to
//! report; where it answers "cycle", it builds the report for the loop
//! (leaf η #11843) from its side of the ring, which the instance crate
//! reads (`loop_side::loop_side`, layout knowledge staying there,
//! decision D2), by the pure [`loop_report`]; a solve's other own failure
//! it answers as its own; any other failure blocks it, and so does a read
//! of its side of the ring that failed (never "cycle": those reads are off
//! the ring).

use reify_eval_core::{
    Binding, Cx, Declaration, Hash128, Input, Kind, KindId, Produced, Ref, Step,
};
use reify_eval_instances::before_trial::{self, INSTANCE, WRITER};
use reify_eval_instances::loop_side::{self, CycleProbe, LoopSide};
use reify_eval_instances::{Group, LoopReport, SolveReport, SolveResult};

use crate::core_seam::{self, Read};
use crate::kind_ids;

/// The binding naming the node's group's solve.
const SOLVE: &str = "solve";
/// The binding holding the node's group.
const GROUP: &str = "group";

/// The report node of `group`, whose solve is at `solve` below the
/// planning node, as the planning node declares it.
pub(crate) fn declared(solve: Step, group: &Group) -> Declaration {
    let passed = |name: &str| Binding::Passed(Ref::binding(name));
    Declaration::new(kind_ids::REPORT)
        .bind(SOLVE, Binding::Declarer(vec![solve]))
        .bind(INSTANCE, passed(INSTANCE))
        .bind(WRITER, passed(WRITER))
        .bind(
            GROUP,
            Binding::Constant(Input::of(group.clone(), group.content())),
        )
}

pub(crate) struct ReportKind;

impl Kind for ReportKind {
    type Out = SolveReport;
    const ID: KindId = kind_ids::REPORT;
    const VERSION: u32 = 4;

    async fn run(cx: &Cx) -> Produced<SolveReport> {
        let solve = Ref::binding(SOLVE);
        match core_seam::read::<SolveResult>(cx, &solve).await {
            Read::Value(_) => core_seam::value(SolveReport { for_loop: None }),
            Read::Cycle => for_loop(cx).await,
            Read::SolvesOwn(failure) => core_seam::shared(failure),
            Read::Absent | Read::Failed => core_seam::blocked_by(solve),
        }
    }

    fn content(out: &SolveReport) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(out: &SolveReport) -> u64 {
        u64::try_from(std::mem::size_of_val(out)).unwrap_or(u64::MAX)
    }
}

/// The report for the loop the node's solve is on, from its side of the
/// ring; blocked by what failed where a read of it failed.
async fn for_loop(cx: &Cx) -> Produced<SolveReport> {
    let group = match core_seam::constant::<Group, SolveReport>(cx, GROUP).await {
        Ok(group) => group,
        Err(answered) => return answered,
    };
    let problem = match before_trial::problem(cx).await {
        Ok(problem) => problem,
        Err(failed) => return core_seam::blocked_by(failed.at().clone()),
    };
    match loop_side::loop_side(cx, &problem, &group.unknowns, &SeamProbe).await {
        Ok(side) => core_seam::value(SolveReport {
            for_loop: Some(loop_report(&side)),
        }),
        Err(failed) => core_seam::blocked_by(failed.at().clone()),
    }
}

/// Tells the core's cycle apart for `loop_side`, through this crate's seam.
struct SeamProbe;

impl CycleProbe for SeamProbe {
    async fn cycles_at(&self, cx: &Cx, at: &Ref) -> bool {
        core_seam::cycles_at(cx, at).await
    }
}

/// The report for a loop seen from one solve's side of it (PRD 5.8): the
/// solves, each instance a closing read is written for or leads to, then
/// its own instance; each closing read's source, whose text the host
/// attaches when it shows the report; and where an `auto` would
/// decide the loop in one place, each unknown the closing reads read, then
/// the group's own unknowns; each once, in the order the side gives its
/// reads (the writer's), so the two solves of a ring of two give one
/// report. A side with no place of its own reports nothing it can name.
pub(crate) fn loop_report(side: &LoopSide) -> LoopReport {
    let Some(own) = &side.own else {
        return LoopReport {
            solves: Vec::new(),
            closing_reads: Vec::new(),
            auto_at: Vec::new(),
        };
    };
    let mut solves = Vec::new();
    let mut closing_reads = Vec::new();
    let mut auto_at = Vec::new();
    for read in &side.reads {
        once(&mut solves, &read.of);
        for instance in &read.leads_to {
            once(&mut solves, instance);
        }
        once(&mut closing_reads, &read.source);
        for unknown in &read.unknowns {
            once(&mut auto_at, unknown);
        }
    }
    once(&mut solves, own);
    for unknown in &side.unknowns {
        once(&mut auto_at, unknown);
    }
    LoopReport {
        solves,
        closing_reads,
        auto_at,
    }
}

/// Adds `item` to `list` where it is not there yet.
fn once<T: Clone + PartialEq>(list: &mut Vec<T>, item: &T) {
    if !list.contains(item) {
        list.push(item.clone());
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeSet, HashSet};

    use reify_core::{PathName, PathStep};
    use reify_eval_core::InputKey;
    use reify_eval_instances::loop_side::{ClosingRead, LoopSide};
    use reify_eval_instances::{LoopReport, ReadSource};
    use reify_eval_source::WriterRead;

    use super::loop_report;

    fn at(names: &[&str]) -> Vec<PathStep> {
        names
            .iter()
            .map(|name| PathStep::Member(PathName::new(*name).expect("a test name is a name")))
            .collect()
    }

    /// The argument `len` written for `of`, as a stored report names it: by
    /// its unit.
    fn len_of(of: &str) -> Option<ReadSource> {
        Some(ReadSource::Argument(InputKey::named(format!(
            "the unit of {of}.len"
        ))))
    }

    /// The argument `len` written for `of`, reading `leads_to`'s `k`.
    fn read(of: &str, leads_to: &str) -> ClosingRead {
        ClosingRead {
            source: len_of(of),
            of: at(&[of]),
            leads_to: vec![at(&[leads_to])],
            unknowns: vec![at(&[leads_to, "k"])],
        }
    }

    /// The ring of three solves a -> b -> c -> a, each `len` reading the
    /// next one's `k`, as the loop facts give it seen from `own`: its
    /// outgoing read, to the next, and its incoming read, from the one
    /// before.
    fn seen_from(own: &str) -> LoopSide {
        let ring = ["a", "b", "c"];
        let k = ring
            .iter()
            .position(|name| *name == own)
            .expect("on the ring");
        let (next, before) = (ring[(k + 1) % 3], ring[(k + 2) % 3]);
        LoopSide {
            own: Some(at(&[own])),
            reads: vec![read(own, next), read(before, own)],
            unknowns: vec![at(&[own, "k"])],
        }
    }

    /// `places` as a set (a typed step has no order of its own).
    fn set<'p>(places: impl IntoIterator<Item = &'p Vec<PathStep>>) -> BTreeSet<String> {
        places
            .into_iter()
            .map(|steps| format!("{steps:?}"))
            .collect()
    }

    /// Each solve's report names itself, both neighbours, its outgoing and
    /// incoming reads and the places those read, each once; the union of the
    /// three names the whole ring.
    #[test]
    fn a_ring_of_three_is_reported_from_each_solve_and_named_whole_by_the_union() {
        let a = loop_report(&seen_from("a"));
        assert_eq!(
            a,
            LoopReport {
                solves: vec![at(&["a"]), at(&["b"]), at(&["c"])],
                closing_reads: vec![len_of("a"), len_of("c")],
                auto_at: vec![at(&["b", "k"]), at(&["a", "k"])],
            }
        );
        let b = loop_report(&seen_from("b"));
        assert_eq!(set(&b.solves), set(&[at(&["a"]), at(&["b"]), at(&["c"])]));
        assert_eq!(b.closing_reads, vec![len_of("b"), len_of("a")]);
        assert_eq!(b.auto_at, vec![at(&["c", "k"]), at(&["b", "k"])]);

        let reports = [a, b, loop_report(&seen_from("c"))];
        let reads: HashSet<&Option<ReadSource>> = reports
            .iter()
            .flat_map(|report| &report.closing_reads)
            .collect();
        assert_eq!(reads.len(), 3, "every read of the ring: {reads:?}");
        assert_eq!(
            set(reports.iter().flat_map(|report| &report.auto_at)),
            set(&[at(&["a", "k"]), at(&["b", "k"]), at(&["c", "k"])])
        );
    }

    /// A closing read no child of the writer's problem declares an argument
    /// for names no source, and is reported as having none, never as a
    /// stand-in, beside a read of the writer, named by its path.
    #[test]
    fn a_closing_read_is_reported_by_its_source_or_as_having_none() {
        let span = Some(ReadSource::Writer(WriterRead::own(
            PathName::new("span").expect("a test name is a name"),
        )));
        let named = ClosingRead {
            source: span.clone(),
            ..read("a", "b")
        };
        let sourceless = ClosingRead {
            source: None,
            ..read("b", "a")
        };
        let report = loop_report(&LoopSide {
            own: Some(at(&["a"])),
            reads: vec![read("a", "b"), named, sourceless, read("a", "b")],
            unknowns: vec![at(&["a", "k"])],
        });
        assert_eq!(
            report.closing_reads,
            vec![len_of("a"), span, None],
            "each source once, in the order the side gives its reads"
        );
    }

    /// A solve with no place below a writer (a root, or an instance no
    /// child of its writer's problem holds) reports a loop it cannot name.
    #[test]
    fn a_side_with_no_place_of_its_own_reports_an_empty_loop() {
        let report = loop_report(&LoopSide {
            own: None,
            reads: Vec::new(),
            unknowns: Vec::new(),
        });
        assert_eq!(
            report,
            LoopReport {
                solves: Vec::new(),
                closing_reads: Vec::new(),
                auto_at: Vec::new(),
            }
        );
    }
}
