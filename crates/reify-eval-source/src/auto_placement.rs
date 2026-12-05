//! Where an `auto` may be written (design 6.3 rule 2): an unknown exists
//! whenever its declaration does, so an `auto` is written only where
//! evaluation reaches it exactly once. One written in an arm of an `if` or a
//! `match`, a lambda, a function body or a quantifier's body, a forall
//! block's constraint included, is `AutoNotEvaluatedOnce`, naming the
//! innermost of those enclosing it; a `let` with no written type whose value
//! is `auto` is `UntypedAutoLet`. A member-level `where` block or `match`
//! group is a guard, not an arm: what it holds is there or not as a whole.
//! A sub's braces members are judged as they are lowered ([`crate::braces`]),
//! so this walk passes them by.

use reify_ast::{
    ConnectDecl, ConstraintDecl, ConstraintInstDecl, Declaration, Expr, ExprKind, FnDef,
    ForallConnectBody, ForallConstraintBody, LetDecl, MemberDecl, SubDecl, WhereClause,
};
use reify_core::{Diagnostic, DiagnosticCode, DiagnosticLabel};

use crate::expression_children::children;
use crate::group::held_branches;
use crate::module_context::identifier;
use crate::table_reads::UnlistedUnknown;

/// Whether `expr` is an `auto` and nothing more.
pub(crate) fn is_auto(expr: &Expr) -> bool {
    matches!(expr.kind, ExprKind::Auto { .. })
}

/// The coded error of each `auto` the declarations of one module write
/// where evaluation may skip or repeat it, and of each `let` with no written
/// type whose value is `auto`, in source order.
pub(crate) fn rejections(declarations: &[Declaration]) -> Vec<Diagnostic> {
    let mut walk = Walk::default();
    for declaration in declarations {
        match declaration {
            Declaration::Structure(def) => walk.members(&def.members),
            Declaration::Occurrence(def) => walk.members(&def.members),
            Declaration::Trait(def) => walk.members(&def.members),
            Declaration::Function(function) => walk.function(function),
            _ => {}
        }
    }
    walk.found
}

/// The unknowns the members `members`, their groups' branches included,
/// write where an instance's `problem` cannot list them yet: an `auto`
/// written as a connector's parameter, or as a sub's placement.
pub(crate) fn unlisted(members: &[MemberDecl]) -> Vec<UnlistedUnknown> {
    let mut found = Vec::new();
    for decl in members {
        match decl {
            MemberDecl::Connect(connect) => found.extend(connector_autos(connect)),
            MemberDecl::ForallConnect(forall) => {
                if let ForallConnectBody::Connect(connect) = &forall.body {
                    found.extend(connector_autos(connect));
                }
            }
            MemberDecl::Sub(sub) if sub.pose_expr.as_ref().is_some_and(is_auto) => {
                found.push(UnlistedUnknown::Placement {
                    sub: identifier(&sub.name),
                });
            }
            _ => {}
        }
        for branch in held_branches(decl) {
            found.extend(unlisted(branch));
        }
    }
    found
}

fn connector_autos(connect: &ConnectDecl) -> impl Iterator<Item = UnlistedUnknown> + '_ {
    connect
        .params
        .iter()
        .filter(|(_, value)| is_auto(value))
        .map(|(parameter, _)| UnlistedUnknown::ConnectorParameter {
            parameter: identifier(parameter),
        })
}

/// What evaluation may skip or repeat: the innermost such construct
/// enclosing an `auto`.
#[derive(Debug, Clone, Copy)]
enum Place {
    IfArm,
    MatchArm,
    Lambda,
    FunctionBody,
    QuantifierBody,
}

impl Place {
    fn named(self) -> &'static str {
        match self {
            Place::IfArm => "an arm of an `if`",
            Place::MatchArm => "an arm of a `match`",
            Place::Lambda => "a lambda",
            Place::FunctionBody => "a function body",
            Place::QuantifierBody => "a quantifier's body",
        }
    }

    fn fix(self) -> &'static str {
        match self {
            Place::Lambda | Place::FunctionBody => {
                "write `let u : Length = auto` outside it and pass `u` in"
            }
            Place::IfArm | Place::MatchArm | Place::QuantifierBody => {
                "put the member under `where`, or use a collection"
            }
        }
    }
}

#[derive(Default)]
struct Walk {
    found: Vec<Diagnostic>,
}

impl Walk {
    fn members(&mut self, members: &[MemberDecl]) {
        for member in members {
            self.member(member);
        }
    }

    /// The member `decl`, written in a definition's own text, a group's
    /// branches and a port's or sketch's members included.
    fn member(&mut self, decl: &MemberDecl) {
        match decl {
            MemberDecl::Param(param) => {
                self.expressions(param.default.as_ref(), None);
                self.guard(param.where_clause.as_ref(), None);
            }
            MemberDecl::Let(binding) => self.binding(binding),
            MemberDecl::Constraint(constraint) => self.constraint(constraint, None),
            MemberDecl::ConstraintInst(applied) => self.applied(applied, None),
            MemberDecl::PurposeApplication(applied) => {
                self.expressions(&applied.args, None);
                self.guard(applied.where_clause.as_ref(), None);
            }
            MemberDecl::Minimize(objective) => {
                self.expression(&objective.expr, None);
                self.guard(objective.where_clause.as_ref(), None);
            }
            MemberDecl::Maximize(objective) => {
                self.expression(&objective.expr, None);
                self.guard(objective.where_clause.as_ref(), None);
            }
            MemberDecl::Sub(sub) => self.sub(sub),
            MemberDecl::GuardedGroup(group) => {
                self.expression(&group.condition, None);
                self.members(&group.members);
                self.members(&group.else_members);
            }
            MemberDecl::MatchArmDeclGroup(group) => {
                self.expression(&group.discriminant, None);
                for arm in &group.arms {
                    self.member(&arm.member);
                }
            }
            MemberDecl::Fn(function) => self.function(function),
            MemberDecl::Port(port) => {
                self.expressions(port.frame_expr.as_ref(), None);
                self.guard(port.where_clause.as_ref(), None);
                self.members(&port.members);
            }
            MemberDecl::Connect(connect) => self.connect(connect, None),
            MemberDecl::Chain(chain) => self.expressions(&chain.elements, None),
            MemberDecl::Relate(relate) => self.expressions(&relate.relations, None),
            MemberDecl::ForallConnect(forall) => {
                self.expression(&forall.collection, None);
                let body = Some(Place::QuantifierBody);
                match &forall.body {
                    ForallConnectBody::Connect(connect) => self.connect(connect, body),
                    ForallConnectBody::Chain(chain) => self.expressions(&chain.elements, body),
                }
            }
            MemberDecl::ForallConstraint(forall) => {
                self.expression(&forall.collection, None);
                let body = Some(Place::QuantifierBody);
                match &forall.body {
                    ForallConstraintBody::Constraint(constraint) => {
                        self.constraint(constraint, body);
                    }
                    ForallConstraintBody::Instantiation(applied) => self.applied(applied, body),
                }
            }
            MemberDecl::Sketch(sketch) => self.members(&sketch.members),
            MemberDecl::MetaBlock(_) | MemberDecl::AssociatedType(_) => {}
        }
    }

    /// A `let`: its value, which with no written type may not be `auto`,
    /// and its guard.
    fn binding(&mut self, binding: &LetDecl) {
        if binding.type_expr.is_none() && is_auto(&binding.value) {
            self.found.push(untyped_auto_let(binding));
        }
        self.expression(&binding.value, None);
        self.guard(binding.where_clause.as_ref(), None);
    }

    /// A sub's call-form arguments, its braces' assignments and its keyed
    /// entries' assignments, each with its guard, and its own guard,
    /// placement and index domain. Its braces' other members are judged
    /// where they are lowered.
    fn sub(&mut self, sub: &SubDecl) {
        for (_, value) in &sub.args {
            self.expression(value, None);
        }
        let assignments = sub.guarded_spec_param_overrides().chain(
            sub.keyed_members
                .iter()
                .flat_map(|entry| entry.guarded_param_overrides()),
        );
        for (_, value, guard) in assignments {
            self.expression(value, None);
            self.guard(guard, None);
        }
        self.guard(sub.where_clause.as_ref(), None);
        self.expressions(sub.pose_expr.as_ref(), None);
        self.expressions(sub.index_domain.as_ref(), None);
        self.expressions(&sub.relate_relations, None);
    }

    /// A function's parameters' defaults and its body, each evaluated once
    /// per call.
    fn function(&mut self, function: &FnDef) {
        let body = Some(Place::FunctionBody);
        for parameter in &function.params {
            self.expressions(parameter.default.as_ref(), body);
        }
        if let Some(written) = &function.body {
            for binding in &written.let_bindings {
                self.expression(&binding.value, body);
                self.guard(binding.where_clause.as_ref(), body);
            }
            self.expression(&written.result_expr, body);
        }
    }

    fn constraint(&mut self, constraint: &ConstraintDecl, place: Option<Place>) {
        self.expression(&constraint.expr, place);
        self.guard(constraint.where_clause.as_ref(), place);
    }

    fn applied(&mut self, applied: &ConstraintInstDecl, place: Option<Place>) {
        for (_, value) in &applied.args {
            self.expression(value, place);
        }
        self.guard(applied.where_clause.as_ref(), place);
    }

    fn connect(&mut self, connect: &ConnectDecl, place: Option<Place>) {
        self.expression(&connect.left.expr, place);
        self.expression(&connect.right.expr, place);
        for (_, value) in &connect.params {
            self.expression(value, place);
        }
    }

    fn guard(&mut self, clause: Option<&WhereClause>, place: Option<Place>) {
        if let Some(clause) = clause {
            self.expression(&clause.condition, place);
        }
    }

    fn expressions<'e>(
        &mut self,
        written: impl IntoIterator<Item = &'e Expr>,
        place: Option<Place>,
    ) {
        for expr in written {
            self.expression(expr, place);
        }
    }

    /// `expr`, written in `place`, or where it is evaluated once for `None`,
    /// and every expression inside it.
    fn expression(&mut self, expr: &Expr, place: Option<Place>) {
        if let Some(place) = place.filter(|_| is_auto(expr)) {
            self.found.push(not_evaluated_once(place, expr));
        }
        for (inside, place) in inside(expr, place) {
            self.expression(inside, place);
        }
    }
}

/// The expressions directly inside `expr`, written in `place`, each with
/// the place it is written in: an arm, a lambda's body or a quantifier's
/// predicate is a place of its own, and anything else is where `expr` is.
fn inside(expr: &Expr, place: Option<Place>) -> Vec<(&Expr, Option<Place>)> {
    match &expr.kind {
        ExprKind::Conditional {
            condition,
            then_branch,
            else_branch,
        } => vec![
            (&**condition, place),
            (&**then_branch, Some(Place::IfArm)),
            (&**else_branch, Some(Place::IfArm)),
        ],
        ExprKind::Match { discriminant, arms } => std::iter::once((&**discriminant, place))
            .chain(arms.iter().map(|arm| (&arm.body, Some(Place::MatchArm))))
            .collect(),
        ExprKind::Lambda { body, .. } => vec![(&**body, Some(Place::Lambda))],
        ExprKind::Quantifier {
            collection,
            predicate,
            ..
        } => vec![
            (&**collection, place),
            (&**predicate, Some(Place::QuantifierBody)),
        ],
        _ => children(expr)
            .into_iter()
            .map(|inside| (inside, place))
            .collect(),
    }
}

fn not_evaluated_once(place: Place, auto: &Expr) -> Diagnostic {
    Diagnostic::error(format!("`auto` inside {}; {}", place.named(), place.fix()))
        .with_code(DiagnosticCode::AutoNotEvaluatedOnce)
        .with_label(DiagnosticLabel::new(
            auto.span,
            "evaluation may skip or repeat this unknown",
        ))
}

fn untyped_auto_let(binding: &LetDecl) -> Diagnostic {
    let name = &binding.name;
    Diagnostic::error(format!(
        "`let {name} = auto` needs a type, as in `let {name} : Length = auto`"
    ))
    .with_code(DiagnosticCode::UntypedAutoLet)
    .with_label(DiagnosticLabel::new(
        binding.value.span,
        "an unknown with no type written",
    ))
}
