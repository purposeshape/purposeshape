//! The terms of an objective (specification 2.6, as amended on 2026-12-15;
//! PRD solve-on-the-core 5.3): the one function that splits an objective
//! into the terms a solve links unknowns by. Leaf γ₁'s affect pass calls
//! it, and so does leaf ε₁ (#11838), which builds a unit per term.
//!
//! After looking through `let`s and parentheses: `A + B` has the terms of
//! both; `A - B` those of `A`, and those of `B` with their signs turned;
//! `-A` those of `A` with their signs turned; `c * A`, `A * c` and `A / c`,
//! where `c` is constant, those of `A`, each scaled by `c`. Anything else is
//! one term. Whether a subexpression is constant is the caller's to say: at
//! an instance, it is constant when no unknown of that instance can affect
//! it.
//!
//! A term is located, not copied: the unit whose tree holds it and its
//! place in that tree, so nothing here stores a tree or a literal.

use reify_ir::{BinOp, CompiledExprKind, UnOp};

use crate::let_frame::{self, LetFrame};
use crate::located_term::{Factor, Located, Term, TermUnits};
use crate::unit_id::UnitId;

/// The terms of the objective whose unit is `objective`, standing in
/// `frame`, in written order; `constant` says whether no unknown of the
/// instance can affect a subexpression.
pub(crate) fn terms(
    objective: UnitId,
    frame: LetFrame<'_>,
    constant: &dyn Fn(&Located) -> bool,
) -> Vec<Term> {
    let mut split = Split {
        frame,
        constant,
        lets: Vec::new(),
        found: Vec::new(),
    };
    split.split(
        Located::root(frame.units_of_own_unit(), objective),
        false,
        &[],
    );
    split.found
}

struct Split<'d, 'c> {
    frame: LetFrame<'d>,
    constant: &'c dyn Fn(&Located) -> bool,
    /// The `let`s being looked through, so a ring of them ends.
    lets: Vec<(TermUnits, UnitId)>,
    found: Vec<Term>,
}

impl Split<'_, '_> {
    fn split(&mut self, at: Located, negated: bool, factors: &[Factor]) {
        let expr = at.expr(self.frame);
        match &expr.kind {
            CompiledExprKind::BinOp { op: BinOp::Add, .. } => {
                self.split(at.child(0), negated, factors);
                self.split(at.child(1), negated, factors);
            }
            CompiledExprKind::BinOp { op: BinOp::Sub, .. } => {
                self.split(at.child(0), negated, factors);
                self.split(at.child(1), !negated, factors);
            }
            CompiledExprKind::UnOp { op: UnOp::Neg, .. } => {
                self.split(at.child(0), !negated, factors);
            }
            CompiledExprKind::BinOp { op: BinOp::Mul, .. } => {
                let (left, right) = (at.child(0), at.child(1));
                if (self.constant)(&left) {
                    self.split(right, negated, &scaled(factors, left, false));
                } else if (self.constant)(&right) {
                    self.split(left, negated, &scaled(factors, right, false));
                } else {
                    self.term(at, negated, factors);
                }
            }
            CompiledExprKind::BinOp { op: BinOp::Div, .. } => {
                let right = at.child(1);
                if (self.constant)(&right) {
                    self.split(at.child(0), negated, &scaled(factors, right, true));
                } else {
                    self.term(at, negated, factors);
                }
            }
            CompiledExprKind::ValueRef(id) => match let_frame::let_read(self.frame, &at, id) {
                Some(value) if !self.lets.contains(&(value.units, value.unit)) => {
                    self.lets.push((value.units, value.unit));
                    self.split(value, negated, factors);
                    self.lets.pop();
                }
                _ => self.term(at, negated, factors),
            },
            _ => self.term(at, negated, factors),
        }
    }

    fn term(&mut self, at: Located, negated: bool, factors: &[Factor]) {
        self.found.push(Term {
            at,
            negated,
            factors: factors.to_vec(),
        });
    }
}

/// `factors` and then `factor`.
fn scaled(factors: &[Factor], at: Located, divides: bool) -> Vec<Factor> {
    let mut scaled = factors.to_vec();
    scaled.push(Factor { at, divides });
    scaled
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::path::Path;

    use reify_core::{DefinitionName, PathName, PathStep, Severity, ValueCellId};
    use reify_ir::CompiledExprKind;

    use super::{LetFrame, Located, Term, terms};
    use crate::definition_list::Definition;
    use crate::member_kind::MemberKind;
    use crate::{SourceOutput, compile_entry};

    /// The Frame family of the catalogue entry
    /// solve-objectives/objective-term-links-only-what-it-reads, with the
    /// constraints left out, and small models of each rule.
    const SOURCE: &str = "structure def Frame {\n    param rail : Length = auto\n    param post \
                          : Length = auto\n    minimize rail + post\n}\n\
                          structure def FrameLet {\n    param rail : Length = auto\n    param \
                          post : Length = auto\n    let total = rail + post\n    minimize \
                          total\n}\n\
                          structure def FrameTwo {\n    param rail : Length = auto\n    param \
                          post : Length = auto\n    minimize rail\n    minimize post\n}\n\
                          structure def FrameProd {\n    param rail : Length = auto\n    param \
                          post : Length = auto\n    minimize rail * post\n}\n\
                          structure def FrameScaled {\n    param rail : Length = auto\n    param \
                          post : Length = auto\n    minimize 2 * (rail + post)\n}\n\
                          structure def Halved {\n    param rail : Length = auto\n    param post \
                          : Length = auto\n    minimize (rail + post) / 2\n}\n\
                          structure def Doubled {\n    param rail : Length = auto\n    param \
                          post : Length = auto\n    minimize (rail + post) * 2\n}\n\
                          structure def Less {\n    param rail : Length = auto\n    param post \
                          : Length = auto\n    minimize rail - post\n}\n\
                          structure def Negated {\n    param rail : Length = auto\n    param \
                          post : Length = auto\n    minimize -(rail + post)\n}\n\
                          structure def Parenthesised {\n    param rail : Length = auto\n    \
                          param post : Length = auto\n    let total = (rail + post)\n    \
                          minimize (total)\n}\n\
                          structure def ByParameter {\n    param c : Real = 2\n    param rail : \
                          Length = auto\n    param post : Length = auto\n    minimize c * (rail \
                          + post)\n}\n\
                          structure def ByUnknown {\n    let k : Real = auto\n    param rail : \
                          Length = auto\n    param post : Length = auto\n    minimize k * (rail \
                          + post)\n}\n";

    fn accepted(source: &str) -> SourceOutput {
        let output = compile_entry(Path::new("terms.ri"), source)
            .unwrap_or_else(|refusal| panic!("the source was refused: {refusal:?}\n{source}"));
        let errors: Vec<_> = output
            .diagnostics
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .collect();
        assert!(errors.is_empty(), "the source has errors: {errors:#?}");
        output
    }

    fn definition<'o>(output: &'o SourceOutput, name: &str) -> &'o Definition {
        let name = DefinitionName::new(None, PathName::new(name).expect("an identifier"));
        output
            .definitions
            .get(&name)
            .unwrap_or_else(|| panic!("the source defines {name:?}"))
    }

    /// The members of `definition` that the subexpression at `at` reads, by
    /// their first step.
    fn reads(frame: LetFrame<'_>, at: &Located) -> BTreeSet<String> {
        let unit = at.unit(frame);
        let mut ids = Vec::new();
        collect_refs(at.expr(frame), &mut ids);
        unit.references
            .iter()
            .filter(|reference| ids.contains(&reference.id))
            .filter_map(|reference| match reference.steps.first() {
                Some(PathStep::Member(name)) => Some(name.as_str().to_owned()),
                _ => None,
            })
            .collect()
    }

    fn collect_refs(expr: &reify_ir::CompiledExpr, ids: &mut Vec<ValueCellId>) {
        if let CompiledExprKind::ValueRef(id) = &expr.kind {
            ids.push(id.clone());
        }
        expr.for_each_child(&mut |child| collect_refs(child, ids));
    }

    /// A factor as a test reads it: whether it divides, and the members it
    /// reads, none for a literal.
    type Seen = (bool, BTreeSet<String>);

    /// A term as a test reads it: whether its sign is turned, its factors,
    /// and the members it reads.
    type TermSeen = (bool, Vec<Seen>, BTreeSet<String>);

    /// The terms of each objective of `name`, in written order, each split
    /// with a member constant when it reads none of the definition's
    /// unknowns.
    fn split(output: &SourceOutput, name: &str) -> Vec<Vec<TermSeen>> {
        let definition = definition(output, name);
        let frame = LetFrame::own(definition);
        let unknowns: BTreeSet<String> = definition
            .members
            .iter()
            .filter(|member| member.unknown)
            .filter_map(|member| member.name.as_ref().map(|n| n.as_str().to_owned()))
            .collect();
        let constant = |at: &Located| reads(frame, at).is_disjoint(&unknowns);
        definition
            .members
            .iter()
            .filter(|member| member.kind == MemberKind::Objective)
            .map(|objective| {
                let unit = objective.unit.expect("an objective has a unit");
                terms(unit, frame, &constant)
                    .iter()
                    .map(|term: &Term| {
                        (
                            term.negated,
                            term.factors
                                .iter()
                                .map(|factor| (factor.divides, reads(frame, &factor.at)))
                                .collect(),
                            reads(frame, &term.at),
                        )
                    })
                    .collect()
            })
            .collect()
    }

    fn names(names: &[&str]) -> BTreeSet<String> {
        names.iter().map(|name| (*name).to_owned()).collect()
    }

    /// A term with its sign as written and no factor.
    fn plain(read: &[&str]) -> TermSeen {
        (false, Vec::new(), names(read))
    }

    #[test]
    fn a_sum_is_its_two_terms_looked_through_a_let_and_parentheses() {
        let output = accepted(SOURCE);
        let both = vec![vec![plain(&["rail"]), plain(&["post"])]];
        assert_eq!(split(&output, "Frame"), both);
        assert_eq!(split(&output, "FrameLet"), both);
        assert_eq!(split(&output, "Parenthesised"), both);
    }

    #[test]
    fn each_objective_has_its_own_terms() {
        let output = accepted(SOURCE);
        assert_eq!(
            split(&output, "FrameTwo"),
            vec![vec![plain(&["rail"])], vec![plain(&["post"])]]
        );
    }

    #[test]
    fn a_product_of_two_unknowns_is_one_term() {
        let output = accepted(SOURCE);
        assert_eq!(
            split(&output, "FrameProd"),
            vec![vec![plain(&["post", "rail"])]]
        );
    }

    #[test]
    fn a_constant_factor_scales_each_term_of_the_sum() {
        let output = accepted(SOURCE);
        let literal = |divides: bool| (divides, BTreeSet::new());
        let scaled = |divides: bool| {
            vec![vec![
                (false, vec![literal(divides)], names(&["rail"])),
                (false, vec![literal(divides)], names(&["post"])),
            ]]
        };
        assert_eq!(split(&output, "FrameScaled"), scaled(false));
        assert_eq!(split(&output, "Doubled"), scaled(false));
        assert_eq!(split(&output, "Halved"), scaled(true));
        let by_c = |read: &str| (false, vec![(false, names(&["c"]))], names(&[read]));
        assert_eq!(
            split(&output, "ByParameter"),
            vec![vec![by_c("rail"), by_c("post")]]
        );
    }

    #[test]
    fn a_factor_an_unknown_can_affect_is_no_constant() {
        let output = accepted(SOURCE);
        assert_eq!(
            split(&output, "ByUnknown"),
            vec![vec![plain(&["k", "post", "rail"])]]
        );
    }

    #[test]
    fn a_difference_and_a_negation_turn_signs() {
        let output = accepted(SOURCE);
        assert_eq!(
            split(&output, "Less"),
            vec![vec![plain(&["rail"]), (true, Vec::new(), names(&["post"]))]]
        );
        let turned = |read: &str| (true, Vec::new(), names(&[read]));
        assert_eq!(
            split(&output, "Negated"),
            vec![vec![turned("rail"), turned("post")]]
        );
    }
}
