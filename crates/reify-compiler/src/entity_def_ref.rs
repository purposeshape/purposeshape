//! `EntityDefRef`: one borrow-only view over the fields that structure and occurrence
//! definitions share, so entity compilation and conformance take either.

use reify_core::SourceSpan;

/// Shared reference to entity definition fields (used by both StructureDef and OccurrenceDef).
pub(crate) struct EntityDefRef<'a> {
    pub(crate) name: &'a str,
    /// Documentation comment from the source `///` lines preceding the declaration.
    /// Mirrors `StructureDef::doc` / `OccurrenceDef::doc` and is forwarded to
    /// `TopologyTemplate::doc` by `compile_entity`.
    pub(crate) doc: Option<String>,
    pub(crate) is_pub: bool,
    pub(crate) type_params: &'a [reify_ast::TypeParamDecl],
    pub(crate) trait_bounds: &'a [reify_ast::TraitBoundRef],
    pub(crate) members: &'a [reify_ast::MemberDecl],
    pub(crate) annotations: &'a [reify_ast::Annotation],
    pub(crate) pragmas: &'a [reify_ast::Pragma],
    pub(crate) span: SourceSpan,
}

impl<'a> From<&'a reify_ast::StructureDef> for EntityDefRef<'a> {
    fn from(s: &'a reify_ast::StructureDef) -> Self {
        EntityDefRef {
            name: &s.name,
            doc: s.doc.clone(),
            is_pub: s.is_pub,
            type_params: &s.type_params,
            trait_bounds: &s.trait_bounds,
            members: &s.members,
            annotations: &s.annotations,
            pragmas: &s.pragmas,
            span: s.span,
        }
    }
}

impl<'a> From<&'a reify_ast::OccurrenceDef> for EntityDefRef<'a> {
    fn from(o: &'a reify_ast::OccurrenceDef) -> Self {
        EntityDefRef {
            name: &o.name,
            doc: o.doc.clone(),
            is_pub: o.is_pub,
            type_params: &o.type_params,
            trait_bounds: &o.trait_bounds,
            members: &o.members,
            annotations: &o.annotations,
            pragmas: &o.pragmas,
            span: o.span,
        }
    }
}
