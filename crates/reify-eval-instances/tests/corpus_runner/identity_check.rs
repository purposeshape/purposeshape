//! Whether an `identical_to` or `not_identical_to` row is met
//! (docs/prds/solve-on-the-core.md section 5.1, scenario P1; shared rule 9:
//! the leaf that builds an answer writes its comparison; leaf ψ₃ #12085).
//! Whether two paths are one instance is no answer at either path: it is
//! whether the core made one instance node for both, so the row is
//! compared by the instance bodies the core runs, not by one answer.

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
