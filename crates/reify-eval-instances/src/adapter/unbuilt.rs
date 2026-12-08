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
//! are built (#10651). Inside a function body every state test is refused,
//! `determined` included: no determinacy map is there, and `determined`
//! would answer undefined rather than refuse. A call the existing compile
//! left a built-in's although it names a function written in source, which
//! the second output finds ([`Unit::unresolved_call`]), is refused after
//! every form: evaluated, it would answer undefined.

use std::ops::ControlFlow;

use reify_core::Type;
use reify_eval_source::Unit;
use reify_ir::{CompiledExpr, CompiledExprKind, CompiledFunction, DeterminacyPredicateKind, Value};

use crate::failure::Unbuilt;

/// The first form of `unit`'s tree, in pre-order, then of each of its
/// reached functions' parameter defaults, `let`s and result in turn, that no
/// kind evaluates yet; failing that, a call the compile left unresolved.
pub(crate) fn census(unit: &Unit) -> Option<Unbuilt> {
    forms(&unit.tree, &unit.functions)
        .or_else(|| unit.unresolved_call().map(|_| Unbuilt::UnresolvedCall))
}

fn forms(tree: &CompiledExpr, functions: &[CompiledFunction]) -> Option<Unbuilt> {
    fn visit(node: &CompiledExpr, in_function: bool) -> ControlFlow<Unbuilt> {
        if let Some(unbuilt) = unbuilt_form(node, in_function) {
            return ControlFlow::Break(unbuilt);
        }
        node.try_for_each_child(&mut |child| visit(child, in_function))
    }
    let bodies = functions.iter().flat_map(|function| {
        let defaults = function.param_defaults.iter().flatten();
        let lets = function.body.let_bindings.iter().map(|(_, value)| value);
        defaults
            .chain(lets)
            .chain(std::iter::once(&function.body.result_expr))
    });
    let tree = std::iter::once((tree, false));
    tree.chain(bodies.map(|body| (body, true)))
        .find_map(|(node, in_function)| visit(node, in_function).break_value())
}

/// A read is the reader's to answer, whatever its type: a read of a
/// geometry member no kind supplies is blocked (scenario G1).
fn unbuilt_form(node: &CompiledExpr, in_function: bool) -> Option<Unbuilt> {
    let read = matches!(node.kind, CompiledExprKind::ValueRef(_));
    if !read
        && matches!(
            node.result_type,
            Type::Geometry | Type::Feature | Type::Selector(_)
        )
    {
        return Some(Unbuilt::SelectorOrGeometry);
    }
    if opens_a_structure_value(node, in_function) {
        return Some(Unbuilt::OpeningAValue);
    }
    match &node.kind {
        CompiledExprKind::DeterminacyPredicate { .. } if in_function => Some(Unbuilt::StateTest),
        CompiledExprKind::DeterminacyPredicate { kind, .. } => match kind {
            DeterminacyPredicateKind::Determined => None,
            DeterminacyPredicateKind::Undetermined
            | DeterminacyPredicateKind::Constrained
            | DeterminacyPredicateKind::PartiallyDetermined => Some(Unbuilt::StateTest),
        },
        CompiledExprKind::AdHocSelector { .. }
        | CompiledExprKind::ResolveSelector { .. }
        | CompiledExprKind::CrossSubGeometryRef(_) => Some(Unbuilt::SelectorOrGeometry),
        CompiledExprKind::PurposeReflectiveAggregation { .. }
        | CompiledExprKind::ReflectiveCellList(_) => Some(Unbuilt::PurposeReflection),
        CompiledExprKind::MetaAccess { .. } => Some(Unbuilt::MetaAccess),
        CompiledExprKind::Literal(_)
        | CompiledExprKind::StructureInstanceCtor { .. }
        | CompiledExprKind::UserFunctionCall { .. }
        | CompiledExprKind::ValueRef(_)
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

/// The type the existing compile gives an element of a structural query and
/// a purpose's generic subject: a copy of reify-compiler's
/// `WILDCARD_STRUCTURE_KIND`, recorded in PRD section 16.
const WILDCARD_STRUCTURE: &str = "Structure";

/// A member read on a structure value that the second output's walk did not
/// type: the compiler lowers `<receiver>.<member>` on a structure-typed
/// receiver to an index by the member's name. In a unit's own tree only a
/// parameter read through a read of a concrete structure type stays built,
/// since the walk routes every other member of such a receiver to a
/// reference. A function body is the existing compile's tree, which no walk
/// routes, so there every member read on a structure value is opening it:
/// a `let` member would otherwise read undefined from a value holding only
/// parameters. A receiver that is not a read, or a read typed as the
/// wildcard structure (an element of `self.children` and its kin) or as a
/// trait object, is opening a value (#10652); an index computed from data
/// is #10886's.
fn opens_a_structure_value(node: &CompiledExpr, in_function: bool) -> bool {
    let CompiledExprKind::IndexAccess { object, index } = &node.kind else {
        return false;
    };
    if !matches!(index.kind, CompiledExprKind::Literal(Value::String(_))) {
        return false;
    }
    let read = matches!(object.kind, CompiledExprKind::ValueRef(_));
    match &object.result_type {
        Type::StructureRef(name) => in_function || !read || name == WILDCARD_STRUCTURE,
        Type::TraitObject(_) => true,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::census;
    use crate::failure::Unbuilt;
    use crate::test_support::{compiled, member_unit};

    const SOURCE: &str = "structure def Plate { param t : Length = 1mm }\n\
                          fn twice(x : Length) -> Length { x * 2 }\n\
                          structure def A { param t : Length = 1mm  sub s : Plate  \
                          let c = Plate()  \
                          let f = twice(t)  \
                          let k = constrained(t)  \
                          let pd = partially_determined(t)  \
                          let u = undetermined(t)  \
                          let plain = t * 2 + 1mm  \
                          let d = if determined(self.s.t) then t else 0mm }\n";

    fn census_of(member: &str) -> Option<Unbuilt> {
        let definitions = compiled(SOURCE);
        let unit = member_unit(&definitions, "A", member);
        census(unit)
    }

    /// Member reads on a collection's element value: through a computed
    /// index, through a conditional, through a quantifier's binder, through
    /// a binder over `self.children`, which the walk types as the wildcard
    /// structure, and through a binder typed as a trait object.
    const VALUES: &str = "trait Tr { param d : Length = 1mm }\n\
                          structure def Vent { param w : Length = 2mm  pub let r = w / 2 }\n\
                          structure def B { sub vs : List<Vent>  constraint vs.count == 2  \
                          param ts : List<Tr>  \
                          param i : Int = 0  \
                          let wi = vs[i].w  \
                          let pick = (if i > 0 then vs[0] else vs[1]).w  \
                          let q = forall v in vs: v.w > 1mm  \
                          let qc = forall c in self.children: c.r == c.r  \
                          let qw = forall c in self.children: c.w == c.w  \
                          let qt = forall t in ts: t.d > 0mm }\n";

    fn census_of_value_read(member: &str) -> Option<Unbuilt> {
        let definitions = compiled(VALUES);
        let unit = member_unit(&definitions, "B", member);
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

    /// A member read on a structure value in a reached function body, on a
    /// parameter and on a `let`-bound local: no walk routes it, so a `let`
    /// member would read undefined from the value.
    const MEMBER_IN_FUNCTIONS: &str = "structure def Plate { param t : Length  pub let w = t * 2 }\n\
                                       fn w_of(p : Plate) -> Length { p.w }\n\
                                       fn made_w() -> Length { let p = Plate(t: 1mm); p.w }\n\
                                       structure def A { param d : Plate  \
                                       let r = w_of(d)  \
                                       let m = made_w() }\n";

    #[test]
    fn a_member_read_on_a_structure_value_in_a_function_body_opens_a_value() {
        let definitions = compiled(MEMBER_IN_FUNCTIONS);
        for member in ["r", "m"] {
            let unit = member_unit(&definitions, "A", member);
            assert_eq!(census(unit), Some(Unbuilt::OpeningAValue), "{member}");
        }
    }

    #[test]
    fn the_state_tests_but_determined_are_not_built() {
        for member in ["k", "pd", "u"] {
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

    #[test]
    fn a_member_read_on_a_structure_value_that_is_not_a_read_opens_a_value() {
        assert_eq!(census_of_value_read("wi"), Some(Unbuilt::OpeningAValue));
        assert_eq!(census_of_value_read("pick"), Some(Unbuilt::OpeningAValue));
    }

    #[test]
    fn a_concretely_typed_binders_parameter_read_is_built() {
        assert_eq!(census_of_value_read("q"), None);
    }

    #[test]
    fn a_member_read_through_a_binder_the_walk_cannot_type_opens_a_value() {
        assert_eq!(census_of_value_read("qc"), Some(Unbuilt::OpeningAValue));
        assert_eq!(census_of_value_read("qw"), Some(Unbuilt::OpeningAValue));
        assert_eq!(census_of_value_read("qt"), Some(Unbuilt::OpeningAValue));
    }
}
