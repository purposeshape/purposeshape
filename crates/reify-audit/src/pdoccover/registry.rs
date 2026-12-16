//! PDOCCOVER's registry scanner: the census source's `*_NAMES` registry
//! grammar ([`extract_registries`]), its completeness cross-check
//! ([`declared_registry_idents`]), and the `pdoccover:allow` marker grammar
//! that registry entry lines and chunk lines share.
//!
//! Pure `&str` scanners with no IO and no path: which file is the census
//! source, and which files are chunks, is the parent `pdoccover` module's
//! scope. Imports come only from crate-level modules (`source_shape`,
//! `scan_util`) and std, never from the parent.

use crate::scan_util::{allow_marker_body, find_word_boundary_token, is_word_byte};
use crate::source_shape::{BraceMode, CodeView, CommentSyntax, TEST_ONLY_STRICT, test_line_mask};
use std::collections::BTreeSet;

/// One name inside a `*_NAMES` registry, with its 1-based source line and the
/// reason body of a `// pdoccover:allow — <reason>` marker on that line
/// (`None` when the line carries no marker *or* a reasonless one).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegistryEntry {
    pub name: String,
    pub line: usize,
    pub allow: Option<String>,
    /// `true` when the line carries a `pdoccover:allow` token whose reason
    /// body is blank/absent — the `allow-missing-reason` trigger.
    pub allow_missing_reason: bool,
}

/// One `pub const <IDENT>_NAMES: &[&str] = &[…];` registry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Registry {
    pub const_name: String,
    pub entries: Vec<RegistryEntry>,
}

/// The `pdoccover:allow` escape token. **Prefixed form only** — the bare
/// `doccover:allow` of earlier PRD drafts was renamed 2026-07-25 and is
/// deliberately not consumed by any code path.
pub(super) const ALLOW_TOKEN: &str = "pdoccover:allow";

/// The identifier suffix that marks a const as a builtin-name registry.
const REGISTRY_SUFFIX: &str = "_NAMES";

/// `true` when `line` carries a `pdoccover:allow` marker at all — with or
/// without a reason body.
///
/// The lookup is left-boundary-checked (see
/// [`crate::scan_util::find_word_boundary_token`]), so [`ALLOW_TOKEN`] is
/// never matched as the tail of a longer word (`xxpdoccover:allow`). The
/// legacy unprefixed `doccover:allow` is a *suffix* of the prefixed token, so
/// it simply never matches — the 2026-07-25 rename means no code path
/// consumes it.
///
/// Paired with [`allow_marker_reason`]: present-but-reasonless is exactly the
/// `allow-missing-reason` trigger, and a reasonless marker confers no
/// exemption (PRD design decision 7 — no un-reviewable escape hatch).
pub(super) fn allow_marker_present(line: &str) -> bool {
    find_word_boundary_token(line, ALLOW_TOKEN).is_some()
}

/// `true` when `line` (already comment-stripped) is an attribute line such as
/// `#[cfg(feature = "x")]` or `#![allow(…)]`.
///
/// Attributes are skipped wholesale inside a registry body and while looking
/// for the opening `&[`: their `[`/`]` would corrupt bracket depth and their
/// string arguments (`"x"`) would enter the census as phantom names.
fn is_attribute_line(code: &str) -> bool {
    let t = code.trim_start();
    t.starts_with("#[") || t.starts_with("#![")
}

/// Extract every double-quoted token from `s`, honouring backslash escapes.
pub(super) fn quoted_tokens(s: &str) -> Vec<String> {
    let bytes = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'"' {
            let start = i + 1;
            let mut j = start;
            while j < bytes.len() && bytes[j] != b'"' {
                if bytes[j] == b'\\' {
                    j += 1;
                }
                j += 1;
            }
            if j <= bytes.len() {
                out.push(s[start..j.min(bytes.len())].to_string());
            }
            i = j + 1;
        } else {
            i += 1;
        }
    }
    out
}

/// Registry-header match: returns the const identifier when `line` declares a
/// `[pub[(…)]] const <IDENT>_NAMES: &[&str] = …`.
///
/// Accepts `pub const`, `pub(crate) const`, bare `const` and the `static`
/// spellings of each, and requires a `&[&str]` element type so tuple-slice
/// consts (the real `SI_PREFIXES: &[(&str, f64)]`) are excluded — their quoted
/// tokens are not builtin names.
///
/// The type match tolerates the two spellings that mean the same thing:
/// explicit `'static` lifetimes (`&'static [&'static str]`) are erased before
/// comparison, and a fixed-size array (`&[&str; N]`) is accepted alongside the
/// slice. A grammar that silently REJECTED those would be a false-clean surface
/// one level below the one PRD decision 5 chose pattern discovery to avoid: the
/// registry would leave the census with no signal. What this grammar does not
/// model is cross-checked by [`declared_registry_idents`], which names the
/// missed ident instead of letting the census shrink quietly.
fn registry_header(line: &str) -> Option<&str> {
    let s = line.trim_start();
    // Optional visibility prefix.
    let s = if let Some(rest) = s.strip_prefix("pub") {
        let rest = rest.trim_start();
        // `pub(crate)` / `pub(super)` / `pub(in …)` — skip the paren group.
        if rest.starts_with('(') {
            let close = rest.find(')')?;
            rest[close + 1..].trim_start()
        } else {
            rest
        }
    } else {
        s
    };
    let s = s
        .strip_prefix("const")
        .or_else(|| s.strip_prefix("static"))?;
    // The item keyword must be a whole word.
    if !s.starts_with(|c: char| c.is_whitespace()) {
        return None;
    }
    let s = s.trim_start();
    let colon = s.find(':')?;
    let ident = s[..colon].trim();
    if ident.is_empty()
        || !ident.ends_with(REGISTRY_SUFFIX)
        || !ident.bytes().all(is_word_byte)
    {
        return None;
    }
    // Element type must be `&[&str]` or `&[&str; N]` — excludes
    // `&[(&str, f64)]` etc. Whitespace is squashed first, then `'static`
    // lifetimes are erased, which is why the squash is safe: `&'static
    // [&'static str]` squashes to `&'static[&'staticstr]` and erases to
    // `&[&str]`, the same shape the unlifetimed spelling produces.
    let squashed: String = s[colon + 1..].chars().filter(|c| !c.is_whitespace()).collect();
    let rest = squashed.replace("'static", "");
    if !(rest.starts_with("&[&str]") || rest.starts_with("&[&str;")) {
        return None;
    }
    Some(ident)
}

/// The census source reduced to what the registry scan may read: per line, the CODE
/// part (comments removed by [`CodeView`], attribute lines blanked) plus
/// whether the line sits inside a `#[cfg(test)]` item.
///
/// Shared by [`extract_registries`] and [`declared_registry_idents`] so the
/// completeness cross-check reads exactly the same view the census does — a
/// cross-check computed over a different view could disagree with the thing it
/// is checking.
struct RegistryView<'v> {
    code: Vec<&'v str>,
    in_test: Vec<bool>,
}

/// Build the [`RegistryView`] of `census_src` over its already-lexed `view`.
///
/// Attribute lines are blanked wholesale: their `[`/`]` would corrupt bracket
/// depth and their quoted arguments (`#[cfg(feature = "x")]`) would enter the
/// census as phantom names. Test scope is [`test_line_mask`] under
/// [`TEST_ONLY_STRICT`], counting braces with literals blanked
/// ([`BraceMode::LiteralAware`]), so a `{` inside a message template cannot
/// shift it.
fn registry_view<'v>(view: &'v CodeView<'_>) -> RegistryView<'v> {
    let code = view
        .lines()
        .iter()
        .map(|line| if is_attribute_line(line.code()) { "" } else { line.code() })
        .collect();
    let in_test = test_line_mask(view, TEST_ONLY_STRICT, BraceMode::LiteralAware);
    RegistryView { code, in_test }
}

/// Extract every `*_NAMES` string-slice registry from `census_src`.
///
/// Pure `&str -> Vec<Registry>`, no IO, so the grammar is unit-testable
/// without disk access (the `pdssentinel.rs` `scan_content` split).
///
/// Line walk, no regex (the audit crate has no regex dep and must not gain
/// one). Every line is first reduced to its CODE part in one forward pass —
/// `/* … */` block-comment spans (tracked across lines), then the `// …` tail,
/// then attribute lines blanked wholesale. The header is recognised on that
/// code view — possibly with `&[` broken onto a following line, the real
/// `GEOMETRY_KINEMATIC_QUERY_NAMES` shape — after which quoted tokens are
/// accumulated per line until bracket depth returns to zero.
///
/// The comment/attribute reduction is what keeps a phantom name out of the
/// census: a quoted token inside a `//` comment, a `/* … */` span, or an
/// attribute's arguments (`#[cfg(feature = "x")]`) is not code, and a name
/// that entered the census from one of those could never be satisfied by any
/// chunk edit. Bracket depth is counted on the same reduced view, so an
/// attribute's `[`/`]` cannot desynchronise the body scan. Nested `&[…]`
/// inside an entry value is handled by the depth counter itself.
///
/// ## `#[cfg(test)]` scope is excluded
///
/// A registry declared inside a `#[cfg(test)]` module is a TEST FIXTURE, not a
/// builtin-name registry, and must never enter the census. The census source's
/// inline test module once declared two (`AFFINE_ALGEBRA_NAMES`,
/// `LIST_HELPER_NAMES` — "local fixtures for name families that have no pub
/// single-source slice"); their contents happened to be real builtin names, so
/// the resulting findings were not
/// *wrong*, but the provenance string sent a reader to go document a
/// `#[cfg(test)]` const. Worse, a future negative-test fixture holding a
/// deliberately fake name would enter the census as an `undocumented-name:`
/// that no chunk edit could ever legitimately satisfy — an entry in the ratchet
/// with no correct resolution.
///
/// Scope is [`test_line_mask`]'s, read through [`RegistryView`]: brace depth
/// counted with literals blanked, so a `{` inside a message template cannot
/// shift it, and an Allman-braced `mod fixtures` / `{` still opens it.
// G-allow: consumed by the parent pdoccover module's load_inputs, and by the registry-path brittle-parse floor guard in tests/pdoccover.rs — a separate crate, so pub is required.
pub fn extract_registries(census_src: &str) -> Vec<Registry> {
    let lines: Vec<&str> = census_src.lines().collect();
    let view = CodeView::new(census_src, CommentSyntax::Slash);
    let RegistryView {
        code: code_lines,
        in_test,
    } = registry_view(&view);

    let mut out: Vec<Registry> = Vec::new();
    let mut i = 0;

    while i < lines.len() {
        if in_test[i] {
            i += 1;
            continue;
        }
        let Some(ident) = registry_header(code_lines[i]) else {
            i += 1;
            continue;
        };
        let const_name = ident.to_string();

        // Locate the opening `&[`. It is either on the header line (after the
        // `=`) or on a following line (the line-broken header form, possibly
        // with doc-comment or attribute lines between). Scan forward a bounded
        // distance so a malformed declaration cannot run away over the file.
        //
        // The scan must ALSO stop when this declaration has no bracketed
        // literal at all — the alias form `pub const A_NAMES: &[&str] =
        // B_NAMES;`. Without a stop condition the lookahead latches onto the
        // NEXT declaration's `&[`, which is doubly wrong: the following real
        // registry's entries are harvested under the alias's `const_name` and
        // provenance line, and the real registry itself is then skipped
        // wholesale by `i = j + 1` — a name silently leaving the census, which
        // is exactly the false-clean mode the floor guards exist to prevent
        // (the guard cannot catch it: the mis-bound registry is non-empty).
        // Two stops, both cheap:
        //   - a `;` reached before any `[` ends the initialiser; and
        //   - a following line that is itself a registry header.
        // On either, `open` stays `None`, `i += 1`, and the next declaration is
        // re-examined normally under its own name.
        const HEADER_LOOKAHEAD: usize = 4;
        let mut open = None;
        for (k, code) in code_lines.iter().enumerate().skip(i).take(HEADER_LOOKAHEAD) {
            if k > i && registry_header(code).is_some() {
                break;
            }
            // On the header line, only look after the `=` — the `&[&str]` type
            // annotation's own brackets are not the registry's opening bracket.
            let hay = if k == i {
                match code.find('=') {
                    Some(eq) => &code[eq..],
                    None => continue,
                }
            } else {
                code
            };
            let bracket = hay.find('[');
            let terminator = hay.find(';');
            if bracket.is_some_and(|b| terminator.is_none_or(|e| b < e)) {
                // Bracket first (or no terminator at all) — the literal opens here.
                open = Some(k);
                break;
            }
            if terminator.is_some() {
                // Terminator first, or terminator with no bracket — the
                // initialiser is complete and holds no slice literal.
                break;
            }
        }
        let Some(open_line) = open else {
            i += 1;
            continue;
        };

        // Accumulate entries until bracket depth returns to zero.
        let mut entries: Vec<RegistryEntry> = Vec::new();
        let mut depth: i32 = 0;
        let mut j = open_line;
        loop {
            if j >= lines.len() {
                break;
            }
            let raw = lines[j];
            // On the header line, restrict to the part after `=` so the
            // `&[&str]` type annotation's brackets are not counted.
            let code = if j == i {
                match code_lines[j].find('=') {
                    Some(eq) => &code_lines[j][eq..],
                    None => code_lines[j],
                }
            } else {
                code_lines[j]
            };

            // The header line's own quoted tokens (single-line form) count as
            // entries; a comment-only or attribute line yields none because its
            // code view is empty. The allow marker is read from the RAW line —
            // markers live in comments, which the code view has removed.
            let reason = allow_marker_reason(raw);
            let has_marker = allow_marker_present(raw);
            for name in quoted_tokens(code) {
                if name.is_empty() {
                    continue;
                }
                entries.push(RegistryEntry {
                    name,
                    line: j + 1,
                    allow: reason.map(str::to_string),
                    allow_missing_reason: has_marker && reason.is_none(),
                });
            }

            depth += code.matches('[').count() as i32;
            depth -= code.matches(']').count() as i32;
            if depth <= 0 && j >= open_line {
                break;
            }
            j += 1;
        }

        out.push(Registry {
            const_name,
            entries,
        });
        i = j + 1;
    }

    out
}

/// Every production-scope `*_NAMES` ident that LOOKS declared, whatever its
/// item keyword or element type — the completeness oracle for
/// [`extract_registries`]'s grammar.
///
/// ## Why a grammar needs a cross-check at all
///
/// PRD decision 5 chose pattern discovery (`*_NAMES`) over a hardcoded registry
/// list, because "a hardcoded registry list would itself be an omission-drift
/// surface". A discovery grammar that silently REJECTS an unmodelled
/// declaration shape is the same surface one level down: the registry leaves
/// the census, every name in it stops being checked, and PDOCCOVER reports
/// clean on it forever. The floor guard cannot see it either — it asserts that
/// the PRD-named registries are still found and that discovered registries are
/// non-empty, both of which stay true when a NEW registry is invisible.
///
/// ## What counts as "looks declared"
///
/// An `UPPER_SNAKE` ident ending in `_NAMES` in declaration position — followed
/// by `:` (and not `::`, which is a path) — on a line the [`RegistryView`] keeps.
/// Deliberately blind to the item keyword and to the element type, because
/// those are exactly what the grammar might be too narrow about. Comments,
/// attribute lines and `#[cfg(test)]` scope are excluded by the shared code
/// view, so a fixture registry or a name discussed in a doc-comment is not a
/// hit.
///
/// ## The caller does the subtraction
///
/// This returns the DECLARED set, not the undiscovered difference, so the
/// caller can assert both directions: that nothing declared is missing from the
/// census (completeness) AND that everything discovered is in here
/// (non-vacuity). A function that returned only the difference could go blind —
/// scan nothing, find nothing missing — and its guard would pass silently,
/// which is the very failure mode the cross-check exists to close.
///
/// A declared-but-undiscovered ident is not automatically a bug: a genuinely
/// different KIND of const (a tuple slice, an alias of another registry) is
/// legitimately not a name registry. It means "a human must classify this",
/// which is why the caller is a test naming the ident rather than a finding
/// category. Consumed by `registry_extraction_floor_guard_against_real_census_source`
/// in `tests/pdoccover.rs` — a separate crate, so `pub` is required.
// G-allow: consumed by the registry-path completeness cross-check in tests/pdoccover.rs.
pub fn declared_registry_idents(census_src: &str) -> Vec<String> {
    let view = CodeView::new(census_src, CommentSyntax::Slash);
    let registry = registry_view(&view);
    let mut out: BTreeSet<String> = BTreeSet::new();
    for (code, in_test) in registry.code.iter().zip(registry.in_test.iter()) {
        if *in_test {
            continue;
        }
        for ident in declaration_position_idents(code) {
            if ident.ends_with(REGISTRY_SUFFIX) {
                out.insert(ident.to_string());
            }
        }
    }
    out.into_iter().collect()
}

/// `UPPER_SNAKE` idents in `code` that sit in declaration position — followed,
/// after optional whitespace, by a single `:`.
///
/// A byte walk, like every other scanner here: `::` is a path separator and
/// never a declaration, and an ident preceded by `::` is a path segment. Case
/// is the cheap discriminator that keeps ordinary locals and fields out.
fn declaration_position_idents(code: &str) -> Vec<&str> {
    let bytes = code.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if !is_word_byte(bytes[i]) {
            i += 1;
            continue;
        }
        let start = i;
        while i < bytes.len() && is_word_byte(bytes[i]) {
            i += 1;
        }
        let ident = &code[start..i];
        // Screaming snake case only, and never a `::path::SEGMENT`.
        let shouty = ident
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_');
        // Byte comparison, never a `code[start - 2..start]` slice: the code
        // view can hold multibyte literals and a 2-byte back-step could land
        // mid-char.
        let after_path_sep = start >= 2 && bytes[start - 2] == b':' && bytes[start - 1] == b':';
        if !shouty || after_path_sep {
            continue;
        }
        // Next non-space byte must be a lone `:`.
        let mut j = i;
        while j < bytes.len() && bytes[j] == b' ' {
            j += 1;
        }
        if bytes.get(j) == Some(&b':') && bytes.get(j + 1) != Some(&b':') {
            out.push(ident);
        }
    }
    out
}

/// Reason body of a `pdoccover:allow` marker on `line`, or `None` when the
/// line carries no marker or the body is blank after trimming.
///
/// The grammar is [`crate::scan_util::allow_marker_body`]'s, applied to this
/// detector's own [`ALLOW_TOKEN`]: locate the token, drop a trailing comment
/// terminator, skip one optional separator (em dash `—`, ASCII hyphen `-`, or
/// colon `:`), and return the trimmed remainder only when it is non-blank. A
/// `None` return on a line that DOES carry the token is what the caller turns
/// into an `allow-missing-reason` finding — a reasonless escape hatch is never
/// silently honoured (PRD design decision 7).
///
/// Only the prefixed [`ALLOW_TOKEN`] is recognised. Because the legacy
/// unprefixed `doccover:allow` is a suffix of the prefixed form, the match is
/// left-boundary-checked: the byte before the token must not be a word byte,
/// so `// doccover:allow — x` does NOT match `pdoccover:allow`… and neither
/// does any other suffix collision.
pub(super) fn allow_marker_reason(line: &str) -> Option<&str> {
    allow_marker_body(line, ALLOW_TOKEN)
}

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
