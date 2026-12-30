//! The six syntactic tests for a change of meaning, read over a file's parse:
//! the parser's own structure, so a comment or a string never meets one.

use std::collections::{BTreeMap, BTreeSet};

use reify_ast::{
    ColonBody, Declaration, Expr, ExprKind, FieldSource, FnDef, MatchPattern, MemberDecl,
    ParsedModule, SubDecl, SubForm, SubParamOverride, walk_all_member_bodies,
};
use reify_core::SourceSpan;

use crate::lines::line_of;

/// A syntactic test that a file's meaning may change on the second output.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum MeaningTest {
    Constrained,
    DeclaresFunction,
    ReflectiveQuery,
    BracesHoldMoreThanAssignments,
    BracesBareNameOfSubsDefinition,
    SubUnderGuard,
}

impl MeaningTest {
    /// The test, and the ruling it rests on.
    pub fn text(self) -> &'static str {
        match self {
            Self::Constrained => {
                "T1 (D3): a call of `constrained` or `partially_determined`, whose reading changes"
            }
            Self::DeclaresFunction => {
                "T2 (D10(d)): a `fn`, at top level or in a body; a function is entered whatever \
                 its arguments"
            }
            Self::ReflectiveQuery => {
                "T3 (design decision 11): `self.children`, `self.members` or `self.descendants`, \
                 which become the values of present members"
            }
            Self::BracesHoldMoreThanAssignments => {
                "T4 (5.7, what a sub's braces may hold): a sub's braces, either shape, holding a \
                 member, an assignment with a guard, or a keyed entry's guard, which the existing \
                 compile drops"
            }
            Self::BracesBareNameOfSubsDefinition => {
                "T5 (5.7: a bare name in the braces is the instance's own member first): an \
                 assignment in a sub's braces whose right side has a bare name the sub's \
                 definition declares"
            }
            Self::SubUnderGuard => {
                "T6 (5.7: a sub in a `where` block, and subs in the arms of a `match`, exist under \
                 their guards): a guarded sub, a sub in a `where` block's branch, or a sub in a \
                 `match` arm"
            }
        }
    }
}

/// Every test `parsed`, whose text is `text`, meets, with the 1-based lines
/// that meet it. `declared_names` gives the member names of the definition a
/// sub's written type names, when there is one.
pub fn meets(
    parsed: &ParsedModule,
    text: &str,
    declared_names: &dyn Fn(&str) -> Option<BTreeSet<String>>,
) -> Vec<(MeaningTest, Vec<usize>)> {
    let mut finder = Finder {
        text,
        declared_names,
        found: BTreeMap::new(),
    };
    for declaration in &parsed.declarations {
        finder.declaration(declaration);
    }
    finder
        .found
        .into_iter()
        .map(|(test, lines)| (test, lines.into_iter().collect()))
        .collect()
}

struct Finder<'t> {
    text: &'t str,
    declared_names: &'t dyn Fn(&str) -> Option<BTreeSet<String>>,
    found: BTreeMap<MeaningTest, BTreeSet<usize>>,
}

impl Finder<'_> {
    fn meet(&mut self, test: MeaningTest, span: SourceSpan) {
        if let Some(line) = line_of(self.text, span.start as usize) {
            self.found.entry(test).or_default().insert(line);
        }
    }

    /// Every expression `declaration` holds, outside its annotations.
    fn declaration(&mut self, declaration: &Declaration) {
        match declaration {
            Declaration::Structure(s) => self.body(&s.members),
            Declaration::Occurrence(o) => self.body(&o.members),
            Declaration::Trait(t) => self.body(&t.members),
            Declaration::Purpose(p) => {
                self.body(&p.members);
                for structure in &p.structures {
                    self.body(&structure.members);
                }
                self.exprs(p.defaults.iter().map(|default| &default.value));
            }
            Declaration::Function(f) => self.function(f),
            Declaration::Constraint(c) => {
                let defaults = c.params.iter().flat_map(|param| &param.default);
                self.exprs(defaults.chain(&c.predicates));
            }
            Declaration::Field(f) => match &f.source {
                FieldSource::Analytical { expr } | FieldSource::Composed { expr } => {
                    self.expr(expr);
                }
                FieldSource::Sampled { config } => self.exprs(config.iter().map(|(_, expr)| expr)),
                FieldSource::Imported { .. } => {}
            },
            Declaration::Joint(j) => {
                let defaults = j.params.iter().flat_map(|param| &param.default);
                let ranges = j.dof.iter().flat_map(|field| &field.range);
                self.exprs(defaults.chain(ranges).chain(&j.body));
            }
            Declaration::Default(d) => self.expr(&d.value),
            Declaration::Unit(u) => self.exprs(u.conversion.iter().chain(&u.offset)),
            Declaration::Import(_)
            | Declaration::Enum(_)
            | Declaration::TypeAlias(_)
            | Declaration::Module(_) => {}
        }
    }

    /// A definition's body: every member, in braces and under guards too.
    fn body(&mut self, members: &[MemberDecl]) {
        let under_guards = subs_under_guards(members);
        let mut all = Vec::new();
        walk_all_member_bodies(members, &mut |member| all.push(member));
        for member in all {
            member.for_each_direct_expr(&mut |expr| self.expr(expr));
            match member {
                MemberDecl::Fn(f) => self.function(f),
                MemberDecl::Sub(sub) => {
                    let guarded = sub.where_clause.is_some()
                        || under_guards.contains(&std::ptr::from_ref(sub));
                    self.sub(sub, guarded);
                }
                _ => {}
            }
        }
    }

    fn function(&mut self, f: &FnDef) {
        self.meet(MeaningTest::DeclaresFunction, f.span);
        for param in &f.params {
            param.default.iter().for_each(|expr| self.expr(expr));
        }
        if let Some(body) = &f.body {
            for binding in &body.let_bindings {
                self.expr(&binding.value);
            }
            self.expr(&body.result_expr);
        }
    }

    fn sub(&mut self, sub: &SubDecl, guarded: bool) {
        if guarded {
            self.meet(MeaningTest::SubUnderGuard, sub.span);
        }
        let SubForm::Colon {
            structure_name,
            body: Some(body),
            ..
        } = &sub.form
        else {
            return;
        };
        let (overrides, holds_members): (Vec<&SubParamOverride>, bool) = match body {
            ColonBody::Members { members, overrides } => {
                (overrides.iter().collect(), !members.is_empty())
            }
            ColonBody::Keyed(entries) => (
                entries.iter().flat_map(|e| &e.param_overrides).collect(),
                entries.iter().any(|e| !e.overrides.is_empty()),
            ),
        };
        let guards = overrides.iter().filter_map(|o| o.guard.as_ref());
        for guard in guards.clone() {
            self.expr(&guard.condition);
        }
        if holds_members || guards.count() > 0 {
            self.meet(MeaningTest::BracesHoldMoreThanAssignments, sub.span);
        }
        let assignments: Vec<&Expr> = overrides.iter().map(|o| &o.value).collect();
        if assignments.is_empty() {
            return;
        }
        let Some(declared) = (self.declared_names)(structure_name) else {
            return;
        };
        for value in assignments {
            let mut names = Vec::new();
            bare_names(value, &mut Vec::new(), &mut names);
            for name in names {
                if let ExprKind::Ident(ident) = &name.kind
                    && declared.contains(ident)
                {
                    self.meet(MeaningTest::BracesBareNameOfSubsDefinition, name.span);
                }
            }
        }
    }

    fn exprs<'e>(&mut self, exprs: impl IntoIterator<Item = &'e Expr>) {
        exprs.into_iter().for_each(|expr| self.expr(expr));
    }

    fn expr(&mut self, expr: &Expr) {
        match &expr.kind {
            ExprKind::FunctionCall { name, .. }
                if name == "constrained" || name == "partially_determined" =>
            {
                self.meet(MeaningTest::Constrained, expr.span);
            }
            ExprKind::MemberAccess { object, member }
                if matches!(&object.kind, ExprKind::Ident(name) if name == "self")
                    && matches!(member.as_str(), "children" | "members" | "descendants") =>
            {
                self.meet(MeaningTest::ReflectiveQuery, expr.span);
            }
            _ => {}
        }
        expr.for_each_child(&mut |child| self.expr(child));
    }
}

/// Every sub in a `where` block's branch or a `match` arm of `members`, at
/// any depth, by address.
fn subs_under_guards(members: &[MemberDecl]) -> BTreeSet<*const SubDecl> {
    let mut guarded_scopes: Vec<&[MemberDecl]> = Vec::new();
    walk_all_member_bodies(members, &mut |member| match member {
        MemberDecl::GuardedGroup(group) => {
            guarded_scopes.push(&group.members);
            guarded_scopes.push(&group.else_members);
        }
        MemberDecl::MatchArmDeclGroup(group) => {
            for arm in &group.arms {
                guarded_scopes.push(std::slice::from_ref(&*arm.member));
            }
        }
        _ => {}
    });
    let mut subs = BTreeSet::new();
    for scope in guarded_scopes {
        walk_all_member_bodies(scope, &mut |member| {
            if let MemberDecl::Sub(sub) = member {
                subs.insert(std::ptr::from_ref(sub));
            }
        });
    }
    subs
}

/// Every identifier of `expr` that is not `self` and not bound inside it,
/// pushed onto `names`; `bound` holds the binders in scope.
fn bare_names<'e>(expr: &'e Expr, bound: &mut Vec<String>, names: &mut Vec<&'e Expr>) {
    let depth = bound.len();
    match &expr.kind {
        ExprKind::Ident(name) => {
            if name != "self" && !bound.contains(name) {
                names.push(expr);
            }
        }
        ExprKind::Lambda { params, body } => {
            bound.extend(params.iter().map(|param| param.name.clone()));
            bare_names(body, bound, names);
        }
        ExprKind::Quantifier {
            variable,
            collection,
            predicate,
            ..
        } => {
            bare_names(collection, bound, names);
            bound.push(variable.clone());
            bare_names(predicate, bound, names);
        }
        ExprKind::Match { discriminant, arms } => {
            bare_names(discriminant, bound, names);
            for arm in arms {
                for pattern in &arm.patterns {
                    if let MatchPattern::VariantBind { binders, .. } = pattern {
                        bound.extend(binders.iter().map(|(_, binder)| binder.clone()));
                    }
                }
                bare_names(&arm.body, bound, names);
                bound.truncate(depth);
            }
        }
        _ => expr.for_each_child(&mut |child| bare_names(child, bound, names)),
    }
    bound.truncate(depth);
}
