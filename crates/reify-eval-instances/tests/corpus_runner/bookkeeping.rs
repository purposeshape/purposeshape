//! The corpus's three bookkeeping files (docs/prds/instances-on-the-core.md
//! section 5.8): the words built so far, the committed count of waiting
//! entries per owner, and the disputed entries. Which of an entry's runs
//! they make ready is runs.rs's.

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;

use crate::corpus_tree::{self, EntryId, LoadedEntry, Problem};
use crate::needs::{Need, Owner};
use crate::plan::Plan;

/// `built.toml`: the words built so far, listed sorted and once each.
pub struct Built(BTreeSet<Need>);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BuiltFile {
    built: Vec<Need>,
}

impl Built {
    pub fn parse(text: &str) -> (Built, Vec<Problem>) {
        let mut problems = Vec::new();
        let listed = match toml::from_str::<BuiltFile>(text) {
            Ok(file) => file.built,
            Err(error) => {
                problems.push(Problem::new(corpus_tree::BUILT, error.to_string()));
                Vec::new()
            }
        };
        let words: Vec<&str> = listed.iter().map(|need| need.word()).collect();
        if words.windows(2).any(|pair| pair[0] >= pair[1]) {
            problems.push(Problem::new(
                corpus_tree::BUILT,
                format!(
                    "the words must be sorted and each listed once, got `{}`",
                    words.join("`, `")
                ),
            ));
        }
        (Built(listed.into_iter().collect()), problems)
    }

    pub fn contains(&self, need: Need) -> bool {
        self.0.contains(&need)
    }
}

/// `waiting.toml`: one `<task id> = <count>` row per owner with waiting
/// entries.
pub struct Waiting(BTreeMap<Owner, i64>);

impl Waiting {
    pub fn parse(text: &str) -> (Waiting, Vec<Problem>) {
        let mut problems = Vec::new();
        let mut rows = BTreeMap::new();
        match text.parse::<toml::Table>() {
            Ok(table) => {
                for (key, value) in table {
                    match (key.parse::<u32>(), value.as_integer()) {
                        (Ok(task), Some(count)) => {
                            rows.insert(Owner(task), count);
                        }
                        (Err(_), _) => problems.push(Problem::new(
                            corpus_tree::WAITING,
                            format!("the key `{key}` is not a task id"),
                        )),
                        (_, None) => problems.push(Problem::new(
                            corpus_tree::WAITING,
                            format!("the count of `{key}` is not an integer"),
                        )),
                    }
                }
            }
            Err(error) => problems.push(Problem::new(corpus_tree::WAITING, error.to_string())),
        }
        (Waiting(rows), problems)
    }

    /// Each owner whose committed row differs from the count computed:
    /// a missing row, an extra row, a zero row or another number.
    pub fn compare(&self, computed: &BTreeMap<Owner, usize>) -> Vec<Problem> {
        let owners: BTreeSet<Owner> = self.0.keys().chain(computed.keys()).copied().collect();
        owners
            .into_iter()
            .filter_map(|owner| {
                let committed = self.0.get(&owner).copied();
                let counted = computed.get(&owner).map(|&count| count as i64);
                let what = match (committed, counted) {
                    (Some(0), _) => {
                        "a zero row; write only owners with waiting entries".to_string()
                    }
                    (Some(a), Some(b)) if a == b => return None,
                    (Some(a), Some(b)) => format!("committed {a}, computed {b}"),
                    (Some(a), None) => format!("committed {a}, computed 0: delete the row"),
                    (None, Some(b)) => format!("no row, computed {b}"),
                    (None, None) => return None,
                };
                Some(Problem::new(
                    corpus_tree::WAITING,
                    format!("owner {owner}: {what}"),
                ))
            })
            .collect()
    }
}

/// The canonical text of `waiting.toml` for these counts.
pub fn render_waiting(counts: &BTreeMap<Owner, usize>) -> String {
    counts
        .iter()
        .map(|(owner, count)| format!("{} = {count}\n", owner.0))
        .collect()
}

/// `disputed.toml`: the entries a leaf believes wrong, each with the
/// escalation that asks for a ruling. An empty file is no dispute.
pub struct Disputed(Vec<DisputedEntry>);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DisputedFile {
    #[serde(default)]
    disputed: Vec<DisputedEntry>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DisputedEntry {
    entry: EntryId,
    plan: Plan,
    path: String,
    catalogue_answer: String,
    believed_answer: String,
    rests_on: String,
    escalation: String,
}

impl DisputedEntry {
    fn blank_fields(&self) -> Vec<&'static str> {
        [
            ("path", &self.path),
            ("catalogue_answer", &self.catalogue_answer),
            ("believed_answer", &self.believed_answer),
            ("rests_on", &self.rests_on),
            ("escalation", &self.escalation),
        ]
        .into_iter()
        .filter(|(_, text)| text.trim().is_empty())
        .map(|(key, _)| key)
        .collect()
    }
}

impl Disputed {
    pub fn parse(text: &str) -> (Disputed, Vec<Problem>) {
        match toml::from_str::<DisputedFile>(text) {
            Ok(file) => {
                let problems = file
                    .disputed
                    .iter()
                    .filter(|row| !row.blank_fields().is_empty())
                    .map(|row| {
                        Problem::new(
                            corpus_tree::DISPUTED,
                            format!(
                                "the row for `{}` has blank `{}`",
                                row.entry,
                                row.blank_fields().join("`, `")
                            ),
                        )
                    })
                    .collect();
                (Disputed(file.disputed), problems)
            }
            Err(error) => (
                Disputed(Vec::new()),
                vec![Problem::new(corpus_tree::DISPUTED, error.to_string())],
            ),
        }
    }

    pub fn lists(&self, id: &EntryId) -> bool {
        self.0.iter().any(|row| row.entry == *id)
    }

    /// Each entry `plan` disputes, with the escalation that asks for its
    /// ruling.
    pub fn rows_of(&self, plan: Plan) -> impl Iterator<Item = (&EntryId, &str)> {
        self.0
            .iter()
            .filter(move |row| row.plan == plan)
            .map(|row| (&row.entry, row.escalation.as_str()))
    }

    /// A problem for each row whose entry is not one of `ids`.
    pub fn unknown_entries(&self, ids: &BTreeSet<EntryId>) -> Vec<Problem> {
        self.0
            .iter()
            .filter(|row| !ids.contains(&row.entry))
            .map(|row| {
                Problem::new(
                    corpus_tree::DISPUTED,
                    format!("`{}` names no entry of the corpus", row.entry),
                )
            })
            .collect()
    }
}

/// The words of `needs` that are not built, by owner.
pub fn unbuilt_by_owner<'n>(
    needs: impl IntoIterator<Item = &'n Need>,
    built: &Built,
) -> BTreeMap<Owner, Vec<Need>> {
    let mut unbuilt: BTreeMap<Owner, Vec<Need>> = BTreeMap::new();
    for &need in needs.into_iter().filter(|&&need| !built.contains(need)) {
        unbuilt.entry(need.owner()).or_default().push(need);
    }
    unbuilt
}

/// The entries a scenario over the whole corpus compiles, ready or not:
/// every entry `disputed` does not list. A disputed entry runs in no run,
/// and its source is one a leaf believes the catalogue wrong about, so it
/// is no whole-corpus scenario's subject either (C1, C2, C3 and C6).
pub fn scenario_entries(entries: Vec<LoadedEntry>, disputed: &Disputed) -> Vec<LoadedEntry> {
    entries
        .into_iter()
        .filter(|entry| !disputed.lists(&entry.id))
        .collect()
}

/// The corpus's entries that `disputed.toml` does not list, and every
/// problem met loading the corpus and that file.
pub fn undisputed_corpus() -> (Vec<LoadedEntry>, Vec<Problem>) {
    let root = corpus_tree::corpus_root();
    let mut problems = Vec::new();
    let (disputed, found) = Disputed::parse(&corpus_tree::bookkeeping_text(
        &root,
        corpus_tree::DISPUTED,
        &mut problems,
    ));
    problems.extend(found);
    let (entries, found) = corpus_tree::load_corpus(&root);
    problems.extend(found);
    (scenario_entries(entries, &disputed), problems)
}

/// The waiting entries per owner: an entry counts once under every owner
/// of a word it needs that is not built, whether or not it is disputed, so
/// the counts depend on needs and built words alone. That is the two-run
/// rule's count (docs/prds/solve-on-the-core.md section 12.5): an entry
/// whose reference run is ready has only search words unbuilt, so it is
/// counted under their owners alone.
pub fn waiting_counts(entries: &[LoadedEntry], built: &Built) -> BTreeMap<Owner, usize> {
    let mut counts = BTreeMap::new();
    for entry in entries {
        for owner in unbuilt_by_owner(&entry.record.needs, built).into_keys() {
            *counts.entry(owner).or_insert(0) += 1;
        }
    }
    counts
}

#[test]
fn a_whole_corpus_scenario_leaves_out_a_disputed_entry_and_keeps_the_rest() {
    let expectations = r#"tests = "t"
rule = "r"
provenance = "p"
needs = ["instance"]
answer_basis = "stated"

[[expect]]
compile = "ok"
"#;
    let source = "structure def Asm { param t : Length = 3mm }\n";
    let entries = vec![
        crate::seeded::seeded("refused-source", expectations, source),
        crate::seeded::seeded("accepted-source", expectations, source),
    ];
    let (disputed, problems) = Disputed::parse(
        r#"[[disputed]]
entry = "other/refused-source"
plan = "solve-on-the-core"
path = "(source)"
catalogue_answer = "compiles"
believed_answer = "refused"
rests_on = "the catalogue's Parse line"
escalation = "esc-11834-1"
"#,
    );
    assert!(
        problems.is_empty(),
        "disputed.toml text parses: {problems:?}"
    );
    let kept: Vec<String> = scenario_entries(entries, &disputed)
        .iter()
        .map(|entry| entry.id.to_string())
        .collect();
    assert_eq!(kept, ["other/accepted-source"]);
}

#[test]
fn a_disputed_row_names_one_of_the_plans_sharing_the_corpus() {
    let row = |plan_line: &str| {
        format!(
            "[[disputed]]\n\
             entry = \"other/seeded-dispute\"\n\
             {plan_line}\
             path = \"x\"\n\
             catalogue_answer = \"1\"\n\
             believed_answer = \"2\"\n\
             rests_on = \"a reading of section 6\"\n\
             escalation = \"esc-1-1\"\n"
        )
    };
    let problems_of = |plan_line: &str| -> Vec<String> {
        let (_, problems) = Disputed::parse(&row(plan_line));
        problems.iter().map(ToString::to_string).collect()
    };

    for plan in ["solve-on-the-core", "instances-on-the-core"] {
        let problems = problems_of(&format!("plan = \"{plan}\"\n"));
        assert!(
            problems.is_empty(),
            "a row naming `{plan}` parses, got:\n{}",
            problems.join("\n")
        );
    }

    let missing = problems_of("");
    assert!(
        missing.iter().any(|problem| problem.contains("`plan`")),
        "a row naming no plan is refused naming the field `plan`, got:\n{}",
        missing.join("\n")
    );

    let unknown = problems_of("plan = \"geometry\"\n");
    assert!(
        unknown.iter().any(|problem| problem.contains("geometry")
            && problem.contains("instances-on-the-core")
            && problem.contains("solve-on-the-core")),
        "a row naming another plan is refused naming it and both accepted plans, got:\n{}",
        unknown.join("\n")
    );
}
