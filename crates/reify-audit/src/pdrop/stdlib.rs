//! PDROP's stdlib reader: the structure params and `@optimized` targets of one
//! stdlib `.ri` file, read from the parser's AST rather than from text.
//!
//! A structure yields its OWN top-level `param` members, `priv param`
//! included, in source order, at the 1-based line of its `structure def`.
//! An `@optimized("<target>")` annotation on a top-level `fn` yields its
//! target at the annotation's 1-based line; overloads sharing a target yield
//! it once, at the first line.
//!
//!
//! The census never under-reads a target silently. An `@optimized` the
//! reader cannot take a target from is an [`UnreadAnnotation`] at its line:
//! one on a top-level `fn` whose argument is not exactly one plain string
//! literal, and one anywhere else (a member, a trait method, a non-`fn`
//! declaration), found by cross-checking every `@optimized` token in code,
//! as the concrete syntax classifies it, against the annotations the AST
//! walk read. The cross-check matches by line, so a second `@optimized` on a
//! line the walk already read is not seen.
//!
//! Known limits, each of which surfaces as a loud finding rather than a
//! silent pass: params a structure inherits from a trait, and params declared
//! inside a guarded group or a match-arm group, are not read. A declaration
//! naming such a param reads as `param-not-on-structure`, and a kernel that
//! consumes one is not checked for it.

use reify_ast::{Annotation, Declaration, ExprKind, MemberDecl};
use reify_core::ModulePath;
use reify_syntax::{LexicalContext, lexical_context_at};
use std::collections::BTreeSet;

/// One stdlib structure: its name, the line of its `structure def`, and its
/// own top-level params in source order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StdlibStructure {
    pub(crate) name: String,
    pub(crate) line: usize,
    pub(crate) params: Vec<String>,
}

/// One `@optimized` target, at the line of its first annotation in the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OptimizedTarget {
    pub(crate) target: String,
    pub(crate) line: usize,
}

/// An `@optimized` annotation the census could not take a target from, at
/// its 1-based line: its trampoline would otherwise go uncounted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct UnreadAnnotation {
    pub(crate) line: usize,
    pub(crate) reason: String,
}

/// What one stdlib file contributes to PDROP's census.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct StdlibFile {
    pub(crate) structures: Vec<StdlibStructure>,
    pub(crate) targets: Vec<OptimizedTarget>,
    pub(crate) unread: Vec<UnreadAnnotation>,
}

/// The annotation naming a fn's compute trampoline.
const OPTIMIZED: &str = "optimized";

/// [`OPTIMIZED`] as source spells it: the grammar puts the name right after
/// the `@`.
const OPTIMIZED_TOKEN: &str = "@optimized";

/// Read `source`, the content of the stdlib file at `path`. A file the parser
/// reports errors for is `Err`, naming `path` and each error's position: a
/// half-parsed file would silently drop the params and targets past the
/// error.
pub(crate) fn read_stdlib_file(path: &str, source: &str) -> Result<StdlibFile, String> {
    let module = reify_syntax::parse(source, ModulePath::single("pdrop_census"));
    let errors = module.error_positions(source);
    if !errors.is_empty() {
        let rendered: Vec<String> = errors
            .iter()
            .map(|((line, col), message)| format!("{line}:{col}: {message}"))
            .collect();
        return Err(format!("{path} does not parse: {}", rendered.join("; ")));
    }

    let mut file = StdlibFile::default();
    let mut read_lines = BTreeSet::new();
    for declaration in &module.declarations {
        match declaration {
            Declaration::Structure(def) => file.structures.push(StdlibStructure {
                name: def.name.clone(),
                line: line_of(source, def.span.start as usize),
                params: def
                    .members
                    .iter()
                    .filter_map(|member| match member {
                        MemberDecl::Param(param) => Some(param.name.clone()),
                        _ => None,
                    })
                    .collect(),
            }),
            Declaration::Function(def) => {
                for annotation in def.annotations.iter().filter(|a| a.name == OPTIMIZED) {
                    let line = line_of(source, annotation.span.start as usize);
                    read_lines.insert(line);
                    match target_of(annotation) {
                        Ok(target) => {
                            if !file.targets.iter().any(|t| t.target == target) {
                                file.targets.push(OptimizedTarget { target, line });
                            }
                        }
                        Err(reason) => file.unread.push(UnreadAnnotation { line, reason }),
                    }
                }
            }
            _ => {}
        }
    }
    file.unread.extend(
        unwalked_annotation_lines(source, &read_lines)
            .into_iter()
            .map(|line| UnreadAnnotation {
                line,
                reason: format!(
                    "{OPTIMIZED_TOKEN} annotates something other than a top-level fn, and the \
                     census reads only top-level fns, so its trampoline would go uncounted; \
                     put it on a top-level fn, or extend PDROP's stdlib reader"
                ),
            }),
    );
    file.unread.sort_by_key(|unread| unread.line);
    Ok(file)
}

/// The trampoline id an `@optimized` annotation names: its one argument, a
/// plain string literal. Anything else is `Err` with the reason.
fn target_of(annotation: &Annotation) -> Result<String, String> {
    let [arg] = annotation.args.as_slice() else {
        return Err(format!(
            "{OPTIMIZED_TOKEN} takes one argument, the trampoline id as a string literal, but \
             this one has {}, so the census cannot read its target",
            annotation.args.len()
        ));
    };
    match &arg.kind {
        ExprKind::StringLiteral(target) => Ok(target.clone()),
        _ => Err(format!(
            "{OPTIMIZED_TOKEN}'s argument is not a plain string literal, so the census cannot \
             read its target; write the trampoline id as one"
        )),
    }
}

/// The lines of every `@optimized` token in code (not in a comment or a
/// string literal) that `read_lines`, the lines of the annotations the AST
/// walk read, does not hold.
fn unwalked_annotation_lines(source: &str, read_lines: &BTreeSet<usize>) -> BTreeSet<usize> {
    source
        .match_indices(OPTIMIZED_TOKEN)
        .map(|(offset, _)| offset)
        .filter(|&offset| {
            let after = source[offset + OPTIMIZED_TOKEN.len()..].chars().next();
            !after.is_some_and(|c| c.is_alphanumeric() || c == '_')
        })
        .map(|offset| (offset, line_of(source, offset)))
        .filter(|(_, line)| !read_lines.contains(line))
        .filter(|&(offset, _)| {
            !matches!(
                lexical_context_at(source, offset),
                LexicalContext::Comment | LexicalContext::String
            )
        })
        .map(|(_, line)| line)
        .collect()
}

/// The 1-based line holding byte `offset` of `source`.
fn line_of(source: &str, offset: usize) -> usize {
    let end = offset.min(source.len());
    source.as_bytes()[..end]
        .iter()
        .filter(|&&b| b == b'\n')
        .count()
        + 1
}

#[cfg(test)]
mod tests {
    use super::*;

    const PATH: &str = "crates/reify-compiler/stdlib/opts.ri";

    fn read(source: &str) -> StdlibFile {
        read_stdlib_file(PATH, source).unwrap_or_else(|e| panic!("fixture must parse: {e}"))
    }

    /// A structure's own top-level params, in source order, at its
    /// `structure def` line; a `priv param` is a param, while `let` and
    /// `constraint` members are not.
    #[test]
    fn a_structure_yields_its_params_in_order_at_its_def_line() {
        let file = read(
            "// leading comment\n\
             structure def Opts {\n\
             \x20   param a : Int = 1\n\
             \x20   priv param b : Option<Length> = none\n\
             \x20   let l = a + 1\n\
             \x20   constraint a > 0\n\
             }\n",
        );
        assert_eq!(
            file.structures,
            [StdlibStructure {
                name: "Opts".to_string(),
                line: 2,
                params: vec!["a".to_string(), "b".to_string()],
            }]
        );
        assert!(file.targets.is_empty());
    }

    /// A structure conforming to a trait reads its own params only.
    #[test]
    fn a_trait_conforming_structure_reads_its_own_params_only() {
        let file = read("structure def PointLoad : Load {\n    param point : Point3\n}\n");
        assert_eq!(
            file.structures,
            [StdlibStructure {
                name: "PointLoad".to_string(),
                line: 1,
                params: vec!["point".to_string()],
            }]
        );
    }

    /// An `@optimized` fn names its target at the annotation's line; two
    /// overloads sharing a target are one target at the FIRST line; any
    /// other annotation names nothing.
    #[test]
    fn optimized_targets_are_read_once_at_their_first_annotation_line() {
        let file = read(
            "@optimized(\"solver::x\")\n\
             pub fn solve(a : Length) -> Length { a }\n\
             \n\
             @optimized(\"solver::x\")\n\
             pub fn solve(a : Length, b : Length) -> Length { a }\n\
             \n\
             @deprecated(\"use solve\")\n\
             pub fn old(a : Length) -> Length { a }\n",
        );
        assert_eq!(
            file.targets,
            [OptimizedTarget {
                target: "solver::x".to_string(),
                line: 1,
            }]
        );
        assert!(file.structures.is_empty());
    }

    /// An `@optimized` on a top-level fn whose argument is not exactly one
    /// plain string literal names no target: each is an unread annotation at
    /// its line, never a silent skip.
    #[test]
    fn an_optimized_without_one_string_literal_is_unread_at_its_line() {
        let file = read(
            "@optimized\n\
             pub fn bare(a : Length) -> Length { a }\n\
             \n\
             @optimized(\"solver::a\", \"solver::b\")\n\
             pub fn two(a : Length) -> Length { a }\n\
             \n\
             @optimized(target)\n\
             pub fn named(a : Length) -> Length { a }\n",
        );
        assert!(file.targets.is_empty(), "{file:#?}");
        let lines: Vec<usize> = file.unread.iter().map(|u| u.line).collect();
        assert_eq!(lines, [1, 4, 7], "{file:#?}");
        assert!(file.unread[0].reason.contains("has 0"), "{file:#?}");
        assert!(file.unread[1].reason.contains("has 2"), "{file:#?}");
        assert!(
            file.unread[2].reason.contains("not a plain string literal"),
            "{file:#?}"
        );
    }

    /// An `@optimized` the top-level fn walk never visits, here on a
    /// structure and on a trait's fn, is found by the token cross-check
    /// and is unread at its line. One in a comment or a string literal is not
    /// code, and one the walk read is not reported twice.
    #[test]
    fn an_optimized_off_a_top_level_fn_is_unread_and_one_in_a_comment_is_not() {
        let file = read(
            "// @optimized(\"solver::in_comment\")\n\
             @optimized(\"solver::on_structure\")\n\
             structure def Opts {\n\
             \x20   param a : Int = 1\n\
             \x20   param s : String = \"@optimized\"\n\
             }\n\
             \n\
             trait Solves {\n\
             \x20   @optimized(\"solver::on_trait\")\n\
             \x20   fn solve_b(a : Length) -> Length { a }\n\
             }\n\
             \n\
             @optimized(\"solver::x\") /* @optimized */\n\
             pub fn solve(a : Length) -> Length { a }\n",
        );
        assert_eq!(
            file.targets,
            [OptimizedTarget {
                target: "solver::x".to_string(),
                line: 13,
            }]
        );
        let lines: Vec<usize> = file.unread.iter().map(|u| u.line).collect();
        assert_eq!(lines, [2, 9], "{file:#?}");
        assert!(file.unread[0].reason.contains("top-level fn"), "{file:#?}");
    }

    /// A file the parser rejects is an error naming the path and a position.
    #[test]
    fn a_syntax_error_is_an_error_naming_the_path() {
        let err = read_stdlib_file(PATH, "structure def Opts {\n    param a : = \n")
            .expect_err("a syntax error must not read as a clean file");
        assert!(err.contains(PATH), "{err}");
    }
}
