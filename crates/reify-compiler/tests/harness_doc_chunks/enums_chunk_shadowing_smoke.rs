//! Doc-truth gate for the `enums` chunk's section on naming an enum after a
//! stdlib structure (`crates/reify-mcp/src/tools/chunks/enums.md`, opened by
//! `<!-- ENUM-SHADOWING-SECTION -->`): PRD
//! `docs/prds/v0_6/enum-shadow-coherence.md` §4 M5.
//!
//! It scrapes the served bytes and compiles them the way `reify check` does
//! (`reify_test_support::strict_compile`), the mechanism of
//! `enums_chunk_option_smoke.rs` and `angle_crossings_diagnostics_smoke.rs`.
//! The fence gate compiles `reify` samples only in the ambient regime and
//! accepts any semantic Error for `reify-invalid`, so it cannot tell a collision
//! sample that fails for the documented reason from one that fails for another.
//!
//! Pinned: every `reify` sample passes `reify check`; the rule sample lowers its
//! member to the local enum; the collision sample draws exactly the
//! `ShadowedNameTraitObligation` Error whose message the section quotes; every
//! row of the name table really collides through the trait and member it names;
//! and the generic paragraph's two quoted Errors and its rename remedy, checked
//! by probes with the stdlib structure imported. NOT pinned: the prose wording, the table's "If omitted" column, and
//! the table's COMPLETENESS — a new stdlib obligation can go undocumented here
//! without anything going red.

use std::path::Path;

use reify_compiler::CompiledModule;
use reify_core::{Diagnostic, DiagnosticCode, Severity, Type};
use reify_test_support::strict_compile::compile_entry_source;

use crate::chunk_io::{ENUMS_CHUNK_PATH, read_chunk};
use crate::chunk_markdown::{section_body, table_rows, tagged_fence_bodies};

/// The line that opens the section under test; the heading above it is free to
/// be retitled.
const SECTION_MARKER: &str = "<!-- ENUM-SHADOWING-SECTION -->";

/// How a panic names the section.
const SECTION_TITLE: &str = "naming an enum after a stdlib type (shadowing)";

/// The template, member and local enum of the section's FIRST `reify` sample,
/// the one that shows the rule.
const RULE_TEMPLATE: &str = "Hole";
const RULE_MEMBER: &str = "fit";
const RULE_ENUM: &str = "Fit";

/// The name table's columns: name, trait, import module, member, omission note.
const TABLE_COLUMNS: usize = 5;

/// A generic local enum shadowing the stdlib `Fit` structure, written bare.
const GENERIC_BARE_PROBE: &str = "import std.tolerancing\n\n\
    enum Fit<T> { A { v: T }, B }\n\n\
    structure def Hole {\n    param fit : Fit\n}\n";

/// The same enum written in its applied form.
const GENERIC_APPLIED_PROBE: &str = "import std.tolerancing\n\n\
    enum Fit<T> { A { v: T }, B }\n\n\
    structure def Hole {\n    param fit : Fit<Length>\n}\n";

/// The rename remedy the section names; `HoleFit` is declared nowhere in the
/// stdlib.
const GENERIC_RENAMED_PROBE: &str = "import std.tolerancing\n\n\
    enum HoleFit<T> { A { v: T }, B }\n\n\
    structure def Hole {\n    param fit : HoleFit<Length>\n}\n";

/// The remedy span the section must name, so it is the one compiled above.
const GENERIC_REMEDY_SPAN: &str = "`HoleFit<Length>`";

fn section() -> String {
    section_body(
        &read_chunk(ENUMS_CHUNK_PATH),
        SECTION_MARKER,
        ENUMS_CHUNK_PATH,
        SECTION_TITLE,
    )
}

/// The bodies of the section's fences tagged exactly `tag`, in document order.
fn fences(section: &str, tag: &str) -> Vec<String> {
    tagged_fence_bodies(section, tag, ENUMS_CHUNK_PATH)
}

/// `source` compiled as the entry file `<stem>.ri`, as `reify check` compiles
/// it.
fn reify_check(stem: &str, source: &str) -> CompiledModule {
    compile_entry_source(Path::new(&format!("{stem}.ri")), source)
        .unwrap_or_else(|errors| {
            panic!("{stem}.ri must parse; got {errors:?}\n--- source ---\n{source}")
        })
        .into_entry()
}

fn errors(module: &CompiledModule) -> Vec<&Diagnostic> {
    module
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect()
}

fn obligation_diagnostics(module: &CompiledModule) -> Vec<&Diagnostic> {
    module
        .diagnostics
        .iter()
        .filter(|d| d.code == Some(DiagnosticCode::ShadowedNameTraitObligation))
        .collect()
}

/// The lowered type of `<template>.<member>`, or a panic naming what is there,
/// so a renamed sample fails loudly instead of vacuously.
fn member_cell_type(module: &CompiledModule, template: &str, member: &str) -> Type {
    let tpl = module
        .templates
        .iter()
        .find(|t| t.name == template)
        .unwrap_or_else(|| {
            panic!(
                "template {template:?} not found; available: {:?}",
                module.templates.iter().map(|t| &t.name).collect::<Vec<_>>()
            )
        });
    tpl.value_cells
        .iter()
        .find(|vc| vc.id.member == member)
        .unwrap_or_else(|| {
            panic!(
                "{template}.{member} not found; available: {:?}",
                tpl.value_cells
                    .iter()
                    .map(|vc| &vc.id.member)
                    .collect::<Vec<_>>()
            )
        })
        .cell_type
        .clone()
}

/// Every `reify` sample is a program `reify check` accepts: zero Errors under
/// the strict compile, which the fence gate's ambient compile does not run.
#[test]
fn every_reify_sample_in_the_section_passes_reify_check() {
    let samples = fences(&section(), "reify");
    assert!(
        samples.len() >= 2,
        "the {SECTION_TITLE} section must carry the rule sample and the remedy sample as \
         `reify` fences; found {}",
        samples.len()
    );
    for (index, sample) in samples.iter().enumerate() {
        let module = reify_check(&format!("shadowing_sample_{index}"), sample);
        let errors = errors(&module);
        assert!(
            errors.is_empty(),
            "`reify` sample #{index} of the {SECTION_TITLE} section must pass `reify check`; \
             got: {errors:?}\n--- sample ---\n{sample}"
        );
    }
}

/// The rule the section states: in a declared-type position the local enum
/// wins over the stdlib structure of the same name.
#[test]
fn the_rule_sample_binds_the_local_enum() {
    let samples = fences(&section(), "reify");
    let rule = samples.first().unwrap_or_else(|| {
        panic!("the {SECTION_TITLE} section has no `reify` fence to carry the rule sample")
    });
    let module = reify_check("shadowing_rule", rule);
    let lowered = member_cell_type(&module, RULE_TEMPLATE, RULE_MEMBER);
    assert_eq!(
        lowered,
        Type::Enum(RULE_ENUM.to_string()),
        "the rule sample's `{RULE_TEMPLATE}.{RULE_MEMBER}` must bind the local enum \
         `{RULE_ENUM}`, not the stdlib structure; got {lowered:?}\n--- sample ---\n{rule}"
    );
}

/// The collision sample draws exactly one Error, the obligation Error, and the
/// section quotes its message byte for byte.
#[test]
fn the_collision_sample_reports_the_quoted_diagnostic() {
    let section = section();
    let invalid = fences(&section, "reify-invalid");
    assert_eq!(
        invalid.len(),
        1,
        "the {SECTION_TITLE} section must carry exactly one `reify-invalid` collision sample"
    );
    let quoted = fences(&section, "text");
    assert_eq!(
        quoted.len(),
        1,
        "the {SECTION_TITLE} section must quote the diagnostic in exactly one `text` fence"
    );

    let module = reify_check("shadowing_collision", &invalid[0]);
    let errors = errors(&module);
    assert_eq!(
        errors.len(),
        1,
        "the collision sample must draw exactly one Error; got: {errors:?}\n--- sample ---\n{}",
        invalid[0]
    );
    assert_eq!(
        errors[0].code,
        Some(DiagnosticCode::ShadowedNameTraitObligation),
        "the collision sample's Error must be the obligation Error; got: {:?}",
        errors[0]
    );
    assert_eq!(
        quoted[0].trim(),
        errors[0].message,
        "the section's `text` fence must quote the emitted message exactly"
    );
}

/// Every name the table lists collides: a structure conforming to the row's
/// trait, in a module declaring a local enum of the row's name, draws one
/// obligation diagnostic naming the row's trait, member and name. Other Errors,
/// such as an unrelated required member left unwritten, are tolerated.
#[test]
fn every_documented_obligation_name_collides() {
    let rows = table_rows(&section());
    assert!(
        !rows.is_empty(),
        "the {SECTION_TITLE} section must carry the table of stdlib names a trait obliges"
    );
    for row in &rows {
        assert_eq!(
            row.len(),
            TABLE_COLUMNS,
            "every row of the name table must have {TABLE_COLUMNS} cells (name, trait, \
             import, member, if omitted); got {row:?}"
        );
        let (name, trait_name, module_path, member) = (&row[0], &row[1], &row[2], &row[3]);
        let probe = format!(
            "import {module_path}\n\nenum {name} {{ A, B }}\n\nstructure def Probe : {trait_name} {{\n}}\n"
        );
        let module = reify_check("shadowing_probe", &probe);
        let obligations = obligation_diagnostics(&module);
        assert_eq!(
            obligations.len(),
            1,
            "the row {row:?} must draw exactly one obligation diagnostic; got: {:?}\n\
             --- probe ---\n{probe}",
            module.diagnostics
        );
        for word in [trait_name, member, name] {
            let quoted = format!("'{word}'");
            assert!(
                obligations[0].message.contains(&quoted),
                "the row {row:?}'s obligation diagnostic must name {quoted}; got: {}",
                obligations[0].message
            );
        }
    }
}

/// `text` with every whitespace run collapsed to one space, so the chunk's line
/// wrapping cannot break a `contains` match.
fn collapse_whitespace(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The generic paragraph states what `reify check` does with the stdlib `Fit`
/// structure imported, the case the section covers: bare `Fit` is the arity
/// Error, the applied form `Fit<Length>` is rejected too (the known defect
/// #11977), and renaming the enum is the working fix. The section quotes both
/// Errors and names the renamed form this test compiles.
#[test]
fn the_generic_enum_paragraph_matches_reify_check() {
    let bare = reify_check("shadowing_generic_bare", GENERIC_BARE_PROBE);
    let bare_errors = errors(&bare);
    assert_eq!(
        bare_errors.len(),
        1,
        "bare `Fit` naming a generic local enum must draw exactly one Error; got: \
         {bare_errors:?}\n--- probe ---\n{GENERIC_BARE_PROBE}"
    );
    assert!(
        bare_errors[0]
            .message
            .contains("enum `Fit` expects 1 type argument, found 0"),
        "bare `Fit` must be the spec §3.9.2 arity Error; got: {:?}",
        bare_errors[0]
    );

    let applied = reify_check("shadowing_generic_applied", GENERIC_APPLIED_PROBE);
    let applied_errors = errors(&applied);
    assert!(
        !applied_errors.is_empty(),
        "`Fit<Length>` naming a generic local enum now passes `reify check`: #11977 appears \
         to have landed. Rewrite the generic paragraph of the enums chunk's {SECTION_TITLE} \
         section to say `Fit<Length>` works, then update this test.\n--- probe ---\n\
         {GENERIC_APPLIED_PROBE}"
    );
    assert_eq!(
        applied_errors.len(),
        1,
        "`Fit<Length>` must draw exactly one Error; got: {applied_errors:?}\n--- probe ---\n\
         {GENERIC_APPLIED_PROBE}"
    );
    assert_eq!(
        applied_errors[0].code,
        Some(DiagnosticCode::TypeArgArity),
        "`Fit<Length>`'s Error must be the type-argument arity Error against the stdlib \
         structure; got: {:?}",
        applied_errors[0]
    );

    let renamed = reify_check("shadowing_generic_renamed", GENERIC_RENAMED_PROBE);
    let renamed_errors = errors(&renamed);
    assert!(
        renamed_errors.is_empty(),
        "the renamed generic enum must pass `reify check`; got: {renamed_errors:?}\n\
         --- probe ---\n{GENERIC_RENAMED_PROBE}"
    );

    let section = collapse_whitespace(&section());
    for (probe, message) in [
        ("bare", &bare_errors[0].message),
        ("applied", &applied_errors[0].message),
    ] {
        let quoted = collapse_whitespace(message);
        assert!(
            section.contains(&quoted),
            "the {SECTION_TITLE} section must quote the {probe} generic probe's Error \
             verbatim: {quoted:?}"
        );
    }
    assert!(
        section.contains(GENERIC_REMEDY_SPAN),
        "the {SECTION_TITLE} section must name the rename remedy {GENERIC_REMEDY_SPAN}"
    );
}
