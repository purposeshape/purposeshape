//! An argument a single sub or a keyed entry writes, in a sub's call form or
//! in the braces, names a parameter of the instance's definition (PRD 5.7,
//! the row `name = expr`). Whether it does is read from that definition's
//! member table, so each argument is recorded as its table is lowered and
//! judged once every table exists, in `definition_units::finish`. A sub a
//! trait declares is lowered in the table of each definition that conforms,
//! and a generic's in each specialisation's, so the error at an argument's
//! site is reported once (`specialisation_reports::report_unrepeated`).
//!
//! This judges a one-name argument only. An assignment written by path is
//! resolved hop by hop, its last name judged by the same test, in
//! [`crate::path_arguments`].

use reify_core::{DefinitionName, Diagnostic, DiagnosticCode, DiagnosticLabel, SourceSpan};

use crate::unit::WrittenInstance;

/// The arguments the subs and keyed entries of one table write, each for the
/// definition its instance resolves to.
#[derive(Default)]
pub(crate) struct ArgumentNames {
    written: Vec<WrittenArgument>,
}

/// One argument, as written for the instance of a definition.
struct WrittenArgument {
    /// The sub, or the collection the entry is of, as written.
    instance: String,
    /// The name the argument is given to.
    name: String,
    /// The definition the instance is of.
    definition: DefinitionName,
    /// Where the argument's value is written.
    span: SourceSpan,
}

impl ArgumentNames {
    /// Records each argument `instance` writes for an instance of
    /// `definition`: its call-form arguments, then its braces' assignments by
    /// name (`WrittenInstance::named_assignments`), guarded or not, in the
    /// order `unit::instance_arguments` lists them.
    pub(crate) fn record(&mut self, instance: &WrittenInstance<'_>, definition: &DefinitionName) {
        let call = instance
            .call
            .iter()
            .map(|(name, value)| (name.as_str(), value.span));
        let braces = instance
            .named_assignments()
            .map(|(name, value, _)| (name, value.span));
        self.written
            .extend(call.chain(braces).map(|(name, span)| WrittenArgument {
                instance: instance.of.to_string(),
                name: name.to_string(),
                definition: definition.clone(),
                span,
            }));
    }

    /// The error of each recorded argument that names no parameter of its
    /// definition, as `declares_parameter` answers from the definition's
    /// table, into `diagnostics` in recorded order. An argument whose
    /// definition has no table (`None`) is not judged.
    pub(crate) fn check(
        self,
        declares_parameter: impl Fn(&DefinitionName, &str) -> Option<bool>,
        diagnostics: &mut Vec<Diagnostic>,
    ) {
        diagnostics.extend(
            self.written
                .into_iter()
                .filter(|argument| {
                    declares_parameter(&argument.definition, &argument.name) == Some(false)
                })
                .map(WrittenArgument::error),
        );
    }
}

impl WrittenArgument {
    fn error(self) -> Diagnostic {
        Diagnostic::error(format!(
            "the sub `{}` gives an argument to `{}`, which is not a parameter of `{}`",
            self.instance,
            self.name,
            self.definition.name().as_str()
        ))
        .with_code(DiagnosticCode::SubArgumentNamesNoParameter)
        .with_label(DiagnosticLabel::new(self.span, "this argument"))
    }
}
