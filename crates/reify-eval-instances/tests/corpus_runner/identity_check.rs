//! Whether an `identical_to` or `not_identical_to` row is met
//! (docs/prds/solve-on-the-core.md section 5.1, scenario P1; shared rule 9:
//! the leaf that builds an answer writes its comparison; leaf ψ₃ #12085).
//! Whether two paths are one instance is no answer at either path: it is
//! whether the core made one instance node for both, so the row is
//! compared by the instance bodies the core runs, not by one answer.
//!
//! Each row is compared on a fresh host of its own: the row's path's
//! summary is asked, then the presence of the named path, `other`, from
//! the instance that declares it, which runs every instance body above
//! `other` but not `other`'s own. Then `other`'s summary is asked, and the
//! instance bodies it runs, `other`'s own and those below it, are counted
//! (`Host::body_runs`). None ran means `other` is the node the first ask
//! made, so the two are identical; any ran means `other` is a node of its
//! own. Counting from before the declarer's presence would count the
//! bodies of `other`'s ancestors too, which can differ from the row path's
//! while `other` itself is the same node.
//!
//! A path the host refuses, and a path whose summary answers anything but
//! a summary (a path naming no instance answers `Absent`), is a miss naming
//! what was answered: no body running for it is no identity.

use reify_core::{InstancePath, PathStep};
use reify_eval_instances::{DemandError, Host, HostAnswer, Loaded};

/// The instance kind, whose body runs once per instance node the core
/// makes: two paths it shares are one node, and run it once.
pub const INSTANCE: &str = "instances.instance";

/// What asking an identity row's named path cost: the instance bodies its
/// summary ran, its own and those below it; or why the two paths could not
/// be compared.
pub type IdentityRuns = Result<u64, String>;

/// On `host`, freshly loaded with `loaded`: `path`'s summary is asked, then
/// the presence of `other` from its declarer, and the instance bodies
/// asking `other`'s summary then runs are counted. A refusal, or a summary
/// not answered, is the error, naming its path.
pub fn instance_runs_of(
    host: &mut Host,
    loaded: &Loaded,
    path: &InstancePath,
    other: &InstancePath,
) -> IdentityRuns {
    summary(host, loaded, path)?;
    if let Some(declarer) = declarer(other) {
        host.answer(loaded, &declarer)
            .map_err(|refused| refusal(&declarer, &refused))?;
    }
    let before = host.body_runs();
    summary(host, loaded, other)?;
    Ok(host.body_runs().since(&before).of_kind(INSTANCE))
}

/// How `runs`, what asking `other` cost after `path` ([`instance_runs_of`]),
/// misses the row at `path` saying the two are one instance (`identical`)
/// or two; none where it meets it.
pub fn identity_mismatch(
    path: &InstancePath,
    other: &InstancePath,
    identical: bool,
    runs: &IdentityRuns,
) -> Option<String> {
    let ran = match runs {
        Ok(ran) => *ran,
        Err(why) => {
            return Some(format!(
                "whether `{other}` is one instance with `{path}` cannot be compared: {why}"
            ));
        }
    };
    match (identical, ran) {
        (true, 0) | (false, 1..) => None,
        (true, ran) => {
            let bodies = if ran == 1 { "body" } else { "bodies" };
            Some(format!(
                "expected `{other}` to be one instance with `{path}`, but its summary, asked after \
                 `{path}`'s, ran {ran} instance {bodies} of its own: it is no node `{path}`'s ask \
                 made"
            ))
        }
        (false, _) => Some(format!(
            "expected `{other}` to be an instance of its own beside `{path}`, but its summary, \
             asked after `{path}`'s, ran no instance body: it is the node `{path}`'s ask made"
        )),
    }
}

/// Asks `at`'s summary; the error where the host refuses it or answers
/// anything but a summary.
fn summary(host: &mut Host, loaded: &Loaded, at: &InstancePath) -> Result<(), String> {
    let asked = at
        .then(PathStep::Summary)
        .map_err(|error| format!("`{at}` has no summary to ask: {error}"))?;
    match host.answer(loaded, &asked) {
        Ok(HostAnswer::Summary(_)) => Ok(()),
        Ok(answered) => Err(format!(
            "`{asked}` answers {answered:?}, not a summary: `{at}` names no instance"
        )),
        Err(refused) => Err(refusal(&asked, &refused)),
    }
}

/// The path one step above `at`, from which `at`'s presence is asked; none
/// for a root.
fn declarer(at: &InstancePath) -> Option<InstancePath> {
    let (_, above) = at.steps().split_last()?;
    InstancePath::from_steps(at.root().clone(), above.to_vec()).ok()
}

/// The error of the host refusing `at`.
fn refusal(at: &InstancePath, refused: &DemandError) -> String {
    format!("the host refuses `{at}`: {refused:?}")
}

#[cfg(test)]
mod tests {
    use crate::evaluate_step::evaluate_problems;
    use crate::path_argument_scenarios::P1;
    use crate::row_placement::{BuiltGates, ReadyRun, runs_for};
    use crate::seeded::seeded;

    /// The problems an entry needing `instance` and `path-argument`, of
    /// `source` and holding `rows`, gives in its one run.
    fn problems_of(name: &str, rows: &str, source: &str) -> Vec<String> {
        let expectations = format!(
            "tests = \"seeded\"\nrule = \"seeded\"\nprovenance = \"scenario P1\"\nneeds = \
             [\"instance\", \"path-argument\"]\nanswer_basis = \"seeded\"\n\n{rows}"
        );
        let entry = seeded(name, &expectations, source);
        let runs = runs_for(&entry.record.needs, &entry.record.candidate_roots());
        assert_eq!(runs.len(), 1, "one run: {runs:?}");
        evaluate_problems(
            &entry,
            ReadyRun {
                run: runs[0],
                built_gates: BuiltGates::default(),
            },
        )
        .iter()
        .map(ToString::to_string)
        .collect()
    }

    /// The one problem an entry gives.
    fn sole_problem(name: &str, rows: &str, source: &str) -> String {
        let problems = problems_of(name, rows, source);
        assert_eq!(
            problems.len(),
            1,
            "`{name}` gives one problem: {problems:#?}"
        );
        problems.into_iter().next().unwrap_or_default()
    }

    /// `Root.a.h.m` and `Root.b.h.m` are given the same path argument by
    /// the same writer, so they are one node, and an `identical_to` row
    /// naming one from the other is met.
    #[test]
    fn an_identical_to_row_naming_the_node_it_shares_is_met() {
        let problems = problems_of(
            "seeded-identical-to-met",
            "[[expect]]\npath = \"Root.a.h.m\"\nidentical_to = \"Root.b.h.m\"\n",
            P1,
        );
        assert!(problems.is_empty(), "unexpected problems: {problems:#?}");
    }

    /// `Root.c.h.m` is given no path argument, so it is a node of its own;
    /// the miss names both paths and the instance bodies asking it ran.
    #[test]
    fn an_identical_to_row_naming_a_node_of_its_own_is_missed_naming_both_paths_and_the_runs() {
        let problem = sole_problem(
            "seeded-identical-to-missed",
            "[[expect]]\npath = \"Root.a.h.m\"\nidentical_to = \"Root.c.h.m\"\n",
            P1,
        );
        assert!(
            problem.contains("Root.a.h.m")
                && problem.contains("Root.c.h.m")
                && problem.contains("instance bod"),
            "the miss names both paths and the instance bodies counted: {problem}"
        );
    }

    /// A `not_identical_to` row is met where the two are nodes of their own,
    /// and missed, naming both paths, where they are one node.
    #[test]
    fn a_not_identical_to_row_is_met_and_missed_the_other_way_round() {
        let problems = problems_of(
            "seeded-not-identical-to-met",
            "[[expect]]\npath = \"Root.a.h.m\"\nnot_identical_to = \"Root.c.h.m\"\n",
            P1,
        );
        assert!(problems.is_empty(), "unexpected problems: {problems:#?}");

        let problem = sole_problem(
            "seeded-not-identical-to-missed",
            "[[expect]]\npath = \"Root.a.h.m\"\nnot_identical_to = \"Root.b.h.m\"\n",
            P1,
        );
        assert!(
            problem.contains("Root.a.h.m") && problem.contains("Root.b.h.m"),
            "the miss names both paths: {problem}"
        );
    }

    /// A path the host refuses (`/braces` alone names no node) is a miss
    /// naming the refusal, never an identity.
    #[test]
    fn a_path_the_host_refuses_is_a_miss_naming_the_refusal() {
        for (name, form) in [
            ("seeded-identical-to-refused", "identical_to"),
            ("seeded-not-identical-to-refused", "not_identical_to"),
        ] {
            let problem = sole_problem(
                name,
                &format!("[[expect]]\npath = \"Root.a.h.m\"\n{form} = \"Root.a.h/braces\"\n"),
                P1,
            );
            assert!(
                problem.contains("Root.a.h/braces") && problem.contains("NoNodeAt"),
                "the miss names the path refused and the refusal: {problem}"
            );
        }
    }

    /// A path that names no instance answers no summary, which is a miss
    /// naming what it answered: no body running for it is no identity.
    #[test]
    fn a_path_that_names_no_instance_is_a_miss_naming_its_answer() {
        for (name, form) in [
            ("seeded-identical-to-absent", "identical_to"),
            ("seeded-not-identical-to-absent", "not_identical_to"),
        ] {
            let problem = sole_problem(
                name,
                &format!("[[expect]]\npath = \"Root.a.h.m\"\n{form} = \"Root.z.m\"\n"),
                P1,
            );
            assert!(
                problem.contains("Root.z.m") && problem.contains("Absent"),
                "the miss names the path and its answer: {problem}"
            );
        }
    }

    /// Two instances under ancestors of their own are still one node where
    /// their own content is the same: `Bare` and `Bare2` each declare a
    /// `Holder` with nothing written, so the two `Holder`s differ by writer
    /// while the `Mid` each declares is one node. Only the named instance's
    /// own bodies are counted, never its ancestors'.
    #[test]
    fn instances_under_ancestors_of_their_own_may_be_one_node() {
        let source = format!(
            "{P1}structure def Bare2 {{ sub h : Holder }}\n\
             structure def Root9 {{ sub c : Bare  sub x : Bare2 }}\n"
        );
        let problems = problems_of(
            "seeded-identical-to-under-other-ancestors",
            "[[expect]]\npath = \"Root9.c.h.m\"\nidentical_to = \"Root9.x.h.m\"\n\n\
             [[expect]]\npath = \"Root9.c.h\"\nnot_identical_to = \"Root9.x.h\"\n",
            &source,
        );
        assert!(problems.is_empty(), "unexpected problems: {problems:#?}");
    }
}
