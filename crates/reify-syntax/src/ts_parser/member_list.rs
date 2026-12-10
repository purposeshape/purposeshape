//! What each member body admits, as data (docs/prds/v0_6/syntax-lowering-contract.md §6.3,
//! D5–D7); `Lowering::lower_member_list` is the one loop that applies it.

use reify_ast::{Annotation, MemberDecl, Pragma};

/// Which lowered members a body's annotations attach to.
#[derive(Clone, Copy, Debug)]
pub(super) enum AnnotationTarget {
    ParamAndLet,
    Fn,
    /// The body has no annotation slot: every annotation in it is reported.
    Reject,
}

impl AnnotationTarget {
    /// The annotation slot of `member` under this target, or `None` when it carries none.
    pub(super) fn slot(self, member: &mut MemberDecl) -> Option<&mut Vec<Annotation>> {
        match (self, member) {
            (Self::ParamAndLet, MemberDecl::Param(p)) => Some(&mut p.annotations),
            (Self::ParamAndLet, MemberDecl::Let(l)) => Some(&mut l.annotations),
            (Self::Fn, MemberDecl::Fn(f)) => Some(&mut f.annotations),
            _ => None,
        }
    }
}

/// Whether a body keeps its pragmas or reports them.
#[derive(Clone, Copy, Debug)]
pub(super) enum PragmaPolicy {
    Collect,
    Reject,
}

/// One container kind's member-body policy.
pub(super) struct MemberListSpec {
    /// Names the body in diagnostics (`… in structure body`).
    pub context: &'static str,
    /// The node kind each body item is wrapped in, if any (`trait_member`).
    pub wrapper: Option<&'static str>,
    /// Kinds lowered by `Lowering::lower_member`.
    pub members: &'static [&'static str],
    /// Kinds handed back to the caller unlowered, in source order.
    pub caller_owned: &'static [&'static str],
    pub annotations: AnnotationTarget,
    pub pragmas: PragmaPolicy,
}

impl MemberListSpec {
    /// The member a body item stands for: the item itself, or, for a [`Self::wrapper`] node,
    /// its first named non-extra child.
    pub(super) fn unwrap<'t>(&self, item: tree_sitter::Node<'t>) -> Option<tree_sitter::Node<'t>> {
        if self.wrapper != Some(item.kind()) {
            return Some(item);
        }
        let mut cursor = item.walk();
        item.named_children(&mut cursor)
            .find(|child| !child.is_extra())
    }
}

/// A lowered member body.
#[derive(Default)]
pub(super) struct MemberList<'t> {
    pub members: Vec<MemberDecl>,
    pub pragmas: Vec<Pragma>,
    pub caller_owned: Vec<tree_sitter::Node<'t>>,
}

/// grammar.js `commonMembers()`, minus annotation and pragma (which every body handles by
/// its spec's policy), followed by `$extra` kinds.
macro_rules! common_members {
    ($($extra:literal),*) => {
        &[
            "param_declaration",
            "let_declaration",
            "constraint_instantiation",
            "constraint_declaration",
            "sub_declaration",
            "minimize_declaration",
            "maximize_declaration",
            "relate_block",
            "sketch_block",
            "guarded_block",
            "port_declaration",
            "connect_statement",
            "chain_statement",
            "forall_statement",
            "meta_block",
            "match_arm_decl_block",
            "purpose_application",
            $($extra),*
        ]
    };
}

/// grammar.js `_guard_member`.
const GUARD_MEMBERS: &[&str] = common_members!();

/// grammar.js `_member`.
const STRUCTURE_MEMBERS: &[&str] = common_members!("associated_type", "function_definition");

/// grammar.js `trait_member`, minus annotation and pragma.
const TRAIT_MEMBERS: &[&str] = &[
    "param_declaration",
    "let_declaration",
    "constraint_declaration",
    "sub_declaration",
    "associated_type",
    "function_definition",
    "function_signature",
    "purpose_application",
];

pub(super) const STRUCTURE_BODY: MemberListSpec = MemberListSpec {
    context: "structure body",
    wrapper: None,
    members: STRUCTURE_MEMBERS,
    caller_owned: &[],
    annotations: AnnotationTarget::ParamAndLet,
    pragmas: PragmaPolicy::Collect,
};

pub(super) const OCCURRENCE_BODY: MemberListSpec = MemberListSpec {
    context: "occurrence body",
    ..STRUCTURE_BODY
};

/// R7′: a guarded block has no pragma slot, so its pragmas are reported, not dropped.
pub(super) const GUARDED_BLOCK: MemberListSpec = MemberListSpec {
    context: "guarded block",
    wrapper: None,
    members: GUARD_MEMBERS,
    caller_owned: &[],
    annotations: AnnotationTarget::ParamAndLet,
    pragmas: PragmaPolicy::Reject,
};

pub(super) const TRAIT_BODY: MemberListSpec = MemberListSpec {
    context: "trait body",
    wrapper: Some("trait_member"),
    members: TRAIT_MEMBERS,
    caller_owned: &[],
    annotations: AnnotationTarget::Fn,
    pragmas: PragmaPolicy::Collect,
};

/// R7′: a specialization body (also a keyed entry's override body) has neither a pragma nor
/// an annotation slot. Its `param_assignment`s are the sub's overrides, lowered by the caller.
pub(super) const SPECIALIZATION_BODY: MemberListSpec = MemberListSpec {
    context: "specialization body",
    wrapper: None,
    members: STRUCTURE_MEMBERS,
    caller_owned: &["param_assignment"],
    annotations: AnnotationTarget::Reject,
    pragmas: PragmaPolicy::Reject,
};
