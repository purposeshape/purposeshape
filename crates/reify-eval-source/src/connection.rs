//! A `connect` (PRD 5.2, design Part 10): its ends, resolved against the
//! names of the table it is written in, its operator, its connector, and
//! the one verdict it gives, a `Bool` literal of whether the ends' declared
//! directions suit the operator. A mismatch is that verdict violated, not a
//! compile error.
//!
//! An end is a port of the instance the table is about, or of one of its
//! subs or elements (design decision 9). In a definition that instance is
//! the definition's own, and `self.p` is `p` written the long way; in a
//! sub's braces it is the sub's (PRD 5.7), so an end reached through the
//! writer, `self`, names a sibling of the sub and is refused (PRD 15
//! item 7).
//!
//! The direction rule is a copy of reify-compiler's `connect.rs`
//! (`is_forward_compatible`, and the operator dispatch of
//! `directions_compatible`), which that crate keeps `pub(crate)`; PRD
//! section 16 records the copy and the task that removes it. A direction
//! this output cannot see counts as compatible, as it does there.

use reify_ast::{ConnectDecl, ConnectOp, Expr, ExprKind};
use reify_compiler::TopologyTemplate;
use reify_core::{
    DefinitionName, Diagnostic, DiagnosticCode, DiagnosticLabel, PathElement, PathKey, PathName,
    PortDirection, SourceSpan, Type,
};

use crate::definition_scope::template_cell_type;
use crate::module_context::{ModuleContext, identifier};
use crate::unit::{self, Argument, Reader, UnitScope, UnitSink};
use crate::unit_id::UnitId;

const SELF: &str = "self";

/// What a `connect` line writes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Connection {
    /// Its position among its table's connects, in table order, a group's
    /// branches included: the `k` of its connector's `/connect[k]` and of
    /// its unknowns' `connect[k]` anchor. A sub's braces number theirs on
    /// their own.
    pub index: u64,
    /// The end left of the operator; `None` for an end that is no port of a
    /// place: an ad-hoc selector, or an end this output reported or does not
    /// read.
    pub left: Option<ConnectEnd>,
    pub operator: ConnectOp,
    pub right: Option<ConnectEnd>,
    /// The connector a typed connect instantiates; `None` for a connect
    /// written with no type, and for one whose type names no definition.
    pub connector: Option<Connector>,
    /// The connector's port mappings, `(connector port, end port)`, as
    /// written.
    pub port_mappings: Vec<(PathName, PathName)>,
    /// Whether both ends are ad-hoc selectors, which align frames (#10611);
    /// recorded, not evaluated.
    pub aligns: bool,
}

/// A port a connect joins, and where it is.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ConnectEnd {
    pub at: EndAt,
    pub port: PathName,
}

/// Whose port an end is: the instance's own, a sub's, or an element's.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum EndAt {
    Own,
    Sub(PathName),
    Element(PathName, PathElement),
}

/// The instance a typed connect makes: its definition and the arguments its
/// declarer writes for it, in call form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Connector {
    pub definition: DefinitionName,
    pub arguments: Vec<Argument>,
}

/// The definition whose ports and subs a connect's ends name, and the
/// module its subs' targets resolve in.
pub(crate) struct Place<'a, 'm> {
    pub(crate) template: &'m TopologyTemplate,
    pub(crate) module: &'a ModuleContext<'m>,
}

/// Where a connect is written.
pub(crate) struct ConnectWritten<'a, 'm> {
    pub(crate) index: u64,
    /// The definition its ends name; `None` where this output cannot see
    /// it, and then no end is resolved.
    pub(crate) place: Option<&'a Place<'a, 'm>>,
    /// The module whose bindings its connector's type resolves in.
    pub(crate) text: &'a ModuleContext<'m>,
    /// The sub whose braces it is written in; `None` in a definition's own
    /// table.
    pub(crate) braces_of: Option<&'a str>,
    /// The definition whose text writes it.
    pub(crate) declarer: &'a DefinitionName,
}

/// A connect, lowered, and the unit of its verdict.
pub(crate) struct Lowered {
    pub(crate) connection: Connection,
    pub(crate) unit: Option<UnitId>,
}

/// The connect `connect`, written as `written` says. Its verdict's unit and
/// its connector's arguments' units compile in `own` when there is one.
pub(crate) fn lower(
    connect: &ConnectDecl,
    written: &ConnectWritten<'_, '_>,
    own: Option<&UnitScope<'_, '_>>,
    diagnostics: &mut Vec<Diagnostic>,
    sink: &mut UnitSink,
) -> Lowered {
    let aligns = is_selector(&connect.left.expr) && is_selector(&connect.right.expr);
    let ends = [&connect.left.expr, &connect.right.expr].map(|expr| match written.place {
        Some(place) if !is_selector(expr) => resolved(expr, place, written.braces_of.is_some()),
        _ => Resolution::Unread,
    });
    diagnostics.extend(refusals(&ends, written));
    let [left_direction, right_direction] = ends.each_ref().map(Resolution::direction);
    let compatible = match (left_direction, right_direction) {
        (Some(left), Some(right)) => directions_compatible(left, connect.operator, right),
        _ => true,
    };
    let unit = own.map(|own| {
        let verdict = Expr {
            kind: ExprKind::BoolLiteral(compatible),
            span: connect.span,
        };
        own.unit(
            &verdict,
            Some(&Type::Bool),
            Reader::Constraint.written_in(written.braces_of),
            diagnostics,
            sink,
        )
    });
    let connector = connect
        .connector_type
        .as_deref()
        .and_then(|name| connector(connect, name, written, own, diagnostics, sink));
    let [left, right] = ends.map(Resolution::into_end);
    Lowered {
        connection: Connection {
            index: written.index,
            left,
            operator: connect.operator,
            right,
            connector,
            port_mappings: connect
                .port_mappings
                .iter()
                .map(|(from, to)| (identifier(from), identifier(to)))
                .collect(),
            aligns,
        },
        unit,
    }
}

/// The connector `name` the typed connect `connect` makes, its arguments
/// typed by the connector's parameters; `None`, reported, where `name`
/// binds no definition.
fn connector(
    connect: &ConnectDecl,
    name: &str,
    written: &ConnectWritten<'_, '_>,
    own: Option<&UnitScope<'_, '_>>,
    diagnostics: &mut Vec<Diagnostic>,
    sink: &mut UnitSink,
) -> Option<Connector> {
    let Some(target) = written.text.sub_target(name) else {
        diagnostics.push(
            Diagnostic::error(format!(
                "in `{}`: the connect's type `{name}` is no definition",
                written.declarer.name().as_str()
            ))
            .with_code(DiagnosticCode::UnknownSubStructure)
            .with_label(DiagnosticLabel::new(connect.span, "this connect")),
        );
        return None;
    };
    let parameter_type = |parameter: &str| {
        template_cell_type(target.template, parameter).filter(|ty| **ty != Type::Error)
    };
    let arguments = unit::call_arguments(
        &connect.params,
        name,
        own,
        parameter_type,
        diagnostics,
        sink,
    );
    Some(Connector {
        definition: target.name,
        arguments,
    })
}

/// What one end of a connect names.
enum Resolution<'e> {
    /// A port, with its declared direction where this output sees it.
    Port {
        end: ConnectEnd,
        direction: Option<PortDirection>,
    },
    /// An end whose shape this output does not read, or that it cannot
    /// resolve: checked by nothing here.
    Unread,
    /// A value held in a cell, named `root`.
    InCell { root: &'e str, span: SourceSpan },
    /// A root that names no member.
    NamesNothing { root: &'e str, span: SourceSpan },
    /// An end of a braces connect reached through the writer, at its
    /// member `root`.
    ThroughWriter { root: &'e str, span: SourceSpan },
}

impl Resolution<'_> {
    fn direction(&self) -> Option<PortDirection> {
        match self {
            Resolution::Port { direction, .. } => *direction,
            _ => None,
        }
    }

    fn into_end(self) -> Option<ConnectEnd> {
        match self {
            Resolution::Port { end, .. } => Some(end),
            _ => None,
        }
    }
}

/// An end's written shape: `p`, `self.p`, `s.p`, `s[i].p` or `s["k"].p`,
/// each also through `self`.
struct EndShape<'e> {
    through_self: bool,
    root: &'e str,
    element: Option<PathElement>,
    /// The port of the sub or element `root` names; `None` where `root` is
    /// the port itself.
    port: Option<&'e str>,
}

fn shape(expr: &Expr) -> Option<EndShape<'_>> {
    match &expr.kind {
        ExprKind::Ident(name) if name != SELF => Some(EndShape {
            through_self: false,
            root: name,
            element: None,
            port: None,
        }),
        ExprKind::MemberAccess { object, member } if is_self(object) => Some(EndShape {
            through_self: true,
            root: member,
            element: None,
            port: None,
        }),
        ExprKind::MemberAccess { object, member } => {
            let (through_self, root, element) = place_shape(object)?;
            Some(EndShape {
                through_self,
                root,
                element,
                port: Some(member),
            })
        }
        _ => None,
    }
}

/// `s`, `self.s`, `s[i]` or `self.s[i]`: whether it is reached through
/// `self`, the member it names, and its element.
fn place_shape(expr: &Expr) -> Option<(bool, &str, Option<PathElement>)> {
    match &expr.kind {
        ExprKind::Ident(name) if name != SELF => Some((false, name, None)),
        ExprKind::MemberAccess { object, member } if is_self(object) => Some((true, member, None)),
        ExprKind::IndexAccess { object, index } => match place_shape(object)? {
            (through_self, root, None) => Some((through_self, root, Some(element(index)?))),
            _ => None,
        },
        _ => None,
    }
}

fn element(index: &Expr) -> Option<PathElement> {
    match &index.kind {
        ExprKind::NumberLiteral {
            value,
            is_real: false,
        } if *value >= 0.0 && value.fract() == 0.0 => Some(PathElement::Index(*value as u64)),
        ExprKind::StringLiteral(key) => Some(PathElement::Key(PathKey::new(key.as_str()))),
        _ => None,
    }
}

fn is_self(expr: &Expr) -> bool {
    matches!(&expr.kind, ExprKind::Ident(name) if name == SELF)
}

fn is_selector(expr: &Expr) -> bool {
    matches!(expr.kind, ExprKind::AdHocSelector { .. })
}

/// What the end `expr`, written in the table about `place`'s instance, a
/// sub's braces when `in_braces`, names.
fn resolved<'e>(expr: &'e Expr, place: &Place<'_, '_>, in_braces: bool) -> Resolution<'e> {
    let Some(shape) = shape(expr) else {
        return Resolution::Unread;
    };
    if shape.through_self && in_braces {
        return Resolution::ThroughWriter {
            root: shape.root,
            span: expr.span,
        };
    }
    let template = place.template;
    let sub = template
        .sub_components
        .iter()
        .find(|sub| sub.name == shape.root);
    let own_port = template.ports.iter().find(|port| port.name == shape.root);
    match (shape.port, own_port, sub) {
        (None, Some(port), _) => Resolution::Port {
            end: ConnectEnd {
                at: EndAt::Own,
                port: identifier(&port.name),
            },
            direction: Some(port.direction),
        },
        (Some(port), _, Some(sub)) => Resolution::Port {
            direction: sub_target(place, sub).and_then(|target| port_direction(target, port)),
            end: ConnectEnd {
                at: match shape.element {
                    None => EndAt::Sub(identifier(shape.root)),
                    Some(element) => EndAt::Element(identifier(shape.root), element),
                },
                port: identifier(port),
            },
        },
        (_, Some(_), _) | (None, None, Some(_)) => Resolution::Unread,
        (_, None, None) if template_cell_type(template, shape.root).is_some() => {
            Resolution::InCell {
                root: shape.root,
                span: expr.span,
            }
        }
        (_, None, None) => Resolution::NamesNothing {
            root: shape.root,
            span: expr.span,
        },
    }
}

/// The template of the definition `sub` instantiates, or a keyed sub's
/// element, resolved in `place`'s module.
fn sub_target<'m>(
    place: &Place<'_, 'm>,
    sub: &reify_compiler::SubComponentDecl,
) -> Option<&'m TopologyTemplate> {
    let written = match sub.type_args.first() {
        Some(Type::StructureRef(element)) => element.as_str(),
        _ => sub.structure_name.as_str(),
    };
    place
        .module
        .sub_target(written)
        .or_else(|| place.module.sub_target(&sub.structure_name))
        .map(|target| target.template)
}

fn port_direction(template: &TopologyTemplate, port: &str) -> Option<PortDirection> {
    template
        .ports
        .iter()
        .find(|declared| declared.name == port)
        .map(|declared| declared.direction)
}

/// The errors `ends` give, as `written` places them: the ends held in cells
/// in one diagnostic, then one per end that names nothing or is reached
/// through the writer.
fn refusals(ends: &[Resolution<'_>; 2], written: &ConnectWritten<'_, '_>) -> Vec<Diagnostic> {
    let mut found = Vec::new();
    let in_cells: Vec<(&str, SourceSpan)> = ends
        .iter()
        .filter_map(|end| match end {
            Resolution::InCell { root, span } => Some((*root, *span)),
            _ => None,
        })
        .collect();
    if !in_cells.is_empty() {
        found.push(held_in_cells(&in_cells));
    }
    for end in ends {
        match end {
            Resolution::NamesNothing { root, span } => found.push(
                Diagnostic::error(format!(
                    "in `{}`: a connect end names `{root}`, which is no member",
                    written.declarer.name().as_str()
                ))
                .with_code(DiagnosticCode::StructureMemberNotFound)
                .with_label(DiagnosticLabel::new(*span, "this end")),
            ),
            Resolution::ThroughWriter { root, span } => {
                let sub = written.braces_of.unwrap_or_default();
                found.push(
                    Diagnostic::error(format!(
                        "a connect written in the braces of `{sub}` must join ports of `{sub}` \
                         or of its subs or elements; `self.{root}` is reached through `self`; \
                         write the connect in `{}`",
                        written.declarer.name().as_str()
                    ))
                    .with_code(DiagnosticCode::ConnectEndOutsideDeclarer)
                    .with_label(DiagnosticLabel::new(*span, "this end")),
                );
            }
            Resolution::Port { .. } | Resolution::Unread | Resolution::InCell { .. } => {}
        }
    }
    found
}

/// The one error for a connect whose ends `in_cells`, each a root and where
/// it is written, are values held in cells.
fn held_in_cells(in_cells: &[(&str, SourceSpan)]) -> Diagnostic {
    let named: Vec<String> = in_cells
        .iter()
        .map(|(root, _)| format!("`{root}`"))
        .collect();
    let what = match named.as_slice() {
        [one] => format!("{one} is a value held in a cell, write it as a sub"),
        [first @ .., last] => format!(
            "{} and {last} are values held in cells, write them as subs",
            first.join(", ")
        ),
        [] => unreachable!("called with at least one end"),
    };
    let diagnostic = Diagnostic::error(format!(
        "a connect end must be a port of this instance or of one of its subs or elements; {what}"
    ))
    .with_code(DiagnosticCode::ConnectEndNotAPlace);
    in_cells.iter().fold(diagnostic, |diagnostic, (_, span)| {
        diagnostic.with_label(DiagnosticLabel::new(*span, "a value held in a cell"))
    })
}

/// Whether the declared directions `left` and `right` suit `operator`:
/// reify-compiler's `directions_compatible`, its operator dispatch.
fn directions_compatible(left: PortDirection, operator: ConnectOp, right: PortDirection) -> bool {
    match operator {
        ConnectOp::Forward => is_forward_compatible(left, right),
        ConnectOp::Reverse => is_forward_compatible(right, left),
        ConnectOp::Bidirectional => left == PortDirection::Bidi && right == PortDirection::Bidi,
    }
}

/// Whether a port of direction `source` may feed one of direction `dest`:
/// reify-compiler's `is_forward_compatible`.
fn is_forward_compatible(source: PortDirection, dest: PortDirection) -> bool {
    use PortDirection::{Bidi, In, Out};
    matches!(
        (source, dest),
        (Out, In) | (Out, Bidi) | (Bidi, In) | (Bidi, Bidi) | (Bidi, Out) | (In, Bidi)
    )
}
