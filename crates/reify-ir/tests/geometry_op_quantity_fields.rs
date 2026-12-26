//! Ratchet on the bare `Value` fields of `GeometryOp` (kernel-interface PRD
//! §4.5, ruling R2): a quantity field takes `Length`/`Angle`, so the count of
//! fields whose type mentions `Value` may only fall, and the baseline falls
//! with it in the same diff.

/// The live count of `Value`-typed `GeometryOp` fields. Equality, not `<=`: a
/// baseline left above the live count would admit a new `Value` field silently.
const VALUE_FIELD_BASELINE: usize = 45;

const OP_SOURCE: &str = include_str!("../src/geometry/op.rs");

/// Does any path segment of `ty`, at any depth, name `Value`? Walked by hand,
/// as `kernel_wrappers_forward_every_capability.rs` does, rather than through
/// syn's `visit` feature.
fn mentions_value(ty: &syn::Type) -> bool {
    match ty {
        syn::Type::Path(p) => p.path.segments.iter().any(|segment| {
            segment.ident == "Value"
                || match &segment.arguments {
                    syn::PathArguments::AngleBracketed(generics) => generics.args.iter().any(
                        |arg| matches!(arg, syn::GenericArgument::Type(t) if mentions_value(t)),
                    ),
                    _ => false,
                }
        }),
        syn::Type::Array(a) => mentions_value(&a.elem),
        syn::Type::Slice(s) => mentions_value(&s.elem),
        syn::Type::Reference(r) => mentions_value(&r.elem),
        syn::Type::Ptr(p) => mentions_value(&p.elem),
        syn::Type::Paren(p) => mentions_value(&p.elem),
        syn::Type::Group(g) => mentions_value(&g.elem),
        syn::Type::Tuple(t) => t.elems.iter().any(mentions_value),
        _ => false,
    }
}

/// `Variant.field` (or `Variant.<index>` for a tuple field) for every field of
/// `enum GeometryOp` in `source` whose type mentions `Value`.
fn value_fields(source: &str) -> Vec<String> {
    let file = syn::parse_file(source).expect("op.rs parses as Rust");
    let op = file
        .items
        .iter()
        .find_map(|item| match item {
            syn::Item::Enum(e) if e.ident == "GeometryOp" => Some(e),
            _ => None,
        })
        .expect("source declares no `enum GeometryOp`");
    let mut out = Vec::new();
    for variant in &op.variants {
        for (index, field) in variant.fields.iter().enumerate() {
            if mentions_value(&field.ty) {
                let name = field
                    .ident
                    .as_ref()
                    .map_or_else(|| index.to_string(), ToString::to_string);
                out.push(format!("{}.{name}", variant.ident));
            }
        }
    }
    out
}

#[test]
fn counter_names_every_value_field_at_any_depth() {
    let seeded = "enum GeometryOp { A { x: Value, y: f64 }, B(Value), C { v: Vec<Value> }, D { l: Length } }";
    assert_eq!(value_fields(seeded), ["A.x", "B.0", "C.v"]);
}

#[test]
fn counter_ignores_a_doc_comment_that_mentions_value() {
    let seeded = "enum GeometryOp {\n    /// Holds no `Value`, though this doc names one.\n    A { l: Length },\n}";
    assert!(value_fields(seeded).is_empty());
}

#[test]
#[should_panic(expected = "no `enum GeometryOp`")]
fn counter_refuses_a_source_without_the_enum() {
    value_fields("enum Other { A { x: Value } }");
}

#[test]
fn value_fields_in_geometry_op_within_baseline() {
    let fields = value_fields(OP_SOURCE);
    let live = fields.len();
    assert!(
        live <= VALUE_FIELD_BASELINE,
        "GeometryOp has {live} Value-typed fields, above the baseline of \
         {VALUE_FIELD_BASELINE}: {fields:?}. A new quantity field takes \
         `Length`/`Angle` (docs/prds/v0_6/kernel-interface-typed-seam.md §4.5), not `Value`."
    );
    assert!(
        live >= VALUE_FIELD_BASELINE,
        "GeometryOp has {live} Value-typed fields, below the baseline of \
         {VALUE_FIELD_BASELINE}: lower VALUE_FIELD_BASELINE to {live} in the same diff."
    );
}
