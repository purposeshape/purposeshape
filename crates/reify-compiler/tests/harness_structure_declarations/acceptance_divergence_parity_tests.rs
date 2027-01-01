//! Pins the conformance verdict of every acceptance-divergence row at a struct-ctor
//! site and at a trait-carrying fn-call site, and of the quantity-slot and Geometry
//! rows at a param-default site too, with one expected diagnostic list per row
//! asserted at each site. Spec: docs/prds/v0_6/compiler-declaration-passes.md §6 B11.

use reify_compiler::CompiledModule;
use reify_core::diagnostics::DiagnosticCode;
use reify_core::{Diagnostic, Severity};
use reify_test_support::{bootstrap_compile_source_with_stdlib, errors_only, is_ctor_conformance_code};

fn ctor_conformance_diags(module: &CompiledModule) -> Vec<&Diagnostic> {
    module
        .diagnostics
        .iter()
        .filter(|d| is_ctor_conformance_code(d.code))
        .collect()
}

fn non_ctor_conformance_errors(module: &CompiledModule) -> Vec<&Diagnostic> {
    errors_only(module)
        .into_iter()
        .filter(|d| !is_ctor_conformance_code(d.code))
        .collect()
}

/// Which `Map` slot of the fn-call site's `probe(m : Map<…>)` param carries the
/// type under test; the other slot carries the trait that makes `m` reach the walker.
#[derive(Clone, Copy)]
enum FnSlot {
    Key,
    Value,
}

/// One divergence fixture, rendered as a struct-ctor site, a fn-call site and a
/// param-default site whose param and struct field are all named `m`.
#[derive(Clone, Copy)]
struct Probe {
    name: &'static str,
    decls: &'static str,
    root_members: &'static str,
    param: &'static str,
    arg: &'static str,
    fn_slot: FnSlot,
}

impl Probe {
    const fn new(name: &'static str, param: &'static str, arg: &'static str) -> Self {
        Probe {
            name,
            decls: "",
            root_members: "",
            param,
            arg,
            fn_slot: FnSlot::Key,
        }
    }

    fn ctor_src(&self) -> String {
        let Probe {
            name,
            decls,
            root_members,
            param,
            arg,
            ..
        } = self;
        format!(
            "module test.{name}_ctor\n{decls}\nstructure def Holder {{ param m : {param} }}\n\
             structure def Root {{\n{root_members}\n    let x = Holder(m: {arg})\n}}\n"
        )
    }

    fn fn_src(&self) -> String {
        let Probe {
            name,
            decls,
            root_members,
            param,
            arg,
            fn_slot,
        } = self;
        let (map_ty, map_lit) = match fn_slot {
            FnSlot::Key => (
                format!("Map<{param}, Marker>"),
                format!("map{{{arg} => Thing()}}"),
            ),
            FnSlot::Value => (
                format!("Map<Marker, {param}>"),
                format!("map{{Thing() => {arg}}}"),
            ),
        };
        format!(
            "module test.{name}_fn\n{FN_SITE_TRAIT_DECLS}{decls}\n\
             fn probe(m : {map_ty}) -> Real {{ 0.0 }}\n\
             structure def Root {{\n{root_members}\n    let x = probe({map_lit})\n}}\n"
        )
    }

    fn default_src(&self) -> String {
        let Probe {
            name,
            decls,
            root_members,
            param,
            arg,
            ..
        } = self;
        assert!(
            root_members.is_empty(),
            "{name}: the default site has no Root to carry root_members"
        );
        format!(
            "module test.{name}_default\n{decls}\n\
             structure def Holder {{ param m : {param} = {arg} }}\n"
        )
    }

    fn assert_verdict(&self, expected: &[(DiagnosticCode, &str)]) {
        assert_row(&self.ctor_src(), &self.fn_src(), expected);
    }

    /// [`Probe::assert_verdict`] plus the param-default site.
    fn assert_verdict_at_every_site(&self, expected: &[(DiagnosticCode, &str)]) {
        self.assert_verdict(expected);
        assert_site("default", &self.default_src(), expected);
    }
}

const FN_SITE_TRAIT_DECLS: &str =
    "trait Marker {}\nstructure def Thing : Marker { param x : Real = 0.0 }\n";

/// Asserts that BOTH sources emit exactly `expected`.
fn assert_row(ctor_src: &str, fn_src: &str, expected: &[(DiagnosticCode, &str)]) {
    assert_site("ctor", ctor_src, expected);
    assert_site("fn-call", fn_src, expected);
}

/// Asserts that `src` emits exactly `expected` (code, Error severity, full message,
/// in order) as ctor-conformance diagnostics and no other error.
fn assert_site(site: &str, src: &str, expected: &[(DiagnosticCode, &str)]) {
    let module = bootstrap_compile_source_with_stdlib(src);
    let hygiene = non_ctor_conformance_errors(&module);
    assert!(
        hygiene.is_empty(),
        "{site} site: fixture must be well-formed apart from the row under test.\n\
         source:\n{src}\nnon-conformance errors: {hygiene:#?}"
    );
    let observed: Vec<(Option<DiagnosticCode>, Severity, &str)> = ctor_conformance_diags(&module)
        .into_iter()
        .map(|d| (d.code, d.severity, d.message.as_str()))
        .collect();
    let wanted: Vec<(Option<DiagnosticCode>, Severity, &str)> = expected
        .iter()
        .map(|&(code, message)| (Some(code), Severity::Error, message))
        .collect();
    assert_eq!(
        observed, wanted,
        "{site} site verdict differs.\nsource:\n{src}"
    );
}

const SILENT: &[(DiagnosticCode, &str)] = &[];

#[test]
fn vector_accepts_any_rank1_tensor() {
    Probe {
        root_members: "    param t : Tensor<1, 2, Length> = undef",
        ..Probe::new("vector_tensor", "Vector3<Length>", "t")
    }
    .assert_verdict(SILENT);
}

#[test]
fn vector_rejects_other_arity() {
    Probe::new("vector_arity", "Vector3<Length>", "vec2(1mm, 2mm)").assert_verdict(&[(
        DiagnosticCode::TypeNotConformingToVector,
        "argument 'm' has type 'Vector2<Scalar[m]>' but param 'm' requires vector type \
         'Vector3<Scalar[m]>'",
    )]);
}

/// The compiler cannot count the components of `vec(xs)`, nor the rows of `matrix(rows)`,
/// when the list is a name. Such a vector is judged by its quantity alone.
#[test]
fn vector_of_unknown_arity_is_judged_by_its_quantity() {
    const LISTS: &str = "    let xs = [1mm, 2mm, 3mm]\n    \
         let rows = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]";
    let probe = |name, param, arg| Probe {
        root_members: LISTS,
        ..Probe::new(name, param, arg)
    };
    const PRODUCT: &str = "matrix(rows) * vec3(1mm, 2mm, 3mm)";
    for (name, arg) in [
        ("vector_from_list", "vec(xs)"),
        ("vector_from_product", PRODUCT),
    ] {
        probe(name, "Vector3<Length>", arg).assert_verdict(SILENT);
        probe(name, "Vector3<Mass>", arg).assert_verdict(&[(
            DiagnosticCode::ArgTypeMismatch,
            "argument 'm' has quantity 'Scalar[m]' but param 'm' requires quantity 'Scalar[kg]' \
             (the compared shape 'Vector0<Scalar[m]>' is otherwise accepted at \
             'Vector3<Scalar[kg]>'; only the quantity slot disagrees)",
        )]);
    }
}

#[test]
fn vector_quantity_slot_rejects_dimensionless_and_other_dimension_args() {
    Probe::new("vector_int", "Vector3<Length>", "vec3(1, 2, 3)").assert_verdict_at_every_site(&[(
        DiagnosticCode::ArgTypeMismatch,
        "argument 'm' has quantity 'Int' but param 'm' requires quantity 'Scalar[m]' \
         (the compared shape 'Vector3<Int>' is otherwise accepted at 'Vector3<Scalar[m]>'; \
         only the quantity slot disagrees)",
    )]);
    Probe::new("vector_real", "Vector3<Length>", "vec3(1.0, 2.0, 3.0)")
        .assert_verdict_at_every_site(&[(
            DiagnosticCode::ArgTypeMismatch,
            "argument 'm' has quantity 'Real' but param 'm' requires quantity 'Scalar[m]' \
             (the compared shape 'Vector3<Real>' is otherwise accepted at \
             'Vector3<Scalar[m]>'; only the quantity slot disagrees)",
        )]);
    Probe::new("vector_mass", "Vector3<Length>", "vec3(1kg, 2kg, 3kg)").assert_verdict(&[(
        DiagnosticCode::ArgTypeMismatch,
        "argument 'm' has quantity 'Scalar[kg]' but param 'm' requires quantity 'Scalar[m]' \
         (the compared shape 'Vector3<Scalar[kg]>' is otherwise accepted at \
         'Vector3<Scalar[m]>'; only the quantity slot disagrees)",
    )]);
}

#[test]
fn point_quantity_slot_rejects_other_dimension() {
    Probe::new("point_mass", "Point3<Length>", "point3(1kg, 2kg, 3kg)").assert_verdict(&[(
        DiagnosticCode::ArgTypeMismatch,
        "argument 'm' has quantity 'Scalar[kg]' but param 'm' requires quantity 'Scalar[m]' \
         (the compared shape 'Point3<Scalar[kg]>' is otherwise accepted at \
         'Point3<Scalar[m]>'; only the quantity slot disagrees)",
    )]);
}

#[test]
fn point_quantity_slot_rejects_dimensionless_arg() {
    Probe::new("point_dimensionless", "Point3<Length>", "point3(0, 0, 1)")
        .assert_verdict_at_every_site(&[(
            DiagnosticCode::ArgTypeMismatch,
            "argument 'm' has quantity 'Int' but param 'm' requires quantity 'Scalar[m]' \
             (the compared shape 'Point3<Int>' is otherwise accepted at \
             'Point3<Scalar[m]>'; only the quantity slot disagrees)",
        )]);
}

#[test]
fn point_rejects_scalar_args() {
    Probe::new("point_int", "Point3<Length>", "5").assert_verdict_at_every_site(&[(
        DiagnosticCode::ArgTypeMismatch,
        "argument 'm' has type 'Int' but param 'm' requires type 'Point3<Scalar[m]>'",
    )]);
    Probe::new("point_scalar", "Point3<Length>", "5kg").assert_verdict_at_every_site(&[(
        DiagnosticCode::ArgTypeMismatch,
        "argument 'm' has type 'Scalar[kg]' but param 'm' requires type 'Point3<Scalar[m]>'",
    )]);
    Probe::new("point_scalar_call", "Point3<Length>", "abs(-5kg)").assert_verdict_at_every_site(&[
        (
            DiagnosticCode::ArgTypeMismatch,
            "argument 'm' has type 'Scalar[kg]' but param 'm' requires type 'Point3<Scalar[m]>'",
        ),
    ]);
}

#[test]
fn matrix_quantity_slot_rejects_other_dimension() {
    Probe::new(
        "matrix_quantity",
        "Matrix<3, 3, MomentOfInertia>",
        "matrix([[1mm, 0mm, 0mm], [0mm, 1mm, 0mm], [0mm, 0mm, 1mm]])",
    )
    .assert_verdict(&[(
        DiagnosticCode::ArgTypeMismatch,
        "argument 'm' has quantity 'Scalar[m]' but param 'm' requires quantity \
         'Scalar[m^2·kg·rad^-2]' (the compared shape 'Tensor2x3<Scalar[m]>' is otherwise \
         accepted at 'Matrix3x3<Scalar[m^2·kg·rad^-2]>'; only the quantity slot disagrees)",
    )]);
}

#[test]
fn matrix_quantity_slot_rejects_dimensionless_arg() {
    Probe::new(
        "matrix_real",
        "Matrix<2, 2, Length>",
        "matrix([[1.0, 0.0], [0.0, 1.0]])",
    )
    .assert_verdict_at_every_site(&[(
        DiagnosticCode::ArgTypeMismatch,
        "argument 'm' has quantity 'Real' but param 'm' requires quantity 'Scalar[m]' \
         (the compared shape 'Tensor2x2<Real>' is otherwise accepted at \
         'Matrix2x2<Scalar[m]>'; only the quantity slot disagrees)",
    )]);
}

/// A list at a `Matrix` param is rejected at the ctor and fn-call sites alike, and a
/// nested one is pointed at `matrix(…)`. The default site is not probed: a list literal
/// at a `Matrix` default is already a `CollectionLiteralKindMismatch` error there.
#[test]
fn matrix_rejects_nested_list_and_string_list() {
    Probe::new(
        "matrix_nested_list",
        "Matrix<3, 3, Length>",
        "[[1, 0, 0], [0, 1, 0], [0, 0, 1]]",
    )
    .assert_verdict(&[(
        DiagnosticCode::ArgTypeMismatch,
        "argument 'm' has type 'List<List<Int>>' but param 'm' requires type \
         'Matrix3x3<Scalar[m]>'; write matrix([[...], ...])",
    )]);
    Probe::new(
        "matrix_string_list",
        "Matrix<3, 3, Length>",
        "[\"a\", \"b\"]",
    )
    .assert_verdict(&[(
        DiagnosticCode::ArgTypeMismatch,
        "argument 'm' has type 'List<String>' but param 'm' requires type \
         'Matrix3x3<Scalar[m]>'",
    )]);
}

/// The `matrix(…)` hint covers a rank-2 `Tensor` slot too, and no other rank: a flat
/// list at a rank-1 `Tensor` is not a matrix literal.
#[test]
fn tensor_list_hint_is_rank2_only() {
    Probe::new(
        "tensor2_nested_list",
        "Tensor<2, 3, Length>",
        "[[1mm, 0mm, 0mm], [0mm, 1mm, 0mm], [0mm, 0mm, 1mm]]",
    )
    .assert_verdict(&[(
        DiagnosticCode::ArgTypeMismatch,
        "argument 'm' has type 'List<List<Scalar[m]>>' but param 'm' requires type \
         'Tensor2x3<Scalar[m]>'; write matrix([[...], ...])",
    )]);
    Probe::new(
        "tensor1_flat_list",
        "Tensor<1, 3, Length>",
        "[1mm, 2mm, 3mm]",
    )
    .assert_verdict(&[(
        DiagnosticCode::ArgTypeMismatch,
        "argument 'm' has type 'List<Scalar[m]>' but param 'm' requires type \
         'Tensor1x3<Scalar[m]>'",
    )]);
}

#[test]
fn matrix_rejects_matrix_arg_of_other_arity() {
    Probe {
        root_members: "    param a : Matrix<2, 2, Length> = undef",
        ..Probe::new("matrix_matrix_arity", "Matrix<3, 3, Length>", "a")
    }
    .assert_verdict(&[(
        DiagnosticCode::ArgTypeMismatch,
        "argument 'm' has type 'Matrix2x2<Scalar[m]>' but param 'm' requires type \
         'Matrix3x3<Scalar[m]>'",
    )]);
}

#[test]
fn matrix_rejects_other_column_count() {
    Probe::new(
        "matrix_arity",
        "Matrix<3, 3, Length>",
        "matrix([[1mm, 0mm], [0mm, 1mm]])",
    )
    .assert_verdict_at_every_site(&[(
        DiagnosticCode::ArgTypeMismatch,
        "argument 'm' has type 'Tensor2x2<Scalar[m]>' but param 'm' requires type \
         'Matrix3x3<Scalar[m]>'",
    )]);
}

/// A non-square `matrix(…)` is checked against both extents of the slot, so neither its
/// row count nor its orientation can disagree.
#[test]
fn matrix_judges_a_non_square_arg_by_its_rows_and_cols() {
    const TWO_BY_THREE: &str = "matrix([[1mm, 2mm, 3mm], [4mm, 5mm, 6mm]])";
    Probe::new("matrix_2x3", "Matrix<2, 3, Length>", TWO_BY_THREE)
        .assert_verdict_at_every_site(SILENT);
    let rejected = [
        ("matrix_2x3_at_3x3", "Matrix<3, 3, Length>", "Matrix3x3"),
        ("matrix_2x3_at_3x2", "Matrix<3, 2, Length>", "Matrix3x2"),
    ];
    for (name, param, shape) in rejected {
        let message = format!(
            "argument 'm' has type 'Matrix2x3<Scalar[m]>' but param 'm' requires type \
             '{shape}<Scalar[m]>'"
        );
        Probe::new(name, param, TWO_BY_THREE)
            .assert_verdict_at_every_site(&[(DiagnosticCode::ArgTypeMismatch, &message)]);
    }
}

/// `transpose` of a 2×3 value is 3×2, whether it was built by `matrix(…)` or typed
/// `Matrix<2, 3, …>`, so a 3×2 slot accepts either and a 2×3 slot rejects either.
#[test]
fn matrix_judges_a_transposed_arg_by_its_true_shape() {
    const UNSWAPPED: &[(DiagnosticCode, &str)] = &[(
        DiagnosticCode::ArgTypeMismatch,
        "argument 'm' has type 'Matrix3x2<Scalar[m]>' but param 'm' requires type \
         'Matrix2x3<Scalar[m]>'",
    )];
    const TRANSPOSED_LITERAL: &str = "transpose(matrix([[1mm, 2mm, 3mm], [4mm, 5mm, 6mm]]))";
    Probe::new(
        "matrix_transposed_literal",
        "Matrix<3, 2, Length>",
        TRANSPOSED_LITERAL,
    )
    .assert_verdict_at_every_site(SILENT);
    Probe::new(
        "matrix_transposed_literal_unswapped",
        "Matrix<2, 3, Length>",
        TRANSPOSED_LITERAL,
    )
    .assert_verdict_at_every_site(UNSWAPPED);
    const TWO_BY_THREE: &str = "    param a : Matrix<2, 3, Length> = undef";
    Probe {
        root_members: TWO_BY_THREE,
        ..Probe::new(
            "matrix_transposed_matrix",
            "Matrix<3, 2, Length>",
            "transpose(a)",
        )
    }
    .assert_verdict(SILENT);
    Probe {
        root_members: TWO_BY_THREE,
        ..Probe::new(
            "matrix_transposed_matrix_unswapped",
            "Matrix<2, 3, Length>",
            "transpose(a)",
        )
    }
    .assert_verdict(UNSWAPPED);
}

#[test]
fn matrix_rejects_scalar_leg_and_rank0_tensor_compares_its_quantity() {
    Probe::new("matrix_scalar", "Matrix<3, 3, Length>", "5kg").assert_verdict(&[(
        DiagnosticCode::ArgTypeMismatch,
        "argument 'm' has type 'Scalar[kg]' but param 'm' requires type 'Matrix3x3<Scalar[m]>'",
    )]);
    Probe::new("tensor0_scalar", "Tensor<0, 3, Length>", "5m").assert_verdict(SILENT);
}

/// A rank-0 tensor is one scalar slot, so its quantity conflict carries the literal hint
/// a dimensioned `Scalar` slot's rejection carries, and only at a dimensioned quantity.
#[test]
fn rank0_tensor_quantity_conflict_carries_the_scalar_slot_literal_hint() {
    Probe::new("tensor0_other_dimension", "Tensor<0, 3, Length>", "5kg")
        .assert_verdict_at_every_site(&[(
            DiagnosticCode::ArgTypeMismatch,
            "argument 'm' has quantity 'Scalar[kg]' but param 'm' requires quantity \
             'Scalar[m]' (the compared shape 'Scalar[kg]' is otherwise accepted at \
             'Tensor0x3<Scalar[m]>'; only the quantity slot disagrees); pass a dimensioned \
             Length literal such as `1m`",
        )]);
    Probe::new("tensor0_bare_number", "Tensor<0, 3, Length>", "5").assert_verdict_at_every_site(&[
        (
            DiagnosticCode::ArgTypeMismatch,
            "argument 'm' has quantity 'Int' but param 'm' requires quantity 'Scalar[m]' \
             (the compared shape 'Int' is otherwise accepted at 'Tensor0x3<Scalar[m]>'; \
             only the quantity slot disagrees); pass a dimensioned Length literal such as \
             `1m`",
        ),
    ]);
    Probe::new("tensor0_dimensionless", "Tensor<0, 3, Real>", "5kg").assert_verdict_at_every_site(
        &[(
            DiagnosticCode::ArgTypeMismatch,
            "argument 'm' has quantity 'Scalar[kg]' but param 'm' requires quantity 'Real' \
             (the compared shape 'Scalar[kg]' is otherwise accepted at 'Tensor0x3<Real>'; \
             only the quantity slot disagrees)",
        )],
    );
}

#[test]
fn field_judges_typed_args_and_skips_real_domain() {
    const FIELD: &str = "Field<Point3<Length>, Real>";
    const POINT_FIELD_DEF: &str =
        "field def pf : Point3<Length> -> Real { source = analytical { |p| 1.0 } }";
    let field_probe = |name, param, decls, arg| Probe {
        fn_slot: FnSlot::Value,
        decls,
        ..Probe::new(name, param, arg)
    };
    field_probe("field_lambda", FIELD, "", "|p| 1.0").assert_verdict(SILENT);
    field_probe(
        "field_def",
        FIELD,
        "field def scalar_field : Real -> Real { source = analytical { |x| 100.0 } }",
        "scalar_field",
    )
    .assert_verdict(SILENT);
    field_probe("field_point_def", FIELD, POINT_FIELD_DEF, "pf").assert_verdict(SILENT);
    field_probe("field_typed_lambda", FIELD, "", "|p: Length| 1.0").assert_verdict(&[(
        DiagnosticCode::ArgTypeMismatch,
        "argument 'm' has type 'Function(Scalar[m]) -> Real' but param 'm' requires type \
         'Field<Point3<Scalar[m]>, Real>'",
    )]);
    field_probe(
        "field_length_def",
        FIELD,
        "field def lf : Length -> Real { source = analytical { |x| 1.0 } }",
        "lf",
    )
    .assert_verdict(&[(
        DiagnosticCode::ArgTypeMismatch,
        "argument 'm' has type 'Field<Scalar[m], Real>' but param 'm' requires type \
         'Field<Point3<Scalar[m]>, Real>'",
    )]);
    field_probe(
        "field_codomain",
        "Field<Point3<Length>, Vector3<Length>>",
        POINT_FIELD_DEF,
        "pf",
    )
    .assert_verdict(&[(
        DiagnosticCode::ArgTypeMismatch,
        "argument 'm' has type 'Field<Point3<Scalar[m]>, Real>' but param 'm' requires type \
         'Field<Point3<Scalar[m]>, Vector3<Scalar[m]>>'",
    )]);
    field_probe("field_string", FIELD, "", "\"nope\"").assert_verdict(&[(
        DiagnosticCode::ArgTypeMismatch,
        "argument 'm' has type 'String' but param 'm' requires type \
         'Field<Point3<Scalar[m]>, Real>'",
    )]);
}

#[test]
fn enum_erases_generic_arguments_and_rejects_other_enum() {
    // Erasure is ctor-only: no fn param spelling of an applied generic enum resolves
    // (`unresolved type: Map<Choice<Length>, Marker>`), and a bare `Choice` is an arity error.
    let choice_param = |name, arg| Probe {
        decls: "enum Choice<T> { A, B }\nenum Hue { Red, Green }",
        ..Probe::new(name, "Choice<Length>", arg)
    };
    assert_site(
        "ctor",
        &choice_param("enum_erasure", "Choice.A").ctor_src(),
        SILENT,
    );
    assert_site(
        "ctor",
        &choice_param("enum_generic_cross", "Hue.Red").ctor_src(),
        &[(
            DiagnosticCode::ArgTypeMismatch,
            "argument 'm' has type 'Enum(Hue)' but param 'm' requires type 'Choice<Scalar[m]>'",
        )],
    );
    Probe {
        decls: "enum Choice<T> { A, B }\nenum Hue { Red, Green }",
        ..Probe::new("enum_cross", "Hue", "Choice.A")
    }
    .assert_verdict(&[(
        DiagnosticCode::ArgTypeMismatch,
        "argument 'm' has type 'Enum(Choice)' but param 'm' requires type 'Enum(Hue)'",
    )]);
}

/// Puts the param under test in the `Map` value slot, so the fn-call site reaches the
/// walker without a geometry or datum value as a `Map` key.
const fn value_slot_probe(name: &'static str, param: &'static str, arg: &'static str) -> Probe {
    Probe {
        fn_slot: FnSlot::Value,
        ..Probe::new(name, param, arg)
    }
}

#[test]
fn geometry_rejects_non_geometry_values() {
    for (name, arg, message) in [
        (
            "geometry_int",
            "42",
            "argument 'm' has type 'Int' but param 'm' requires type 'Geometry'",
        ),
        (
            "geometry_string",
            "\"x\"",
            "argument 'm' has type 'String' but param 'm' requires type 'Geometry'",
        ),
        (
            "geometry_bool",
            "true",
            "argument 'm' has type 'Bool' but param 'm' requires type 'Geometry'",
        ),
        (
            "geometry_real",
            "4.5",
            "argument 'm' has type 'Real' but param 'm' requires type 'Geometry'",
        ),
        (
            "geometry_negative_real",
            "-4.5",
            "argument 'm' has type 'Real' but param 'm' requires type 'Geometry'",
        ),
        (
            "geometry_selector",
            "face(box(1mm, 1mm, 1mm), \"x_max\")",
            "argument 'm' has type 'FaceSelector' but param 'm' requires type 'Geometry'",
        ),
    ] {
        value_slot_probe(name, "Geometry", arg)
            .assert_verdict_at_every_site(&[(DiagnosticCode::ArgTypeMismatch, message)]);
    }
}

#[test]
fn geometry_accepts_geometry_values() {
    for (name, arg) in [
        ("geometry_box", "box(1mm, 2mm, 3mm)"),
        (
            "geometry_translate",
            "translate(box(1mm, 1mm, 1mm), 1mm, 0mm, 0mm)",
        ),
        ("geometry_undef", "undef"),
    ] {
        value_slot_probe(name, "Geometry", arg).assert_verdict_at_every_site(SILENT);
    }
}

/// Geometry that is typed `Real` without being a direct builtin call (#8898) must not be
/// taken for a number.
#[test]
fn geometry_leaves_the_scalar_placeholder_unjudged() {
    value_slot_probe(
        "geometry_if",
        "Geometry",
        "if true then box(1mm, 1mm, 1mm) else box(2mm, 2mm, 2mm)",
    )
    .assert_verdict_at_every_site(SILENT);
    Probe {
        decls: "fn mk(s : Length) { box(s, s, s) }",
        ..value_slot_probe("geometry_untyped_fn", "Geometry", "mk(1mm)")
    }
    .assert_verdict_at_every_site(SILENT);
}

#[test]
fn datum_ref_accepts_datums() {
    for (name, arg) in [
        ("datum_plane", "plane_xy(0mm)"),
        ("datum_axis", "axis_z(point3(0mm, 0mm, 0mm))"),
        ("datum_direction", "dir(0, 0, 1)"),
        ("datum_point", "point3(0mm, 0mm, 0mm)"),
        (
            "datum_frame",
            "frame_at(point3(0mm, 0mm, 0mm), dir(1, 0, 0), dir(0, 0, 1))",
        ),
    ] {
        value_slot_probe(name, "DatumRef", arg).assert_verdict_at_every_site(SILENT);
    }
}

/// `joint_axis` returns the joint's axis, here a datum, but is typed as its first argument,
/// the joint.
#[test]
fn geometry_leaves_a_deferred_builtin_call_unjudged() {
    value_slot_probe(
        "deferred_call",
        "DatumRef",
        "joint_axis(prismatic(dir(0, 0, 1), 0mm .. 10mm))",
    )
    .assert_verdict_at_every_site(SILENT);
    value_slot_probe(
        "deferred_if",
        "DatumRef",
        "if true then joint_axis(prismatic(dir(0, 0, 1), 0mm .. 10mm)) \
         else joint_axis(prismatic(dir(1, 0, 0), 0mm .. 10mm))",
    )
    .assert_verdict_at_every_site(SILENT);
    Probe {
        decls: "enum Side { Near, Far }",
        ..value_slot_probe(
            "deferred_match",
            "DatumRef",
            "match Side.Near { Near => joint_axis(prismatic(dir(0, 0, 1), 0mm .. 10mm)), \
             Far => joint_axis(prismatic(dir(1, 0, 0), 0mm .. 10mm)) }",
        )
    }
    .assert_verdict_at_every_site(SILENT);
    Probe {
        root_members: "    let j = prismatic(dir(0, 0, 1), 0mm .. 10mm)\n    \
                       let ax = joint_axis(j)",
        ..value_slot_probe("deferred_let", "DatumRef", "ax")
    }
    .assert_verdict(SILENT);
    Probe {
        decls: "structure def Arm {\n    let j = prismatic(dir(0, 0, 1), 0mm .. 10mm)\n    \
                pub let ax = joint_axis(j)\n}",
        root_members: "    sub arm = Arm()",
        ..value_slot_probe("deferred_sub_let", "DatumRef", "self.arm.ax")
    }
    .assert_verdict(SILENT);
}

/// A callee the compiler cannot resolve is reported, if at all, by its own diagnostic, and
/// the type guessed for the call is not reported as the author's.
#[test]
fn geometry_leaves_an_unresolved_call_unjudged() {
    for (name, arg) in [
        ("unresolved_int", "nosuch(42)"),
        ("unresolved_string", "nosuch(\"x\")"),
    ] {
        value_slot_probe(name, "Geometry", arg).assert_verdict_at_every_site(SILENT);
    }
    for (name, functions) in [
        (
            "later_fn",
            "fn make(s : Length) -> Holder { Holder(m: cube(s)) }\n\
             fn cube(s : Length) -> Geometry { box(s, s, s) }",
        ),
        (
            "applied_fn_param",
            "fn make(f : (Length) -> Geometry, s : Length) -> Holder { Holder(m: f(s)) }",
        ),
    ] {
        let src = format!(
            "module test.{name}\nstructure def Holder {{ param m : Geometry = undef }}\n{functions}\n"
        );
        assert_site("fn-body ctor", &src, SILENT);
    }
}

/// These calls also carry a name `is_known_builtin` does not know, but the compiler types
/// them itself.
#[test]
fn geometry_rejects_calls_the_compiler_types_itself() {
    for (name, arg, message) in [
        (
            "interpolated_string",
            "\"{n}\"",
            "argument 'm' has type 'String' but param 'm' requires type 'Geometry'",
        ),
        (
            "cost_aggregate",
            "cost(self.descendants)",
            "argument 'm' has type 'Scalar[USD]' but param 'm' requires type 'Geometry'",
        ),
        (
            "filtered_descendants",
            "filter(self.descendants, Tagged)",
            "argument 'm' has type 'List<Structure>' but param 'm' requires type 'Geometry'",
        ),
    ] {
        Probe {
            decls: "trait Tagged {}",
            root_members: "    param n : String = \"a\"",
            ..value_slot_probe(name, "Geometry", arg)
        }
        .assert_verdict(&[(DiagnosticCode::ArgTypeMismatch, message)]);
    }
}

/// A trait static fn binds no constructor, so `Steel(…)` is an unresolved call there, but one
/// whose structure is known.
#[test]
fn geometry_rejects_a_promoted_structure_call() {
    let src = format!(
        "module test.promoted_structure\n{FN_SITE_TRAIT_DECLS}\
         structure def Steel {{ param size : Length = 1mm }}\n\
         fn probe(m : Map<Marker, Geometry>) -> Real {{ 0.0 }}\n\
         trait Maker {{\n    \
         fn make(s : Length) -> Real {{ probe(map{{Thing() => Steel(size: s)}}) }}\n}}\n"
    );
    assert_site(
        "trait static fn",
        &src,
        &[(
            DiagnosticCode::ArgTypeMismatch,
            "argument 'm' has type 'Steel' but param 'm' requires type 'Geometry'",
        )],
    );
}

/// A bare `Real` constant is not judged through the implicit-`some` unwrap, which drops the
/// expression (spec §4.9 Known limitation, #9656); under an explicit `some` it is.
#[test]
fn option_geometry_judges_a_real_constant_only_under_some() {
    for (name, arg) in [("option_real", "4.5"), ("option_negative_real", "-4.5")] {
        value_slot_probe(name, "Option<Geometry>", arg).assert_verdict_at_every_site(SILENT);
    }
    value_slot_probe("option_some_real", "Option<Geometry>", "some(4.5)")
        .assert_verdict_at_every_site(&[(
            DiagnosticCode::ArgTypeMismatch,
            "argument 'm' has type 'Real' but param 'm' requires type 'Geometry'",
        )]);
}

#[test]
fn wrapped_geometry_is_judged_per_element() {
    const INT_REJECTED: &[(DiagnosticCode, &str)] = &[(
        DiagnosticCode::ArgTypeMismatch,
        "argument 'm' has type 'Int' but param 'm' requires type 'Geometry'",
    )];
    value_slot_probe("geometry_list_int", "List<Geometry>", "[42]")
        .assert_verdict_at_every_site(INT_REJECTED);
    value_slot_probe("geometry_option_int", "Option<Geometry>", "42")
        .assert_verdict_at_every_site(INT_REJECTED);
    value_slot_probe("geometry_option_box", "Option<Geometry>", "box(1mm, 1mm, 1mm)")
        .assert_verdict_at_every_site(SILENT);
}

/// Both sites with the call inside a dimension-generic fn forwarding `arg` to a
/// `Length` slot.
fn forwarding_sources(name: &str, arg: &str) -> (String, String) {
    let ctor = format!(
        "module test.{name}_ctor\nstructure def Holder {{ param m : Length }}\n\
         fn fwd<Q: Dimension>(x : Scalar<Q>) -> Holder {{ Holder(m: {arg}) }}\n"
    );
    let fn_call = format!(
        "module test.{name}_fn\n{FN_SITE_TRAIT_DECLS}\
         fn probe(m : Map<Length, Marker>) -> Real {{ 0.0 }}\n\
         fn fwd<Q: Dimension>(x : Scalar<Q>) -> Real {{ probe(map{{{arg} => Thing()}}) }}\n"
    );
    (ctor, fn_call)
}

#[test]
fn scalar_slot_defers_scalar_param_and_rejects_string() {
    let (ctor, fn_call) = forwarding_sources("scalar_param_forward", "x");
    assert_row(&ctor, &fn_call, SILENT);
    let (ctor, fn_call) = forwarding_sources("scalar_param_string", "\"s\"");
    assert_row(
        &ctor,
        &fn_call,
        &[(
            DiagnosticCode::ArgTypeMismatch,
            "argument 'm' has type 'String' but param 'm' requires type 'Scalar[m]'; pass a \
             dimensioned Length literal such as `1m`",
        )],
    );
}
