//! PDROP's C1 declaration reader: every `HonoredSetDeclaration` const literal
//! in one Rust source file, read as text.
//!
//! PRD §12.1 resolved the declaration syntax to a plain `const` struct
//! literal so this reader could consume it directly, and §12.2 fixed
//! discovery by convention, skipping test-only items. Discovery, masking,
//! lines and the token readers are the shared `crate::const_literal`'s; this
//! module holds only PDROP's grammar. So a rustfmt reflow of the house layout
//! reads the same sets, while a literal outside α's grammar is
//! [`Unreadable`], never silently skipped.
//!
//! - **Grammar.** After the `=`, exactly
//!   `[path::]HonoredSetDeclaration { field: value, .. }` with each of
//!   `trampoline` and `structure` (a string literal), `honored`
//!   (`&[str, ..]`), `ignored` (`&[IgnoredParam { param: str, owner: int }, ..]`)
//!   and `not_applicable` (`&[InapplicableParam { param: str, reason: str }, ..]`)
//!   given exactly once, in any order, with trailing commas and empty slices
//!   allowed and the entry structs optionally path-qualified. Anything else
//!   is [`Unreadable`], naming the field and the token.
//! - **Lines.** A declaration is at its header line; each entry at the line
//!   of its `param` literal.

pub(crate) use crate::const_literal::Unreadable;
use crate::const_literal::{Tokens, read_literals};

/// The type every declaration is typed and built as.
const DECLARATION_TYPE: &str = "HonoredSetDeclaration";
/// An `ignored` entry's struct.
const IGNORED_TYPE: &str = "IgnoredParam";
/// A `not_applicable` entry's struct.
const INAPPLICABLE_TYPE: &str = "InapplicableParam";

/// One readable C1 declaration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Declaration {
    /// The 1-based line of the `const`/`static` header.
    pub(crate) line: usize,
    pub(crate) trampoline: String,
    pub(crate) structure: String,
    pub(crate) honored: Vec<Entry>,
    pub(crate) ignored: Vec<IgnoredEntry>,
    pub(crate) not_applicable: Vec<NotApplicableEntry>,
}

/// An `honored` param, at its line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Entry {
    pub(crate) param: String,
    pub(crate) line: usize,
}

/// An `ignored` param, the task that owns honoring it, and its line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct IgnoredEntry {
    pub(crate) param: String,
    pub(crate) owner: u32,
    pub(crate) line: usize,
}

/// A `not_applicable` param, its reason, and its line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NotApplicableEntry {
    pub(crate) param: String,
    pub(crate) reason: String,
    pub(crate) line: usize,
}

/// Every declaration in `content`, in source order: each readable one, and
/// each header whose literal cannot be read.
pub(crate) fn declarations_in(content: &str) -> Vec<Result<Declaration, Unreadable>> {
    read_literals(content, DECLARATION_TYPE, read_literal)
}

/// The literal after a header's `=`, whose header is at `line`.
fn read_literal(tokens: &mut Tokens<'_, '_>, line: usize) -> Result<Declaration, String> {
    const LITERAL: &str = "the declaration";
    tokens.path_to(DECLARATION_TYPE, LITERAL)?;
    let mut declaration = Declaration {
        line,
        trampoline: String::new(),
        structure: String::new(),
        honored: Vec::new(),
        ignored: Vec::new(),
        not_applicable: Vec::new(),
    };
    tokens.braced_fields(
        LITERAL,
        &[
            "trampoline",
            "structure",
            "honored",
            "ignored",
            "not_applicable",
        ],
        |tokens, field| {
            let what = format!("field `{field}`");
            match field {
                "trampoline" => declaration.trampoline = tokens.string(&what)?.0,
                "structure" => declaration.structure = tokens.string(&what)?.0,
                "honored" => {
                    declaration.honored = tokens.slice(&what, |tokens| {
                        let (param, line) = tokens.string(&what)?;
                        Ok(Entry { param, line })
                    })?
                }
                "ignored" => {
                    declaration.ignored = tokens.slice(&what, |t| ignored_entry(t, &what))?
                }
                _ => {
                    declaration.not_applicable =
                        tokens.slice(&what, |t| not_applicable_entry(t, &what))?
                }
            }
            Ok(())
        },
    )?;
    Ok(declaration)
}

/// `IgnoredParam { param: str, owner: int }`.
fn ignored_entry(tokens: &mut Tokens<'_, '_>, what: &str) -> Result<IgnoredEntry, String> {
    tokens.path_to(IGNORED_TYPE, what)?;
    let mut entry = IgnoredEntry {
        param: String::new(),
        owner: 0,
        line: 0,
    };
    let what = format!("{what}: `{IGNORED_TYPE}`");
    tokens.braced_fields(&what, &["param", "owner"], |tokens, field| {
        let field_what = format!("{what} field `{field}`");
        if field == "param" {
            (entry.param, entry.line) = tokens.string(&field_what)?;
        } else {
            entry.owner = tokens.task_number(&field_what)?;
        }
        Ok(())
    })?;
    Ok(entry)
}

/// `InapplicableParam { param: str, reason: str }`.
fn not_applicable_entry(
    tokens: &mut Tokens<'_, '_>,
    what: &str,
) -> Result<NotApplicableEntry, String> {
    tokens.path_to(INAPPLICABLE_TYPE, what)?;
    let mut entry = NotApplicableEntry {
        param: String::new(),
        reason: String::new(),
        line: 0,
    };
    let what = format!("{what}: `{INAPPLICABLE_TYPE}`");
    tokens.braced_fields(&what, &["param", "reason"], |tokens, field| {
        let field_what = format!("{what} field `{field}`");
        if field == "param" {
            (entry.param, entry.line) = tokens.string(&field_what)?;
        } else {
            entry.reason = tokens.string(&field_what)?.0;
        }
        Ok(())
    })?;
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
    fn only_declaration(content: &str) -> Declaration {
        let mut read = declarations_in(content);
        assert_eq!(read.len(), 1, "exactly one declaration: {read:#?}");
        read.remove(0)
            .unwrap_or_else(|e| panic!("the declaration must be readable: {e:?}"))
    }

    /// The one unreadable declaration of `content`.
    fn only_unreadable(content: &str) -> Unreadable {
        let mut read = declarations_in(content);
        assert_eq!(read.len(), 1, "exactly one declaration: {read:#?}");
        match read.remove(0) {
            Ok(declaration) => panic!("must not read: {declaration:#?}"),
            Err(unreadable) => unreadable,
        }
    }

    fn honored(declaration: &Declaration) -> Vec<&str> {
        declaration
            .honored
            .iter()
            .map(|e| e.param.as_str())
            .collect()
    }

    fn ignored(declaration: &Declaration) -> Vec<(&str, u32)> {
        declaration
            .ignored
            .iter()
            .map(|e| (e.param.as_str(), e.owner))
            .collect()
    }

    fn not_applicable(declaration: &Declaration) -> Vec<(&str, &str)> {
        declaration
            .not_applicable
            .iter()
            .map(|e| (e.param.as_str(), e.reason.as_str()))
            .collect()
    }

    /// main's `solver::elastic_static` declaration, verbatim.
    const ELASTIC: &str = r#"use reify_ir::honored_set::{HonoredSetDeclaration, IgnoredParam};

/// INV-PD-1's C1 declaration for `solver::elastic_static`.
#[rustfmt::skip]
pub(crate) const ELASTIC_STATIC_HONORED_SET: HonoredSetDeclaration = HonoredSetDeclaration {
    trampoline: "solver::elastic_static",
    structure: "ElasticOptions",
    honored: &[
        "max_iter",
        "cg_tolerance",
        "threads",
        "shell_threshold",
        "shell_voxel_size",
        "shell_branch_prune_ratio",
        "shell_force",
        "deterministic",
        "adaptive",
        "target_accuracy",
        "max_refinement_iterations",
        "max_dofs",
    ],
    ignored: &[
        IgnoredParam { param: "mesh_size", owner: 7074 },
        IgnoredParam { param: "element_order", owner: 7075 },
        IgnoredParam { param: "target_quantity_of_interest", owner: 7457 },
        IgnoredParam { param: "force_tet", owner: 4746 },
        IgnoredParam { param: "require_hex_wedge", owner: 4746 },
    ],
    not_applicable: &[],
};

/// The `.ri` spelling of each [`ShellForce`]: the one statement of that fact.
const SHELL_FORCES: [(&str, ShellForce); 3] = [
    ("Off", ShellForce::Off),
    ("Auto", ShellForce::Auto),
    ("On", ShellForce::On),
];
"#;

    const ELASTIC_HONORED: [&str; 12] = [
        "max_iter",
        "cg_tolerance",
        "threads",
        "shell_threshold",
        "shell_voxel_size",
        "shell_branch_prune_ratio",
        "shell_force",
        "deterministic",
        "adaptive",
        "target_accuracy",
        "max_refinement_iterations",
        "max_dofs",
    ];

    const ELASTIC_IGNORED: [(&str, u32); 5] = [
        ("mesh_size", 7074),
        ("element_order", 7075),
        ("target_quantity_of_interest", 7457),
        ("force_tet", 4746),
        ("require_hex_wedge", 4746),
    ];

    /// main's `solver::buckling_multi_case` `LoadCase` declaration, verbatim.
    const BUCKLING_LOAD_CASE: &str = r#"/// INV-PD-1's C1 declaration of what `solver::buckling_multi_case` does with
/// each `LoadCase` param: a case's `options` is an `ElasticOptions`, which no
/// buckling solve reads.
#[rustfmt::skip]
pub(crate) const BUCKLING_MULTI_CASE_LOAD_CASE_HONORED_SET: HonoredSetDeclaration = HonoredSetDeclaration {
    trampoline: "solver::buckling_multi_case",
    structure: "LoadCase",
    honored: &[
        "name",
        "loads",
        "supports",
    ],
    ignored: &[],
    not_applicable: &[
        InapplicableParam { param: "options", reason: "it holds ElasticOptions, the static solve's knobs, while a buckling solve is configured only by the shared BucklingOptions argument of solve_buckling_load_cases, which governs every case" },
    ],
};

const SWEEP: LoadCaseSweep = LoadCaseSweep {
    label: "solve_buckling_load_cases (solver::buckling_multi_case)",
    load_case_honored_set: &BUCKLING_MULTI_CASE_LOAD_CASE_HONORED_SET,
};
"#;

    /// main's `solver::buckling_multi_case` `BucklingOptions` declaration,
    /// verbatim.
    const BUCKLING_OPTIONS: &str = r#"#[rustfmt::skip]
pub(crate) const BUCKLING_MULTI_CASE_OPTIONS_HONORED_SET: HonoredSetDeclaration = HonoredSetDeclaration {
    trampoline: "solver::buckling_multi_case",
    structure: "BucklingOptions",
    honored: &[
        "n_modes",
        "tol",
        "max_iters",
        "element_order",
        "sigma",
    ],
    ignored: &[
        IgnoredParam { param: "mode", owner: 7179 },
        IgnoredParam { param: "auto_dense", owner: 7179 },
    ],
    not_applicable: &[],
};
"#;

    /// (a) The elastic_static house layout: 12 honored, 5 ignored with their
    /// owners, every entry at its own line and the declaration at its header.
    #[test]
    fn the_elastic_static_house_layout_reads_every_set_with_its_lines() {
        let declaration = only_declaration(ELASTIC);
        assert_eq!(declaration.trampoline, "solver::elastic_static");
        assert_eq!(declaration.structure, "ElasticOptions");
        assert_eq!(
            declaration.line,
            line_holding(ELASTIC, "const ELASTIC_STATIC_HONORED_SET")
        );
        assert_eq!(honored(&declaration), ELASTIC_HONORED);
        assert_eq!(ignored(&declaration), ELASTIC_IGNORED);
        assert!(declaration.not_applicable.is_empty());
        for entry in &declaration.honored {
            let quoted = format!("\"{}\",", entry.param);
            assert_eq!(entry.line, line_holding(ELASTIC, &quoted), "{entry:?}");
        }
        for entry in &declaration.ignored {
            let quoted = format!("param: \"{}\"", entry.param);
            assert_eq!(entry.line, line_holding(ELASTIC, &quoted), "{entry:?}");
        }
    }

    /// (a) An empty `ignored: &[]`, and a not_applicable reason holding
    /// commas and an apostrophe, read intact.
    #[test]
    fn the_buckling_load_case_layout_reads_an_empty_set_and_a_long_reason() {
        let declaration = only_declaration(BUCKLING_LOAD_CASE);
        assert_eq!(declaration.trampoline, "solver::buckling_multi_case");
        assert_eq!(declaration.structure, "LoadCase");
        assert_eq!(
            declaration.line,
            line_holding(BUCKLING_LOAD_CASE, "const BUCKLING_MULTI_CASE_LOAD_CASE")
        );
        assert_eq!(honored(&declaration), ["name", "loads", "supports"]);
        assert!(declaration.ignored.is_empty());
        assert_eq!(
            not_applicable(&declaration),
            [(
                "options",
                "it holds ElasticOptions, the static solve's knobs, while a buckling solve is \
                 configured only by the shared BucklingOptions argument of \
                 solve_buckling_load_cases, which governs every case"
            )]
        );
        assert_eq!(
            declaration.not_applicable[0].line,
            line_holding(BUCKLING_LOAD_CASE, "InapplicableParam {")
        );
    }

    /// (a) Two ignored entries sharing one owner.
    #[test]
    fn the_buckling_options_layout_reads_two_ignored_entries_of_one_owner() {
        let declaration = only_declaration(BUCKLING_OPTIONS);
        assert_eq!(declaration.trampoline, "solver::buckling_multi_case");
        assert_eq!(declaration.structure, "BucklingOptions");
        assert_eq!(declaration.line, 2);
        assert_eq!(
            honored(&declaration),
            ["n_modes", "tol", "max_iters", "element_order", "sigma"]
        );
        assert_eq!(
            ignored(&declaration),
            [("mode", 7179), ("auto_dense", 7179)]
        );
        assert_eq!(declaration.ignored[0].line, 13);
        assert_eq!(declaration.ignored[1].line, 14);
        assert!(declaration.not_applicable.is_empty());
    }

    /// Several declarations in one file read in source order.
    #[test]
    fn every_declaration_of_a_file_reads_in_source_order() {
        let content = format!("{BUCKLING_LOAD_CASE}\n{BUCKLING_OPTIONS}");
        let structures: Vec<String> = declarations_in(&content)
            .into_iter()
            .map(|read| read.expect("both read").structure)
            .collect();
        assert_eq!(structures, ["LoadCase", "BucklingOptions"]);
    }

    /// (b) rustfmt's reflow of the elastic_static literal: each
    /// `IgnoredParam` over four lines, trailing commas everywhere.
    #[test]
    fn a_rustfmt_reflowed_literal_reads_the_same_sets() {
        let reflowed = r#"pub(crate) const ELASTIC_STATIC_HONORED_SET: HonoredSetDeclaration = HonoredSetDeclaration {
    trampoline: "solver::elastic_static",
    structure: "ElasticOptions",
    honored: &[
        "max_iter",
        "cg_tolerance",
        "threads",
        "shell_threshold",
        "shell_voxel_size",
        "shell_branch_prune_ratio",
        "shell_force",
        "deterministic",
        "adaptive",
        "target_accuracy",
        "max_refinement_iterations",
        "max_dofs",
    ],
    ignored: &[
        IgnoredParam {
            param: "mesh_size",
            owner: 7074,
        },
        IgnoredParam {
            param: "element_order",
            owner: 7075,
        },
        IgnoredParam {
            param: "target_quantity_of_interest",
            owner: 7457,
        },
        IgnoredParam {
            param: "force_tet",
            owner: 4746,
        },
        IgnoredParam {
            param: "require_hex_wedge",
            owner: 4746,
        },
    ],
    not_applicable: &[],
};
"#;
        let declaration = only_declaration(reflowed);
        assert_eq!(declaration.line, 1);
        assert_eq!(honored(&declaration), ELASTIC_HONORED);
        assert_eq!(ignored(&declaration), ELASTIC_IGNORED);
        assert_eq!(
            declaration.ignored[0].line,
            line_holding(reflowed, "\"mesh_size\""),
            "an entry's line is its param's line"
        );
        assert!(declaration.not_applicable.is_empty());
    }

    /// (c) Delimiters and an escaped quote inside a reason are the reason's.
    #[test]
    fn a_reason_holding_delimiters_and_an_escaped_quote_reads_intact() {
        let content = r#"const X: HonoredSetDeclaration = HonoredSetDeclaration {
    trampoline: "solver::t",
    structure: "S",
    honored: &["a"],
    ignored: &[],
    not_applicable: &[
        InapplicableParam { param: "p", reason: "a, b } c ] d \"quoted\" e" },
    ],
};
"#;
        let declaration = only_declaration(content);
        assert_eq!(honored(&declaration), ["a"]);
        assert_eq!(
            not_applicable(&declaration),
            [("p", "a, b } c ] d \"quoted\" e")]
        );
        assert_eq!(declaration.honored[0].line, 4);
        assert_eq!(declaration.not_applicable[0].line, 7);
    }

    /// (c) A comment inside the literal is skipped, entries and all.
    #[test]
    fn a_comment_inside_the_literal_is_not_read() {
        let content = r#"const X: HonoredSetDeclaration = HonoredSetDeclaration {
    trampoline: "solver::t", // the "id" in the stdlib
    structure: "S",
    honored: &[
        "a",
        // "b",
        /* "c", */
    ],
    ignored: &[],
    not_applicable: &[],
};
"#;
        assert_eq!(honored(&only_declaration(content)), ["a"]);
    }

    /// (d) Test-only declarations, commented-out headers, imports and other
    /// mentions of the type are not declarations.
    #[test]
    fn test_only_commented_and_imported_mentions_are_not_read() {
        let content = r#"use reify_ir::honored_set::HonoredSetDeclaration;

// const OLD: HonoredSetDeclaration = HonoredSetDeclaration {
//     trampoline: "solver::old",
// };

pub(crate) fn check(decl: &HonoredSetDeclaration) {}

const SWEEP: LoadCaseSweep = LoadCaseSweep {
    load_case_honored_set: &MULTI_CASE_LOAD_CASE_HONORED_SET,
};

#[cfg(test)]
mod tests {
    use reify_ir::honored_set::{HonoredSetDeclaration, IgnoredParam};

    const STUB: HonoredSetDeclaration = HonoredSetDeclaration {
        trampoline: "solver::stub",
        structure: "LoadCase",
        honored: &["name"],
        ignored: &[IgnoredParam { param: "options", owner: 1 }],
        not_applicable: &[],
    };

    #[test]
    fn t() {
        const TWICE: HonoredSetDeclaration = HonoredSetDeclaration {
            trampoline: STUB.trampoline,
            structure: "LoadCase",
            honored: &[],
            ignored: &[],
            not_applicable: &[],
        };
    }
}
"#;
        assert!(
            declarations_in(content).is_empty(),
            "{:#?}",
            declarations_in(content)
        );
    }

    /// (e) A path-qualified type and path-qualified entry structs read.
    #[test]
    fn a_path_qualified_declaration_reads() {
        let content = r#"pub static X: reify_ir::honored_set::HonoredSetDeclaration = reify_ir::honored_set::HonoredSetDeclaration {
    structure: "S",
    trampoline: "solver::t",
    not_applicable: &[reify_ir::InapplicableParam { reason: "r", param: "n" }],
    ignored: &[reify_ir::honored_set::IgnoredParam { owner: 7, param: "i" }],
    honored: &["h"],
};
"#;
        let declaration = only_declaration(content);
        assert_eq!(declaration.trampoline, "solver::t");
        assert_eq!(declaration.structure, "S");
        assert_eq!(honored(&declaration), ["h"]);
        assert_eq!(ignored(&declaration), [("i", 7)]);
        assert_eq!(not_applicable(&declaration), [("n", "r")]);
    }

    /// A declaration whose header breaks before its literal still reads.
    #[test]
    fn a_header_whose_literal_starts_on_the_next_line_reads() {
        let content = r#"pub(crate) const A_VERY_LONG_NAME_FOR_THE_HONORED_SET: HonoredSetDeclaration =
    HonoredSetDeclaration {
        trampoline: "solver::t",
        structure: "S",
        honored: &["h"],
        ignored: &[],
        not_applicable: &[],
    };
"#;
        let declaration = only_declaration(content);
        assert_eq!(declaration.line, 1);
        assert_eq!(honored(&declaration), ["h"]);
    }

    /// A clean literal around one offending field, for the (f) cases.
    fn with_field(field: &str) -> String {
        format!(
            "const X: HonoredSetDeclaration = HonoredSetDeclaration {{\n\
             \x20   trampoline: \"solver::t\",\n\
             {field}\n\
             \x20   honored: &[\"h\"],\n\
             \x20   not_applicable: &[],\n\
             }};\n"
        )
    }

    /// (f) Each departure from the literal grammar is `Unreadable` at the
    /// header line, with a reason naming the field.
    #[test]
    fn a_departure_from_the_literal_grammar_is_unreadable_naming_the_field() {
        let cases: [(&str, String, &str); 5] = [
            (
                "a non-literal structure",
                with_field("    structure: STRUCTURE,\n    ignored: &[],"),
                "structure",
            ),
            (
                "a missing ignored",
                with_field("    structure: \"S\","),
                "ignored",
            ),
            (
                "an unknown field",
                with_field("    structure: \"S\",\n    ignored: &[],\n    extra: &[],"),
                "extra",
            ),
            (
                "a non-integer owner",
                with_field(
                    "    structure: \"S\",\n    \
                     ignored: &[IgnoredParam { param: \"i\", owner: OWNER }],",
                ),
                "owner",
            ),
            (
                "a field given twice",
                with_field("    structure: \"S\",\n    structure: \"T\",\n    ignored: &[],"),
                "structure",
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

    /// (f) A literal the file never closes is `Unreadable` at its header.
    #[test]
    fn a_literal_unterminated_at_end_of_file_is_unreadable() {
        let content = "\n#[rustfmt::skip]\n\
                       const X: HonoredSetDeclaration = HonoredSetDeclaration {\n\
                       \x20   trampoline: \"solver::t\",\n\
                       \x20   structure: \"S\",\n\
                       \x20   honored: &[\n\
                       \x20       \"h\",\n";
        let unreadable = only_unreadable(content);
        assert_eq!(unreadable.line, 3);
        assert!(
            unreadable.reason.contains("end of file"),
            "the reason must say the file ended: {unreadable:?}"
        );
        assert!(
            unreadable.reason.contains("`honored`"),
            "the reason must name the field it was reading: {unreadable:?}"
        );
    }

    /// An unreadable declaration does not hide a readable one after it.
    #[test]
    fn reading_resumes_after_an_unreadable_declaration() {
        let content = format!(
            "{}\n{BUCKLING_OPTIONS}",
            with_field("    structure: STRUCTURE,\n    ignored: &[],")
        );
        let read = declarations_in(&content);
        assert_eq!(read.len(), 2, "{read:#?}");
        assert!(read[0].is_err(), "{read:#?}");
        assert_eq!(
            read[1].as_ref().expect("the second reads").structure,
            "BucklingOptions"
        );
    }
}
