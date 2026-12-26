//! Two unguarded assignments to one target in one braces body: the first
//! holds, and the second is warned of (docs/prds/solve-on-the-core.md D19,
//! specification 4.9; leaf ψ₃ #12085). A target is a parameter's name or a
//! path, compared hop by hop by its names. Repeats of which either is
//! guarded are a conditional choice, not this case, and raise nothing; the
//! instance layer answers them as several guarded arguments.
//!
//! The warnings are found as each table is lowered and reported in
//! `definition_units::finish`, into the second output's own warnings
//! (`SourceOutput::warnings`). A sub a trait declares is lowered in the table
//! of each definition that conforms, and a generic's in each
//! specialisation's, so a warning at one site is reported once
//! (`specialisation_reports::report_unrepeated`).

use std::collections::HashMap;

use reify_core::{Diagnostic, DiagnosticCode, DiagnosticLabel, SourceSpan};

use crate::module_context::ModuleContext;
use crate::specialisation_reports::report_unrepeated;
use crate::unit::WrittenInstance;

/// The repeated assignments the braces of one table's subs and keyed entries
/// write, each its warning.
#[derive(Default)]
pub(crate) struct RepeatedAssignments {
    found: Vec<Diagnostic>,
}

impl RepeatedAssignments {
    /// Records each unguarded assignment of `instance`'s braces that an
    /// earlier unguarded one of the same braces already assigns: its warning,
    /// labelled at it, naming it and the first as `text`, the module whose
    /// text wrote them, writes them.
    pub(crate) fn record(&mut self, instance: &WrittenInstance<'_>, text: &ModuleContext<'_>) {
        let mut first: HashMap<Vec<&str>, SourceSpan> = HashMap::new();
        for &(path, value, guard) in &instance.assignments {
            if guard.is_some() {
                continue;
            }
            let target: Vec<&str> = path.hops().iter().map(|hop| hop.name.as_str()).collect();
            let span = SourceSpan::new(path.span().start, value.span.end);
            match first.get(&target) {
                None => {
                    first.insert(target, span);
                }
                Some(earlier) => {
                    let again = text.source(span);
                    let earlier = text.source(*earlier);
                    self.found.push(
                        Diagnostic::warning(format!(
                            "the braces of `{}` assign `{path}` twice: `{again}` is not used, \
                             since the first, `{earlier}`, holds",
                            instance.of
                        ))
                        .with_code(DiagnosticCode::RepeatedBracesAssignment)
                        .with_label(DiagnosticLabel::new(span, "assigned again")),
                    );
                }
            }
        }
    }

    /// Each recorded warning into `warnings`, unless one already there has
    /// its site.
    pub(crate) fn report(self, warnings: &mut Vec<Diagnostic>) {
        report_unrepeated(warnings, self.found);
    }
}
