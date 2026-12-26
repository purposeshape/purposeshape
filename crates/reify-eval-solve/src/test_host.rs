//! A host for this crate's tests: a source compiled by the second output,
//! loaded on a host in the core's debug mode with this crate's kinds (or a
//! test's own registration of them) and its planning node at every
//! instance's `solves`, the reference's candidates a snapshot input. Every
//! list of paths is asked in order and in reverse, each on a fresh host,
//! and no fault of the core may be reported (its debug mode re-derives
//! every final answer and re-runs every body that claims determinism).

use std::path::Path;

use reify_core::{DefinitionName, InstancePath, PathName, Severity};
use reify_eval_instances::{
    BodyRuns, Host, HostAnswer, Loaded, MemberKinds, Registration, Settings, SnapshotInputs,
};
use reify_eval_source::{MemberKind, compile_entry};
use reify_ir::Value;

use crate::ReferenceCandidates;

/// A length of `millimetres`.
pub(crate) fn mm(millimetres: f64) -> Value {
    Value::length(millimetres / 1000.0)
}

/// Each of `paths`' answers on a host with this crate's kinds, asked in
/// order and in reverse, which must agree.
pub(crate) fn answers(
    source: &str,
    root: &str,
    candidates: &[(&str, Vec<Value>)],
    paths: &[&str],
) -> Vec<HostAnswer> {
    answers_registered(
        || crate::kinds(Registration::new()),
        source,
        root,
        candidates,
        paths,
    )
}

/// As [`answers`], each fresh host's kinds those `registration` gives.
pub(crate) fn answers_registered(
    registration: impl Fn() -> Registration,
    source: &str,
    root: &str,
    candidates: &[(&str, Vec<Value>)],
    paths: &[&str],
) -> Vec<HostAnswer> {
    asked_both_ways(
        registration,
        &crate::with_solves(MemberKinds::built()),
        Under::default_settings(&SnapshotInputs::new()),
        source,
        root,
        candidates,
        paths,
    )
}

/// The solve of the group holding each unknown at `unknowns`, read with
/// `Host::solve` on a host with this crate's kinds, asked in order and in
/// reverse, which must agree (leaf ζ #11842).
pub(crate) fn solves(
    source: &str,
    root: &str,
    candidates: &[(&str, Vec<Value>)],
    unknowns: &[&str],
) -> Vec<HostAnswer> {
    asked_both_ways(
        || crate::kinds(Registration::new()),
        &crate::with_solves(MemberKinds::built()),
        Under::default_settings(&SnapshotInputs::new()).asking(Ask::Solve),
        source,
        root,
        candidates,
        unknowns,
    )
}

/// As [`answers`], the geometry member row emptied in the test's own setup
/// (geometry-on-the-core 5.1, D26): for a test whose premise is a geometry
/// member no kind evaluates, which fails.
pub(crate) fn answers_geometry_row_emptied(
    source: &str,
    root: &str,
    candidates: &[(&str, Vec<Value>)],
    paths: &[&str],
) -> Vec<HostAnswer> {
    asked_both_ways(
        || crate::kinds(Registration::new()),
        &crate::with_solves(MemberKinds::built().without_row(MemberKind::GeometryMember)),
        Under::default_settings(&SnapshotInputs::new()),
        source,
        root,
        candidates,
        paths,
    )
}

/// As [`answers`], the program loaded under `settings`.
pub(crate) fn answers_with_settings(
    settings: Settings,
    source: &str,
    root: &str,
    candidates: &[(&str, Vec<Value>)],
    paths: &[&str],
) -> Vec<HostAnswer> {
    asked_both_ways(
        || crate::kinds(Registration::new()),
        &crate::with_solves(MemberKinds::built()),
        Under {
            settings,
            beside: &SnapshotInputs::new(),
            ask: Ask::Answer,
        },
        source,
        root,
        candidates,
        paths,
    )
}

/// As [`answers`], the program loaded with the snapshot inputs `beside` as
/// well as the candidates: for a test of what a body does with an input no
/// load through this crate's recipes sets.
pub(crate) fn answers_beside(
    beside: &SnapshotInputs,
    source: &str,
    root: &str,
    candidates: &[(&str, Vec<Value>)],
    paths: &[&str],
) -> Vec<HostAnswer> {
    asked_both_ways(
        || crate::kinds(Registration::new()),
        &crate::with_solves(MemberKinds::built()),
        Under::default_settings(beside),
        source,
        root,
        candidates,
        paths,
    )
}

/// How each path is asked: its answer, or the solve of the group holding
/// the unknown it names.
#[derive(Clone, Copy)]
enum Ask {
    Answer,
    Solve,
}

impl Ask {
    /// What `host` answers at `at` of `loaded`, asked this way.
    fn asked(self, host: &mut Host, loaded: &Loaded, at: &str) -> HostAnswer {
        let asked = match self {
            Ask::Answer => host.answer(loaded, &path(at)),
            Ask::Solve => host.solve(loaded, &path(at)),
        };
        asked.unwrap_or_else(|error| panic!("`{at}` can be asked: {error}"))
    }
}

/// What a program is loaded under beside its kinds and its candidates:
/// the limits `settings`, and the snapshot inputs `beside`; and how each
/// path is asked of it.
#[derive(Clone, Copy)]
struct Under<'b> {
    settings: Settings,
    beside: &'b SnapshotInputs,
    ask: Ask,
}

impl<'b> Under<'b> {
    /// No limit, and the snapshot inputs `beside`, each path asked for its
    /// answer.
    fn default_settings(beside: &'b SnapshotInputs) -> Self {
        Under {
            settings: Settings::default(),
            beside,
            ask: Ask::Answer,
        }
    }

    /// The same, each path asked `ask`'s way.
    fn asking(self, ask: Ask) -> Self {
        Under { ask, ..self }
    }
}

/// Each of `paths`' answers on fresh hosts with the kinds `registration`
/// gives, its members evaluated by `member_kinds`, loaded `under` its
/// limits and with its snapshot inputs as well as the candidates, asked
/// its way in order and in reverse, which must agree.
fn asked_both_ways(
    registration: impl Fn() -> Registration,
    member_kinds: &MemberKinds,
    under: Under<'_>,
    source: &str,
    root: &str,
    candidates: &[(&str, Vec<Value>)],
    paths: &[&str],
) -> Vec<HostAnswer> {
    let reversed: Vec<&str> = paths.iter().rev().copied().collect();
    let forward = asked(
        registration(),
        member_kinds,
        under,
        source,
        root,
        candidates,
        paths,
    );
    let mut backward = asked(
        registration(),
        member_kinds,
        under,
        source,
        root,
        candidates,
        &reversed,
    );
    backward.reverse();
    for ((at, forward), backward) in paths.iter().zip(&forward).zip(&backward) {
        assert_eq!(forward, backward, "`{at}` asked in order and in reverse");
    }
    forward
}

/// What a fresh host answers at each of `paths`, asked its way in that
/// order, the program loaded with `member_kinds` `under` its limits and
/// with its snapshot inputs as well as the candidates.
fn asked(
    registration: Registration,
    member_kinds: &MemberKinds,
    under: Under<'_>,
    source: &str,
    root: &str,
    candidates: &[(&str, Vec<Value>)],
    paths: &[&str],
) -> Vec<HostAnswer> {
    let output = compile_entry(Path::new("/nonexistent/solve-test.ri"), source)
        .unwrap_or_else(|refusal| panic!("the second output lowers {source:?}: {refusal:?}"));
    let errors: Vec<_> = output
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.severity == Severity::Error)
        .collect();
    assert!(errors.is_empty(), "{source:?} compiles: {errors:?}");
    let listed = ReferenceCandidates::new(
        candidates
            .iter()
            .map(|(at, values)| (path(at), values.clone())),
    )
    .unwrap_or_else(|refused| panic!("{candidates:?} are taken: {refused:?}"));
    let (key, input) = listed.input();
    let mut host = Host::debugging_with(registration);
    let loaded = host.load_with_inputs(
        &output.definitions,
        member_kinds,
        &[DefinitionName::new(
            None,
            PathName::new(root).expect("a root is an identifier"),
        )],
        &under.settings,
        &under.beside.clone().with(key, input),
    );
    let answers = paths
        .iter()
        .map(|at| under.ask.asked(&mut host, &loaded, at))
        .collect();
    let reports = host.take_reports();
    assert!(
        reports.is_empty(),
        "the core reported faults of itself: {reports:?}"
    );
    answers
}

/// What one debug host answers at each of `paths`, asked in that order
/// and once each, with the body runs each ask cost: the program loaded
/// at every one of `roots`, with this crate's kinds and the candidates.
/// For a node reused at a second place, a sub of a holder root (scenario
/// H6, PRD instances-on-the-core 5.8): unlike [`answers`], the order is
/// the test's, since what a second place finds is what the first left.
pub(crate) fn at_places_in_order(
    source: &str,
    roots: &[&str],
    candidates: &[(&str, Vec<Value>)],
    paths: &[&str],
) -> Vec<(HostAnswer, BodyRuns)> {
    let output = compile_entry(Path::new("/nonexistent/solve-test.ri"), source)
        .unwrap_or_else(|refusal| panic!("the second output lowers {source:?}: {refusal:?}"));
    let errors: Vec<_> = output
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.severity == Severity::Error)
        .collect();
    assert!(errors.is_empty(), "{source:?} compiles: {errors:?}");
    let listed = ReferenceCandidates::new(
        candidates
            .iter()
            .map(|(at, values)| (path(at), values.clone())),
    )
    .unwrap_or_else(|refused| panic!("{candidates:?} are taken: {refused:?}"));
    let (key, input) = listed.input();
    let mut host = Host::debugging_with(crate::kinds(Registration::new()));
    let roots: Vec<DefinitionName> = roots
        .iter()
        .map(|root| DefinitionName::new(None, PathName::new(*root).expect("an identifier")))
        .collect();
    let loaded = host.load_with_inputs(
        &output.definitions,
        &crate::with_solves(MemberKinds::built()),
        &roots,
        &Settings::default(),
        &SnapshotInputs::new().with(key, input),
    );
    let answers = paths
        .iter()
        .map(|at| {
            let before = host.body_runs();
            let answer = host
                .answer(&loaded, &path(at))
                .unwrap_or_else(|error| panic!("`{at}` can be asked: {error}"));
            (answer, host.body_runs().since(&before))
        })
        .collect();
    let reports = host.take_reports();
    assert!(
        reports.is_empty(),
        "the core reported faults of itself: {reports:?}"
    );
    answers
}

pub(crate) fn path(text: &str) -> InstancePath {
    text.parse()
        .unwrap_or_else(|error| panic!("`{text}` is a path: {error}"))
}
