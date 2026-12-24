//! Integration matrix: `annotation_diagnostics_matrix`
//!
//! Pins `compile()`'s annotation diagnostics for every annotation ×
//! declaration kind × arg shape the schema registry distinguishes, end to
//! end: the lowering of annotation args from source, the context each
//! compiler call site passes for its declaration kind, and
//! `schema::validate_via_schema`.
//!
//! Each row names:
//! - `label`:      human-readable identifier for the case
//! - `annotation`: the annotation as source text, e.g. `@shell(0.5)`
//! - `kind`:       the declaration kind the annotation is attached to
//! - `expected`:   expected diagnostics (may be empty)
//!
//! [`fixture`] is the one place that spells a declaration of each kind. The
//! diagnostics a row observes are those whose primary label lies inside the
//! annotation's byte range, which is where schema validation anchors every
//! diagnostic it emits; diagnostics anchored on the declaration itself fall
//! outside that range.

use std::ops::Range;

use reify_core::Diagnostic;
use reify_test_support::{bootstrap_compile_source, errors_only};

/// The declaration kinds an annotation can be attached to.
#[derive(Debug, Clone, Copy)]
enum DeclKind {
    Structure,
    Occurrence,
    Function,
    ConstraintDef,
    Trait,
    Purpose,
    Field,
    Param,
    Let,
}

/// Source text with `annotations` attached, one per line, to a single
/// declaration of `kind`, plus the byte range of each annotation in it.
fn fixture(kind: DeclKind, annotations: &[&str]) -> (String, Vec<Range<u32>>) {
    let (prefix, suffix) = match kind {
        DeclKind::Structure => ("", "\nstructure S { param x : Real = 0 }"),
        DeclKind::Occurrence => ("", "\noccurrence Heat { param temp : Real }"),
        DeclKind::Function => ("", "\nfn f(w: Real) -> Real { w }"),
        DeclKind::ConstraintDef => ("", "\nconstraint def C { param x : Real }"),
        DeclKind::Trait => ("", "\ntrait T { param p : Real }"),
        DeclKind::Purpose => (
            "structure S { param x : Length = 80mm }\n",
            "\npurpose P(subject : Structure) { constraint 80mm > 0mm }",
        ),
        DeclKind::Field => (
            "",
            "\nfield def f : Real -> Real { source = analytical { |p| p } }",
        ),
        DeclKind::Param => ("structure S {\n    ", "\n    param y : Real = 0\n}"),
        DeclKind::Let => ("structure S {\n    ", "\n    let z = 0\n}"),
    };
    let mut source = String::from(prefix);
    let mut ranges = Vec::with_capacity(annotations.len());
    for (i, annotation) in annotations.iter().enumerate() {
        if i > 0 {
            source.push('\n');
        }
        let start = source.len() as u32;
        source.push_str(annotation);
        ranges.push(start..source.len() as u32);
    }
    source.push_str(suffix);
    (source, ranges)
}

/// Compiles `annotations` on a declaration of `kind` and returns the
/// diagnostics anchored inside the annotations' byte range, plus each
/// annotation's byte range.
///
/// The fixture must otherwise compile cleanly, so a declaration spelling that
/// stops compiling cannot pass a zero-diagnostic row vacuously.
fn annotation_diagnostics(
    label: &str,
    kind: DeclKind,
    annotations: &[&str],
) -> (Vec<Diagnostic>, Vec<Range<u32>>) {
    let (source, ranges) = fixture(kind, annotations);
    let module = bootstrap_compile_source(&source);
    assert!(
        errors_only(&module).is_empty(),
        "[{label}] fixture must compile without errors:\n{source}\nerrors: {:?}",
        errors_only(&module),
    );
    let all = ranges[0].start..ranges[ranges.len() - 1].end;
    let anchored = module
        .diagnostics
        .into_iter()
        .filter(|d| {
            d.labels
                .first()
                .is_some_and(|l| l.span.start >= all.start && l.span.end <= all.end)
        })
        .collect();
    (anchored, ranges)
}

/// Shape of an expected diagnostic in the matrix.
#[derive(Debug)]
struct ExpectedDiag {
    /// Substring that must appear in `diagnostic.message`.
    message_substr: &'static str,
    /// Substring that must appear in `diagnostic.labels[0].message`.
    label_substr: &'static str,
}

impl ExpectedDiag {
    fn new(message_substr: &'static str, label_substr: &'static str) -> Self {
        Self {
            message_substr,
            label_substr,
        }
    }
}

/// One row of the fixture matrix.
struct FixtureRow {
    label: &'static str,
    annotation: &'static str,
    kind: DeclKind,
    expected: Vec<ExpectedDiag>,
}

impl FixtureRow {
    fn new(
        label: &'static str,
        annotation: &'static str,
        kind: DeclKind,
        expected: Vec<ExpectedDiag>,
    ) -> Self {
        Self {
            label,
            annotation,
            kind,
            expected,
        }
    }

    fn ok(label: &'static str, annotation: &'static str, kind: DeclKind) -> Self {
        Self::new(label, annotation, kind, vec![])
    }
}

#[test]
fn annotation_diagnostics_matrix() {
    use DeclKind::{
        ConstraintDef, Field, Function, Let, Occurrence, Param, Purpose, Structure, Trait,
    };

    #[rustfmt::skip]
    let rows: Vec<FixtureRow> = vec![
        // ── @test: valid contexts ────────────────────────────────────────
        FixtureRow::ok("test/structure", "@test", Structure),
        FixtureRow::ok("test/occurrence", "@test", Occurrence),
        FixtureRow::ok("test/function", "@test", Function),
        FixtureRow::ok("test/constraint_def", "@test", ConstraintDef),

        // @test: invalid contexts
        FixtureRow::new("test/param-invalid", "@test", Param,
            vec![ExpectedDiag::new("@test is not valid on param declarations", "@test")]),
        FixtureRow::new("test/let-invalid", "@test", Let,
            vec![ExpectedDiag::new("@test is not valid on let declarations", "@test")]),
        FixtureRow::new("test/trait-invalid", "@test", Trait,
            vec![ExpectedDiag::new("@test is not valid on trait declarations", "@test")]),
        FixtureRow::new("test/purpose-invalid", "@test", Purpose,
            vec![ExpectedDiag::new("@test is not valid on purpose declarations", "@test")]),
        FixtureRow::new("test/field-invalid", "@test", Field,
            vec![ExpectedDiag::new("@test is not valid on field declarations", "@test")]),

        // ── @deprecated: valid in every known context ────────────────────
        FixtureRow::ok("deprecated/structure", "@deprecated", Structure),
        FixtureRow::ok("deprecated/occurrence", "@deprecated", Occurrence),
        FixtureRow::ok("deprecated/function", "@deprecated", Function),
        FixtureRow::ok("deprecated/constraint_def", "@deprecated", ConstraintDef),
        FixtureRow::ok("deprecated/trait", "@deprecated", Trait),
        FixtureRow::ok("deprecated/purpose", "@deprecated", Purpose),
        FixtureRow::ok("deprecated/param", "@deprecated", Param),
        FixtureRow::ok("deprecated/let", "@deprecated", Let),
        FixtureRow::ok("deprecated/field", "@deprecated", Field),

        // ── @optimized: valid contexts, no args → 0 diags ───────────────
        FixtureRow::ok("optimized/structure-no-args", "@optimized", Structure),
        FixtureRow::ok("optimized/occurrence-no-args", "@optimized", Occurrence),

        // @optimized: valid contexts with string arg → 0 diags
        FixtureRow::ok("optimized/structure-string-arg", r#"@optimized("k::f")"#, Structure),
        FixtureRow::ok("optimized/occurrence-string-arg", r#"@optimized("k::f")"#, Occurrence),
        FixtureRow::ok("optimized/constraint_def-string-arg", r#"@optimized("k::f")"#, ConstraintDef),
        FixtureRow::ok("optimized/function-string-arg", r#"@optimized("k::f")"#, Function),

        // @optimized: constraint_def/function with no args → missing-target warning
        FixtureRow::new("optimized/constraint_def-no-args", "@optimized", ConstraintDef,
            vec![ExpectedDiag::new("requires a string literal target", "@optimized missing target")]),
        FixtureRow::new("optimized/function-no-args", "@optimized", Function,
            vec![ExpectedDiag::new("requires a string literal target", "@optimized missing target")]),

        // @optimized: invalid contexts
        FixtureRow::new("optimized/param-invalid", "@optimized", Param,
            vec![ExpectedDiag::new("@optimized is not valid on param declarations", "@optimized")]),
        FixtureRow::new("optimized/trait-invalid", "@optimized", Trait,
            vec![ExpectedDiag::new("@optimized is not valid on trait declarations", "@optimized")]),

        // ── @solver_hint: valid contexts ─────────────────────────────────
        // The member rows carry a kind: a bare `@solver_hint` on a param/let
        // draws a "missing kind" warning from solver-hint extraction, a pass
        // separate from schema validation.
        FixtureRow::ok("solver_hint/structure", "@solver_hint", Structure),
        FixtureRow::ok("solver_hint/occurrence", "@solver_hint", Occurrence),
        FixtureRow::ok("solver_hint/param", r#"@solver_hint("preferred_strategy", s)"#, Param),
        FixtureRow::ok("solver_hint/let", r#"@solver_hint("preferred_strategy", s)"#, Let),

        // @solver_hint: invalid context
        FixtureRow::new("solver_hint/function-invalid", "@solver_hint", Function,
            vec![ExpectedDiag::new("@solver_hint is not valid on function declarations", "@solver_hint")]),
        FixtureRow::new("solver_hint/trait-invalid", "@solver_hint", Trait,
            vec![ExpectedDiag::new("@solver_hint is not valid on trait declarations", "@solver_hint")]),

        // ── @shell: valid contexts, various arg shapes ────────────────────
        FixtureRow::ok("shell/structure-bare", "@shell", Structure),
        FixtureRow::ok("shell/occurrence-bare", "@shell", Occurrence),
        FixtureRow::ok("shell/structure-real", "@shell(0.5)", Structure),
        FixtureRow::ok("shell/structure-int", "@shell(2)", Structure),
        FixtureRow::ok("shell/occurrence-real", "@shell(1.0)", Occurrence),

        // @shell: non-numeric arg
        FixtureRow::new("shell/structure-string-arg", r#"@shell("thick")"#, Structure,
            vec![ExpectedDiag::new("must be a numeric literal", "non-numeric thickness")]),

        // @shell: extra args
        FixtureRow::new("shell/structure-extra-args", "@shell(0.5, 0.6)", Structure,
            vec![ExpectedDiag::new("at most one argument", "too many arguments")]),

        // @shell: invalid context with arg (short-circuit: only context-mismatch)
        FixtureRow::new("shell/function-with-arg", r#"@shell("x")"#, Function,
            vec![ExpectedDiag::new("@shell is not valid on function declarations", "@shell")]),

        // ── @solid: valid contexts ────────────────────────────────────────
        FixtureRow::ok("solid/structure-bare", "@solid", Structure),
        FixtureRow::ok("solid/occurrence-bare", "@solid", Occurrence),

        // @solid: any arg on valid context → takes-no-arguments
        FixtureRow::new("solid/structure-real", "@solid(0.5)", Structure,
            vec![ExpectedDiag::new("takes no arguments", "@solid takes no arguments")]),
        FixtureRow::new("solid/structure-int", "@solid(2)", Structure,
            vec![ExpectedDiag::new("takes no arguments", "@solid takes no arguments")]),
        FixtureRow::new("solid/structure-string", r#"@solid("foo")"#, Structure,
            vec![ExpectedDiag::new("takes no arguments", "@solid takes no arguments")]),
        FixtureRow::new("solid/structure-bool", "@solid(true)", Structure,
            vec![ExpectedDiag::new("takes no arguments", "@solid takes no arguments")]),
        FixtureRow::new("solid/structure-ident", "@solid(x)", Structure,
            vec![ExpectedDiag::new("takes no arguments", "@solid takes no arguments")]),
        FixtureRow::new("solid/structure-two-reals", "@solid(0.5, 0.6)", Structure,
            vec![ExpectedDiag::new("takes no arguments", "@solid takes no arguments")]),

        // @solid: invalid context with arg → context-mismatch only (short-circuit)
        FixtureRow::new("solid/function-with-arg", "@solid(0.5)", Function,
            vec![ExpectedDiag::new("@solid is not valid on function declarations", "@solid")]),

        // ── Unknown annotation ────────────────────────────────────────────
        FixtureRow::new("unknown/future_annotation", "@future_annotation", Structure,
            vec![ExpectedDiag::new("unknown annotation @future_annotation", "unknown annotation")]),
        FixtureRow::new("unknown/xyz", "@xyz_not_real", Occurrence,
            vec![ExpectedDiag::new("unknown annotation @xyz_not_real", "unknown annotation")]),
    ];

    // ── Single-annotation rows ────────────────────────────────────────────────
    for row in &rows {
        let (diags, _) = annotation_diagnostics(row.label, row.kind, &[row.annotation]);
        assert_eq!(
            diags.len(),
            row.expected.len(),
            "[{}] expected {} diagnostics, got {}: {:?}",
            row.label,
            row.expected.len(),
            diags.len(),
            diags,
        );
        for (i, (diag, exp)) in diags.iter().zip(row.expected.iter()).enumerate() {
            assert!(
                diag.message.contains(exp.message_substr),
                "[{}] diag[{}] message {:?} does not contain {:?}",
                row.label,
                i,
                diag.message,
                exp.message_substr
            );
            assert!(
                diag.labels[0].message.contains(exp.label_substr),
                "[{}] diag[{}] label {:?} does not contain {:?}",
                row.label,
                i,
                diag.labels[0].message,
                exp.label_substr
            );
        }
    }

    // ── Duplicate-@optimized cases ───────────────────────────────────────────

    // Two valid @optimized on constraint_def → 1 duplicate warning
    {
        let (diags, ranges) = annotation_diagnostics(
            "duplicate-@optimized/constraint_def",
            ConstraintDef,
            &[r#"@optimized("a")"#, r#"@optimized("b")"#],
        );
        assert_eq!(
            diags.len(),
            1,
            "duplicate-@optimized/constraint_def: expected 1 diag, got: {:?}",
            diags
        );
        assert!(
            diags[0].message.contains("multiple @optimized annotations"),
            "unexpected message: {}",
            diags[0].message
        );
        assert_eq!(diags[0].labels[0].message, "duplicate @optimized");
        let span = diags[0].labels[0].span;
        assert_eq!(
            span.start..span.end,
            ranges[1],
            "duplicate warning must be on second annotation's span"
        );
    }

    // Two valid @optimized on function → 1 duplicate warning
    {
        let (diags, ranges) = annotation_diagnostics(
            "duplicate-@optimized/function",
            Function,
            &[r#"@optimized("a")"#, r#"@optimized("b")"#],
        );
        assert_eq!(
            diags.len(),
            1,
            "duplicate-@optimized/function: expected 1 diag, got: {:?}",
            diags
        );
        assert!(diags[0].message.contains("multiple @optimized annotations"));
        let span = diags[0].labels[0].span;
        assert_eq!(span.start..span.end, ranges[1]);
    }

    // Two valid @optimized on structure → 0 duplicate warnings
    {
        let (diags, _) = annotation_diagnostics(
            "duplicate-@optimized/structure",
            Structure,
            &[r#"@optimized("a")"#, r#"@optimized("b")"#],
        );
        assert!(
            diags.is_empty(),
            "duplicate-@optimized/structure: expected 0 diags, got: {:?}",
            diags
        );
    }

    // Malformed then valid @optimized on constraint_def → 1 missing-target, 0 dup
    {
        let (diags, _) = annotation_diagnostics(
            "malformed-then-valid/constraint_def",
            ConstraintDef,
            &["@optimized", r#"@optimized("b")"#],
        );
        assert_eq!(
            diags.len(),
            1,
            "malformed-then-valid/constraint_def: expected 1 diag (missing-target only), got: {:?}",
            diags
        );
        assert!(
            diags[0]
                .message
                .contains("requires a string literal target"),
            "unexpected message: {}",
            diags[0].message
        );
        // No dup warning
        assert!(!diags[0].message.contains("multiple @optimized"));
    }
}
