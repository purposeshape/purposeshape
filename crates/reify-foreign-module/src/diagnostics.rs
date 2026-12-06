//! The generator's outcomes that become compile diagnostics: the one home of
//! their mnemonics (the compiler lifts them into its own diagnostics).

use std::fmt;

use reify_ir::ProductRef;

/// Why a product tree cannot be generated into a module.
#[derive(Clone, Debug, PartialEq)]
pub enum GenerateError {
    /// A component's rotation has `det <= 0` (C2.4): a reflection or a
    /// degenerate matrix, which no rigid pose represents.
    ImproperPlacement {
        parent: ProductRef,
        component_index: usize,
        instance: String,
        determinant: f64,
    },
    /// The source path holds a character a plain Reify string literal cannot
    /// carry: `"`, `\`, `{`, `}` or a control character.
    UnrepresentablePath { path: String },
    /// A string bound for the module text holds `character`, which a plain
    /// Reify string literal cannot carry ([`reify_ir::string_literal_carries`]).
    UnrepresentableLiteral { text: String, character: char },
}

impl GenerateError {
    pub fn code(&self) -> &'static str {
        match self {
            GenerateError::ImproperPlacement { .. } => "E_STEP_IMPROPER_PLACEMENT",
            GenerateError::UnrepresentablePath { .. } => "E_STEP_UNREPRESENTABLE_PATH",
            GenerateError::UnrepresentableLiteral { .. } => "E_STEP_UNREPRESENTABLE_LITERAL",
        }
    }
}

impl fmt::Display for GenerateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let code = self.code();
        match self {
            GenerateError::ImproperPlacement {
                parent,
                component_index,
                instance,
                determinant,
            } => write!(
                f,
                "{code}: component {component_index} ({instance:?}) of {parent} has a rotation \
                 with determinant {determinant}; a rigid placement needs determinant > 0"
            ),
            GenerateError::UnrepresentablePath { path } => write!(
                f,
                "{code}: source path {path:?} cannot be written as a Reify string literal \
                 (it holds a double quote, backslash, brace or control character)"
            ),
            GenerateError::UnrepresentableLiteral { text, character } => write!(
                f,
                "{code}: {text:?} holds {character:?}, which a plain Reify string literal \
                 cannot carry"
            ),
        }
    }
}

impl std::error::Error for GenerateError {}

/// A generated module's standing warnings, derived from its header.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GenerateWarning {
    /// A part with no solids, left out of the module with its occurrences.
    ProductNoSolids(ProductRef),
}

impl GenerateWarning {
    pub fn code(&self) -> &'static str {
        match self {
            GenerateWarning::ProductNoSolids(_) => "W_STEP_PRODUCT_NO_SOLIDS",
        }
    }
}

impl fmt::Display for GenerateWarning {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let code = self.code();
        match self {
            GenerateWarning::ProductNoSolids(product) => write!(
                f,
                "{code}: product {product} has no solids; it and its occurrences are left out"
            ),
        }
    }
}
