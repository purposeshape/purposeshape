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
}
