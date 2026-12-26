//! PVAC's C1′ readers: every `FieldDispositionDeclaration` const literal and
//! every C1′-2 `UndeclaredWrite` registry entry in one Rust source file, read
//! as text over the shared `crate::const_literal`, which owns discovery
//! (headers outside `#[cfg(test)]` items and comments, and the stray literals
//! no header holds), lines and the token readers. This module holds only
//! PVAC's grammar, a leaf that knows nothing of the check that settles it.
//!
//! - **Declaration grammar.** After the `=`, exactly
//!   `[path::]FieldDispositionDeclaration { field: value, .. }` with each of
//!   `producer` and `structure` (a string literal), `populated`
//!   (`&[str, ..]`), `degraded`
//!   (`&[DegradedField { field: str, reason: str, upgrade: None | Some(int) }, ..]`)
//!   and `allowlisted` (`&[AllowlistedField { field: str, owner: int }, ..]`)
//!   given exactly once, in any order, with trailing commas and empty slices
//!   allowed and the entry structs optionally path-qualified.
//! - **Registry grammar.** `[path::]UndeclaredWrite { structure: str,
//!   field: str, owner: int }`, each field exactly once.
//! - Anything else (a non-literal value, a missing, unknown or repeated
//!   field, struct-update `..`) is an `Unreadable` at the header, naming the
//!   field and the token.
//! - **Strays.** A literal of either type that is not its own header's (an
//!   array element, a fn's value, a match-arm value) is an `Unreadable` at
//!   its own line, so no declaration or registry entry goes unread for its
//!   position.
//! - **Lines.** A declaration or registry entry is at its header line; each
//!   set entry at the line of its `field` literal.

pub(crate) use crate::const_literal::Unreadable;
use crate::const_literal::{Tokens, read_literals_and_strays};

/// The type every C1′ declaration is typed and built as.
const DECLARATION_TYPE: &str = "FieldDispositionDeclaration";
/// A `degraded` entry's struct.
const DEGRADED_TYPE: &str = "DegradedField";
/// An `allowlisted` entry's struct.
const ALLOWLISTED_TYPE: &str = "AllowlistedField";
/// The C1′-2 registry entry's type.
const UNDECLARED_WRITE_TYPE: &str = "UndeclaredWrite";

/// One readable C1′ `FieldDispositionDeclaration`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FieldDispositions {
    /// The 1-based line of the `const`/`static` header.
    pub(crate) line: usize,
    pub(crate) producer: String,
    pub(crate) structure: String,
    pub(crate) populated: Vec<Entry>,
    pub(crate) degraded: Vec<DegradedEntry>,
    pub(crate) allowlisted: Vec<AllowlistedEntry>,
}

/// A `populated` field, at its line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Entry {
    pub(crate) field: String,
    pub(crate) line: usize,
}

/// A `degraded` field: why it is always the honest `Undef`, the task owning
/// its upgrade if any, and its line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DegradedEntry {
    pub(crate) field: String,
    pub(crate) reason: String,
    pub(crate) upgrade: Option<u32>,
    pub(crate) line: usize,
}

/// An `allowlisted` field, the task that owns making it real, and its line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AllowlistedEntry {
    pub(crate) field: String,
    pub(crate) owner: u32,
    pub(crate) line: usize,
}

/// One readable C1′-2 `UndeclaredWrite` registry entry, at its header line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct UndeclaredWriteEntry {
    pub(crate) line: usize,
    pub(crate) structure: String,
    pub(crate) field: String,
    pub(crate) owner: u32,
}

/// Every `FieldDispositionDeclaration` in `content`, in source order: each
/// readable one, and each header whose literal cannot be read.
pub(crate) fn dispositions_in(content: &str) -> Vec<Result<FieldDispositions, Unreadable>> {
    read_literals_and_strays(content, DECLARATION_TYPE, read_declaration)
}

/// Every `UndeclaredWrite` registry entry in `content`, in source order.
pub(crate) fn undeclared_writes_in(content: &str) -> Vec<Result<UndeclaredWriteEntry, Unreadable>> {
    read_literals_and_strays(content, UNDECLARED_WRITE_TYPE, read_undeclared_write)
}

/// The declaration literal after a header's `=`, whose header is at `line`.
fn read_declaration(tokens: &mut Tokens<'_, '_>, line: usize) -> Result<FieldDispositions, String> {
    const LITERAL: &str = "the declaration";
    tokens.path_to(DECLARATION_TYPE, LITERAL)?;
    let mut declaration = FieldDispositions {
        line,
        producer: String::new(),
        structure: String::new(),
        populated: Vec::new(),
        degraded: Vec::new(),
        allowlisted: Vec::new(),
    };
    tokens.braced_fields(
        LITERAL,
        &[
            "producer",
            "structure",
            "populated",
            "degraded",
            "allowlisted",
        ],
        |tokens, field| {
            let what = format!("field `{field}`");
            match field {
                "producer" => declaration.producer = tokens.string(&what)?.0,
                "structure" => declaration.structure = tokens.string(&what)?.0,
                "populated" => {
                    declaration.populated = tokens.slice(&what, |tokens| {
                        let (field, line) = tokens.string(&what)?;
                        Ok(Entry { field, line })
                    })?
                }
                "degraded" => {
                    declaration.degraded = tokens.slice(&what, |t| degraded_entry(t, &what))?
                }
                _ => {
                    declaration.allowlisted =
                        tokens.slice(&what, |t| allowlisted_entry(t, &what))?
                }
            }
            Ok(())
        },
    )?;
    Ok(declaration)
}

/// `DegradedField { field: str, reason: str, upgrade: None | Some(int) }`.
fn degraded_entry(tokens: &mut Tokens<'_, '_>, what: &str) -> Result<DegradedEntry, String> {
    tokens.path_to(DEGRADED_TYPE, what)?;
    let mut entry = DegradedEntry {
        field: String::new(),
        reason: String::new(),
        upgrade: None,
        line: 0,
    };
    let what = format!("{what}: `{DEGRADED_TYPE}`");
    tokens.braced_fields(&what, &["field", "reason", "upgrade"], |tokens, field| {
        let field_what = format!("{what} field `{field}`");
        match field {
            "field" => (entry.field, entry.line) = tokens.string(&field_what)?,
            "reason" => entry.reason = tokens.string(&field_what)?.0,
            _ => entry.upgrade = tokens.optional_task_number(&field_what)?,
        }
        Ok(())
    })?;
    Ok(entry)
}

/// `AllowlistedField { field: str, owner: int }`.
fn allowlisted_entry(tokens: &mut Tokens<'_, '_>, what: &str) -> Result<AllowlistedEntry, String> {
    tokens.path_to(ALLOWLISTED_TYPE, what)?;
    let mut entry = AllowlistedEntry {
        field: String::new(),
        owner: 0,
        line: 0,
    };
    let what = format!("{what}: `{ALLOWLISTED_TYPE}`");
    tokens.braced_fields(&what, &["field", "owner"], |tokens, field| {
        let field_what = format!("{what} field `{field}`");
        if field == "field" {
            (entry.field, entry.line) = tokens.string(&field_what)?;
        } else {
            entry.owner = tokens.task_number(&field_what)?;
        }
        Ok(())
    })?;
    Ok(entry)
}

/// The registry literal after a header's `=`, whose header is at `line`.
fn read_undeclared_write(
    tokens: &mut Tokens<'_, '_>,
    line: usize,
) -> Result<UndeclaredWriteEntry, String> {
    const LITERAL: &str = "the undeclared-write entry";
    tokens.path_to(UNDECLARED_WRITE_TYPE, LITERAL)?;
    let mut entry = UndeclaredWriteEntry {
        line,
        structure: String::new(),
        field: String::new(),
        owner: 0,
    };
    tokens.braced_fields(
        LITERAL,
        &["structure", "field", "owner"],
        |tokens, field| {
            let what = format!("field `{field}`");
            match field {
                "structure" => entry.structure = tokens.string(&what)?.0,
                "field" => entry.field = tokens.string(&what)?.0,
                _ => entry.owner = tokens.task_number(&what)?,
            }
            Ok(())
        },
    )?;
    Ok(entry)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The 1-based line of the one line of `text` holding `needle`.
    fn line_holding(text: &str, needle: &str) -> usize {
        let lines: Vec<usize> = text
            .lines()
            .enumerate()
            .filter(|(_, line)| line.contains(needle))
            .map(|(i, _)| i + 1)
            .collect();
        assert_eq!(lines.len(), 1, "{needle:?} must be on exactly one line");
        lines[0]
    }

    /// The one readable declaration of `content`.
    fn only_declaration(content: &str) -> FieldDispositions {
        let mut read = dispositions_in(content);
        assert_eq!(read.len(), 1, "exactly one declaration: {read:#?}");
        read.remove(0)
            .unwrap_or_else(|e| panic!("the declaration must be readable: {e:?}"))
    }

    /// The one unreadable declaration of `content`.
    fn only_unreadable(content: &str) -> Unreadable {
        let mut read = dispositions_in(content);
        assert_eq!(read.len(), 1, "exactly one declaration: {read:#?}");
        match read.remove(0) {
            Ok(declaration) => panic!("must not read: {declaration:#?}"),
            Err(unreadable) => unreadable,
        }
    }

    fn populated(declaration: &FieldDispositions) -> Vec<&str> {
        declaration
            .populated
            .iter()
            .map(|e| e.field.as_str())
            .collect()
    }

    fn degraded(declaration: &FieldDispositions) -> Vec<(&str, &str, Option<u32>)> {
        declaration
            .degraded
            .iter()
            .map(|e| (e.field.as_str(), e.reason.as_str(), e.upgrade))
            .collect()
    }

    fn allowlisted(declaration: &FieldDispositions) -> Vec<(&str, u32)> {
        declaration
            .allowlisted
            .iter()
            .map(|e| (e.field.as_str(), e.owner))
            .collect()
    }

    /// main's `modal::free_vibration` `ModalResult` declaration, verbatim.
    const MODAL: &str = r#"use reify_ir::field_disposition::{
    AllowlistedField, FieldDispositionDeclaration, UndeclaredWrite,
};

/// INV-PD-2's C1′ declaration for the `ModalResult` `modal::free_vibration`
/// builds: `boundary_conditions` and `damping` echo the decoded `ModalOptions`
/// (S15 K5-4).
#[rustfmt::skip]
#[cfg_attr(not(test), expect(dead_code, reason = "gate-only (D2): read by its partition test and the PVAC gate, never by production code"))]
// G-allow: gate-only declaration (D2), consumed by modal_result's disposition partition test via reify_test_support::result_parity::disposition_partition and by the PVAC gate (#7102)
pub(crate) const FREE_VIBRATION_MODAL_RESULT_DISPOSITIONS: FieldDispositionDeclaration = FieldDispositionDeclaration {
    producer: "modal::free_vibration",
    structure: "ModalResult",
    populated: &[
        "modes",
        "boundary_conditions",
        "damping",
        "mass_matrix_norm",
        "stiffness_matrix_norm",
    ],
    degraded: &[],
    allowlisted: &[
        AllowlistedField { field: "part", owner: 7097 },
    ],
};
"#;

    const MODAL_POPULATED: [&str; 5] = [
        "modes",
        "boundary_conditions",
        "damping",
        "mass_matrix_norm",
        "stiffness_matrix_norm",
    ];

    /// main's `MODAL_RESULT_TOPOLOGY_UNDECLARED_WRITE`, verbatim.
    const TOPOLOGY: &str = r#"/// PVAC C1′-2's registry entry for the one field [`build_modal_result`] writes
/// that `ModalResult` does not declare: `topology`, always `Undef` because no
/// producer carries an attributed mesh, owned by #7097.
#[rustfmt::skip]
pub(crate) const MODAL_RESULT_TOPOLOGY_UNDECLARED_WRITE: UndeclaredWrite = UndeclaredWrite { structure: "ModalResult", field: "topology", owner: 7097 };
"#;

    /// main's `solver::elastic_static` `ElasticResult` declaration, verbatim.
    const ELASTIC: &str = r#"#[rustfmt::skip]
#[cfg_attr(not(test), expect(dead_code, reason = "gate-only (D2): read by its partition test and the PVAC gate, never by production code"))]
// G-allow: gate-only declaration (D2), consumed by elastic_result's every_elastic_result_disposition_declaration_holds via compute_targets::test_support::assert_declarations_hold and by the PVAC gate (#7102)
pub(crate) const SOLVER_ELASTIC_STATIC_ELASTIC_RESULT_DISPOSITIONS: FieldDispositionDeclaration = FieldDispositionDeclaration {
    producer: "solver::elastic_static",
    structure: "ElasticResult",
    populated: &[
        "displacement",
        "stress",
        "divergence",
        "gradient",
        "curl",
        "rotation",
        "shear_angles",
        "shell_channels",
        "max_von_mises",
        "converged",
        "iterations",
        "warm_started",
        "error_indicator",
        "global_relative_energy_error",
    ],
    degraded: &[
        DegradedField { field: "frame", reason: "tet stress is already global Cartesian, and the shell arm drops the per-element local frames its solve computes before the value is built", upgrade: Some(12275) },
    ],
    allowlisted: &[
        AllowlistedField { field: "convergence_status", owner: 8266 },
    ],
};
"#;

    /// main's `solver::buckling` pre-stress `ElasticResult` declaration,
    /// verbatim.
    const BUCKLING: &str = r#"/// INV-PD-2's C1′ declaration for the pre-stress `ElasticResult`
/// `solver::buckling` writes into `BucklingResult.pre_stress`, live and on
/// cache replay, through [`ElasticResultParts::single_shot`]. `converged` is
/// the pre-stress solve's true outcome: the kernel's pre-stress CG asserts
/// convergence before it returns. `warm_started` is false by design
/// (esc-8690-1). `iterations` is the `0` the kernel's missing CG count leaves
/// (#7884), and `convergence_status` the success-asserting default (#8266).
#[rustfmt::skip]
#[cfg_attr(not(test), expect(dead_code, reason = "gate-only (D2): read by its partition test and the PVAC gate, never by production code"))]
// G-allow: gate-only declaration (D2), consumed by elastic_result's every_elastic_result_disposition_declaration_holds via compute_targets::test_support::assert_declarations_hold and by the PVAC gate (#7102)
pub(crate) const SOLVER_BUCKLING_ELASTIC_RESULT_DISPOSITIONS: FieldDispositionDeclaration = FieldDispositionDeclaration {
    producer: "solver::buckling",
    structure: "ElasticResult",
    populated: &[
        "displacement",
        "stress",
        "max_von_mises",
        "converged",
        "warm_started",
        "error_indicator",
        "global_relative_energy_error",
    ],
    degraded: &[
        DegradedField { field: "divergence", reason: "the single-shot pre-stress resample computes only displacement and stress, never the displacement gradient", upgrade: None },
        DegradedField { field: "gradient", reason: "the single-shot pre-stress resample computes only displacement and stress, never the displacement gradient", upgrade: None },
        DegradedField { field: "curl", reason: "the single-shot pre-stress resample computes only displacement and stress, never the displacement gradient", upgrade: None },
        DegradedField { field: "rotation", reason: "the single-shot pre-stress resample computes only displacement and stress, never the displacement gradient", upgrade: None },
        DegradedField { field: "shear_angles", reason: "the single-shot pre-stress resample computes only displacement and stress, never the displacement gradient", upgrade: None },
        DegradedField { field: "frame", reason: "the pre-stress column is a tet mesh whose stress is already global Cartesian, so no per-element frame exists", upgrade: None },
        DegradedField { field: "shell_channels", reason: "the pre-stress column is a tet mesh with no mid-surface or thickness axis, so it has no through-thickness layers", upgrade: None },
    ],
    allowlisted: &[
        AllowlistedField { field: "iterations", owner: 7884 },
        AllowlistedField { field: "convergence_status", owner: 8266 },
    ],
};
"#;

    /// (1) The modal house layout: producer, structure, every populated field
    /// at its own line, the allowlisted field with its owner and line, and
    /// the declaration at its header line below its attributes.
    #[test]
    fn the_modal_result_house_layout_reads_every_set_with_its_lines() {
        let declaration = only_declaration(MODAL);
        assert_eq!(declaration.producer, "modal::free_vibration");
        assert_eq!(declaration.structure, "ModalResult");
        assert_eq!(
            declaration.line,
            line_holding(MODAL, "const FREE_VIBRATION_MODAL_RESULT_DISPOSITIONS")
        );
        assert_eq!(populated(&declaration), MODAL_POPULATED);
        for entry in &declaration.populated {
            let quoted = format!("\"{}\",", entry.field);
            assert_eq!(entry.line, line_holding(MODAL, &quoted), "{entry:?}");
        }
        assert!(declaration.degraded.is_empty());
        assert_eq!(allowlisted(&declaration), [("part", 7097)]);
        assert_eq!(
            declaration.allowlisted[0].line,
            line_holding(MODAL, "AllowlistedField { field: \"part\"")
        );
    }

    /// (2) A degraded field with `upgrade: Some(12275)` and a reason holding
    /// commas reads intact; `upgrade: None` reads as no upgrade.
    #[test]
    fn degraded_fields_read_their_reasons_and_upgrades() {
        let elastic = only_declaration(ELASTIC);
        assert_eq!(elastic.producer, "solver::elastic_static");
        assert_eq!(elastic.structure, "ElasticResult");
        assert_eq!(populated(&elastic).len(), 14);
        assert_eq!(
            degraded(&elastic),
            [(
                "frame",
                "tet stress is already global Cartesian, and the shell arm drops the per-element \
                 local frames its solve computes before the value is built",
                Some(12275)
            )]
        );
        assert_eq!(
            elastic.degraded[0].line,
            line_holding(ELASTIC, "DegradedField { field: \"frame\"")
        );
        assert_eq!(allowlisted(&elastic), [("convergence_status", 8266)]);

        let buckling = only_declaration(BUCKLING);
        assert_eq!(buckling.producer, "solver::buckling");
        assert_eq!(buckling.degraded.len(), 7);
        assert!(
            buckling
                .degraded
                .iter()
                .all(|entry| entry.upgrade.is_none()),
            "{buckling:#?}"
        );
        assert_eq!(
            allowlisted(&buckling),
            [("iterations", 7884), ("convergence_status", 8266)]
        );
    }

    /// (3) The one-line registry form reads structure, field, owner and line;
    /// a registry entry is not a declaration, nor a declaration an entry.
    #[test]
    fn the_one_line_undeclared_write_reads() {
        let read = undeclared_writes_in(TOPOLOGY);
        assert_eq!(
            read,
            [Ok(UndeclaredWriteEntry {
                line: line_holding(TOPOLOGY, "const MODAL_RESULT_TOPOLOGY_UNDECLARED_WRITE"),
                structure: "ModalResult".to_string(),
                field: "topology".to_string(),
                owner: 7097,
            })]
        );
        assert!(dispositions_in(TOPOLOGY).is_empty());
        assert!(undeclared_writes_in(MODAL).is_empty());
    }

    /// rustfmt's reflow of the modal literal reads the same sets, each entry
    /// at its `field` literal's line.
    #[test]
    fn a_rustfmt_reflowed_declaration_reads_the_same_sets() {
        let reflowed = r#"pub(crate) const FREE_VIBRATION_MODAL_RESULT_DISPOSITIONS: FieldDispositionDeclaration =
    FieldDispositionDeclaration {
        producer: "modal::free_vibration",
        structure: "ModalResult",
        populated: &[
            "modes",
            "boundary_conditions",
            "damping",
            "mass_matrix_norm",
            "stiffness_matrix_norm",
        ],
        degraded: &[DegradedField {
            field: "phase",
            reason: "r",
            upgrade: None,
        }],
        allowlisted: &[AllowlistedField {
            field: "part",
            owner: 7097,
        }],
    };
"#;
        let declaration = only_declaration(reflowed);
        assert_eq!(declaration.line, 1);
        assert_eq!(populated(&declaration), MODAL_POPULATED);
        assert_eq!(degraded(&declaration), [("phase", "r", None)]);
        assert_eq!(
            declaration.degraded[0].line,
            line_holding(reflowed, "\"phase\"")
        );
        assert_eq!(allowlisted(&declaration), [("part", 7097)]);
        assert_eq!(
            declaration.allowlisted[0].line,
            line_holding(reflowed, "\"part\"")
        );
    }

    /// Empty `degraded` and `allowlisted` slices, a path-qualified type and
    /// path-qualified entry structs, in any field order, read.
    #[test]
    fn empty_sets_and_path_qualified_structs_read() {
        let content = r#"pub static X: reify_ir::field_disposition::FieldDispositionDeclaration = reify_ir::field_disposition::FieldDispositionDeclaration {
    structure: "S",
    allowlisted: &[],
    degraded: &[reify_ir::field_disposition::DegradedField { upgrade: Some(3), reason: "r", field: "d" }],
    populated: &["p"],
    producer: "demo::p",
};
const Y: FieldDispositionDeclaration = FieldDispositionDeclaration {
    producer: "demo::q",
    structure: "S",
    populated: &[],
    degraded: &[],
    allowlisted: &[reify_ir::field_disposition::AllowlistedField { owner: 4, field: "a" }],
};
"#;
        let read: Vec<FieldDispositions> = dispositions_in(content)
            .into_iter()
            .map(|read| read.expect("both read"))
            .collect();
        assert_eq!(read.len(), 2, "{read:#?}");
        assert_eq!(read[0].producer, "demo::p");
        assert_eq!(populated(&read[0]), ["p"]);
        assert_eq!(degraded(&read[0]), [("d", "r", Some(3))]);
        assert!(read[0].allowlisted.is_empty());
        assert_eq!(read[1].line, 8);
        assert!(read[1].populated.is_empty() && read[1].degraded.is_empty());
        assert_eq!(allowlisted(&read[1]), [("a", 4)]);
    }

    /// A declaration in a `#[cfg(test)]` item and a commented-out header are
    /// not read, by either reader.
    #[test]
    fn test_only_and_commented_declarations_are_not_read() {
        let content = r#"// const OLD: FieldDispositionDeclaration = FieldDispositionDeclaration {
//     producer: "demo::old",
// };
// const W: UndeclaredWrite = UndeclaredWrite { structure: "S", field: "w", owner: 1 };

#[cfg(test)]
mod tests {
    const STUB: FieldDispositionDeclaration = FieldDispositionDeclaration {
        producer: "demo::stub",
        structure: "S",
        populated: &["a"],
        degraded: &[],
        allowlisted: &[],
    };
    const W: UndeclaredWrite = UndeclaredWrite { structure: "S", field: "w", owner: 1 };
}
"#;
        assert!(
            dispositions_in(content).is_empty(),
            "{:#?}",
            dispositions_in(content)
        );
        assert!(
            undeclared_writes_in(content).is_empty(),
            "{:#?}",
            undeclared_writes_in(content)
        );
    }

    /// A literal of producer `demo::p` with `rest` after `populated`.
    fn with_rest(rest: &str) -> String {
        format!(
            "const X: FieldDispositionDeclaration = FieldDispositionDeclaration {{\n\
             \x20   producer: \"demo::p\",\n\
             \x20   populated: &[\"a\"],\n\
             {rest}\n\
             }};\n"
        )
    }

    /// Each departure from the grammar is unreadable at the header line,
    /// with a reason naming the field.
    #[test]
    fn a_departure_from_the_grammar_is_unreadable_naming_the_field() {
        let cases: [(&str, String, &str); 7] = [
            (
                "a non-literal structure",
                with_rest("    structure: MODE,\n    degraded: &[],\n    allowlisted: &[],"),
                "structure",
            ),
            (
                "a missing allowlisted",
                with_rest("    structure: \"S\",\n    degraded: &[],"),
                "allowlisted",
            ),
            (
                "an unknown field",
                with_rest(
                    "    structure: \"S\",\n    degraded: &[],\n    allowlisted: &[],\n    extra: &[],",
                ),
                "extra",
            ),
            (
                "a non-integer owner",
                with_rest(
                    "    structure: \"S\",\n    degraded: &[],\n    \
                     allowlisted: &[AllowlistedField { field: \"c\", owner: OWNER }],",
                ),
                "owner",
            ),
            (
                "a non-integer upgrade",
                with_rest(
                    "    structure: \"S\",\n    \
                     degraded: &[DegradedField { field: \"b\", reason: \"r\", upgrade: Some(X) }],\n    \
                     allowlisted: &[],",
                ),
                "upgrade",
            ),
            (
                "a field given twice",
                with_rest(
                    "    structure: \"S\",\n    structure: \"T\",\n    degraded: &[],\n    allowlisted: &[],",
                ),
                "structure",
            ),
            (
                "a struct update",
                with_rest("    structure: \"S\",\n    degraded: &[],\n    ..DECL"),
                "allowlisted",
            ),
        ];
        for (case, content, field) in cases {
            let unreadable = only_unreadable(&content);
            assert_eq!(unreadable.line, 1, "{case}: {unreadable:?}");
            assert!(
                unreadable.reason.contains(&format!("`{field}`")),
                "{case}: the reason must name `{field}`: {unreadable:?}"
            );
        }
    }

    /// A registry entry whose owner is not a task number is unreadable at
    /// its header, naming `owner`.
    #[test]
    fn an_undeclared_write_with_a_named_owner_is_unreadable() {
        let read = undeclared_writes_in(
            "const W: UndeclaredWrite = UndeclaredWrite { structure: \"S\", field: \"w\", owner: OWNER };\n",
        );
        assert_eq!(read.len(), 1, "{read:#?}");
        let unreadable = read[0].as_ref().expect_err("must not read");
        assert_eq!(unreadable.line, 1);
        assert!(unreadable.reason.contains("`owner`"), "{unreadable:?}");
    }

    /// An unreadable declaration does not hide a readable one after it.
    #[test]
    fn reading_resumes_after_an_unreadable_declaration() {
        let content = format!(
            "{}\n{MODAL}",
            with_rest("    structure: MODE,\n    degraded: &[],\n    allowlisted: &[],")
        );
        let read = dispositions_in(&content);
        assert_eq!(read.len(), 2, "{read:#?}");
        assert!(read[0].is_err(), "{read:#?}");
        assert_eq!(
            read[1].as_ref().expect("the second reads").structure,
            "ModalResult"
        );
    }
}
