//! What each member body admits, as data (docs/prds/v0_6/syntax-lowering-contract.md §6.3,
//! D5–D7); `Lowering::lower_member_list` is the one loop that applies it.

use reify_ast::{Annotation, MemberDecl, Pragma};

use crate::member_continuation::is_significant_child;

/// The pending attachments the source-file loop and every member-list loop handle by policy,
/// not by a dispatch row.
pub(super) const ANNOTATION: &str = "annotation";
pub(super) const PRAGMA: &str = "pragma";
pub(crate) const SHARED_CHILD_KINDS: [&str; 2] = [ANNOTATION, PRAGMA];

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

/// How a body reports an `ERROR` child.
#[derive(Clone, Copy, Debug)]
pub(super) enum ErrorNodeReport {
    /// Each innermost fault, anchored to the `let` whose missing `;` fused two lines when
    /// there is one (`Lowering::diagnose_error_node`).
    LetAnchored,
    /// One `syntax error in <context>: <excerpt>` at the `ERROR`'s first fault, for a body
    /// whose `ERROR` starts at the token at fault and nests only LATER debris in inner
    /// `ERROR`s (the flat-body policy #6156 pinned).
    FirstFault,
}

/// One container kind's member-body policy.
pub(super) struct MemberListSpec {
    /// The CST kind whose bodies this spec lowers.
    pub container: &'static str,
    /// Names the body in diagnostics (`… in structure body`).
    pub context: &'static str,
    /// The node kind each body item is wrapped in, if any (`trait_member`).
    pub wrapper: Option<&'static str>,
    /// Kinds lowered by `Lowering::lower_member`.
    pub members: &'static [&'static str],
    /// Kinds handed back to the caller unlowered, in source order. The caller lowers them
    /// after the body's own reports are emitted, so a body's errors are grouped by that
    /// split rather than source-ordered (`ParsedModule.errors` is in emission order).
    pub caller_owned: &'static [&'static str],
    pub annotations: AnnotationTarget,
    pub pragmas: PragmaPolicy,
    pub error_nodes: ErrorNodeReport,
}

impl MemberListSpec {
    /// The member a body item stands for: the item itself, or, for a [`Self::wrapper`] node,
    /// its first child that [`is_significant_child`] admits, so an `ERROR` inside the wrapper is
    /// reported like one directly in the body.
    pub(super) fn member_of<'t>(
        &self,
        item: tree_sitter::Node<'t>,
    ) -> Option<tree_sitter::Node<'t>> {
        if self.wrapper != Some(item.kind()) {
            return Some(item);
        }
        let mut cursor = item.walk();
        item.children(&mut cursor)
            .find(|&child| is_significant_child(child))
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
    container: "structure_definition",
    context: "structure body",
    wrapper: None,
    members: STRUCTURE_MEMBERS,
    caller_owned: &[],
    annotations: AnnotationTarget::ParamAndLet,
    pragmas: PragmaPolicy::Collect,
    error_nodes: ErrorNodeReport::LetAnchored,
};

pub(super) const OCCURRENCE_BODY: MemberListSpec = MemberListSpec {
    container: "occurrence_definition",
    context: "occurrence body",
    ..STRUCTURE_BODY
};

/// R7′: a guarded block has no pragma slot, so its pragmas are reported, not dropped.
pub(super) const GUARDED_BLOCK: MemberListSpec = MemberListSpec {
    container: "guarded_block",
    context: "guarded block",
    wrapper: None,
    members: GUARD_MEMBERS,
    caller_owned: &[],
    annotations: AnnotationTarget::ParamAndLet,
    pragmas: PragmaPolicy::Reject,
    error_nodes: ErrorNodeReport::LetAnchored,
};

/// Its annotations attach to fns only: the `@deprecated` check in reify-compiler's
/// `TraitStaticCall` dispatch arm (`compile_expr_guarded`) is their one consumer.
pub(super) const TRAIT_BODY: MemberListSpec = MemberListSpec {
    container: "trait_declaration",
    context: "trait body",
    wrapper: Some("trait_member"),
    members: TRAIT_MEMBERS,
    caller_owned: &[],
    annotations: AnnotationTarget::Fn,
    pragmas: PragmaPolicy::Collect,
    error_nodes: ErrorNodeReport::LetAnchored,
};

/// R7′: a specialization body has neither a pragma nor an annotation slot. Its
/// `param_assignment`s are the sub's overrides, lowered by the caller.
///
/// `lower_sub` lowers a keyed entry's override body under this spec too: the entry's
/// `overrides` field is itself a `specialization_body` node, so both shapes obey one policy.
pub(super) const SPECIALIZATION_BODY: MemberListSpec = MemberListSpec {
    container: "specialization_body",
    context: "specialization body",
    wrapper: None,
    members: STRUCTURE_MEMBERS,
    caller_owned: &["param_assignment"],
    annotations: AnnotationTarget::Reject,
    pragmas: PragmaPolicy::Reject,
    error_nodes: ErrorNodeReport::LetAnchored,
};

/// Its `default_declaration`s and nested `structure_definition`s are separate fields of the
/// purpose, lowered by the caller. An item the purpose grammar does not admit (`param`, `sub`)
/// becomes one `ERROR` that starts at its keyword, while the inner `ERROR`s are recovery
/// debris, so the report sits at the first fault.
pub(super) const PURPOSE_BODY: MemberListSpec = MemberListSpec {
    container: "purpose_declaration",
    context: "purpose body",
    wrapper: Some("purpose_member"),
    members: &[
        "constraint_declaration",
        "let_declaration",
        "minimize_declaration",
        "maximize_declaration",
        "guarded_block",
        "purpose_application",
    ],
    caller_owned: &["default_declaration", "structure_definition"],
    annotations: AnnotationTarget::Reject,
    pragmas: PragmaPolicy::Collect,
    error_nodes: ErrorNodeReport::FirstFault,
};

/// A constraint definition's items are not members: its params, lets and predicates are
/// lowered by the caller under their own labels.
pub(super) const CONSTRAINT_DEF_BODY: MemberListSpec = MemberListSpec {
    container: "constraint_definition",
    context: "constraint body",
    wrapper: None,
    members: &[],
    caller_owned: &[
        "param_declaration",
        "let_declaration",
        "constraint_def_predicate",
    ],
    annotations: AnnotationTarget::Reject,
    pragmas: PragmaPolicy::Collect,
    error_nodes: ErrorNodeReport::FirstFault,
};

/// Its direction and frame settings are fields of the port, lowered by the caller.
pub(super) const PORT_BODY: MemberListSpec = MemberListSpec {
    container: "port_body",
    context: "port body",
    wrapper: None,
    members: &[
        "param_declaration",
        "let_declaration",
        "constraint_declaration",
    ],
    caller_owned: &["port_direction_setting", "port_frame_setting"],
    annotations: AnnotationTarget::Reject,
    pragmas: PragmaPolicy::Reject,
    error_nodes: ErrorNodeReport::FirstFault,
};

/// Its overrides, resets and dispositions are fields of the derivation, lowered by the caller.
pub(super) const DERIVED_BODY: MemberListSpec = MemberListSpec {
    container: "derived_body",
    context: "derived body",
    wrapper: None,
    members: &["let_declaration", "constraint_declaration"],
    caller_owned: &[
        "derived_param_assignment",
        "keep_disposition",
        "exclude_disposition",
    ],
    annotations: AnnotationTarget::Reject,
    pragmas: PragmaPolicy::Reject,
    error_nodes: ErrorNodeReport::LetAnchored,
};

/// Lets and relations stay members, so the sketch keeps their source interleaving.
pub(super) const SKETCH_BODY: MemberListSpec = MemberListSpec {
    container: "sketch_block",
    context: "sketch body",
    wrapper: None,
    members: &["let_declaration", "relation_member"],
    caller_owned: &[],
    annotations: AnnotationTarget::Reject,
    pragmas: PragmaPolicy::Reject,
    error_nodes: ErrorNodeReport::LetAnchored,
};

/// Every member-list spec, the rows of the container contract
/// (`grammar_contract::handled_child_kinds`).
pub(super) const MEMBER_LIST_SPECS: &[&MemberListSpec] = &[
    &STRUCTURE_BODY,
    &OCCURRENCE_BODY,
    &GUARDED_BLOCK,
    &TRAIT_BODY,
    &SPECIALIZATION_BODY,
    &PURPOSE_BODY,
    &CONSTRAINT_DEF_BODY,
    &PORT_BODY,
    &DERIVED_BODY,
    &SKETCH_BODY,
];
