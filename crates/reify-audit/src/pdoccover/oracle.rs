//! PDOCCOVER's name scanners: pure functions over pre-read chunk and source
//! text — the omission lane's documented-name index (`documented_names`), the
//! fabrication lane's existence oracle (`known_name_index`) and the
//! call-shaped mentions a chunk makes ([`chunk_call_mentions`]).
//!
//! No IO and no path scope: which files are chunks and which are oracle
//! sources is the parent `pdoccover` module's scope. Imports come from the
//! lower sibling `registry` (the string-literal grammar `quoted_tokens`,
//! shared with the census, and the `pdoccover:allow` grammar
//! `allow_marker_reason`), from crate-level modules and from std, never from
//! the parent.
//!
//! ### The existence oracle is deliberately asymmetric
//!
//! It is much BROADER than the omission census: the union of every `*_NAMES`
//! registry entry, every identifier-shaped double-quoted string literal under
//! `crates/reify-compiler/src/**/*.rs` and `crates/reify-stdlib/src/**/*.rs`,
//! and every `.ri` declaration in the bundled stdlib. Using the omission
//! census as the oracle would false-flag legitimate builtins wholesale —
//! `clamp`, `lerp` and `dot` are real and documented, but live in
//! `math_signatures.rs`, not `builtin_families.rs`.
//!
//! The asymmetry is the design: a false NEGATIVE (a fabricated name that
//! happens to collide with an unrelated string literal) costs one missed
//! finding, while a false POSITIVE accuses a working builtin and makes the
//! lane untrustworthy. When the two trade off, take the miss.
//!
//! ### Known imprecision — the mention side, not the oracle
//!
//! The oracle is broad, but the *mention* side is only syntactically
//! selective, and that is where the residual noise lives. FIVE syntactic
//! filters are applied in [`chunk_call_mentions`], each decidable from the
//! line alone or from the chunk's own declaration set, each able only to
//! REMOVE an accusation, never add one:
//!
//! 1. **`.` left delimiter** — `solid.volume()` is member access on a
//!    value; the lane has no oracle for methods.
//! 2. **`@` left delimiter** — `pipe@region(outer)` is an ad-hoc port/region
//!    designator on a value (connect.md:52; docs/reify-language-spec.md:1488,
//!    §D5); the same rule as (1), a different delimiter for the same shape.
//! 3. **[`reify_syntax::KEYWORDS`] membership** — the language's full keyword
//!    table (spec §2.10), not just declaration keywords: `Trait::fn(args)` reads
//!    as a call to `fn`, `auto(free)` reads as a call to `auto`; no keyword
//!    is ever a builtin.
//! 4. **file-scoped [`ri_declared_name`]** — a name this chunk's own
//!    example source declares ANYWHERE in it (`fn lateral_area(self)`, or a
//!    trait body declaring `fn make_default()` a few lines above a call to
//!    it) is example-local, not a claim that the compiler provides it,
//!    however far from the declaration the call sits.
//! 5. **elided `(...)` argument list** — geometry.md:126's
//!    `translate(primitive(...), 0, 0, -h/2)` names `primitive` as a
//!    metavariable for "any primitive constructor", not a claim; a fixed
//!    five-byte compare, deliberately a false negative on a real builtin
//!    documented only as `fillet(...)`.
//!
//! ### What #5647 left behind
//!
//! What survives all five needs prose-vs-example-source context that no
//! syntactic rule can decide. Measured against the real corpus at
//! HEAD=4fdfd18513 — an ancestor of this commit, so the run below is
//! reproducible from branch history — exactly two SHAPES survive (not a
//! count to hold onto — see below):
//!
//! - a user-defined name CALLED inside example source that the chunk never
//!   DECLARES at all (`compute_moi(...)` in traits.md) — arguably a genuine
//!   defect rather than detector imprecision: the chunk names a function
//!   that exists nowhere in the compiler or stdlib and gives the reader no
//!   signal that it is a placeholder;
//! - a grammar metavariable that is not a reserved word (`predicate` in
//!   `forall x in collection: predicate(x)`, constraints.md:50-51 — the
//!   `forall` and `exists` productions both use it; the finding cites the
//!   first, 50, because the lane dedupes per (file, name)).
//!
//! Both are prose-vs-example-source judgements, and this detector must not
//! make them. Two rejected approaches, both measured rather than assumed,
//! are recorded here so they are not retried:
//!
//! - a fence-vs-prose / markdown-structure context model is forbidden
//!   outright — it reintroduces the exact silent-blindness failure
//!   `chunk_call_mention_floor_guard_against_real_chunks` exists to convert
//!   into a RED test: a blind extractor makes the fabrication lane report
//!   clean, not RED;
//! - a "single-character argument" metavariable rule (to catch
//!   `predicate(x)` specifically) was measured to ALSO drop `determined`,
//!   `constrained`, `undetermined` and `partially_determined` — FOUR names,
//!   exactly those of spec §2.10's ten-name carve-out that this corpus
//!   documents in the `f(x)` shape, and every one of them a standard
//!   library FUNCTION the spec is explicit is not a keyword, so filter 3
//!   deliberately leaves all four claimable. Blinding the lane to four real
//!   builtins to win one metavariable is the wrong trade. (`some(spec)` is
//!   dropped by the rejected rule too, but is NOT part of that cost and
//!   must not be counted as a fifth: `some` is a §2.10 value-literal
//!   KEYWORD, filter 3 already drops it unconditionally, and
//!   `keyword_filter_excludes_the_spec_carve_outs` omits it from the carve-out
//!   list for exactly that reason.)
//!
//! Do not add a context-modelling filter to [`chunk_call_mentions`] without
//! updating this section and the floor guard's anchor set. A residual false
//! positive is settled by a `pdoccover:allow — <reason>` marker on its line
//! or a `<chunk path>:<name>` ledger row, never by widening a filter — so
//! the gate covers every category.
//!
//! **No residual count is pinned in this comment as an invariant.** The two
//! SHAPES above are the invariant; any site or count cited is a dated
//! measurement, not an assertion — it would be wrong within a single chunk
//! edit, and there is no test behind it (the floor guards deliberately
//! assert floors, never exact counts — see the `pdoccover` module header).
//! Re-measure:
//!
//! ```text
//! reify-audit --pattern PDOCCOVER --project-root . --no-jcodemunch \
//!             --tasks-file <file holding []> --runs-db <scratch path>
//! ```

use super::registry::{allow_marker_reason, quoted_tokens};
use crate::scan_util::{contains_word, is_identifier_shaped, is_word_byte};
use crate::source_shape::{CodeView, CommentSyntax};
use std::collections::BTreeSet;

/// Subset of `names` that is word-boundary-mentioned in ≥1 chunk source.
///
/// `chunk_sources` are pre-read `(path, content)` pairs so the matcher stays
/// pure and unit-testable without disk access.
///
/// Matching is [`crate::scan_util::contains_word`]'s; see its doc for the
/// boundary alphabet, the case-sensitivity and the UTF-8 contract. This lane
/// is where each of the three is exercised rather than assumed: `content` is
/// chunk prose (`§`, `→`, em dashes), `name` is whatever a `*_NAMES` registry
/// holds — for a units registry, routinely `µm` or `°C` — and the names are
/// snake_case builtins, so a prose `Union` must not vouch for `union`.
///
/// Deliberately format-agnostic: no markdown parser, no heading/fence/table
/// awareness. A name mentioned anywhere in any chunk — code span, fence,
/// heading, table cell, bold-prefixed prose, bare prose — counts as
/// documented. PRD §(b) disposition 1 asks for exactly that, and it is what
/// makes the index immune to a chunk reformat.
pub(super) fn documented_names(
    names: &[String],
    chunk_sources: &[(String, String)],
) -> BTreeSet<String> {
    names
        .iter()
        .filter(|name| {
            chunk_sources
                .iter()
                .any(|(_, content)| contains_word(content, name))
        })
        .cloned()
        .collect()
}

/// Leading `[A-Za-z0-9_]` run of `tok` — the identifier at the head of a token
/// like `revolute(a:` or `MaterialFrame`.
fn leading_ident(tok: &str) -> &str {
    let end = tok
        .bytes()
        .position(|b| !is_word_byte(b))
        .unwrap_or(tok.len());
    &tok[..end]
}

/// Declaration keywords that introduce a name in `.ri` source.
///
/// `structure` and `occurrence` are the two-word forms (`structure def X`) and
/// are handled by consuming the `def` token before the name.
///
/// ## Deliberately narrower than [`reify_syntax::KEYWORDS`]
///
/// This list drives [`ri_declared_name`], which feeds the existence ORACLE
/// ([`known_name_index`]) for `.ri` stdlib sources. Widening it to the full
/// keyword table would make `let foo`, `param foo`, `port foo` and `sub foo`
/// parse as declarations of `foo`, admitting local bindings into the oracle
/// and vouching for names the compiler never provides — turning the
/// fabrication lane into a false-negative machine. The mention side has the
/// opposite polarity (a keyword before `(` is grammar, never a claim), so
/// [`chunk_call_mentions`] filters on the full table, and ONLY there. Do not
/// fold the two together.
const RI_DECL_KEYWORDS: &[&str] = &[
    "fn",
    "unit",
    "type",
    "constraint",
    "purpose",
    "enum",
    "trait",
    "joint",
    "structure",
    "occurrence",
];

/// Name declared by a `.ri` line, if it is a declaration at all.
///
/// `[pub] <keyword> [def] <name>…`, where the name is the leading identifier
/// run of the following token — `joint revolute(a: Axis)` declares `revolute`.
fn ri_declared_name(code: &str) -> Option<&str> {
    let mut toks = code.split_whitespace();
    let mut kw = toks.next()?;
    if kw == "pub" {
        kw = toks.next()?;
    }
    if !RI_DECL_KEYWORDS.contains(&kw) {
        return None;
    }
    if (kw == "structure" || kw == "occurrence") && toks.next()? != "def" {
        return None;
    }
    let ident = leading_ident(toks.next()?);
    if is_identifier_shaped(ident) {
        Some(ident)
    } else {
        None
    }
}

/// Existence oracle for the fabrication direction: every name that the
/// compiler/stdlib sources evidence as real.
///
/// ## Deliberately broader than the omission census
///
/// The census is the PRD-pinned `pdoccover::REGISTRY_CENSUS_PATH` registries; the oracle is every
/// shred of evidence across the compiler and the stdlib. It HAS to be broader:
/// `clamp`, `lerp` and `dot` are legitimately documented builtins declared in
/// `math_signatures.rs`, not in any `*_NAMES` registry, and flagging them as
/// fabrications would make the gate unusable. The trade is one-way and
/// intentional — a false NEGATIVE (a fabricated name colliding with an
/// unrelated literal) is acceptable; a false POSITIVE is not.
///
/// ## Two lanes, by source language
///
/// - **`.rs`** — every identifier-shaped double-quoted literal outside a
///   comment. This strictly SUBSUMES the `*_NAMES` registry entries (each is
///   such a literal in an in-scope file), so there is one code path rather
///   than a union that could drift. It also admits attribute arguments and
///   unrelated literals; that is over-broadness in the acceptable direction.
/// - **`.ri`** — declaration lines, because the language's own grammar has no
///   Rust literal to harvest.
///
/// Comments are excluded in both lanes: a name discussed in a doc-comment
/// ("formerly known as `offset_surface`") is precisely the fabrication case,
/// and letting the discussion vouch for it would disarm the lane for exactly
/// the names people write about.
///
/// Panics on a path whose extension has no [`CommentSyntax`]: the oracle
/// scope admits only `.rs` and `.ri`, so such a path means the scope widened
/// without choosing how its comments are read.
pub(super) fn known_name_index(sources: &[(String, String)]) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for (path, content) in sources {
        let is_ri = path.ends_with(".ri");
        let syntax = CommentSyntax::for_path(path).unwrap_or_else(|| {
            panic!(
                "known_name_index: {path} has no comment syntax; \
                 in_oracle_scope admits only .rs and .ri sources"
            )
        });
        for line in CodeView::new(content, syntax).lines() {
            let code = line.code();
            if is_ri {
                if let Some(name) = ri_declared_name(code) {
                    out.insert(name.to_string());
                }
            } else {
                for tok in quoted_tokens(code) {
                    if is_identifier_shaped(&tok) {
                        out.insert(tok);
                    }
                }
            }
        }
    }
    out
}

/// Call-shaped API mentions in one chunk: `(name, 1-based line)`.
///
/// A mention is an identifier immediately followed by `(` — the shape of a
/// claim that the compiler provides a callable of that name. Backticked tokens
/// with no parens are types, modules, units or constants (`Angle`, `std.math`,
/// `pi`); admitting them would flood the lane with every prose noun. The left
/// delimiter must not be `.` or `@`: `solid.volume()` is member access on a
/// value, and `pipe@region(outer)` (connect.md:52, "The `@` operator creates
/// ad-hoc ports by designating geometric regions"; docs/reify-language-spec.md:1488,
/// §D5) is an ad-hoc port/region designator on a value. Both are the same
/// rule, not a special case for `@`: the lane has no oracle for a selector on
/// a value, whichever delimiter introduces it, only for free-function claims.
///
/// **Format-agnostic by construction** — a byte walk over each line, with no
/// awareness of headings, fence tags, indented fences, table pipes,
/// bold-prefixed lists (`**Modify:** `fillet(...)`, `chamfer(...)``), nested
/// backticks or trailing whitespace. All of those shapes appear in the real
/// corpus and all of them fall out for free, because nothing here parses
/// markdown. That is what makes the chunk-path drift guard satisfiable at all:
/// a structure-aware extractor would go silently blind the first time someone
/// reflowed a table, and a silently-blind fabrication lane reports clean.
/// `chunk_call_mention_floor_guard_against_real_chunks` is what defends the
/// property (the `pdoccover` module header, "Both scanners are deliberately
/// format-agnostic").
///
/// Chunk-side escape: a line carrying a well-formed `pdoccover:allow —
/// <reason>` documents something deliberately ahead of the implementation, and
/// its mentions are dropped. A REASONLESS marker drops nothing here — but do
/// not rely on that alone to keep it reportable, because the five filters
/// below can still drop the only call-shaped token on the marked line.
/// `pdoccover::fabrication_findings` therefore derives its `allow-missing-reason:`
/// verdict from the RAW shapes ([`call_shape_sites`]) rather than from this
/// function's output, so no filter added here can ever narrow that category
/// (PRD design decision 7 — the escape hatch can never become un-reviewable).
///
/// ## The five filters
///
/// The MODULE HEADER is canonical for the filter set, its numbering and its
/// rationale ("Known imprecision — the mention side, not the oracle"). The
/// same five numbers are used here, and only the implementation notes that
/// do not belong in the header are spelled out — keep it that way rather
/// than re-deriving the rationale in both places, which is how the two
/// drifted to different counts once already.
///
/// 1. **`.` left delimiter** and 2. **`@` left delimiter** — one rule with
///    two delimiters, described above.
/// 3. **[`reify_syntax::KEYWORDS`] membership** — the language's FULL keyword
///    table (spec §2.10), not just the declaration keywords [`ri_declared_name`]
///    parses with: `Trait::fn(args)` in prose about static dispatch reads as
///    a call to `fn`, and `auto(free)` reads as a call to `auto`; no keyword
///    is ever a builtin.
/// 4. **file-scoped [`ri_declared_name`]** — collected over EVERY line of
///    `content` in a first pass, so a trait body declaring
///    `fn make_default()` also suppresses the call to it fifteen lines
///    below. Reuses the ORACLE lane's own grammar rather than re-deriving
///    one, so `pub fn`, `purpose` and the two-word `structure def` /
///    `occurrence def` forms are all covered by a function that already has
///    tests. A name the content never declares AT ALL is untouched — `fn
///    area(self) { rect_area(w, h) }` still yields `rect_area` as a claim.
///
///    FILE scope, not CORPUS scope: a name declared in chunk A and called in
///    chunk B is a cross-chunk reference to a documented API, not an
///    example-local definition, so `content` (one chunk) is the unit —
///    corpus scope would let one chunk's throwaway example silently disarm
///    every other chunk's claims about that name.
/// 5. **elided `(...)` argument list** — a fixed five-byte compare: the list
///    must be EXACTLY `(...)`, not `(..)` or `(..., x)`, with no scanning
///    for a matching close paren and no nesting awareness. That fixed shape
///    is exactly why geometry.md:126's `translate(primitive(...), 0, 0,
///    -h/2)` resolves correctly — the outer `(` is followed by
///    `primitive(...` so `translate` survives, the inner one by exactly
///    `(...)` so `primitive` is dropped as the metavariable it is.
///    Deliberately a false NEGATIVE: a real builtin documented only as
///    `fillet(...)` stops being seen, accepted under this lane's stated
///    asymmetry ("take the miss"), and backstopped by
///    `CHUNK_MENTION_ANCHORS` in tests/pdoccover.rs, which goes RED if the
///    corpus ever drifts wholesale to the elided form.
///
/// All five are syntactic, none models context, and every one can only
/// REMOVE an accusation, never add one — the safe direction for this lane
/// (module header, "the existence oracle is deliberately asymmetric").
///
/// **Precision beyond that is deliberately deferred.** What remains needs
/// prose-vs-example-source context that no syntactic rule — line-local or
/// file-scoped — can decide: a grammar metavariable (`predicate(x)` in a
/// grammar production), and a user-defined name CALLED inside example
/// source that the chunk never declares AT ALL (`compute_moi(...)`, unlike
/// the now-handled `make_default`/`scaled` case above). Do not add a
/// context-modelling filter here without updating the floor guard's anchor
/// set. See the module header for the full, dated accounting of what
/// #5647 narrowed.
///
/// Line numbers are 1-based over `str::lines()`, which strips a trailing `\r`,
/// so CRLF chunks behave identically to LF ones.
// G-allow: consumed by the parent pdoccover module's fabrication lane, and by the chunk-path brittle-parse floor guard in tests/pdoccover.rs — a separate crate, so pub is required.
pub fn chunk_call_mentions(content: &str) -> Vec<(String, usize)> {
    // Pass 1: every name this chunk's own example source declares, ANYWHERE
    // in the content — not just on the line currently being scanned in pass
    // 2. Borrowed from `content`, so no allocation per name.
    let declared_names: BTreeSet<&str> = content.lines().filter_map(ri_declared_name).collect();

    let mut out = Vec::new();
    for (idx, line) in content.lines().enumerate() {
        // A well-formed allow marker suppresses the whole line; a reasonless
        // one suppresses nothing here, and is reported by
        // `pdoccover::fabrication_findings` from the RAW sites instead — so none of the
        // filters below can hide a malformed marker.
        if allow_marker_reason(line).is_some() {
            continue;
        }
        let bytes = line.as_bytes();
        for (name, start, end) in call_shape_sites(line) {
            // `.foo(` is member access, `@foo(` is an ad-hoc port/region
            // designator — neither is a builtin call.
            if start > 0 && matches!(bytes[start - 1], b'.' | b'@') {
                continue;
            }
            // A keyword is never a builtin (`Trait::fn(args)`,
            // `auto(free)`), and a name this CHUNK declares anywhere is
            // defined by its own example source, not claimed of the
            // compiler.
            if reify_syntax::lookup_keyword(name).is_some() || declared_names.contains(name) {
                continue;
            }
            // An argument list that is literally `(...)` is a schematic
            // placeholder ("any argument of this shape"), not a concrete
            // call — geometry.md:126's `translate(primitive(...), 0, 0,
            // -h/2)` names `primitive` as a metavariable, not a claim that
            // the compiler provides a function literally named `primitive`.
            // Fixed five-byte compare, no scanning for a matching close
            // paren, no nesting awareness — deliberately a false NEGATIVE on
            // a real builtin documented only as `fillet(...)` (module
            // header, "take the miss").
            if bytes[end..].starts_with(b"(...)") {
                continue;
            }
            out.push((name.to_string(), idx + 1));
        }
    }
    out
}

/// Every `ident(` site on one line: `(name, start, end)` byte offsets into
/// `line`, where `start` is the first byte of the name and `end` the offset of
/// the `(`.
///
/// The raw call SHAPE — the walk-back that finds a name at all, and nothing
/// else. None of the five narrowing filters [`chunk_call_mentions`] layers on
/// top is applied here; only [`is_identifier_shaped`], which decides whether
/// there is a NAME, not whether that name is a claim.
///
/// Shared with the reasonless-marker pre-pass in `pdoccover::fabrication_findings`,
/// which must see this UNNARROWED view. A malformed `pdoccover:allow` marker
/// has to stay reportable even when the only call-shaped token on its line is
/// one the filters drop (`auto(free)`, `pipe@region(x)`,
/// `translate(primitive(...))`, or a name the chunk declares elsewhere) —
/// otherwise widening the filters silently shrinks coverage of a category
/// the gate hard-gates, and PRD design decision 7's guarantee that "the escape
/// hatch can never become un-reviewable" quietly stops holding. One function
/// rather than two walks, so the narrowed and raw views can never disagree
/// about what a call site IS.
///
/// Format-agnostic, like everything else on this path: a byte walk, no
/// markdown awareness.
pub(super) fn call_shape_sites(line: &str) -> Vec<(&str, usize, usize)> {
    let bytes = line.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] != b'(' {
            i += 1;
            continue;
        }
        // Walk back over the identifier immediately preceding the paren.
        let end = i;
        let mut start = end;
        while start > 0 && is_word_byte(bytes[start - 1]) {
            start -= 1;
        }
        i += 1;
        if start == end {
            continue; // `(` not preceded by an identifier
        }
        let name = &line[start..end];
        if !is_identifier_shaped(name) {
            continue;
        }
        out.push((name, start, end));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    // ── step-5: chunk documentation-mention index ───────────────────────

    /// Build the `(path, content)` pair list the chunk matchers consume.
    fn sources(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs
            .iter()
            .map(|(p, c)| (p.to_string(), c.to_string()))
            .collect()
    }

    /// Convenience: is `name` documented by these chunk sources?
    fn documented(name: &str, srcs: &[(String, String)]) -> bool {
        documented_names(&[name.to_string()], srcs).contains(name)
    }

    /// A name counts as documented when it appears in an inline code span, in
    /// bold-prefixed prose (the real `stdlib.md` "**Booleans:** …" shape), in a
    /// heading, or inside a fenced block. PRD §(b) disposition 1 asks only for
    /// a word-boundary match somewhere in the chunk corpus.
    #[test]
    fn documented_names_matches_across_markdown_shapes() {
        let cases: &[(&str, &str)] = &[
            ("inline code span", "See `union(a, b)` for boolean ops."),
            (
                "bold-prefixed prose",
                "**Booleans:** `union(a, b)`, `difference(a, b)`",
            ),
            ("heading", "## The union operation"),
            (
                "fenced block",
                "```reify\nlet s = union(a, b)\n```",
            ),
            ("bare prose", "Use union to combine two solids."),
        ];
        for (label, content) in cases {
            let srcs = sources(&[("chunks/geometry.md", content)]);
            assert!(
                documented("union", &srcs),
                "`union` must be documented by the {label} shape: {content:?}"
            );
        }
    }

    /// Word boundaries on BOTH sides: a name must not be satisfied by a longer
    /// identifier that merely contains it. `union` is a real registry entry and
    /// so are `union_all` and `intersection` — treating `union_all` as
    /// documentation for `union` would silently under-report coverage.
    #[test]
    fn documented_names_requires_word_boundaries_on_both_sides() {
        for imposter in ["disunion", "union_all", "reunion", "unionize", "1union2"] {
            let srcs = sources(&[("chunks/geometry.md", imposter)]);
            assert!(
                !documented("union", &srcs),
                "`{imposter}` must NOT satisfy `union` — word boundary required \
                 on both sides"
            );
        }
    }

    /// Backtick, paren, comma, period, colon, asterisk, pipe and end-of-line
    /// all count as boundaries — the punctuation the chunk corpus actually
    /// uses around API names.
    #[test]
    fn documented_names_punctuation_counts_as_boundary() {
        for content in [
            "`union`",
            "union(a, b)",
            "a, union, b",
            "The op is union.",
            "union: combine",
            "**union**",
            "| union | boolean |",
            "trailing union",
            "union",
        ] {
            let srcs = sources(&[("chunks/geometry.md", content)]);
            assert!(
                documented("union", &srcs),
                "punctuation/EOL must count as a word boundary for: {content:?}"
            );
        }
    }

    /// Matching is case-sensitive — Reify builtin names are snake_case, and a
    /// prose `Union` is not the builtin.
    /// A NON-boundary occurrence that precedes the real one must not stop the
    /// search — the matcher retries from the next byte rather than giving up on
    /// the first hit.
    ///
    /// This is the branch that prevents a real false `undocumented-name:`.
    /// `union`, `union_all`, `intersection` and `intersection_all` are all real
    /// registry entries, so a corpus that documents the longer name FIRST is a
    /// live shape — and a single-`find` matcher would report the shorter name
    /// undocumented even though the very next line documents it.
    #[test]
    fn documented_names_retries_past_a_non_boundary_occurrence() {
        // Prose deliberately avoids a bare `union`, so the ONLY boundary-
        // delimited occurrence is the one on the second line — reached only by
        // retrying past the `union_all` hit on the first.
        let chunk = "\
- `union_all(list)` — n-ary boolean OR.
- `union(a, b)` — combine two solids.
";
        let names = vec!["union".to_string()];
        let got = documented_names(&names, &[("chunks/x.md".into(), chunk.into())]);
        assert!(
            got.contains("union"),
            "`union` IS documented on the second line; a matcher that stops at \
             the first (non-boundary) `union_all` hit would falsely report it \
             undocumented. Got: {got:?}"
        );

        // The reverse order must behave identically, and a name that only ever
        // occurs without boundaries is still undocumented.
        let only_longer = "- `intersection_all(list)` — n-ary boolean AND.\n";
        let got = documented_names(
            &["intersection".to_string()],
            &[("chunks/x.md".into(), only_longer.into())],
        );
        assert!(
            got.is_empty(),
            "`intersection_all` must not vouch for `intersection`; got {got:?}"
        );
    }

    #[test]
    fn documented_names_is_case_sensitive() {
        let srcs = sources(&[("chunks/geometry.md", "Union and Difference are booleans.")]);
        assert!(
            !documented("union", &srcs),
            "`Union` must NOT satisfy `union` — matching is case-sensitive"
        );
    }

    /// A name mentioned in ANY of several chunk sources counts as documented —
    /// the corpus is searched as a whole, not per-file.
    #[test]
    fn documented_names_matches_any_source() {
        let srcs = sources(&[
            ("chunks/syntax.md", "no api names here"),
            ("chunks/types.md", "still nothing"),
            ("chunks/geometry.md", "`extrude(profile, direction, distance)`"),
        ]);
        assert!(
            documented("extrude", &srcs),
            "a mention in ANY chunk source must count as documented"
        );
    }

    /// The returned set contains exactly the documented subset of the input
    /// names — undocumented names are absent, and no name is invented.
    #[test]
    fn documented_names_returns_documented_subset_only() {
        let srcs = sources(&[("chunks/geometry.md", "`union(a, b)` and `extrude(p, d, l)`")]);
        let names = [
            "union".to_string(),
            "extrude".to_string(),
            "offset_solid".to_string(),
            "zone_annulus".to_string(),
        ];
        let got = documented_names(&names, &srcs);
        let want: BTreeSet<String> =
            ["union".to_string(), "extrude".to_string()].into_iter().collect();
        assert_eq!(
            got, want,
            "documented_names must return exactly the documented subset"
        );
    }

    /// An empty corpus documents nothing and does not panic (the fail-safe
    /// posture: a missing chunks dir must not crash the detector).
    #[test]
    fn documented_names_empty_corpus_documents_nothing() {
        let got = documented_names(&["union".to_string()], &[]);
        assert!(
            got.is_empty(),
            "an empty chunk corpus must document nothing; got: {got:?}"
        );
    }

    // -------------------------------------------------------------------
    // known_name_index — the fabrication direction's existence oracle
    //
    // Deliberately ASYMMETRIC with the omission census. The census is the
    // PRD-pinned `builtin_families.rs` registries; the oracle is every shred of
    // evidence that a name is real, across the compiler and the stdlib. It has
    // to be broader, because legitimately-documented names live outside it
    // (`clamp`, `lerp` and `dot` are in `math_signatures.rs`) and flagging
    // those as fabrications would make the gate unusable.
    //
    // The trade is explicit: a false NEGATIVE (a fabricated name that happens
    // to collide with an unrelated string literal) is acceptable; a false
    // POSITIVE is not.
    // -------------------------------------------------------------------

    /// Convenience: `known_name_index` over one `(path, content)` pair.
    fn oracle(path: &str, content: &str) -> BTreeSet<String> {
        known_name_index(&[(path.to_string(), content.to_string())])
    }

    /// A source with no comment syntax is refused, never lexed under a
    /// guessed one.
    #[test]
    #[should_panic(expected = "has no comment syntax")]
    fn oracle_refuses_a_source_with_no_comment_syntax() {
        oracle("crates/reify-compiler/src/notes.md", "\"clamp\"");
    }

    /// (a) A `*_NAMES` registry entry is evidence the name exists.
    #[test]
    fn oracle_accepts_registry_entries() {
        let idx = oracle(
            "crates/reify-compiler/src/units.rs",
            "pub const GEOMETRY_FUNCTION_NAMES: &[&str] = &[\n    \"extrude\",\n];\n",
        );
        assert!(idx.contains("extrude"), "got: {idx:?}");
    }

    /// (b) The dispatch-match shape — `match name { "abs" => … }` — is how a
    /// large part of the stdlib surface is declared, and none of it is in a
    /// `*_NAMES` registry.
    #[test]
    fn oracle_accepts_match_arm_literals() {
        let idx = oracle(
            "crates/reify-stdlib/src/math.rs",
            "fn dispatch(name: &str) -> Option<Sig> {\n    \
             match name {\n        \"abs\" => Some(SIG_ABS),\n        \
             _ => None,\n    }\n}\n",
        );
        assert!(
            idx.contains("abs"),
            "a dispatch-match arm is existence evidence; got: {idx:?}"
        );
    }

    /// (c) A multi-name arm declares every alternative, not just the first.
    #[test]
    fn oracle_accepts_multi_name_match_arms() {
        let idx = oracle(
            "crates/reify-compiler/src/lower.rs",
            "        \"translate\" | \"rotate\" | \"scale\" => lower_affine(name),\n",
        );
        for want in ["translate", "rotate", "scale"] {
            assert!(
                idx.contains(want),
                "every alternative in a multi-name arm is evidence; \
                 {want:?} missing from {idx:?}"
            );
        }
    }

    /// (d) A struct-literal `name:` field is the third common declaration
    /// shape (signature tables built as arrays of structs).
    #[test]
    fn oracle_accepts_struct_literal_name_fields() {
        let idx = oracle(
            "crates/reify-compiler/src/math_signatures.rs",
            "    Builtin { name: \"clamp\", arity: 3 },\n",
        );
        assert!(idx.contains("clamp"), "got: {idx:?}");
    }

    /// (e) `.ri` stdlib sources declare names in the language's own grammar,
    /// where there is no Rust string literal to harvest at all. All ten
    /// keyword forms, with and without the optional `pub`.
    #[test]
    fn oracle_accepts_ri_declaration_forms() {
        let idx = oracle(
            "crates/reify-compiler/stdlib/dynamics.ri",
            "\
pub fn inverse_dynamics_at_snapshot(mechanism: Mechanism) -> List<JointForce> { x }
pub unit newton : Force = 1.0
pub type Stress = Pressure
    constraint von_mises_stress >= 0
pub purpose simulation_ready(subject : Structure) {
enum EulerConvention { XYZ, XZY }
trait AnalysisResult {
joint revolute(a: Axis, b: Axis)
structure def MaterialFrame {
occurrence def STEPOutput : Output {
",
        );
        for want in [
            "inverse_dynamics_at_snapshot",
            "newton",
            "Stress",
            "von_mises_stress",
            "simulation_ready",
            "EulerConvention",
            "AnalysisResult",
            "revolute",
            "MaterialFrame",
            "STEPOutput",
        ] {
            assert!(
                idx.contains(want),
                "`.ri` declaration form for {want:?} was not harvested; \
                 got: {idx:?}"
            );
        }
    }

    /// (f) Only identifier-shaped literals are evidence. A message template, a
    /// phrase, a chunk id or an empty string are not names — admitting them
    /// would let arbitrary prose vouch for a fabricated call.
    #[test]
    fn oracle_rejects_non_identifier_literals() {
        let idx = oracle(
            "crates/reify-compiler/src/entity.rs",
            "fn f() {\n    \
             let a = \"unresolved type: {}\";\n    \
             let b = \"a b\";\n    \
             let c = \"01-geometry\";\n    \
             let d = \"\";\n}\n",
        );
        for reject in ["unresolved type: {}", "a b", "01-geometry", ""] {
            assert!(
                !idx.contains(reject),
                "{reject:?} is not identifier-shaped and must not enter the \
                 oracle; got: {idx:?}"
            );
        }
    }

    /// (g) Comments are not code. A quoted word in a doc-comment or a `//`
    /// tail is prose — and prose that vouched for a name would silently
    /// disarm the fabrication lane for exactly the names people write about.
    #[test]
    fn oracle_rejects_quoted_words_in_comments() {
        let idx = oracle(
            "crates/reify-compiler/src/lower.rs",
            "/// Formerly known as \"offset_surface\" — removed in v0.5.\n\
             // see also \"chamfer_all\"\n\
             fn lower() {}\n",
        );
        assert!(
            !idx.contains("offset_surface"),
            "a doc-comment mention is not existence evidence; got: {idx:?}"
        );
        assert!(
            !idx.contains("chamfer_all"),
            "a line-comment mention is not existence evidence; got: {idx:?}"
        );
    }

    // -------------------------------------------------------------------
    // chunk_call_mentions — what a chunk CLAIMS the compiler provides
    //
    // Format-agnostic by construction: no heading, fence-tag or table
    // awareness anywhere. That is not laziness — it is what makes the
    // extractor survive a chunk reformat, and what makes the step-17 drift
    // guard satisfiable at all. A markdown-structure-aware extractor would go
    // silently blind the first time someone reflowed a table.
    // -------------------------------------------------------------------

    /// Names only, dropping line numbers.
    fn mention_names(content: &str) -> Vec<String> {
        chunk_call_mentions(content)
            .into_iter()
            .map(|(n, _)| n)
            .collect()
    }

    /// The canonical shape: a call in an inline code span.
    #[test]
    fn mentions_inline_code_span_call() {
        let hits = chunk_call_mentions("- `offset_surface(surface, distance)` — offsets.\n");
        assert_eq!(
            hits,
            vec![("offset_surface".to_string(), 1)],
            "an inline code-span call is a documented API claim"
        );
    }

    /// The real `stdlib.md` shape — several calls on one bold-prefixed line.
    /// All of them are claims, and all report that line.
    #[test]
    fn mentions_several_calls_on_one_line() {
        let hits = chunk_call_mentions(
            "intro\n**Modify:** `fillet(edges, r)`, `chamfer(edges, d)`, `shell(solid, t)`\n",
        );
        assert_eq!(
            hits,
            vec![
                ("fillet".to_string(), 2),
                ("chamfer".to_string(), 2),
                ("shell".to_string(), 2),
            ],
            "every call on the line is a separate claim, all at that line"
        );
    }

    /// Fenced blocks are the densest source of claims. Fence tag and
    /// indentation are both irrelevant — the extractor never looks at them.
    #[test]
    fn mentions_calls_inside_fences_of_any_tag_or_indent() {
        let content = "\
```reify
let s = extrude(profile, 10mm)
```

```reify-schematic
node_at(grid, 3)
```

    ```
    indented_fence_call(x)
    ```
";
        let names = mention_names(content);
        for want in ["extrude", "node_at", "indented_fence_call"] {
            assert!(
                names.contains(&want.to_string()),
                "{want:?} missing — fence tag/indent must not affect \
                 extraction; got {names:?}"
            );
        }
    }

    /// Table cells and ATX headings are ordinary text to this scanner.
    #[test]
    fn mentions_calls_in_table_cells_and_headings() {
        let content = "\
## `revolve(profile, axis, angle)`

| Call | Meaning |
|---|---|
| `loft(sections)` | lofted solid |
";
        let names = mention_names(content);
        for want in ["revolve", "loft"] {
            assert!(
                names.contains(&want.to_string()),
                "{want:?} missing from {names:?}"
            );
        }
    }

    /// CRLF chunks behave identically to LF ones — a line-ending difference
    /// must never change what the detector reports.
    #[test]
    fn mentions_are_line_ending_agnostic() {
        let lf = "intro\n- `fillet(edges, r)` — rounds.\n";
        let crlf = "intro\r\n- `fillet(edges, r)` — rounds.\r\n";
        assert_eq!(
            chunk_call_mentions(crlf),
            chunk_call_mentions(lf),
            "CRLF and LF must produce identical mentions"
        );
        assert_eq!(chunk_call_mentions(lf), vec![("fillet".to_string(), 2)]);
    }

    /// A backticked token with NO parens is a type, module, constant or unit —
    /// not a call. Flagging those would flood the lane with noise from every
    /// prose mention of `Angle` or `pi`.
    #[test]
    fn mentions_ignore_backticked_tokens_without_parens() {
        let content = "\
Import `std.math`. An `Angle` may be `Option` or `pi`.
See the section on booleans (union, difference) below.
";
        assert!(
            chunk_call_mentions(content).is_empty(),
            "only call-SHAPED mentions are claims; got {:?}",
            chunk_call_mentions(content)
        );
    }

    /// `.method(` is member access on a value, not a builtin call — the
    /// fabrication lane has no oracle for methods and would false-positive on
    /// every one of them.
    #[test]
    fn mentions_ignore_method_call_form() {
        let hits = chunk_call_mentions("- `solid.volume()` and `p.distance_to(q)`\n");
        assert!(
            hits.is_empty(),
            "a leading `.` marks member access, not a builtin; got {hits:?}"
        );
    }

    /// `@name(` designates an ad-hoc port on a value, exactly as `.name(`
    /// designates a member — the fabrication lane has no oracle for either, so
    /// `@` marks a selector on a value rather than a free-function claim. The
    /// real `connect.md:48-49` shapes (`docs/reify-language-spec.md:1488`,
    /// §D5: `@face(...)`/`@region(...)` are selector forms, not builtin
    /// calls) must yield nothing.
    #[test]
    fn mentions_ignore_ad_hoc_port_designator_form() {
        let content = "\
connect bracket@face(top_surface) -> plate@face(bottom_surface) : Adhesive
connect pipe@region(outer_surface, z = 0mm..50mm) -> clamp@region(inner_surface)
";
        let hits = chunk_call_mentions(content);
        assert!(
            hits.is_empty(),
            "a leading `@` marks an ad-hoc port designator, not a builtin; got {hits:?}"
        );

        // Pin the boundary: a BARE `face(...)` with no `@` is still a claim —
        // spec §D5 tells authors to replace the deprecated `@face("top")`
        // string form with function-call selectors, so the un-prefixed form
        // must stay visible to the lane.
        let bare = chunk_call_mentions("Use `face(top_surface)` to select it.\n");
        assert_eq!(
            bare,
            vec![("face".to_string(), 1)],
            "an un-prefixed call is still a claim; got {bare:?}"
        );

        // A line mixing both forms: the outer call is a real claim, the
        // `@region(...)` designator on its argument is not.
        let mixed = chunk_call_mentions("let x = translate(pipe@region(outer), 1mm)\n");
        assert_eq!(
            mixed,
            vec![("translate".to_string(), 1)],
            "only the real call survives; got {mixed:?}"
        );

        // The BARE, line-initial designator — `docs/reify-language-spec.md:1488`
        // §D5 states the form as `@region(surface, predicate)`, with no value
        // to the left of the `@`. It works only because the walk-back leaves
        // `start == 1` and the `start > 0` guard then admits `bytes[0] == b'@'`
        // to the delimiter test; nothing else would catch a regression that
        // reordered those two conditions, so pin it directly.
        let bare_designator = chunk_call_mentions("@region(surface, predicate)\n");
        assert!(
            bare_designator.is_empty(),
            "a line-initial `@` designator is still a designator — spec §D5's \
             own spelling of the form must not read as a call to `region`; \
             got {bare_designator:?}"
        );
    }

    /// A declaration KEYWORD is never a builtin. `Trait::fn(args)` is the real
    /// `traits.md` shape for explaining static dispatch, and read naively it is
    /// a call to `fn` — which the lane then accused the compiler of not
    /// providing.
    #[test]
    fn mentions_ignore_declaration_keywords_as_names() {
        let content = "\
**Static dispatch** — `Trait::fn(args)`: calls a trait-static function.
A `type(x)` or `unit(y)` in prose is grammar, not a call.
";
        assert!(
            chunk_call_mentions(content).is_empty(),
            "no RI_DECL_KEYWORDS member is a builtin name; got {:?}",
            chunk_call_mentions(content)
        );
    }

    /// Non-function call-shaped syntax that reads like a call but is grammar,
    /// not an API claim. `auto(free)` is the real `parameters.md:13` shape (a
    /// value literal/keyword, spec §2.10); `some(...)` is a language-level
    /// `Option` constructor intercepted before general function resolution
    /// (crates/reify-compiler/src/expr.rs:2222-2223, "some() is a
    /// language-level constructor, not a user-defined function" — `none` gets
    /// the same treatment at :1522-1523). Neither is ever a builtin the
    /// compiler could fail to provide.
    #[test]
    fn mentions_ignore_grammar_value_literal_forms() {
        let auto_line =
            "param wall_thickness : Length = auto(free)      // Free exploration mode\n";
        assert!(
            chunk_call_mentions(auto_line).is_empty(),
            "`auto(...)` is a value literal, not a builtin call; got {:?}",
            chunk_call_mentions(auto_line)
        );

        let some_line = "let c : Option<CoatingSpec> = some(spec)\n";
        assert!(
            chunk_call_mentions(some_line).is_empty(),
            "`some(...)` is a language-level Option constructor, not a \
             builtin call; got {:?}",
            chunk_call_mentions(some_line)
        );
    }

    /// The carve-out that stops the keyword filter rotting into a
    /// false-negative machine. docs/reify-language-spec.md §2.10 explicitly
    /// lists these as "Not keywords (standard library functions)" — every one
    /// must still be extracted as a claim when written call-shaped, and none
    /// may be a [`reify_syntax::KEYWORDS`] row. The spec's "Removed keywords"
    /// (`derived`, `require`, `dimension`) are likewise absent — they are not
    /// part of v0.1 at all, so admitting them as keywords would silently
    /// disarm a chunk that (incorrectly) still calls them.
    #[test]
    fn keyword_filter_excludes_the_spec_carve_outs() {
        for name in [
            "determined",
            "constrained",
            "undetermined",
            "partially_determined",
            "point3",
            "vec3",
            "point2",
            "vec2",
            "project",
            "geo_equiv",
        ] {
            assert!(
                reify_syntax::lookup_keyword(name).is_none(),
                "{name:?} is a spec §2.10 standard-library function, not a \
                 keyword — it must not be a reify_syntax::KEYWORDS row"
            );
            let hits = chunk_call_mentions(&format!("`{name}(x)`\n"));
            assert_eq!(
                hits,
                vec![(name.to_string(), 1)],
                "{name:?} must still be extracted as a claim when call-shaped; \
                 got {hits:?}"
            );
        }

        for removed in ["derived", "require", "dimension"] {
            assert!(
                reify_syntax::lookup_keyword(removed).is_none(),
                "{removed:?} is a REMOVED keyword (spec §2.10, not part of \
                 v0.1) — it must not be a reify_syntax::KEYWORDS row"
            );
        }
    }

    /// Every [`RI_DECL_KEYWORDS`] word is a [`reify_syntax::KEYWORDS`] row,
    /// so the mention-side keyword filter can never regress the declaration-
    /// keyword filter a63c892eea already shipped.
    #[test]
    fn every_ri_decl_keyword_is_a_keyword_table_row() {
        for kw in RI_DECL_KEYWORDS {
            assert!(
                reify_syntax::lookup_keyword(kw).is_some(),
                "{kw:?} is in RI_DECL_KEYWORDS but is not a \
                 reify_syntax::KEYWORDS row — the mention filter must never \
                 lose a keyword the narrower filter already had"
            );
        }
    }

    /// A `.ri` declaration line DEFINES a name; it does not claim the compiler
    /// provides one. Example source in a chunk is full of them, and every one
    /// was an accusation against a name the example itself introduced.
    ///
    /// Scoped to the DECLARED name only: a real call inside the declaration's
    /// body is still a claim.
    #[test]
    fn mentions_ignore_the_name_a_declaration_line_introduces() {
        for (label, line) in [
            ("plain fn", "    fn lateral_area(self) -> Scalar<Area>"),
            ("pub fn", "pub fn loss_factor(self) -> Real"),
            (
                "purpose",
                "purpose manufacturing_ready(subject : Structure) {",
            ),
            ("structure def", "structure def bracket(w : Length) {"),
        ] {
            let hits = chunk_call_mentions(&format!("{line}\n"));
            assert!(
                hits.is_empty(),
                "[{label}] a declaration site introduces the name, it does not \
                 claim it exists; got {hits:?}"
            );
        }

        // Only the DECLARED name is dropped — the body's call still counts.
        let hits = chunk_call_mentions("fn area(self) -> Real { rect_area(w, h) }\n");
        assert_eq!(
            hits,
            vec![("rect_area".to_string(), 1)],
            "the declared name goes, the call in its body stays"
        );
    }

    /// The declaration filter is FILE-scoped — a name declared ANYWHERE in
    /// this chunk's own content is example-local, wherever in the chunk it is
    /// later called.
    ///
    /// This is the real `traits.md:77-96` shape: `make_default` and `scaled`
    /// are declared in the example trait body (:78-79) and then CALLED a few
    /// lines further down to demonstrate static dispatch (:94-95). A
    /// declaration-SITE-scoped filter lets both survive on the call, which
    /// was exactly two of #5647's 7 live fabrication findings.
    #[test]
    fn mentions_ignore_a_name_declared_anywhere_in_the_chunk() {
        let content = "\
trait Defaultable {
    fn make_default() -> Length { 10mm }
    fn scaled(factor : Real) -> Length { 10mm * factor }
}

**Instance dispatch** — `obj.(Trait::fn)(args)`: resolves to the conformer's associated function (trait default or per-conformer override).

let wetted = pin.(Cylindrical::lateral_area)()

**Static dispatch** — `Trait::fn(args)`: calls a trait-static function directly; no receiver or conformance relationship required.

let gap : Length = Defaultable::make_default()
let wide : Length = Defaultable::scaled(3.0)
";
        assert!(
            chunk_call_mentions(content).is_empty(),
            "make_default and scaled are declared by this chunk's own \
             example source (lines 2-3); calling them later in the SAME \
             chunk is not a claim that the compiler provides them; got {:?}",
            chunk_call_mentions(content)
        );

        // Negative 1: a name only ever CALLED, never declared, in this
        // content is still a claim.
        let called_only = chunk_call_mentions("let s = extrude(profile, 10mm)\n");
        assert_eq!(
            called_only,
            vec![("extrude".to_string(), 1)],
            "a name this content never declares is still a claim; got {called_only:?}"
        );

        // Negative 2: the filter is per-`content` — a declaration in one
        // chunk must not suppress a call in another. Corpus scope would let
        // one chunk's throwaway example silently disarm every other chunk's
        // claims about that name, an unbounded false-negative amplifier.
        let declaring_chunk = "fn make_default() -> Length { 10mm }\n";
        let other_chunk = "let gap : Length = Defaultable::make_default()\n";
        let _ = chunk_call_mentions(declaring_chunk);
        let other_hits = chunk_call_mentions(other_chunk);
        assert_eq!(
            other_hits,
            vec![("make_default".to_string(), 1)],
            "a declaration in one chunk must not suppress a call in a \
             DIFFERENT chunk; got {other_hits:?}"
        );
    }

    /// An argument list that is literally `(...)` is a schematic placeholder
    /// standing for "any argument of this shape", not a concrete call — the
    /// real `geometry.md:126` shape `translate(primitive(...), 0, 0, -h/2)`
    /// names `primitive` as a metavariable for "any primitive constructor",
    /// not an accusation that the compiler provides a function literally
    /// named `primitive`.
    ///
    /// This is a deliberate false NEGATIVE: a real builtin documented only as
    /// `fillet(...)` would stop being seen. Accepted under the module's
    /// stated asymmetry ("take the miss" — module header, "the existence
    /// oracle is deliberately asymmetric"), and backstopped by
    /// `CHUNK_MENTION_ANCHORS` in tests/pdoccover.rs, which goes RED if the
    /// corpus ever drifts wholesale to the elided form.
    #[test]
    fn mentions_ignore_elided_argument_list() {
        let hits = chunk_call_mentions(
            "When in doubt, prefer the `_centered` variant over a manual \
             `translate(primitive(...), 0, 0, -h/2)`\n",
        );
        assert_eq!(
            hits,
            vec![("translate".to_string(), 1)],
            "the outer call is a real claim; the inner `primitive(...)` is a \
             metavariable, not a claim; got {hits:?}"
        );

        // Pin the boundary tightly — only an argument list that is EXACTLY
        // `...` elides. This is the narrowest and lowest-confidence of the
        // four rules and must not creep.
        for (label, line) in [
            ("empty argument list", "f()\n"),
            ("... plus a real arg", "f(..., x)\n"),
            ("single dot", "f(.)\n"),
            ("double dot", "f(..)\n"),
            // U+2026 HORIZONTAL ELLIPSIS: the real corpus uses only ASCII
            // `...`, so the rule stays keyed to that one byte sequence
            // rather than guessing at Unicode look-alikes.
            ("unicode ellipsis", "f(…)\n"),
        ] {
            let hits = chunk_call_mentions(line);
            assert_eq!(
                hits,
                vec![("f".to_string(), 1)],
                "[{label}] must still be a claim; got {hits:?}"
            );
        }
    }

    /// The chunk-side escape hatch: a line carrying a well-formed
    /// `pdoccover:allow — <reason>` documents something deliberately ahead of
    /// the implementation, and its claims are suppressed.
    #[test]
    fn mentions_suppressed_by_well_formed_allow_marker() {
        let content = "\
- `planned_op(x)` <!-- pdoccover:allow — planned, see #5434 -->
- `real_op(x)`
";
        assert_eq!(
            mention_names(content),
            vec!["real_op".to_string()],
            "the allow-marked line is suppressed, the next line is not"
        );
    }

    /// …but ONLY when the marker carries a reason. A reasonless marker must
    /// leave the mention visible, so the caller can report the malformed
    /// marker instead of silently honouring it (PRD design decision 7).
    #[test]
    fn mentions_not_suppressed_by_reasonless_allow_marker() {
        let content = "- `planned_op(x)` <!-- pdoccover:allow -->\n";
        assert_eq!(
            mention_names(content),
            vec!["planned_op".to_string()],
            "a reasonless marker suppresses nothing — it is itself the defect"
        );
    }

    /// The mention-side keyword filter drops every [`reify_syntax::KEYWORDS`]
    /// word: each row written call-shaped yields no claim, while a non-keyword
    /// written the same way (`extrude`) is still extracted.
    #[test]
    fn mention_filter_drops_every_keyword_table_word() {
        for k in reify_syntax::KEYWORDS {
            let hits = chunk_call_mentions(&format!("`{}(x)`\n", k.word));
            assert!(
                hits.is_empty(),
                "{:?} is a reify_syntax::KEYWORDS row, so a call-shaped mention of \
                 it is not a builtin claim; got {hits:?}",
                k.word
            );
        }
        assert_eq!(
            chunk_call_mentions("`extrude(x)`\n"),
            vec![("extrude".to_string(), 1)],
            "a non-keyword written call-shaped must still be extracted as a claim"
        );
    }
}
