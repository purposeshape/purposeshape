//! The cursor's binding model, cross-checked against the compiler's own scope
//! statement: the span-based frames of `compile_builder::shadow_lint`, which
//! report every shadowing binder as a `DiagnosticCode::Shadowing` warning. A
//! cross-check, not a precedence function shared through reify-ast, because
//! the two models deliberately differ on guarded `where`/`else` branches and
//! match arms: the compiler folds them into the enclosing frame as siblings,
//! while the LSP gives each a child region (pinned by
//! `references::local::tests::collect_references_guarded_block_shadowing`).
//! Those shapes are excluded; every row is a shape both models claim.

use reify_constraints::SimpleConstraintChecker;
use reify_core::{DiagnosticCode, ModulePath, Severity, SourceSpan};

use super::{CursorTarget, ValueBinding, resolve_cursor};
use crate::test_fixtures::{span_of, word_occurrences};

/// One shadowing shape. Every position is an index into the whole-word
/// occurrences of `name` in `source`.
struct Row {
    label: &'static str,
    source: &'static str,
    name: &'static str,
    outer_decl: usize,
    inner_binder: usize,
    inner_uses: &'static [usize],
    outer_uses: &'static [usize],
}

const ROWS: &[Row] = &[
    Row {
        label: "lambda param over entity param",
        source: "structure S {\n    param x : Real = 1\n    let f = |x| x * 2\n    let y = x\n}\n",
        name: "x",
        outer_decl: 0,
        inner_binder: 1,
        inner_uses: &[2],
        outer_uses: &[3],
    },
    Row {
        label: "quantifier variable over entity param",
        source: "structure S {\n    param x : Real = 0\n    constraint forall x in [1, 2, 3]: x > 0\n    let y = x\n}\n",
        name: "x",
        outer_decl: 0,
        inner_binder: 1,
        inner_uses: &[2],
        outer_uses: &[3],
    },
    Row {
        label: "fn body let over fn param",
        source: "fn f(x: Length) -> Length { let x = 2mm ; x }\n",
        name: "x",
        outer_decl: 0,
        inner_binder: 1,
        inner_uses: &[2],
        outer_uses: &[],
    },
    Row {
        label: "lambda param over fn param",
        source: "fn area(w: Length, h: Length) -> Length { let f = |w| w * h ; f(w) }\n",
        name: "w",
        outer_decl: 0,
        inner_binder: 1,
        inner_uses: &[2],
        outer_uses: &[3],
    },
    Row {
        label: "port body param over entity param",
        source: "trait MechPort { param q : Real }\nstructure S {\n    param q : Real = 1\n    port p : MechPort { param q : Real = 2 }\n    let y = q\n}\n",
        name: "q",
        outer_decl: 1,
        inner_binder: 2,
        inner_uses: &[],
        outer_uses: &[3],
    },
];

#[test]
fn the_cursor_resolves_every_compiler_reported_shadow_the_way_the_compiler_scopes_it() {
    for row in ROWS {
        let parsed = reify_compiler::parse_with_stdlib(row.source, ModulePath::single("test"));
        assert!(
            parsed.errors.is_empty(),
            "{}: fixture must parse clean, got {:?}",
            row.label,
            parsed.errors
        );
        let module = reify_compiler::compile_with_stdlib_checked(&parsed, &SimpleConstraintChecker);
        let errors: Vec<_> = module
            .diagnostics
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .map(|d| &d.message)
            .collect();
        assert!(
            errors.is_empty(),
            "{}: fixture must compile, got {errors:?}",
            row.label
        );

        let sites = word_occurrences(row.source, row.name);
        let token = |index: usize| span_of(sites[index], row.name);
        let (inner, outer) = (token(row.inner_binder), token(row.outer_decl));

        // The compiler's claim: exactly one shadow, the inner binder over the
        // outer declaration.
        let shadows: Vec<_> = module
            .diagnostics
            .iter()
            .filter(|d| d.code == Some(DiagnosticCode::Shadowing))
            .collect();
        assert_eq!(
            shadows.len(),
            1,
            "{}: one shadow expected, got {shadows:?}",
            row.label
        );
        let labels = &shadows[0].labels;
        assert_eq!(labels.len(), 2, "{}: shadow labels {labels:?}", row.label);
        assert!(
            covers(labels[0].span, inner) && covers(labels[1].span, outer),
            "{}: the compiler reports {labels:?}, expected the inner binder {inner:?} \
             shadowing the outer declaration {outer:?}",
            row.label
        );

        // The cursor's claim: each use resolves to the binder in scope there.
        for (uses, expected) in [(row.inner_uses, inner), (row.outer_uses, outer)] {
            for &index in uses {
                match resolve_cursor(&parsed, row.source, sites[index]) {
                    CursorTarget::ValueUse {
                        binding: ValueBinding::Local(binding),
                        token: _,
                    } => assert_eq!(
                        binding.decl_token, expected,
                        "{}: use #{index} of `{}`",
                        row.label, row.name
                    ),
                    other => panic!("{}: use #{index} resolved to {other:?}", row.label),
                }
            }
        }
    }
}

fn covers(outer: SourceSpan, inner: SourceSpan) -> bool {
    outer.start <= inner.start && inner.end <= outer.end
}
