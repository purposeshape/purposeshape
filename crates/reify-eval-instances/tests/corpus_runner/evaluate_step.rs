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
//! entry's solve settings with its own over them.
//! A decision row is asked at its unknown's decision node ([`asked_at`]).
//!
//! Each row is compared as row_placement.rs::comparison says: exactly,
//! unless it pins a number in the run with the searches of an entry
//! needing a search that states a tolerance, or in the reference run about
//! a root whose candidate list is marked `by_halving`. Such a row is
//! compared within that tolerance by the leaf that builds `real-search`,
//! respectively `objective`: until it writes the comparison, the row is a
//! problem naming it. A solve setting
//! an entry or a row gives a run's load that no solver of the run reads is
//! a problem naming the word of the search that reads it and its owner
//! (`solve_settings::read_by`), so it is never ignored: the reference reads
//! its own rows (`reify_eval_solve::read_by_the_reference`), and nothing
//! else reads one until a search's leaf makes its run read its rows.
//!
//! Each path is a request of its own, so the order of asking is real. A
//! row after an edit is checked by edit_sequence.rs; a `roots` row is
//! compared with the file's default roots; an `open` row is asked and not
//! compared. Each declared root's summary is
//! asked too, after the rows' paths, where no row names it: it is compared
//! between the two orders alone (step 3). What a `gap` row and a `measure`
//! row are compared with is asked beside the paths, after them, in the
//! same session ([`Beside`]): where the verdict's gap starts
//! (gap_check.rs) and the constraint's measure (measure_check.rs, leaf ε₁
//! #11838).

use std::collections::HashMap;
use std::convert::Infallible;

use reify_core::{DefinitionName, InstancePath, PathStep};
use reify_eval_instances::{
    CoreReport, DemandError, GapAnswer, Host, HostAnswer, Loaded, MeasureAnswer, MemberKinds,
    Settings,
};
use reify_eval_kind_checks::{Answered, FreshMismatch, order_check};
use reify_eval_solve::Setting;
use reify_eval_source::{DefinitionList, MemberKind};

use crate::answer_check;
use crate::bookkeeping::Built;
use crate::compile_step::{compiled, entry_file, no_entry_file};
use crate::corpus_tree::{LoadedEntry, Problem};
use crate::debug_mode::report_problems;
use crate::declared_roots::{declared_roots, has_roots_row, roots_row_problems};
use crate::entry::GeometryMemberRow;
use crate::expectation::{Expectation, Form};
use crate::gap_check;
use crate::measure_check;
use crate::needs::Need;
use crate::ready::{ReadyEntry, ready_entries, run_entry};
use crate::relation_check;
use crate::row_placement::{BuiltGates, Comparison, ReadyRun, Run, comparison, runs_for};
use crate::runs::runs_of;
use crate::seeded::seeded;
use crate::solve_settings::{SolveSettings, read_by};
use crate::solving::{Solving, load, solve_host, solve_kinds};

/// What asking one path gave.
pub type Asked = Result<HostAnswer, DemandError>;

/// What asking each of some paths gave, by path.
pub type Answers = HashMap<InstancePath, Asked>;

/// What the host answered beside the paths asked, after them in the same
/// session, by path: where the gap of the verdict at each `gap` row's path
/// starts (`Host::gap`), and the measure of the constraint at each
/// `measure` row's path (`Host::measure`).
#[derive(Debug, Default)]
pub struct Beside {
    pub gaps: HashMap<InstancePath, Result<Option<GapAnswer>, DemandError>>,
    pub measures: HashMap<InstancePath, Result<MeasureAnswer, DemandError>>,
}

/// The paths of the rows whose comparison is asked beside the paths: each
/// `gap` row's and each `measure` row's, each once, in row order.
#[derive(Debug, Default)]
pub struct BesidePaths<'r> {
    pub gaps: Vec<&'r InstancePath>,
    pub measures: Vec<&'r InstancePath>,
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
    let (rows, mut problems) = path_rows(entry);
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
    for (row_settings, rows) in path_rows_by_settings(entry) {
        let solving = match row_settings {
            None => solving.clone(),
            Some(row_settings) => match solving.under(row_settings) {
                Ok(solving) => solving,
                Err(refused) => {
                    problems.push(problem(refused));
                    continue;
                }
            },
        };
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
    let demanded_paths = demanded(rows);
    let rows_paths: Vec<&InstancePath> = demanded_paths.iter().collect();
    let roots = declared_roots(entry, definitions, &rows_paths);
    let summaries: Vec<InstancePath> = roots
        .iter()
        .map(summary_of)
        .filter(|summary| !rows_paths.contains(&summary))
        .collect();
    let paths: Vec<&InstancePath> = rows_paths.into_iter().chain(&summaries).collect();
    let beside_rows = beside_paths(rows);
    let (forward, beside, forward_reports) = asked_fresh(
        definitions,
        &roots,
        settings,
        kinds,
        solving,
        paths.iter().copied(),
        &beside_rows,
    );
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
    for (path, form) in rows.iter().copied() {
        let halved = halving_roots.contains(path.root());
        let (how, word) = match comparison(form, run.run, &entry.record.needs, halved) {
            Comparison::Exact => {
                compared.push((path, form));
                continue;
            }
            Comparison::WithinHalvingTolerance => (
                "in the reference a number about a root whose real unknown the default \
                 chooses is compared within the tolerance of the stretch finder's halving",
                Need::Objective,
            ),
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
        answer_problems(&paths, &compared, &forward, &beside)
            .into_iter()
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
    for reports in [&forward_reports, &reverse_reports] {
        problems.extend(report_problems(&entry.id, reports));
    }
    problems
}

/// A problem for each solve setting given to a load of `entry` in `run`,
/// by its `[settings]` or a row's, that no solver of the run reads, naming
/// the word of the search that reads it and that word's owner. In the
/// reference run the reference reads its own rows; in the run with the
/// searches and in the single run nothing reads a setting until a search's
/// leaf makes its run read its rows.
fn unread_settings(entry: &LoadedEntry, run: Run) -> Vec<String> {
    let read: &[Setting] = match run {
        Run::Reference => reify_eval_solve::read_by_the_reference(),
        Run::Searches | Run::Single => &[],
    };
    let in_table = entry
        .record
        .settings
        .iter()
        .flat_map(|settings| settings.solve.keys());
    let in_rows = entry
        .record
        .expect
        .iter()
        .filter_map(|row| row.settings.as_ref())
        .flat_map(|settings| settings.keys());
    let mut given: Vec<Setting> = Vec::new();
    for setting in in_table.chain(in_rows) {
        if !given.contains(&setting) {
            given.push(setting);
        }
    }
    given
        .into_iter()
        .filter(|setting| !read.contains(setting))
        .map(|setting| {
            let key = setting.key();
            let word = read_by(setting);
            let owner = word.owner();
            format!(
                "the solve setting `{key}` is given to the {run} run's load, but no solver of \
                 that run reads it: the search that reads it is `{word}`'s, which its leaf \
                 ({owner}) builds"
            )
        })
        .collect()
}

/// Rows asked under one row-level `settings` (none for rows setting none),
/// each row's path and form.
type SettingsGroup<'e> = (Option<&'e SolveSettings>, Vec<(&'e InstancePath, &'e Form)>);

/// The rows about a path of the source as written, in groups of one
/// row-level `settings` each, the groups in the order they first appear
/// and each group's rows in row order.
fn path_rows_by_settings(entry: &LoadedEntry) -> Vec<SettingsGroup<'_>> {
    let mut groups: Vec<SettingsGroup<'_>> = Vec::new();
    let at_source = entry
        .record
        .expect
        .iter()
        .filter(|row| row.after_edit.is_none());
    for row in at_source {
        let Some(at) = path_row(row) else {
            continue;
        };
        let settings = row.settings.as_ref();
        match groups.iter_mut().find(|(group, _)| *group == settings) {
            Some((_, rows)) => rows.push(at),
            None => groups.push((settings, vec![at])),
        }
    }
    groups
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
    let mut problems = Vec::new();
    for path in paths {
        if let Err(error) = &forward[*path] {
            problems.push(format!("`{path}` cannot be asked: {error}"));
        }
    }
    for (path, form) in rows {
        problems.extend(row_mismatch(path, form, forward, beside));
    }
    problems
}

/// The path of each `gap` row of `rows`, where the host is asked where a
/// verdict's gap starts, and of each `measure` row, where it is asked the
/// constraint's measure, each once, in row order.
pub fn beside_paths<'r>(rows: &[(&'r InstancePath, &Form)]) -> BesidePaths<'r> {
    let mut paths = BesidePaths::default();
    for (path, form) in rows {
        let listed = match form {
            Form::Gap(_) => &mut paths.gaps,
            Form::Measure(_) => &mut paths.measures,
            _ => continue,
        };
        if !listed.contains(path) {
            listed.push(path);
        }
    }
    paths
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
    let mut rows = Vec::new();
    let mut problems = Vec::new();
    let at_step = entry
        .record
        .expect
        .iter()
        .filter(|row| row.after_edit == after_edit);
    for row in at_step {
        match path_row(row) {
            Some(at) => rows.push(at),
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

/// Where each row is asked ([`asked_at`]), then its `same_as` path, or for
/// a `counts`, `ties` or `affected_by` row the `problem` paths its relation
/// is read from, each once, in row order.
pub fn demanded(rows: &[(&InstancePath, &Form)]) -> Vec<InstancePath> {
    let mut paths = Vec::new();
    for (path, form) in rows {
        let at = asked_at(path, form);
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

/// Where the row at `path` of `form` is asked: a decision row at its
/// unknown's decision node, below its owner's `solves` at the unknown's own
/// step (docs/prds/solve-on-the-core.md 5.4), which the host answers with
/// the decision; every other row at its path. A decision row whose last
/// step names no unknown is asked at its path, and its answer misses it.
pub fn asked_at(path: &InstancePath, form: &Form) -> InstancePath {
    match form {
        Form::Decision(_) => decision_node(path).unwrap_or_else(|| path.clone()),
        _ => path.clone(),
    }
}

/// The decision node of the unknown at `path`: its owner's `solves`, then
/// the unknown's own step, a member or an `/auto[...]`.
pub fn decision_node(path: &InstancePath) -> Option<InstancePath> {
    let (last, owner) = path.steps().split_last()?;
    if !matches!(last, PathStep::Member(_) | PathStep::Auto(_)) {
        return None;
    }
    let steps = owner
        .iter()
        .cloned()
        .chain([PathStep::Solves, last.clone()])
        .collect();
    InstancePath::from_steps(path.root().clone(), steps).ok()
}

/// The summary of the instance at `root`.
pub fn summary_of(root: &DefinitionName) -> InstancePath {
    InstancePath::from_steps(root.clone(), vec![PathStep::Summary])
        .unwrap_or_else(|error| panic!("a root's summary is a path: {error}"))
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
/// paths starts, and the measure of the constraint at each of its measure
/// paths; and what the host's core reported of itself meanwhile.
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
    (answers, Beside { gaps, measures }, host.take_reports())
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
/// which is its own problem. A `gap` or `measure` row whose run asked no
/// gap or measure is a miss.
fn row_mismatch(
    path: &InstancePath,
    form: &Form,
    answers: &Answers,
    beside: &Beside,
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
        _ => None,
    };
    if let Some(missed) = relation {
        return missed.map(|what| format!("`{path}`: {what}"));
    }
    let Ok(answer) = &answers[&asked_at(path, form)] else {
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
        form => answer_check::mismatch(form, answer).map(|what| format!("`{path}`: {what}")),
    }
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
fn ready_runs_under(entry: &LoadedEntry, words: &str) -> Vec<ReadyRun> {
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
const NUMBER_BOOL_AND_LENGTH: &str =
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
/// (leaf ε₂, #11840): the number about the halved root is the one problem.
#[test]
fn in_the_reference_a_number_about_a_halved_root_waits_for_leaf_zeta() {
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
path = "Asm.a.t"
value = "4 mm"

[[expect]]
path = "Asm.extra"
presence = "present"
"#
    );
    let entry = seeded(
        "seeded-halved-forced-under-a-guard",
        &expectations,
        FORCED_UNDER_A_GUARD,
    );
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
    assert_eq!(
        problems.len(),
        1,
        "only the number about the halved root waits; the presence is compared: {problems:#?}"
    );
    assert!(
        problems[0].contains("`Asm.a.t`")
            && problems[0].contains("`objective`")
            && problems[0].contains("#11842"),
        "the number names the word `objective` and its owner #11842: {}",
        problems[0]
    );
}

/// A setting given to a load that no solver of the run reads is never
/// ignored: it is a problem naming the setting, the word of the search that
/// reads it and that word's owner. In the single run nothing reads one.
#[test]
fn a_setting_no_solver_of_the_run_reads_is_a_problem_naming_the_leaf_whose_search_reads_it() {
    let expectations = r#"tests = "seeded"
rule = "seeded"
provenance = "PRD 12.1 rule 10"
needs = ["instance", "settings"]
answer_basis = "seeded"

[settings]
discrete_combinations = 100

[[expect]]
path = "A.k"
value = "3"
settings = { real_search_steps = 10 }
"#;
    let entry = seeded(
        "seeded-solve-settings-set",
        expectations,
        NUMBER_BOOL_AND_LENGTH,
    );
    let runs = ready_runs_under(&entry, r#""instance", "settings""#);
    assert_eq!(
        runs.iter().map(|ready| ready.run).collect::<Vec<_>>(),
        [Run::Single]
    );
    let problems: Vec<String> = evaluate_problems(&entry, runs[0])
        .iter()
        .map(ToString::to_string)
        .collect();
    assert_eq!(
        problems.len(),
        2,
        "one problem per setting no solver of the run reads, and none for the row answered \
         as expected: {problems:#?}"
    );
    for (problem, (key, word, owner)) in problems.iter().zip([
        ("discrete_combinations", "discrete-search", "#11847"),
        ("real_search_steps", "real-search", "#11848"),
    ]) {
        assert!(
            problem.contains(&format!("`{key}`"))
                && problem.contains(&format!("`{word}`"))
                && problem.contains(owner),
            "the setting `{key}` is a problem naming the word `{word}` and its owner \
             {owner}: {problem}"
        );
    }
}

/// Two discrete unknowns tied by one constraint: of the six combinations
/// of their lists only `a` 2 with `b` 5 fits, and it is the reference's
/// last.
const TIED_DISCRETE: &str =
    "structure def Asm { let a : Int = auto  let b : Int = auto  constraint a * 10 + b == 25 }\n";

/// An entry of [`TIED_DISCRETE`] with `head` after its candidates and
/// `rows` as its rows.
fn tied_discrete_entry(head: &str, rows: &str) -> LoadedEntry {
    let expectations = format!(
        r#"tests = "seeded"
rule = "seeded"
provenance = "PRD 12.1 rule 10"
needs = ["unknown", "constraint", "reference", "settings"]
answer_basis = "seeded"
{head}
[[candidates.unknown]]
path = "Asm.a"
values = ["1", "2"]

[[candidates.unknown]]
path = "Asm.b"
values = ["3", "4", "5"]
{rows}"#
    );
    seeded("seeded-tied-discrete", &expectations, TIED_DISCRETE)
}

/// The reference run of `entry`'s ready runs, the words it needs built.
fn reference_run(entry: &LoadedEntry) -> ReadyRun {
    let runs = ready_runs_under(entry, r#""constraint", "reference", "settings", "unknown""#);
    assert_eq!(
        runs.iter().map(|ready| ready.run).collect::<Vec<_>>(),
        [Run::Reference]
    );
    runs[0]
}

/// Each row is asked under its own settings over the entry's: under five
/// combinations the reference stops before the one that fits, under six it
/// tries it, and a row with none of its own is asked under the default.
#[test]
fn a_reference_run_asks_each_row_under_its_own_settings() {
    let entry = tied_discrete_entry(
        "",
        r#"
[[expect]]
path = "Asm.a"
decision = { word = "none-found" }
settings = { discrete_combinations = 5 }

[[expect]]
path = "Asm.a"
decision = { word = "decided", value = "2" }
settings = { discrete_combinations = 6 }

[[expect]]
path = "Asm.b"
decision = { word = "decided", value = "5" }
"#,
    );
    let problems: Vec<String> = evaluate_problems(&entry, reference_run(&entry))
        .iter()
        .map(ToString::to_string)
        .collect();
    assert!(problems.is_empty(), "unexpected problems: {problems:#?}");
}

/// An entry's `[settings]` bound every row that sets none of its own.
#[test]
fn an_entry_s_settings_bound_every_row_without_its_own() {
    let entry = tied_discrete_entry(
        "\n[settings]\ndiscrete_combinations = 5\n",
        r#"
[[expect]]
path = "Asm.a"
decision = { word = "none-found" }

[[expect]]
path = "Asm.b"
decision = { word = "none-found" }
"#,
    );
    let problems: Vec<String> = evaluate_problems(&entry, reference_run(&entry))
        .iter()
        .map(ToString::to_string)
        .collect();
    assert!(problems.is_empty(), "unexpected problems: {problems:#?}");
}
