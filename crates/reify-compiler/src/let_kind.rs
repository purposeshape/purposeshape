//! What each `let` and geometry `param` of a structure body denotes, decided
//! once and independently of member order.
//!
//! [`classify_members`] gives every top-level and guarded let/param occurrence
//! one [`LetKind`] before pass 1 registers any name; every pass then reads the
//! verdict instead of re-running the let-kind predicates.
//! [`MemberKinds::refine_cross_sub_aliases`] is the one refinement, made once
//! pass 1 has registered the subs. Why the selector and geometry least
//! fixpoints compose: PRD docs/prds/v0_6/compiler-declaration-passes.md §4 D1.

use std::collections::{HashMap, HashSet};
use std::marker::PhantomData;

use reify_ast::MemberDecl;
use reify_core::{Diagnostic, DiagnosticLabel, Type};
use reify_ir::CompiledFunction;

use crate::geometry::{is_bare_cross_sub_geometry_alias, is_geometry_let, is_selector_expr};
use crate::geometry_list::{
    GeometryListRejection, GeometryListShape, classify_geometry_list_let, geometry_list_rejection,
};
use crate::scope::CompilationScope;

/// The occurrence identity of a `&MemberDecl`: its address.
///
/// A where/else arm may redeclare a name with a different kind, so a verdict
/// belongs to one occurrence, not to a name. Every reader holds the
/// `&MemberDecl` of the one slice that was classified, and [`MemberKinds`]
/// borrows that slice, so the address is stable for the table's life.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct MemberKey(usize);

impl MemberKey {
    fn of(member: &MemberDecl) -> Self {
        Self(std::ptr::from_ref(member).addr())
    }
}

/// The resolved type of every top-level and guarded `param` occurrence: an
/// input of [`classify_members`], since a geometry param can be typed through
/// an alias or associated type that no syntactic test sees.
#[derive(Debug, Default)]
pub(crate) struct ResolvedParamTypes<'a> {
    types: HashMap<MemberKey, Type>,
    members: PhantomData<&'a MemberDecl>,
}

impl<'a> ResolvedParamTypes<'a> {
    pub(crate) fn insert(&mut self, member: &'a MemberDecl, ty: Type) {
        self.types.insert(MemberKey::of(member), ty);
    }

    pub(crate) fn get(&self, member: &MemberDecl) -> Option<&Type> {
        self.types.get(&MemberKey::of(member))
    }

    /// The resolved type of the param occurrence `member`, whose decl is
    /// `param`.
    ///
    /// Every top-level and guarded param of the classified slice is resolved
    /// before pass 1, so a miss is a compiler bug, not user input: it is
    /// reported as an internal compiler error at the param and poisoned to
    /// `Type::Error`, as `ice::emit_ice_unresolved` reports a pass-1
    /// registration miss.
    pub(crate) fn param_type(
        &self,
        member: &MemberDecl,
        param: &reify_ast::ParamDecl,
        diagnostics: &mut Vec<Diagnostic>,
    ) -> Type {
        if let Some(ty) = self.get(member) {
            return ty.clone();
        }
        diagnostics.push(
            Diagnostic::error(format!(
                "internal compiler error: param '{}' has no type resolved before pass 1",
                param.name
            ))
            .with_label(DiagnosticLabel::new(
                param.span,
                "ICE: every param type is resolved before pass 1",
            )),
        );
        Type::Error
    }
}

/// What a let/param occurrence denotes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum LetKind {
    /// A single geometry realization: a geometry call, an alias of a geometry
    /// let or param, or a geometry-typed param with a geometry default.
    Geometry,
    /// A selector expression, or an alias of a selector let.
    Selector,
    /// A top-level geometry-list let within the element cap.
    GeometryList(GeometryListShape),
    /// A top-level let that plainly intends geometry-in-a-collection but is
    /// rejected; pass 1 emits the Error from the verdict.
    RejectedGeometryList(GeometryListRejection),
    /// A bare `self.<sub>.<member>` naming a sub's geometry realization. Only
    /// [`MemberKinds::refine_cross_sub_aliases`] assigns it.
    CrossSubGeometryAlias,
    /// Anything else, including every param that is not geometry.
    Value,
}

/// Every let/param occurrence of one member slice, with its [`LetKind`].
#[derive(Debug)]
pub(crate) struct MemberKinds<'a> {
    members: &'a [MemberDecl],
    kinds: HashMap<MemberKey, LetKind>,
}

/// The kind of every member that is neither a let nor a param.
static NOT_A_LET: LetKind = LetKind::Value;

impl MemberKinds<'_> {
    /// The verdict for `member`, which must belong to the classified slice.
    ///
    /// A member that is neither a let nor a param is [`LetKind::Value`].
    ///
    /// # Panics
    ///
    /// On a let or param that is not an occurrence of the classified slice:
    /// that is a compiler bug, and a silent [`LetKind::Value`] would turn a
    /// geometry let into a value cell.
    pub(crate) fn kind(&self, member: &MemberDecl) -> &LetKind {
        let name = match member {
            MemberDecl::Let(decl) => &decl.name,
            MemberDecl::Param(decl) => &decl.name,
            _ => return &NOT_A_LET,
        };
        self.kinds.get(&MemberKey::of(member)).unwrap_or_else(|| {
            panic!(
                "MemberKinds invariant: every top-level and guarded let/param occurrence of \
                 the classified slice has exactly one LetKind, but `{name}` has none"
            )
        })
    }

    /// Re-classify each [`LetKind::Value`] let whose value is a bare
    /// `self.<sub>.<member>` geometry reference as
    /// [`LetKind::CrossSubGeometryAlias`].
    ///
    /// Its input is pass 1's sub registration in `scope`, so this runs once,
    /// right after the pass-1 loop.
    pub(crate) fn refine_cross_sub_aliases(&mut self, scope: &CompilationScope<'_>) {
        let kinds = &mut self.kinds;
        walk_lets_and_params(self.members, true, &mut |member, _| {
            if let MemberDecl::Let(decl) = member
                && let Some(kind @ LetKind::Value) = kinds.get_mut(&MemberKey::of(member))
                && is_bare_cross_sub_geometry_alias(&decl.value, scope)
            {
                *kind = LetKind::CrossSubGeometryAlias;
            }
        });
    }
}

/// Visit every let and param occurrence of `members`, in member order,
/// descending into guarded `members` then `else_members` at any depth.
/// The `bool` says whether the occurrence is top-level.
fn walk_lets_and_params<'a>(
    members: &'a [MemberDecl],
    top_level: bool,
    visit: &mut dyn FnMut(&'a MemberDecl, bool),
) {
    for member in members {
        match member {
            MemberDecl::Let(_) | MemberDecl::Param(_) => visit(member, top_level),
            MemberDecl::GuardedGroup(group) => {
                walk_lets_and_params(&group.members, false, visit);
                walk_lets_and_params(&group.else_members, false, visit);
            }
            _ => {}
        }
    }
}

/// One occurrence the classifier gives a verdict.
enum Occurrence<'a> {
    Let {
        member: &'a MemberDecl,
        decl: &'a reify_ast::LetDecl,
        top_level: bool,
    },
    Param {
        member: &'a MemberDecl,
        /// The default of a param whose resolved type is geometry; `None` for
        /// every other param, which can only be a [`LetKind::Value`].
        geometry_default: Option<&'a reify_ast::Expr>,
    },
}

/// The least set of names such that each `(name, value)` candidate whose
/// value satisfies `holds(value, set)` has its name in the set.
///
/// `holds` must be monotone in the set. Names are finite, so repeating the
/// sweep until a full sweep adds nothing terminates.
fn least_fixpoint<'a>(
    candidates: &[(&'a str, &'a reify_ast::Expr)],
    holds: impl Fn(&reify_ast::Expr, &HashSet<&'a str>) -> bool,
) -> HashSet<&'a str> {
    let mut set = HashSet::new();
    loop {
        let mut added = false;
        for &(name, value) in candidates {
            if !set.contains(name) && holds(value, &set) {
                set.insert(name);
                added = true;
            }
        }
        if !added {
            return set;
        }
    }
}

/// Classify every let/param occurrence of `members`, independently of order.
///
/// Pure: no diagnostics, no scope. Two strata, each a least fixpoint over
/// NAMES (an `Ident` resolves by name): first the selector lets, then, with
/// the selector set fixed, the geometry lets and geometry params. Each
/// occurrence's verdict is then taken against both final sets, in the
/// precedence geometry > geometry list > rejected list > selector > value.
/// Lists are classified for top-level lets only.
pub(crate) fn classify_members<'a>(
    members: &'a [MemberDecl],
    functions: &[CompiledFunction],
    param_types: &ResolvedParamTypes<'a>,
) -> MemberKinds<'a> {
    let mut occurrences = Vec::new();
    walk_lets_and_params(members, true, &mut |member, top_level| match member {
        MemberDecl::Let(decl) => occurrences.push(Occurrence::Let {
            member,
            decl,
            top_level,
        }),
        MemberDecl::Param(decl) => {
            // A miss is classified as a non-geometry param here; pass 1 reads
            // the same table through `ResolvedParamTypes::param_type`, which
            // reports it as an internal compiler error.
            let ty = param_types.get(member);
            debug_assert!(
                ty.is_some(),
                "ResolvedParamTypes invariant: every top-level and guarded param of the \
                 classified slice has a resolved type, but `{}` has none",
                decl.name
            );
            occurrences.push(Occurrence::Param {
                member,
                geometry_default: match ty {
                    Some(Type::Geometry) => decl.default.as_ref(),
                    _ => None,
                },
            });
        }
        _ => {}
    });

    let let_values: Vec<(&str, &reify_ast::Expr)> = occurrences
        .iter()
        .filter_map(|occurrence| match occurrence {
            Occurrence::Let { decl, .. } => Some((decl.name.as_str(), &decl.value)),
            Occurrence::Param { .. } => None,
        })
        .collect();
    let selectors = least_fixpoint(&let_values, |value, selectors| {
        is_selector_expr(value, functions, selectors)
    });

    let geometry_candidates: Vec<(&str, &reify_ast::Expr)> = occurrences
        .iter()
        .filter_map(|occurrence| match occurrence {
            Occurrence::Let { decl, .. } => Some((decl.name.as_str(), &decl.value)),
            Occurrence::Param {
                member: MemberDecl::Param(decl),
                geometry_default: Some(default),
            } => Some((decl.name.as_str(), *default)),
            Occurrence::Param { .. } => None,
        })
        .collect();
    let geometry = least_fixpoint(&geometry_candidates, |value, geometry| {
        is_geometry_let(value, functions, geometry, &selectors)
    });

    let kinds = occurrences
        .iter()
        .map(|occurrence| match occurrence {
            Occurrence::Let {
                member,
                decl,
                top_level,
            } => (
                MemberKey::of(member),
                let_verdict(&decl.value, *top_level, functions, &geometry, &selectors),
            ),
            Occurrence::Param {
                member,
                geometry_default,
            } => {
                let is_geometry = geometry_default.is_some_and(|default| {
                    is_geometry_let(default, functions, &geometry, &selectors)
                });
                let kind = if is_geometry {
                    LetKind::Geometry
                } else {
                    LetKind::Value
                };
                (MemberKey::of(member), kind)
            }
        })
        .collect();
    MemberKinds { members, kinds }
}

/// One let's verdict against the final geometry and selector sets.
fn let_verdict(
    value: &reify_ast::Expr,
    top_level: bool,
    functions: &[CompiledFunction],
    geometry: &HashSet<&str>,
    selectors: &HashSet<&str>,
) -> LetKind {
    if is_geometry_let(value, functions, geometry, selectors) {
        return LetKind::Geometry;
    }
    if top_level {
        if let Some(shape) = classify_geometry_list_let(value, functions, geometry, selectors) {
            return match shape.within_element_cap() {
                Ok(shape) => LetKind::GeometryList(shape),
                Err(over_cap) => {
                    LetKind::RejectedGeometryList(GeometryListRejection::OverCap(over_cap))
                }
            };
        }
        if let Some(rejection) = geometry_list_rejection(value, functions, geometry, selectors) {
            return LetKind::RejectedGeometryList(rejection);
        }
    }
    if is_selector_expr(value, functions, selectors) {
        LetKind::Selector
    } else {
        LetKind::Value
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry_list::{GeometryListRejection, GeometryListShape, OverCap};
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
                LetKind::RejectedGeometryList(GeometryListRejection::OverCap(OverCap {
                    count: 300,
                    ..
                }))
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

    // ── 9: verdicts belong to occurrences, not names ─────────────────────

    /// The guarded group at `members[index]`.
    fn group_at(members: &[MemberDecl], index: usize) -> &reify_ast::GuardedGroupDecl {
        match &members[index] {
            MemberDecl::GuardedGroup(group) => group,
            other => panic!("members[{index}] is not a guarded group: {other:?}"),
        }
    }

    /// A where arm and its else arm may redeclare one name with different
    /// kinds; each occurrence keeps its own verdict. This is why
    /// [`MemberKinds`] is keyed by occurrence, not by name: a name-keyed table
    /// would give both `x` (and both `p`) one shared verdict.
    #[test]
    fn a_name_redeclared_across_where_and_else_keeps_each_occurrences_kind() {
        let members = members(
            "param c : Length = 1mm\n\
             where c > 0mm {\n\
                 let x = box(1mm, 1mm, 1mm)\n\
                 param p : Solid = box(1mm, 1mm, 1mm)\n\
             } else {\n\
                 let x = 5mm\n\
                 param p : Length = 1mm\n\
             }",
        );
        let kinds = classify(&members);
        let group = group_at(&members, 1);
        for (member, kind, which) in [
            (&group.members[0], LetKind::Geometry, "where-arm `x`"),
            (&group.else_members[0], LetKind::Value, "else-arm `x`"),
            (&group.members[1], LetKind::Geometry, "where-arm `p`"),
            (&group.else_members[1], LetKind::Value, "else-arm `p`"),
        ] {
            assert_eq!(kinds.kind(member), &kind, "{which}");
        }
    }

    /// Asking for the verdict of a let outside the classified slice is a
    /// compiler bug, and fails loudly rather than reading as a Value.
    #[test]
    #[should_panic(expected = "MemberKinds invariant")]
    fn kind_of_a_let_outside_the_classified_slice_panics() {
        let classified = members("let a = box(1mm, 1mm, 1mm)");
        let other = members("let a = box(1mm, 1mm, 1mm)");
        let kinds = classify(&classified);
        kinds.kind(&other[0]);
    }

    /// A param with no resolved type is a compiler bug: reported as an
    /// internal compiler error at the param and poisoned to `Type::Error`,
    /// never silently typed.
    #[test]
    fn a_param_with_no_resolved_type_is_an_internal_compiler_error() {
        let members = members("param g : Length = 1mm");
        let MemberDecl::Param(param) = &members[0] else {
            panic!("members[0] is not a param: {:?}", members[0]);
        };
        let mut diagnostics = Vec::new();
        let ty = ResolvedParamTypes::default().param_type(&members[0], param, &mut diagnostics);
        assert_eq!(ty, Type::Error);
        let [diagnostic] = diagnostics.as_slice() else {
            panic!("exactly one diagnostic expected: {diagnostics:?}");
        };
        assert_eq!(diagnostic.severity, reify_core::Severity::Error);
        assert!(
            diagnostic.message.starts_with("internal compiler error:")
                && diagnostic.message.contains("'g'"),
            "message: {}",
            diagnostic.message
        );
        let [label] = diagnostic.labels.as_slice() else {
            panic!("exactly one label expected: {:?}", diagnostic.labels);
        };
        assert_eq!(label.span, param.span);
    }
}
