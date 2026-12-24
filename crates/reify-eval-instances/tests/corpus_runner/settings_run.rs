//! What an entry's and its rows' solve settings do to a run
//! (docs/prds/solve-on-the-core.md section 5.10, leaf ι #11845), which
//! evaluate_step.rs asks and turns into problems. The rows are asked in
//! groups of one row-level `settings` each ([`by_settings`]), each group on
//! fresh hosts under the entry's `[settings]` with its own over them
//! (`solving::Solving::under`). A solve setting an entry or a row gives a
//! run's load that no solver of the run reads is a problem naming the word
//! of the search that reads it and its owner (`solve_settings::read_by`),
//! so it is never ignored ([`unread_settings`]): the reference reads its own
//! rows (`reify_eval_solve::read_by_the_reference`), and nothing else reads
//! one until a search's leaf makes its run read its rows.

use reify_core::InstancePath;
use reify_eval_solve::Setting;

use crate::corpus_tree::LoadedEntry;
use crate::evaluate_step::{NUMBER_BOOL_AND_LENGTH, evaluate_problems, ready_runs_under};
use crate::expectation::Form;
use crate::row_placement::{ReadyRun, Run};
use crate::seeded::seeded;
use crate::solve_settings::{SolveSettings, read_by};

/// A row about a path: its path, its form, and the solve settings it sets
/// of its own, none where it sets none.
pub type RowUnder<'e> = (&'e InstancePath, &'e Form, Option<&'e SolveSettings>);

/// Rows asked under one row-level `settings` (none for rows setting none),
/// each row's path and form.
pub type SettingsGroup<'e> = (Option<&'e SolveSettings>, Vec<(&'e InstancePath, &'e Form)>);

/// `rows` in groups of one row-level `settings` each, the groups in the
/// order they first appear and each group's rows in row order.
pub fn by_settings<'e>(rows: &[RowUnder<'e>]) -> Vec<SettingsGroup<'e>> {
    let mut groups: Vec<SettingsGroup<'e>> = Vec::new();
    for &(path, form, settings) in rows {
        match groups.iter_mut().find(|(group, _)| *group == settings) {
            Some((_, rows)) => rows.push((path, form)),
            None => groups.push((settings, vec![(path, form)])),
        }
    }
    groups
}

/// A problem for each solve setting given to a load of `entry` in `run`,
/// by its `[settings]` or a row's, that no solver of the run reads, naming
/// the word of the search that reads it and that word's owner. In the
/// reference run the reference reads its own rows; in the run with the
/// searches and in the single run nothing reads a setting until a search's
/// leaf makes its run read its rows.
pub fn unread_settings(entry: &LoadedEntry, run: Run) -> Vec<String> {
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

/// In the reference run the reference reads its own rows and no other: a
/// setting of another search's given beside one of the reference's is the
/// one problem, naming it, the word of the search that reads it and that
/// word's owner, and the reference's own row is no problem.
#[test]
fn a_setting_the_reference_does_not_read_is_a_problem_in_the_reference_run() {
    let entry = tied_discrete_entry(
        "\n[settings]\ninteger_domain_values = 10\n",
        r#"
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
    let [problem] = problems.as_slice() else {
        panic!("one problem, for the setting the reference does not read: {problems:#?}");
    };
    assert!(
        problem.contains("`integer_domain_values`")
            && problem.contains("`discrete-search`")
            && problem.contains("#11847")
            && !problem.contains("discrete_combinations"),
        "the setting `integer_domain_values` is a problem naming the word `discrete-search` \
         and its owner #11847, and the reference's own `discrete_combinations` is none: \
         {problem}"
    );
}
