use std::collections::{BTreeMap, BTreeSet};

use reify_core::{PortDirection, Severity, Type, ValueCellId};
use reify_ir::CompiledExpr;

use super::CompilationScope;
use super::module_env_view::{EmptyModuleEnv, EnvWithTables};
use super::sub_facts::{MatchArmSub, ResolvedSub};
use crate::compile_builder::test_support::compile_src;
use crate::type_resolution::EnumTable;
use crate::types::{CompiledModule, GuardedDeclArm, GuardedDeclGroup, TopologyTemplate};

// ── match-arm-group registration (task 2372, step-3) ─────────────────────

fn make_test_group(name: &str) -> GuardedDeclGroup {
    use reify_ir::Value;
    GuardedDeclGroup {
        name: name.to_string(),
        arms: vec![GuardedDeclArm {
            guard_expr: CompiledExpr::literal(Value::Bool(true), Type::Bool),
            guard_value_cell: ValueCellId::new("TestEntity", "__guard_0"),
            arm_type: Type::StructureRef("SomeHead".to_string()),
        }],
    }
}

#[test]
fn register_match_arm_group_stores_in_dedicated_map() {
    let mut scope = CompilationScope::unbound("TestEntity");
    let group = make_test_group("head");
    scope.register_match_arm_group("head", group.clone());
    let retrieved = scope.resolve_match_arm_group("head");
    assert!(
        retrieved.is_some(),
        "group should be retrievable after registration"
    );
    assert_eq!(retrieved.unwrap().name, "head");
    assert_eq!(retrieved.unwrap().arms.len(), 1);
}

#[test]
fn register_match_arm_group_does_not_pollute_names_map() {
    let mut scope = CompilationScope::unbound("TestEntity");
    let group = make_test_group("head");
    scope.register_match_arm_group("head", group);
    assert!(
        scope.resolve("head").is_none(),
        "cluster registration must NOT insert into the regular names map"
    );
    assert!(
        !scope.names.contains_key("head"),
        "names map must remain empty after cluster registration"
    );
}

#[test]
fn resolve_match_arm_group_returns_none_for_unknown_name() {
    let scope = CompilationScope::unbound("TestEntity");
    assert!(
        scope.resolve_match_arm_group("nonexistent").is_none(),
        "resolve_match_arm_group must return None for an unknown name"
    );
}

#[test]
fn register_if_absent_does_not_overwrite() {
    let mut scope = CompilationScope::unbound("TestEntity");

    // Vacant case: register_if_absent should insert and return None.
    let inserted = scope.register_if_absent("y", Type::Bool);
    assert!(
        inserted.is_none(),
        "register_if_absent should return None for a fresh name"
    );
    let (_, ty, _) = scope.names["y"].clone();
    assert_eq!(ty, Type::Bool, "fresh insert should store the given type");

    // Occupied case: register_if_absent must NOT overwrite and must return Some(rejected_ty).
    scope.register("x", Type::dimensionless_scalar());
    let rejected = scope.register_if_absent("x", Type::length());
    assert_eq!(
        rejected,
        Some(Type::length()),
        "register_if_absent should hand back the rejected type on conflict"
    );
    let (_, ty, _) = scope.names["x"].clone();
    assert_eq!(
        ty,
        Type::dimensionless_scalar(),
        "existing type must not be overwritten"
    );
}

/// Task 2612 step-4: registering the same cluster name twice must panic in
/// debug builds via `debug_assert!`.
///
/// The production-path early-return diagnostic in `compile_match_arm_decl_group`
/// (entity.rs) already prevents reaching `register_match_arm_group` a second
/// time for the same name during normal compilation. This unit test exercises
/// the API contract directly — it documents that `register_match_arm_group` is
/// the defensive backstop if that early-return is ever refactored away.
///
/// RED before the `debug_assert!` exists; GREEN after.
#[test]
#[cfg(debug_assertions)]
#[should_panic(expected = "duplicate cluster registration for")]
fn register_match_arm_group_panics_on_duplicate_in_debug_builds() {
    let mut scope = CompilationScope::unbound("TestEntity");
    scope.register_match_arm_group("head", make_test_group("head"));
    // Second call with same name must panic via debug_assert!.
    scope.register_match_arm_group("head", make_test_group("head"));
}

// ── sub_member_is_cross_sub_geometry_or_forward_declared (task 3455) ─────

/// Returns true when the member is a named realization on the sub (e.g. a
/// geometry-producing let binding or geometry param on the child template).
#[test]
fn sub_member_is_cross_sub_geometry_or_forward_declared_returns_true_when_member_is_realization() {
    let mut scope = CompilationScope::unbound("TestEntity");
    scope.record_sub_members(
        "bolt",
        "Bolt",
        Some(ResolvedSub::new(
            BTreeMap::new(),
            BTreeSet::from(["body".to_string()]),
        )),
    );
    assert!(
        scope.sub_member_is_cross_sub_geometry_or_forward_declared("bolt", "body"),
        "should return true when member is a realization"
    );
}

/// Returns true for a forward-declared sub: its record has a structure name
/// but no resolved members (parent compiled before child).
#[test]
fn sub_member_is_cross_sub_geometry_or_forward_declared_returns_true_for_forward_declared_sub() {
    let mut scope = CompilationScope::unbound("TestEntity");
    scope.record_sub_members("bolt", "Bolt", None);
    assert!(
        scope.sub_member_is_cross_sub_geometry_or_forward_declared("bolt", "body"),
        "should return true for forward-declared sub regardless of member name"
    );
}

/// Returns true for the realization member and false for a scalar member when
/// both coexist on a fully-resolved sub.  This is the common production state:
/// a child template with mixed scalar params (`length`) and a geometry param
/// (`body`).  Ensures `has_realization` correctly wins for `body` and that
/// scalar members are NOT mistaken for geometry handles.
#[test]
fn sub_member_is_cross_sub_geometry_or_forward_declared_mixed_sub_realization_wins_scalars_do_not()
{
    let mut scope = CompilationScope::unbound("TestEntity");
    scope.record_sub_members(
        "bolt",
        "Bolt",
        Some(ResolvedSub::new(
            BTreeMap::from([("length".to_string(), Type::length())]),
            BTreeSet::from(["body".to_string()]),
        )),
    );

    // has_realization wins: "body" is one of the record's realization names.
    assert!(
        scope.sub_member_is_cross_sub_geometry_or_forward_declared("bolt", "body"),
        "should return true for the geometry realization member"
    );
    // Scalar member — a member type of the record but NOT a realization.
    assert!(
        !scope.sub_member_is_cross_sub_geometry_or_forward_declared("bolt", "length"),
        "should return false for a scalar member (not a geometry realization)"
    );
    // Completely unknown member — neither a member type nor a realization.
    assert!(
        !scope.sub_member_is_cross_sub_geometry_or_forward_declared("bolt", "missing"),
        "should return false for an unknown member on a fully-populated sub"
    );
}

/// Returns false when the member is neither a realization nor the sub is
/// forward-declared (the record has resolved members, but the queried member
/// is not one of its realization names).
#[test]
fn sub_member_is_cross_sub_geometry_or_forward_declared_returns_false_when_member_is_unknown_on_populated_sub()
 {
    let mut scope = CompilationScope::unbound("TestEntity");
    scope.record_sub_members(
        "bolt",
        "Bolt",
        Some(ResolvedSub::new(
            BTreeMap::from([("length".to_string(), Type::length())]),
            BTreeSet::from(["body".to_string()]),
        )),
    );
    // "head" is neither a realization nor the sub is forward-declared.
    assert!(
        !scope.sub_member_is_cross_sub_geometry_or_forward_declared("bolt", "head"),
        "should return false when member is unknown on a fully-populated sub"
    );
}

/// Returns false when the sub is not registered at all (unknown sub name).
#[test]
fn sub_member_is_cross_sub_geometry_or_forward_declared_returns_false_for_unknown_sub() {
    let scope = CompilationScope::unbound("TestEntity");
    // No sub record at all.
    assert!(
        !scope.sub_member_is_cross_sub_geometry_or_forward_declared("missing", "anything"),
        "should return false for a completely unknown sub"
    );
}

// ── SubFacts: the fill and query seam for a sub's child facts ────────────

/// `source` compiled as module `test`, asserted to carry no Error, so a test
/// that reads its templates reads what a real compile produced.
#[track_caller]
fn compile_fixture(source: &str) -> CompiledModule {
    let module = compile_src(source);
    let errors: Vec<_> = module
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    assert!(
        errors.is_empty(),
        "fixture must compile with no Error: {errors:?}"
    );
    module
}

#[track_caller]
fn template<'m>(module: &'m CompiledModule, name: &str) -> &'m TopologyTemplate {
    module
        .templates
        .iter()
        .find(|t| t.name == name)
        .unwrap_or_else(|| panic!("fixture must declare structure `{name}`"))
}

/// `tmpl`'s value cells as `member → type`: what a resolved sub answers for
/// its member types.
fn value_cell_types(tmpl: &TopologyTemplate) -> BTreeMap<String, Type> {
    tmpl.value_cells
        .iter()
        .map(|vc| (vc.id.member.clone(), vc.cell_type.clone()))
        .collect()
}

fn names(items: &[&str]) -> BTreeSet<String> {
    items.iter().map(|s| (*s).to_owned()).collect()
}

/// (a) A sub recorded with no resolved child is forward-declared: it answers
/// its structure name and nothing else.
#[test]
fn sub_recorded_without_a_child_is_forward_declared_and_answers_only_its_structure_name() {
    let mut scope = CompilationScope::unbound("TestEntity");
    scope.record_sub_members("bolt", "Bolt", None);

    let facts = scope.sub_facts("bolt").expect("a recorded sub has facts");
    assert_eq!(facts.structure_name(), "Bolt");
    assert!(facts.is_forward_declared());
    assert!(facts.member_types().is_none());
    assert!(facts.member_type("x").is_none());
    assert!(!facts.has_realization("x"));
    assert!(facts.port_directions().is_none());
    assert!(facts.declared_member_names().is_none());
    assert!(facts.match_arm_clusters().is_empty());
}

/// (b) A sub recorded with resolved members answers them, tells a
/// realization from a value member, and records no ports.
#[test]
fn sub_recorded_with_members_answers_member_types_and_realizations_but_no_ports() {
    let mut scope = CompilationScope::unbound("TestEntity");
    scope.record_sub_members(
        "bolt",
        "Bolt",
        Some(ResolvedSub::new(
            BTreeMap::from([("length".to_owned(), Type::length())]),
            names(&["body"]),
        )),
    );

    let facts = scope.sub_facts("bolt").expect("a recorded sub has facts");
    assert!(!facts.is_forward_declared());
    assert_eq!(facts.member_type("length"), Some(&Type::length()));
    assert!(facts.has_realization("body"));
    assert!(!facts.has_realization("length"));
    assert!(facts.port_directions().is_none());
}

/// (c) A name nothing recorded answers nothing.
#[test]
fn unrecorded_sub_and_structure_names_answer_none() {
    let scope = CompilationScope::unbound("TestEntity");
    assert!(scope.sub_facts("missing").is_none());
    assert!(scope.structure_trait_bounds("Nope").is_none());
    assert!(scope.structure_assoc_fn_keys("Nope").is_none());
}

/// (d) A later declaration of the same sub name renames its structure, but an
/// unresolved one never erases facts an earlier resolved one recorded.
#[test]
fn later_unresolved_declaration_renames_the_structure_and_keeps_resolved_facts() {
    let mut scope = CompilationScope::unbound("TestEntity");
    scope.record_sub_members(
        "bolt",
        "Bolt",
        Some(ResolvedSub::new(
            BTreeMap::from([("length".to_owned(), Type::length())]),
            BTreeSet::new(),
        )),
    );
    scope.record_sub_members("bolt", "Other", None);

    let facts = scope.sub_facts("bolt").expect("a recorded sub has facts");
    assert_eq!(facts.structure_name(), "Other");
    assert!(!facts.is_forward_declared());
    assert_eq!(
        facts.member_types(),
        Some(&BTreeMap::from([("length".to_owned(), Type::length())]))
    );
}

/// (d) A later RESOLVED declaration of the same sub name replaces the member
/// and port facts wholesale, never merging them: the earlier child's members,
/// realizations, ports and nested match-arm clusters are all gone.
#[test]
fn later_resolved_declaration_replaces_member_and_port_facts_wholesale() {
    let module = compile_fixture(LEAF_SRC);
    let leaf = template(&module, "Leaf");
    let inner = template(&module, "Inner");
    let resolve = |n: &str| module.templates.iter().find(|t| t.name == n);

    let mut scope = CompilationScope::unbound("Asm");
    scope.record_sub("s", "Leaf", Some(leaf), resolve);
    scope.record_sub("s", "Inner", Some(inner), resolve);

    // What `Inner` alone answers: the replaced record must match it exactly.
    let mut only_inner = CompilationScope::unbound("Asm");
    only_inner.record_sub("s", "Inner", Some(inner), resolve);
    let expected = only_inner.sub_facts("s").expect("a recorded sub has facts");

    let facts = scope.sub_facts("s").expect("a recorded sub has facts");
    assert_eq!(facts.structure_name(), "Inner");
    assert_eq!(facts.member_types(), expected.member_types());
    assert_eq!(facts.member_types(), Some(&value_cell_types(inner)));
    assert!(
        facts.member_type("width").is_none(),
        "Leaf's member must not survive the redeclaration"
    );
    assert!(
        !facts.has_realization("body"),
        "Leaf's realization must not survive the redeclaration"
    );
    assert_eq!(facts.port_directions(), expected.port_directions());
    assert!(
        facts.port_direction("a").is_none(),
        "Leaf's port must not survive the redeclaration"
    );
    assert_eq!(
        facts.declared_member_names(),
        expected.declared_member_names()
    );
    assert!(
        facts.match_arm_clusters().is_empty(),
        "Leaf's nested cluster must not survive the redeclaration: {:?}",
        facts.match_arm_clusters()
    );
}

/// (d) A declaration that supplies members but no ports — a match-arm arm, or
/// a cross-crate writer through `record_sub_members` — replaces the member
/// facts and leaves the ports already recorded untouched.
#[test]
fn later_member_only_declaration_replaces_members_and_keeps_recorded_ports() {
    let module = compile_fixture(ARM_LEAVES_SRC);
    let in_leaf = template(&module, "InLeaf");
    let mut scope = CompilationScope::unbound("Asm");
    scope.record_sub("s", "InLeaf", Some(in_leaf), |n| {
        module.templates.iter().find(|t| t.name == n)
    });
    let ports_before = scope
        .sub_facts("s")
        .and_then(|f| f.port_directions())
        .cloned()
        .expect("a resolved plain sub records its ports");
    let declared_before = scope
        .sub_facts("s")
        .and_then(|f| f.declared_member_names())
        .cloned()
        .expect("a resolved plain sub records its declared names");

    let replacement = BTreeMap::from([("x".to_owned(), Type::length())]);
    scope.record_sub_members(
        "s",
        "Other",
        Some(ResolvedSub::new(replacement.clone(), BTreeSet::new())),
    );

    let facts = scope.sub_facts("s").expect("a recorded sub has facts");
    assert_eq!(facts.structure_name(), "Other");
    assert_eq!(facts.member_types(), Some(&replacement));
    assert_eq!(facts.port_directions(), Some(&ports_before));
    assert_eq!(facts.port_direction("p"), Some(PortDirection::In));
    assert_eq!(facts.declared_member_names(), Some(&declared_before));
}

const LEAF_SRC: &str = r#"
enum Mode { Fast, Slow }
trait T { param d : Length }
trait Shape {
    param width : Length
    fn area(self) -> Scalar<Area> { width * width }
}
structure def Inner {
    param k : Length = 1mm
}
structure def Leaf : Shape {
    param width : Length = 2mm
    param mode : Mode = Mode.Fast
    port a : in T { param d : Length = 1mm }
    port b : out T { param d : Length = 1mm }
    let body = box(1mm, 1mm, 1mm)
    match mode {
        Fast => sub c : Inner,
        Slow => sub c : Inner
    }
}
"#;

/// (e) `record_sub` from a real child records every fact a plain sub has:
/// members, realizations, ports, declared names, nested clusters, and the
/// child structure's trait bounds and assoc-fn keys.
#[test]
fn record_sub_from_a_resolved_child_records_every_plain_sub_fact() {
    let module = compile_fixture(LEAF_SRC);
    let leaf = template(&module, "Leaf");
    let mut scope = CompilationScope::unbound("Asm");
    scope.record_sub("leaf", "Leaf", Some(leaf), |n| {
        module.templates.iter().find(|t| t.name == n)
    });

    let facts = scope.sub_facts("leaf").expect("a recorded sub has facts");
    assert_eq!(facts.structure_name(), "Leaf");
    assert!(!facts.is_forward_declared());
    assert_eq!(facts.member_type("width"), Some(&Type::length()));
    assert!(facts.has_realization("body"));

    assert_eq!(facts.port_direction("a"), Some(PortDirection::In));
    assert_eq!(facts.port_direction("b"), Some(PortDirection::Out));
    let port_keys: BTreeSet<String> = facts
        .port_directions()
        .expect("a resolved plain sub records its ports")
        .keys()
        .cloned()
        .collect();
    assert_eq!(port_keys, names(&["a", "b"]));

    let declared = facts
        .declared_member_names()
        .expect("a resolved plain sub records its declared names");
    for name in ["a", "b", "width", "body", "c"] {
        assert!(
            declared.contains(name),
            "declared names lack `{name}`: {declared:?}"
        );
    }

    let clusters = facts.match_arm_clusters();
    assert_eq!(clusters.len(), 1, "one nested cluster: {clusters:?}");
    let (group, per_arm) = &clusters[0];
    assert_eq!(group.name, "c");
    assert_eq!(per_arm.len(), 2);
    for (arm_structure, arm_members) in per_arm {
        assert_eq!(arm_structure, "Inner");
        assert_eq!(arm_members.get("k"), Some(&Type::length()));
    }

    assert_eq!(
        scope.structure_trait_bounds("Leaf"),
        Some(leaf.trait_bounds.as_slice())
    );
    let keys = scope
        .structure_assoc_fn_keys("Leaf")
        .expect("a resolved child records its assoc-fn keys");
    assert!(
        keys.contains(&("Shape".to_owned(), "area".to_owned())),
        "assoc-fn keys lack (Shape, area): {keys:?}"
    );
}

/// (e) `record_sub` with no child is forward-declared: no ports, and no facts
/// for its structure.
#[test]
fn record_sub_without_a_child_is_forward_declared_with_no_ports_and_no_structure_facts() {
    let module = compile_fixture(LEAF_SRC);
    let mut scope = CompilationScope::unbound("Asm");
    scope.record_sub("late", "Late", None, |n| {
        module.templates.iter().find(|t| t.name == n)
    });

    let facts = scope.sub_facts("late").expect("a recorded sub has facts");
    assert!(facts.is_forward_declared());
    assert!(facts.port_directions().is_none());
    assert!(scope.structure_trait_bounds("Late").is_none());
}

const ARM_LEAVES_SRC: &str = r#"
trait T { param d : Length }
trait Marked { param d : Length }
structure def InLeaf : Marked {
    param d : Length = 1mm
    port p : in T { param d : Length = 1mm }
}
structure def OutLeaf {
    port p : out T { param d : Length = 2mm }
}
structure def AgreeLeaf {
    param q : Length = 3mm
    port p : in T { param d : Length = 3mm }
}
"#;

fn arm<'t>(
    structure_name: &'t str,
    child: Option<&'t TopologyTemplate>,
) -> Option<MatchArmSub<'t>> {
    Some(MatchArmSub {
        sub_name: "s",
        structure_name,
        child,
    })
}

/// (f) Arms that agree on a port keep it; declared names are the union; the
/// member types and structure name are the last arm's.
#[test]
fn cluster_keeps_agreed_ports_unions_declared_names_and_takes_the_last_arm_members() {
    let module = compile_fixture(ARM_LEAVES_SRC);
    let in_leaf = template(&module, "InLeaf");
    let agree_leaf = template(&module, "AgreeLeaf");
    let mut scope = CompilationScope::unbound("Asm");
    scope.record_match_arm_cluster(
        Some("s"),
        &[
            arm("InLeaf", Some(in_leaf)),
            arm("AgreeLeaf", Some(agree_leaf)),
        ],
    );

    let facts = scope.sub_facts("s").expect("the cluster's sub has facts");
    assert_eq!(facts.port_direction("p"), Some(PortDirection::In));
    let declared = facts
        .declared_member_names()
        .expect("every arm resolved, so declared names are known");
    assert!(
        declared.contains("q"),
        "union keeps AgreeLeaf's `q`: {declared:?}"
    );
    assert!(declared.contains("p"));
    assert_eq!(facts.member_types(), Some(&value_cell_types(agree_leaf)));
    assert_eq!(facts.structure_name(), "AgreeLeaf");
}

/// (f) Arms that disagree on a port's direction drop it from the cluster's
/// ports, which stay present.
#[test]
fn cluster_drops_a_port_whose_direction_the_arms_disagree_on() {
    let module = compile_fixture(ARM_LEAVES_SRC);
    let mut scope = CompilationScope::unbound("Asm");
    scope.record_match_arm_cluster(
        Some("s"),
        &[
            arm("InLeaf", Some(template(&module, "InLeaf"))),
            arm("OutLeaf", Some(template(&module, "OutLeaf"))),
        ],
    );

    let ports = scope
        .sub_facts("s")
        .and_then(|f| f.port_directions())
        .expect("a cluster always records its folded ports");
    assert!(
        !ports.contains_key("p"),
        "contested port must be dropped: {ports:?}"
    );
}

/// (f) An unresolvable arm empties the cluster's ports (present, empty),
/// leaves its declared names unknown, and does not erase the members of the
/// last arm that resolved; the structure name is still the last arm's.
#[test]
fn cluster_with_an_unresolvable_arm_has_empty_ports_unknown_names_and_last_resolved_members() {
    let module = compile_fixture(ARM_LEAVES_SRC);
    let in_leaf = template(&module, "InLeaf");
    let mut scope = CompilationScope::unbound("Asm");
    scope.record_match_arm_cluster(
        Some("s"),
        &[arm("InLeaf", Some(in_leaf)), arm("Later", None)],
    );

    let facts = scope.sub_facts("s").expect("the cluster's sub has facts");
    assert_eq!(facts.port_directions(), Some(&BTreeMap::new()));
    assert!(facts.declared_member_names().is_none());
    assert_eq!(facts.member_types(), Some(&value_cell_types(in_leaf)));
    assert_eq!(facts.structure_name(), "Later");
    assert!(!facts.is_forward_declared());
}

/// (f) A cluster none of whose arms resolve is forward-declared yet still
/// answers a present, empty port map.
#[test]
fn cluster_with_no_resolvable_arm_is_forward_declared_with_present_empty_ports() {
    let mut scope = CompilationScope::unbound("Asm");
    scope.record_match_arm_cluster(Some("s"), &[arm("Early", None), arm("Later", None)]);

    let facts = scope.sub_facts("s").expect("the cluster's sub has facts");
    assert!(facts.is_forward_declared());
    assert_eq!(facts.port_directions(), Some(&BTreeMap::new()));
    assert!(facts.declared_member_names().is_none());
}

/// (f) A non-`sub` arm reads like an unresolvable one: empty ports, unknown
/// declared names.
#[test]
fn cluster_with_a_non_sub_arm_has_empty_ports_and_unknown_names() {
    let module = compile_fixture(ARM_LEAVES_SRC);
    let mut scope = CompilationScope::unbound("Asm");
    scope.record_match_arm_cluster(
        Some("s"),
        &[arm("InLeaf", Some(template(&module, "InLeaf"))), None],
    );

    let facts = scope.sub_facts("s").expect("the cluster's sub has facts");
    assert_eq!(facts.port_directions(), Some(&BTreeMap::new()));
    assert!(facts.declared_member_names().is_none());
}

/// (f) With no logical name, each arm's own record still carries its member
/// facts, but no ports are folded onto it.
#[test]
fn cluster_without_a_logical_name_records_arm_members_but_no_ports() {
    let module = compile_fixture(ARM_LEAVES_SRC);
    let in_leaf = template(&module, "InLeaf");
    let mut scope = CompilationScope::unbound("Asm");
    scope.record_match_arm_cluster(None, &[arm("InLeaf", Some(in_leaf))]);

    let facts = scope.sub_facts("s").expect("the arm's sub has facts");
    assert_eq!(facts.member_types(), Some(&value_cell_types(in_leaf)));
    assert!(facts.port_directions().is_none());
}

/// (f) Every RESOLVED arm's structure gets its trait bounds and assoc-fn
/// keys; an unresolvable arm's structure gets none.
#[test]
fn cluster_records_structure_facts_for_every_resolved_arm_only() {
    let module = compile_fixture(ARM_LEAVES_SRC);
    let in_leaf = template(&module, "InLeaf");
    let out_leaf = template(&module, "OutLeaf");
    let mut scope = CompilationScope::unbound("Asm");
    scope.record_match_arm_cluster(
        Some("s"),
        &[
            arm("InLeaf", Some(in_leaf)),
            arm("OutLeaf", Some(out_leaf)),
            arm("Later", None),
        ],
    );

    assert_eq!(
        scope.structure_trait_bounds("InLeaf"),
        Some(in_leaf.trait_bounds.as_slice())
    );
    assert_eq!(
        scope.structure_trait_bounds("OutLeaf"),
        Some(out_leaf.trait_bounds.as_slice())
    );
    assert!(scope.structure_assoc_fn_keys("InLeaf").is_some());
    assert!(scope.structure_assoc_fn_keys("OutLeaf").is_some());
    assert!(scope.structure_trait_bounds("Later").is_none());
    assert!(scope.structure_assoc_fn_keys("Later").is_none());
}

// ── The module env and provider every scope carries (#11488) ─────────────

/// A scope built over a real module env and a provider reports the env's path
/// and the provider's modules, and a clone (the lambda / quantifier /
/// match-arm derivation) reports the same.
#[test]
fn a_scope_carries_its_module_env_and_provider() {
    use crate::compile_builder::module_env::{ModuleEnv, ModuleEnvs, OwnDefinitions};
    use crate::compile_builder::test_support::parse_at;

    let lib = crate::compile(&parse_at("lib", "pub structure def Gear { }"));
    let main = crate::compile_with_prelude(
        &parse_at("main", "structure def Widget { }"),
        std::slice::from_ref(&lib),
    );
    let env = ModuleEnv::of(OwnDefinitions::compiled(&main), &[&lib]);
    let envs = ModuleEnvs::of_graph([&lib]);

    let scope = CompilationScope::new("E", &env, &envs);
    assert_eq!(scope.module.path(), &main.path);
    let held = scope
        .provider
        .compiled_module(&lib.path)
        .expect("the scope's provider holds lib");
    assert!(std::ptr::eq(held, &lib));

    let derived = scope.clone();
    assert_eq!(derived.module.path(), &main.path);
    let held = derived
        .provider
        .compiled_module(&lib.path)
        .expect("a derived scope keeps the provider");
    assert!(std::ptr::eq(held, &lib));
    assert!(
        derived.module.constructor("Widget").is_some(),
        "a derived scope keeps the env"
    );
}

/// A scope's member-walk registry is its env's: over a real env, the very
/// map of the env's ctor view, which holds the env's own templates of every
/// kind; over the empty env, none. Every writer therefore hands one env, and
/// the constructor role and the member walk cannot read different maps.
#[test]
fn a_scopes_member_walk_registry_is_its_envs() {
    use super::module_env_view::{EmptyModuleEnv, NoModules};
    use crate::compile_builder::module_env::{ModuleEnv, OwnDefinitions};
    use crate::compile_builder::test_support::parse_at;

    let main = crate::compile(&parse_at(
        "main",
        "structure def Widget { }\noccurrence def Run { }",
    ));
    let env = ModuleEnv::of(OwnDefinitions::compiled(&main), &[]);
    let scope = CompilationScope::new("E", &env, &NoModules);
    let registry = scope
        .template_registry
        .expect("a scope over a real env walks members through its ctor view");
    assert!(std::ptr::eq(registry, env.ctor_view()));
    assert!(
        registry.contains_key("Widget") && registry.contains_key("Run"),
        "NON-VACUITY: the registry holds the env's own structure and occurrence: {:?}",
        registry.keys().collect::<Vec<_>>()
    );

    let empty = EmptyModuleEnv::at(&main.path);
    let scope = CompilationScope::new("E", &empty, &NoModules);
    assert!(scope.template_registry.is_none());
}

/// A scope over the empty env names its module and binds no constructor.
#[test]
fn a_scope_over_an_empty_env_binds_no_constructor() {
    use super::module_env_view::{EmptyModuleEnv, NoModules};

    let p = reify_core::ModulePath::single("m");
    let empty = EmptyModuleEnv::at(&p);
    let scope = CompilationScope::new("E", &empty, &NoModules);
    assert_eq!(scope.module.path(), &p);
    for name in ["Widget", "Material", "E"] {
        assert!(scope.module.constructor(name).is_none());
    }
    assert!(scope.provider.compiled_module(&p).is_none());
}

// ── a scope over an overlay of its own env (task #11489) ─────────────────

/// `with_tables` derives a scope that keeps every binding of its source and
/// reads the overlay's enum and function tables.
#[test]
fn a_scope_with_tables_keeps_its_bindings_and_answers_the_overlays_tables() {
    let m = compile_src(
        "structure def W { }\nenum Shade { Light, Dark }\nfn twice(x: Real) -> Real { x * 2.0 }\n",
    );
    assert!(
        !m.enum_defs.is_empty() && !m.functions.is_empty() && !m.templates.is_empty(),
        "NON-VACUITY: the fixture defines a template, an enum and a function"
    );
    let registry: std::collections::HashMap<String, &TopologyTemplate> =
        m.templates.iter().map(|t| (t.name.clone(), t)).collect();

    let mut scope = CompilationScope::unbound("TestEntity");
    scope.register("x", Type::dimensionless_scalar());
    scope.set_template_registry(&registry);

    let table = EnumTable::all_nameable_borrowed(&m.enum_defs);
    let overlay = scope.tables_overlay(&table, &m.functions);
    let derived = scope.with_tables(&overlay);

    assert!(
        derived.resolve("x").is_some(),
        "the registered name resolves"
    );
    assert_eq!(derived.entity_name, scope.entity_name);
    assert!(std::ptr::eq(
        derived.template_registry.expect("the registry is kept"),
        &registry,
    ));
    assert_eq!(derived.module.path(), scope.module.path());
    assert!(std::ptr::eq(derived.module.enum_table(), &table));
    assert!(std::ptr::eq(
        derived.module.function_table(),
        m.functions.as_slice()
    ));
}

/// An overlay of another env would change the derived scope's bindings, so
/// debug builds refuse it. Outside `scope` only another scope's
/// `tables_overlay` can make one; this test wraps it directly.
#[test]
#[cfg(debug_assertions)]
#[should_panic(expected = "with_tables: the overlay must be over the scope's own env")]
fn a_scope_with_tables_over_another_envs_overlay_panics_in_debug_builds() {
    let scope = CompilationScope::unbound("TestEntity");
    let other_path = reify_core::ModulePath::single("other");
    let other = EmptyModuleEnv::at(&other_path);
    let overlay = super::TablesOverlay(EnvWithTables::over(&other, EnumTable::empty(), &[]));
    let _ = scope.with_tables(&overlay);
}
