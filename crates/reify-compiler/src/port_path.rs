//! A `connect` endpoint as typed data: the root it hangs off and the port
//! member dotted below it.
//!
//! [`PortPath::parse`] is the one connect-endpoint grammar. The per-element
//! `compile_connection` path and the deferred forall-connect capture both go
//! through it, so they accept the same shapes and render the same names.
//! Inside a `forall v in coll` body the bound variable parses to
//! [`PortRoot::Element`], kept distinct from a source-written `coll[0]`, and
//! only [`PortPath::at_element`] turns it into a concrete element.
//!
//! [`Endpoint`] says what a path denotes: an own port, members below a name, or
//! one element of a sub. Both connect entry points check that, never the
//! printed name.

use reify_ast::{Expr, ExprKind};
use reify_ir::MemberKey;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PortPath {
    pub root: PortRoot,
    pub members: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PortRoot {
    /// The `forall` bound variable: whichever element is being materialised.
    Element,
    /// A source-written indexed sub-component, e.g. `vents[0]` or `bays["intake"]`.
    Literal { sub: String, index: ElementIndex },
    /// A bare name: an own port or a sub-component.
    Named(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ElementIndex {
    Position(i64),
    Key(MemberKey),
}

impl ElementIndex {
    fn segment(&self, sub: &str) -> String {
        match self {
            ElementIndex::Position(i) => format!("{sub}[{i}]"),
            ElementIndex::Key(key) => key.path_segment(sub),
        }
    }
}

impl PortRoot {
    /// The rendered root, or `None` for [`PortRoot::Element`], which only a
    /// caller naming the element can render.
    fn fixed_segment(&self) -> Option<String> {
        match self {
            PortRoot::Element => None,
            PortRoot::Literal { sub, index } => Some(index.segment(sub)),
            PortRoot::Named(name) => Some(name.clone()),
        }
    }

    /// The anchor, or `None` for [`PortRoot::Element`], which only a caller
    /// naming the collection can resolve.
    fn fixed_anchor(&self) -> Option<Anchor<'_>> {
        match self {
            PortRoot::Element => None,
            PortRoot::Literal { sub, .. } => Some(Anchor::ElementOf(sub)),
            PortRoot::Named(name) => Some(Anchor::Name(name)),
        }
    }
}

impl PortPath {
    /// Parse a connect endpoint. `element_var` names the enclosing `forall`'s
    /// bound variable, if any; a root `Ident` equal to it becomes
    /// [`PortRoot::Element`]. Returns `None` for any shape outside the grammar,
    /// including an indexed bound variable (`v[0].x`) and nested members
    /// (`v.inner.a`).
    pub(crate) fn parse(expr: &Expr, element_var: Option<&str>) -> Option<PortPath> {
        match &expr.kind {
            ExprKind::AdHocSelector { base, .. } => Self::parse(base, element_var),
            ExprKind::MemberAccess { object, member } => Some(PortPath {
                root: parse_root(object, element_var)?,
                members: vec![member.clone()],
            }),
            _ => Some(PortPath {
                root: parse_root(expr, element_var)?,
                members: Vec::new(),
            }),
        }
    }

    /// The port name with an [`PortRoot::Element`] root rendered as
    /// `coll_sub[i]`. A literal index is rendered as written.
    pub fn at_element(&self, coll_sub: &str, i: i64) -> String {
        let root = self
            .root
            .fixed_segment()
            .unwrap_or_else(|| ElementIndex::Position(i).segment(coll_sub));
        self.joined_under(root)
    }

    /// The port name every element's endpoint shares, with an
    /// [`PortRoot::Element`] root rendered as `coll_sub[var]`, so it never names
    /// one element: the name diagnostics print for the bound element. A literal
    /// index is rendered as written.
    pub(crate) fn at_bound_variable(&self, coll_sub: &str, var: &str) -> String {
        let root = self
            .root
            .fixed_segment()
            .unwrap_or_else(|| format!("{coll_sub}[{var}]"));
        self.joined_under(root)
    }

    /// The port name, or `None` when the root is the unbound element.
    pub(crate) fn port_name(&self) -> Option<String> {
        Some(self.joined_under(self.root.fixed_segment()?))
    }

    fn joined_under(&self, root: String) -> String {
        std::iter::once(root)
            .chain(self.members.iter().cloned())
            .collect::<Vec<_>>()
            .join(".")
    }
}

/// What a connect endpoint denotes, decided from its [`PortPath`] alone, and
/// the name diagnostics print for it.
#[derive(Debug, Clone)]
pub(crate) struct Endpoint {
    target: EndpointTarget,
    name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum EndpointTarget {
    /// A port of the entity being compiled: `p`, or `self.p`.
    OwnPort(String),
    /// Members below a bare name: a sub, a whole collection, or an own port.
    /// A leading `self` is not the root: `self.a.p` hangs off `a`.
    NamedMember { root: String, members: Vec<String> },
    /// Members of one element of a sub: `vents[0].m`, `vents["k"].m`, or the
    /// `forall` element.
    ElementMember { sub: String, members: Vec<String> },
    /// One element of a sub, with no port named below it.
    Element,
}

impl Endpoint {
    /// A source-written endpoint outside any `forall` binding, or `None` for a
    /// shape outside the grammar.
    pub(crate) fn written(expr: &Expr) -> Option<Endpoint> {
        let path = PortPath::parse(expr, None)?;
        Some(Endpoint {
            target: classify(path.root.fixed_anchor()?, &path.members),
            name: path.port_name()?,
        })
    }

    /// A `forall v in coll_sub` body's endpoint, its bound element named
    /// `coll_sub[var]`.
    pub(crate) fn bound(path: &PortPath, coll_sub: &str, var: &str) -> Endpoint {
        let anchor = path
            .root
            .fixed_anchor()
            .unwrap_or(Anchor::ElementOf(coll_sub));
        Endpoint {
            target: classify(anchor, &path.members),
            name: path.at_bound_variable(coll_sub, var),
        }
    }

    pub(crate) fn target(&self) -> &EndpointTarget {
        &self.target
    }

    pub(crate) fn name(&self) -> &str {
        &self.name
    }

    pub(crate) fn into_name(self) -> String {
        self.name
    }
}

/// What an endpoint's members hang off.
enum Anchor<'a> {
    /// A bare name.
    Name(&'a str),
    /// One element of this sub.
    ElementOf(&'a str),
}

fn classify(anchor: Anchor, members: &[String]) -> EndpointTarget {
    match (anchor, members) {
        (Anchor::Name(port), []) => EndpointTarget::OwnPort(port.to_string()),
        (Anchor::Name("self"), [port]) => EndpointTarget::OwnPort(port.clone()),
        (Anchor::Name("self"), [root, below @ ..]) => EndpointTarget::NamedMember {
            root: root.clone(),
            members: below.to_vec(),
        },
        (Anchor::Name(root), _) => EndpointTarget::NamedMember {
            root: root.to_string(),
            members: members.to_vec(),
        },
        (Anchor::ElementOf(_), []) => EndpointTarget::Element,
        (Anchor::ElementOf(sub), _) => EndpointTarget::ElementMember {
            sub: sub.to_string(),
            members: members.to_vec(),
        },
    }
}

fn parse_root(expr: &Expr, element_var: Option<&str>) -> Option<PortRoot> {
    match &expr.kind {
        ExprKind::Ident(name) if Some(name.as_str()) == element_var => Some(PortRoot::Element),
        ExprKind::Ident(name) => Some(PortRoot::Named(name.clone())),
        ExprKind::IndexAccess { object, index } => {
            let ExprKind::Ident(sub) = &object.kind else {
                return None;
            };
            if Some(sub.as_str()) == element_var {
                return None;
            }
            let index = match &index.kind {
                ExprKind::NumberLiteral { value, .. } => ElementIndex::Position(*value as i64),
                ExprKind::StringLiteral(key) => ElementIndex::Key(MemberKey::new(key.clone())),
                _ => return None,
            };
            Some(PortRoot::Literal {
                sub: sub.clone(),
                index,
            })
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use reify_core::SourceSpan;

    fn expr(kind: ExprKind) -> Expr {
        Expr {
            kind,
            span: SourceSpan::new(0, 0),
        }
    }

    fn ident(name: &str) -> Expr {
        expr(ExprKind::Ident(name.to_string()))
    }

    fn member(object: Expr, member: &str) -> Expr {
        expr(ExprKind::MemberAccess {
            object: Box::new(object),
            member: member.to_string(),
        })
    }

    fn indexed(object: Expr, index: Expr) -> Expr {
        expr(ExprKind::IndexAccess {
            object: Box::new(object),
            index: Box::new(index),
        })
    }

    fn position(value: f64) -> Expr {
        expr(ExprKind::NumberLiteral {
            value,
            is_real: false,
        })
    }

    #[test]
    fn bare_bound_variable_is_the_element_with_no_members() {
        let path = PortPath::parse(&ident("v"), Some("v")).unwrap();

        assert_eq!(
            path,
            PortPath {
                root: PortRoot::Element,
                members: Vec::new(),
            }
        );
        assert_eq!(path.at_element("vents", 2), "vents[2]");
        assert_eq!(path.at_bound_variable("vents", "v"), "vents[v]");
        assert_eq!(path.port_name(), None);
    }

    #[test]
    fn ad_hoc_selector_parses_as_its_base() {
        let selected = expr(ExprKind::AdHocSelector {
            base: Box::new(member(ident("v"), "p")),
            selector: "face".to_string(),
            args: Vec::new(),
        });

        let path = PortPath::parse(&selected, Some("v")).unwrap();

        assert_eq!(path.root, PortRoot::Element);
        assert_eq!(path.at_element("vents", 1), "vents[1].p");
    }

    #[test]
    fn literal_index_on_the_collection_is_kept_at_every_element() {
        let endpoint = member(indexed(ident("vents"), position(0.0)), "outlet");

        let path = PortPath::parse(&endpoint, Some("v")).unwrap();

        assert_eq!(path.at_element("vents", 2), "vents[0].outlet");
        assert_eq!(path.at_bound_variable("vents", "v"), "vents[0].outlet");
        assert_eq!(path.port_name().as_deref(), Some("vents[0].outlet"));
    }

    #[test]
    fn indexed_bound_variable_is_rejected() {
        let endpoint = member(indexed(ident("v"), position(0.0)), "x");

        assert_eq!(PortPath::parse(&endpoint, Some("v")), None);
    }

    #[test]
    fn non_literal_index_is_rejected() {
        let endpoint = member(indexed(ident("vents"), ident("k")), "x");

        assert_eq!(PortPath::parse(&endpoint, Some("v")), None);
    }

    fn key(value: &str) -> Expr {
        expr(ExprKind::StringLiteral(value.to_string()))
    }

    fn members(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| name.to_string()).collect()
    }

    /// The target and printed name of a source-written endpoint.
    fn written(endpoint: &Expr) -> (EndpointTarget, String) {
        let endpoint = Endpoint::written(endpoint).expect("inside the endpoint grammar");
        (endpoint.target().clone(), endpoint.name().to_string())
    }

    #[test]
    fn a_bare_or_self_dotted_name_is_an_own_port_printed_as_written() {
        let rows = [
            (ident("p"), "p", "p"),
            (member(ident("self"), "p"), "p", "self.p"),
            (ident("self"), "self", "self"),
        ];

        for (endpoint, port, name) in rows {
            assert_eq!(
                written(&endpoint),
                (EndpointTarget::OwnPort(port.to_string()), name.to_string())
            );
        }
    }

    #[test]
    fn a_member_below_a_bare_name_hangs_off_that_name() {
        assert_eq!(
            written(&member(ident("hub"), "feed")),
            (
                EndpointTarget::NamedMember {
                    root: "hub".to_string(),
                    members: members(&["feed"]),
                },
                "hub.feed".to_string()
            )
        );
    }

    /// The grammar parses one member today; a deeper path built directly shows
    /// the `self` fold is not limited to it.
    #[test]
    fn members_below_self_hang_off_the_first_of_them_at_any_depth() {
        let path = PortPath {
            root: PortRoot::Named("self".to_string()),
            members: members(&["a", "p"]),
        };

        let endpoint = Endpoint::bound(&path, "vents", "v");

        assert_eq!(
            endpoint.target(),
            &EndpointTarget::NamedMember {
                root: "a".to_string(),
                members: members(&["p"]),
            }
        );
        assert_eq!(endpoint.name(), "self.a.p");
    }

    #[test]
    fn a_member_of_an_indexed_or_keyed_element_hangs_off_the_collection_sub() {
        let rows = [
            (
                member(indexed(ident("vents"), position(0.0)), "outlet"),
                "outlet",
                "vents[0].outlet",
            ),
            (
                member(indexed(ident("vents"), key("a.b")), "inlet"),
                "inlet",
                r#"vents["a.b"].inlet"#,
            ),
        ];

        for (endpoint, port, name) in rows {
            assert_eq!(
                written(&endpoint),
                (
                    EndpointTarget::ElementMember {
                        sub: "vents".to_string(),
                        members: members(&[port]),
                    },
                    name.to_string()
                )
            );
        }
    }

    #[test]
    fn an_element_with_no_member_names_no_port() {
        assert_eq!(
            written(&indexed(ident("vents"), position(0.0))),
            (EndpointTarget::Element, "vents[0]".to_string())
        );
    }

    #[test]
    fn a_nested_member_is_outside_the_endpoint_grammar() {
        let endpoint = member(member(ident("ghost"), "inner"), "p");

        assert!(Endpoint::written(&endpoint).is_none());
    }

    #[test]
    fn the_bound_variable_is_an_element_of_the_forall_collection() {
        let with_member = PortPath::parse(&member(ident("v"), "inlet"), Some("v")).unwrap();
        let bare = PortPath::parse(&ident("v"), Some("v")).unwrap();

        let with_member = Endpoint::bound(&with_member, "vents", "v");
        let bare = Endpoint::bound(&bare, "vents", "v");

        assert_eq!(
            with_member.target(),
            &EndpointTarget::ElementMember {
                sub: "vents".to_string(),
                members: members(&["inlet"]),
            }
        );
        assert_eq!(with_member.name(), "vents[v].inlet");
        assert_eq!(bare.target(), &EndpointTarget::Element);
        assert_eq!(bare.name(), "vents[v]");
    }
}
