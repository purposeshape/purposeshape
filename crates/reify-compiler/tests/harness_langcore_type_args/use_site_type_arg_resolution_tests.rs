//! Use-site type-argument resolution — task 7839.
//!
//! A use site is a `sub x = Target<A>()` instantiation or a parameterized trait
//! bound (`structure def S : Container<A>`). These tests drive the public seam:
//! compile a source string through
//! `reify_test_support::check_faithful::check_source_as` (`reify check`'s front
//! end, stdlib visible), then read the lowered `SubComponentDecl.type_args` and
//! the entry module's diagnostics.
//!
//! The fixtures name their trait `Sturdy` rather than `Rigid`, because the
//! stdlib declares a `trait Rigid` of its own.

use reify_compiler::{CompiledModule, SubComponentDecl, find_template};
use reify_core::{DimensionVector, Severity, Type, diagnostics::DiagnosticCode};
use reify_test_support::check_faithful::{FaithfulCheck, check_source_as};

/// Messages of every Error diagnostic in `module`.
fn error_messages(module: &CompiledModule) -> Vec<&str> {
    module
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| d.message.as_str())
        .collect()
}

/// `Box<Gen<Widget>>()`: the argument filling `T: Sturdy` is judged by its head
/// `Gen`, which declares no `Sturdy`; `Box<Wrap<Widget>>()` conforms through
/// `Wrap<T> : Sturdy`. Guards that lowering the argument to a full applied type
/// keeps the outer bound check.
#[test]
fn sub_applied_argument_bound_checked_by_its_head() {
    let source = r#"
        trait Sturdy {}
        structure def Bolt : Sturdy { param d : Real = 1.0 }
        structure def Widget { param w : Real = 1.0 }
        structure def Gen<T> { param n : Real = 1.0 }
        structure def Wrap<T> : Sturdy { param n : Real = 1.0 }
        structure def Box<T: Sturdy> { param n : Real = 1.0 }
        structure def Asm {
            sub bad = Box<Gen<Widget>>()
            sub ok = Box<Wrap<Widget>>()
        }
    "#;
    let check = check_source_as("use_site_type_arg_resolution", source);
    let module = check.entry();

    let bound_errors: Vec<&str> = error_messages(module)
        .into_iter()
        .filter(|m| m.contains("does not satisfy bound"))
        .collect();
    assert_eq!(
        bound_errors.len(),
        1,
        "exactly one bound error expected (Gen does not implement Sturdy); got: {bound_errors:?}"
    );
    assert!(
        bound_errors[0].contains("'Gen'"),
        "the bound error must name the applied argument's head 'Gen'; got: {:?}",
        bound_errors[0]
    );
    // Unfiltered: the conforming control `Box<Wrap<Widget>>()` reports nothing
    // of any kind, so it cannot pass by lowering to Type::Error after some
    // other error.
    assert_eq!(
        error_messages(module).len(),
        1,
        "the bound error must be the only error; got: {:?}",
        error_messages(module)
    );
}

// ─── Shared fixture for the resolution tests ─────────────────────────────────
//
// `Bolt` conforms to `Sturdy`, `Widget` does not. `Gen<T>` is a non-conforming
// generic, `Wrap<T> : Sturdy` a conforming one, `Pair<T: Sturdy> : Sturdy` a
// conforming one whose own parameter is bounded, `Holder<T>` is unbounded,
// `Box<T: Sturdy>` and `Container<T: Sturdy>` carry a trait bound, and
// `Beam<Q: Dimension>` a kind bound. `Stiff` is a user alias of a dimension and
// `B2` a user alias of a structure. Every test appends its own use sites.
// `reify check` sees a stdlib name only through an import, so the fixture
// imports `std.units`, home of the parametric alias `Rate`.
fn fixture() -> &'static str {
    r#"
        import std.units
        trait Sturdy {}
        trait Container<T: Sturdy> { param count : Int }
        structure def Bolt : Sturdy { param d : Real = 1.0 }
        structure def Widget { param w : Real = 1.0 }
        structure def Gen<T> { param n : Real = 1.0 }
        structure def Wrap<T> : Sturdy { param n : Real = 1.0 }
        structure def Pair<T: Sturdy> : Sturdy { param n : Real = 1.0 }
        structure def Holder<T> { param n : Real = 1.0 }
        structure def Box<T: Sturdy> { param n : Real = 1.0 }
        structure def Beam<Q: Dimension> { param n : Real = 1.0 }
        type Stiff = Force / Length
        type B2 = Bolt
    "#
}

/// The checked source: the shared fixture followed by `use_sites`.
fn fixture_source(use_sites: &str) -> String {
    format!("{}\n{}", fixture(), use_sites)
}

/// Check the shared fixture plus `use_sites`, as `reify check` does (the
/// stdlib is visible).
fn compile_with_fixture(use_sites: &str) -> FaithfulCheck {
    check_source_as("use_site_type_arg_resolution", &fixture_source(use_sites))
}

/// The sub-component named `sub` inside the compiled `owner` template.
fn sub_component<'a>(module: &'a CompiledModule, owner: &str, sub: &str) -> &'a SubComponentDecl {
    find_template(&module.templates, owner)
        .unwrap_or_else(|| panic!("expected '{owner}' template"))
        .sub_components
        .iter()
        .find(|s| s.name == sub)
        .unwrap_or_else(|| panic!("expected sub '{sub}' in '{owner}'"))
}

/// Messages of every Error diagnostic carrying `code`.
fn coded_errors(module: &CompiledModule, code: DiagnosticCode) -> Vec<&str> {
    module
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error && d.code == Some(code))
        .map(|d| d.message.as_str())
        .collect()
}

fn scalar(dimension: DimensionVector) -> Type {
    Type::Scalar { dimension }
}

/// (a) A user alias of a dimension and a stdlib parametric alias lower to the
/// dimension they name. `Rate<Q> = Q / Time`, so `Rate<Length>` has exactly
/// VELOCITY's exponents (dimension arithmetic is integer-exponent).
#[test]
fn sub_type_args_resolve_user_and_parametric_aliases_to_dimensions() {
    let check = compile_with_fixture(
        "structure def Root {
            sub b = Beam<Stiff>()
            sub c = Beam<Rate<Length>>()
            sub d = Beam<Length>()
        }",
    );
    let module = check.entry();

    assert_eq!(
        error_messages(module),
        Vec::<&str>::new(),
        "dimension-alias type args must compile cleanly"
    );
    assert_eq!(
        sub_component(module, "Root", "b").type_args,
        [scalar(DimensionVector::FORCE.div(&DimensionVector::LENGTH))],
        "Beam<Stiff> must lower `Stiff = Force / Length` to its dimension"
    );
    assert_eq!(
        sub_component(module, "Root", "c").type_args,
        [scalar(DimensionVector::VELOCITY)],
        "Beam<Rate<Length>> must lower the parametric alias to Length / Time"
    );
    assert_eq!(
        sub_component(module, "Root", "d").type_args,
        [scalar(DimensionVector::LENGTH)],
        "Beam<Length> must lower to the Length dimension"
    );
}

/// (b) A user alias of a structure lowers to the structure it names, which then
/// satisfies the bound the structure declares.
#[test]
fn sub_type_arg_alias_of_structure_resolves_to_the_structure() {
    let check = compile_with_fixture("structure def Root { sub p = Box<B2>() }");
    let module = check.entry();
    assert_eq!(
        error_messages(module),
        Vec::<&str>::new(),
        "Box<B2> with B2 = Bolt : Sturdy must compile with no errors"
    );

    assert_eq!(
        sub_component(module, "Root", "p").type_args,
        [Type::StructureRef("Bolt".to_string())],
        "Box<B2> must lower the alias `B2 = Bolt` to Bolt"
    );
}

/// (c) A type argument keeps its own nested arguments: a parameterized builtin
/// and an applied structure lower in full, not to their head name.
#[test]
fn sub_type_arg_keeps_nested_arguments() {
    let check = compile_with_fixture(
        "structure def Root {
            sub h = Holder<List<Length>>()
            sub w = Box<Wrap<Widget>>()
        }",
    );
    let module = check.entry();

    assert_eq!(
        error_messages(module),
        Vec::<&str>::new(),
        "nested type args must compile cleanly"
    );
    assert_eq!(
        sub_component(module, "Root", "h").type_args,
        [Type::List(Box::new(scalar(DimensionVector::LENGTH)))],
        "Holder<List<Length>> must keep List's element type"
    );
    assert_eq!(
        sub_component(module, "Root", "w").type_args,
        [Type::Applied {
            name: "Wrap".to_string(),
            args: vec![Type::StructureRef("Widget".to_string())],
        }],
        "Box<Wrap<Widget>> must keep Wrap's argument"
    );
}

/// (d) An alias argument that does not resolve is reported once, by name, and
/// does not lower to a bogus `Rate` structure that would fail the bound too.
#[test]
fn unresolvable_alias_argument_is_reported_without_a_bogus_structure() {
    let check = compile_with_fixture("structure def Root { sub e = Beam<Rate<Bogus>>() }");
    let module = check.entry();

    let errors = error_messages(module);
    assert!(
        errors.iter().any(|m| m.contains("Bogus")),
        "the unresolvable argument 'Bogus' must be reported; got: {errors:?}"
    );
    assert!(
        !errors.iter().any(|m| m.contains("type argument 'Rate'")),
        "no error may treat the alias head 'Rate' as a type argument; got: {errors:?}"
    );
}

/// (e) A trait bound's type argument resolves aliases too: `Container<B2>` with
/// `B2 = Bolt` satisfies `T: Sturdy`.
#[test]
fn trait_bound_type_arg_alias_of_structure_resolves() {
    let check =
        compile_with_fixture("structure def Crate : Container<B2> { param count : Int = 1 }");
    let module = check.entry();
    // The compiled template keeps only the trait names, so the clean compile is
    // the pin: an argument that failed to resolve lowers to Type::Error only
    // after an Error diagnostic.
    assert_eq!(
        error_messages(module),
        Vec::<&str>::new(),
        "Container<B2> with B2 = Bolt : Sturdy must compile with no errors"
    );
}

/// (f) A keyed sub whose element type is applied names the applied head as its
/// element structure.
#[test]
fn keyed_sub_of_applied_element_names_the_head_structure() {
    let check = compile_with_fixture(
        r#"structure def Root { sub ks : Keyed<Wrap<Widget>> { "a" => { n = 2.0 } } }"#,
    );
    let module = check.entry();

    assert_eq!(
        error_messages(module),
        Vec::<&str>::new(),
        "a keyed sub of an applied element must compile cleanly"
    );
    assert_eq!(
        sub_component(module, "Root", "ks").element_structure_name(),
        "Wrap",
        "the keyed sub's element structure is the applied head"
    );
}

/// (g) An applied structure nested in a use-site type argument gets its arity
/// checked, at a sub and at a trait bound. Each case is its own module.
#[test]
fn nested_applied_use_site_type_args_get_arity_checks() {
    for (label, use_site) in [
        (
            "sub",
            "structure def A1 { sub p = Box<Wrap<Widget, Widget>>() }",
        ),
        (
            "trait bound",
            "structure def A3 : Container<Wrap<Widget, Widget>> { param count : Int = 1 }",
        ),
    ] {
        let check = compile_with_fixture(use_site);
        let module = check.entry();
        let arity_errors = coded_errors(module, DiagnosticCode::TypeArgArity);
        assert_eq!(
            arity_errors.len(),
            1,
            "{label}: Wrap<Widget, Widget> (2 args vs 1 param) must emit exactly one \
             TypeArgArity error; got: {arity_errors:?}"
        );
        assert!(
            arity_errors[0].contains("Wrap"),
            "{label}: the TypeArgArity error must name 'Wrap'; got: {:?}",
            arity_errors[0]
        );
        assert_eq!(
            error_messages(module).len(),
            1,
            "{label}: the TypeArgArity error must be the only error; got: {:?}",
            error_messages(module)
        );
    }
}

/// An applied structure nested in a use-site type argument gets its own bound
/// checked, at a sub and at a trait bound. The outer check passes in both
/// cases (`Pair : Sturdy`); only the inner `Pair<Widget>` violates its bound.
/// Each case is its own module.
#[test]
fn nested_applied_use_site_type_args_get_bound_checks() {
    for (label, use_site) in [
        ("sub", "structure def A2 { sub q = Box<Pair<Widget>>() }"),
        (
            "trait bound",
            "structure def A4 : Container<Pair<Widget>> { param count : Int = 1 }",
        ),
    ] {
        let check = compile_with_fixture(use_site);
        let module = check.entry();
        let bound_errors = coded_errors(module, DiagnosticCode::TypeArgBound);
        assert_eq!(
            bound_errors.len(),
            1,
            "{label}: Pair<Widget> must emit exactly one TypeArgBound error; \
             got: {bound_errors:?}"
        );
        assert!(
            bound_errors[0].contains("'Widget'") && bound_errors[0].contains("'Pair'"),
            "{label}: the TypeArgBound error must name 'Widget' and 'Pair'; \
             got: {:?}",
            bound_errors[0]
        );
    }

    let check = compile_with_fixture("structure def A5 { sub ok = Box<Pair<Bolt>>() }");
    let module = check.entry();
    assert_eq!(
        error_messages(module),
        Vec::<&str>::new(),
        "control: Box<Pair<Bolt>> must compile with no errors"
    );
    let bound_errors = coded_errors(module, DiagnosticCode::TypeArgBound);
    assert_eq!(
        bound_errors,
        Vec::<&str>::new(),
        "control: Box<Pair<Bolt>> satisfies every bound"
    );
}

/// An applied node written at a use site and seeded into an `auto:`
/// monomorph is bound-checked exactly once, at the use site (review defect
/// `review:7839:16f6092b7a88`). A node only the substitution creates is still
/// judged in the monomorph, and a concrete node written in the generic is
/// judged once, by the generic. Each case is its own module.
#[test]
fn applied_node_seeded_into_a_monomorph_is_judged_once() {
    // (label, CELL written in the generic, ARG written at the use site,
    //  expected TypeArgBound errors, whether they must sit at the use site)
    let cases = [
        (
            "(i) bare T cell",
            "param slot_t : T",
            "Pair<Widget>",
            1,
            true,
        ),
        (
            "(ii) T embedded in a cell",
            "param xs : List<T>",
            "Pair<Widget>",
            1,
            true,
        ),
        (
            "(iii) node created by the substitution",
            "param px : Pair<T>",
            "Widget",
            1,
            false,
        ),
        (
            "(iv) concrete node in the generic",
            "param z : Pair<Widget>",
            "Bolt",
            1,
            false,
        ),
        ("control", "param slot_t : T", "Pair<Bolt>", 0, false),
    ];
    for (label, cell, arg, expected, at_use_site) in cases {
        let source = fixture_source(&format!(
            "trait Gasket {{}}
            structure def GasketA : Gasket {{ param g : Real = 1.0 }}
            structure def Bracket<T, U: Gasket> {{ {cell}  param slot_u : U }}
            structure def Assembly {{ sub w = Bracket<{arg}, auto: Gasket>() }}"
        ));
        let use_site_start = u32::try_from(
            source
                .find("structure def Assembly")
                .expect("the use site is in the source"),
        )
        .expect("the source fits a u32 offset");
        let check = check_source_as("use_site_type_arg_resolution", &source);
        let module = check.entry();

        let bound_errors: Vec<_> = module
            .diagnostics
            .iter()
            .filter(|d| {
                d.severity == Severity::Error && d.code == Some(DiagnosticCode::TypeArgBound)
            })
            .collect();
        let messages: Vec<&str> = bound_errors.iter().map(|d| d.message.as_str()).collect();
        assert_eq!(
            bound_errors.len(),
            expected,
            "{label}: expected exactly {expected} TypeArgBound error(s); got: {messages:?}"
        );
        if expected == 0 {
            assert_eq!(
                error_messages(module),
                Vec::<&str>::new(),
                "{label}: must compile with no errors"
            );
            continue;
        }
        let error = bound_errors[0];
        assert!(
            error.message.contains("'Widget'") && error.message.contains("'Pair'"),
            "{label}: the TypeArgBound error must name 'Widget' and 'Pair'; got: {:?}",
            error.message
        );
        if at_use_site {
            assert!(
                !error.labels.is_empty(),
                "{label}: the TypeArgBound error must carry a label; got: {error:?}"
            );
            assert!(
                error.labels.iter().all(|l| l.span.start >= use_site_start),
                "{label}: the TypeArgBound error must sit at the use site (at or after \
                 byte {use_site_start}), not on Bracket's cell; got: {error:?}"
            );
        }
    }
}

/// In a monomorph cell, only an argument the substitution can change the
/// verdict of is judged again: one written as a forwarded type parameter. An
/// argument written concrete (`Widget`) or applied (`Holder<T>`, judged by its
/// unchanged head) keeps the verdict the generic's own sweep already reported,
/// even when a sibling or nested argument of the same node is substituted
/// (review defect `review:7839:02782f4a89d2`). Each case is its own module and
/// expects exactly one TypeArgBound error, naming the argument and the
/// template.
#[test]
fn monomorph_rejudges_only_forwarded_arguments() {
    // (label, CELL written in the generic, use sites, argument, template)
    let cases = [
        (
            "concrete sibling of a forwarded argument",
            "param d : Duo<T, Widget>",
            "structure def Assembly { sub w = Bracket<Bolt, auto: Gasket>() }",
            "'Widget'",
            "'Duo'",
        ),
        (
            "applied argument over a forwarded parameter",
            "param z : Pair<Holder<T>>",
            "structure def Assembly { sub w = Bracket<Bolt, auto: Gasket>() }",
            "'Holder'",
            "'Pair'",
        ),
        (
            "concrete sibling, two monomorphs",
            "param d : Duo<T, Widget>",
            "structure def Assembly {
                sub w = Bracket<Bolt, auto: Gasket>()
                sub v = Bracket<Wrap<Bolt>, auto: Gasket>()
            }",
            "'Widget'",
            "'Duo'",
        ),
    ];
    for (label, cell, use_sites, argument, template) in cases {
        let check = compile_with_fixture(&format!(
            "trait Gasket {{}}
            structure def GasketA : Gasket {{ param g : Real = 1.0 }}
            structure def Duo<A: Sturdy, B: Sturdy> {{ param n : Real = 1.0 }}
            structure def Bracket<T, U: Gasket> {{ {cell}  param slot_u : U }}
            {use_sites}"
        ));
        let module = check.entry();
        let bound_errors = coded_errors(module, DiagnosticCode::TypeArgBound);
        assert_eq!(
            bound_errors.len(),
            1,
            "{label}: expected exactly one TypeArgBound error; got: {bound_errors:?}; \
             all errors: {:?}",
            error_messages(module)
        );
        assert!(
            bound_errors[0].contains(argument) && bound_errors[0].contains(template),
            "{label}: the TypeArgBound error must name {argument} and {template}; got: {:?}",
            bound_errors[0]
        );
        assert_eq!(
            error_messages(module).len(),
            1,
            "{label}: the TypeArgBound error must be the only error; got: {:?}",
            error_messages(module)
        );
    }
}

/// A mixed monomorph node whose forwarded argument itself fails is still
/// judged: `Duo<T, Widget>` with `T := Widget2` reports `Widget` once (the
/// generic's concrete argument) and `Widget2` once (the forwarded one, judged
/// only in the monomorph). Guards the per-position filter against dropping a
/// forwarded violation because its node also holds a concrete argument.
#[test]
fn monomorph_judges_a_failing_forwarded_argument_beside_a_concrete_one() {
    let check = compile_with_fixture(
        "trait Gasket {}
        structure def GasketA : Gasket { param g : Real = 1.0 }
        structure def Widget2 { param w : Real = 1.0 }
        structure def Duo<A: Sturdy, B: Sturdy> { param n : Real = 1.0 }
        structure def Bracket<T, U: Gasket> { param d : Duo<T, Widget>  param slot_u : U }
        structure def Assembly { sub w = Bracket<Widget2, auto: Gasket>() }",
    );
    let module = check.entry();
    let bound_errors = coded_errors(module, DiagnosticCode::TypeArgBound);
    assert_eq!(
        bound_errors.len(),
        2,
        "expected exactly two TypeArgBound errors; got: {bound_errors:?}"
    );
    for argument in ["'Widget'", "'Widget2'"] {
        assert_eq!(
            bound_errors
                .iter()
                .filter(|m| m.contains(argument) && m.contains("'Duo'"))
                .count(),
            1,
            "exactly one TypeArgBound error must name {argument} for 'Duo'; got: {bound_errors:?}"
        );
    }
    assert_eq!(
        error_messages(module).len(),
        2,
        "the two TypeArgBound errors must be the only errors; got: {:?}",
        error_messages(module)
    );
}

/// An applied node in a declared type-parameter default
/// (`T = Pair<Widget>`) is bound-checked exactly once, at the type
/// parameter's declaration: whether the default is seeded into an `auto:`
/// monomorph, taken by a plain use site, padded by the resolver into an
/// applied node at a use (`H2<Bolt>`), or never used. A conforming default
/// compiles clean. Each case is its own module.
#[test]
fn declared_default_applied_node_is_judged_once_at_its_declaration() {
    // (label, generic declaration, use sites, expected TypeArgBound errors)
    let cases = [
        (
            "(i) default seeded into an auto: monomorph",
            "structure def Bracket<U: Gasket, T = Pair<Widget>> { param slot_t : T  param slot_u : U }",
            "structure def Assembly { sub w = Bracket<auto: Gasket>() }",
            1,
        ),
        (
            "(ii) default taken by a plain use site",
            "structure def B4<T = Pair<Widget>> { param slot_t : T }",
            "structure def Assembly { sub b = B4() }",
            1,
        ),
        (
            "(iii) default never used",
            "structure def B4<T = Pair<Widget>> { param slot_t : T }",
            "",
            1,
        ),
        (
            "(iv) default padded into an applied member type (esc-7839-12)",
            "structure def H2<A, B = Pair<Widget>> { param n : Real = 1.0 }",
            "structure def Use { param c : H2<Bolt>  param d : H2<Bolt> }",
            1,
        ),
        (
            "(v) default padded into an applied sub type argument (esc-7839-12)",
            "structure def H2<A, B = Pair<Widget>> : Sturdy { param n : Real = 1.0 }",
            "structure def Use { sub q = Box<H2<Bolt>>() }",
            1,
        ),
        (
            "control: conforming default seeded into an auto: monomorph",
            "structure def Bracket<U: Gasket, T = Pair<Bolt>> { param slot_t : T  param slot_u : U }",
            "structure def Assembly { sub w = Bracket<auto: Gasket>() }",
            0,
        ),
    ];
    for (label, generic, use_sites, expected) in cases {
        let source = fixture_source(&format!(
            "trait Gasket {{}}
            structure def GasketA : Gasket {{ param g : Real = 1.0 }}
            {generic}
            {use_sites}"
        ));
        let generic_start =
            u32::try_from(source.find(generic).expect("the generic is in the source"))
                .expect("the source fits a u32 offset");
        let generic_end =
            generic_start + u32::try_from(generic.len()).expect("the generic fits a u32 length");
        let check = check_source_as("use_site_type_arg_resolution", &source);
        let module = check.entry();
        let bound_errors: Vec<_> = module
            .diagnostics
            .iter()
            .filter(|d| {
                d.severity == Severity::Error && d.code == Some(DiagnosticCode::TypeArgBound)
            })
            .collect();
        let messages: Vec<&str> = bound_errors.iter().map(|d| d.message.as_str()).collect();
        assert_eq!(
            bound_errors.len(),
            expected,
            "{label}: expected exactly {expected} TypeArgBound error(s); got: {messages:?}"
        );
        assert_eq!(
            error_messages(module).len(),
            expected,
            "{label}: the TypeArgBound error(s) must be the only errors; got: {:?}",
            error_messages(module)
        );
        if expected == 0 {
            continue;
        }
        let error = bound_errors[0];
        assert!(
            error.message.contains("'Widget'") && error.message.contains("'Pair'"),
            "{label}: the TypeArgBound error must name 'Widget' and 'Pair'; got: {:?}",
            error.message
        );
        assert!(
            !error.labels.is_empty()
                && error
                    .labels
                    .iter()
                    .all(|l| l.span.start >= generic_start && l.span.end <= generic_end),
            "{label}: the TypeArgBound error must sit on the generic's declaration \
             (bytes {generic_start}..{generic_end}); got: {error:?}"
        );
    }
}
