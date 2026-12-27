//! The parser enforces [`MAX_MEMBER_NESTING_DEPTH`]: a member body whose members
//! would sit deeper than the bound is refused with one parse error naming the
//! bound, and its members are absent from the AST.
//!
//! "Depth" is reify-ast's walker depth: a structure body's members sit at depth
//! 0, and each child scope a member opens ([`MemberDecl::child_scopes`]) holds
//! members one level deeper. The sources below nest guarded `where` blocks to
//! reach a chosen depth, then end in one more child scope of a chosen kind.

use reify_ast::{
    Declaration, MAX_MEMBER_NESTING_DEPTH, MemberDecl, ParsedModule, SubDecl,
    find_named_member_span, walk_all_member_bodies,
};
use reify_core::ModulePath;

/// `inner` wrapped in `levels` guarded `where flag > 0 { … }` blocks, so the
/// members of `inner` sit at walker depth `levels`.
fn guarded(levels: usize, inner: &str) -> String {
    let mut source = inner.to_string();
    for _ in 0..levels {
        source = format!("where flag > 0 {{ {source} }}");
    }
    source
}

fn parse_structure(body: &str) -> ParsedModule {
    let source = format!("structure S {{ param flag : Real = 1  {body} }}");
    reify_syntax::parse(&source, ModulePath::single("test"))
}

fn structure_members(module: &ParsedModule) -> &[MemberDecl] {
    match &module.declarations[0] {
        Declaration::Structure(s) => &s.members,
        other => panic!("expected a structure, got {other:?}"),
    }
}

/// Whether a member named `leaf` is anywhere under `members`, through every
/// child scope a member opens.
fn contains_leaf(members: &[MemberDecl]) -> bool {
    members.iter().any(|m| {
        let named_leaf = match m {
            MemberDecl::Param(p) => p.name == "leaf",
            MemberDecl::Let(l) => l.name == "leaf",
            MemberDecl::Sub(s) => s.name == "leaf",
            _ => false,
        };
        named_leaf || m.child_scopes().any(contains_leaf)
    })
}

/// Assert `module` carries exactly one parse error, and that it names the
/// bound's value.
fn assert_one_bound_error(module: &ParsedModule, what: &str) {
    let messages: Vec<&str> = module.errors.iter().map(|e| e.message.as_str()).collect();
    assert_eq!(
        messages.len(),
        1,
        "{what}: expected exactly one parse error, got {messages:?}"
    );
    assert!(
        messages[0].contains(&MAX_MEMBER_NESTING_DEPTH.to_string()),
        "{what}: the parse error must name the bound {MAX_MEMBER_NESTING_DEPTH}, got {:?}",
        messages[0]
    );
}

#[test]
fn members_at_exactly_the_bound_parse_and_are_walked() {
    let module = parse_structure(&guarded(MAX_MEMBER_NESTING_DEPTH, "let leaf = 1"));
    assert!(
        module.errors.is_empty(),
        "a member at depth exactly {MAX_MEMBER_NESTING_DEPTH} must parse cleanly, got {:?}",
        module.errors
    );
    let members = structure_members(&module);
    assert!(
        find_named_member_span(members, "leaf").is_some(),
        "find_named_member_span must reach a member at depth exactly {MAX_MEMBER_NESTING_DEPTH}"
    );
    let mut visited_leaf = 0;
    walk_all_member_bodies(members, &mut |m| {
        if matches!(m, MemberDecl::Let(l) if l.name == "leaf") {
            visited_leaf += 1;
        }
    });
    assert_eq!(
        visited_leaf, 1,
        "walk_all_member_bodies must visit the member at depth exactly {MAX_MEMBER_NESTING_DEPTH} once"
    );
}

#[test]
fn members_one_level_beyond_the_bound_are_one_parse_error() {
    let module = parse_structure(&guarded(MAX_MEMBER_NESTING_DEPTH + 1, "let leaf = 1"));
    assert_one_bound_error(&module, "a member at depth MAX + 1");
    assert!(
        !contains_leaf(structure_members(&module)),
        "the member beyond the bound must be absent from the AST"
    );
}

/// One child-scope kind, as the innermost container: its source, with the
/// scope's members being a member named `leaf`.
struct ScopeKind {
    name: &'static str,
    container: &'static str,
}

/// Every child-scope kind reify-ast's [`MemberDecl::child_scopes`] covers that
/// the grammar admits inside a guarded block. For the match-arm row the
/// container is the group, and its scopes are the arms' members.
const SCOPE_KINDS: &[ScopeKind] = &[
    ScopeKind {
        name: "guarded where branch",
        container: "where flag > 0 { let leaf = 1 }",
    },
    ScopeKind {
        name: "guarded else branch",
        container: "where flag > 0 { } else { let leaf = 1 }",
    },
    ScopeKind {
        name: "port body",
        container: "port pp : PortT { let leaf = 1 }",
    },
    ScopeKind {
        name: "sub specialization body",
        container: "sub ss : Foo { let leaf = 1 }",
    },
    ScopeKind {
        name: "keyed entry body",
        container: "sub ks : Keyed<Foo> { \"a\" => { let leaf = 1 } }",
    },
    ScopeKind {
        name: "derived sub body",
        container: "sub ds = mirror of proto across plane_yz { let leaf = 1 }",
    },
    ScopeKind {
        name: "sketch body",
        container: "sketch sk { let leaf = 1 }",
    },
    ScopeKind {
        name: "match-arm decl member",
        container: "match mode { A => sub leaf : Foo, _ => sub leaf : Bar }",
    },
];

/// The container sits at depth `scope_depth - 1`, so its scope's members sit
/// at `scope_depth`.
fn parse_scope_at(kind: &ScopeKind, scope_depth: usize) -> ParsedModule {
    parse_structure(&guarded(scope_depth - 1, kind.container))
}

#[test]
fn every_child_scope_kind_at_the_bound_is_accepted() {
    for kind in SCOPE_KINDS {
        let module = parse_scope_at(kind, MAX_MEMBER_NESTING_DEPTH);
        assert!(
            module.errors.is_empty(),
            "{}: a scope whose members sit at depth exactly {MAX_MEMBER_NESTING_DEPTH} must \
             parse cleanly, got {:?}",
            kind.name,
            module.errors
        );
        assert!(
            contains_leaf(structure_members(&module)),
            "{}: the member at depth exactly {MAX_MEMBER_NESTING_DEPTH} must be in the AST",
            kind.name
        );
    }
}

#[test]
fn every_child_scope_kind_beyond_the_bound_is_one_parse_error() {
    for kind in SCOPE_KINDS {
        let module = parse_scope_at(kind, MAX_MEMBER_NESTING_DEPTH + 1);
        assert_one_bound_error(&module, kind.name);
        assert!(
            !contains_leaf(structure_members(&module)),
            "{}: the member beyond the bound must be absent from the AST",
            kind.name
        );
    }
}

/// The sub named `leaf` anywhere under `members`, through every child scope a
/// member opens.
fn find_leaf_sub(members: &[MemberDecl]) -> Option<&SubDecl> {
    members.iter().find_map(|m| match m {
        MemberDecl::Sub(s) if s.name == "leaf" => Some(s),
        _ => m.child_scopes().find_map(find_leaf_sub),
    })
}

/// A sub whose braces hold only param assignments. The assignments are the
/// sub's overrides, not members, so they open no member one level deeper.
const ASSIGNMENT_ONLY_SUBS: &[ScopeKind] = &[
    ScopeKind {
        name: "sub specialization body",
        container: "sub leaf : Foo { t = 5mm }",
    },
    ScopeKind {
        name: "keyed entry body",
        container: "sub leaf : Keyed<Foo> { \"a\" => { t = 5mm } }",
    },
    ScopeKind {
        name: "derived sub body",
        container: "sub leaf = mirror of proto across plane_yz { t = 55mm }",
    },
];

#[test]
fn an_assignment_only_sub_body_at_the_bound_parses_and_keeps_its_override() {
    for kind in ASSIGNMENT_ONLY_SUBS {
        // The sub sits at depth exactly MAX, so a member of its braces would sit
        // beyond the bound; an assignment is not one.
        let module = parse_structure(&guarded(MAX_MEMBER_NESTING_DEPTH, kind.container));
        assert!(
            module.errors.is_empty(),
            "{}: a sub at depth exactly {MAX_MEMBER_NESTING_DEPTH} whose braces hold only an \
             assignment must parse cleanly, got {:?}",
            kind.name,
            module.errors
        );
        let sub = find_leaf_sub(structure_members(&module))
            .unwrap_or_else(|| panic!("{}: the sub must be in the AST", kind.name));
        let assigned: Vec<String> = sub.assignment_names().map(ToString::to_string).collect();
        assert_eq!(
            assigned,
            ["t"],
            "{}: the sub must keep its override",
            kind.name
        );
    }
}
