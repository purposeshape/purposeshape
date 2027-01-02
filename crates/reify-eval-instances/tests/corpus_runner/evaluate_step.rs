//! Steps 2-4 of how an entry is checked (docs/prds/instances-on-the-core.md
//! section 5.8), for each of its ready runs (runs.rs, row_placement.rs;
//! ready.rs::run_entry):
//! the source as written is compiled and loaded with its declared roots
//! (declared_roots.rs); every path the run's rows name is asked; each
//! answer is compared with its row; and the paths asked again in reverse
//! order on a fresh host must answer alike, which is the order check
//! offered to every crate that writes kinds
//! (`reify_eval_kind_checks::order_check`). An entry's `[settings]` bound
//! the snapshot it is loaded into, its solve settings given to the solve
//! as the settings table's inputs, and its `[candidates]` are what the
//! solve crate's reference tries (solving.rs) in the reference run; the run
//! with the searches is loaded with none. The rows are asked in groups of
//! one row-level `settings` each, each group on fresh hosts under the
//! entry's solve settings with its own over them (settings_run.rs).
//! A decision row is asked at its unknown's decision node
//! ([`crate::decision_nodes::asked_at`]),
//! or, where a writer above claimed the place it names, at that writer's
//! (`decision_nodes`, read from the planning nodes on a host of its own).
//!
//! Each row is compared as row_placement.rs::comparison says: exactly,
//! unless it pins a number in the run with the searches of an entry
//! needing a search that states a tolerance, or in the reference run about
//! a root whose candidate list is marked `by_halving`. The latter is
//! compared within the tolerance the reference's stretch finder halves to
//! (`answer_check::halved_mismatch`, leaf ζ #11842); the former within the
//! tolerance the search states by the leaf that builds `real-search`:
//! until it writes the comparison, the row is a problem naming it. A solve
//! setting an entry or a row gives a run's load
//! that no solver of the run reads is a problem naming the word of the
//! search that reads it and its owner, so it is never ignored
//! (settings_run.rs).
//!
//! Each path is a request of its own, so the order of asking is real. A
//! row after an edit is checked by edit_sequence.rs; a `roots` row is
//! compared with the file's default roots; an `open` row is asked and not
//! compared. Each declared root's summary is
//! asked too, after the rows' paths, where no row names it: it is compared
//! between the two orders alone (step 3). A `check` row is asked at its
//! instance's summary, and a `report` row's `solves` paths are asked among
//! the paths (leaf η #11843). What a `gap`, a `measure`, a `ranks`, a
//! `report` row and a failure row pinning `blocked_by` are compared with is
//! asked beside the paths, after them, in the same session ([`Beside`]):
//! where the verdict's gap starts (gap_check.rs), the constraint's measure
//! (measure_check.rs, leaf ε₁ #11838), the solve of the group holding the
//! row's first unknown (ranks_check.rs, leaf ζ #11842), where the blocked
//! answer's failure starts (`Host::blocked_by`, answer_check.rs), and the
//! report node of each group of each planning node a `report` row names
//! (`Host::report`, report_check.rs; both leaf η #11843). An
//! `identical_to` or `not_identical_to` row is compared by the instance
//! bodies asking its named path runs, each row on a fresh host of its own
//! (identity_check.rs, leaf ψ₃ #12085).

use std::collections::HashMap;
use std::convert::Infallible;

use reify_core::{DefinitionName, InstancePath};
use reify_eval_instances::{
    CoreReport, DemandError, GapAnswer, HintAnswer, Host, HostAnswer, Loaded, MeasureAnswer, MemberKinds,
    Settings,
};
use reify_eval_kind_checks::{Answered, FreshMismatch, order_check};
use reify_eval_source::{DefinitionList, MemberKind};

use crate::answer_check::{self, Blocked};
use crate::bookkeeping::Built;
use crate::compile_step::{compiled, entry_file, no_entry_file};
use crate::corpus_tree::{LoadedEntry, Problem};
use crate::debug_mode::report_problems;
use crate::decision_nodes::{DecisionNodes, asked_in, decision_nodes, summary_of};
use crate::declared_roots::{declared_roots, has_roots_row, roots_row_problems};
use crate::entry::GeometryMemberRow;
use crate::expectation::{Expectation, Form};
use crate::gap_check;
use crate::hint_check;
use crate::identity_check::{self, IdentityRuns};
use crate::measure_check;
use crate::needs::Need;
use crate::ranks_check;
use crate::ready::{ReadyEntry, ready_entries, run_entry};
use crate::relation_check;
use crate::report_check;
use crate::row_placement::{BuiltGates, Comparison, ReadyRun, Run, comparison, runs_for};
use crate::runs::runs_of;
use crate::seeded::seeded;
use crate::settings_run::{RowUnder, by_settings, unread_settings};
use crate::solving::{Solving, load, solve_host, solve_kinds};

/// What asking one path gave.
pub type Asked = Result<HostAnswer, DemandError>;

/// What asking each of some paths gave, by path.
pub type Answers = HashMap<InstancePath, Asked>;

/// What the host answered beside the paths asked, after them in the same
/// session, by path: where the gap of the verdict at each `gap` row's path
/// starts (`Host::gap`), the measure of the constraint at each `measure`
/// row's path (`Host::measure`), the hint of the constraint at each `hint`
/// row's path (`Host::hint`), by the unknown asked, the solve of the
/// group holding each `ranks` row's first unknown (`Host::solve`), where
/// the failure of the answer at each failure row's path pinning
/// `blocked_by` starts (`Host::blocked_by`), and, by the unknown asked, the
/// report node of each group of each planning node a `report` row names
/// (`Host::report`, through the group's first unknown). Beside them, by
/// each identity row's path and the path it names, what asking the named
/// path cost on a fresh host of the row's own (identity_check.rs).
#[derive(Debug, Default)]
pub struct Beside {
    pub gaps: HashMap<InstancePath, Result<Option<GapAnswer>, DemandError>>,
    pub measures: HashMap<InstancePath, Result<MeasureAnswer, DemandError>>,
    pub hints: HashMap<InstancePath, Result<Option<HintAnswer>, DemandError>>,
    pub solves: HashMap<InstancePath, Asked>,
    pub blocked: HashMap<InstancePath, Blocked>,
    pub reports: HashMap<InstancePath, Asked>,
    pub identities: HashMap<(InstancePath, InstancePath), IdentityRuns>,
}

/// The paths of the rows whose comparison is asked beside the paths: each
/// `gap` row's, each `measure` row's and each `hint` row's, the unknown whose group's solve
/// each `ranks` row is compared against (`ranks_check::solve_unknown`),
/// each failure row's pinning `blocked_by`, and each `solves` path a
/// `report` row names, each once, in row order.
#[derive(Debug, Default)]
pub struct BesidePaths<'r> {
    pub gaps: Vec<&'r InstancePath>,
    pub measures: Vec<&'r InstancePath>,
    pub hints: Vec<&'r InstancePath>,
    pub solves: Vec<InstancePath>,
    pub blocked: Vec<&'r InstancePath>,
    pub reports: Vec<InstancePath>,
}

/// Every way `entry`'s answers differ from what its path rows expect, or
/// differ between two orders of asking, each naming the entry. The rows
/// are asked in groups of one row-level `settings` each, in the order the
/// groups first appear, each group on fresh hosts under the entry's
/// settings with its own over them.
pub fn evaluate_problems(entry: &LoadedEntry, run: ReadyRun) -> Vec<Problem> {
    let as_run = run_entry(entry, run);
    let entry = &as_run;
    let problem = |what: String| Problem::new(&entry.id, what);
    let (rows, mut problems) = rows_under_at(entry, None);
    problems.extend(unread_settings(entry, run.run).into_iter().map(problem));
    if rows.is_empty() && !has_roots_row(entry) {
        return problems;
    }
    let Some(file) = entry_file(entry) else {
        problems.push(no_entry_file(entry));
        return problems;
    };
    let definitions = match compiled(entry, file, &file.text) {
        Ok(output) => output.definitions,
        Err(refused) => {
            problems.push(refused);
            return problems;
        }
    };
    let solving = match Solving::of_entry(entry) {
        Ok(solving) => solving,
        Err(refused) => {
            problems.push(refused);
            return problems;
        }
    };
    problems.extend(roots_row_problems(entry, &definitions, None));
    if rows.is_empty() {
        return problems;
    }
    let settings = settings(entry);
    let kinds = entry_kinds(entry);
    for (row_settings, rows) in by_settings(&rows) {
        let solving = row_settings.map_or_else(|| solving.clone(), |row| solving.under(row));
        problems.extend(group_problems(
            entry,
            run,
            &definitions,
            &rows,
            &settings,
            &kinds,
            &solving,
        ));
    }
    problems
}

/// Every way the answers to `rows`, asked on fresh hosts given `solving`,
/// differ from what they expect, or differ between two orders of asking,
/// each naming `entry`; each declared root's summary is asked with them.
fn group_problems(
    entry: &LoadedEntry,
    run: ReadyRun,
    definitions: &DefinitionList,
    rows: &[(&InstancePath, &Form)],
    settings: &Settings,
    kinds: &MemberKinds,
    solving: &Solving,
) -> Vec<Problem> {
    let problem = |what: String| Problem::new(&entry.id, what);
    let mut problems = Vec::new();
    let roots = declared_roots(entry, definitions, &demanded(rows).iter().collect::<Vec<_>>());
    let nodes = {
        let (mut probe, loaded) = fresh_host(definitions, &roots, settings, kinds, solving);
        decision_nodes(&mut probe, &loaded, rows)
    };
    let demanded_paths = demanded_at(rows, &nodes);
    let rows_paths: Vec<&InstancePath> = demanded_paths.iter().collect();
    let summaries: Vec<InstancePath> = roots
        .iter()
        .map(summary_of)
        .filter(|summary| !rows_paths.contains(&summary))
        .collect();
    let paths: Vec<&InstancePath> = rows_paths.into_iter().chain(&summaries).collect();
    let beside_rows = beside_paths(rows);
    let (forward, mut beside, forward_reports) = asked_fresh(
        definitions,
        &roots,
        settings,
        kinds,
        solving,
        paths.iter().copied(),
        &beside_rows,
    );
    let mut identity_reports = Vec::new();
    for (path, other) in identity_rows(rows) {
        let (mut host, loaded) = fresh_host(definitions, &roots, settings, kinds, solving);
        let runs = identity_check::instance_runs_of(&mut host, &loaded, path, other);
        identity_reports.extend(host.take_reports());
        beside
            .identities
            .insert((path.clone(), other.clone()), runs);
    }
    let answered: Vec<Answered<InstancePath, Asked>> = paths
        .iter()
        .map(|path| Answered {
            at: (*path).clone(),
            seen: forward[*path].clone(),
        })
        .collect();
    let (mut reverse, loaded) = fresh_host(definitions, &roots, settings, kinds, solving);
    let in_reverse = order_check(&answered, |path| {
        Ok::<_, Infallible>(reverse.answer(&loaded, path))
    });
    let reverse_reports = reverse.take_reports();
    let halving_roots = entry.record.halving_roots();
    let mut compared = Vec::new();
    let mut halved_rows = Vec::new();
    for (path, form) in rows.iter().copied() {
        let halved = halving_roots.contains(path.root());
        let (how, word) = match comparison(form, run.run, &entry.record.needs, halved) {
            Comparison::Exact => {
                compared.push((path, form));
                continue;
            }
            Comparison::WithinHalvingTolerance => {
                halved_rows.push((path, form));
                continue;
            }
            Comparison::WithinSearchTolerance => (
                "with the searches a number is compared within the tolerance a real search \
                 states",
                Need::RealSearch,
            ),
        };
        let owner = word.owner();
        problems.push(problem(format!(
            "`{path}`: {how}, which the leaf that builds `{word}` ({owner}) compares, and has \
             not written its comparison yet"
        )));
    }
    problems.extend(
        answer_problems_at(&paths, &compared, &forward, &beside, &nodes)
            .into_iter()
            .map(problem),
    );
    problems.extend(
        halved_rows
            .iter()
            .filter_map(|(path, form)| halved_row_mismatch(path, form, &forward, &nodes))
            .map(problem),
    );
    for mismatch in in_reverse.err().into_iter().flatten() {
        match mismatch {
            FreshMismatch::Differs { at, session, fresh } => {
                problems.push(problem(orders_differ(&at, &session, &fresh)))
            }
            FreshMismatch::Unanswered { why, .. } => match why {},
        }
    }
    for reports in [&forward_reports, &reverse_reports, &identity_reports] {
        problems.extend(report_problems(&entry.id, reports));
    }
    problems
}

/// Each way the answers to `paths`, asked in row order, and what was asked
/// `beside` them after them in the same session, miss `rows`: a path that
/// cannot be asked, and a row the answers miss.
pub fn answer_problems(
    paths: &[&InstancePath],
    rows: &[(&InstancePath, &Form)],
    forward: &Answers,
    beside: &Beside,
) -> Vec<String> {
    answer_problems_at(paths, rows, forward, beside, &DecisionNodes::new())
}

/// As [`answer_problems`], each decision row asked where `nodes` says.
fn answer_problems_at(
    paths: &[&InstancePath],
    rows: &[(&InstancePath, &Form)],
    forward: &Answers,
    beside: &Beside,
    nodes: &DecisionNodes,
) -> Vec<String> {
    let mut problems = Vec::new();
    for path in paths {
        if let Err(error) = &forward[*path] {
            problems.push(format!("`{path}` cannot be asked: {error}"));
        }
    }
    for (path, form) in rows {
        problems.extend(row_mismatch(path, form, forward, beside, nodes));
    }
    problems
}

/// The path of each `gap` row of `rows`, where the host is asked where a
/// verdict's gap starts, of each `measure` row, where it is asked the
/// constraint's measure, of each `hint` row, where it is asked its hint,
/// of each failure row pinning `blocked_by`, where
/// it is asked where the failure starts, and each `solves` path a `report`
/// row names, whose groups' report nodes are asked, each once, in row
/// order.
pub fn beside_paths<'r>(rows: &[(&'r InstancePath, &Form)]) -> BesidePaths<'r> {
    let mut paths = BesidePaths::default();
    for (path, form) in rows {
        let listed = match form {
            Form::Gap(_) => &mut paths.gaps,
            Form::Measure(_) => &mut paths.measures,
            Form::Hint(_) => &mut paths.hints,
            Form::Failure(failure) if failure.blocked_by.is_some() => &mut paths.blocked,
            Form::Report(report) => {
                for solves in &report.solves {
                    if !paths.reports.contains(solves) {
                        paths.reports.push(solves.clone());
                    }
                }
                continue;
            }
            Form::Ranks(ranks) => {
                let unknown = ranks_check::solve_unknown(path, ranks);
                if let Some(unknown) = unknown.filter(|unknown| !paths.solves.contains(unknown)) {
                    paths.solves.push(unknown);
                }
                continue;
            }
            _ => continue,
        };
        if !listed.contains(path) {
            listed.push(path);
        }
    }
    paths
}

/// The path and named path of each identity row of `rows`, each pair once,
/// in row order.
fn identity_rows<'r>(
    rows: &[(&'r InstancePath, &'r Form)],
) -> Vec<(&'r InstancePath, &'r InstancePath)> {
    let mut pairs = Vec::new();
    for (path, form) in rows {
        let Form::Identity { other, .. } = form else {
            continue;
        };
        if !pairs.contains(&(*path, other)) {
            pairs.push((*path, other));
        }
    }
    pairs
}

/// The problem of `path`, answered `first` asked in row order but `again`
/// asked in reverse order.
pub fn orders_differ(path: &InstancePath, first: &Asked, again: &Asked) -> String {
    format!(
        "`{path}` is answered {first:?} asked in row order, but {again:?} asked in reverse order"
    )
}

/// The rows about a path of the source as written, and a problem for each
/// row this step cannot check.
pub fn path_rows(entry: &LoadedEntry) -> (Vec<(&InstancePath, &Form)>, Vec<Problem>) {
    rows_at(entry, None)
}

/// The rows about a path after `after_edit` (of the source as written,
/// where it is none), and a problem for each of them that names no path.
/// Compile rows are the compile step's, and roots rows are checked apart
/// (declared_roots.rs).
pub fn rows_at(
    entry: &LoadedEntry,
    after_edit: Option<u32>,
) -> (Vec<(&InstancePath, &Form)>, Vec<Problem>) {
    let (rows, problems) = rows_under_at(entry, after_edit);
    let rows = rows
        .into_iter()
        .map(|(path, form, _)| (path, form))
        .collect();
    (rows, problems)
}

/// As [`rows_at`], each row with the solve settings it sets of its own.
fn rows_under_at(
    entry: &LoadedEntry,
    after_edit: Option<u32>,
) -> (Vec<RowUnder<'_>>, Vec<Problem>) {
    let mut rows = Vec::new();
    let mut problems = Vec::new();
    let at_step = entry
        .record
        .expect
        .iter()
        .filter(|row| row.after_edit == after_edit);
    for row in at_step {
        match path_row(row) {
            Some((path, form)) => rows.push((path, form, row.settings.as_ref())),
            None if checked_apart(&row.form) => {}
            None => {
                let form = &row.form;
                problems.push(Problem::new(
                    &entry.id,
                    format!("a {form:?} row names no path"),
                ));
            }
        }
    }
    (rows, problems)
}

/// Whether a row of `form` is checked apart from the path rows: a compile
/// row is the compile step's, and a roots row is declared_roots.rs's.
fn checked_apart(form: &Form) -> bool {
    matches!(
        form,
        Form::Roots(_)
            | Form::Compile
            | Form::CompileError { .. }
            | Form::CompileWarning { .. }
            | Form::CompileClean { .. }
            | Form::NotParsed(_)
    )
}

/// The path and form of `row`, where it is a path row: one not checked
/// apart, which names a path.
fn path_row(row: &Expectation) -> Option<(&InstancePath, &Form)> {
    if checked_apart(&row.form) {
        return None;
    }
    row.path.as_ref().map(|path| (path, &row.form))
}

/// Where each row is asked ([`crate::decision_nodes::asked_at`]), then its `same_as` path, or for
/// a `counts`, `ties` or `affected_by` row the `problem` paths its relation
/// is read from, each once, in row order.
pub fn demanded(rows: &[(&InstancePath, &Form)]) -> Vec<InstancePath> {
    demanded_at(rows, &DecisionNodes::new())
}

/// As [`demanded`], each decision row asked where `nodes` says.
fn demanded_at(rows: &[(&InstancePath, &Form)], nodes: &DecisionNodes) -> Vec<InstancePath> {
    let mut paths = Vec::new();
    for (path, form) in rows {
        let at = asked_in(path, form, nodes);
        let also = match form {
            Form::SameAs(other) => vec![other.clone()],
            Form::Counts(counts) => {
                let named: Vec<&InstancePath> =
                    counts.constraints.iter().chain(&counts.not).collect();
                relation_check::problem_paths(path, &named)
            }
            Form::Ties(ties) => {
                relation_check::problem_paths(path, &ties.by.iter().collect::<Vec<_>>())
            }
            Form::AffectedBy(_) => gap_check::problem_path(path).into_iter().collect(),
            Form::Report(report) => report.solves.clone(),
            _ => Vec::new(),
        };
        for path in [at].into_iter().chain(also) {
            if !paths.contains(&path) {
                paths.push(path);
            }
        }
    }
    paths
}

/// The limits `entry`'s `[settings]` set, none where it has none.
pub fn settings(entry: &LoadedEntry) -> Settings {
    Settings {
        path_depth: entry
            .record
            .settings
            .as_ref()
            .and_then(|settings| settings.path_depth),
        children_per_node: None,
    }
}

/// The table of member kinds every run of `entry` loads: the runner's one
/// table ([`solve_kinds`]), with the geometry member row emptied where the
/// entry's `[settings]` empties it (docs/prds/geometry-on-the-core.md 5.1,
/// D26).
pub fn entry_kinds(entry: &LoadedEntry) -> MemberKinds {
    let kinds = solve_kinds();
    let row = entry
        .record
        .settings
        .as_ref()
        .and_then(|settings| settings.geometry_member_row);
    match row {
        Some(GeometryMemberRow::Empty) => kinds.without_row(MemberKind::GeometryMember),
        None => kinds,
    }
}

/// Each of `paths` asked in the order given, on a fresh host of the solve
/// crate's kinds loaded with `kinds` under `settings` given `solving`, then what is
/// asked `beside` them: where the gap of the verdict at each of its gap
/// paths starts, the measure of the constraint at each of its measure
/// paths, the hint of that at each of its hint paths, the solve of the
/// group holding each of its unknowns, where the
/// failure at each of its blocked paths starts, and the report node of
/// each group of the planning node answered at each of its report paths;
/// and what the host's core reported of itself meanwhile.
pub fn asked_fresh<'p>(
    definitions: &DefinitionList,
    roots: &[DefinitionName],
    settings: &Settings,
    kinds: &MemberKinds,
    solving: &Solving,
    paths: impl Iterator<Item = &'p InstancePath>,
    beside: &BesidePaths<'_>,
) -> (Answers, Beside, Vec<CoreReport>) {
    let (mut host, loaded) = fresh_host(definitions, roots, settings, kinds, solving);
    let answers = ask(&mut host, &loaded, paths);
    let gaps = beside
        .gaps
        .iter()
        .map(|path| ((*path).clone(), host.gap(&loaded, path)))
        .collect();
    let measures = beside
        .measures
        .iter()
        .map(|path| ((*path).clone(), host.measure(&loaded, path)))
        .collect();
    let hints = beside
        .hints
        .iter()
        .map(|path| ((*path).clone(), host.hint(&loaded, path)))
        .collect();
    let solves = beside
        .solves
        .iter()
        .map(|unknown| (unknown.clone(), host.solve(&loaded, unknown)))
        .collect();
    let blocked = beside
        .blocked
        .iter()
        .map(|path| ((*path).clone(), host.blocked_by(&loaded, path)))
        .collect();
    let mut reports = HashMap::new();
    for solves in &beside.reports {
        let Some(Ok(planning)) = answers.get(solves) else {
            continue;
        };
        for unknown in report_check::group_unknowns(solves, planning) {
            if let std::collections::hash_map::Entry::Vacant(entry) = reports.entry(unknown) {
                let report = host.report(&loaded, entry.key());
                entry.insert(report);
            }
        }
    }
    let beside = Beside {
        gaps,
        measures,
        hints,
        solves,
        blocked,
        reports,
        identities: HashMap::new(),
    };
    (answers, beside, host.take_reports())
}

/// A fresh host of the solve crate's kinds, and `definitions` loaded on it
/// with `kinds` and `roots` under `settings` given `solving`.
fn fresh_host(
    definitions: &DefinitionList,
    roots: &[DefinitionName],
    settings: &Settings,
    kinds: &MemberKinds,
    solving: &Solving,
) -> (Host, Loaded) {
    let mut host = solve_host();
    let loaded = load(&mut host, definitions, kinds, roots, settings, solving);
    (host, loaded)
}

/// Each of `paths` asked in the order given, of `loaded` on `host`.
pub fn ask<'p>(
    host: &mut Host,
    loaded: &Loaded,
    paths: impl Iterator<Item = &'p InstancePath>,
) -> Answers {
    paths
        .map(|path| (path.clone(), host.answer(loaded, path)))
        .collect()
}

/// How the answers, and what was asked `beside` them, miss the row at
/// `path`; none where they meet it, or where a path could not be asked,
/// which is its own problem. A `gap`, `measure` or `hint` row whose run
/// asked none, and an identity row whose run compared no identity, is
/// a miss.
fn row_mismatch(
    path: &InstancePath,
    form: &Form,
    answers: &Answers,
    beside: &Beside,
    nodes: &DecisionNodes,
) -> Option<String> {
    let relation = match form {
        Form::Counts(counts) => Some(relation_check::counts_mismatch(path, counts, answers)),
        Form::Ties(ties) => Some(relation_check::ties_mismatch(path, ties, answers)),
        Form::AffectedBy(unknowns) => {
            Some(gap_check::affected_by_mismatch(path, unknowns, answers))
        }
        Form::Gap(gap) => Some(match beside.gaps.get(path) {
            Some(answer) => gap_check::gap_mismatch(path, gap, answer),
            None => Some("its run asked the host no gap; only the reference run's does".into()),
        }),
        Form::Measure(measure) => Some(match beside.measures.get(path) {
            Some(answer) => measure_check::measure_mismatch(path, measure, answer),
            None => Some("its run asked the host no measure".into()),
        }),
        Form::Hint(items) => Some(match beside.hints.get(path) {
            Some(answer) => hint_check::hint_mismatch(path, items, answer),
            None => Some("its run asked the host no hint".into()),
        }),
        Form::Identity { other, identical } => Some(
            match beside.identities.get(&(path.clone(), other.clone())) {
                Some(runs) => identity_check::identity_mismatch(path, other, *identical, runs),
                None => Some(format!(
                    "its run compared no identity with `{other}`; only the source as written's \
                     run does"
                )),
            },
        ),
        Form::Report(report) => Some(report_check::report_mismatch(
            path,
            report,
            answers,
            &beside.reports,
        )),
        Form::Ranks(ranks) => Some(match ranks_check::solve_unknown(path, ranks) {
            None => Some(
                "its part's first unknown is not below the instance whose `solves` it names".into(),
            ),
            Some(unknown) => match beside.solves.get(&unknown) {
                Some(answer) => ranks_check::ranks_mismatch(path, ranks, answer),
                None => Some(format!("its run asked the host no solve of `{unknown}`")),
            },
        }),
        _ => None,
    };
    if let Some(missed) = relation {
        return missed.map(|what| format!("`{path}`: {what}"));
    }
    let asked = asked_in(path, form, nodes);
    let Ok(answer) = &answers[&asked] else {
        return None;
    };
    match form {
        Form::SameAs(other) => {
            let Ok(other_answer) = &answers[other] else {
                return None;
            };
            (answer != other_answer).then(|| {
                format!(
                    "`{path}` is answered {answer:?}, but `{other}`, which it is expected to be \
                     the same as, is answered {other_answer:?}"
                )
            })
        }
        Form::Groups(groups) => answer_check::groups_mismatch(path, groups, answer)
            .map(|what| format!("`{path}`: {what}")),
        form => answer_check::mismatch(path, &asked, form, answer, beside.blocked.get(path))
            .map(|what| format!("`{path}`: {what}")),
    }
}

/// How the answers miss the row at `path` of `form`, a number about a root
/// whose candidate list is marked `by_halving`, compared in the reference
/// within the tolerance the stretch finder halves to; none where they meet
/// it, or where its path could not be asked, which is its own problem.
fn halved_row_mismatch(
    path: &InstancePath,
    form: &Form,
    answers: &Answers,
    nodes: &DecisionNodes,
) -> Option<String> {
    let asked = asked_in(path, form, nodes);
    let Ok(answer) = &answers[&asked] else {
        return None;
    };
    answer_check::halved_mismatch(path, &asked, form, answer).map(|what| format!("`{path}`: {what}"))
}

#[test]
fn every_ready_entry_answers_as_it_expects() {
    let (ready, mut problems) = ready_entries();
    let evaluated: Vec<&ReadyEntry> = ready
        .iter()
        .filter(|ready| {
            let entry = &ready.entry;
            entry.record.expect.iter().any(|row| row.path.is_some()) || has_roots_row(entry)
        })
        .collect();
    let mut runs = 0;
    for ready in &evaluated {
        for &run in &ready.runs {
            runs += 1;
            problems.extend(evaluate_problems(&ready.entry, run));
        }
    }
    println!(
        "evaluated {} ready entries with a path row or a roots row, in {runs} runs",
        evaluated.len()
    );

    let listed: Vec<String> = problems.iter().map(ToString::to_string).collect();
    assert!(
        problems.is_empty(),
        "{} evaluation problems in the corpus:\n{}",
        problems.len(),
        listed.join("\n")
    );
}

const SOURCE: &str = "structure def A { param t : Length = 1mm }\n";

/// Rows whose answers no later leaf changes: the root is present, and a
/// name A does not declare is absent and the same as another such name.
const EXPECTS_AS_ANSWERED: &str = r#"tests = "seeded"
rule = "seeded"
provenance = "PRD 12.1 rule 10"
needs = ["instance"]
answer_basis = "seeded"

[[expect]]
path = "A"
presence = "present"

[[expect]]
path = "A.nothing"
presence = "absent"

[[expect]]
path = "A.nothing"
same_as = "A.other"
"#;

const VERDICTS: &str = "structure def A { param t : Length = 1mm  constraint t > 2mm  \
                        constraint t > 0mm }\n\
                        structure def B { param d : Length  constraint d >= 3mm }\n";

/// Each verdict of `VERDICTS` as it is answered: violated, satisfied, and
/// undetermined because a root's parameter has no value, which is partial.
const EXPECTS_VERDICTS_AS_ANSWERED: &str = r#"tests = "seeded"
rule = "seeded"
provenance = "PRD 12.1 rule 10"
needs = ["instance", "constraint"]
answer_basis = "seeded"

[[expect]]
path = "A/constraint[0]"
verdict = "violated"

[[expect]]
path = "A/constraint[1]"
verdict = "satisfied"

[[expect]]
path = "B/constraint[0]"
verdict = "undetermined"

[[expect]]
path = "B/constraint[0]"
undetermined_because = "partial"
"#;

const EXPECTS_VIOLATED_SATISFIED: &str = r#"tests = "seeded"
rule = "seeded"
provenance = "PRD 12.1 rule 10"
needs = ["instance", "constraint"]
answer_basis = "seeded"

[[expect]]
path = "A/constraint[0]"
verdict = "satisfied"
"#;

const SUMMARISED: &str = "structure def P { param t : Length = 1mm  constraint t > 2mm }\n\
                          structure def S { let x = y * 2.0  let y = x * 2.0  \
                          sub p : P { t = 1mm }  let z = 0.0  sub q = P(t: 1mm / z)  \
                          constraint 1mm > 2mm }\n";

/// `SUMMARISED` as it is answered: a root has no arguments and `p`'s one
/// argument is defined, so those verdicts on arguments are satisfied; `q`'s
/// argument divides by zero, an undefined value that is not the literal
/// `undef`, so its verdict on arguments is undetermined of class other (D13
/// item 3), as is its constraint, which reads it. S's constraint and p's
/// are violated, and the ring `x`, `y` failed, which counts though no
/// verdict reads it (D13 item 1).
const EXPECTS_SUMMARY_AS_ANSWERED: &str = r#"tests = "seeded"
rule = "seeded"
provenance = "PRD 12.1 rule 10"
needs = ["instance", "constraint", "summary"]
answer_basis = "seeded"

[[expect]]
path = "S/arguments"
verdict = "satisfied"

[[expect]]
path = "S.p/arguments"
verdict = "satisfied"

[[expect]]
path = "S.q/arguments"
undetermined_because = "other"

[[expect]]
path = "S/summary"
summary = { violated = 2, undetermined = 2, failed = 2 }
"#;

const EXPECTS_SUMMARY_OF_NOTHING: &str = r#"tests = "seeded"
rule = "seeded"
provenance = "PRD 12.1 rule 10"
needs = ["instance", "constraint", "summary"]
answer_basis = "seeded"

[[expect]]
path = "S/summary"
summary = { violated = 0, undetermined = 0, failed = 0 }
"#;

const EXPECTS_UNDECLARED_PRESENT: &str = r#"tests = "seeded"
rule = "seeded"
provenance = "PRD 12.1 rule 10"
needs = ["instance"]
answer_basis = "seeded"

[[expect]]
path = "A.nothing"
presence = "present"
"#;

const EXPECTS_ROOT_SAME_AS_UNDECLARED: &str = r#"tests = "seeded"
rule = "seeded"
provenance = "PRD 12.1 rule 10"
needs = ["instance"]
answer_basis = "seeded"

[[expect]]
path = "A"
same_as = "A.nothing"
"#;

/// A member three steps below its root, under a path depth of two: the
/// sub two steps down is answered, the member fails `limit`. (Every
/// definition's member table is two steps below the root, so a depth of
/// one blocks every sub.)
const EXPECTS_LIMIT_UNDER_A_SETTING: &str = r#"tests = "seeded"
rule = "seeded"
provenance = "PRD 12.1 rule 10"
needs = ["instance"]
answer_basis = "seeded"

[settings]
path_depth = 2

[[expect]]
path = "H.b.c"
presence = "present"

[[expect]]
path = "H.b.c.u"
failure = "limit"
"#;

const HOLDING: &str = "structure def C { param u : Length = 2mm }\n\
                       structure def B { sub c : C }\n\
                       structure def H { sub b : B }\n";

/// The one run of a seeded entry with no search word, ready.
fn only_run(entry: &LoadedEntry) -> ReadyRun {
    let runs = runs_for(&entry.record.needs, &entry.record.candidate_roots());
    assert_eq!(runs.len(), 1, "a seeded entry here has one run: {runs:?}");
    ReadyRun {
        run: runs[0],
        built_gates: BuiltGates::default(),
    }
}

/// The problems `entry` gives in its one run, as text.
fn listed(entry: &LoadedEntry) -> Vec<String> {
    evaluate_problems(entry, only_run(entry))
        .iter()
        .map(ToString::to_string)
        .collect()
}

/// The one problem `entry` gives, as text.
fn sole_problem(entry: &LoadedEntry) -> String {
    let listed = listed(entry);
    assert_eq!(
        listed.len(),
        1,
        "`{}` gives exactly one problem, got {listed:#?}",
        entry.id
    );
    listed.into_iter().next().unwrap_or_default()
}

#[test]
fn an_entry_answered_as_it_expects_gives_no_problem() {
    let entry = seeded("seeded-answered-as-expected", EXPECTS_AS_ANSWERED, SOURCE);
    let problems = listed(&entry);
    assert!(
        problems.is_empty(),
        "every row answered as expected is no problem: {problems:#?}"
    );
}

#[test]
fn a_row_answered_otherwise_is_a_problem_naming_the_path_and_both_sides() {
    let entry = seeded(
        "seeded-present-expected-absent-answered",
        EXPECTS_UNDECLARED_PRESENT,
        SOURCE,
    );
    let problem = sole_problem(&entry);
    let lowered = problem.to_lowercase();
    assert!(
        problem.contains(&entry.id.to_string())
            && problem.contains("`A.nothing`")
            && lowered.contains("present")
            && lowered.contains("absent"),
        "the problem names the entry, the path, the expectation and the answer: {problem}"
    );
}

#[test]
fn a_same_as_row_answered_unequal_is_a_problem_naming_both_paths() {
    let entry = seeded(
        "seeded-same-as-expected-unequal-answered",
        EXPECTS_ROOT_SAME_AS_UNDECLARED,
        SOURCE,
    );
    let problem = sole_problem(&entry);
    assert!(
        problem.contains(&entry.id.to_string())
            && problem.contains("`A`")
            && problem.contains("`A.nothing`"),
        "the problem names the entry and both paths: {problem}"
    );
}

#[test]
fn an_entrys_path_depth_setting_reaches_the_snapshot() {
    let entry = seeded(
        "seeded-limit-under-a-path-depth",
        EXPECTS_LIMIT_UNDER_A_SETTING,
        HOLDING,
    );
    let problems = listed(&entry);
    assert!(
        problems.is_empty(),
        "a path below the entry's path depth answers `limit`: {problems:#?}"
    );
}

#[test]
fn an_entry_whose_verdicts_are_answered_as_expected_gives_no_problem() {
    let entry = seeded(
        "seeded-verdicts-answered-as-expected",
        EXPECTS_VERDICTS_AS_ANSWERED,
        VERDICTS,
    );
    let problems = listed(&entry);
    assert!(
        problems.is_empty(),
        "every verdict answered as expected is no problem: {problems:#?}"
    );
}

#[test]
fn a_verdict_answered_otherwise_is_a_problem_naming_the_path_and_both_sides() {
    let entry = seeded(
        "seeded-satisfied-expected-violated-answered",
        EXPECTS_VIOLATED_SATISFIED,
        VERDICTS,
    );
    let problem = sole_problem(&entry);
    let lowered = problem.to_lowercase();
    assert!(
        problem.contains(&entry.id.to_string())
            && problem.contains("`A/constraint[0]`")
            && lowered.contains("satisfied")
            && lowered.contains("violated"),
        "the problem names the entry, the path, the expectation and the answer: {problem}"
    );
}

#[test]
fn an_entry_whose_summary_and_arguments_are_answered_as_expected_gives_no_problem() {
    let entry = seeded(
        "seeded-summary-answered-as-expected",
        EXPECTS_SUMMARY_AS_ANSWERED,
        SUMMARISED,
    );
    let problems = listed(&entry);
    assert!(
        problems.is_empty(),
        "a summary and verdicts on arguments answered as expected are no problem: \
         {problems:#?}"
    );
}

#[test]
fn a_summary_answered_otherwise_is_a_problem_naming_the_path() {
    let entry = seeded(
        "seeded-empty-summary-expected-counts-answered",
        EXPECTS_SUMMARY_OF_NOTHING,
        SUMMARISED,
    );
    let problem = sole_problem(&entry);
    assert!(
        problem.contains(&entry.id.to_string()) && problem.contains("`S/summary`"),
        "the problem names the entry and the path: {problem}"
    );
}

const BRACKET: &str = "structure def Bolt { param d : Length = 6mm }\n\
                       structure def Bracket { sub b : Bolt { d = 8mm } }\n\
                       structure def Nut { param m : Length = 5mm }\n";

/// `BRACKET`'s default roots, out of source order since the row is a set,
/// and two paths that hold only under them: a path under Bolt, which
/// Bracket uses, is absent.
const EXPECTS_DEFAULT_ROOTS: &str = r#"tests = "seeded"
rule = "seeded"
provenance = "PRD 12.1 rule 10"
needs = ["roots", "instance"]
answer_basis = "seeded"

[[expect]]
roots = ["Nut", "Bracket"]

[[expect]]
path = "Bolt.d"
presence = "absent"

[[expect]]
path = "Bracket.b.d"
value = "8 mm"
"#;

const EXPECTS_BOLT_A_ROOT: &str = r#"tests = "seeded"
rule = "seeded"
provenance = "PRD 12.1 rule 10"
needs = ["roots"]
answer_basis = "seeded"

[[expect]]
roots = ["Bolt"]
"#;

#[test]
fn an_entry_needing_roots_declares_the_default_roots() {
    let entry = seeded(
        "seeded-default-roots-declared",
        EXPECTS_DEFAULT_ROOTS,
        BRACKET,
    );
    let problems = listed(&entry);
    assert!(
        problems.is_empty(),
        "an entry needing `roots` is loaded with the file's default roots: {problems:#?}"
    );
}

#[test]
fn a_roots_row_naming_other_roots_is_a_problem() {
    let entry = seeded(
        "seeded-roots-row-names-a-used-definition",
        EXPECTS_BOLT_A_ROOT,
        BRACKET,
    );
    let problem = sole_problem(&entry);
    assert!(
        problem.contains(&entry.id.to_string())
            && problem.contains("Bolt")
            && problem.contains("Bracket"),
        "the problem names the entry, the row's roots and the default roots: {problem}"
    );
}

const PRESENCE: &str = "structure def Fan { param d : Length = 40mm  constraint d > 1mm }\n\
                        structure def Case { param cooled : Bool = false  \
                        sub fan : Fan where cooled }\n\
                        structure def Top {\n\
                            param x : Bool\n\
                            sub c : Case { cooled = x }\n\
                            sub off : Case\n\
                            sub on : Case { cooled = true }\n\
                            let p = present(self.c.fan)\n\
                            let q = present(self.off.fan)\n\
                            let r = present(self.on.fan)\n\
                            let fl = self.c.fan.d\n\
                        }\n";

/// `PRESENCE` as it is answered: `x` is a root's parameter with no value,
/// so `c.fan`'s guard is undefined of class partial and its presence is
/// undetermined, as is every path below it. `present` of it is undefined,
/// of `off.fan`, whose guard is false, false, and of `on.fan` true; a read
/// below it is undefined. The summary counts `c.fan` once as undetermined,
/// and nothing inside it, and `c`'s verdict on arguments, whose one argument
/// reads `x`; `off.fan` is absent and not counted.
const EXPECTS_PRESENCE_AS_ANSWERED: &str = r#"tests = "seeded"
rule = "seeded"
provenance = "PRD 12.1 rule 10"
needs = ["instance", "guard", "constraint", "summary"]
answer_basis = "seeded"

[[expect]]
path = "Top.c.fan"
presence = "undetermined"

[[expect]]
path = "Top.c.fan"
undetermined_because = "partial"

[[expect]]
path = "Top.c.fan.d"
presence = "undetermined"

[[expect]]
path = "Top.p"
value = "undefined"

[[expect]]
path = "Top.q"
value = "false"

[[expect]]
path = "Top.r"
value = "true"

[[expect]]
path = "Top.fl"
value = "undefined"

[[expect]]
path = "Top/summary"
summary = { violated = 0, undetermined = 2, failed = 0 }
"#;

#[test]
fn an_entry_of_presence_rows_answered_as_expected_gives_no_problem() {
    let entry = seeded(
        "seeded-presence-answered-as-expected",
        EXPECTS_PRESENCE_AS_ANSWERED,
        PRESENCE,
    );
    let problems = listed(&entry);
    assert!(
        problems.is_empty(),
        "presence undetermined, `present` and a read below such a member answered as \
         expected are no problem: {problems:#?}"
    );
}

/// A plate whose `t` two bounds force to 4 mm, and a sub whose guard reads
/// it: with the candidates, `t` is 4 mm and the sub present.
const FORCED_UNDER_A_GUARD: &str = "structure def Plate { param t : Length = auto  \
                                    constraint t >= 4mm  constraint t <= 4mm }\n\
                                    structure def P { param v : Length = 1mm }\n\
                                    structure def Asm { sub a : Plate  \
                                    sub extra : P where self.a.t > 3mm }\n";

const FORCED_NEEDS: &str = r#""instance", "guard", "constraint", "unknown", "solve-forced""#;

fn forced_entry(needs: &str, rows: &str) -> LoadedEntry {
    let expectations = format!(
        r#"tests = "seeded"
rule = "seeded"
provenance = "PRD 12.1 rule 10"
needs = [{needs}]
answer_basis = "seeded"

[[candidates.unknown]]
path = "Asm.a.t"
values = ["3 mm", "4 mm"]
{rows}"#
    );
    seeded(
        "seeded-forced-under-a-guard",
        &expectations,
        FORCED_UNDER_A_GUARD,
    )
}

/// The ready runs of `entry` once `words` are built.
pub fn ready_runs_under(entry: &LoadedEntry, words: &str) -> Vec<ReadyRun> {
    let (built, found) = Built::parse(&format!("built = [{words}]\n"));
    assert!(found.is_empty(), "the seeded built.toml parses: {found:?}");
    runs_of(
        &entry.record.needs,
        &entry.record.candidate_roots(),
        &built,
        false,
    )
    .ready_runs()
}

#[test]
fn an_entry_with_candidates_and_no_search_word_passes_in_its_reference_run() {
    let entry = forced_entry(
        FORCED_NEEDS,
        "\n[[expect]]\npath = \"Asm.a.t\"\nvalue = \"4 mm\"\n\n\
         [[expect]]\npath = \"Asm.extra\"\npresence = \"present\"\n",
    );
    let runs = ready_runs_under(
        &entry,
        r#""constraint", "guard", "instance", "solve-forced", "unknown""#,
    );
    assert_eq!(
        runs.iter().map(|ready| ready.run).collect::<Vec<_>>(),
        [Run::Reference]
    );
    let problems: Vec<String> = evaluate_problems(&entry, runs[0])
        .iter()
        .map(ToString::to_string)
        .collect();
    assert!(problems.is_empty(), "unexpected problems: {problems:#?}");
}

/// Two unknowns of one owner, tied by the one constraint that reads both,
/// so they are one part and neither is decided without the other.
const TWO_TIED: &str = "structure def Asm { let x : Length = auto  let y : Length = auto  \
                        constraint x < y }\n";

/// An entry that needs only the instance plan's words of a solve, and no
/// word of the solve plan, is run with the reference (leaf ε₃, #11841),
/// which tries every combination of its part's lists
/// (docs/prds/solve-on-the-core.md 5.5). Both lists are 1 mm then 2 mm, and
/// of the four combinations only `x` 1 mm with `y` 2 mm holds `x < y`. So
/// the two are decided only where the lists' cross product is formed.
/// Pairing the k-th value of one list with the k-th of the other gives
/// (1 mm, 1 mm) and (2 mm, 2 mm), and both fail `x < y`. Trying each list
/// on its own decides neither unknown, since the constraint also reads the
/// other.
#[test]
fn an_entry_needing_only_the_instance_plan_s_solve_words_is_run_with_the_reference_over_every_combination()
 {
    let expectations = r#"tests = "seeded"
rule = "seeded"
provenance = "PRD 12.1 rule 10"
needs = ["instance", "constraint", "unknown", "solve-forced"]
answer_basis = "seeded"

[[candidates.unknown]]
path = "Asm.x"
values = ["1 mm", "2 mm"]

[[candidates.unknown]]
path = "Asm.y"
values = ["1 mm", "2 mm"]

[[expect]]
path = "Asm.x"
value = "1 mm"

[[expect]]
path = "Asm.y"
value = "2 mm"
"#;
    let entry = seeded("seeded-two-tied-unknowns", expectations, TWO_TIED);
    let runs = ready_runs_under(
        &entry,
        r#""constraint", "instance", "solve-forced", "unknown""#,
    );
    assert_eq!(
        runs.iter().map(|ready| ready.run).collect::<Vec<_>>(),
        [Run::Reference]
    );
    let problems: Vec<String> = evaluate_problems(&entry, runs[0])
        .iter()
        .map(ToString::to_string)
        .collect();
    assert!(
        problems.is_empty(),
        "every combination of the lists is tried, so `x` and `y` are decided together: \
         {problems:#?}"
    );
}

/// A decision row is asked at its unknown's decision node, below its
/// owner's `solves` at the unknown's own step, which the host answers with
/// the decision (`HostAnswer::Decision`); a value row at the same path is
/// asked at the unknown's cell. On the solve crate the reference tries the
/// entry's candidates (leaf ε₂, #11840): `t` is decided 4 mm.
#[test]
fn a_decision_row_is_asked_at_its_unknown_s_decision_node() {
    let entry = forced_entry(
        &format!(r#"{FORCED_NEEDS}, "reference""#),
        "\n[[expect]]\npath = \"Asm.a.t\"\ndecision = { word = \"decided\", value = \"4 mm\" }\n\n\
         [[expect]]\npath = \"Asm.a.t\"\nvalue = \"4 mm\"\n",
    );
    let (rows, _) = path_rows(&entry);
    let asked: Vec<String> = demanded(&rows).iter().map(ToString::to_string).collect();
    assert_eq!(asked, ["Asm.a/solves.t", "Asm.a.t"]);
    let runs = ready_runs_under(
        &entry,
        r#""constraint", "guard", "instance", "reference", "solve-forced", "unknown""#,
    );
    assert_eq!(
        runs.iter().map(|ready| ready.run).collect::<Vec<_>>(),
        [Run::Reference]
    );
    let problems: Vec<String> = evaluate_problems(&entry, runs[0])
        .iter()
        .map(ToString::to_string)
        .collect();
    assert!(problems.is_empty(), "unexpected problems: {problems:#?}");
}

/// Two parts of one solve (leaf η, #11843): `x`, which no listed value
/// fits, each turned down by one constraint, and `y`, which `==` pins.
const CARRIED_SOURCE: &str = "structure def S { let x : Length = auto  let y : Length = auto  \
                              constraint x >= 5mm  constraint x <= 3mm  \
                              constraint y == 2mm }\n";

/// The entry of [`CARRIED_SOURCE`] with `rows`: the reference tries 2, 4
/// and 6 mm for `x`, and 2 and 3 mm for `y`.
fn carried_entry(rows: &str) -> LoadedEntry {
    let expectations = format!(
        r#"tests = "seeded"
rule = "seeded"
provenance = "PRD 12.1 rule 10"
needs = ["instance", "constraint", "unknown", "solve-forced", "reference", "solve-report"]
answer_basis = "seeded"

[[candidates.unknown]]
path = "S.x"
values = ["2 mm", "4 mm", "6 mm"]

[[candidates.unknown]]
path = "S.y"
values = ["2 mm", "3 mm"]
{rows}"#
    );
    seeded(
        "seeded-what-a-decision-carries",
        &expectations,
        CARRIED_SOURCE,
    )
}

/// The problems of `entry` in its reference run once `solve-report` is
/// built.
fn carried_problems(entry: &LoadedEntry) -> Vec<String> {
    let runs = ready_runs_under(
        entry,
        r#""constraint", "instance", "reference", "solve-forced", "solve-report", "unknown""#,
    );
    assert_eq!(
        runs.iter().map(|ready| ready.run).collect::<Vec<_>>(),
        [Run::Reference]
    );
    evaluate_problems(entry, runs[0])
        .iter()
        .map(ToString::to_string)
        .collect()
}

/// A decision row carrying `named` and `settled_by`, and a `check` row,
/// are compared (leaf η, #11843): the entry passes once its answers meet
/// them. `check` is asked at the root's summary.
#[test]
fn an_entry_whose_decisions_carry_what_its_rows_pin_passes() {
    let entry = carried_entry(
        "\n[[expect]]\npath = \"S.x\"\n\
         decision = { word = \"no-value-fits\", named = [\"S/constraint[0]\", \"S/constraint[1]\"] }\n\n\
         [[expect]]\npath = \"S.y\"\n\
         decision = { word = \"decided\", value = \"2 mm\", settled_by = { by = \"pinned\" } }\n\n\
         [[expect]]\npath = \"S\"\ncheck = \"fails\"\n",
    );
    let (rows, _) = path_rows(&entry);
    let asked: Vec<String> = demanded(&rows).iter().map(ToString::to_string).collect();
    assert_eq!(asked, ["S/solves.x", "S/solves.y", "S/summary"]);
    let problems = carried_problems(&entry);
    assert!(problems.is_empty(), "unexpected problems: {problems:#?}");
}

/// What a decision carries otherwise than its row pins, and a `check`
/// answered otherwise, are problems naming the path and what missed.
#[test]
fn what_a_decision_carries_otherwise_is_a_problem_naming_the_key() {
    let entry = carried_entry(
        "\n[[expect]]\npath = \"S.x\"\n\
         decision = { word = \"no-value-fits\", named = [\"S/constraint[0]\"] }\n\n\
         [[expect]]\npath = \"S.y\"\n\
         decision = { word = \"decided\", settled_by = { by = \"objective\", rank = 0 } }\n\n\
         [[expect]]\npath = \"S\"\ncheck = \"passes\"\n",
    );
    let problems = carried_problems(&entry);
    assert_eq!(problems.len(), 3, "{problems:#?}");
    for (path, named) in [
        ("`S.x`", "`named`"),
        ("`S.y`", "`settled_by`"),
        ("`S`", "Passes"),
    ] {
        assert!(
            problems
                .iter()
                .any(|problem| problem.contains(path) && problem.contains(named)),
            "a problem names {path} and {named}: {problems:#?}"
        );
    }
}

/// A failure row pinning `blocked_by` is asked where its failure starts
/// beside the paths, and a `report` row the planning node at each `solves`
/// it names among them and each group's report beside them.
#[test]
fn a_blocked_by_or_report_row_is_asked_beside_the_paths() {
    let text = r#"tests = "seeded"
rule = "seeded"
provenance = "PRD 12.1 rule 10"
needs = ["instance", "constraint", "unknown", "solve-report"]
answer_basis = "seeded"

[[expect]]
path = "S.x"
failure = { code = "blocked", blocked_by = "S.blank" }

[[expect]]
path = "Asm"
report = { solves = ["Asm.a/solves", "Asm.b/solves"], closing_reads = ["len = self.b.k", "len = self.a.k"], auto_at = ["Asm.a.k", "Asm.b.k"] }
"#;
    let entry = seeded("seeded-beside-rows", text, CARRIED_SOURCE);
    let (rows, _) = path_rows(&entry);
    let beside = beside_paths(&rows);
    let blocked: Vec<String> = beside.blocked.iter().map(ToString::to_string).collect();
    assert_eq!(blocked, ["S.x"]);
    let reports: Vec<String> = beside.reports.iter().map(ToString::to_string).collect();
    assert_eq!(reports, ["Asm.a/solves", "Asm.b/solves"]);
    let asked: Vec<String> = demanded(&rows).iter().map(ToString::to_string).collect();
    assert_eq!(asked, ["S.x", "Asm", "Asm.a/solves", "Asm.b/solves"]);
}

/// In the run with the searches the reference has no candidates to try,
/// so `t`, a real unknown with no list, answers "not built yet" naming the
/// real search (leaf λ, #11848), and the guard of `extra`, which reads it,
/// is blocked, and so is `extra`.
#[test]
fn the_search_run_ignores_the_candidates_and_leaves_a_value_to_leaf_lambda() {
    let entry = forced_entry(
        &format!(r#"{FORCED_NEEDS}, "real-search""#),
        "\n[[expect]]\npath = \"Asm.a.t\"\nvalue = \"4 mm\"\n\n\
         [[expect]]\npath = \"Asm.extra\"\nfailure = \"blocked\"\nrun = \"searches\"\n",
    );
    let runs = ready_runs_under(
        &entry,
        r#""constraint", "guard", "instance", "real-search", "solve-forced", "unknown""#,
    );
    let searches = runs
        .iter()
        .copied()
        .find(|ready| ready.run == Run::Searches)
        .unwrap_or_else(|| panic!("the search run is ready, got {runs:?}"));
    let problems: Vec<String> = evaluate_problems(&entry, searches)
        .iter()
        .map(ToString::to_string)
        .collect();
    assert_eq!(
        problems.len(),
        1,
        "only the value row is a problem: the guard reads a `t` the reference cannot decide \
         with no list, so `extra` is blocked; got {problems:#?}"
    );
    assert!(
        problems[0].contains("Asm.a.t") && problems[0].contains("#11848"),
        "the value row with the searches names leaf λ, #11848: {}",
        problems[0]
    );
}

/// An integer, a bool and a length, none of them an unknown.
pub const NUMBER_BOOL_AND_LENGTH: &str =
    "structure def A { param k : Int = 3  param on : Bool = true  param t : Length = 2mm }\n";

/// An entry about `A` needing `needs`, with no candidates, so that its one
/// run is the run with the searches.
fn searched_entry(needs: &str, rows: &str) -> LoadedEntry {
    let expectations = format!(
        r#"tests = "seeded"
rule = "seeded"
provenance = "PRD 12.1 rule 10"
needs = [{needs}]
answer_basis = "seeded"
{rows}"#
    );
    seeded(
        "seeded-number-bool-and-length",
        &expectations,
        NUMBER_BOOL_AND_LENGTH,
    )
}

/// The problems of `entry`'s run with the searches once `words` are built.
fn search_run_problems(entry: &LoadedEntry, words: &str) -> Vec<String> {
    let runs = ready_runs_under(entry, words);
    assert_eq!(
        runs.iter().map(|ready| ready.run).collect::<Vec<_>>(),
        [Run::Searches],
        "an entry with no candidates and a search word has the one run with the searches"
    );
    evaluate_problems(entry, runs[0])
        .iter()
        .map(ToString::to_string)
        .collect()
}

#[test]
fn a_value_with_the_discrete_search_alone_is_compared_exactly() {
    let entry = searched_entry(
        r#""instance", "discrete-search""#,
        "\n[[expect]]\npath = \"A.k\"\nvalue = \"3\"\n\n\
         [[expect]]\npath = \"A.on\"\nvalue = \"true\"\n\n\
         [[expect]]\npath = \"A.t\"\nvalue = \"2 mm\"\n",
    );
    let problems = search_run_problems(&entry, r#""discrete-search", "instance""#);
    assert!(
        problems.is_empty(),
        "the discrete search states no tolerance, so its values are compared exactly: \
         {problems:#?}"
    );
}

#[test]
fn a_value_answered_otherwise_with_the_discrete_search_is_a_mismatch() {
    let entry = searched_entry(
        r#""instance", "discrete-search""#,
        "\n[[expect]]\npath = \"A.k\"\nvalue = \"4\"\n",
    );
    let problems = search_run_problems(&entry, r#""discrete-search", "instance""#);
    assert_eq!(
        problems.len(),
        1,
        "one row answered otherwise: {problems:#?}"
    );
    let problem = &problems[0];
    assert!(
        problem.contains("`A.k`") && problem.contains("expected 4") && problem.contains('3'),
        "the mismatch names the path, the expected 4 and the answered 3: {problem}"
    );
    assert!(
        !problem.contains("#11848"),
        "the row was compared, not left to leaf λ: {problem}"
    );
}

#[test]
fn with_a_search_that_states_a_tolerance_a_number_waits_for_the_real_search() {
    let entry = searched_entry(
        r#""instance", "default-search""#,
        "\n[[expect]]\npath = \"A.on\"\nvalue = \"true\"\n\n\
         [[expect]]\npath = \"A.t\"\nvalue = \"2 mm\"\n\n\
         [[expect]]\npath = \"A.k\"\nvalue = \"3\"\n",
    );
    let problems = search_run_problems(&entry, r#""default-search", "instance""#);
    assert_eq!(
        problems.len(),
        2,
        "the two numbers wait for the comparison within the tolerance, the bool does not: \
         {problems:#?}"
    );
    for (problem, path) in problems.iter().zip(["A.t", "A.k"]) {
        assert!(
            problem.contains(&format!("`{path}`"))
                && problem.contains("`real-search`")
                && problem.contains("#11848"),
            "the number at `{path}` names the word `real-search` and its owner #11848: \
             {problem}"
        );
    }
}

/// Run on the solve crate's kinds, whose reference tries the candidates
/// (leaf ε₂, #11840): a number about the halved root is compared within the
/// tolerance the stretch finder halves to (leaf ζ, #11842), the one
/// function `reify_eval_solve::stated_tolerance`, 1 µm for a length of 4
/// mm. 4.0005 mm meets the decided 4 mm, which an exact comparison misses,
/// as a value row and as a decision's value; 4.002 mm misses it.
#[test]
fn in_the_reference_a_number_about_a_halved_root_is_compared_within_the_stated_tolerance() {
    let halved = |rows: &str| {
        let expectations = format!(
            r#"tests = "seeded"
rule = "seeded"
provenance = "PRD 12.1 rule 10"
needs = [{FORCED_NEEDS}, "objective"]
answer_basis = "seeded"

[[candidates.unknown]]
path = "Asm.a.t"
values = ["3 mm", "4 mm"]
by_halving = true

[[expect]]
path = "Asm.extra"
presence = "present"
{rows}"#
        );
        seeded(
            "seeded-halved-forced-under-a-guard",
            &expectations,
            FORCED_UNDER_A_GUARD,
        )
    };
    for (number, met) in [("4 mm", true), ("4.0005 mm", true), ("4.002 mm", false)] {
        let entry = halved(&format!(
            "\n[[expect]]\npath = \"Asm.a.t\"\nvalue = \"{number}\"\n\n\
             [[expect]]\npath = \"Asm.a.t\"\ndecision = {{ word = \"decided\", value = \"{number}\" }}\n"
        ));
        let runs = ready_runs_under(
            &entry,
            r#""constraint", "guard", "instance", "objective", "solve-forced", "unknown""#,
        );
        assert_eq!(
            runs.iter().map(|ready| ready.run).collect::<Vec<_>>(),
            [Run::Reference]
        );
        let problems: Vec<String> = evaluate_problems(&entry, runs[0])
            .iter()
            .map(ToString::to_string)
            .collect();
        if met {
            assert!(
                problems.is_empty(),
                "{number} is within the stated tolerance of the decided 4 mm: {problems:#?}"
            );
            continue;
        }
        assert_eq!(
            problems.len(),
            2,
            "{number} misses the decided 4 mm, as a value and as a decision: {problems:#?}"
        );
        for problem in &problems {
            assert!(
                problem.contains("`Asm.a.t`") && !problem.contains("has not written"),
                "the number is compared, naming its path: {problem}"
            );
        }
    }
}
