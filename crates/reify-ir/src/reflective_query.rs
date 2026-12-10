//! The closed set of reflective schema queries a purpose can name as
//! `purpose_param.<member>`, each with its one source spelling.

use std::fmt;

use strum::IntoEnumIterator;

/// A reflective schema query on a purpose parameter. Variant order is the
/// order in which `compile_purpose` emits resolved queries for one parameter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, strum::EnumIter)]
pub enum ReflectiveQueryKind {
    /// `<param>.params`: every param and auto cell.
    Params,
    /// `<param>.geometric_params`: param and auto cells of pure length/angle dimension.
    GeometricParams,
    /// `<param>.material_params`: param and auto cells typed as `Material`.
    MaterialParams,
}

impl ReflectiveQueryKind {
    /// The member name this query is written as in source.
    pub const fn as_str(self) -> &'static str {
        match self {
            ReflectiveQueryKind::Params => "params",
            ReflectiveQueryKind::GeometricParams => "geometric_params",
            ReflectiveQueryKind::MaterialParams => "material_params",
        }
    }

    /// The query a source member name denotes, or `None` when it names none.
    pub fn from_member_name(name: &str) -> Option<Self> {
        Self::iter().find(|kind| kind.as_str() == name)
    }
}

impl fmt::Display for ReflectiveQueryKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}
