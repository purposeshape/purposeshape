//! Finding what a cell's unit asks that no kind of this crate evaluates
//! yet (`Unbuilt`). A cell that asks one answers this crate's failure under
//! `no-kind-supplied`, naming it: never a default.
//!
//! Forms of the tree, and of the body of every function written in source
//! the unit reaches, are found by one census before the first round: the
//! evaluator has no hook for them, and some panic without engine context.
//! The census is conservative: a form in an arm no round would take, or in
//! a function no round calls, still counts. Reads are the reader's to find,
//! when the walk asks for one, so a read in an untaken arm fails nothing
//! (rule A). A constructor call and a call of a function written in source
//! are built (#10651), save a compute call: a call of a function with an
//! optimized target is refused naming its target
//! ([`Unbuilt::ComputeCall`]) wherever the census finds it, since evaluated
//! it would answer the function's body in place of its compute target, a
//! placeholder for the FEA targets. A member read on a structure value is
//! built too, whatever its receiver and wherever it is written: the walk
//! reads a field the value carries and opens the value for any other member
//! (#10652).
//! Geometry is built (geometry-on-the-core 5.5): a shape, a selector call
//! over one and a conditional of two are descriptions the evaluator makes,
//! and a geometry member of another instance, a sub's geometry `let` or
//! parameter or a structure value's member, is a read. What only geometry
//! leaf θ (#12302) routes is refused ([`Unbuilt::SelectorOrGeometry`]): an
//! ad-hoc selector, a selector resolved to its sub-shapes, `single` of a
//! selector, a selector call other than a composition taken over another
//! selector, and any node typed `Feature`.
//! Inside a function body every state test is refused,
//! `determined` included: no determinacy map is there, and `determined`
//! would answer undefined rather than refuse. Outside one, `determined` is
//! built, and so are `constrained`, `partially_determined` and
//! `undetermined` of a value read of a member of an instance: a reference
//! of the unit whose steps end in a member step no `/braces` step precedes,
//! since only an instance declares the `constrained` node they read. Of
//! anything else, an instance read as a value, a structural query or
//! presence test of one, or a `let` of a sub's braces, they are refused.
//! A read of a top-level field by name is refused: no reference names it,
//! and the reader would answer it undefined (#11899).
//! A call the existing compile
//! left a built-in's although it names a function written in source, which
//! the second output finds ([`Unit::unresolved_call`]), is refused after
//! every form: evaluated, it would answer undefined. After that, a unit
//! reaching two functions with one name and the same parameter types,
//! which the second output finds too
//! ([`Unit::indistinguishable_functions`]), is refused: evaluated, one of
//! them would be called for both.

use std::ops::ControlFlow;

use reify_core::{FIELD_ENTITY_PREFIX, PathStep, Type};
use reify_eval_source::{Reference, ReferenceRead, ReferenceTable, Unit};
use reify_ir::{CompiledExpr, CompiledExprKind, CompiledFunction, DeterminacyPredicateKind};

use crate::failure::Unbuilt;

/// The first form of `unit`'s tree, in pre-order, then of each of its
/// reached functions' parameter defaults, `let`s and result in turn, that no
/// kind evaluates yet; failing that, a call the compile left unresolved;
/// failing that, two reached functions with one name and the same
/// parameter types.
pub(crate) fn census(unit: &Unit) -> Option<Unbuilt> {
    forms(&unit.tree, &unit.functions, &unit.references)
        .or_else(|| unit.unresolved_call().map(|_| Unbuilt::UnresolvedCall))
        .or_else(|| {
            unit.indistinguishable_functions()
                .map(|_| Unbuilt::IndistinguishableFunctions)
        })
}

fn forms(
    tree: &CompiledExpr,
    functions: &[CompiledFunction],
    references: &ReferenceTable,
) -> Option<Unbuilt> {
    let bodies = functions.iter().flat_map(|function| {
        let defaults = function.param_defaults.iter().flatten();
        let lets = function.body.let_bindings.iter().map(|(_, value)| value);
        defaults
            .chain(lets)
            .chain(std::iter::once(&function.body.result_expr))
    });
    let tree = std::iter::once((tree, false));
    tree.chain(bodies.map(|body| (body, true)))
        .find_map(|(node, in_function)| {
            visit(node, in_function, references, functions).break_value()
        })
}

fn visit(
    node: &CompiledExpr,
    in_function: bool,
    references: &ReferenceTable,
    functions: &[CompiledFunction],
) -> ControlFlow<Unbuilt> {
    if let Some(unbuilt) = unbuilt_form(node, in_function, references, functions) {
        return ControlFlow::Break(unbuilt);
    }
    node.try_for_each_child(&mut |child| visit(child, in_function, references, functions))
}

/// A read is the reader's to answer, whatever its type: a read of a
/// geometry member whose shape is not made is blocked (scenario G1). A
/// node typed geometry or selector is the evaluator's to describe, save
/// what θ (#12302) routes. A call of a function written in source is
/// looked up as the evaluator looks it up, by its callee (C-I8); one whose
/// callee is not in the table is the reader's to answer.
fn unbuilt_form(
    node: &CompiledExpr,
    in_function: bool,
    references: &ReferenceTable,
    functions: &[CompiledFunction],
) -> Option<Unbuilt> {
    if node.result_type == Type::Feature
        || single_of_a_selector(node)
        || a_selector_over_a_selection(node)
    {
        return Some(Unbuilt::SelectorOrGeometry);
    }
    match &node.kind {
        CompiledExprKind::DeterminacyPredicate { .. } if in_function => Some(Unbuilt::StateTest),
        CompiledExprKind::DeterminacyPredicate { kind, cell } => match kind {
            DeterminacyPredicateKind::Determined => None,
            DeterminacyPredicateKind::Undetermined
            | DeterminacyPredicateKind::Constrained
            | DeterminacyPredicateKind::PartiallyDetermined => {
                let admitted = references
                    .get(cell)
                    .is_some_and(names_a_member_of_an_instance);
                (!admitted).then_some(Unbuilt::StateTest)
            }
        },
        CompiledExprKind::AdHocSelector { .. } | CompiledExprKind::ResolveSelector { .. } => {
            Some(Unbuilt::SelectorOrGeometry)
        }
        CompiledExprKind::PurposeReflectiveAggregation { .. }
        | CompiledExprKind::ReflectiveCellList(_) => Some(Unbuilt::PurposeReflection),
        CompiledExprKind::MetaAccess { .. } => Some(Unbuilt::MetaAccess),
        CompiledExprKind::ValueRef(id) if id.entity == FIELD_ENTITY_PREFIX => {
            Some(Unbuilt::FieldRead)
        }
        CompiledExprKind::UserFunctionCall { callee, args } => {
            reify_expr::find_matching_compiled_function(functions, callee, args)
                .and_then(|function| function.optimized_target.clone())
                .map(|target| Unbuilt::ComputeCall { target })
        }
        CompiledExprKind::Literal(_)
        | CompiledExprKind::StructureInstanceCtor { .. }
        | CompiledExprKind::ValueRef(_)
        | CompiledExprKind::CrossSubGeometryRef(_)
        | CompiledExprKind::BinOp { .. }
        | CompiledExprKind::UnOp { .. }
        | CompiledExprKind::FunctionCall { .. }
        | CompiledExprKind::Conditional { .. }
        | CompiledExprKind::Match { .. }
        | CompiledExprKind::Lambda { .. }
        | CompiledExprKind::ListLiteral(_)
        | CompiledExprKind::SetLiteral(_)
        | CompiledExprKind::MapLiteral(_)
        | CompiledExprKind::IndexAccess { .. }
        | CompiledExprKind::MethodCall { .. }
        | CompiledExprKind::Quantifier { .. }
        | CompiledExprKind::OptionSome(_)
        | CompiledExprKind::OptionNone
        | CompiledExprKind::RangeConstructor { .. }
        | CompiledExprKind::VariantCtor { .. } => None,
    }
}

/// Whether `node` calls the built-in `single` on a selector, of one kind or
/// of any ([`reify_expr::is_selector_type`]): coerced to the one sub-shape
/// it picks, which only a realized shape answers (#12302).
fn single_of_a_selector(node: &CompiledExpr) -> bool {
    let CompiledExprKind::FunctionCall { function, args } = &node.kind else {
        return false;
    };
    function.name == "single"
        && args.iter().any(|argument| {
            reify_expr::is_selector_type(&argument.result_type)
                || matches!(
                    argument.kind,
                    CompiledExprKind::AdHocSelector { .. }
                        | CompiledExprKind::ResolveSelector { .. }
                )
        })
}

/// Whether `node` is a selector call, not a composition, taken over another
/// selector (`edges(face(body, "root"))`, `edges(faces(body))`), each typed
/// a selector as [`reify_expr::is_selector_type`] says: the
/// evaluator describes a selector leaf only over a shape, so evaluated it
/// would answer undefined with no failure. Only a realized shape answers it
/// (#12302).
fn a_selector_over_a_selection(node: &CompiledExpr) -> bool {
    let CompiledExprKind::FunctionCall { function, args } = &node.kind else {
        return false;
    };
    reify_expr::is_selector_type(&node.result_type)
        && !reify_expr::is_selector_composition(&function.name)
        && args.first().is_some_and(|first| {
            reify_expr::is_selector_type(&first.result_type)
                || matches!(
                    first.kind,
                    CompiledExprKind::AdHocSelector { .. }
                        | CompiledExprKind::ResolveSelector { .. }
                )
        })
}

/// Whether `reference`, a reference of a unit, is a value read of a member
/// of an instance: its steps end in a member step no `/braces` step
/// precedes. A structural query, a presence test or an argument's unknown
/// of that path is none.
pub(super) fn names_a_member_of_an_instance(reference: &Reference) -> bool {
    if reference.read != ReferenceRead::Value {
        return false;
    }
    match reference.steps.as_slice() {
        [.., PathStep::Braces, PathStep::Member(_)] => false,
        [.., PathStep::Member(_)] => true,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use reify_core::{PathName, PathStep};
    use reify_ir::CompiledExprKind;

    use super::census;
    use crate::failure::Unbuilt;
    use crate::test_support::{compiled, compiled_with_imports, in_entry, member_of, member_unit};

    const SOURCE: &str = "structure def Plate { param t : Length = 1mm }\n\
                          fn twice(x : Length) -> Length { x * 2 }\n\
                          structure def A { param t : Length = 1mm  sub s : Plate  \
                          let e = self.s  \
                          let c = Plate()  \
                          let f = twice(t)  \
                          let k = constrained(t)  \
                          let pd = partially_determined(t)  \
                          let u = undetermined(t)  \
                          let ks = constrained(self.s.t)  \
                          let ke = constrained(self.e.t)  \
                          let kv = constrained(self.s)  \
                          let kq = constrained(self.s.children)  \
                          let kp = constrained(present(self.s))  \
                          let pdq = partially_determined(self.s.children)  \
                          let up = undetermined(present(self.s))  \
                          let plain = t * 2 + 1mm  \
                          let d = if determined(self.s.t) then t else 0mm  \
                          sub b : Plate { let w = t * 2  let kw = constrained(w) } }\n";

    fn census_of(member: &str) -> Option<Unbuilt> {
        let definitions = compiled(SOURCE);
        let unit = member_unit(&definitions, "A", member);
        census(unit)
    }

    /// Built by #10651: these two once pinned `MakingAnInstance` and
    /// `UserFunction`, which no longer exist.
    #[test]
    fn making_an_instance_and_a_user_function_are_built() {
        assert_eq!(census_of("c"), None);
        assert_eq!(census_of("f"), None);
    }

    /// Functions with a state test in a parameter default, a `let`, and the
    /// result: `determined` is refused there too, as no determinacy map is.
    const IN_FUNCTIONS: &str = "fn d(x : Length) -> Bool { determined(x) }\n\
                                fn k(x : Length) -> Bool { let y = constrained(x); y }\n\
                                fn twice(x : Length) -> Length { x * 2 }\n\
                                structure def F { param t : Length = 1mm  \
                                let via_result = d(t)  \
                                let via_let = k(t)  \
                                let plain = twice(t) }\n";

    fn census_in_functions(member: &str) -> Option<Unbuilt> {
        let definitions = compiled(IN_FUNCTIONS);
        let unit = member_unit(&definitions, "F", member);
        census(unit)
    }

    #[test]
    fn every_state_test_in_a_reached_function_body_is_not_built() {
        assert_eq!(census_in_functions("via_result"), Some(Unbuilt::StateTest));
        assert_eq!(census_in_functions("via_let"), Some(Unbuilt::StateTest));
        assert_eq!(census_in_functions("plain"), None);
    }

    /// A state test of a member of an instance is built: of the instance's
    /// own, of a sub's, and of an instance opened from a value.
    #[test]
    fn a_state_test_of_a_member_of_an_instance_is_built() {
        for member in ["k", "pd", "u", "ks", "ke"] {
            assert_eq!(census_of(member), None, "`{member}`");
        }
    }

    /// `constrained` answers for a value read of a member of an instance:
    /// an instance read as a value, a structural query or presence test of
    /// one, or a `let` of a sub's braces, is none.
    #[test]
    fn a_state_test_of_what_is_no_member_of_an_instance_is_not_built() {
        assert_eq!(census_of("kv"), Some(Unbuilt::StateTest), "`self.s`");
        let definitions = compiled(SOURCE);
        let braces_let = member_of(&definitions, "A", "b")
            .braces
            .as_ref()
            .and_then(|braces| {
                braces
                    .iter()
                    .find(|member| member.name.as_ref().is_some_and(|n| n.as_str() == "kw"))
            })
            .and_then(|member| member.unit)
            .expect("`b`'s braces write `kw` with a unit");
        let unit = definitions
            .get(&in_entry("A"))
            .expect("SOURCE defines A")
            .units
            .get(braces_let);
        assert_eq!(census(unit), Some(Unbuilt::StateTest), "a braces `let`");
    }

    #[test]
    fn a_state_test_of_a_query_or_presence_of_a_sub_is_not_built() {
        for member in ["kq", "kp", "pdq", "up"] {
            assert_eq!(census_of(member), Some(Unbuilt::StateTest), "`{member}`");
        }
    }

    #[test]
    fn arithmetic_and_determined_are_built() {
        assert_eq!(census_of("plain"), None);
        assert_eq!(census_of("d"), None);
    }

    /// Calls the existing compile leaves a built-in's although they name a
    /// function written in source (#7686): a function calling itself, one
    /// computing a number so, and one calling a function declared after it,
    /// which the unit does not otherwise reach. A function calling a
    /// built-in, and the built-in called inline, stay built.
    const UNRESOLVED: &str = "structure def Plate { param t : Length }\n\
                              fn rec(n : Int) -> Plate { if n <= 0 then Plate(t: 1mm) else rec(n - 1) }\n\
                              fn fact(n : Int) -> Int { if n <= 0 then 1 else n * fact(n - 1) }\n\
                              fn early(n : Int) -> Int { later(n) }\n\
                              fn later(n : Int) -> Int { n + 1 }\n\
                              fn positive(x : Real) -> Real { abs(x) }\n\
                              structure def A { let r = rec(2)  let f = fact(3) == 6  \
                              let e = early(3)  let p = positive(-2.0)  let a = abs(-2.0) }\n";

    #[test]
    fn a_call_the_compile_left_unresolved_is_not_built() {
        let definitions = compiled(UNRESOLVED);
        for (member, called) in [("r", "rec"), ("f", "fact"), ("e", "later")] {
            let unit = member_unit(&definitions, "A", member);
            assert_eq!(unit.unresolved_call(), Some(called), "{member}");
            assert_eq!(census(unit), Some(Unbuilt::UnresolvedCall), "{member}");
        }
        for member in ["p", "a"] {
            let unit = member_unit(&definitions, "A", member);
            assert_eq!(unit.unresolved_call(), None, "{member}");
            assert_eq!(census(unit), None, "{member}");
        }
    }

    /// A read of a top-level field, which the second output lowers as the
    /// existing compile does, answers this crate's failure: no reference
    /// names it, and the reader would answer it undefined.
    #[test]
    fn a_read_of_a_top_level_field_is_not_built() {
        let definitions = compiled(
            "import std.fields\n\
             field def f_double : Real -> Real { source = analytical { |x| 2.0 * x } }\n\
             structure def A { let v = sample(f_double, 3.0)  let w = 2.0 }\n",
        );
        assert_eq!(
            census(member_unit(&definitions, "A", "v")),
            Some(Unbuilt::FieldRead)
        );
        assert_eq!(census(member_unit(&definitions, "A", "w")), None);
    }

    /// Two library modules' private `helper`s, one name and the same
    /// parameter types: `both` reaches the two, `one` reaches a's only.
    #[test]
    fn two_functions_the_evaluator_cannot_tell_apart_are_not_built() {
        let main = "module main\nimport a\nimport b\n\
                    structure def A { param t : Length = 1mm  \
                    let both = doubled(t) + tripled(t)  let one = doubled(t) }\n";
        let a = "module a\n\
                 fn helper(x : Length) -> Length { x * 2 }\n\
                 pub fn doubled(x : Length) -> Length { helper(x) }\n";
        let b = "module b\n\
                 fn helper(x : Length) -> Length { x * 3 }\n\
                 pub fn tripled(x : Length) -> Length { helper(x) }\n";
        let definitions = compiled_with_imports(main, &[("a.ri", a), ("b.ri", b)]);
        assert_eq!(
            census(member_unit(&definitions, "A", "both")),
            Some(Unbuilt::IndistinguishableFunctions)
        );
        assert_eq!(census(member_unit(&definitions, "A", "one")), None);
    }

    /// A function with an optimized target, `doubled` of one argument, and
    /// an overload of it with none: a call of the first is a compute call,
    /// directly, through a reached function's body, or in an arm no round
    /// takes.
    const COMPUTE: &str = "@optimized(\"test::doubled\")\n\
                           fn doubled(x : Length) -> Length { x * 2 }\n\
                           fn doubled(x : Length, k : Real) -> Length { x * k }\n\
                           fn via(x : Length) -> Length { doubled(x) }\n\
                           structure def C { param t : Length = 1mm  \
                           let direct = doubled(t)  \
                           let through = via(t)  \
                           let untaken = if t > 1m then doubled(t) else t  \
                           let other = doubled(t, 2.0) }\n";

    #[test]
    fn a_compute_call_is_not_built_naming_its_target() {
        let definitions = compiled(COMPUTE);
        for member in ["direct", "through", "untaken"] {
            assert_eq!(
                census(member_unit(&definitions, "C", member)),
                Some(Unbuilt::ComputeCall {
                    target: "test::doubled".to_string()
                }),
                "`{member}`"
            );
        }
    }

    /// The census refuses the function the evaluator's lookup resolves the
    /// call to, not every function of its name.
    #[test]
    fn a_call_of_an_overload_with_no_optimized_target_is_built() {
        let definitions = compiled(COMPUTE);
        assert_eq!(census(member_unit(&definitions, "C", "other")), None);
    }

    /// A call of a function with an optimized target relying on a parameter
    /// default of `undef`, whose filled-in literal the compile types `Error`,
    /// resolves to the function the compiler chose: evaluation looks its
    /// callee up by module, name and declared parameter types (PRD
    /// cross-module-lexical-scoping C-I8), so it is a compute call naming its
    /// target. (While evaluation re-resolved calls by argument types, it
    /// resolved to no overload and was the reader's to answer.)
    #[test]
    fn a_call_relying_on_an_undef_default_of_a_compute_function_names_its_target() {
        let definitions = compiled(
            "@optimized(\"test::padded\")\n\
             fn padded(x : Length = undef) -> Length { x * 2 }\n\
             structure def P { let p = padded() }\n",
        );
        let unit = member_unit(&definitions, "P", "p");
        assert!(
            unit.functions
                .iter()
                .any(|function| function.optimized_target.as_deref() == Some("test::padded")),
            "the unit reaches `padded`, with its optimized target"
        );
        match &unit.tree.kind {
            CompiledExprKind::UserFunctionCall { callee, args } => assert!(
                reify_expr::find_matching_compiled_function(&unit.functions, callee, args)
                    .is_some_and(|function| function.name == "padded"),
                "the call resolves to `padded`"
            ),
            other => panic!("`p` is a call of `padded`, not {other:?}"),
        }
        assert_eq!(
            census(unit),
            Some(Unbuilt::ComputeCall {
                target: "test::padded".to_string()
            })
        );
    }

    /// Scenario F1's call of a stdlib compute function.
    #[test]
    fn a_stdlib_compute_call_names_its_target() {
        let definitions = compiled(
            "import std.materials.fea\n\
             import std.si_units\n\
             import std.solver.elastic\n\
             structure def Cantilever { param length : Length = 1000mm  \
             let result = solve_elastic_static(Steel_AISI_1045(), 1000mm, 100mm, 100mm, \
             [], [], ElasticOptions()) }\n",
        );
        assert_eq!(
            census(member_unit(&definitions, "Cantilever", "result")),
            Some(Unbuilt::ComputeCall {
                target: "solver::elastic_static".to_string()
            })
        );
    }

    const GEOMETRY: &str = "structure def Tool { param r : Length = 2mm  let body = box(r, r, r) }\n\
                            structure def Part { param w : Length = 10mm  \
                            param p : Solid = box(w, w, w)  let body = box(w, w, w) }\n\
                            structure def G { param w : Length = 10mm  param flag : Bool = true  \
                            let body = box(w, w, w)  \
                            let f = face(body, \"root\")  \
                            let t = vertex(body, \"tip\")  \
                            let c = if flag then box(w, w, w) else box(w, w, w * 2)  \
                            let tool = Tool()  \
                            let d = tool.body  \
                            sub a : Part  \
                            let ab = self.a.body  \
                            let ap = self.a.p  \
                            let adhoc = body @ face(\"top\")  \
                            let resolved = faces(body)[0]  \
                            let one = single(faces(body))  \
                            let one_leaf = single(face(body, \"root\"))  \
                            let feat = feature(body)  \
                            let top = face(body, \"root\")  \
                            let e = edges(top)  \
                            let e2 = edges(faces(body))  \
                            let u = union(face(body, \"root\"), face(body, \"tip\")) }\n";

    fn name(text: &str) -> PathName {
        PathName::new(text).expect("an identifier")
    }

    fn geometry_census(member: &str) -> Option<Unbuilt> {
        census(member_unit(&compiled(GEOMETRY), "G", member))
    }

    /// What the evaluator describes or reads is built (geometry-on-the-core
    /// 5.5): a shape, a selector call over one, a conditional of two
    /// descriptions, a member read of a structure value typed geometry, a
    /// sub's geometry `let` and a sub's geometry parameter.
    #[test]
    fn what_the_evaluator_describes_or_reads_is_built() {
        for member in ["body", "f", "t", "c", "d", "ab", "ap", "top", "u"] {
            assert_eq!(geometry_census(member), None, "`{member}`");
        }
    }

    /// The second output reads a sub's geometry `let`, a sub's geometry
    /// parameter and a structure value's geometry member as references
    /// whose steps reach the member, never as the old compile's
    /// `CrossSubGeometryRef`: each is the reader's to answer.
    #[test]
    fn geometry_members_of_other_instances_are_read_as_references() {
        let definitions = compiled(GEOMETRY);
        for (member, steps) in [
            (
                "ab",
                vec![PathStep::Member(name("a")), PathStep::Member(name("body"))],
            ),
            (
                "ap",
                vec![PathStep::Member(name("a")), PathStep::Member(name("p"))],
            ),
            (
                "d",
                vec![
                    PathStep::Member(name("tool")),
                    PathStep::Open(None),
                    PathStep::Member(name("body")),
                ],
            ),
        ] {
            let unit = member_unit(&definitions, "G", member);
            let CompiledExprKind::ValueRef(id) = &unit.tree.kind else {
                panic!("`{member}` is a read: {:?}", unit.tree.kind);
            };
            let reference = unit
                .references
                .get(id)
                .unwrap_or_else(|| panic!("`{member}` reads a reference of its unit"));
            assert_eq!(reference.steps, steps, "`{member}`");
        }
    }

    /// What only geometry leaf θ (#12302) routes stays refused: an ad-hoc
    /// selector, a selector resolved to its sub-shapes, `single` of a
    /// selector, and a feature.
    #[test]
    fn what_only_theta_routes_stays_refused() {
        for member in ["adhoc", "resolved", "one", "one_leaf", "feat"] {
            assert_eq!(
                geometry_census(member),
                Some(Unbuilt::SelectorOrGeometry),
                "`{member}`"
            );
        }
    }

    /// A selector call other than a composition taken over another selector
    /// (the edges of a chosen face, as a fillet takes) is refused, never an
    /// undefined value: the evaluator describes a selector leaf only over a
    /// shape (PRD 12.1 rule 6).
    #[test]
    fn a_selector_over_a_selection_is_refused() {
        for member in ["e", "e2"] {
            assert_eq!(
                geometry_census(member),
                Some(Unbuilt::SelectorOrGeometry),
                "`{member}`"
            );
        }
    }

    /// On the host, such a member answers not built, never `undef`.
    #[test]
    fn a_selector_over_a_selection_answers_not_built_on_the_host() {
        use std::str::FromStr;

        use reify_core::InstancePath;

        use crate::failure::InstanceFailure;
        use crate::host::{AnswerFailure, Host, HostAnswer, Settings};
        use crate::member_kinds::MemberKinds;

        let mut host = Host::debugging();
        let loaded = host.load(
            &compiled(
                "structure def B { let body = box(10mm, 10mm, 10mm)  \
                 let top = face(body, \"root\")  let e = edges(top)  \
                 let e2 = edges(faces(body)) }\n",
            ),
            &MemberKinds::built(),
            &[in_entry("B")],
            &Settings::default(),
        );
        for member in ["B.e", "B.e2"] {
            let path = InstancePath::from_str(member).expect("a test path parses");
            assert_eq!(
                host.answer(&loaded, &path),
                Ok(HostAnswer::Failed(AnswerFailure::Instance(
                    InstanceFailure::NotBuilt(Unbuilt::SelectorOrGeometry)
                ))),
                "`{member}`"
            );
        }
    }
}
