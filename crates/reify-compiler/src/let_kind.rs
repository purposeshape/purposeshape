#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry_list::{GeometryListRejection, GeometryListShape};
    use crate::scope::CompilationScope;
    use reify_ast::MemberDecl;
    use reify_core::Type;
    use std::collections::{BTreeMap, BTreeSet};

    /// Parse `structure S { <body> }` and hand back its members.
    ///
    /// Parsed in-crate, as `geometry_list.rs`'s `let_init` does, so the
    /// classifier sees real parser output rather than hand-built trees.
    fn members(body: &str) -> Vec<MemberDecl> {
        let source = format!("structure S {{\n{body}\n}}");
        let parsed = reify_syntax::parse(&source, reify_core::ModulePath::single("test_let_kind"));
        assert!(
            parsed.errors.is_empty(),
            "parse errors for `{body}`: {:?}",
            parsed.errors
        );
        parsed
            .declarations
            .into_iter()
            .find_map(|d| match d {
                reify_ast::Declaration::Structure(s) => Some(s.members),
                _ => None,
            })
            .unwrap_or_else(|| panic!("no structure parsed from `{body}`"))
    }

    fn is_solid(param: &reify_ast::ParamDecl) -> bool {
        matches!(
            &param.type_expr,
            Some(reify_ast::TypeExpr {
                kind: reify_ast::TypeExprKind::Named { name, .. },
                ..
            }) if name == "Solid"
        )
    }

    /// The resolved type of every top-level and guarded param: `Solid` is
    /// `Type::Geometry`, anything else a length.
    fn param_types(members: &[MemberDecl]) -> ResolvedParamTypes<'_> {
        fn walk<'a>(members: &'a [MemberDecl], types: &mut ResolvedParamTypes<'a>) {
            for member in members {
                match member {
                    MemberDecl::Param(p) => {
                        let ty = if is_solid(p) {
                            Type::Geometry
                        } else {
                            Type::length()
                        };
                        types.insert(member, ty);
                    }
                    MemberDecl::GuardedGroup(g) => {
                        walk(&g.members, types);
                        walk(&g.else_members, types);
                    }
                    _ => {}
                }
            }
        }
        let mut types = ResolvedParamTypes::default();
        walk(members, &mut types);
        types
    }

    /// The first let/param occurrence named `name`, descending into guarded
    /// `members` and `else_members`.
    fn find<'a>(members: &'a [MemberDecl], name: &str) -> Option<&'a MemberDecl> {
        members.iter().find_map(|member| match member {
            MemberDecl::Let(l) if l.name == name => Some(member),
            MemberDecl::Param(p) if p.name == name => Some(member),
            MemberDecl::GuardedGroup(g) => {
                find(&g.members, name).or_else(|| find(&g.else_members, name))
            }
            _ => None,
        })
    }

    fn kind_of<'k>(kinds: &'k MemberKinds<'_>, members: &[MemberDecl], name: &str) -> &'k LetKind {
        let member = find(members, name).unwrap_or_else(|| panic!("no let/param `{name}`"));
        kinds.kind(member)
    }

    fn classify(members: &[MemberDecl]) -> MemberKinds<'_> {
        classify_members(members, &[], &param_types(members))
    }

    /// Assert each `(name, kind)` against `body`'s classification.
    fn assert_kinds(body: &str, expected: &[(&str, LetKind)]) {
        let members = members(body);
        let kinds = classify(&members);
        for (name, kind) in expected {
            assert_eq!(
                kind_of(&kinds, &members, name),
                kind,
                "`{name}` in:\n{body}"
            );
        }
    }

    // ── 1–3: ident aliases, order-free ───────────────────────────────────

    /// B1: an alias of a geometry let is Geometry whichever comes first.
    #[test]
    fn forward_and_backward_alias_of_geometry_are_both_geometry() {
        for body in [
            "let shifted = base\nlet base = box(10mm, 10mm, 10mm)",
            "let base = box(10mm, 10mm, 10mm)\nlet shifted = base",
        ] {
            assert_kinds(
                body,
                &[("shifted", LetKind::Geometry), ("base", LetKind::Geometry)],
            );
        }
    }

    /// A chain declared in reverse dependency order is Geometry throughout.
    #[test]
    fn reverse_alias_chain_is_geometry_throughout() {
        assert_kinds(
            "let c = b\nlet b = a\nlet a = cylinder(5mm, 10mm)",
            &[
                ("a", LetKind::Geometry),
                ("b", LetKind::Geometry),
                ("c", LetKind::Geometry),
            ],
        );
    }

    /// A pure alias cycle grounds nowhere: the least fixpoint leaves both out
    /// (the classification `cyclic_ident_alias_does_not_crash` relies on).
    #[test]
    fn alias_cycle_is_value() {
        assert_kinds(
            "let a = b\nlet b = a",
            &[("a", LetKind::Value), ("b", LetKind::Value)],
        );
    }

    // ── 4: B1b, selector aliases ─────────────────────────────────────────

    /// A forward selector alias is a Selector, and a `union` over it is a
    /// selector composition, not CSG geometry, in either member order.
    #[test]
    fn forward_and_backward_selector_alias_are_selectors() {
        for body in [
            "let bx = box(1mm, 1mm, 1mm)\nlet s = t\nlet t = faces(bx)\nlet u = union(s, s)",
            "let bx = box(1mm, 1mm, 1mm)\nlet t = faces(bx)\nlet s = t\nlet u = union(s, s)",
        ] {
            assert_kinds(
                body,
                &[
                    ("bx", LetKind::Geometry),
                    ("s", LetKind::Selector),
                    ("t", LetKind::Selector),
                    ("u", LetKind::Selector),
                ],
            );
        }
    }

    // ── 5: params ────────────────────────────────────────────────────────

    #[test]
    fn solid_param_with_geometry_default_is_geometry() {
        assert_kinds(
            "param g : Solid = cylinder(5mm, 10mm)",
            &[("g", LetKind::Geometry)],
        );
    }

    /// The verdict follows the RESOLVED type, not the default's shape: the
    /// same default under a non-geometry type is a Value.
    #[test]
    fn param_whose_resolved_type_is_not_geometry_is_value() {
        let members = members("param g : Solid = cylinder(5mm, 10mm)");
        let mut types = ResolvedParamTypes::default();
        types.insert(&members[0], Type::length());
        let kinds = classify_members(&members, &[], &types);
        assert_eq!(kind_of(&kinds, &members, "g"), &LetKind::Value);
    }

    #[test]
    fn alias_declared_before_a_geometry_param_is_geometry() {
        assert_kinds(
            "let a = g\nparam g : Solid = cylinder(5mm, 10mm)",
            &[("a", LetKind::Geometry), ("g", LetKind::Geometry)],
        );
    }

    // ── 6: guarded members ───────────────────────────────────────────────

    #[test]
    fn guarded_members_are_classified_at_any_arm() {
        assert_kinds(
            "param c : Length = 1mm\n\
             let al = gw\n\
             where c > 0mm {\n\
                 let gw = box(1mm, 1mm, 1mm)\n\
                 let sel = faces(gw)\n\
             } else {\n\
                 let ge = sphere(2mm)\n\
                 param gp : Solid = box(1mm, 1mm, 1mm)\n\
             }",
            &[
                ("gw", LetKind::Geometry),
                ("ge", LetKind::Geometry),
                ("gp", LetKind::Geometry),
                ("al", LetKind::Geometry),
                ("sel", LetKind::Selector),
            ],
        );
    }

    // ── 7: geometry lists ────────────────────────────────────────────────

    #[test]
    fn top_level_geometry_lists_carry_their_shape() {
        let members = members(
            "let lit = [box(1mm, 1mm, 1mm), box(2mm, 2mm, 2mm)]\n\
             let gen3 = generate(3, |i| box(1mm, 1mm, 1mm))\n\
             let fwd_list = [fwd, fwd]\n\
             let fwd = box(1mm, 1mm, 1mm)",
        );
        let kinds = classify(&members);
        assert_eq!(
            kind_of(&kinds, &members, "lit"),
            &LetKind::GeometryList(GeometryListShape::ListLiteral { elements: 2 }),
        );
        assert!(
            matches!(
                kind_of(&kinds, &members, "gen3"),
                LetKind::GeometryList(GeometryListShape::Generate { count: 3, .. })
            ),
            "gen3: {:?}",
            kind_of(&kinds, &members, "gen3"),
        );
        assert_eq!(
            kind_of(&kinds, &members, "fwd_list"),
            &LetKind::GeometryList(GeometryListShape::ListLiteral { elements: 2 }),
            "a list of a LATER geometry let is a geometry list",
        );
    }

    #[test]
    fn unrollable_top_level_geometry_lists_are_rejected_with_their_reason() {
        let members = members(
            "param n : Length = 1mm\n\
             let over = generate(300, |i| box(1mm, 1mm, 1mm))\n\
             let mixed = [box(1mm, 1mm, 1mm), 3]\n\
             let counted = generate(n, |i| box(1mm, 1mm, 1mm))",
        );
        let kinds = classify(&members);
        assert!(
            matches!(
                kind_of(&kinds, &members, "over"),
                LetKind::RejectedGeometryList(GeometryListRejection::OverCap { count: 300, .. })
            ),
            "over: {:?}",
            kind_of(&kinds, &members, "over"),
        );
        assert!(
            matches!(
                kind_of(&kinds, &members, "mixed"),
                LetKind::RejectedGeometryList(GeometryListRejection::MixedElements { .. })
            ),
            "mixed: {:?}",
            kind_of(&kinds, &members, "mixed"),
        );
        assert!(
            matches!(
                kind_of(&kinds, &members, "counted"),
                LetKind::RejectedGeometryList(GeometryListRejection::NonLiteralCount { .. })
            ),
            "counted: {:?}",
            kind_of(&kinds, &members, "counted"),
        );
    }

    /// Lists are classified for top-level lets only, as before β: the same
    /// literal inside a `where` arm is an ordinary Value.
    #[test]
    fn guarded_geometry_list_is_value() {
        assert_kinds(
            "param c : Length = 1mm\n\
             where c > 0mm {\n\
                 let guarded_list = [box(1mm, 1mm, 1mm), box(2mm, 2mm, 2mm)]\n\
             }",
            &[("guarded_list", LetKind::Value)],
        );
    }

    // ── 8: the cross-sub refinement ──────────────────────────────────────

    #[test]
    fn cross_sub_alias_is_refined_once_subs_are_registered() {
        let members = members(
            "sub s = Child()\n\
             let a = self.s.body\n\
             let g = box(1mm, 1mm, 1mm)",
        );
        let mut kinds = classify(&members);
        assert_eq!(kind_of(&kinds, &members, "a"), &LetKind::Value);

        // A forward-declared sub: its type is known, its members are not.
        let mut scope = CompilationScope::new("S");
        scope
            .sub_component_types
            .insert("s".to_string(), "Child".to_string());
        kinds.refine_cross_sub_aliases(&scope);

        assert_eq!(
            kind_of(&kinds, &members, "a"),
            &LetKind::CrossSubGeometryAlias
        );
        assert_eq!(kind_of(&kinds, &members, "g"), &LetKind::Geometry);
    }

    #[test]
    fn cross_sub_access_to_a_non_realization_member_stays_value() {
        let members = members(
            "sub s = Child()\n\
             let w = self.s.width",
        );
        let mut kinds = classify(&members);

        let mut scope = CompilationScope::new("S");
        scope
            .sub_component_types
            .insert("s".to_string(), "Child".to_string());
        scope.sub_member_types.insert(
            "s".to_string(),
            BTreeMap::from([("width".to_string(), Type::length())]),
        );
        scope
            .sub_realization_names
            .insert("s".to_string(), BTreeSet::from(["body".to_string()]));
        kinds.refine_cross_sub_aliases(&scope);

        assert_eq!(kind_of(&kinds, &members, "w"), &LetKind::Value);
    }
}
