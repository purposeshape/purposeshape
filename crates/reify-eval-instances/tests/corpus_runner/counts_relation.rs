//! The signal of leaf γ₁ (#11836; docs/prds/solve-on-the-core.md 5.3 and
//! 12.2): the relation an instance's `problem` carries, read by path over
//! the corpus. Every entry `scenario_corpus` keeps whose needs list
//! `counts` is compiled and loaded on a host with no solve kinds, and the
//! `problem` of each declared root and of each instance below it that the
//! host can open is read. Each is answered: a refusal is a fault.
//! Every `counts` and `ties` row of those entries is then met by the
//! problems read.
//!
//! Beside that, the catalogue's models are checked, each with the sentence
//! it rests on: the sub form and the value form, an inline constructor and
//! a wrapped one, a `let` and its expression, and an objective's three
//! spellings list the same relation; a member of a child the unknown
//! cannot reach does not count; a function value is reached whole; a
//! connector's `auto` counts for the connector's own constraint; and a
//! placement's `auto(free)` is carried. So are the claims of leaf ψ₄
//! (#12087): an `auto` a container writes by path is counted through the
//! problems on its path, marked where a hop's guard reads another unknown
//! of its group, and an inner writer whose claim an outer one replaced
//! lists none.
//!
//! No row runs these when the leaf lands: every entry needing `counts`
//! also needs a word of a leaf to come (the reference or a search), so
//! this test is the leaf's signal.

use std::collections::{HashSet, VecDeque};

use reify_core::{DefinitionName, InstancePath, PathElement, PathStep};
use reify_eval_instances::affect::{Input, ProblemRelation, Reached};
use reify_eval_instances::{
    ChildInstancesAnswer, Host, HostAnswer, Loaded, MemberKinds, ProblemAnswer, Settings,
};
use reify_eval_source::DefinitionList;
use reify_ir::Value;

use crate::answer_check::listed_unknowns;
use crate::compile_step::{compiled, entry_file};
use crate::corpus_tree::{self, LoadedEntry};
use crate::decision_form::{DecisionWord, ValuePart};
use crate::declared_roots::declared_roots;
use crate::evaluate_step::{Answers, demanded, path_rows};
use crate::expectation::Form;
use crate::expected_value;
use crate::needs::Need;
use crate::relation_check::{counts_mismatch, ties_mismatch};
use crate::relation_forms::Counts;
use crate::scenario_builders::{self, in_entry, path};
use crate::scenario_corpus::scenario_corpus;

/// How many levels below a root the sweep reads problems: a recursive
/// definition's instances go on.
const DEPTH: usize = 4;

/// How many problems the sweep reads in one entry.
const MOST: usize = 64;

/// How many elements of a counted collection the sweep opens.
const ELEMENTS: i64 = 2;

/// What reading one entry's problems gave: each path asked, by path (every
/// problem the sweep read, then each path the rows demand), and each way a
/// problem was neither answered nor refused as section 8 allows.
struct Read {
    answers: Answers,
    faults: Vec<String>,
}

impl Read {
    fn fault(what: String) -> Read {
        Read {
            answers: Answers::new(),
            faults: vec![what],
        }
    }
}

fn problem_at(instance: &InstancePath) -> InstancePath {
    instance
        .then(PathStep::Problem)
        .unwrap_or_else(|error| panic!("`{instance}` has a problem: {error}"))
}

fn joined(instance: &InstancePath, steps: &[PathStep]) -> InstancePath {
    InstancePath::from_steps(
        instance.root().clone(),
        instance.steps().iter().chain(steps).cloned().collect(),
    )
    .unwrap_or_else(|error| panic!("a step below `{instance}` is a path: {error}"))
}

fn root_path(root: &DefinitionName) -> InstancePath {
    InstancePath::from_steps(root.clone(), Vec::new())
        .unwrap_or_else(|error| panic!("`{root:?}` is a root's path: {error}"))
}

const CLAIM_BY_PATH: &str = "solve-claims/claim-by-path-lets-a-container-decide-at-any-depth";
const GUARDED_SUB: &str = "solve-claims/claim-through-a-guarded-sub";
const OUTERMOST_HOLDS_ROOT: &str =
    "solve-claims/two-definitions-write-one-parameter-the-outermost-holds-root";

/// A host with no solve kinds, `definitions` loaded on it with `roots`: the
/// one place this file decides how it builds a host.
fn loaded_host(definitions: &DefinitionList, roots: &[DefinitionName]) -> (Host, Loaded) {
    let mut host = Host::debugging();
    let loaded = host.load(
        definitions,
        &MemberKinds::built(),
        roots,
        &Settings::default(),
    );
    (host, loaded)
}

/// The problems of each of `roots` and of each instance below one that the
/// host can open, then each of `demanded` not yet read, `definitions` (an
/// entry's) loaded on a host with no solve kinds. `demanded` holds every path the
/// runner's rule demands of the entry's rows (a row's own path, a `same_as`
/// path, the problems a relation row reads), not only problems; only the
/// problems the sweep reads are judged.
fn read_problems(
    definitions: &DefinitionList,
    roots: &[DefinitionName],
    demanded: &[InstancePath],
) -> Read {
    let (mut host, loaded) = loaded_host(definitions, roots);
    let mut read = Read {
        answers: Answers::new(),
        faults: Vec::new(),
    };
    let mut queue: VecDeque<(InstancePath, usize)> =
        roots.iter().map(|root| (root_path(root), 0)).collect();
    let mut seen = HashSet::new();
    while let Some((instance, depth)) = queue.pop_front() {
        if !seen.insert(instance.clone()) || read.answers.len() >= MOST {
            continue;
        }
        let problem = problem_at(&instance);
        let asked = host.answer(&loaded, &problem);
        match &asked {
            Ok(HostAnswer::Problem(answer)) if depth < DEPTH => {
                for below in instances_below(&mut host, &loaded, &instance, answer) {
                    if matches!(host.answer(&loaded, &below), Ok(HostAnswer::Present)) {
                        queue.push_back((below, depth + 1));
                    }
                }
            }
            Ok(HostAnswer::Problem(_)) => {}
            Ok(other) => read.faults.push(format!("`{problem}` answered {other:?}")),
            Err(error) => read
                .faults
                .push(format!("`{problem}` cannot be asked: {error}")),
        }
        read.answers.insert(problem, asked);
    }
    for problem in demanded {
        if !read.answers.contains_key(problem) {
            read.answers
                .insert(problem.clone(), host.answer(&loaded, problem));
        }
    }
    read
}

/// The instances one level below `instance` that its problem `answer`
/// names: each child it lists (a sub, a keyed entry, a counted
/// collection's first elements, a connector), and each made instance its
/// relation reaches.
fn instances_below(
    host: &mut Host,
    loaded: &Loaded,
    instance: &InstancePath,
    answer: &ProblemAnswer,
) -> Vec<InstancePath> {
    let mut below = Vec::new();
    for child in &answer.children {
        let element = |element: PathElement| -> Vec<PathStep> {
            child
                .at
                .iter()
                .cloned()
                .chain([PathStep::Element(element)])
                .collect()
        };
        match &child.instances {
            ChildInstancesAnswer::One { .. } => below.push(joined(instance, &child.at)),
            ChildInstancesAnswer::Keyed(entries) => {
                for entry in entries {
                    below.push(joined(
                        instance,
                        &element(PathElement::Key(entry.key.clone())),
                    ));
                }
            }
            ChildInstancesAnswer::Counted { count } => {
                if let Ok(HostAnswer::Value(Value::Int(count))) =
                    host.answer(loaded, &joined(instance, count))
                {
                    for index in 0..count.clamp(0, ELEMENTS) {
                        let index = u64::try_from(index).expect("a clamped count is not negative");
                        below.push(joined(instance, &element(PathElement::Index(index))));
                    }
                }
            }
        }
    }
    let relation = &answer.relation;
    let reaches = relation
        .unknowns
        .iter()
        .map(|unknown| &unknown.reach)
        .chain(relation.inputs.iter().map(|input| &input.reach));
    for reach in reaches {
        for reached in &reach.below {
            if !reached
                .steps
                .iter()
                .any(|step| matches!(step, PathStep::Made(_)))
            {
                continue;
            }
            let made = joined(instance, &reached.steps);
            if !below.contains(&made) {
                below.push(made);
            }
        }
    }
    below
}

/// The problems of `entry`'s declared roots and of what is below them, its
/// entry file as written. An entry whose rows name no path (one pinning a
/// compile error) declares no root, and reads none.
fn read_entry(entry: &LoadedEntry) -> Read {
    let Some(file) = entry_file(entry) else {
        return Read::fault("has no one entry file to compile".to_string());
    };
    let output = match compiled(entry, file, &file.text) {
        Ok(output) => output,
        Err(problem) => return Read::fault(problem.to_string()),
    };
    let paths: Vec<&InstancePath> = entry
        .record
        .expect
        .iter()
        .filter(|row| row.after_edit.is_none())
        .filter_map(|row| row.path.as_ref())
        .collect();
    let roots = declared_roots(entry, &output.definitions, &paths);
    read_problems(&output.definitions, &roots, &demanded(&path_rows(entry).0))
}

/// How the `counts` and `ties` rows of `entry`'s source as written miss
/// the problems `read`.
fn relation_rows_missed(entry: &LoadedEntry, read: &Read) -> Vec<String> {
    entry
        .record
        .expect
        .iter()
        .filter(|row| row.after_edit.is_none())
        .filter_map(|row| {
            let at = row.path.as_ref()?;
            let missed = match &row.form {
                Form::Counts(counts) => counts_mismatch(at, counts, &read.answers),
                Form::Ties(ties) => ties_mismatch(at, ties, &read.answers),
                _ => None,
            }?;
            Some(format!("`{at}`: {missed}"))
        })
        .collect()
}

/// The catalogue's named-function model. `scenario_corpus` leaves it out:
/// it is disputed under esc-11840-1 over its verdict row's path alone (the
/// plate `mk(u)` makes is `AsmN.d/made[0,0]`, PRD 5.3), while its source and
/// its `AsmN.u` row, which the catalogue's models read, stand.
const NAMED_FUNCTION: &str = "solve-counts/instance-made-behind-named-function";

/// `entries` and the named-function model's entry, loaded from the whole
/// corpus, for the catalogue's models.
fn with_named_function(entries: &[LoadedEntry]) -> Vec<LoadedEntry> {
    let (all, problems) = corpus_tree::load_corpus(&corpus_tree::corpus_root());
    assert!(problems.is_empty(), "the corpus loads: {problems:#?}");
    let named = all
        .into_iter()
        .find(|entry| entry.id.to_string() == NAMED_FUNCTION)
        .unwrap_or_else(|| panic!("the corpus has the entry `{NAMED_FUNCTION}`"));
    entries.iter().cloned().chain([named]).collect()
}

/// The entry `id` of `entries`.
fn entry<'e>(entries: &'e [LoadedEntry], id: &str) -> &'e LoadedEntry {
    entries
        .iter()
        .find(|entry| entry.id.to_string() == id)
        .unwrap_or_else(|| panic!("the corpus has the entry `{id}`"))
}

/// The answers to each of `asked`, `definitions` loaded with the one root
/// `root` on a host with no solve kinds.
fn answers_to(
    definitions: &DefinitionList,
    root: &DefinitionName,
    asked: impl IntoIterator<Item = InstancePath>,
) -> Answers {
    let (mut host, loaded) = loaded_host(definitions, std::slice::from_ref(root));
    asked
        .into_iter()
        .map(|problem| {
            let answer = host.answer(&loaded, &problem);
            (problem, answer)
        })
        .collect()
}

/// The answer to `root`'s problem alone, `definitions` loaded with that one
/// root on a host with no solve kinds.
fn root_answers(definitions: &DefinitionList, root: &str) -> Answers {
    answers_to(
        definitions,
        &in_entry(root),
        [path(&format!("{root}/problem"))],
    )
}

/// `entry`'s entry file as written, compiled.
fn entry_definitions(entry: &LoadedEntry) -> DefinitionList {
    let file = entry_file(entry).unwrap_or_else(|| panic!("{} has one entry file", entry.id));
    compiled(entry, file, &file.text)
        .unwrap_or_else(|problem| panic!("{problem}"))
        .definitions
}

/// The relation `root`'s problem carries in `answers`.
fn relation_in(answers: &Answers, root: &str) -> Result<ProblemRelation, String> {
    let problem = path(&format!("{root}/problem"));
    match answers.get(&problem) {
        Some(Ok(HostAnswer::Problem(answer))) => Ok(answer.relation.clone()),
        other => Err(format!("`{problem}` answered {other:?}")),
    }
}

/// The relation of the root `root` of the entry `id`.
fn root_relation(entries: &[LoadedEntry], id: &str, root: &str) -> Result<ProblemRelation, String> {
    relation_in(
        &root_answers(&entry_definitions(entry(entries, id)), root),
        root,
    )
}

/// `steps` with each made site left out, so a sub `.d` and a value's made
/// instance `.d/made[c]` read alike.
fn unmade(steps: &[PathStep]) -> Vec<PathStep> {
    steps
        .iter()
        .filter(|step| !matches!(step, PathStep::Made(_)))
        .cloned()
        .collect()
}

/// What a relation says, each made site left out: for each unknown, the
/// constraints that count for it, each instance below it reaches and how,
/// and whether an objective reads it directly; each term of every
/// objective, by the unknowns that can affect it; and the groups with
/// their marks.
#[derive(Debug, PartialEq)]
struct Shape {
    unknowns: Vec<UnknownShape>,
    terms: Vec<Vec<Steps>>,
    groups: Vec<GroupShape>,
}

/// A place below the problem's instance, by its typed steps.
type Steps = Vec<PathStep>;

#[derive(Debug, PartialEq)]
struct UnknownShape {
    unknown: Steps,
    counts: Vec<Steps>,
    below: Vec<(Steps, Option<Vec<Input>>)>,
    read_directly: bool,
}

#[derive(Debug, PartialEq)]
struct GroupShape {
    unknowns: Vec<Steps>,
    marked: Vec<Steps>,
}

fn shape(relation: &ProblemRelation) -> Shape {
    let unknowns = relation
        .unknowns
        .iter()
        .map(|listed| UnknownShape {
            unknown: unmade(&listed.unknown.typed()),
            counts: listed
                .reach
                .constraints
                .iter()
                .map(|constraint| unmade(&constraint.typed()))
                .collect(),
            below: listed
                .reach
                .below
                .iter()
                .map(|below| {
                    let inputs = match &below.reached {
                        Reached::Whole => None,
                        Reached::Inputs(inputs) => Some(inputs.clone()),
                    };
                    (unmade(&below.steps), inputs)
                })
                .collect(),
            read_directly: relation
                .objectives
                .iter()
                .any(|objective| objective.reads_directly.unknowns.contains(&listed.unknown)),
        })
        .collect();
    let terms = relation
        .objectives
        .iter()
        .flat_map(|objective| &objective.terms)
        .map(|term| {
            term.affected_by
                .unknowns
                .iter()
                .map(|unknown| unmade(&unknown.typed()))
                .collect()
        })
        .collect();
    let groups = relation
        .groups
        .iter()
        .map(|group| {
            let named = |unknowns: &[reify_eval_instances::UnknownName]| -> Vec<Steps> {
                unknowns
                    .iter()
                    .map(|unknown| unmade(&unknown.typed()))
                    .collect()
            };
            GroupShape {
                unknowns: named(&group.unknowns),
                marked: named(&group.marked),
            }
        })
        .collect();
    Shape {
        unknowns,
        terms,
        groups,
    }
}

/// Where the relations of `a` and `b`, each an entry's id and a root of it,
/// differ but for a child's made site, with `rests_on`, the catalogue's
/// sentence.
fn alike(
    entries: &[LoadedEntry],
    a: (&str, &str),
    b: (&str, &str),
    rests_on: &str,
) -> Option<String> {
    let relation = |(id, root): (&str, &str)| {
        root_relation(entries, id, root).map(|relation| shape(&relation))
    };
    match (relation(a), relation(b)) {
        (Ok(left), Ok(right)) if left == right => None,
        (left, right) => Some(format!(
            "`{}` of {} and `{}` of {} list different relations ({rests_on}): {left:#?} against \
             {right:#?}",
            a.1, a.0, b.1, b.0
        )),
    }
}

fn paths(texts: &[&str]) -> Vec<InstancePath> {
    texts.iter().map(|text| path(text)).collect()
}

/// The answers to what the counts row `counts` at `at` reads when its
/// owner names every constraint it names one level below: the owner's
/// problem, which decides it, and the problem of each instance holding a
/// named constraint, which only finds that constraint. What the runner
/// demands of the row is asked as the sweep asks it (`demanded`), which also
/// asks `at`'s own path: harmless on a host with no solve kinds, and never
/// judged.
fn owner_answers(definitions: &DefinitionList, at: &InstancePath, counts: &Counts) -> Answers {
    answers_to(
        definitions,
        at.root(),
        demanded(&[(at, &Form::Counts(counts.clone()))]),
    )
}

/// How the relation of `at`'s owner, read from that owner's problem alone,
/// misses the counts row given by `constraints` and `not`.
fn counts_from_owner(
    definitions: &DefinitionList,
    at: &str,
    constraints: &[&str],
    not: &[&str],
) -> Option<String> {
    let at = path(at);
    let counts = Counts {
        constraints: paths(constraints),
        not: paths(not),
    };
    counts_mismatch(&at, &counts, &owner_answers(definitions, &at, &counts))
}

/// The groups of `root` of the objective-term entry, each as its
/// unknowns' member names.
fn frame_groups(entries: &[LoadedEntry], root: &str) -> Result<Vec<Vec<String>>, String> {
    let relation = root_relation(
        entries,
        "solve-objectives/objective-term-links-only-what-it-reads",
        root,
    )?;
    Ok(relation
        .groups
        .iter()
        .map(|group| {
            group
                .unknowns
                .iter()
                .map(|unknown| format!("{:?}", unknown.typed()))
                .collect()
        })
        .collect())
}

/// The catalogue's models, each checked beside the sentence it rests on.
fn the_catalogues_models(entries: &[LoadedEntry], all: &[LoadedEntry]) -> Vec<String> {
    let mut missed = Vec::new();

    // (a) Both forms of each pair list the same relation, but for the
    // child's own step.
    let sub_and_value = "unknowns/sub-and-value-alike-when-a-constraint-fails-whatever-the-unknown";
    missed.extend(alike(
        entries,
        (sub_and_value, "AsmS"),
        (sub_and_value, "AsmV"),
        "a part whose constraint fails whatever the unknown is leaves the unknown its value, \
         with the fault reported, in the sub form and the value form alike",
    ));
    missed.extend(alike(
        entries,
        (NAMED_FUNCTION, "AsmN"),
        (sub_and_value, "AsmV"),
        "the pass behind \"counts\" reads through a named user function that makes the \
         instance, so the value form made by a call answers as the constructor form does",
    ));
    let inline_or_wrapped = "made-instances/inline-or-wrapped-constructor-same-answer";
    missed.extend(alike(
        entries,
        (inline_or_wrapped, "AsmA"),
        (inline_or_wrapped, "AsmB"),
        "a constructor call written inline and the same call wrapped in a function give the \
         same answer, because the made instance's constraints are inside the caller either way",
    ));
    let through_let = "solve-answers/gap-cause-followed-through-let";
    for (with_let, inline) in [("BracketLet", "BracketInline"), ("LetForm", "InlineForm")] {
        missed.extend(alike(
            entries,
            (through_let, with_let),
            (through_let, inline),
            "a constraint written through a `let` and the same constraint written inline are \
             judged alike",
        ));
    }
    let terms = "solve-objectives/objective-term-links-only-what-it-reads";
    for other in ["FrameLet", "FrameTwo"] {
        missed.extend(alike(
            entries,
            (terms, "Frame"),
            (terms, other),
            "naming the sum with a `let`, or writing two `minimize` lines, gives the same",
        ));
    }

    // (b) What counts. owner-constraint-reads-child-member-the-unknown-
    // cannot-affect: "the relation \"can affect\" is precise to a member of
    // a child: an owner's constraint that reads a member of the child the
    // unknown cannot reach does not count for the unknown, beside one that
    // reads a member it can reach, in the sub form and the value form
    // alike." Each row is decided from its owner's problem alone, which
    // names the made plate's own `w >= 2mm`, `AsmV.d/made[0]/constraint[0]`,
    // one level below, as it names the sub's; the plate's own problem is
    // asked only to find the constraint the row names.
    let member = entry(
        entries,
        "solve-counts/owner-constraint-reads-child-member-the-unknown-cannot-affect",
    );
    let definitions = entry_definitions(member);
    for row in member.record.expect.iter() {
        let (Some(at), Form::Counts(counts)) = (&row.path, &row.form) else {
            continue;
        };
        if let Some(why) = counts_mismatch(at, counts, &owner_answers(&definitions, at, counts)) {
            missed.push(format!("`{at}`, from its owner's problem alone: {why}"));
        }
    }
    // The plate's own `w >= 2mm` does not count for `u` in either form:
    // "Under a relation precise only to a whole instance: ... it would turn
    // every candidate down", which is what the entry exists to catch.
    missed.extend(counts_from_owner(
        &definitions,
        "AsmS.u",
        &[],
        &["AsmS.d/constraint[0]"],
    ));
    missed.extend(counts_from_owner(
        &definitions,
        "AsmV.u",
        &[],
        &["AsmV.d/made[0]/constraint[0]"],
    ));
    // owner-fault-independent-of-unknown-does-not-count: "a constraint
    // written in the owner that fails whatever the unknown is does not count
    // for it."
    missed.extend(counts_from_owner(
        &entry_definitions(entry(
            entries,
            "solve-counts/owner-fault-independent-of-unknown-does-not-count",
        )),
        "Asm.x",
        &["Asm/constraint[1]"],
        &["Asm/constraint[0]"],
    ));
    // instance-made-through-function-value-taken-whole, disputed under
    // esc-11834-1 (its source does not compile), on its nearest form
    // written inline, a built-in applying a lambda: "where the source
    // cannot tell what an instance is given (it is made through a function
    // value), every constraint inside it counts, so a fault the unknown
    // cannot affect takes the unknown's value away." The plate's
    // `w >= 2mm`, which does not count in the constructor form above,
    // counts here.
    let function_value = scenario_builders::compiled(
        "structure def Plate { param t : Length   param w : Length = 1mm   constraint w >= \
         2mm }\n\
         structure def AsmF { let u : Length = auto   constraint u == 20mm   let f = |i : Int| \
         Plate(t: u + i * 1mm)   let ps = generate(2, f) }\n",
    );
    missed.extend(counts_from_owner(
        &function_value,
        "AsmF.u",
        &["AsmF/constraint[0]", "AsmF.f/made[0]/constraint[0]"],
        &[],
    ));
    // objective-term-links-only-what-it-reads: "a term of an objective that
    // is a sum ties only the unknowns that can affect it ...; an objective
    // that is not a sum ties every unknown it reads."
    for root in ["Frame", "FrameScaled"] {
        match frame_groups(entries, root) {
            Ok(groups) if groups.len() == 2 && groups.iter().all(|group| group.len() == 1) => {}
            found => missed.push(format!(
                "`{root}` puts `rail` and `post` in two groups, a term each: {found:?}"
            )),
        }
    }
    match frame_groups(entries, "FrameProd") {
        Ok(groups) if groups.len() == 1 && groups[0].len() == 2 => {}
        found => missed.push(format!(
            "`FrameProd` puts `rail` and `post` in one group, its one term: {found:?}"
        )),
    }

    // (c) The connector: "an `auto` written as a connector's argument is
    // the declarer's unknown, and the connector's own `==` constraint,
    // inside the declarer, decides it."
    missed.extend(counts_from_owner(
        &entry_definitions(entry(
            entries,
            "solve-sources/auto-reach-conn-free-connect-param",
        )),
        "E/auto[connect[0].gain]",
        &["E/connect[0]/constraint[0]"],
        &[],
    ));

    // (d) The placement mark: "`auto(free)` written as a placement is not
    // refused: only the value form is a compile error, and the placement
    // compiles."
    let placement = entry(
        all,
        "solve-default/free-auto-type-argument-and-placement-forms-placement",
    );
    match root_answers(&entry_definitions(placement), "Holder").get(&path("Holder/problem")) {
        Some(Ok(HostAnswer::Problem(problem))) => {
            let placed: Vec<_> = problem
                .unknowns
                .iter()
                .filter_map(|unknown| unknown.placement.as_ref())
                .collect();
            if !matches!(placed.as_slice(), [form] if form.free && form.parameters.is_empty()) {
                missed.push(format!(
                    "`Holder` lists its `pin` placement written `auto(free)`: {placed:?}"
                ));
            }
        }
        other => missed.push(format!("`Holder/problem` answered {other:?}")),
    }

    // (e) The row the catalogue leaves to this leaf: "leaf γ₁ (#11836)
    // settles by building whether the pass reads through the named
    // function, and pins the row." It reads through `mk`, so `AsmN.u` is a
    // decided 20 mm, as `AsmV`'s.
    let named = entry(entries, NAMED_FUNCTION);
    let twenty = expected_value::parse("20 mm").expect("20 mm is a value");
    let pinned = named.record.expect.iter().any(|row| {
        row.after_edit.is_none()
            && row.path.as_ref() == Some(&path("AsmN.u"))
            && matches!(&row.form, Form::Decision(decision)
                if decision.words == [DecisionWord::Decided]
                    && decision.value == Some(ValuePart::Value(twenty.clone())))
    });
    if !pinned {
        missed.push(
            "solve-counts/instance-made-behind-named-function: `AsmN.u` is pinned a decided \
             20 mm"
                .to_string(),
        );
    }
    missed
}

/// The claims of leaf ψ₄ (#12087), each checked beside the sentence it
/// rests on: an `auto` a container writes by path is the container's
/// unknown, followed one level at a time through the problems on its path.
fn the_claims(entries: &[LoadedEntry]) -> Vec<String> {
    let mut missed = Vec::new();

    // claim-by-path-lets-a-container-decide-at-any-depth: "The unknown is
    // then the container's, so its constraints count": `Leaf`'s two
    // bounds, two levels below `Top`, count for `Top`'s claim, read through
    // the problems of `Top`, `Top.m` and `Top.m.leaf`.
    missed.extend(counts_from_owner(
        &entry_definitions(entry(entries, CLAIM_BY_PATH)),
        "Top/auto[m.leaf.t]",
        &["Top.m.leaf/constraint[0]", "Top.m.leaf/constraint[1]"],
        &[],
    ));

    // claim-through-a-guarded-sub, `TopG3`: "`u` can affect the guard of
    // `m.leaf` through the argument `wide`; the constraint ties `u` to the
    // claimed unknown; one group, one unknown of which controls another's
    // presence." The claim is marked, its hop's guard read by `u`.
    let claim = path("TopG3/auto[m.leaf.t]").steps().to_vec();
    let u = path("TopG3.u").steps().to_vec();
    match root_relation(entries, GUARDED_SUB, "TopG3") {
        Ok(relation) => {
            let held = relation.groups.iter().any(|group| {
                let typed = |unknowns: &[reify_eval_instances::UnknownName]| -> Vec<Steps> {
                    unknowns.iter().map(|unknown| unknown.typed()).collect()
                };
                let unknowns = typed(&group.unknowns);
                unknowns.contains(&claim)
                    && unknowns.contains(&u)
                    && typed(&group.marked) == [claim.clone()]
            });
            if !held {
                missed.push(format!(
                    "`TopG3` holds its claim and `u` in one group, the claim marked: {:#?}",
                    relation.groups
                ));
            }
        }
        Err(why) => missed.push(why),
    }

    // two-definitions-write-one-parameter-the-outermost-holds-root: "the
    // unknown is `Root`'s"; `Root.top`'s problem lists no unknown for
    // `m.leaf.t`: `TopD`'s own claim is replaced, so it decides nothing in
    // that instance.
    let outermost = entry_definitions(entry(entries, OUTERMOST_HOLDS_ROOT));
    let listings = [
        (path("Root"), vec![path("Root/auto[top.m.leaf.t]")]),
        (path("Root.top"), Vec::new()),
    ];
    let answers = answers_to(
        &outermost,
        &in_entry("Root"),
        listings.iter().map(|(instance, _)| problem_at(instance)),
    );
    for (instance, expected) in &listings {
        let problem = problem_at(instance);
        match answers.get(&problem) {
            Some(Ok(HostAnswer::Problem(answer)))
                if listed_unknowns(instance, answer) == *expected => {}
            other => missed.push(format!(
                "`{problem}` lists {expected:?}: it answered {other:?}"
            )),
        }
    }
    missed
}

#[test]
fn counts_relation_of_the_corpus() {
    let (all, problems) = scenario_corpus();
    assert!(problems.is_empty(), "the corpus loads: {problems:#?}");
    let entries: Vec<LoadedEntry> = all
        .iter()
        .filter(|entry| entry.record.needs.contains(&Need::Counts))
        .cloned()
        .collect();
    assert!(!entries.is_empty(), "some entry needs `counts`");
    let mut missed = Vec::new();
    for entry in &entries {
        let read = read_entry(entry);
        missed.extend(
            read.faults
                .iter()
                .chain(&relation_rows_missed(entry, &read))
                .map(|what| format!("{}: {what}", entry.id)),
        );
    }
    missed.extend(the_catalogues_models(&with_named_function(&entries), &all));
    missed.extend(the_claims(&entries));
    assert!(
        missed.is_empty(),
        "{} problems:\n{}",
        missed.len(),
        missed.join("\n")
    );
}
