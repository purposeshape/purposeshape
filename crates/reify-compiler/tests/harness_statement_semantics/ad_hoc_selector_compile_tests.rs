//! Compiler behavior for ad-hoc selector (@) expressions.

use reify_core::*;
use reify_test_support::bootstrap_compile_source;

#[test]
fn compile_ad_hoc_selector_on_undefined_name_emits_error() {
    // `port` is not a declared port — should produce an unresolved-name error,
    // NOT the old "ad-hoc selector (@) is not yet supported" stub message.
    let source = r#"
structure S {
    let x = port @ face("top")
}
"#;
    let module = bootstrap_compile_source(source);
    let errors: Vec<_> = module
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    assert!(
        !errors.is_empty(),
        "expected compile error for unresolved 'port', but got none"
    );
    // The old stub message should no longer appear
    let has_old_stub = errors.iter().any(|d| {
        d.message
            .contains("ad-hoc selector (@) is not yet supported")
    });
    assert!(
        !has_old_stub,
        "old stub error 'not yet supported' should no longer be emitted"
    );
}

// ── ad-hoc port selector compilation ──────────────────────────────────────────

/// Compile a structure with geometry and `let resolved = p @ face("top")`.
/// @face with a string-literal argument should compile with ZERO errors.
#[test]
fn compile_face_with_named_string_arg_no_error() {
    let source = r#"
trait T { param d : Length }
structure S {
    let shape = box(10mm, 10mm, 10mm)
    port p : out T { param d : Length = 5mm }
    let resolved = p @ face("top")
}
"#;
    let module = bootstrap_compile_source(source);
    let errors: Vec<_> = module
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    assert!(
        errors.is_empty(),
        "expected no error diagnostics for @face with string arg, got: {:?}",
        errors
    );
}

/// Compile a structure with `let resolved = p @ point(10mm, 20mm, 0mm)`.
/// @point with three numeric coordinates should compile with ZERO errors.
/// No geometry declaration required for @point.
#[test]
fn compile_point_with_three_coordinate_args_no_error() {
    let source = r#"
trait T { param d : Length }
structure S {
    port p : out T { param d : Length = 5mm }
    let resolved = p @ point(10mm, 20mm, 0mm)
}
"#;
    let module = bootstrap_compile_source(source);
    let errors: Vec<_> = module
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    assert!(
        errors.is_empty(),
        "expected no error diagnostics for @point with three coords, got: {:?}",
        errors
    );
}

/// Compile a structure with geometry and `let e = p @ edge("left")`.
/// @edge with a string-literal argument should compile with ZERO errors.
#[test]
fn compile_edge_with_named_string_arg_no_error() {
    let source = r#"
trait T { param d : Length }
structure S {
    let shape = box(10mm, 10mm, 10mm)
    port p : out T { param d : Length = 5mm }
    let e = p @ edge("left")
}
"#;
    let module = bootstrap_compile_source(source);
    let errors: Vec<_> = module
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    assert!(
        errors.is_empty(),
        "expected no error diagnostics for @edge with string arg, got: {:?}",
        errors
    );
}

/// Compile a structure with an unknown selector name `@ bogus("arg")`.
/// Should emit at least one error mentioning the unknown selector kind.
#[test]
fn compile_unknown_selector_kind_emits_error_diagnostic() {
    let source = r#"
trait T { param d : Length }
structure S {
    port p : out T { param d : Length = 5mm }
    let r = p @ bogus("arg")
}
"#;
    let module = bootstrap_compile_source(source);
    let errors: Vec<_> = module
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    assert!(
        !errors.is_empty(),
        "expected at least one error diagnostic for unknown selector 'bogus'"
    );
    let has_unknown_selector_error = errors.iter().any(|d| {
        let msg = d.message.to_lowercase();
        msg.contains("unknown selector")
            || msg.contains("unknown @")
            || msg.contains("bogus")
            || msg.contains("unsupported selector")
    });
    assert!(
        has_unknown_selector_error,
        "expected diagnostic mentioning unknown selector 'bogus', got: {:?}",
        errors.iter().map(|d| &d.message).collect::<Vec<_>>()
    );
}

/// Compile a structure with geometry, ports `a`/`b`, and the given `connect`.
fn compile_connect(connect: &str) -> reify_compiler::CompiledModule {
    let source = format!(
        r#"
trait T {{ param d : Length }}
structure def S {{
    let shape = box(10mm, 10mm, 10mm)
    port a : out T {{ param d : Length = 5mm }}
    port b : in T {{ param d : Length = 5mm }}
    {connect}
}}
"#
    );
    bootstrap_compile_source(&source)
}

fn error_diagnostics(module: &reify_compiler::CompiledModule) -> Vec<&Diagnostic> {
    module
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect()
}

/// The module's only Error must be the coded inert-constraint refusal; it is
/// returned so callers can check which selector operands it names.
fn sole_constraint_inert_error(module: &reify_compiler::CompiledModule) -> &Diagnostic {
    let errors = error_diagnostics(module);
    assert_eq!(
        errors.len(),
        1,
        "expected exactly one Error (the inert-constraint refusal), got: {errors:?}"
    );
    let refusal = errors[0];
    assert_eq!(
        refusal.code,
        Some(DiagnosticCode::ConstraintInert),
        "{refusal:?}"
    );
    assert!(
        refusal.message.contains("E_CONSTRAINT_INERT"),
        "{refusal:?}"
    );
    assert!(refusal.message.contains("frame_align_a_b"), "{refusal:?}");
    refusal
}

fn has_constraint_labelled(module: &reify_compiler::CompiledModule, label: &str) -> bool {
    module.templates[0]
        .constraints
        .iter()
        .any(|c| c.label.as_deref() == Some(label))
}

/// `connect a @ face("top") -> b @ face("bottom")` would generate a frame
/// alignment that is undefined on every run, so the compiler refuses to
/// generate it; the connection and its compatibility constraint remain.
#[test]
fn compile_connect_with_face_selectors_refuses_frame_alignment() {
    let module = compile_connect(r#"connect a @ face("top") -> b @ face("bottom")"#);
    let refusal = sole_constraint_inert_error(&module);
    assert!(
        refusal.message.contains(r#"a @ face("top")"#),
        "{refusal:?}"
    );
    assert!(
        refusal.message.contains(r#"b @ face("bottom")"#),
        "{refusal:?}"
    );

    let template = &module.templates[0];
    assert_eq!(
        template.connections.len(),
        1,
        "expected exactly 1 connection"
    );
    assert!(
        template.connections[0].frame_constraint.is_none(),
        "the refused frame alignment must not be recorded on the connection"
    );
    assert!(has_constraint_labelled(&module, "connect_compat_a_b"));
    assert!(!has_constraint_labelled(&module, "frame_align_a_b"));
}

#[test]
fn compile_connect_with_edge_selectors_refuses_frame_alignment() {
    let module = compile_connect(r#"connect a @ edge("e1") -> b @ edge("e2")"#);
    let refusal = sole_constraint_inert_error(&module);
    assert!(refusal.message.contains(r#"a @ edge("e1")"#), "{refusal:?}");
    assert!(refusal.message.contains(r#"b @ edge("e2")"#), "{refusal:?}");
    assert!(!has_constraint_labelled(&module, "frame_align_a_b"));
}

#[test]
fn compile_connect_with_point_and_face_selectors_names_only_the_face() {
    let module = compile_connect(r#"connect a @ point(0mm, 0mm, 0mm) -> b @ face("bottom")"#);
    let refusal = sole_constraint_inert_error(&module);
    assert!(
        refusal.message.contains(r#"b @ face("bottom")"#),
        "{refusal:?}"
    );
    assert!(!refusal.message.contains("@ point"), "{refusal:?}");
    assert!(!has_constraint_labelled(&module, "frame_align_a_b"));
}

/// `chain` desugars each hop into a connection, so a selector-to-selector hop
/// is refused exactly once, as the same `connect` would be.
#[test]
fn compile_chain_with_face_selectors_refuses_frame_alignment_once() {
    let module = compile_connect(r#"chain a @ face("x") -> b @ face("y")"#);
    let refusal = sole_constraint_inert_error(&module);
    assert!(refusal.message.contains(r#"a @ face("x")"#), "{refusal:?}");
    assert!(refusal.message.contains(r#"b @ face("y")"#), "{refusal:?}");
    assert!(has_constraint_labelled(&module, "connect_compat_a_b"));
    assert!(!has_constraint_labelled(&module, "frame_align_a_b"));
}

/// R2 (never-false-Inert): `@point` selectors are outside the proven inert
/// class, so their frame alignment is still generated.
#[test]
fn compile_connect_with_point_selectors_still_generates_frame_alignment() {
    let module = compile_connect("connect a @ point(0mm, 0mm, 20mm) -> b @ point(0mm, 0mm, 20mm)");
    let errors = error_diagnostics(&module);
    assert!(
        errors.is_empty(),
        "expected no error diagnostics for connect with @point selectors, got: {errors:?}"
    );
    assert!(
        !module
            .diagnostics
            .iter()
            .any(|d| d.code == Some(DiagnosticCode::ConstraintInert)),
        "{:?}",
        module.diagnostics
    );
    let template = &module.templates[0];
    assert_eq!(
        template.connections.len(),
        1,
        "expected exactly 1 connection"
    );
    let frame_id = template.connections[0]
        .frame_constraint
        .as_ref()
        .expect("expected frame_constraint to be Some(_) for a @point connect");
    let frame_constraint = template
        .constraints
        .iter()
        .find(|c| &c.id == frame_id)
        .expect("frame_constraint id should appear in template.constraints");
    assert_eq!(frame_constraint.label.as_deref(), Some("frame_align_a_b"));
}

/// Compile a plain logical structure (no geometry let-binding) with @face on a
/// direct port. The compiler should detect the absence of geometry and emit an error.
#[test]
fn compile_face_on_entity_without_geometry_emits_error() {
    let source = r#"
trait T { param d : Length }
structure S {
    port p : out T { param d : Length = 5mm }
    let r = p @ face("top")
}
"#;
    let module = bootstrap_compile_source(source);
    let errors: Vec<_> = module
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    assert!(
        !errors.is_empty(),
        "expected at least one error for @face on entity without geometry"
    );
    let has_geometry_error = errors.iter().any(|d| {
        let msg = d.message.to_lowercase();
        msg.contains("geometry")
    });
    assert!(
        has_geometry_error,
        "expected diagnostic mentioning missing geometry, got: {:?}",
        errors.iter().map(|d| &d.message).collect::<Vec<_>>()
    );
}

/// Compile a structure with a forall quantifier whose predicate uses @face
/// on each element of a collection sub-component. The base is a member-access
/// (p.p), not a direct port — geometry check is deferred to eval time.
#[test]
fn compile_ad_hoc_port_inside_forall_predicate_no_error() {
    let source = r#"
trait T { param d : Length }
structure def Part {
    port p : out T { param d : Length = 5mm }
}
structure def S {
    sub parts : List<Part>
    constraint forall p in parts: p.p @ face("mount") != p.p @ face("side")
}
"#;
    let module = bootstrap_compile_source(source);
    let errors: Vec<_> = module
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    assert!(
        errors.is_empty(),
        "expected no error diagnostics for @face inside forall predicate, got: {:?}",
        errors
    );
}

/// Compile `p @ face(42)` — integer literal instead of string for the face name.
/// Should emit at least one error about the argument type.
#[test]
fn compile_face_arg_non_string_type_emits_error() {
    let source = r#"
trait T { param d : Length }
structure S {
    port p : out T { param d : Length = 5mm }
    let r = p @ face(42)
}
"#;
    let module = bootstrap_compile_source(source);
    let errors: Vec<_> = module
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    assert!(
        !errors.is_empty(),
        "expected at least one error for @face with non-string argument"
    );
    let has_type_error = errors.iter().any(|d| {
        let msg = d.message.to_lowercase();
        msg.contains("string") || msg.contains("expected") || msg.contains("face")
    });
    assert!(
        has_type_error,
        "expected diagnostic about argument type for @face(42), got: {:?}",
        errors.iter().map(|d| &d.message).collect::<Vec<_>>()
    );
}

/// Compile `p @ face("a", "b")` — two arguments instead of one.
/// Asserts: (a) an error whose message contains the @face custom text, and
/// (b) that error has a label with the canonical "wrong number of arguments" text.
#[test]
fn compile_face_wrong_arg_count_uses_canonical_label() {
    let source = r#"
trait T { param d : Length }
structure S {
    let shape = box(10mm, 10mm, 10mm)
    port p : out T { param d : Length = 5mm }
    let r = p @ face("a", "b")
}
"#;
    let module = bootstrap_compile_source(source);
    let errors: Vec<_> = module
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    assert!(
        !errors.is_empty(),
        "expected at least one error for @face with wrong arg count"
    );
    let arg_count_error = errors
        .iter()
        .find(|d| d.message.contains("@face expects exactly 1 argument"));
    assert!(
        arg_count_error.is_some(),
        "expected error containing '@face expects exactly 1 argument', got: {:?}",
        errors.iter().map(|d| &d.message).collect::<Vec<_>>()
    );
    let diag = arg_count_error.unwrap();
    let has_canonical_label = diag
        .labels
        .iter()
        .any(|l| l.message == "wrong number of arguments");
    assert!(
        has_canonical_label,
        "expected label 'wrong number of arguments' on @face arg-count error, got labels: {:?}",
        diag.labels.iter().map(|l| &l.message).collect::<Vec<_>>()
    );
}

/// Compile `p @ edge(width * 2)` — expression argument (not a literal).
/// Expression arguments should compile through without error.
#[test]
fn compile_ad_hoc_selector_accepts_expression_args_no_error() {
    let source = r#"
trait T { param d : Length }
structure S {
    let shape = box(10mm, 10mm, 10mm)
    param width : Length = 10mm
    port p : out T { param d : Length = 5mm }
    let e = p @ edge(width * 2)
}
"#;
    let module = bootstrap_compile_source(source);
    let errors: Vec<_> = module
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    assert!(
        errors.is_empty(),
        "expected no error diagnostics for @edge with expression arg, got: {:?}",
        errors
    );
}
