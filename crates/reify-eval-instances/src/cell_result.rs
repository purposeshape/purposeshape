//! What a cell answers (PRD 5.4): its value, the cause and class of that
//! value where it is undefined, and the runtime diagnostics the last round
//! of its unit gave. A diagnostic keeps its code, severity and message and
//! no span: a result holds no source position (contract 5.4), so a cell's
//! result is shared by every place that reads equally.
//!
//! Beside a value that is exactly one the last round of its unit made,
//! inline or returned through a function, a result keeps the class of the
//! arguments that value was made with that had no value, taken together,
//! so a read of such a parameter back out of the value is of that class
//! (D10(h)). The value itself carries no class: a structure value stays
//! equal by content (design 7.1). A cell that reads such a value from
//! another cell keeps none.
//!
//! A geometry member's result also keeps the kinds of the kernel children
//! its description declares, `brep` and `mesh`, as the kernel slot its
//! declaration is bound names them ([`crate::geometry_member`]); every
//! other cell's keeps none. A kind declares its children from its result
//! alone, so the result is where they are kept.

use reify_core::{Diagnostic, DiagnosticCode, Severity};
use reify_eval_core::Hash128;
use reify_ir::Value;

use crate::cause::{Class, Undefined};
use crate::content::content_of;
use crate::kernel_slot::KernelChildren;

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct CellResult {
    pub(crate) value: Value,
    /// Why the value is undefined; present exactly when it is.
    pub(crate) undefined: Option<Undefined>,
    pub(crate) diagnostics: Vec<RuntimeDiagnostic>,
    /// Where the value is one the cell made, the class of the arguments it
    /// was made with that had no value; none otherwise.
    pub(crate) made_with: Option<Class>,
    /// Where the result is a geometry member's, the kinds of the kernel
    /// children it declares; none for every other cell.
    pub(crate) kernel: Option<KernelChildren>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct RuntimeDiagnostic {
    code: Option<DiagnosticCode>,
    severity: Severity,
    message: String,
}

impl CellResult {
    /// `value`, undefined as `undefined` says, with what `diagnostics`
    /// say, span-free.
    ///
    /// # Panics
    ///
    /// If `undefined` is given for a defined value, or missing for an
    /// undefined one.
    pub(crate) fn new(
        value: Value,
        undefined: Option<Undefined>,
        diagnostics: &[Diagnostic],
    ) -> Self {
        assert_eq!(
            undefined.is_some(),
            value.is_undef(),
            "a cell's result has a cause exactly when its value is undefined: {value:?}"
        );
        Self {
            value,
            undefined,
            diagnostics: diagnostics
                .iter()
                .map(|diagnostic| RuntimeDiagnostic {
                    code: diagnostic.code,
                    severity: diagnostic.severity,
                    message: diagnostic.message.clone(),
                })
                .collect(),
            made_with: None,
            kernel: None,
        }
    }

    /// The same result, its value one the cell made with arguments that had
    /// no value of `class` taken together, where there is one.
    ///
    /// # Panics
    ///
    /// If a class is given for an undefined value, which no make answers.
    pub(crate) fn made_with(self, class: Option<Class>) -> Self {
        assert!(
            class.is_none() || self.undefined.is_none(),
            "a made value is defined: {:?}",
            self.value
        );
        Self {
            made_with: class,
            ..self
        }
    }

    /// The same result, a geometry member's, declaring its kernel children
    /// of the kinds `kernel` names.
    pub(crate) fn with_kernel(self, kernel: KernelChildren) -> Self {
        Self {
            kernel: Some(kernel),
            ..self
        }
    }

    /// The result of a cell with no value given.
    pub(crate) fn no_value_given(at_root: bool) -> Self {
        Self::new(Value::Undef, Some(Undefined::no_value_given(at_root)), &[])
    }

    pub(crate) fn content(&self) -> Hash128 {
        content_of(&(
            self.value.content_hash(),
            &self.undefined,
            &self.diagnostics,
            self.made_with,
            self.kernel,
        ))
    }
}
