//! A problem's formulas ([`crate::formulas`]), computed from source alone by
//! the very rules the instance declares its members and constraints with
//! ([`member_evaluation::declared_members`],
//! [`constraint_evaluation::declared_constraints`]), for the definition's
//! table with the arguments its declarer gave, and for its braces with none:
//! one home for which unit a member or a constraint runs. Where a cell's
//! unit reads its names is the problem's `read_at_writer`
//! (`member_evaluation::read_at_writer`), not a formula's.

use reify_core::DefinitionName;
use reify_eval_source::MemberTable;

use crate::constraint_evaluation::{self, ConstraintEvaluation};
use crate::declarations::{CellSource, OwnDefault};
use crate::formulas::{CellFormula, ConstraintFormula, Formula, Formulas, VerdictFormula};
use crate::given_arguments::GivenArguments;
use crate::member_evaluation::{self, Evaluation, Scope};
use crate::member_kinds::MemberKinds;
use crate::step_map;
use crate::table_site::TableSite;
use crate::written_braces::WrittenBraces;

/// The formulas of an instance of `definition`, whose member table is
/// `table`, given `arguments` and `braces` by its declarer, read with
/// `member_kinds`.
pub(crate) fn formulas_of(
    definition: &DefinitionName,
    table: &MemberTable,
    arguments: Option<GivenArguments<'_>>,
    braces: Option<&WrittenBraces>,
    member_kinds: &MemberKinds,
) -> Formulas {
    let mut formulas = Formulas::default();
    let own = Scope {
        site: TableSite::Definition(definition),
        arguments,
    };
    of_table(
        &mut formulas,
        table,
        member_kinds,
        &own,
        (step_map::member, step_map::constraint),
    );
    if let Some(braces) = braces {
        let scope = Scope {
            site: TableSite::Braces {
                writer: &braces.writer,
            },
            arguments: None,
        };
        of_table(
            &mut formulas,
            &braces.table,
            member_kinds,
            &scope,
            (step_map::braces_member, step_map::braces_constraint),
        );
    }
    formulas
}

/// The step of a member by its name, and of a constraint by its number, in
/// one table's space.
type Steps = (
    fn(&reify_core::PathName) -> reify_eval_core::Step,
    fn(u64) -> reify_eval_core::Step,
);

/// Adds to `formulas` those of `table`, written where `scope` says, at the
/// steps `steps` gives.
fn of_table(
    formulas: &mut Formulas,
    table: &MemberTable,
    member_kinds: &MemberKinds,
    scope: &Scope<'_>,
    (member_step, constraint_step): Steps,
) {
    formulas.cells.extend(
        member_evaluation::declared_members(table, member_kinds, scope)
            .iter()
            .map(|member| CellFormula {
                at: member_step(member.name()),
                formula: match member.is_guarded() {
                    true => Formula::Guarded,
                    false => formula(member.evaluated_by(), scope),
                },
            }),
    );
    formulas.constraints.extend(
        (0..)
            .zip(constraint_evaluation::declared_constraints(
                table,
                member_kinds,
                scope.site,
            ))
            .map(|(k, constraint)| ConstraintFormula {
                at: constraint_step(k),
                formula: verdict_formula(&constraint.evaluated_by),
            }),
    );
}

/// The formula of a member evaluated as `evaluation`, written where
/// `scope` says.
fn formula(evaluation: &Evaluation, scope: &Scope<'_>) -> Formula {
    match evaluation {
        Evaluation::Cell(source) => cell_formula(source, scope),
        Evaluation::Unknown => Formula::OwnUnknown,
        Evaluation::Kind { .. }
        | Evaluation::Collection(_)
        | Evaluation::Port(_)
        | Evaluation::Supplied { .. }
        | Evaluation::Geometry { .. }
        | Evaluation::Failure(_) => Formula::NotAnExpression,
    }
}

/// The formula of a cell from `source`, written where `scope` says: its
/// unit's, where it runs one.
fn cell_formula(source: &CellSource, scope: &Scope<'_>) -> Formula {
    match source {
        CellSource::Own(defaults) => match defaults.as_slice() {
            [OwnDefault::InDefinition { unit, .. } | OwnDefault::InBraces { unit }] => {
                Formula::Unit { unit: unit.clone() }
            }
            [OwnDefault::Nothing] => Formula::Nothing,
            _ => Formula::Guarded,
        },
        CellSource::Call { unit, .. }
        | CellSource::Braces { unit }
        | CellSource::Handed { unit, .. } => Formula::Unit { unit: unit.clone() },
        CellSource::GuardedBraces { .. } => Formula::Guarded,
        CellSource::WritersUnknown { site } => Formula::WritersUnknown(site.clone()),
        CellSource::HandedUnknown { line, site } => Formula::HandedUnknown {
            writers_up: scope
                .arguments
                .and_then(GivenArguments::written)
                .expect("a cell handed a line is given written arguments")
                .line_up(*line)
                + 1,
            site: site.clone(),
        },
        CellSource::OwnUnknown { site } => Formula::OwnSiteUnknown(site.clone()),
        CellSource::InPort { .. } => Formula::NotAnExpression,
        CellSource::Made(_) => Formula::Made,
    }
}

/// The formula of a constraint evaluated as `evaluation`.
fn verdict_formula(evaluation: &ConstraintEvaluation) -> VerdictFormula {
    match evaluation {
        ConstraintEvaluation::Constraint(source) => VerdictFormula::Constraint(source.clone()),
        ConstraintEvaluation::ForallBlock { .. } | ConstraintEvaluation::ForallValues { .. } => {
            VerdictFormula::OverElements
        }
        ConstraintEvaluation::Failure(_) => VerdictFormula::NotAnExpression,
    }
}

#[cfg(test)]
mod tests {
    use reify_eval_core::Step;

    use super::formulas_of;
    use crate::declarations::ConstraintSource;
    use crate::formulas::{Formula, Formulas, VerdictFormula};
    use crate::given_arguments::GivenArguments;
    use crate::member_kinds::MemberKinds;
    use crate::step_map;
    use crate::test_support::{compiled, in_entry, member_step, written_by};

    const SOURCE: &str = "structure def Beam { param len : Length   param w : Length = 2mm   \
                          param gap : Length = auto   let a = len + w   constraint a >= 1mm }\n\
                          structure def Call { param u : Length = auto   sub b = Beam(len: u) }\n\
                          structure def Braced { sub b : Beam { len = 3mm   gap = auto } }\n";

    /// The formulas of Beam, a root where `declarer` is none, else the sub
    /// `b` that `declarer` declares.
    fn beam(declarer: Option<&str>) -> Formulas {
        let definitions = compiled(SOURCE);
        let table = &definitions.get(&in_entry("Beam")).expect("Beam").members;
        let written = declarer.map(|declarer| written_by(&definitions, declarer, "b"));
        formulas_of(
            &in_entry("Beam"),
            table,
            written
                .as_ref()
                .map(|(arguments, _)| GivenArguments::Written(arguments)),
            written.as_ref().and_then(|(_, braces)| braces.as_ref()),
            &MemberKinds::built(),
        )
    }

    fn cell<'f>(formulas: &'f Formulas, member: &str) -> &'f Formula {
        let at: Step = member_step(member);
        &formulas
            .cells
            .iter()
            .find(|cell| cell.at == at)
            .unwrap_or_else(|| panic!("{member} has a formula"))
            .formula
    }

    fn runs_a_unit(formula: &Formula) -> bool {
        matches!(formula, Formula::Unit { .. })
    }

    /// Each member is recorded by the rule its instance evaluates it by: a
    /// default, a call-form argument and a braces argument by its unit, an
    /// `auto` parameter as its own unknown, an `auto` braces argument as
    /// its writer's, and a parameter given nothing as nothing; the
    /// constraint by its own unit. Where a unit's names are read is not a
    /// formula's: the problem's `read_at_writer` records it, which
    /// cause_follow's tests pin through the binding placement
    /// (`a_call_form_argument_is_read_at_the_writer_so_its_gap_starts_there`,
    /// `a_braces_argument_reads_self_at_the_writer_so_its_gap_starts_there`).
    #[test]
    fn each_member_and_constraint_is_recorded_as_its_instance_evaluates_it() {
        let root = beam(None);
        assert_eq!(cell(&root, "len"), &Formula::Nothing);
        assert!(runs_a_unit(cell(&root, "w")));
        assert_eq!(cell(&root, "gap"), &Formula::OwnUnknown);
        assert!(runs_a_unit(cell(&root, "a")));
        assert_eq!(root.constraints.len(), 1);
        assert_eq!(root.constraints[0].at, step_map::constraint(0));
        assert!(matches!(
            root.constraints[0].formula,
            VerdictFormula::Constraint(ConstraintSource::Own { .. })
        ));

        let called = beam(Some("Call"));
        assert!(runs_a_unit(cell(&called, "len")));
        assert_eq!(cell(&called, "gap"), &Formula::OwnUnknown);

        let braced = beam(Some("Braced"));
        assert!(runs_a_unit(cell(&braced, "len")));
        assert!(matches!(cell(&braced, "gap"), Formula::WritersUnknown(_)));
    }
}
