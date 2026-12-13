//! The declarations of one name in one table, and the two compile errors
//! rule E gives them (docs/instance-kinds-design.md Part 15.1; PRD 5.7). A
//! name declared more than once is one member, so its declarations must give
//! one kind of member, else `OneNameDifferentMemberKinds`; and no two may be
//! written in the same context, else `OneNameDeclaredTwiceInOneContext`
//! (Leo's ruling, esc-10648-3). Declarations under different conditions
//! compile, and rule E chooses among them at run time.
//!
//! A declaration's context is the chain of guards it is written under,
//! outermost first: each enclosing group's guard with what the branch holding
//! it is written under, then its own trailing guard, read true. Two contexts
//! are the same when they are equally long and, element by element, the
//! conditions are equal and the guards are one: one written guard, its `k`,
//! or two whose units have equal content. So one block, one condition (the
//! whole chain, for nested guards) and no guard at all are each one context.
//! Guards with no unit, in braces this output builds no unit for or in a
//! port's body, are one only where they are one written guard; two written
//! alike are not compared.
//!
//! A namespace is a definition's or a purpose's own text, every branch
//! included, one sub's braces, whose members are the instance's children, or
//! one port's body. Each numbers its guards in a sequence of its own (see
//! [`crate::guard`]), so within one a guard's `k` names one written guard.
//! Only a table's own members of a kind that names one node are recorded: an
//! own member stands for an inherited one (spec 8.8 governs two traits'
//! declarations), a `fn` or an associated `type` may be overloaded, and a
//! rejected member carries its own report. The records travel beside a
//! lowered table and are checked once its units have content.

use std::collections::HashMap;

use reify_ast::MemberDecl;
use reify_core::{Diagnostic, DiagnosticCode, DiagnosticLabel, SourceSpan};

use crate::group::BranchCondition;
use crate::guard::Guard;
use crate::member_kind::MemberKind;
use crate::unit::Units;

/// The guards a declaration is written under, outermost first: each one, and
/// what the declaration is under it.
pub(crate) type Context = Vec<(Guard, BranchCondition)>;

/// Which text of a table a declaration is written in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct Namespace(u32);

impl Namespace {
    /// A definition's or a purpose's own text.
    pub(crate) const OWN: Self = Self(0);
}

/// One declaration of a name.
struct NameDeclaration {
    namespace: Namespace,
    name: String,
    kind: MemberKind,
    /// The form's word, as a report names it: `param`, `let`, `sub`, ...
    word: &'static str,
    span: SourceSpan,
    context: Context,
}

/// Every recorded declaration of one table, in table order.
#[derive(Default)]
pub(crate) struct RepeatedNames {
    declarations: Vec<NameDeclaration>,
    opened: u32,
}

impl RepeatedNames {
    /// A namespace of its own, for one sub's braces or one port's body.
    pub(crate) fn open(&mut self) -> Namespace {
        self.opened += 1;
        Namespace(self.opened)
    }

    /// Record `decl`, a table's own member named `name` of kind `kind`,
    /// written in `namespace` under `context`, if its kind names one node.
    pub(crate) fn record(
        &mut self,
        namespace: Namespace,
        name: &str,
        decl: &MemberDecl,
        kind: MemberKind,
        context: Context,
    ) {
        if !kind.names_one_node() {
            return;
        }
        let (word, span) = written_as(decl);
        self.declarations.push(NameDeclaration {
            namespace,
            name: name.to_string(),
            kind,
            word,
            span,
            context,
        });
    }

    /// Report what rule E rejects among the recorded declarations, whose
    /// guards' units are `units`: for each name of a namespace, a later
    /// declaration of a kind other than its first's, once per name; and each
    /// later declaration in the same context as an earlier one.
    pub(crate) fn check(&self, units: &Units, diagnostics: &mut Vec<Diagnostic>) {
        for declarations in self.by_name() {
            let [first, later @ ..] = declarations.as_slice() else {
                continue;
            };
            if let Some(other) = later.iter().find(|d| d.kind != first.kind) {
                diagnostics.push(different_kinds(first, other));
            }
            for (at, declaration) in declarations.iter().enumerate().skip(1) {
                let earlier = declarations[..at]
                    .iter()
                    .find(|e| same_context(&e.context, &declaration.context, units));
                if let Some(earlier) = earlier {
                    diagnostics.push(twice_in_one_context(earlier, declaration));
                }
            }
        }
    }

    /// The declarations of each name of each namespace, in table order, the
    /// names in the order first declared.
    fn by_name(&self) -> Vec<Vec<&NameDeclaration>> {
        let mut groups: Vec<Vec<&NameDeclaration>> = Vec::new();
        let mut index: HashMap<(Namespace, &str), usize> = HashMap::new();
        for declaration in &self.declarations {
            let key = (declaration.namespace, declaration.name.as_str());
            let at = *index.entry(key).or_insert_with(|| {
                groups.push(Vec::new());
                groups.len() - 1
            });
            groups[at].push(declaration);
        }
        groups
    }
}

/// Whether the contexts `a` and `b`, of one namespace, whose guards' units
/// are `units`, are the same.
fn same_context(a: &Context, b: &Context, units: &Units) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|((guard_a, under_a), (guard_b, under_b))| {
                under_a == under_b && same_guard(guard_a, guard_b, units)
            })
}

/// Whether `a` and `b`, guards at one depth of one namespace's contexts, are
/// one: one written guard, or two whose units have equal content.
fn same_guard(a: &Guard, b: &Guard, units: &Units) -> bool {
    a.index == b.index
        || match (a.unit, b.unit) {
            (Some(a), Some(b)) => units.get(a).content == units.get(b).content,
            _ => false,
        }
}

/// The word and the site of `decl`, a member of a kind that names one node.
fn written_as(decl: &MemberDecl) -> (&'static str, SourceSpan) {
    match decl {
        MemberDecl::Param(param) => ("param", param.span),
        MemberDecl::Let(binding) => ("let", binding.span),
        MemberDecl::Sub(sub) if sub.is_collection || !sub.keyed_members.is_empty() => {
            ("collection", sub.span)
        }
        MemberDecl::Sub(sub) => ("sub", sub.span),
        MemberDecl::Port(port) => ("port", port.span),
        MemberDecl::Sketch(sketch) => ("sketch", sketch.span),
        _ => panic!(
            "a member of a kind that names one node is a param, let, sub, port or sketch: {decl:?}"
        ),
    }
}

fn different_kinds(first: &NameDeclaration, later: &NameDeclaration) -> Diagnostic {
    let name = &first.name;
    Diagnostic::error(format!(
        "`{name}` is declared as a {} and as a {}; declarations of one name must give the same kind of member",
        first.word, later.word
    ))
    .with_code(DiagnosticCode::OneNameDifferentMemberKinds)
    .with_label(DiagnosticLabel::new(later.span, "declared again here"))
    .with_label(DiagnosticLabel::new(first.span, "first declared here"))
}

fn twice_in_one_context(earlier: &NameDeclaration, later: &NameDeclaration) -> Diagnostic {
    let name = &later.name;
    Diagnostic::error(format!(
        "`{name}` is declared twice under the same guards; declare it once, or under guards whose conditions differ"
    ))
    .with_code(DiagnosticCode::OneNameDeclaredTwiceInOneContext)
    .with_label(DiagnosticLabel::new(later.span, "declared again here"))
    .with_label(DiagnosticLabel::new(
        earlier.span,
        "declared earlier here, under the same guards",
    ))
}
