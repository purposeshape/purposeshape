//! Whether a `counts` or `ties` row is met (PRD solve-on-the-core 5.3 and
//! 5.11; shared rule 9: the leaf that builds an answer writes its
//! comparison; leaf γ₁ #11836). Both are rows on an unknown's path, and
//! neither is one answer's: each is compared against the relation its
//! owner's `problem` carries.

use reify_core::InstancePath;

use crate::evaluate_step::Answers;
use crate::relation_forms::{Counts, Ties};

/// The `problem` paths a `counts` or `ties` row at `path` reads.
pub fn problem_paths(_path: &InstancePath, _constraints: &[&InstancePath]) -> Vec<InstancePath> {
    Vec::new()
}

/// How the relation misses the `counts` row at `path`; none where it meets
/// it.
pub fn counts_mismatch(
    _path: &InstancePath,
    _counts: &Counts,
    _answers: &Answers,
) -> Option<String> {
    Some("not compared".to_owned())
}

/// How the relation misses the `ties` row at `path`; none where it meets
/// it.
pub fn ties_mismatch(_path: &InstancePath, _ties: &Ties, _answers: &Answers) -> Option<String> {
    Some("not compared".to_owned())
}

#[cfg(test)]
mod tests {
    use reify_core::InstancePath;
    use reify_eval_instances::{HostAnswer, Settings};

    use super::{counts_mismatch, problem_paths, ties_mismatch};
    use crate::answer_check;
    use crate::evaluate_step::{Answers, asked_fresh, demanded};
    use crate::expectation::Form;
    use crate::relation_forms::{Counts, Ties};
    use crate::scenario_builders::{compiled, in_entry, path};

    /// owner-constraint-reads-child-member-the-unknown-cannot-affect, a
    /// constraint two levels below an owner's unknown, left-out-constraint-
    /// still-ties, and a problem that refuses.
    const SOURCE: &str = "structure def Plate { param t : Length   param w : Length = 1mm   \
                          constraint w >= 2mm }\n\
         structure def AsmS { let u : Length = auto   constraint u == 20mm   sub d : Plate { t \
         = u }   constraint self.d.t <= 30mm   constraint self.d.w >= 2mm }\n\
         structure def AsmV { let u : Length = auto   constraint u == 20mm   let d = Plate(t: \
         u)   constraint d.t <= 30mm   constraint d.w >= 2mm }\n\
         structure def Pair { param p : Length   param q : Length = 1mm   param c : Length = \
         1mm   constraint p + q <= 10mm   constraint c >= 0mm }\n\
         structure def Mid { param a : Length   param b : Length = 2mm   sub x : Pair { p = a   \
         q = b } }\n\
         structure def Deep { let u : Length = auto   constraint u >= 1mm   sub m : Mid { a = u \
         } }\n\
         structure def Tie {\n    param load : Force\n    let a : Length = auto\n    let b \
         : Length = auto\n    constraint a >= 5mm\n    constraint a <= 3mm\n    constraint b == \
         7mm\n    constraint load / (a * b) <= 200MPa\n}\n\
         structure def Loose { let u : Length = auto   constraint u >= 1mm   constraint \
         Plate(t: auto).w >= 1mm }\n";

    fn paths(texts: &[&str]) -> Vec<InstancePath> {
        texts.iter().map(|text| path(text)).collect()
    }

    fn counts(constraints: &[&str], not: &[&str]) -> Form {
        Form::Counts(Counts {
            constraints: paths(constraints),
            not: paths(not),
        })
    }

    /// The answers to the paths the row at `at` demands, asked on a fresh
    /// host with `roots` loaded.
    fn answered(at: &str, form: &Form, roots: &[&str]) -> Answers {
        let at = path(at);
        let rows = [(&at, form)];
        let paths = demanded(&rows);
        let roots: Vec<_> = roots.iter().map(|root| in_entry(root)).collect();
        asked_fresh(
            &compiled(SOURCE),
            &roots,
            &Settings::default(),
            None,
            paths.iter(),
        )
        .0
    }

    fn counts_problem(at: &str, form: &Form, roots: &[&str]) -> Option<String> {
        let Form::Counts(row) = form else {
            panic!("a counts row: {form:?}");
        };
        counts_mismatch(&path(at), row, &answered(at, form, roots))
    }

    /// The catalogue's two rows: `u` counts for its own constraint and the
    /// owner's on `d.t`, not for the owner's on `d.w` nor the plate's own,
    /// whether `d` is a sub or a made value.
    #[test]
    fn a_counts_row_is_met_by_the_owners_problem() {
        let sub = counts(
            &["AsmS/constraint[0]", "AsmS/constraint[1]"],
            &["AsmS/constraint[2]", "AsmS.d/constraint[0]"],
        );
        assert_eq!(counts_problem("AsmS.u", &sub, &["AsmS"]), None);
        let value = counts(
            &["AsmV/constraint[0]", "AsmV/constraint[1]"],
            &["AsmV/constraint[2]", "AsmV.d/made[0]/constraint[0]"],
        );
        assert_eq!(counts_problem("AsmV.u", &value, &["AsmV"]), None);
    }

    /// A constraint two levels below is reached by composing down through
    /// the child's own problem: `u`, given `Mid`'s `a`, counts for `Pair`'s
    /// `p + q <= 10mm` but not for its `c >= 0mm`.
    #[test]
    fn a_counts_row_composes_down_through_each_childs_problem() {
        let row = counts(&["Deep.m.x/constraint[0]"], &["Deep.m.x/constraint[1]"]);
        assert!(
            problem_paths(&path("Deep.u"), &[&path("Deep.m.x/constraint[0]")])
                .contains(&path("Deep.m/problem"))
        );
        assert_eq!(counts_problem("Deep.u", &row, &["Deep"]), None);
    }

    /// A row the relation contradicts is a mismatch naming the path.
    #[test]
    fn a_counts_row_the_relation_contradicts_is_a_mismatch() {
        let row = counts(&["AsmS/constraint[2]"], &["AsmS/constraint[0]"]);
        let problem =
            counts_problem("AsmS.u", &row, &["AsmS"]).expect("`u` cannot affect `self.d.w >= 2mm`");
        assert!(problem.contains("AsmS/constraint[2]"), "{problem}");
        assert!(problem.contains("AsmS/constraint[0]"), "{problem}");
    }

    /// An owner whose problem fails is reported, never skipped.
    #[test]
    fn an_owners_failed_problem_is_reported() {
        let row = counts(&["Loose/constraint[0]"], &[]);
        let problem =
            counts_problem("Loose.u", &row, &["Loose"]).expect("the owner's problem is refused");
        assert!(problem.contains("Loose/problem"), "{problem}");
    }

    /// solve-left-out/left-out-constraint-still-ties: `a` and `b` are one
    /// group, which `load / (a * b) <= 200MPa` ties; a row naming another
    /// group or a constraint that ties fewer than two is a mismatch.
    #[test]
    fn a_ties_row_is_met_by_the_owners_groups() {
        let ties = |unknowns: &[&str], by: &[&str]| Ties {
            unknowns: paths(unknowns),
            by: paths(by),
        };
        let check = |row: Ties| {
            let form = Form::Ties(row.clone());
            ties_mismatch(&path("Tie.b"), &row, &answered("Tie.b", &form, &["Tie"]))
        };
        assert_eq!(
            check(ties(&["Tie.a", "Tie.b"], &["Tie/constraint[3]"])),
            None
        );
        assert!(check(ties(&["Tie.b"], &["Tie/constraint[3]"])).is_some());
        assert!(check(ties(&["Tie.a", "Tie.b"], &["Tie/constraint[2]"])).is_some());
    }

    /// The paths a counts or ties row demands include its owner's problem.
    #[test]
    fn a_counts_or_ties_row_demands_its_owners_problem() {
        let row = counts(&["AsmS/constraint[0]"], &[]);
        let at = path("AsmS.u");
        assert!(demanded(&[(&at, &row)]).contains(&path("AsmS/problem")));
        let tie = Form::Ties(Ties {
            unknowns: paths(&["Tie.a", "Tie.b"]),
            by: paths(&["Tie/constraint[3]"]),
        });
        let at = path("Tie.b");
        assert!(demanded(&[(&at, &tie)]).contains(&path("Tie/problem")));
    }

    /// One answer never meets a counts or ties row, and the arm says the
    /// relation compares it rather than that no leaf has yet.
    #[test]
    fn one_answer_is_no_counts_rows_and_names_no_leaf_to_come() {
        let row = counts(&["AsmS/constraint[0]"], &[]);
        let said = answer_check::mismatch(&row, &HostAnswer::Present)
            .expect("one answer does not meet a counts row");
        assert!(!said.contains("11836"), "{said}");
        assert!(!said.contains("has not written its comparison"), "{said}");
    }
}
