//! What a purpose reads of a subject typed `Structure` or a trait, checked
//! where it is applied (PRD 12.5; D13 item 14): which definition such a
//! subject is an instance of is known only at an application, so a read of
//! a `let` of it that is not `pub` is reported at the application line. It
//! is the reference walk's own check, rerun from what the application binds
//! the subject to; a subject typed by a definition is checked where the
//! purpose is declared, and not here.

use reify_core::{DefinitionName, Diagnostic, PathName, PathStep, SourceSpan};

use crate::reference_table::{self, ForbiddenReads, ReferenceRoot, Standing, Tables};
use crate::unit::Units;

/// One subject of one application to check: a subject typed `Structure` or
/// a trait, of a purpose `applier`'s text applies, bound to the place
/// `place` written `written`.
pub(crate) struct SubjectCheck {
    pub(crate) applier: DefinitionName,
    pub(crate) purpose: DefinitionName,
    pub(crate) subject: PathName,
    pub(crate) place: Vec<PathStep>,
    pub(crate) written: String,
    /// The application line.
    pub(crate) span: SourceSpan,
}

/// Report each read of a private `let` that one of `checks` makes through
/// its subject, once per reference of the purpose's units that reads it;
/// `units_of` gives a purpose's typed units, and `tables` every table.
pub(crate) fn check<'u>(
    checks: &[SubjectCheck],
    units_of: impl Fn(&DefinitionName) -> Option<&'u Units>,
    tables: &impl Tables,
    diagnostics: &mut Vec<Diagnostic>,
) {
    for check in checks {
        let Some(units) = units_of(&check.purpose) else {
            continue;
        };
        let Standing::Instance(subject) = bound_instance(check, tables) else {
            continue;
        };
        let root = ReferenceRoot::Subject(check.subject.clone());
        for (_, unit) in units.iter() {
            let mut reports = ForbiddenReads {
                reader: format!(
                    "the purpose `{}`, applied in `{}` to `{}`,",
                    check.purpose.name().as_str(),
                    check.applier.name().as_str(),
                    check.written
                ),
                span: check.span,
                read_in: Some(unit.span),
                diagnostics,
            };
            for reference in unit.references.iter().filter(|r| r.root == root) {
                reference_table::rewalked(
                    Standing::Instance(subject.clone()),
                    true,
                    &reference.steps,
                    tables,
                    &mut reports,
                );
            }
        }
    }
}

/// What the place `check` binds its subject to stands at: an instance,
/// reached from the applier through its subs and their elements.
fn bound_instance(check: &SubjectCheck, tables: &impl Tables) -> Standing {
    let mut a_place_reads_no_let = Vec::new();
    let mut reports = ForbiddenReads {
        reader: String::new(),
        span: check.span,
        read_in: None,
        diagnostics: &mut a_place_reads_no_let,
    };
    reference_table::rewalked(
        Standing::Instance(check.applier.clone()),
        false,
        &check.place,
        tables,
        &mut reports,
    )
}
