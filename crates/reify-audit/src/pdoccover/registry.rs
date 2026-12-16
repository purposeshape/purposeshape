#[cfg(test)]
mod tests {
    use super::*;

    /// Names of the registries `extract_registries` found, in discovery order.
    fn const_names(regs: &[Registry]) -> Vec<&str> {
        regs.iter().map(|r| r.const_name.as_str()).collect()
    }

    /// `(name, line)` pairs of every entry in `reg`.
    fn entry_pairs(reg: &Registry) -> Vec<(&str, usize)> {
        reg.entries
            .iter()
            .map(|e| (e.name.as_str(), e.line))
            .collect()
    }

    /// Just the names of every entry in `reg`.
    fn entry_names(reg: &Registry) -> Vec<&str> {
        reg.entries.iter().map(|e| e.name.as_str()).collect()
    }

    // ── step-1 (a): single-line registry form ────────────────────────────

    /// The one-liner shape `pub const X_NAMES: &[&str] = &["nominal"];` (the
    /// real `TOLERANCING_MARKER_NAMES`) yields one registry with one entry,
    /// whose line is the declaration line.
    #[test]
    fn extract_registries_single_line_form() {
        let src = r#"
/// Tolerancing markers.
pub const TOLERANCING_MARKER_NAMES: &[&str] = &["nominal"];
"#;
        let regs = extract_registries(src);
        assert_eq!(
            const_names(&regs),
            vec!["TOLERANCING_MARKER_NAMES"],
            "single-line registry must be discovered; got: {regs:?}"
        );
        assert_eq!(
            entry_pairs(&regs[0]),
            vec![("nominal", 3)],
            "single-line registry must yield its one entry at the declaration \
             line; got: {:?}",
            regs[0].entries
        );
    }

    // ── step-1 (b): multi-line block form ────────────────────────────────

    /// The block shape (the real `GEOMETRY_FUNCTION_NAMES`) — one name per
    /// line, trailing comma — yields every name with correct 1-based lines.
    #[test]
    fn extract_registries_multi_line_block_form() {
        let src = r#"pub const GEOMETRY_FUNCTION_NAMES: &[&str] = &[
    "box",
    "cylinder",
    "sphere",
];
"#;
        let regs = extract_registries(src);
        assert_eq!(
            const_names(&regs),
            vec!["GEOMETRY_FUNCTION_NAMES"],
            "block-form registry must be discovered; got: {regs:?}"
        );
        assert_eq!(
            entry_pairs(&regs[0]),
            vec![("box", 2), ("cylinder", 3), ("sphere", 4)],
            "block-form entries must carry correct 1-based line numbers; got: {:?}",
            regs[0].entries
        );
    }

    // ── step-1 (c): line-broken header form ──────────────────────────────

    /// The real `GEOMETRY_KINEMATIC_QUERY_NAMES` shape puts `=` at the end of
    /// the declaration line and `&[` on the NEXT line. It must be parsed, not
    /// skipped — skipping it would silently drop a whole registry from the
    /// census, exactly the brittle-parse failure the step-3 guard defends.
    #[test]
    fn extract_registries_line_broken_header_form() {
        let src = r#"pub const GEOMETRY_KINEMATIC_QUERY_NAMES: &[&str] =
    &["interferes", "interferes_with", "min_clearance"];
"#;
        let regs = extract_registries(src);
        assert_eq!(
            const_names(&regs),
            vec!["GEOMETRY_KINEMATIC_QUERY_NAMES"],
            "line-broken header form must be discovered, not skipped; got: {regs:?}"
        );
        assert_eq!(
            entry_names(&regs[0]),
            vec!["interferes", "interferes_with", "min_clearance"],
            "line-broken header form must yield all three names; got: {:?}",
            regs[0].entries
        );
    }

    // ── step-1 (d): visibility prefixes ──────────────────────────────────

    /// `pub(crate) const` and bare `const` are accepted alongside `pub const`.
    #[test]
    fn extract_registries_accepts_visibility_prefixes() {
        let src = r#"pub(crate) const ALPHA_NAMES: &[&str] = &["a"];
const BETA_NAMES: &[&str] = &["b"];
pub const GAMMA_NAMES: &[&str] = &["c"];
"#;
        let regs = extract_registries(src);
        assert_eq!(
            const_names(&regs),
            vec!["ALPHA_NAMES", "BETA_NAMES", "GAMMA_NAMES"],
            "pub(crate)/bare/pub const prefixes must all be accepted; got: {regs:?}"
        );
    }

    // ── step-1 (e): non-`_NAMES` consts ignored ──────────────────────────

    /// A const whose identifier does not end in `_NAMES` is not a builtin-name
    /// registry and must be ignored — including tuple-slice consts like the
    /// real `SI_PREFIXES`, whose quoted tokens are not builtin names.
    #[test]
    fn extract_registries_ignores_non_names_consts() {
        let src = r#"pub const SI_PREFIXES: &[(&str, f64)] = &[("kilo", 1e3), ("milli", 1e-3)];
pub const GEOMETRY_FUNCTION_NAMES: &[&str] = &["box"];
pub const SOME_OTHER: &[&str] = &["not_a_registry"];
"#;
        let regs = extract_registries(src);
        assert_eq!(
            const_names(&regs),
            vec!["GEOMETRY_FUNCTION_NAMES"],
            "only `*_NAMES` string-slice consts are registries; got: {regs:?}"
        );
    }

    /// Three spellings that mean exactly what `pub const X_NAMES: &[&str]`
    /// means. Rejecting them would drop the whole registry out of the census
    /// with no signal — the false-clean mode the guards exist to prevent.
    #[test]
    fn extract_registries_accepts_static_lifetime_and_array_type_forms() {
        let src = r#"pub static ALPHA_NAMES: &[&str] = &["a_op"];
pub const BETA_NAMES: &'static [&'static str] = &["b_op"];
pub const GAMMA_NAMES: &[&str; 1] = &["c_op"];
static DELTA_NAMES: &'static [&'static str; 1] = &["d_op"];
"#;
        let regs = extract_registries(src);
        assert_eq!(
            const_names(&regs),
            vec![
                "ALPHA_NAMES",
                "BETA_NAMES",
                "GAMMA_NAMES",
                "DELTA_NAMES"
            ],
            "`static`, explicit `'static` lifetimes and `&[&str; N]` are all \
             the same kind of registry; got: {regs:?}"
        );
        for reg in &regs {
            assert_eq!(
                entry_names(reg).len(),
                1,
                "{} parsed to the wrong entry list: {reg:?}",
                reg.const_name
            );
        }
        // The tuple-slice exclusion must survive the widening.
        assert!(
            extract_registries("pub const SI_PREFIX_NAMES: &'static [(&str, f64)] = &[(\"k\", 1e3)];\n")
                .is_empty(),
            "a tuple slice is still not a name registry, lifetime or not"
        );
    }

    /// The completeness oracle sees `*_NAMES` declarations the grammar does not
    /// model, so the caller can name them instead of letting them leave the
    /// census silently.
    #[test]
    fn declared_registry_idents_sees_what_the_grammar_skips() {
        let src = r#"pub const GEOMETRY_FUNCTION_NAMES: &[&str] = &["box"];
pub const SI_PREFIX_NAMES: &[(&str, f64)] = &[("kilo", 1e3)];
pub const ALIAS_NAMES: &[&str] = GEOMETRY_FUNCTION_NAMES;
"#;
        assert_eq!(
            declared_registry_idents(src),
            vec![
                "ALIAS_NAMES".to_string(),
                "GEOMETRY_FUNCTION_NAMES".to_string(),
                "SI_PREFIX_NAMES".to_string()
            ],
            "all three declarations must be seen, sorted — the discovered one \
             too, so the caller can prove the scan is not vacuous"
        );
        // The subtraction the floor guard performs.
        let discovered: Vec<String> = extract_registries(src)
            .into_iter()
            .map(|r| r.const_name)
            .collect();
        let undiscovered: Vec<String> = declared_registry_idents(src)
            .into_iter()
            .filter(|d| !discovered.contains(d))
            .collect();
        assert_eq!(
            undiscovered,
            vec!["ALIAS_NAMES".to_string(), "SI_PREFIX_NAMES".to_string()],
            "the tuple slice and the alias are the two the grammar does not \
             model; the real registry must not be flagged"
        );
    }

    /// Fixtures, prose and paths are not registry declarations.
    #[test]
    fn declared_registry_idents_ignores_test_scope_comments_and_paths() {
        let src = r#"pub const GEOMETRY_FUNCTION_NAMES: &[&str] = &["box"];

// A comment about MISSING_NAMES: not code.
fn f() {
    let x = units::GEOMETRY_FUNCTION_NAMES::LEN;
    let names = vec![OTHER_NAMES];
    let _ = (x, names);
}

#[cfg(test)]
mod tests {
    const FIXTURE_NAMES: &[(&str, u8)] = &[("a", 1)];
}
"#;
        assert_eq!(
            declared_registry_idents(src),
            vec!["GEOMETRY_FUNCTION_NAMES".to_string()],
            "only the real declaration counts: a comment, a path segment, a \
             bare reference and a `#[cfg(test)]` fixture are none of them \
             registry declarations"
        );
    }

    // ── step-1 (f): comment lines inside the block ───────────────────────

    /// `//` and `///` comment lines inside a registry block contribute no
    /// entry — including a comment that itself contains a quoted token, which
    /// must never be mistaken for a registry name.
    #[test]
    fn extract_registries_skips_comment_lines_in_block() {
        let src = r#"pub const GEOMETRY_QUERY_HELPER_NAMES: &[&str] = &[
    // Task 2320: the original trio (see "watertight" discussion).
    "is_watertight",
    /// doc-comment mentioning "is_phantom"
    "is_manifold",
];
"#;
        let regs = extract_registries(src);
        assert_eq!(
            entry_names(&regs[0]),
            vec!["is_watertight", "is_manifold"],
            "comment lines (and quoted tokens inside them) must contribute no \
             entries; got: {:?}",
            regs[0].entries
        );
    }

    // ── step-1 (g): pdoccover:allow marker on an entry line ──────────────

    /// An entry line carrying `// pdoccover:allow — <reason>` records the
    /// trimmed reason body in `allow`, and the marker text itself is never
    /// mistaken for an entry.
    #[test]
    fn extract_registries_records_allow_reason() {
        let src = r#"pub const GEOMETRY_FUNCTION_NAMES: &[&str] = &[
    "box",
    "lower_shim", // pdoccover:allow — geometry-only internal
];
"#;
        let regs = extract_registries(src);
        let entries = &regs[0].entries;
        assert_eq!(
            entries.len(),
            2,
            "allow-marked line yields exactly one entry (the name), not the \
             marker text; got: {entries:?}"
        );
        assert_eq!(entries[0].name, "box");
        assert_eq!(
            entries[0].allow, None,
            "unmarked entry must carry allow=None; got: {:?}",
            entries[0]
        );
        assert_eq!(entries[1].name, "lower_shim");
        assert_eq!(
            entries[1].allow.as_deref(),
            Some("geometry-only internal"),
            "allow-marked entry must carry the trimmed reason body; got: {:?}",
            entries[1]
        );
        assert!(
            !entries[1].allow_missing_reason,
            "a marker WITH a reason must not set allow_missing_reason; got: {:?}",
            entries[1]
        );
    }

    // ── step-1 (h): two names on one line ────────────────────────────────

    /// Two names on one line are both extracted, sharing that line number
    /// (the real `DYNAMICS_CONSTRUCTOR_NAMES` shape).
    #[test]
    fn extract_registries_two_names_one_line() {
        let src =
            r#"pub const DYNAMICS_CONSTRUCTOR_NAMES: &[&str] = &["mass_properties", "point_mass"];
"#;
        let regs = extract_registries(src);
        assert_eq!(
            entry_pairs(&regs[0]),
            vec![("mass_properties", 1), ("point_mass", 1)],
            "both names on one line must be extracted with that shared line \
             number; got: {:?}",
            regs[0].entries
        );
    }

    // ── step-2: allow_marker_reason grammar ──────────────────────────────

    /// The reason separator accepts an em dash, an ASCII hyphen or a colon —
    /// and a bare space also works. The body is returned trimmed.
    ///
    /// Three separators rather than only the PRD's literal em dash: a gate
    /// that fails on an invisible typographic difference would be a trap. The
    /// marker token plus a non-blank reason carry the normative weight.
    #[test]
    fn allow_marker_reason_accepts_three_separators() {
        for line in [
            r#"    "x", // pdoccover:allow — internal lowering shim"#,
            r#"    "x", // pdoccover:allow - internal lowering shim"#,
            r#"    "x", // pdoccover:allow: internal lowering shim"#,
            r#"    "x", // pdoccover:allow   internal lowering shim  "#,
        ] {
            assert_eq!(
                allow_marker_reason(line),
                Some("internal lowering shim"),
                "marker reason must be extracted and trimmed for line: {line:?}"
            );
        }
    }

    /// A reasonless marker (bare, or a separator with a blank body) yields
    /// `None` — which is what makes `allow-missing-reason` fall out naturally.
    ///
    /// The blank-body rejection is `scan_util::allow_marker_body`'s own
    /// contract, and the G-allow grammar (`source_shape::g_allow_body`)
    /// deliberately does NOT share it: `source_shape`'s
    /// `g_allow_grammar_deliberately_diverges_from_shared_marker_body`
    /// measures `// G-allow: -` keeping its body there and losing it here.
    #[test]
    fn allow_marker_reason_none_for_blank_body() {
        for line in [
            r#"    "x", // pdoccover:allow"#,
            r#"    "x", // pdoccover:allow —"#,
            r#"    "x", // pdoccover:allow:   "#,
        ] {
            assert_eq!(
                allow_marker_reason(line),
                None,
                "a reasonless marker must yield None for line: {line:?}"
            );
        }
    }

    /// A trailing comment terminator is not reason text.
    ///
    /// The chunk-side marker naturally lives in an HTML comment, and `-->`
    /// begins with the ASCII-hyphen separator: read naively,
    /// `<!-- pdoccover:allow -->` is a well-formed marker whose reason is
    /// `->`, and it would silently suppress a real claim. `*/` is the same
    /// hazard on the Rust side.
    #[test]
    fn allow_marker_reason_ignores_comment_terminators() {
        for line in [
            "- `planned_op(x)` <!-- pdoccover:allow -->",
            "- `planned_op(x)` <!-- pdoccover:allow — -->",
            r#"    "x", /* pdoccover:allow */"#,
        ] {
            assert_eq!(
                allow_marker_reason(line),
                None,
                "a comment terminator is not a reason body: {line:?}"
            );
        }
        assert_eq!(
            allow_marker_reason("- `planned_op(x)` <!-- pdoccover:allow — planned, see #5434 -->"),
            Some("planned, see #5434"),
            "a real reason inside an HTML comment survives, terminator stripped"
        );
    }

    /// The legacy UNPREFIXED `doccover:allow` (earlier PRD drafts, renamed
    /// 2026-07-25 for uniformity with `ptodo:allow`) is NOT honoured — only
    /// the prefixed token is consumed.
    #[test]
    fn allow_marker_reason_rejects_legacy_unprefixed_token() {
        assert_eq!(
            allow_marker_reason(r#"    "x", // doccover:allow — legacy form"#),
            None,
            "the legacy unprefixed `doccover:allow` must confer nothing"
        );
    }

    /// A line with no marker at all yields `None`.
    #[test]
    fn allow_marker_reason_none_without_marker() {
        assert_eq!(allow_marker_reason(r#"    "box","#), None);
    }

    // ── step-4: hardening against the real census-source shapes ─────────

    /// A `#[…]` attribute line inside a registry body contributes NO entry and
    /// does not desynchronise bracket depth — its `[`/`]` are not the
    /// registry's, and its string arguments are not builtin names.
    #[test]
    fn extract_registries_ignores_attribute_lines() {
        let src = r#"pub const GEOMETRY_FUNCTION_NAMES: &[&str] = &[
    "box",
    #[cfg(feature = "experimental")]
    "cylinder",
];
pub const AFTER_NAMES: &[&str] = &["sphere"];
"#;
        let regs = extract_registries(src);
        assert_eq!(
            const_names(&regs),
            vec!["GEOMETRY_FUNCTION_NAMES", "AFTER_NAMES"],
            "an attribute's brackets must not desynchronise the body scan, so \
             the FOLLOWING registry is still discovered; got: {regs:?}"
        );
        assert_eq!(
            entry_names(&regs[0]),
            vec!["box", "cylinder"],
            "the attribute's own string argument (\"experimental\") must not \
             enter the census; got: {:?}",
            regs[0].entries
        );
    }

    /// A `/* … */` block comment inside a registry body contributes no entry,
    /// including when it spans multiple lines and contains a quoted token.
    #[test]
    fn extract_registries_skips_block_comments() {
        let src = r#"pub const GEOMETRY_FUNCTION_NAMES: &[&str] = &[
    "box",
    /* temporarily withdrawn:
       "phantom_op",
       "other_phantom", */
    "sphere",
    "cone", /* trailing "inline_phantom" */
];
"#;
        let regs = extract_registries(src);
        assert_eq!(
            entry_names(&regs[0]),
            vec!["box", "sphere", "cone"],
            "quoted tokens inside block comments must contribute no entries; \
             got: {:?}",
            regs[0].entries
        );
    }

    /// A trailing `//` comment containing a quoted token contributes no entry —
    /// the comment strip is quote-aware, so only real code is scanned.
    #[test]
    fn extract_registries_skips_quoted_token_in_trailing_comment() {
        let src = r#"pub const GEOMETRY_FUNCTION_NAMES: &[&str] = &[
    "box", // renamed from "cube" in #1234
];
"#;
        let regs = extract_registries(src);
        assert_eq!(
            entry_names(&regs[0]),
            vec!["box"],
            "a quoted token in a trailing comment must contribute no entry; \
             got: {:?}",
            regs[0].entries
        );
    }

    /// A `//` sequence INSIDE a string literal does not start a comment — the
    /// rest of the line is still code.
    #[test]
    fn extract_registries_slashes_inside_string_are_not_a_comment() {
        let src = r#"pub const PATH_NAMES: &[&str] = &["a//b", "real_name"];
"#;
        let regs = extract_registries(src);
        assert_eq!(
            entry_names(&regs[0]),
            vec!["a//b", "real_name"],
            "a `//` inside a string literal must not truncate the line; got: {:?}",
            regs[0].entries
        );
    }

    /// A doc-comment line between the header and the opening `&[` does not
    /// prevent discovery (the bounded header lookahead skips it).
    #[test]
    fn extract_registries_doc_comment_between_header_and_bracket() {
        let src = r#"pub const GEOMETRY_KINEMATIC_QUERY_NAMES: &[&str] =
    // interference + clearance helpers
    &["interferes", "min_clearance"];
"#;
        let regs = extract_registries(src);
        assert_eq!(
            const_names(&regs),
            vec!["GEOMETRY_KINEMATIC_QUERY_NAMES"],
            "a comment between the header and `&[` must not prevent discovery; \
             got: {regs:?}"
        );
        assert_eq!(
            entry_names(&regs[0]),
            vec!["interferes", "min_clearance"],
            "entries must still be extracted; got: {:?}",
            regs[0].entries
        );
    }

    /// The header lookahead is BOUNDED, and this pins the boundary explicitly
    /// so the limit is a documented behaviour rather than an accident.
    ///
    /// A registry whose opening `[` lands more than `HEADER_LOOKAHEAD` lines
    /// below its header is silently dropped. That is acceptable only because it
    /// is bounded and known: an unbounded forward scan would let a malformed
    /// declaration swallow the rest of the file, which is the worse failure. If
    /// a real registry ever adopts this shape, the registry-path floor guard in
    /// `tests/pdoccover.rs` fails RED (the registry goes missing from the
    /// PRD-named set) — widen the window there, do not relax the guard.
    #[test]
    fn extract_registries_header_lookahead_is_bounded() {
        // Within the window: 3 interposed lines, bracket on the 4th.
        let near = "pub const GEOMETRY_FUNCTION_NAMES: &[&str] =\n\
             \x20   // one\n\
             \x20   // two\n\
             \x20   &[\"box\"];\n";
        assert_eq!(
            const_names(&extract_registries(near)),
            vec!["GEOMETRY_FUNCTION_NAMES"],
            "a bracket inside the lookahead window must still be found"
        );

        // Beyond the window: 5 interposed lines. Dropped, by design.
        let far = "pub const GEOMETRY_FUNCTION_NAMES: &[&str] =\n\
             \x20   // one\n\
             \x20   // two\n\
             \x20   // three\n\
             \x20   // four\n\
             \x20   // five\n\
             \x20   &[\"box\"];\n";
        assert!(
            extract_registries(far).is_empty(),
            "a bracket beyond HEADER_LOOKAHEAD is silently dropped — pinned \
             here as a known, bounded limit rather than left to be discovered \
             by a future silent-false-clean census"
        );
    }

    /// A `*_NAMES` const with NO bracketed literal — the alias form
    /// `pub const A_NAMES: &[&str] = B_NAMES;` — must yield no registry, and
    /// must not consume the declaration that follows it.
    ///
    /// The lookahead's failure mode here is not a missing finding but a
    /// MIS-ATTRIBUTED one: latching onto the next declaration's `&[` harvests
    /// that registry's entries under the alias's name and line, and then
    /// `i = j + 1` skips the real declaration entirely — a name leaving the
    /// census silently, which no floor guard can catch (assertion (ii) there
    /// only rejects EMPTY registries, and the mis-bound one is non-empty).
    /// The census source has no alias-form const today; this pins the behaviour before
    /// one arrives.
    #[test]
    fn extract_registries_alias_form_yields_nothing_and_consumes_nothing() {
        let src = "\
pub const ALIAS_NAMES: &[&str] = OTHER_NAMES;
pub const REAL_NAMES: &[&str] = &[
    \"real_one\",
    \"real_two\",
];
";
        let regs = extract_registries(src);
        assert_eq!(
            const_names(&regs),
            vec!["REAL_NAMES"],
            "the alias must contribute no registry AND must not swallow the \
             next declaration; got: {regs:?}"
        );
        assert_eq!(
            entry_pairs(&regs[0]),
            vec![("real_one", 3), ("real_two", 4)],
            "the following registry keeps its own name, entries and \
             provenance lines; got: {:?}",
            regs[0].entries
        );

        // Same shape with the alias LAST — nothing to latch onto, still no
        // registry, and the real one ahead of it is unaffected.
        let trailing = "\
pub const REAL_NAMES: &[&str] = &[\"real_one\"];
pub const ALIAS_NAMES: &[&str] = OTHER_NAMES;
";
        assert_eq!(
            const_names(&extract_registries(trailing)),
            vec!["REAL_NAMES"],
            "a trailing alias declares no names of its own"
        );
    }

    /// A registry declared inside a `#[cfg(test)]` module is a TEST FIXTURE and
    /// must NOT enter the census.
    ///
    /// The census source's inline test module once declared two such consts
    /// ("local fixtures for name families that have no pub single-source
    /// slice"). Reporting them told a
    /// reader to go document a `#[cfg(test)]` const; worse, a negative-test
    /// fixture holding a deliberately fake name — the natural thing to write —
    /// would become an `undocumented-name:` that no chunk edit could ever
    /// legitimately satisfy.
    #[test]
    fn extract_registries_skips_cfg_test_module() {
        let src = "\
pub const GEOMETRY_FUNCTION_NAMES: &[&str] = &[\"box\", \"sphere\"];

#[cfg(test)]
mod tests {
    use super::*;

    const BOGUS_NAMES: &[&str] = &[\"not_a_builtin\"];

    #[test]
    fn nested_braces_do_not_end_the_scope() {
        if true {
            let _ = format!(\"unbalanced brace in a literal: {{\");
        }
    }
}
";
        let regs = extract_registries(src);
        assert_eq!(
            const_names(&regs),
            vec!["GEOMETRY_FUNCTION_NAMES"],
            "a `*_NAMES` const inside `#[cfg(test)] mod tests` is a fixture, not \
             a builtin registry, and must not be discovered; got: {regs:?}"
        );
        let all: Vec<&str> = regs.iter().flat_map(|r| entry_names(r)).collect();
        assert!(
            !all.contains(&"not_a_builtin"),
            "no test-fixture name may enter the census; got: {all:?}"
        );
    }

    /// Scope tracking must END with the test module — a production registry
    /// declared AFTER one is still discovered.
    #[test]
    fn extract_registries_resumes_after_cfg_test_module() {
        let src = "\
#[cfg(test)]
mod tests {
    const BOGUS_NAMES: &[&str] = &[\"not_a_builtin\"];
}

pub const DYNAMICS_QUERY_NAMES: &[&str] = &[\"momentum\"];
";
        let regs = extract_registries(src);
        assert_eq!(
            const_names(&regs),
            vec!["DYNAMICS_QUERY_NAMES"],
            "the census must resume once the `#[cfg(test)]` block closes — a \
             scope tracker that never exits would blind the detector for the \
             whole rest of the file; got: {regs:?}"
        );
    }

    /// A `#[cfg(test)]` item that opens NO block (a gated `use`/`const`) must
    /// not capture the next unrelated `{` as if it were a test module.
    #[test]
    fn extract_registries_cfg_test_non_module_item_opens_no_scope() {
        let src = "\
#[cfg(test)]
use std::collections::BTreeSet;

fn helper() {
    let _ = 1;
}

pub const GEOMETRY_FUNCTION_NAMES: &[&str] = &[\"box\"];
";
        let regs = extract_registries(src);
        assert_eq!(
            const_names(&regs),
            vec!["GEOMETRY_FUNCTION_NAMES"],
            "a cfg(test) `use` opens no module, so the following `fn` body must \
             not be treated as test scope; got: {regs:?}"
        );
    }

    /// An Allman-braced `#[cfg(test)]` module (`mod fixtures` on one line, its
    /// `{` on the next) is still test scope: the item's header line holds no
    /// brace and no `;`, so it must keep the region pending until the brace
    /// opens it, not cancel it and let the fixture registry into the census.
    #[test]
    fn extract_registries_skips_allman_braced_cfg_test_module() {
        let src = "\
#[cfg(test)]
mod fixtures
{
    const FIXTURE_NAMES: &[&str] = &[\"phantom\"];
}

pub const GEOMETRY_FUNCTION_NAMES: &[&str] = &[\"box\"];
";
        let regs = extract_registries(src);
        assert_eq!(
            const_names(&regs),
            vec!["GEOMETRY_FUNCTION_NAMES"],
            "an Allman-braced cfg(test) module's registry is a fixture, and the \
             production registry after it is still discovered; got: {regs:?}"
        );
    }

    /// Non-ASCII text in doc-comments and entry values must not panic the
    /// byte-level comment stripper.
    ///
    /// Regression: the first block-comment implementation sliced the `&str`
    /// with `&line[i..i+1]`-style indices and panicked with "byte index N is
    /// not a char boundary" on the real census source (then `units.rs`), whose
    /// doc-comments contain
    /// `§`, `→` and em dashes. The hermetic fixtures above were all-ASCII and
    /// missed it; the step-3 floor guard against the real file caught it.
    #[test]
    fn extract_registries_handles_non_ascii_source() {
        let src = "pub const GEOMETRY_FUNCTION_NAMES: &[&str] = &[\n\
             \x20   // See PRD \u{a7}8 \u{2014} the box \u{2192} solid lowering.\n\
             \x20   \"box\", // pdoccover:allow \u{2014} r\u{e9}serv\u{e9}\n\
             \x20   /* withdrawn \u{a7}9: \"phantom\" */\n\
             \x20   \"sphere\",\n\
             ];\n";
        let regs = extract_registries(src);
        assert_eq!(
            entry_names(&regs[0]),
            vec!["box", "sphere"],
            "non-ASCII comment text must be stripped without panicking and \
             without contributing entries; got: {:?}",
            regs[0].entries
        );
        assert_eq!(
            regs[0].entries[0].allow.as_deref(),
            Some("r\u{e9}serv\u{e9}"),
            "a non-ASCII allow reason must round-trip intact; got: {:?}",
            regs[0].entries[0]
        );
    }

    /// Two registries in sequence are both discovered — the scan resumes after
    /// the first one's closing bracket rather than swallowing the second.
    #[test]
    fn extract_registries_consecutive_registries_both_found() {
        let src = r#"pub const FIRST_NAMES: &[&str] = &[
    "a",
];

pub const SECOND_NAMES: &[&str] = &[
    "b",
];
"#;
        let regs = extract_registries(src);
        assert_eq!(
            const_names(&regs),
            vec!["FIRST_NAMES", "SECOND_NAMES"],
            "both consecutive registries must be discovered; got: {regs:?}"
        );
    }

    /// `allow_missing_reason` is set on a registry entry whose line carries a
    /// reasonless marker (and the marker confers no reason).
    #[test]
    fn extract_registries_flags_reasonless_allow_marker() {
        let src = r#"pub const GEOMETRY_FUNCTION_NAMES: &[&str] = &[
    "lower_shim", // pdoccover:allow
];
"#;
        let regs = extract_registries(src);
        let e = &regs[0].entries[0];
        assert_eq!(e.name, "lower_shim");
        assert_eq!(
            e.allow, None,
            "a reasonless marker confers no reason; got: {e:?}"
        );
        assert!(
            e.allow_missing_reason,
            "a reasonless marker must set allow_missing_reason; got: {e:?}"
        );
    }
}
