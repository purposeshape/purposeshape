use super::*;
use std::collections::{HashMap, HashSet};

use reify_core::{ContentHash, ValueCellId};
use reify_ir::{CompiledFnBody, TraitBound, TraitRef, TypeParam, Value};

use crate::types::{EntityKind, ValueCellKind, Visibility};

fn marker_trait(name: &str) -> CompiledTrait {
    CompiledTrait {
        module: reify_core::ModulePath::single("test"),
        name: name.to_string(),
        is_pub: false,
        doc: None,
        type_params: vec![],
        refinements: vec![],
        required_members: vec![],
        defaults: vec![],
        content_hash: ContentHash(0),
        annotations: vec![],
        pragmas: vec![],
    }
}

fn template_declaring(name: &str, traits: &[&str]) -> TopologyTemplate {
    TopologyTemplate {
        module: reify_core::ModulePath::single("test"),
        name: name.to_string(),
        doc: None,
        entity_kind: EntityKind::Structure,
        visibility: Visibility::Public,
        type_params: vec![],
        trait_bounds: traits.iter().map(|t| t.to_string()).collect(),
        value_cells: vec![],
        constraints: vec![],
        realizations: vec![],
        sub_components: vec![],
        relations: vec![],
        ports: vec![],
        connections: vec![],
        guarded_groups: vec![],
        structure_controlling: HashSet::new(),
        objective: None,
        meta: HashMap::new(),
        content_hash: ContentHash(0),
        is_recursive: false,
        annotations: vec![],
        pragmas: vec![],
        match_arm_groups: vec![],
        forall_templates: vec![],
        assoc_fns: vec![],
        assoc_types: vec![],
    }
}

fn type_param(name: &str, bounds: &[&str]) -> TypeParam {
    TypeParam {
        name: name.to_string(),
        bounds: bounds
            .iter()
            .map(|b| TraitBound {
                trait_ref: TraitRef {
                    name: b.to_string(),
                    type_args: vec![],
                },
            })
            .collect(),
        default: None,
    }
}

/// Registered traits `Seal` and `Gasket`; `SealA` declares `Seal`, `Plain`
/// declares nothing. `Dimension` is a kind, so it is not a registered trait.
struct Fixture {
    traits: Vec<CompiledTrait>,
    templates: Vec<TopologyTemplate>,
}

impl Fixture {
    fn new() -> Self {
        Fixture {
            traits: vec![marker_trait("Seal"), marker_trait("Gasket")],
            templates: vec![
                template_declaring("SealA", &["Seal"]),
                template_declaring("Plain", &[]),
            ],
        }
    }

    fn violations(&self, arg: &Type, tp: &TypeParam, binding: BuiltinBinding) -> Vec<String> {
        let traits: HashMap<String, &CompiledTrait> =
            self.traits.iter().map(|t| (t.name.clone(), t)).collect();
        let templates: HashMap<String, &TopologyTemplate> =
            self.templates.iter().map(|t| (t.name.clone(), t)).collect();
        let registries = TypeArgBoundRegistries {
            templates: &templates,
            traits: &traits,
        };
        type_arg_bound_violations(
            arg,
            tp,
            "Housing",
            binding,
            registries,
            SourceSpan::empty(0),
        )
        .iter()
        .flat_map(|d| d.labels.iter().map(|l| l.message.clone()))
        .collect()
    }
}

const BOTH_BINDINGS: [BuiltinBinding; 2] =
    [BuiltinBinding::Evidence, BuiltinBinding::MayBePlaceholder];

#[test]
fn a_builtin_that_may_be_a_placeholder_gets_no_verdict() {
    let fixture = Fixture::new();
    let tp = type_param("T", &["Seal", "Gasket"]);
    for arg in [Type::Bool, Type::dimensionless_scalar(), Type::length()] {
        assert_eq!(
            fixture.violations(&arg, &tp, BuiltinBinding::MayBePlaceholder),
            Vec::<String>::new(),
            "{arg}"
        );
    }
}

#[test]
fn unjudged_args_get_no_verdict_under_either_binding() {
    let fixture = Fixture::new();
    let tp = type_param("T", &["Seal", "Gasket"]);
    let unjudged = [
        Type::TypeParam("U".to_string()),
        Type::Error,
        Type::Geometry,
        Type::Union(vec![Type::Bool, Type::Int]),
    ];
    for arg in &unjudged {
        for binding in BOTH_BINDINGS {
            assert_eq!(
                fixture.violations(arg, &tp, binding),
                Vec::<String>::new(),
                "{arg} under {binding:?}"
            );
        }
    }
}

#[test]
fn an_evidenced_builtin_fails_each_trait_bound() {
    let fixture = Fixture::new();
    let tp = type_param("T", &["Seal", "Gasket"]);
    assert_eq!(
        fixture.violations(&Type::Bool, &tp, BuiltinBinding::Evidence),
        [
            "builtin type 'Bool' cannot satisfy trait bound 'Seal'",
            "builtin type 'Bool' cannot satisfy trait bound 'Gasket'",
        ]
    );
}

#[test]
fn an_evidenced_builtin_gets_no_verdict_against_a_kind_bound() {
    let fixture = Fixture::new();
    let tp = type_param("Q", &["Dimension", "Seal"]);
    let length = Type::length();
    assert_eq!(
        fixture.violations(&length, &tp, BuiltinBinding::Evidence),
        [format!(
            "builtin type '{length}' cannot satisfy trait bound 'Seal'"
        )]
    );
}

#[test]
fn a_nominal_arg_fails_each_bound_it_does_not_declare_under_either_binding() {
    let fixture = Fixture::new();
    let tp = type_param("T", &["Seal", "Gasket"]);
    for binding in BOTH_BINDINGS {
        assert_eq!(
            fixture.violations(&Type::StructureRef("Plain".to_string()), &tp, binding),
            [
                "'Plain' does not implement 'Seal'",
                "'Plain' does not implement 'Gasket'"
            ],
            "{binding:?}"
        );
        assert_eq!(
            fixture.violations(&Type::StructureRef("SealA".to_string()), &tp, binding),
            ["'SealA' does not implement 'Gasket'"],
            "{binding:?}"
        );
    }
}

/// An applied structure is judged by its head template's declared conformance,
/// whatever its own arguments are, so a builtin inside it does not make it a
/// placeholder.
#[test]
fn an_applied_arg_is_judged_by_its_head_under_either_binding() {
    let fixture = Fixture::new();
    let tp = type_param("T", &["Seal", "Gasket"]);
    for binding in BOTH_BINDINGS {
        assert_eq!(
            fixture.violations(&Type::applied("Plain", vec![Type::Bool]), &tp, binding),
            [
                "'Plain' does not implement 'Seal'",
                "'Plain' does not implement 'Gasket'"
            ],
            "{binding:?}"
        );
        assert_eq!(
            fixture.violations(&Type::applied("SealA", vec![Type::Bool]), &tp, binding),
            ["'SealA' does not implement 'Gasket'"],
            "{binding:?}"
        );
    }
}

fn function(name: &str, type_params: Vec<TypeParam>, return_type: Type) -> CompiledFunction {
    let params = vec![("x".to_string(), Type::Bool)];
    CompiledFunction {
        module: reify_test_support::builders::test_module(),
        name: name.to_string(),
        doc: None,
        is_pub: false,
        param_defaults: CompiledFunction::no_defaults_for(&params),
        params,
        return_type: return_type.clone(),
        body: CompiledFnBody {
            let_bindings: vec![],
            result_expr: CompiledExpr::literal(Value::Undef, return_type),
        },
        content_hash: ContentHash(0),
        annotations: vec![],
        optimized_target: None,
        type_params,
    }
}

fn let_cell(cell_type: Type, init: Option<CompiledExpr>) -> ValueCellDecl {
    ValueCellDecl {
        id: ValueCellId::new("S", "h"),
        kind: ValueCellKind::Let,
        visibility: Visibility::Private,
        is_aux: false,
        cell_type,
        default_expr: init,
        solver_hints: vec![],
        span: SourceSpan::empty(0),
    }
}

/// `mk<T>` is generic and `fixed` is not; both return `Holder<Real>`.
fn holder_functions() -> (Type, Vec<CompiledFunction>) {
    let holder_real = Type::applied("Holder", vec![Type::dimensionless_scalar()]);
    let functions = vec![
        function("mk", vec![type_param("T", &["Solid"])], holder_real.clone()),
        function("fixed", vec![], holder_real.clone()),
    ];
    (holder_real, functions)
}

fn call(name: &str, result_type: &Type) -> CompiledExpr {
    let arg = CompiledExpr::literal(Value::Bool(true), Type::Bool);
    reify_test_support::builders::user_fn_call(name, vec![arg], result_type.clone())
}

#[test]
fn a_cell_typed_by_a_generic_call_may_carry_a_placeholder() {
    let (holder_real, functions) = holder_functions();
    let cell = let_cell(holder_real.clone(), Some(call("mk", &holder_real)));
    assert_eq!(
        value_cell_builtin_binding(&cell, &functions),
        BuiltinBinding::MayBePlaceholder
    );
}

#[test]
fn a_cell_typed_by_a_non_generic_call_is_evidence() {
    let (holder_real, functions) = holder_functions();
    let cell = let_cell(holder_real.clone(), Some(call("fixed", &holder_real)));
    assert_eq!(
        value_cell_builtin_binding(&cell, &functions),
        BuiltinBinding::Evidence
    );
}

#[test]
fn a_cell_whose_type_is_not_its_initializers_type_is_evidence() {
    let (holder_real, functions) = holder_functions();
    let holder_bool = Type::applied("Holder", vec![Type::Bool]);
    let cell = let_cell(holder_bool, Some(call("mk", &holder_real)));
    assert_eq!(
        value_cell_builtin_binding(&cell, &functions),
        BuiltinBinding::Evidence
    );
}

#[test]
fn a_cell_without_an_initializer_is_evidence() {
    let (holder_real, functions) = holder_functions();
    let cell = let_cell(holder_real, None);
    assert_eq!(
        value_cell_builtin_binding(&cell, &functions),
        BuiltinBinding::Evidence
    );
}
