//! Each way a sub is written lowers to its own `SubForm`, holding what was
//! written and nothing else.

use reify_ast::{
    ColonBody, Declaration, ExprKind, IndexClause, KeyedSubMemberEntry, MemberDecl, ParsedModule,
    SubDecl, SubForm, SubParamOverride, TypeExpr, TypeExprKind,
};
use reify_core::ModulePath;

/// `source` parsed, checked to hold no error.
fn parse_clean(source: &str) -> ParsedModule {
    let module = reify_syntax::parse(source, ModulePath::single("test"));
    assert!(module.errors.is_empty(), "{source}\n{:#?}", module.errors);
    module
}

/// The one member of `module`'s one structure.
fn sole_member(module: &ParsedModule) -> &MemberDecl {
    let [Declaration::Structure(structure)] = module.declarations.as_slice() else {
        panic!("expected one structure, got {:#?}", module.declarations);
    };
    let [member] = structure.members.as_slice() else {
        panic!("expected one member, got {:#?}", structure.members);
    };
    member
}

/// The form of `structure S { <sub> }`'s one member, a sub.
fn form_in(module: &ParsedModule) -> &SubForm {
    let MemberDecl::Sub(sub) = sole_member(module) else {
        panic!("expected a sub, got {module:#?}");
    };
    &sub.form
}

/// `structure S { <member> }`.
fn in_structure(member: &str) -> String {
    format!("structure S {{ {member} }}")
}

/// The names of `type_args`, each checked to take no arguments of its own.
fn bare_names(type_args: &[TypeExpr]) -> Vec<&str> {
    type_args
        .iter()
        .map(|argument| match &argument.kind {
            TypeExprKind::Named { name, type_args } if type_args.is_empty() => name.as_str(),
            other => panic!("expected a bare name, got {other:?}"),
        })
        .collect()
}

/// Each assignment's name, and whether it carries a guard.
fn names_and_guards(overrides: &[SubParamOverride]) -> Vec<(String, bool)> {
    overrides
        .iter()
        .map(|o| (o.name.to_string(), o.guard.is_some()))
        .collect()
}

#[test]
fn an_equals_sub_is_an_instantiation() {
    let module = parse_clean(&in_structure("sub p = Foo<Bar>(a: 1mm)"));
    let SubForm::Instantiation {
        structure_name,
        type_args,
        args,
        index: None,
    } = form_in(&module)
    else {
        panic!("expected an instantiation with no index, got {module:#?}");
    };
    assert_eq!(structure_name, "Foo");
    assert_eq!(bare_names(type_args), ["Bar"]);
    let arg_names: Vec<&str> = args.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(arg_names, ["a"]);
}

/// The clause is kept, although the parser still refuses it (#5482).
#[test]
fn an_indexed_sub_is_an_instantiation_with_an_index_clause() {
    let source = in_structure("sub xs[i in 0..4] = Foo(a: 1)");
    let module = reify_syntax::parse(&source, ModulePath::single("test"));
    let [refusal] = module.errors.as_slice() else {
        panic!("expected one error, got {:#?}", module.errors);
    };
    assert!(refusal.message.contains("#5482"), "{refusal:?}");

    let SubForm::Instantiation {
        structure_name,
        args,
        index: Some(IndexClause { binder, domain }),
        ..
    } = form_in(&module)
    else {
        panic!("expected an indexed instantiation, got {module:#?}");
    };
    assert_eq!(structure_name, "Foo");
    assert_eq!(args.len(), 1);
    assert_eq!(binder.name, "i");
    assert_eq!(
        &source[binder.span.start as usize..binder.span.end as usize],
        "i"
    );
    assert!(matches!(domain.kind, ExprKind::Range { .. }), "{domain:?}");
}

#[test]
fn a_list_sub_is_a_collection_of_its_element() {
    let module = parse_clean(&in_structure("sub xs : List<Rib>"));
    let SubForm::Collection { structure_name } = form_in(&module) else {
        panic!("expected a collection, got {module:#?}");
    };
    assert_eq!(structure_name, "Rib");
}

#[test]
fn a_colon_sub_with_no_braces_has_no_body() {
    let module = parse_clean(&in_structure("sub p : Foo"));
    let SubForm::Colon {
        structure_name,
        type_args,
        body: None,
    } = form_in(&module)
    else {
        panic!("expected a colon sub with no braces, got {module:#?}");
    };
    assert_eq!(structure_name, "Foo");
    assert!(type_args.is_empty());
}

#[test]
fn empty_braces_are_a_body_that_holds_nothing() {
    let module = parse_clean(&in_structure("sub p : Foo {}"));
    let SubForm::Colon {
        body: Some(ColonBody::Members { members, overrides }),
        ..
    } = form_in(&module)
    else {
        panic!("expected a specialization body, got {module:#?}");
    };
    assert!(members.is_empty());
    assert!(overrides.is_empty());
}

#[test]
fn a_specialization_body_keeps_its_members_and_its_assignments_apart() {
    let module = parse_clean(&in_structure(
        "sub b : Bearing { bore = auto  t = 6mm where thick  let k = 1 }",
    ));
    let SubForm::Colon {
        structure_name,
        body: Some(ColonBody::Members { members, overrides }),
        ..
    } = form_in(&module)
    else {
        panic!("expected a specialization body, got {module:#?}");
    };
    assert_eq!(structure_name, "Bearing");
    let [MemberDecl::Let(binding)] = members.as_slice() else {
        panic!("expected the one `let`, got {members:#?}");
    };
    assert_eq!(binding.name, "k");
    assert_eq!(
        names_and_guards(overrides),
        [("bore".to_string(), false), ("t".to_string(), true)]
    );
}

#[test]
fn a_keyed_block_is_a_body_of_entries() {
    let module = parse_clean(&in_structure(
        "sub vs : Keyed<Vent> { \"a\" => { area = 5mm } }",
    ));
    let SubForm::Colon {
        structure_name,
        type_args,
        body: Some(ColonBody::Keyed(entries)),
    } = form_in(&module)
    else {
        panic!("expected a keyed block, got {module:#?}");
    };
    assert_eq!(structure_name, "Keyed");
    assert_eq!(bare_names(type_args), ["Vent"]);
    let [
        KeyedSubMemberEntry {
            key,
            overrides,
            param_overrides,
            ..
        },
    ] = entries.as_slice()
    else {
        panic!("expected one entry, got {entries:#?}");
    };
    assert_eq!(key, "a");
    assert!(overrides.is_empty());
    assert_eq!(
        names_and_guards(param_overrides),
        [("area".to_string(), false)]
    );
}

#[test]
fn a_derived_sub_is_its_derivation() {
    let module = parse_clean(&in_structure(
        "sub b = mirror of a across plane_yz { z = 55mm }",
    ));
    let SubForm::Derived(derivation) = form_in(&module) else {
        panic!("expected a derived sub, got {module:#?}");
    };
    assert_eq!(derivation.prototype.name, "a");
    assert_eq!(
        names_and_guards(&derivation.param_overrides),
        [("z".to_string(), false)]
    );
}

#[test]
fn a_match_arm_s_sub_is_a_colon_sub_with_no_braces() {
    let module = parse_clean(&in_structure("match k { A => sub s : Foo }"));
    let MemberDecl::MatchArmDeclGroup(group) = sole_member(&module) else {
        panic!("expected a match group, got {module:#?}");
    };
    let [arm] = group.arms.as_slice() else {
        panic!("expected one arm, got {:#?}", group.arms);
    };
    let MemberDecl::Sub(SubDecl {
        form:
            SubForm::Colon {
                structure_name,
                type_args,
                body: None,
            },
        ..
    }) = &*arm.member
    else {
        panic!("expected a colon sub with no braces, got {arm:#?}");
    };
    assert_eq!(structure_name, "Foo");
    assert!(type_args.is_empty());
}
