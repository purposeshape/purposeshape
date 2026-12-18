//! A `connect` (PRD 5.2, design Part 10): its ends, resolved against the
//! names of the table it is written in, its operator, its connector, and
//! the one verdict it gives, a `Bool` literal of whether the ends' declared
//! directions suit the operator. A mismatch is that verdict violated, not a
//! compile error.
//!
//! An end is a port of the instance the table is about, or of one of its
//! subs or elements (design decision 9). In a definition that instance is
//! the definition's own, and `self.p` is `p` written the long way; in a
//! sub's braces it is the sub's (PRD 5.7), read against the braces' `let`s
//! and then the sub's definition, so an end reached through the writer,
//! `self`, names a sibling of the sub and is refused (PRD 15 item 7).
//!
//! The direction rule is a copy of reify-compiler's `connect.rs`
//! (`is_forward_compatible`, and the operator dispatch of
//! `directions_compatible`), which that crate keeps `pub(crate)`; PRD
//! section 16 records the copy and the task that removes it. A direction
//! counts as compatible only where an end is an ad-hoc selector, where a
//! sub's target does not resolve here, or where the definitions a sub is
//! written with (a `match`'s arms, a group's branches) disagree on it, as
//! the existing compile's arm intersection does. Every other end that is
//! no port is refused: one whose targets all resolve and lack the port;
//! one of no shape a port's path has (`s.t.p`, a call, a literal, an
//! element with no literal index, an element of an own port); and one that
//! names no one place of its sub (an element of a single sub, a collection
//! with no element, a key on a list, a position on a keyed sub, a key a
//! keyed sub does not write). A position past a list's count is known only
//! when the list is evaluated, and is checked by nothing here.

use reify_ast::{ConnectDecl, ConnectOp, Expr, ExprKind};
use reify_compiler::{CompiledPort, SubComponentDecl, TopologyTemplate};
use reify_core::{
    DefinitionName, Diagnostic, DiagnosticCode, DiagnosticLabel, PathElement, PathKey, PathName,
    PortDirection, SourceSpan, Type,
};

use crate::definition_scope::{declares, template_cell_type};
use crate::module_context::{ModuleContext, SubTarget, identifier};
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
    /// place: an ad-hoc selector, an end this output reported, or any end of
    /// a connect lowered with no place to resolve it in.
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
    /// The braces it is written in; `None` in a definition's own table.
    pub(crate) braces: Option<InBraces<'a>>,
    /// The definition whose text writes it.
    pub(crate) declarer: &'a DefinitionName,
}

/// The braces of a sub, as a connect written in them reads its ends.
pub(crate) struct InBraces<'a> {
    /// The sub whose braces they are, or the collection whose entry's they
    /// are.
    pub(crate) sub: &'a str,
    /// The name of each `let` they write, a value held in a cell of the
    /// sub's instance.
    pub(crate) lets: &'a [&'a str],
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
    let braces = written.braces.as_ref();
    let ends = [&connect.left.expr, &connect.right.expr].map(|expr| match written.place {
        Some(place) if !is_selector(expr) => resolved(expr, place, braces),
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
            Reader::Constraint.written_in(braces.map(|braces| braces.sub)),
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
    /// A port, with its declared direction where this output sees it: an own
    /// port's always, and a sub's where every definition the sub is written
    /// with resolves and declares the port with one direction.
    Port {
        end: ConnectEnd,
        direction: Option<PortDirection>,
    },
    /// An ad-hoc selector, or any end of a connect lowered with no place to
    /// resolve it in: checked by nothing here.
    Unread,
    /// An end of no shape a port's path has: a port of a sub's sub
    /// (`s.t.p`, design decision 9), a call or a literal, or an element
    /// whose index is no literal.
    NoPortPath { span: SourceSpan },
    /// A value held in a cell, named `root`: a cell of the instance's
    /// definition, or a `let` of the braces the connect is written in.
    InCell { root: &'e str, span: SourceSpan },
    /// A root that names no member of the table's own definition.
    NamesNothing { root: &'e str, span: SourceSpan },
    /// A root, written in the braces of the sub `sub`, that names neither a
    /// `let` of the braces nor a member of the sub's definition
    /// `definition`.
    NamesNothingInBraces {
        sub: &'e str,
        definition: &'e str,
        root: &'e str,
        span: SourceSpan,
    },
    /// An end written in the braces of the sub `sub` and reached through
    /// the writer, at its member `root`.
    ThroughWriter {
        sub: &'e str,
        root: &'e str,
        span: SourceSpan,
    },
    /// A place, or a member of one, that is not a port.
    NotAPort {
        end: EndShape<'e>,
        is: NonPort<'e>,
        span: SourceSpan,
    },
    /// An end whose element, or lack of one, names no one place of the sub
    /// `sub`, as `sub`'s first writing names its places.
    NoOnePlace {
        end: EndShape<'e>,
        sub: &'e SubComponentDecl,
        span: SourceSpan,
    },
    /// An end `s.m` whose member `member` none of the definitions the sub
    /// `s` is written with, all resolved, declares.
    Undeclared {
        end: EndShape<'e>,
        member: &'e str,
        definitions: Vec<DefinitionName>,
        span: SourceSpan,
    },
}

/// What an end that is no port names instead.
enum NonPort<'e> {
    /// A sub, or an element of one, written without its port.
    Place,
    /// A member of the instance's own port `port`.
    PortMember { port: &'e str },
    /// An element of the instance's own port `port`.
    PortElement { port: &'e str },
    /// A member of a sub's definition `definition` that is not a port.
    DefinitionMember { definition: DefinitionName },
    /// A member of the instance that is neither port, sub nor cell: a
    /// realization, or a match group of no cell.
    OwnMember,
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

/// An end's written shape: `p`, `s`, `s[i]`, `s["k"]`, or any of those
/// followed by `.p`, each also through `self`.
struct EndShape<'e> {
    through_self: bool,
    root: &'e str,
    element: Option<PathElement>,
    /// The member written after the place `root` names; `None` where the
    /// end is `root`, or its element, itself.
    port: Option<&'e str>,
}

impl EndShape<'_> {
    fn at(&self) -> EndAt {
        match &self.element {
            None => EndAt::Sub(identifier(self.root)),
            Some(element) => EndAt::Element(identifier(self.root), element.clone()),
        }
    }
}

impl std::fmt::Display for EndShape<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.through_self {
            write!(f, "{SELF}.")?;
        }
        f.write_str(self.root)?;
        match &self.element {
            None => {}
            Some(PathElement::Index(index)) => write!(f, "[{index}]")?,
            Some(PathElement::Key(key)) => write!(f, "[{:?}]", key.as_str())?,
            Some(element @ PathElement::SetMember(_)) => write!(f, "{element}")?,
        }
        match self.port {
            None => Ok(()),
            Some(port) => write!(f, ".{port}"),
        }
    }
}

fn shape(expr: &Expr) -> Option<EndShape<'_>> {
    let (place, port) = match &expr.kind {
        ExprKind::MemberAccess { object, member } if !is_self(object) => {
            (&**object, Some(member.as_str()))
        }
        _ => (expr, None),
    };
    let (through_self, root, element) = place_shape(place)?;
    Some(EndShape {
        through_self,
        root,
        element,
        port,
    })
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

/// What the end `expr`, written in the table about `place`'s instance, in
/// `braces` when given, names.
fn resolved<'e>(
    expr: &'e Expr,
    place: &'e Place<'_, '_>,
    braces: Option<&'e InBraces<'_>>,
) -> Resolution<'e> {
    let span = expr.span;
    let Some(end) = shape(expr) else {
        return Resolution::NoPortPath { span };
    };
    let template = place.template;
    let root = end.root;
    if let Some(braces) = braces {
        if end.through_self {
            return Resolution::ThroughWriter {
                sub: braces.sub,
                root,
                span,
            };
        }
        if braces.lets.contains(&root) {
            return Resolution::InCell { root, span };
        }
    }
    if let Some(port) = template.ports.iter().find(|port| port.name == root) {
        return own_port_end(end, port, span);
    }
    let subs: Vec<&SubComponentDecl> = template
        .sub_components
        .iter()
        .filter(|sub| sub.name == root)
        .collect();
    if !subs.is_empty() {
        return sub_end(end, &subs, place, span);
    }
    if template_cell_type(template, root).is_some() {
        return Resolution::InCell { root, span };
    }
    if declares(template, root) {
        return Resolution::NotAPort {
            end,
            is: NonPort::OwnMember,
            span,
        };
    }
    match braces {
        None => Resolution::NamesNothing { root, span },
        Some(braces) => Resolution::NamesNothingInBraces {
            sub: braces.sub,
            definition: &template.name,
            root,
            span,
        },
    }
}

/// The end `end`, rooted at the instance's own port `port`: the port when
/// written bare, refused when it names an element or a member of the port.
fn own_port_end<'e>(end: EndShape<'e>, port: &CompiledPort, span: SourceSpan) -> Resolution<'e> {
    match (&end.element, end.port) {
        (Some(_), _) => Resolution::NotAPort {
            is: NonPort::PortElement { port: end.root },
            end,
            span,
        },
        (None, None) => Resolution::Port {
            end: ConnectEnd {
                at: EndAt::Own,
                port: identifier(&port.name),
            },
            direction: Some(port.direction),
        },
        (None, Some(_)) => Resolution::NotAPort {
            is: NonPort::PortMember { port: end.root },
            end,
            span,
        },
    }
}

/// The end `end`, rooted at a sub written once for each of `subs`: refused
/// when it names one place of none of them; then a port when any of their
/// definitions declares it, unchecked when one does not resolve, and
/// otherwise refused.
fn sub_end<'e>(
    end: EndShape<'e>,
    subs: &[&'e SubComponentDecl],
    place: &Place<'_, '_>,
    span: SourceSpan,
) -> Resolution<'e> {
    let element = end.element.as_ref();
    if let [first, ..] = subs
        && !subs.iter().any(|sub| names_one_place(sub, element))
    {
        return Resolution::NoOnePlace {
            end,
            sub: first,
            span,
        };
    }
    let Some(port) = end.port else {
        return Resolution::NotAPort {
            end,
            is: NonPort::Place,
            span,
        };
    };
    let targets: Vec<Option<SubTarget<'_>>> =
        subs.iter().map(|sub| sub_target(place, sub)).collect();
    let directions: Vec<Option<PortDirection>> = targets
        .iter()
        .map(|target| {
            target
                .as_ref()
                .and_then(|target| port_direction(target.template, port))
        })
        .collect();
    let unresolved = targets.iter().any(Option::is_none);
    if directions.iter().any(Option::is_some) || unresolved {
        return Resolution::Port {
            direction: agreed(&directions),
            end: ConnectEnd {
                at: end.at(),
                port: identifier(port),
            },
        };
    }
    let resolved: Vec<SubTarget<'_>> = targets.into_iter().flatten().collect();
    match resolved
        .iter()
        .find(|target| declares(target.template, port))
    {
        Some(target) => Resolution::NotAPort {
            end,
            is: NonPort::DefinitionMember {
                definition: target.name.clone(),
            },
            span,
        },
        None => Resolution::Undeclared {
            end,
            member: port,
            definitions: distinct_names(resolved),
            span,
        },
    }
}

/// Whether `element`, written after the sub `sub`, names one place of it:
/// no element names a single sub, a position an element of a list, and a
/// key a keyed sub writes its entry. A set's member names no sub's place.
fn names_one_place(sub: &SubComponentDecl, element: Option<&PathElement>) -> bool {
    match element {
        None => !sub.is_collection && sub.keyed_members.is_empty(),
        Some(PathElement::Index(_)) => sub.is_collection,
        Some(PathElement::Key(key)) => sub
            .keyed_members
            .iter()
            .any(|written| written.0 == key.as_str()),
        Some(PathElement::SetMember(_)) => false,
    }
}

/// How the sub `sub` names its places, in words.
fn places_of(sub: &SubComponentDecl) -> String {
    let name = &sub.name;
    if sub.is_collection {
        format!("`{name}` is a list, whose elements are named by position, as `{name}[0]`")
    } else if sub.keyed_members.is_empty() {
        format!("`{name}` is a single sub, which has no elements")
    } else {
        let keys: Vec<String> = sub
            .keyed_members
            .iter()
            .map(|key| format!("{:?}", key.0))
            .collect();
        format!("`{name}` is keyed, with the entries {}", keys.join(", "))
    }
}

/// The one direction every entry of `directions` declares; `None` when any
/// is unseen or two differ.
fn agreed(directions: &[Option<PortDirection>]) -> Option<PortDirection> {
    let (first, rest) = directions.split_first()?;
    rest.iter()
        .all(|direction| direction == first)
        .then_some(*first)
        .flatten()
}

fn distinct_names(targets: Vec<SubTarget<'_>>) -> Vec<DefinitionName> {
    let mut names: Vec<DefinitionName> = Vec::new();
    for target in targets {
        if !names.contains(&target.name) {
            names.push(target.name);
        }
    }
    names
}

/// The definition `sub` instantiates, or a keyed sub's element, resolved in
/// `place`'s module.
fn sub_target<'m>(place: &Place<'_, 'm>, sub: &SubComponentDecl) -> Option<SubTarget<'m>> {
    let written = match sub.type_args.first() {
        Some(Type::StructureRef(element)) => element.as_str(),
        _ => sub.structure_name.as_str(),
    };
    place
        .module
        .sub_target(written)
        .or_else(|| place.module.sub_target(&sub.structure_name))
}

fn port_direction(template: &TopologyTemplate, port: &str) -> Option<PortDirection> {
    template
        .ports
        .iter()
        .find(|declared| declared.name == port)
        .map(|declared| declared.direction)
}

/// The errors `ends` give, as `written` places them: the ends held in cells
/// in one diagnostic, then one per end that names nothing, is reached
/// through the writer, or is no port.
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
    found.extend(ends.iter().filter_map(|end| refusal(end, written)));
    found
}

/// The error the one end `end` gives on its own, if any.
fn refusal(end: &Resolution<'_>, written: &ConnectWritten<'_, '_>) -> Option<Diagnostic> {
    let declarer = written.declarer.name().as_str();
    let (message, code, span) = match end {
        Resolution::NamesNothing { root, span } => (
            format!("in `{declarer}`: a connect end names `{root}`, which is no member"),
            DiagnosticCode::StructureMemberNotFound,
            *span,
        ),
        Resolution::NamesNothingInBraces {
            sub,
            definition,
            root,
            span,
        } => (
            format!(
                "in the braces of `{sub}`: `{root}` is no member of `{definition}`; a connect in \
                 braces joins ports of `{sub}` or of its subs or elements"
            ),
            DiagnosticCode::StructureMemberNotFound,
            *span,
        ),
        Resolution::ThroughWriter { sub, root, span } => (
            format!(
                "a connect written in the braces of `{sub}` must join ports of `{sub}` or of its \
                 subs or elements; `self.{root}` is reached through `self`; write the connect in \
                 `{declarer}`"
            ),
            DiagnosticCode::ConnectEndOutsideDeclarer,
            *span,
        ),
        Resolution::NoPortPath { span } => (
            "a connect end must be a port of this instance or of one of its subs or \
             elements; this end is no path to such a port"
                .to_owned(),
            DiagnosticCode::ConnectEndNotAPort,
            *span,
        ),
        Resolution::NotAPort { end, is, span } => (
            format!(
                "a connect end must be a port of this instance or of one of its subs or \
                 elements; `{end}` is {}, not a port",
                what_it_is(end, is)
            ),
            DiagnosticCode::ConnectEndNotAPort,
            *span,
        ),
        Resolution::NoOnePlace { end, sub, span } => (
            format!(
                "a connect end must be a port of this instance or of one of its subs or \
                 elements; `{end}` names no one place: {}",
                places_of(sub)
            ),
            DiagnosticCode::ConnectEndNotAPort,
            *span,
        ),
        Resolution::Undeclared {
            end,
            member,
            definitions,
            span,
        } => (
            undeclared_message(declarer, end, member, definitions),
            DiagnosticCode::StructureMemberNotFound,
            *span,
        ),
        Resolution::Port { .. } | Resolution::Unread | Resolution::InCell { .. } => return None,
    };
    Some(
        Diagnostic::error(message)
            .with_code(code)
            .with_label(DiagnosticLabel::new(span, "this end")),
    )
}

/// What the end `end`, which `is` no port, names, in words.
fn what_it_is(end: &EndShape<'_>, is: &NonPort<'_>) -> String {
    match (is, &end.element) {
        (NonPort::Place, None) => "a sub".to_owned(),
        (NonPort::Place, Some(_)) => format!("an element of `{}`", end.root),
        (NonPort::PortMember { port }, _) => format!("a member of the port `{port}`"),
        (NonPort::PortElement { port }, _) => format!("an element of the port `{port}`"),
        (NonPort::DefinitionMember { definition }, _) => {
            format!("a member of `{}`", definition.name().as_str())
        }
        (NonPort::OwnMember, _) => "a member of this instance".to_owned(),
    }
}

/// The message for the end `end`, written in `declarer`, whose member
/// `member` none of its sub's `definitions` declares.
fn undeclared_message(
    declarer: &str,
    end: &EndShape<'_>,
    member: &str,
    definitions: &[DefinitionName],
) -> String {
    let sub = end.root;
    let named: Vec<String> = definitions
        .iter()
        .map(|definition| format!("`{}`", definition.name().as_str()))
        .collect();
    let which = match named.as_slice() {
        [one] => format!("which {one}, the definition of the sub `{sub}`, does not declare"),
        several => format!(
            "which none of {}, the definitions of the sub `{sub}`, declares",
            several.join(", ")
        ),
    };
    format!("in `{declarer}`: the connect end `{end}` names `{member}`, {which}")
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
