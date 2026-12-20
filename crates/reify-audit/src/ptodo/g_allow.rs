//! G-allow owner-cite lane: the `#NNNN` OWNER cites a `// G-allow:` marker
//! carries, resolved against the run's status census into `g-allow-orphaned`
//! (a terminal owner) and `g-allow-unknown-id` (an owner absent from the
//! census). Reference: `docs/prds/reify-audit-ptodo-detector.md`.

use crate::kind::{Kind, PtodoKind};
use crate::scan_util::contains_word;
use crate::source_shape;
use crate::task_rows::TaskStatuses;
use crate::{Finding, Severity};
use std::collections::HashSet;

// -----------------------------------------------------------------------
// G-allow owner-cite grammar
// -----------------------------------------------------------------------

/// Extract the OWNER `#NNNN` task cites from a G-allow marker body (one
/// `// G-allow:` line's body text, or a joined `const PINS` per-entry
/// comment block).
///
/// Scans the body for canonical `#`+digit-run cites (1..=5 digits, id ≥ 1)
/// and classifies each as OWNER or provenance-EXEMPT:
///
/// - **(a)** The cite is exempt when a case-insensitive `done` or `cancelled`
///   **token** (matched at word boundaries via [`crate::scan_util::is_word_byte`], so subwords
///   like `"abandoned"` or `"undone"` do NOT match) appears in EITHER:
///   - **(a-following)** the depth-matched parenthetical group immediately
///     following the cite (after optional whitespace), e.g.
///     `"#3870 (κ — TOTS SQP, DONE)"` or `"#2949 (done)"` → exempt; OR
///   - **(a-enclosing)** the innermost parenthetical group enclosing the cite,
///     e.g. `"(task #1234, done)"` → exempt.
///
///   The two terminal strings deliberately mirror
///   [`TaskStatus::is_terminal`](crate::task_status::TaskStatus::is_terminal)'s
///   exact terminal set `{done, cancelled}`, so the textual vocabulary and
///   the DB-status notion of "terminal" stay in lockstep.
/// - **(b)** The text within a **bounded window** — from the last `';'`
///   separator before the cite to the start of the cite (or from the beginning
///   of the body when no `';'` precedes it) — contains a provenance keyword
///   (`re-homed`, `rehomed`, `cancelled`, `superseded`, `formerly`) case-
///   insensitively → **exempt**. The bounded window prevents a provenance
///   annotation on one cite from silently leaking exemption onto a later,
///   unrelated owner cite (e.g. `"re-homed from cancelled #OLD; live owner
///   #NEW"` correctly surfaces `#NEW` as an owner). Note: the keyword list
///   intentionally excludes `"provenance"` alone, because `"(done,
///   provenance)"` in a different cite's parenthetical does NOT exempt the
///   next cite — this is the grammar's known landmine for the
///   `loop_closure_value.rs` case, which is why the hard gate is scoped to
///   the engine-seam set only.
/// - **(c)** Immediately preceded by `"PRD "` (4 chars) — a PRD-section
///   number reference (e.g. `"PRD #2"`) → **exempt**.
///
/// Owner cites are returned in source order, de-duplicated. The caller passes
/// ONE unit (one marker-body line or one joined comment block) — provenance
/// state resets at every unit boundary; never call with a whole file. Its
/// caller is [`scan_g_allow_markers`]; integration tests reach the grammar
/// through `ptodo::check_with_stats` (`tests/ptodo_g_allow_liveness.rs`,
/// `tests/engine_seam_g_allow_cites_live.rs`).
fn extract_g_allow_owner_cites(body: &str) -> Vec<u32> {
    let bytes = body.as_bytes();
    let n = bytes.len();
    // Hoist a single O(n) lowercased copy so is_g_allow_cite_exempt does not
    // rebuild it per-cite (was O(n²) with one allocation per cite).
    // `to_ascii_lowercase` maps ASCII→ASCII and leaves non-ASCII chars unchanged,
    // so byte positions are preserved and slicing body_lower at any ASCII boundary
    // (e.g. the byte offset of '#') remains valid.
    let body_lower: String = body.chars().map(|c| c.to_ascii_lowercase()).collect();
    let mut owners: Vec<u32> = Vec::new();
    let mut seen = HashSet::<u32>::new();
    let mut i = 0;
    while i < n {
        if bytes[i] == b'#' {
            let digit_start = i + 1;
            let mut digit_end = digit_start;
            while digit_end < n && bytes[digit_end].is_ascii_digit() {
                digit_end += 1;
            }
            let run = digit_end - digit_start;
            if (1..=5).contains(&run) {
                // Parse id; the digit slice is always ASCII so the parse never fails.
                if let Ok(id) = body[digit_start..digit_end].parse::<u32>()
                    && id >= 1
                    && !is_g_allow_cite_exempt(body, bytes, i, digit_end, &body_lower)
                    && seen.insert(id)
                {
                    owners.push(id);
                }
                i = digit_end;
                continue;
            }
        }
        i += 1;
    }
    owners
}

/// Depth-match the parenthetical group whose opening `(` is at `open_paren_idx`
/// in `bytes`, returning the byte index of the matching `)`.  Returns `None`
/// when the group is unclosed (EOF before depth returns to 0).
///
/// Used by [`is_g_allow_cite_exempt`] rule (a) to locate the group boundary so
/// the caller can slice `body_lower` for a terminal-token search.  Only `(` and
/// `)` are ASCII, so byte-offset arithmetic over a UTF-8 body is always safe.
fn find_group_close(bytes: &[u8], open_paren_idx: usize) -> Option<usize> {
    let n = bytes.len();
    let mut depth = 1i32;
    let mut k = open_paren_idx + 1;
    while k < n {
        match bytes[k] {
            b'(' => depth += 1,
            b')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(k);
                }
            }
            _ => {}
        }
        k += 1;
    }
    None
}

/// Return `true` if `group_lower` (a pre-lowercased slice of a paren group body
/// — the characters between `(` and `)`, exclusive, or a `;`-bounded sub-window
/// thereof) contains a whole-word `done` or `cancelled` token, so subwords like
/// `"abandoned"` and `"undone"` do NOT match.
///
/// Called by [`is_g_allow_cite_exempt`] rule (a) via [`find_group_close`].
///
/// [`crate::scan_util::contains_word`] is case-SENSITIVE while this lane's
/// contract is case-insensitive, and the two agree here for a reason worth
/// stating: the needles are the hardcoded lowercase ASCII literals below, and
/// every caller has already lowercased the slice it passes. So a pre-lowercased
/// haystack plus a case-sensitive whole-word match reproduce the prior
/// semantics exactly. The private byte-stepped matcher this replaces was
/// UTF-8-safe only by the same accident of ASCII needles; the shared
/// char-stepped one is safe by construction, which matters because a panic
/// here would take a hard-gated detector down.
fn group_has_terminal_token(group_lower: &str) -> bool {
    contains_word(group_lower, "done") || contains_word(group_lower, "cancelled")
}

/// Internal helper — classify one `#NNNN` cite (hash at `cite_start`, digit
/// run ending at `cite_end`) as provenance-EXEMPT or not.
/// `body_lower` is a pre-computed lowercased copy of `body` (byte-positions
/// preserved for ASCII boundaries).
/// Rules (a)/(b)/(c) documented on [`extract_g_allow_owner_cites`].
fn is_g_allow_cite_exempt(
    _body: &str,
    bytes: &[u8],
    cite_start: usize,
    cite_end: usize,
    body_lower: &str,
) -> bool {
    // Rule (c): immediately preceded by "PRD " (4 ASCII bytes).
    if cite_start >= 4 && &bytes[cite_start - 4..cite_start] == b"PRD " {
        return true;
    }
    // Rule (a): exempt when a case-insensitive `done` or `cancelled` TOKEN
    // (whole-word match via is_word_byte — "abandoned"/"undone" do NOT match)
    // appears in either the FOLLOWING or the ENCLOSING parenthetical group.
    //
    // Both forms mirror TaskStatus::is_terminal's terminal set {done, cancelled}.
    //
    // All paren-matching is done on raw bytes (parens are single-byte ASCII),
    // so byte-offset arithmetic is safe even over multi-byte UTF-8 bodies.
    // body_lower shares the same byte layout as body (to_ascii_lowercase
    // preserves byte widths), so slicing body_lower at any ASCII byte boundary
    // (paren byte offsets) yields a valid UTF-8 slice.
    let n = bytes.len();

    // (a-following) from cite_end, skip ASCII whitespace; if the next char is
    // '(', depth-match to its closing ')' and check the FULL group for
    // done/cancelled.  The following paren is attached to exactly this cite, so
    // no ';'-bounding is needed.
    {
        let mut j = cite_end;
        while j < n && bytes[j].is_ascii_whitespace() {
            j += 1;
        }
        if j < n && bytes[j] == b'(' {
            // Safety: j is at '(' (ASCII 0x28); find_group_close returns Some(k)
            // where k is at ')' (ASCII 0x29) — both valid UTF-8 char boundaries.
            if let Some(close) = find_group_close(bytes, j) {
                let group_start = j + 1;
                if group_start <= close
                    && group_has_terminal_token(&body_lower[group_start..close])
                {
                    return true;
                }
            }
        }
    }

    // (a-enclosing) scan backwards from cite_start for the innermost unclosed
    // '(' (skip matched inner groups by tracking paren depth); if found,
    // depth-match forward to its closing ')'.
    //
    // Apply a ';'-bounded window WITHIN the enclosing group — the same
    // discipline rule (b) uses — so that a multi-cite annotation such as
    // "(re-homed from cancelled #OLD; live owner #NEW)" does NOT leak the
    // `cancelled` token from the #OLD segment onto the live #NEW owner cite.
    // Without this window, the full-group check would incorrectly exempt #NEW.
    {
        let mut depth = 0i32;
        let mut enclosing_open: Option<usize> = None;
        let mut m = cite_start;
        loop {
            if m == 0 {
                break;
            }
            m -= 1;
            match bytes[m] {
                b')' => depth += 1,
                b'(' => {
                    if depth == 0 {
                        enclosing_open = Some(m);
                        break;
                    }
                    depth -= 1;
                }
                _ => {}
            }
        }
        if let Some(open_pos) = enclosing_open {
            // Safety: open_pos is at '(' (ASCII); find_group_close returns Some(k)
            // at ')' (ASCII) — both valid UTF-8 char boundaries.
            if let Some(close) = find_group_close(bytes, open_pos) {
                let group_start = open_pos + 1;
                if group_start <= close {
                    let group_lower = &body_lower[group_start..close];
                    // cite_start is guaranteed within [group_start, close) because
                    // open_pos is the innermost unclosed '(' before cite_start.
                    let cite_offset = cite_start - group_start;
                    // ';'-bounded window: from the last ';' before cite_offset (or
                    // group start) to the next ';' after cite_offset (or group end).
                    let win_start = group_lower[..cite_offset]
                        .rfind(';')
                        .map_or(0, |p| p + 1);
                    let win_end = group_lower[cite_offset..]
                        .find(';')
                        .map_or(group_lower.len(), |p| cite_offset + p);
                    if win_start <= win_end
                        && group_has_terminal_token(&group_lower[win_start..win_end])
                    {
                        return true;
                    }
                }
            }
        }
    }

    // Rule (b): the text within a BOUNDED WINDOW — from the last ';' separator
    // before cite_start to cite_start (or the start of the body when no ';'
    // precedes the cite) — contains a provenance keyword (case-insensitive).
    //
    // Using a bounded window (not the full preceding body) is critical: it
    // prevents a provenance annotation on an earlier cite from silently leaking
    // exemption onto a later, unrelated owner cite. For example, a marker written
    // as "re-homed from cancelled #OLD; live owner #NEW" must surface #NEW as an
    // owner, which requires the window for #NEW to start after the ';' separator.
    //
    // `cite_start` is the byte offset of '#' (ASCII), always a valid char boundary.
    // `body_lower` shares the same byte layout as `body` (to_ascii_lowercase
    // preserves non-ASCII byte widths), so slicing at `cite_start` is safe.
    let preceding_lower = &body_lower[..cite_start];
    let window_start = preceding_lower.rfind(';').map_or(0, |p| p + 1);
    let window = &preceding_lower[window_start..];
    window.contains("re-homed")
        || window.contains("rehomed")
        || window.contains("cancelled")
        || window.contains("superseded")
        || window.contains("formerly")
}

/// Resolve G-allow OWNER cites for liveness, emitting distinct finding kinds.
///
/// Per `(path, line, owner_cites, text)` input tuple, looks each owner cite up
/// in the run's status census:
///
/// - terminal ([`TaskStatus::is_terminal`](crate::task_status::TaskStatus::is_terminal)) → `g-allow-orphaned`
/// - absent from the census → `g-allow-unknown-id`
/// - live (present and non-terminal) → no finding
///
/// Each kind's severity is `severity(kind)`: PTODO's one mapping, handed
/// down by the parent `ptodo` module so this lane never reaches it.
///
/// **Every** terminal owner cite is flagged independently — there is no
/// "one genuinely-live cite suffices" exception (unlike `resolve_liveness`).
/// Owner semantics require ALL owner cites to be live. Its caller is the
/// parent's `check_with_stats`.
pub(crate) fn resolve_g_allow_owner_liveness(
    statuses: &TaskStatuses,
    cited: &[(String, usize, Vec<u32>, String)],
    severity: fn(PtodoKind) -> Severity,
) -> Vec<Finding> {
    let mut out = Vec::new();
    for (path, line, owner_cites, text) in cited {
        for &id in owner_cites {
            match statuses.status(&id.to_string()) {
                Some(s) if s.is_terminal() => {
                    out.push(Finding::at_line(
                        Kind::PTodo(PtodoKind::GAllowOrphaned),
                        severity(PtodoKind::GAllowOrphaned),
                        path,
                        *line,
                        None,
                        format!("#{id} status={s}: {text}"),
                    ));
                }
                None => {
                    out.push(Finding::at_line(
                        Kind::PTodo(PtodoKind::GAllowUnknownId),
                        severity(PtodoKind::GAllowUnknownId),
                        path,
                        *line,
                        None,
                        format!("#{id}: {text}"),
                    ));
                }
                Some(_) => { /* live — no finding */ }
            }
        }
    }
    out
}

/// Scan `content` for `// G-allow:` owner-cite lines, returning
/// `(line_no, owner_cites, line_text)` for every line that carries ≥1 owner
/// cite (after [`extract_g_allow_owner_cites`] classification). Line numbers
/// are 1-based (mirrors `scan_file`).
///
/// Used by `check` to collect the G-allow advisory lane input before the
/// task-DB open; the caller gates the call on `SweptLang::Rust` (.rs files only).
pub(super) fn scan_g_allow_markers(content: &str) -> Vec<(usize, Vec<u32>, String)> {
    let mut out = Vec::new();
    for (i, line) in content.lines().enumerate() {
        let line_no = i + 1;
        if let Some(body) = source_shape::g_allow_body(line) {
            let owners = extract_g_allow_owner_cites(body);
            if !owners.is_empty() {
                out.push((line_no, owners, line.to_string()));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #7066 A(1): a `///` G-allow marker is a G-allow marker for PTODO's
    /// register exactly as it is for the orphan script, so its owner cite
    /// enters the G-allow lane…
    #[test]
    fn scan_g_allow_markers_reads_a_triple_slash_marker() {
        let content = "/// G-allow: consumer pending #4743\npub fn f() {}\n";
        let markers = scan_g_allow_markers(content);
        assert_eq!(markers.len(), 1, "got {markers:?}");
        assert_eq!(markers[0].0, 1);
        assert_eq!(markers[0].1, vec![4743_u32]);
    }

    // -------------------------------------------------------------------
    // G-allow owner-cite grammar — extract_g_allow_owner_cites (the line grammar is source_shape::g_allow_body)
    // -------------------------------------------------------------------

    /// Real engine_build.rs marker body: consumer #4743 is OWNER; provenance
    /// #3429/#2947 exempt by rule (b) ("re-homed from cancelled", case-insensitive).
    #[test]
    fn extract_g_allow_owner_cites_real_engine_build_marker() {
        let body = "§3.2 realization-kind dispatch seam (VolumeMesh) per engine-integration-norm \
                    §3.2; consumer pending task #4743 (volume-mesh-realization-and-morph-wiring \
                    §8 task α — adds the execute_realization_ops→dispatch_volume_mesh call edge); \
                    re-homed from cancelled #3429/#2947";
        assert_eq!(extract_g_allow_owner_cites(body), vec![4743_u32]);
    }

    /// Real diagnostics.rs marker body: live wiring owner #4744; debug-RPC snapshot
    /// consumer #2949 exempt by rule (a) ("#2949 (done)"); re-homed from cancelled
    /// #3429 exempt by rule (b).
    #[test]
    fn extract_g_allow_owner_cites_diagnostics_marker() {
        let body = "live wiring owner: task #4744 (volume-mesh-realization-and-morph-wiring §8 \
                    task β — morph arm in dispatch_volume_mesh, engine_build.rs); \
                    debug-RPC snapshot consumer #2949 (done); re-homed from cancelled #3429";
        assert_eq!(extract_g_allow_owner_cites(body), vec![4744_u32]);
    }

    /// Joined PINS per-entry comment block: consumer #4743 is OWNER; #3429/#2947
    /// exempt by rule (b) ("Re-homed from cancelled", case-insensitive).
    #[test]
    fn extract_g_allow_owner_cites_pins_comment_block() {
        let body = "§3.2 realization-kind dispatch seam (VolumeMesh); consumer task #4743 \
                    (volume-mesh-realization-and-morph-wiring §8 task α). \
                    Re-homed from cancelled #3429/#2947.";
        assert_eq!(extract_g_allow_owner_cites(body), vec![4743_u32]);
    }

    /// PRD #2 is a PRD-section reference (rule c), NOT an owner task cite.
    #[test]
    fn extract_g_allow_owner_cites_prd_exemption() {
        let body = "producer for pending task #2997 \
                    (a-posteriori-error-estimation PRD #2: adaptive refinement loop)";
        assert_eq!(extract_g_allow_owner_cites(body), vec![2997_u32]);
    }

    /// Loop-closure-style body: #3843 exempt by rule (a) "(done"; #4428 surfaces as
    /// OWNER even though "provenance" appears before it — documents the grammar's
    /// landmine and justifies the scoped engine-seam gate (not repo-wide).
    #[test]
    fn extract_g_allow_owner_cites_loop_closure_landmine() {
        let body = "...; KCC-γ #3843 (done, provenance); \
                    live downstream closed-chain consumer: KIN-OFFSET batch #4428 (β1, in-progress)";
        assert_eq!(extract_g_allow_owner_cites(body), vec![4428_u32]);
    }

    /// Pins the bounded-window semantics of rule (b): a provenance keyword
    /// appearing before a ';' separator must NOT exempt an owner cite that
    /// appears AFTER the separator. Without the bounded window, rule (b) would
    /// scan the entire preceding body and incorrectly exempt #4744.
    ///
    /// This is the scenario the reviewer flagged: a future G-allow marker written
    /// as "re-homed from cancelled #OLD; live owner #NEW" must surface #NEW as
    /// an owner, not silently drop it.
    #[test]
    fn extract_g_allow_owner_cites_owner_after_provenance_keyword_in_earlier_segment() {
        // Provenance text + terminal cite, then ';', then a live owner cite.
        // Rule (b)'s window for #4744 starts after ';', so "cancelled" is not
        // in scope → #4744 is classified as OWNER.
        let body = "re-homed from cancelled #3429; live owner #4744";
        assert_eq!(extract_g_allow_owner_cites(body), vec![4744_u32]);

        // Same pattern with "re-homed" keyword and multiple provenance cites
        // before the separator.
        let body2 = "re-homed from cancelled #3429/#2947; consumer task #4743";
        assert_eq!(extract_g_allow_owner_cites(body2), vec![4743_u32]);
    }

    // -------------------------------------------------------------------
    // Broadened rule (a): following-paren / enclosing-paren DONE/CANCELLED
    // token (case-insensitive, word-boundary).  RED until step-2 widens
    // is_g_allow_cite_exempt.
    // -------------------------------------------------------------------

    /// Real corpus shape from tots.rs ×14:
    ///   `helper, task #3870 (κ — TOTS SQP, DONE)`
    /// The DONE token is INSIDE the FOLLOWING paren, uppercase.  Current rule
    /// (a) only does `starts_with("(done")` so this currently returns vec![3870].
    /// After broadening it must return vec![] (exempt).
    #[test]
    fn g_allow_cite_exempt_following_paren_uppercase_done() {
        // Following-paren uppercase DONE token (real corpus shape, tots.rs ×14)
        let body = "helper, task #3870 (\u{03ba} \u{2014} TOTS SQP, DONE)";
        assert_eq!(
            extract_g_allow_owner_cites(body),
            Vec::<u32>::new(),
            "uppercase DONE inside following paren must exempt the cite"
        );

        // Real corpus shape from simulate.rs ×4
        let body2 = "#3869 (\u{03b8} \u{2014} simulate_trajectory, DONE)";
        assert_eq!(
            extract_g_allow_owner_cites(body2),
            Vec::<u32>::new(),
            "uppercase DONE inside following paren must exempt simulate cite"
        );

        // Tensegrity shape: immediately-following paren with DONE
        let body3 = "#3796 (Tensegrity T2, DONE)";
        assert_eq!(
            extract_g_allow_owner_cites(body3),
            Vec::<u32>::new(),
            "uppercase DONE inside immediately-following paren must exempt"
        );
    }

    /// Enclosing-paren form: the cite itself sits inside a paren group that
    /// contains `done` (case-insensitive).  Current code never checks backwards,
    /// so `"(task #1234, done)"` currently returns vec![1234].
    #[test]
    fn g_allow_cite_exempt_enclosing_paren_done() {
        // Cite is enclosed in a paren that contains `done`
        assert_eq!(
            extract_g_allow_owner_cites("(task #1234, done)"),
            Vec::<u32>::new(),
            "cite inside a (…done…) group must be exempt"
        );
        // uppercase in enclosing paren
        assert_eq!(
            extract_g_allow_owner_cites("(task #1234, DONE)"),
            Vec::<u32>::new(),
            "cite inside a (…DONE…) group must be exempt (case-insensitive)"
        );
    }

    /// Un-annotated owner cites must NOT be exempted — they have no paren
    /// containing done/cancelled.
    #[test]
    fn g_allow_cite_owner_unannotated_stays_owner() {
        // Plain owner cite with no annotation
        assert_eq!(
            extract_g_allow_owner_cites("task #1234 const-slice registry; consumer same-file"),
            vec![1234_u32],
            "plain unannotated cite must stay as owner"
        );
    }

    /// (γ)-style following paren with no done/cancelled token — must NOT exempt.
    #[test]
    fn g_allow_cite_gamma_style_stays_owner() {
        assert_eq!(
            extract_g_allow_owner_cites("task #5678 (\u{03b3}) fn-pointer blind spot"),
            vec![5678_u32],
            "(γ) following paren has no done/cancelled token — must stay owner"
        );
    }

    /// WORD-BOUNDARY negatives: words that CONTAIN `done`/`cancelled` as a
    /// substring but are NOT the token must NOT exempt (rule: match whole-word).
    #[test]
    fn g_allow_cite_word_boundary_negatives() {
        // `abandoned` contains no `done` or `cancelled` token at word boundaries
        assert_eq!(
            extract_g_allow_owner_cites("#1234 (abandoned approach)"),
            vec![1234_u32],
            "'abandoned' must NOT exempt — not a done/cancelled token"
        );
        // `undone` is NOT the token `done` (it is `undone`)
        assert_eq!(
            extract_g_allow_owner_cites("#1234 (work undone later)"),
            vec![1234_u32],
            "'undone' must NOT exempt — 'done' must be a word-boundary token"
        );
    }

    /// ';'-bounded-window guard for (a-enclosing): in a multi-cite annotation
    /// enclosed in a single paren group, a `cancelled`/`done` token in one
    /// ';'-segment must NOT exempt a live owner cite in a different segment.
    ///
    /// Shape: `(re-homed from cancelled #OLD; live owner #NEW)`
    /// — #OLD is in the segment containing `cancelled` → exempt via rule (a-enclosing)
    ///   (and also via rule (b)'s bounded window).
    /// — #NEW is in the segment AFTER the ';', which has no terminal token
    ///   → must survive as an owner cite.
    ///
    /// Without the ';' bounding, the full-group check would incorrectly see
    /// `cancelled` and exempt #NEW.
    #[test]
    fn g_allow_cite_enclosing_paren_semicolon_bounded_window() {
        let body = "(re-homed from cancelled #1111; live owner #2222)";
        let owners = extract_g_allow_owner_cites(body);
        assert!(
            !owners.contains(&1111_u32),
            "#1111 is in the cancelled segment and must be exempt; owners={owners:?}"
        );
        assert!(
            owners.contains(&2222_u32),
            "#2222 is the live owner and must NOT be exempted by cancelled in a different \
             ';'-segment; owners={owners:?}"
        );
    }

    /// Regression guards: existing lowercase `(done)`/`(done, provenance)` forms
    /// that already pass rule (a) must continue to work after the broadening.
    #[test]
    fn g_allow_cite_exempt_regression_lowercase_done() {
        // Exact old rule (a) shape — must still exempt after broadening
        assert_eq!(
            extract_g_allow_owner_cites("#2949 (done)"),
            Vec::<u32>::new(),
            "lowercase (done) must still be exempt after grammar broadening"
        );
        assert_eq!(
            extract_g_allow_owner_cites("#3843 (done, provenance)"),
            Vec::<u32>::new(),
            "lowercase (done, …) must still be exempt after grammar broadening"
        );
    }
}
