//! The one statement of which declaration kinds own a member list, and which
//! lists those are: [`Declaration::member_scopes`].

use reify_core::SourceSpan;

use crate::decl::{Annotation, Declaration, MemberDecl, StructureDef};

/// Where a [`MemberScope`] comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScopeOrigin {
    /// The body of the declaration itself.
    DeclarationBody,
    /// A `structure def` nested in a purpose: it declares its own module-level
    /// name, but it is not a [`Declaration`].
    NestedStructure,
}

/// One member list a declaration owns.
#[derive(Debug, Clone, Copy)]
pub struct MemberScope<'a> {
    /// The name of the entity whose body this is.
    pub owner: &'a str,
    pub members: &'a [MemberDecl],
    /// The span of that entity's statement.
    pub span: SourceSpan,
    /// The annotations written on that entity's statement.
    pub annotations: &'a [Annotation],
    pub origin: ScopeOrigin,
}

impl Declaration {
    /// Every member list this declaration owns: its own body first, then each
    /// `structure def` nested in it, in source order. A kind that owns no
    /// member list yields nothing.
    ///
    /// A new `Declaration` variant is a compile error here until it is named
    /// (`docs/prds/v0_6/tooling-front-end.md` §4.4, B3).
    pub fn member_scopes(&self) -> impl Iterator<Item = MemberScope<'_>> {
        let (own, nested): (Option<MemberScope<'_>>, &[StructureDef]) = match self {
            Declaration::Structure(s) => {
                (Some(body(&s.name, &s.members, s.span, &s.annotations)), &[])
            }
            Declaration::Occurrence(o) => {
                (Some(body(&o.name, &o.members, o.span, &o.annotations)), &[])
            }
            Declaration::Trait(t) => (Some(body(&t.name, &t.members, t.span, &t.annotations)), &[]),
            Declaration::Purpose(p) => (
                Some(body(&p.name, &p.members, p.span, &p.annotations)),
                &p.structures,
            ),
            Declaration::Import(_)
            | Declaration::Enum(_)
            | Declaration::Function(_)
            | Declaration::Field(_)
            | Declaration::Constraint(_)
            | Declaration::Unit(_)
            | Declaration::TypeAlias(_)
            | Declaration::Default(_)
            | Declaration::Module(_)
            | Declaration::Joint(_) => (None, &[]),
        };
        own.into_iter().chain(nested.iter().map(|s| MemberScope {
            owner: &s.name,
            members: &s.members,
            span: s.span,
            annotations: &s.annotations,
            origin: ScopeOrigin::NestedStructure,
        }))
    }
}

fn body<'a>(
    owner: &'a str,
    members: &'a [MemberDecl],
    span: SourceSpan,
    annotations: &'a [Annotation],
) -> MemberScope<'a> {
    MemberScope {
        owner,
        members,
        span,
        annotations,
        origin: ScopeOrigin::DeclarationBody,
    }
}
