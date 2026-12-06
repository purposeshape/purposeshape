//! The §8.2 cite grammar: which `#N` and `task N` spellings in a line name a
//! task, and which are botched attempts to.
//!
//! - A CANONICAL cite is `#` plus a 1–5 digit id with a non-zero value
//!   ([`has_canonical_cite`], [`extract_cites`], [`canonical_cite_spans`],
//!   [`canonical_cite_occurrences`]).
//! - A PRD-RELATIVE `#N` (`PRD task #10`, `invariant #2`, `§7#5`) is a
//!   document-local index, not a task id, and is never canonical
//!   (`prd_relative_cite`, bounded by [`PRD_RELATIVE_MAX_ID`]).
//! - A MALFORMED cite is a botched attempt to cite a task: a Greek alias
//!   (`task δ`), a PRD-relative `task #N`, or the legacy `task-NNNN` /
//!   `task NNNN` spelling ([`has_malformed_cite`]); lane δ-C alone resolves
//!   the legacy spelling ([`legacy_task_cite_occurrences`]).
//!
//! PTODO's marker lanes, lane δ-C and PPRDSTATUS all read cites through this
//! module, so a spelling is a cite in all of them or in none. It imports only
//! the shared byte predicates of [`crate::scan_util`]; the detectors import it.
//!
//! Reference: `docs/prds/reify-audit-ptodo-detector.md` §8.2 (normative).

use crate::scan_util::is_word_byte;

/// `char`-level analogue of [`crate::scan_util::is_word_byte`] for the `\b`
/// left-boundary check in [`has_malformed_cite`] (which scans `char`s to
/// recognise Greek cites). Not a duplicate of the byte predicate — a Greek
/// cite is multibyte, so that scan cannot be expressed over bytes.
fn is_word_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// §8.2 PRD-relative families.  Which of the three registers a `#N` sits in is
/// load-bearing in exactly ONE place — [`has_malformed_cite`] — so the
/// recogniser reports the family rather than a bare boolean and the two
/// questions cannot drift apart.
///
/// "Not a canonical cite" and "a botched citation" are different claims.  Only
/// [`PrdCiteFamily::TaskCite`] spells an attempt to cite a task, so only it can
/// be MALFORMED; a `§7#5` or `invariant #2` mention is an ordinary
/// cross-reference into a document and asserts no tracking at all.  Treating
/// the latter as `malformed-cite` would DEMOTE a marker that never claimed to
/// be tracked from `untracked` (High, hard gate per §8.4) to Medium/advisory
/// purely because its text names a PRD section or row — a demotion §6.6's
/// `live ⊆ baseline` ratchet is as blind to as it is to a lost finding.  Pinned
/// by `marker_with_prd_reference_only_is_untracked`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PrdCiteFamily {
    /// Families 1 and 2 — a glued PRD-artifact namespace (`§7#5`, `T#11`,
    /// `OQ#1`) or a spaced PRD-local noun (`invariant #2`, `rows #1`,
    /// `design decision #5`).  A cross-reference INTO a document.
    Reference,
    /// Family 3 — `task(s) #N`.  The one register whose spelling is a citation
    /// attempt, and therefore the one that can be malformed.
    TaskCite,
}

/// §8.2 upper bound on a PRD-relative `#N`: a document-local index is small.
/// Governs all three families via the single early return in
/// [`prd_relative_cite_family`], so a family added later inherits it.
///
/// Named rather than inlined so the recogniser and the premise check that
/// justifies its accepted loss (`prd_relative_bound_covers_only_terminal_task_ids`)
/// cannot drift apart.  The 99/100 STEP itself is pinned with literals in
/// `prd_relative_cite_positives`/`_negatives`, deliberately independent of this
/// const, so widening the bound reds those tests instead of moving silently.
pub(crate) const PRD_RELATIVE_MAX_ID: u32 = 99;

/// §8.2 PRD-relative index: `Some(family)` when the `#` at `cite_start` (with
/// parsed value `id`) names an index INSIDE a PRD document — a task/invariant/
/// row/open-question number local to some `docs/prds/**` file — rather than a
/// canonical task id.  Inspects ONLY the bytes to the LEFT of the `#`.
///
/// CLAUDE.md's TODO-citation convention already bans this register
/// ("PRD-relative indices (`task-5`) … resolve to `malformed-cite`"); this is
/// the recogniser that implements it for the `#N` spelling.  Three families:
///
/// 1. **Glued PRD-artifact namespace** — `§7#5`, or an uppercase artifact
///    abbreviation (`OQ`/`DD`/`Q`/`T`) with a left word boundary, so an
///    identifier merely ENDING in one of those letters (`ELEMENT#3`) does not
///    match.
/// 2. **Spaced PRD-local noun** — exactly one space between the `#` and an
///    `invariant(s)` / `row(s)` / `boundary` / `open-question` /
///    `design_decision` token, or the two-word `design decision` (matched by
///    its own arm, since `decision` alone is not PRD-local).  Both spellings
///    of the last are live PRD idioms and both are pinned by
///    `prd_relative_cite_positives`.
/// 3. **`task(s)`** — exactly one space between the `#` and a `task`/`tasks`
///    token.  This is the only family that reports
///    [`PrdCiteFamily::TaskCite`]; the other two report
///    [`PrdCiteFamily::Reference`].
///
/// The following properties are load-bearing; each is stated in the code below
/// and pinned by a test. Deliberately uncounted — a count in the prose drifts
/// the moment a bullet is added. Corpus measurements, the enumerated
/// alternatives and the adoption ruling are owned by **PRD §8.2 / §16 Row 2**;
/// only the decisions a reader must not silently break are restated here:
///
/// - **The `id <= 99` bound is UNIFORM across all three families**, applied
///   once as an early return rather than per family. It is a property of the
///   PRD-relative REGISTER — a document-local index is small — not of the
///   `task` noun, so a fourth family added later inherits it. It keys on DIGIT
///   COUNT, not on a `PRD` left-context window, because a window measurably
///   fails in BOTH directions. Pinned by `prd_relative_cite_negatives`,
///   including the 99/100 boundary itself.
/// - **The bound DOES overlap the real id space; that loss is accepted, and the
///   premise making it acceptable is CHECKED rather than dated.** Every
///   task id inside the bound is terminal, and the range is CLOSED (ids are
///   allocated monotonically upward and the head is far past the bound), so a
///   covered `task #42` cite could only ever have been an `orphaned` finding.
///   That first half is a claim about TASK-STORE STATE, not about this code, so
///   the on-demand `prd_relative_bound_covers_only_terminal_task_ids`
///   re-establishes it against the live task statuses instead of trusting a
///   dated comment.
/// - **An UNBOUNDED family is fail-DANGEROUS in the one direction §6.6's
///   ratchet cannot see.** A real task id in family-2 register
///   (`invariant #5238`, `done`) is either DOWNGRADED to the Medium advisory
///   `malformed-cite` or ERASED outright in the cite-anchored δ-B lane, purely
///   on which noun precedes the `#` — and `live ⊆ baseline` catches a GAINED
///   finding, never a LOST one. Pinned by
///   `prd_relative_families_are_digit_bounded_end_to_end`.
/// - **Classification is per-`#N`-OCCURRENCE, never per-line.** Live lines
///   carry both idioms at once, so a per-line verdict would either drop a real
///   cite or resurrect a PRD-relative one. Pinned by
///   `prd_relative_cite_is_per_occurrence_not_per_line`.
///
/// Widening the family list is gated by §14/§16's methodology: a fresh
/// live-corpus enumeration, a hand-inspected FP count and a dated §16 row.
///
/// The G-allow owner-cite lane's own narrower `PRD `-immediately-left check
/// (`ptodo::is_g_allow_cite_exempt` rule (c)) is deliberately NOT refactored to
/// delegate here: it is a decoupled lane with its own `g-allow-orphaned`
/// baseline exposure, and `ptodo::extract_g_allow_owner_cites` never calls
/// [`extract_cites`], so widening it would silently change which owner cites
/// are exempt. Pinned by the `extract_g_allow_owner_cites_*` tests.
fn prd_relative_cite_family(bytes: &[u8], cite_start: usize, id: u32) -> Option<PrdCiteFamily> {
    // The shared digit bound, applied ONCE for all three families — see the
    // "UNIFORM" and "fail-DANGEROUS" paragraphs above.  Placed here rather than
    // inside a family arm so a family added later cannot forget it.
    if id > PRD_RELATIVE_MAX_ID {
        return None;
    }

    /// The token alphabet for the spaced-noun families:
    /// [`crate::scan_util::is_word_byte`] plus `-`, so a hyphenated PRD noun
    /// (`open-question`) is read as ONE token.
    fn is_token_byte(b: u8) -> bool {
        is_word_byte(b) || b == b'-'
    }

    /// The whole token ending at `end` (exclusive), scanning left over
    /// [`is_token_byte`].  Returns the token slice and its start offset; the
    /// token is empty when `end` is preceded by a non-token byte.
    fn token_before(bytes: &[u8], end: usize) -> (&[u8], usize) {
        let mut s = end;
        while s > 0 && is_token_byte(bytes[s - 1]) {
            s -= 1;
        }
        (&bytes[s..end], s)
    }

    let left = &bytes[..cite_start];

    // ---- family 1: glued PRD-artifact namespace ------------------------
    // `§<digits/dots>#N` — scan back over the section number, then require the
    // section sign itself (U+00A7 = 0xC2 0xA7).
    let mut s = left.len();
    while s > 0 && (left[s - 1].is_ascii_digit() || left[s - 1] == b'.') {
        s -= 1;
    }
    if s >= 2 && left[s - 2] == 0xC2 && left[s - 1] == 0xA7 {
        return Some(PrdCiteFamily::Reference);
    }
    // `OQ#N` / `DD#N` / `Q#N` / `T#N` — an uppercase artifact abbreviation with
    // a left word boundary.  All candidates are tried: `OQ#1` would fail the
    // boundary check as `Q` (preceded by the word byte `O`) yet passes as `OQ`.
    for abbrev in [b"OQ".as_slice(), b"DD".as_slice(), b"Q".as_slice(), b"T".as_slice()] {
        if let Some(head) = left.strip_suffix(abbrev)
            && head.last().is_none_or(|&b| !is_word_byte(b))
        {
            return Some(PrdCiteFamily::Reference);
        }
    }

    // ---- families 2 and 3: exactly one space, then a PRD-local noun -----
    // "Exactly one space" is the conservative reading: a wider separator rule
    // would classify MORE cites as PRD-relative, and every such classification
    // suppresses a cite, so the narrow form is the fail-safe direction.
    if left.last() != Some(&b' ') || (left.len() >= 2 && left[left.len() - 2] == b' ') {
        return None;
    }
    let (token, token_start) = token_before(left, left.len() - 1);

    // Family 3 is matched FIRST and kept in its own table, because it is the
    // one register that spells a citation ATTEMPT — see [`PrdCiteFamily`].
    // It is safe under the shared bound only because of the hoisted `id > 99`
    // early return at the top of this fn, which is not re-spelled per family.
    if [b"task".as_slice(), b"tasks".as_slice()]
        .iter()
        .any(|n| token.eq_ignore_ascii_case(n))
    {
        return Some(PrdCiteFamily::TaskCite);
    }

    // Family 2's noun table.  Compared on the raw bytes (`eq_ignore_ascii_case`)
    // rather than via a lowercased `String`, so classifying a cite allocates
    // nothing — the `decision` arm below always did this, and the two halves
    // now agree.  `design_decision` is the snake_case spelling of the two-word
    // `design decision` handled by that arm; both are live PRD idioms.
    const PRD_LOCAL_NOUNS: [&[u8]; 7] = [
        b"invariant",
        b"invariants",
        b"row",
        b"rows",
        b"boundary",
        b"open-question",
        b"design_decision",
    ];
    if PRD_LOCAL_NOUNS.iter().any(|n| token.eq_ignore_ascii_case(n)) {
        return Some(PrdCiteFamily::Reference);
    }
    // `design decision #5` — the bare noun `decision` is only PRD-local when
    // `design` immediately qualifies it (one space, as above).
    (token.eq_ignore_ascii_case(b"decision")
        && token_start > 0
        && left[token_start - 1] == b' '
        && token_before(left, token_start - 1)
            .0
            .eq_ignore_ascii_case(b"design"))
    .then_some(PrdCiteFamily::Reference)
}

/// §8.2 boolean face of [`prd_relative_cite_family`]: `true` when the `#N` is
/// PRD-relative in ANY family.
///
/// This is the right question for the two halves of canonical-cite recognition
/// ([`has_canonical_cite`] / [`extract_cites`]) — a `#N` in any of the three
/// registers names a position inside a document, so none of them can anchor
/// tracking.  [`has_malformed_cite`] deliberately asks the NARROWER question;
/// see [`PrdCiteFamily`].
fn prd_relative_cite(bytes: &[u8], cite_start: usize, id: u32) -> bool {
    prd_relative_cite_family(bytes, cite_start, id).is_some()
}

/// The scan loop behind both §8.2 cite spellings ([`cite_occurrences`],
/// [`legacy_task_cite_occurrences`]): every position where `cite_at` matches,
/// as `(head, end, id)` in source order. A match resumes the scan at its `end`;
/// a miss advances one byte.
fn occurrences_by<'a>(
    bytes: &'a [u8],
    cite_at: impl Fn(&[u8], usize) -> Option<(usize, u32)> + 'a,
) -> impl Iterator<Item = (usize, usize, u32)> + 'a {
    let mut i = 0;
    std::iter::from_fn(move || {
        while i < bytes.len() {
            let head = i;
            i += 1;
            if let Some((end, id)) = cite_at(bytes, head) {
                i = end;
                return Some((head, end, id));
            }
        }
        None
    })
}

/// §8.2 cite occurrences — the SINGLE `#`+digit-run scanner. Yields
/// `(head, end, id)` for every numerically well-formed cite on the line, in
/// source order: `head` the byte offset of the `#`, `end` one past the last
/// digit — the [`occurrences_by`] span shape [`legacy_task_cite_occurrences`]
/// shares.
///
/// [`has_canonical_cite`], [`extract_cites`] (both via
/// [`canonical_cite_occurrences`]) and [`has_malformed_cite`]'s `#N` pass are
/// all expressed over this one iterator, and the id after the `#` is read by
/// [`digit_run_id`], so the grammar they share holds by CONSTRUCTION. It was
/// previously three hand-rolled copies required to stay lock-step by three doc
/// comments, which is a promise rather than a guarantee. The three callers now
/// differ in exactly one thing: what each does with a [`prd_relative_cite`]
/// occurrence — skip it, drop it, or report it.
///
/// A malformed run (a bare `#`, `#abc`, `#123456`) advances one byte, so a
/// `#N` immediately after it is still seen.
///
/// The G-allow owner-cite lane deliberately does NOT scan through here — see
/// `ptodo::extract_g_allow_owner_cites`, which carries its own exemption grammar.
fn cite_occurrences(line: &str) -> impl Iterator<Item = (usize, usize, u32)> + '_ {
    occurrences_by(line.as_bytes(), |bytes, head| {
        (bytes[head] == b'#')
            .then(|| digit_run_id(bytes, head + 1))
            .flatten()
    })
}

/// §8.2 task-id digit run — the ONE id grammar behind both cite spellings
/// ([`cite_occurrences`]' `#N`, [`legacy_task_cite_at`]'s `task N`). The
/// maximal ASCII digit run starting at `start`, as `(end, id)`, when it is
/// 1..=5 digits long and its value is ≥1: a 6-digit number is *not* matched on
/// its 5-digit prefix, and `0`/`00` is not a task id (ids start at 1). Each
/// spelling adds its own boundary rules around the run, never inside it.
fn digit_run_id(bytes: &[u8], start: usize) -> Option<(usize, u32)> {
    let len = bytes
        .get(start..)?
        .iter()
        .take_while(|b| b.is_ascii_digit())
        .count();
    if !(1..=5).contains(&len) {
        return None;
    }
    let end = start + len;
    let id = bytes[start..end]
        .iter()
        .fold(0u32, |acc, &d| acc * 10 + u32::from(d - b'0'));
    (id >= 1).then_some((end, id))
}

/// §8.2 canonical cite spans: every [`cite_occurrences`] cite (`#` + a
/// [`digit_run_id`]) that is NOT a PRD-relative index, yielded as
/// `(head, end, id)` in source order.
///
/// A `#N` that [`prd_relative_cite`] recognises names a position inside a PRD
/// document, not a task, so it cannot anchor tracking. The filter is applied
/// per-OCCURRENCE, so a line carrying both idioms still yields the genuine
/// cite. This is the ONE definition of a canonical task cite, shared by
/// [`canonical_cite_occurrences`] and lane δ-C's `ptodo::promise_owner_cites`,
/// which needs the whole span to read the text on both sides of the cite.
pub(crate) fn canonical_cite_spans(line: &str) -> impl Iterator<Item = (usize, usize, u32)> + '_ {
    cite_occurrences(line).filter(|&(head, _, id)| !prd_relative_cite(line.as_bytes(), head, id))
}

/// [`canonical_cite_spans`] as `(byte_offset_of_the_hash, id)`, for
/// [`has_canonical_cite`], [`extract_cites`] and PPRDSTATUS's cite lane, which
/// needs the offset to find the cite's adjacent status parenthetical.
pub(crate) fn canonical_cite_occurrences(line: &str) -> impl Iterator<Item = (usize, u32)> + '_ {
    canonical_cite_spans(line).map(|(head, _, id)| (head, id))
}

/// §8.2 canonical citation: `true` when the line carries at least one
/// [`canonical_cite_occurrences`] cite. An all-PRD-relative (or all-zero) line
/// falls through to the structural `untracked` / `malformed-cite`
/// classification.
pub(crate) fn has_canonical_cite(line: &str) -> bool {
    canonical_cite_occurrences(line).next().is_some()
}

/// §8.2 cite extraction (β liveness lane): every canonical id on the line, in
/// source order.
///
/// Expressed over [`canonical_cite_occurrences`], like [`has_canonical_cite`],
/// so the two are lock-step by construction: a cite that is not canonical is
/// also not extracted.
pub(crate) fn extract_cites(line: &str) -> Vec<u32> {
    canonical_cite_occurrences(line).map(|(_, id)| id).collect()
}

/// `true` when `c` is a Greek-block letter (U+0370..=U+03FF) — the banned
/// Greek-cite alphabet (`task δ`, `task α`).
fn is_greek(c: char) -> bool {
    ('\u{0370}'..='\u{03FF}').contains(&c)
}

/// §8.2/§6.4 malformed citation: the case-insensitive token `task` immediately
/// followed — after an optional single space — by a Greek letter, OR
/// `task-`/`task_`/`task `+ ASCII digit (legacy forms), OR a `task(s) #N`
/// sitting in PRD-relative left-context ([`PrdCiteFamily::TaskCite`]). Banned
/// from day one; δ migrates valid cites to canonical `#NNNN`.
///
/// The `#N` register DELEGATES to [`prd_relative_cite_family`] rather than
/// re-spelling its families, so this half of the §8.2 grammar cannot drift from
/// the [`has_canonical_cite`] / [`extract_cites`] half. Without it, a marker
/// line whose only cite is `task #N` loses its anchor and collapses into
/// `untracked`, which §8.4 rates High (hard gate) where a malformed cite is
/// Medium (advisory) — over-reporting an author who cited imprecisely.
///
/// **The delegation is deliberately NARROWER than `has_canonical_cite`'s**: it
/// accepts only [`PrdCiteFamily::TaskCite`], never [`PrdCiteFamily::Reference`].
/// A `§7#5` / `invariant #2` mention makes the `#N` unusable as an anchor (so
/// canonical-cite recognition must reject it) without being a citation attempt
/// (so it must not soften the verdict).
///
/// **The `#N` pass is SELF-SUFFICIENT, not precondition-dependent** — see the
/// comment on its second conjunct below.
///
/// The `#N` register is scanned in a SEPARATE pass from the `char` loop: the
/// Greek arm needs `char` indices (Greek letters are multi-byte) while
/// [`prd_relative_cite`] takes a byte offset. Both passes are O(n) per line.
///
/// `ptodo::is_g_allow_cite_exempt` rule (c) and
/// `ptodo::extract_g_allow_owner_cites` are deliberately NOT
/// refactored to delegate here — see
/// [`prd_relative_cite_family`]'s rustdoc for why that lane stays decoupled.
pub(crate) fn has_malformed_cite(line: &str) -> bool {
    // Pass 1 (§8.2 `task(s) #N` register): the shared [`cite_occurrences`]
    // scan, with the verdict INVERTED relative to `has_canonical_cite` — the
    // line is malformed when ANY occurrence lands in `task(s)` left-context
    // AND no occurrence on the line is a genuine cite.
    //
    // The second conjunct is what makes this pass SELF-SUFFICIENT rather than
    // dependent on a caller-side precondition. Arm (3) happens to consult this
    // fn only after `has_canonical_cite` returned false, but nothing encodes
    // that, and on a line carrying both idioms (`// TODO: see #4553; supersedes
    // PRD task #10`) the unguarded form would DEMOTE a properly-tracked marker
    // to the Medium advisory — the LOST direction §6.6's subset ratchet is blind
    // to. A `debug_assert!` cannot express it: `malformed_cite_*` legitimately
    // calls this fn on canonically-cited lines. Short-circuit order keeps the
    // extra scan off the hot path. Pinned by
    // `malformed_cite_prd_relative_is_self_sufficient`.
    //
    // `Reference` occurrences are deliberately NOT accepted here — see this
    // fn's rustdoc and [`PrdCiteFamily`].
    let bytes = line.as_bytes();
    if cite_occurrences(line)
        .any(|(at, _, id)| prd_relative_cite_family(bytes, at, id) == Some(PrdCiteFamily::TaskCite))
        && !has_canonical_cite(line)
    {
        return true;
    }

    // Pass 2 (Greek + legacy `task-N`/`task_N`/`task N` registers), unchanged.
    let chars: Vec<char> = line.chars().collect();
    let n = chars.len();
    let mut i = 0;
    while i + 4 <= n {
        let is_task = chars[i].eq_ignore_ascii_case(&'t')
            && chars[i + 1].eq_ignore_ascii_case(&'a')
            && chars[i + 2].eq_ignore_ascii_case(&'s')
            && chars[i + 3].eq_ignore_ascii_case(&'k');
        // Require a left word boundary so an embedded `task` (e.g. the one
        // inside `multitask 5`) is not misread as a malformed cite — mirrors
        // the `\b` logic in `find_comment_marker`.
        let left_ok = i == 0 || !is_word_char(chars[i - 1]);
        if is_task && left_ok {
            let after = i + 4;
            if after < n {
                let c = chars[after];
                // Greek immediately after `task`.
                if is_greek(c) {
                    return true;
                }
                // Digit form: `task` + (`-` | `_` | ` `) + ASCII digit.
                if (c == '-' || c == '_' || c == ' ')
                    && after + 1 < n
                    && chars[after + 1].is_ascii_digit()
                {
                    return true;
                }
                // Greek after a single space: `task δ`.
                if c == ' ' && after + 1 < n && is_greek(chars[after + 1]) {
                    return true;
                }
            }
        }
        i += 1;
    }
    false
}

/// §8.2 legacy `task NNNN` spelling as a RESOLVABLE cite: every `task N`,
/// `task-N`, `task_N` or `tasks N` (case-insensitive, word-bounded on both
/// sides, `N` per [`digit_run_id`]), yielded as `(head, end, id)` in source order —
/// `head` the byte offset of the `t`, `end` one past the last digit. Consumed
/// only by lane δ-C (PRD §8.2, §21).
///
/// [`has_malformed_cite`]'s pass 2 is the deliberately BROADER recogniser of a
/// citation ATTEMPT (any digit, no right boundary, no length cap) and stays
/// separate, so the marker lanes' `malformed-cite` verdicts are unaffected by
/// this stricter contract.
pub(crate) fn legacy_task_cite_occurrences(line: &str) -> impl Iterator<Item = (usize, usize, u32)> + '_ {
    occurrences_by(line.as_bytes(), legacy_task_cite_at)
}

/// The legacy cite starting exactly at `head`, as `(end, id)`; see
/// [`legacy_task_cite_occurrences`] for the grammar. Byte-level, so it never
/// slices inside a multi-byte character.
fn legacy_task_cite_at(bytes: &[u8], head: usize) -> Option<(usize, u32)> {
    if head > 0 && is_word_byte(bytes[head - 1]) {
        return None;
    }
    let mut sep = head + 4;
    if !bytes.get(head..sep)?.eq_ignore_ascii_case(b"task") {
        return None;
    }
    if bytes
        .get(sep)
        .is_some_and(|b| b.eq_ignore_ascii_case(&b's'))
    {
        sep += 1;
    }
    if !matches!(bytes.get(sep), Some(b' ' | b'-' | b'_')) {
        return None;
    }
    let (end, id) = digit_run_id(bytes, sep + 1)?;
    (!bytes.get(end).is_some_and(|&b| is_word_byte(b))).then_some((end, id))
}

#[cfg(test)]
mod tests {
    use super::*;

    // -------------------------------------------------------------------
    // §8.2 citation resolution — canonical `#NNNN`
    // -------------------------------------------------------------------

    #[test]
    fn canonical_cite_positives() {
        assert!(has_canonical_cite("// TODO(#42): x"));
        assert!(has_canonical_cite("see #4553"));
        assert!(has_canonical_cite("#1"));
        assert!(has_canonical_cite("#12345 five digits"));
    }

    #[test]
    fn canonical_cite_negatives() {
        assert!(!has_canonical_cite("bare # alone"));
        assert!(!has_canonical_cite("#abc not digits"));
        // 6-digit run exceeds the 1..=5 window — not a 5-digit prefix match.
        assert!(!has_canonical_cite("#123456 six digits"));
        // Space between `#` and digits.
        assert!(!has_canonical_cite("# 42"));
        // All-zero runs (`#0`, `#00`) are not valid task ids (ids start at 1).
        assert!(!has_canonical_cite("// TODO(#0): x"));
        assert!(!has_canonical_cite("see #00 here"));
    }

    // -------------------------------------------------------------------
    // §8.2 cite extraction (β liveness lane) — `extract_cites`
    // -------------------------------------------------------------------

    #[test]
    fn extract_cites_collects_all_canonical_ids() {
        // A single parenthesised cite.
        assert_eq!(extract_cites("// TODO(#42): x"), vec![42]);
        // Multiple bare cites in source order.
        assert_eq!(extract_cites("see #1 and #200"), vec![1, 200]);
        // Leading zeros are tolerated as long as the value is ≥1 (`#007` → 7).
        assert_eq!(extract_cites("// TODO(#007): x"), vec![7]);
    }

    #[test]
    fn extract_cites_rejects_non_cites() {
        // `#` followed by non-digits → no cite.
        assert_eq!(extract_cites("#abc"), Vec::<u32>::new());
        // A bare `#` at line end → no cite.
        assert_eq!(extract_cites("bare #"), Vec::<u32>::new());
        // A 6-digit run exceeds the 1..=5 window (consistent with
        // has_canonical_cite) → no cite (not a 5-digit prefix match).
        assert_eq!(extract_cites("#123456"), Vec::<u32>::new());
        // An all-zero run is not a valid task id (ids start at 1) → no cite, so
        // `#0` falls through to the structural `untracked` classification.
        assert_eq!(extract_cites("#0"), Vec::<u32>::new());
        assert_eq!(extract_cites("// TODO(#00): x"), Vec::<u32>::new());
    }

    #[test]
    fn canonical_cite_spans_run_from_hash_through_last_digit() {
        let line = "// see #4553, #007 and #123456; PRD task #10";
        let (h1, e1) = span_of(line, "#4553");
        let (h2, e2) = span_of(line, "#007");
        assert_eq!(
            canonical_cite_spans(line).collect::<Vec<_>>(),
            vec![(h1, e1, 4553), (h2, e2, 7)]
        );
    }

    // -------------------------------------------------------------------
    // §8.2 PRD-relative indices — the non-canonical `#N` register
    //
    // A PRD-relative `#N` (`PRD task #10`, `invariant #2`, `§7#5`) names an
    // index INSIDE a PRD document, not a task id.  CLAUDE.md's TODO-citation
    // convention already rules these out ("PRD-relative indices … resolve to
    // `malformed-cite`"); these tests pin that the shared cite grammar
    // implements it.  Measured basis for the population and the digit bound
    // lives on `prd_relative_cite`.
    // -------------------------------------------------------------------

    /// Every measured PRD-relative form must be invisible to BOTH halves of the
    /// cite grammar — `has_canonical_cite` false AND `extract_cites` empty —
    /// because the two are required to stay lock-step.
    ///
    /// The first six are the class-(b) false positives lane δ-B would otherwise
    /// report at High `orphaned` (all three ids resolve to REAL `done` tasks, so
    /// each spuriously orphans); they are pinned VERBATIM from the live corpus.
    /// The remainder are the sibling forms found by the same catalogue sweep.
    #[test]
    fn prd_relative_cite_positives() {
        let lines = [
            // ---- class (b), verbatim from the live corpus ----
            // crates/reify-stdlib/src/fea.rs
            "/// Diagnostic emission is deferred to PRD task #10 (Diagnostic mapping for",
            // crates/reify-stdlib/src/fea.rs
            "/// Diagnostic emission is deferred to PRD task #10.",
            // crates/reify-stdlib/src/fea.rs
            "///    is deferred to PRD task #10 (Diagnostic mapping for multi-case-",
            // crates/reify-stdlib/src/fea.rs
            "// Empty Map → Undef. Diagnostic emission deferred to PRD task #10",
            // crates/reify-solver-elastic/src/boundary/dirichlet.rs
            "/// a uniaxial-stretch scenario is deferred to the downstream PRD task #12",
            // crates/reify-eval/src/geometry_ops.rs
            "//   is not yet a hydrated Value::GeometryHandle (PRD invariant #2:",
            // ---- sibling forms from the catalogue re-sweep ----
            // Bare `invariant #N` needs no `PRD` token — all 52 repo-wide
            // occurrences are single-digit PRD-local (engine_build.rs).
            "///    `topology_attribute_table` debug_assert (invariant #4) never runs.",
            "//! …) — all §7 rows #1 pinned end-to-end.",
            // Glued PRD-artifact namespaces (`§X#N`, `Q#N`, `OQ#N`, `DD#N`, `T#N`).
            "//! Step 3 tests: §7#5 positive path + all-three-kind parity + non-regression.",
            "    // Repeatable per PRD §11 Open Q#4: each --purpose occurrence is one",
            "/// returns a VALUE (Type::Feature), not a Selector — PRD D1 OQ#1.",
            "/// subprocess (never FFI, PRD DD#4), composes a deterministic settings profile,",
            "//! consumer (PRD T#11). Output is a [`crate::assembly::ElementStiffness`]",
            // Spaced PRD-local nouns.
            "//!   task μ (PRD §10 open-question #2).",
            "//! lib.rs (see task 2035 design decision #5): both are used only by",
            "// PRD docs/prds/v0_6/stdlib-namespace.md §7 boundary #3. The observable the PRD",
            // Plural `tasks` under the ≤ 99 bound.
            "/// until PRD tasks #10 land the engine",
            // The snake_case spelling of the family-2 `design decision` noun,
            // which the two-word case above does NOT exercise (that one is
            // matched by the trailing `decision`-qualified-by-`design` arm,
            // this one by the noun table itself).
            "/// see design_decision #5 for the landed shape",
            // The digit bound's own boundary, inclusive side: `#99` is the
            // largest id the recogniser suppresses.  Its `#100` mirror is in
            // `prd_relative_cite_negatives`.
            "/// deferred to PRD task #99 (the last id inside the bound)",
        ];
        for line in lines {
            assert!(
                !has_canonical_cite(line),
                "PRD-relative index must not be a canonical cite: {line}"
            );
            assert_eq!(
                extract_cites(line),
                Vec::<u32>::new(),
                "PRD-relative index must extract no ids: {line}"
            );
        }
    }

    /// The mirror image: the rule must not suppress a single GENUINE cite.
    /// Corpus-derived shapes plus synthetic four-digit controls — the
    /// `#4553` family below is deliberately synthetic, because family 1 has
    /// ZERO live four-digit exposure and pinning it is what makes the bound a
    /// property rather than luck.
    ///
    /// Provenance comments name a FILE, never a line: nothing verifies a line
    /// number here, and this test already caught one rotting (the
    /// `detectors.rs` entry, whose prose this branch itself rewrote).
    #[test]
    fn prd_relative_cite_negatives() {
        let cases: &[(&str, u32)] = &[
            // crates/reify-compute-contract/src/elastic_result.rs
            ("/// The `.ri` / gate exposure is deferred to consumer task #3787.", 3787),
            // crates/reify-core/src/diagnostics.rs
            ("/// — that wiring is blocked on VolumeMesh realization (task #2947), mirroring", 2947),
            // crates/reify-eval/src/compute_targets/elastic_static.rs
            ("/// resolution (deferred to P2 / task #4092): reads each support's raw", 4092),
            // crates/reify-eval/src/engine_build.rs
            ("/// deferred to task ζ (#3437, Manifold execute arm) + new cross-kernel", 3437),
            // crates/reify-eval/src/detectors.rs — the class-(c) line this
            // branch truth-corrected, quoted at its CURRENT text ("resolved
            // by", not the pre-fix "deferred to"). The correction changed the
            // prose, never the citation, which is what this case asserts.
            ("// comment for that drift-risk trade-off (resolved by task μ, #5062).", 5062),
            // crates/reify-eval/src/engine_edit.rs
            ("//      not yet in any `diff_*` helper (tracked by #4686);", 4686),
            // The three-digit legacy ids that must survive the `task #N ≤ 99`
            // guard — the only genuine sub-4-digit `task #N` cites in the repo.
            // crates/reify-compiler/src/stdlib_loader.rs
            ("        // Reconstruction of lost work from task #333 per PRD §Slice B.", 333),
            // crates/reify-lsp/tests/incremental_eval_benchmark.rs
            ("//! Re-establishes the deliverable from task #479 that was lost when commit 00a86da53", 479),
            // crates/reify-expr/tests/field_eval_tests.rs
            ("/// where inner_field is None (a separate task #630 adds FieldSourceKind::Gradient", 630),
            // The digit bound's own boundary, exclusive side.  `#99` (its
            // mirror in `prd_relative_cite_positives`) is suppressed and `#100`
            // is not: the single most load-bearing constant in the recogniser,
            // pinned at the step rather than only at 2-vs-3 digits.
            ("/// deferred to PRD task #100 (the first id outside the bound)", 100),
            // ---- the digit bound must be UNIFORM across all three families ----
            // The one tracked line repo-wide that puts a REAL task id in
            // family-2 register: `git grep -nE '(invariants?|rows?|boundary)
            // #[0-9]{3,}'` over ALL tracked files returns exactly this hit, and
            // #5238 is `done` — terminal — and owns that very file.  An
            // unbounded family does not merely mute such a cite: it DOWNGRADES
            // a High `orphaned` finding on a marker line and ERASES the
            // candidate outright on a δ-B one, both invisible to §6.6 — so the
            // bound has to be pinned here.
            // crates/reify-eval/tests/engine_eval_commit_migration.rs
            ("/// This is the invariant #5238 nearly lost: both let evaluators used to emit", 5238),
            // Synthetic four-digit forms for every family that carried no
            // bound of its own.  Family 1 has ZERO live four-digit exposure
            // (measure with the detector's own allowlisted crate excluded —
            // `':!crates/reify-audit/*'` — or the five lines directly below
            // match their own sweep), so pinning it here is what makes the
            // shape a PROPERTY rather than luck.  Method and counts: PRD §16
            // Row 2.
            ("//! superseded by §7#4553 in the ratchet", 4553),
            ("//! superseded by T#4553 in the ratchet", 4553),
            ("//! superseded by Q#4553 in the ratchet", 4553),
            ("//! superseded by OQ#4553 in the ratchet", 4553),
            ("//! superseded by DD#4553 in the ratchet", 4553),
            // Family 2 — every spaced PRD-local noun, four-digit.
            ("/// see row #4553 for the landed shape", 4553),
            ("/// see rows #4553 for the landed shape", 4553),
            ("/// see boundary #4553 for the landed shape", 4553),
            ("/// see open-question #4553 for the landed shape", 4553),
            ("/// see design decision #4553 for the landed shape", 4553),
        ];
        for (line, id) in cases {
            assert!(
                has_canonical_cite(line),
                "genuine cite must stay canonical: {line}"
            );
            assert_eq!(extract_cites(line), vec![*id], "genuine cite id: {line}");
        }
    }

    /// Classification is per-`#N`-OCCURRENCE, never per-line: six live lines
    /// carry BOTH idioms, so a per-line verdict would either lose a real cite or
    /// resurrect a PRD-relative one.
    #[test]
    fn prd_relative_cite_is_per_occurrence_not_per_line() {
        // crates/reify-mesh-morph/src/eligibility.rs
        let co_cite = "/// visibility scheme (PRD task #11, task #2948) maintain separate counters";
        assert!(has_canonical_cite(co_cite));
        assert_eq!(extract_cites(co_cite), vec![2948]);
        // crates/reify-mesh-morph/tests/chain_degradation.rs
        let provenance = "//! Provenance: task #2951 (PRD task #14).";
        assert!(has_canonical_cite(provenance));
        assert_eq!(extract_cites(provenance), vec![2951]);
    }

    // -------------------------------------------------------------------
    // §8.2/§6.4 malformed citations — Greek / PRD-relative / legacy
    // -------------------------------------------------------------------

    #[test]
    fn malformed_cite_positives() {
        assert!(has_malformed_cite("// TODO(task δ): migrate")); // Greek
        assert!(has_malformed_cite("tracked in task α")); // Greek, no space-after-paren
        assert!(has_malformed_cite("// TODO(task-5): later")); // PRD-relative
        assert!(has_malformed_cite("// TODO: see task 4553")); // legacy space form
        assert!(has_malformed_cite("// TODO: see task_4553")); // legacy underscore form
    }

    #[test]
    fn malformed_cite_negatives() {
        // Canonical-only line must not be reported malformed (no `task` token).
        assert!(!has_malformed_cite("// TODO(#4553): migrate"));
        // Ordinary prose, no task+cite shape.
        assert!(!has_malformed_cite("the multitasking scheduler runs"));
        // A bare canonical cite.
        assert!(!has_malformed_cite("resolved in #4553"));
        // `task` embedded in a larger word (no left boundary) must NOT match,
        // even when followed by a separator + digit (`multitask 5`).
        assert!(!has_malformed_cite("// TODO: schedule multitask 5 jobs"));
    }

    /// A PRD-relative `task(s) #N` on a REAL marker line is a banned citation
    /// form — the behaviour CLAUDE.md's TODO-citation convention already
    /// mandates ("PRD-relative indices … resolve to `malformed-cite`") and
    /// which §8.2's grammar missed for the `#N` spelling.
    ///
    /// The two OTHER families are the negative half, and the asymmetry is
    /// deliberate: `§7#5` / `invariant #2` are cross-references into a
    /// document, not citation attempts, so a marker carrying one and nothing
    /// else never claimed to be tracked and must stay `untracked` (High) rather
    /// than soften to the Medium advisory merely because its prose names a PRD
    /// section.  See [`PrdCiteFamily`]; the end-to-end disposition is pinned by
    /// `marker_with_prd_reference_only_is_untracked`.
    ///
    /// Every line here is a lone PRD-relative cite: a marker whose `#N` is NOT
    /// in PRD-relative context (`// TODO(#10): …`) is `Cited` at arm (3) and
    /// never consults this fn at all, so pinning such a line here would assert
    /// a state the detector cannot reach.
    ///
    /// **Vacuous on the live corpus today, deliberately.** A sweep of every
    /// marker-lane line (`#[ignore]`, TODO/FIXME/HACK, stub macro, δ-A) found
    /// ZERO carrying a PRD-relative-shaped cite, under both a narrow and the
    /// full rule.  That is why this arm is pinned hermetically here rather than
    /// by a corpus assertion — and it is also why this change adds no new
    /// `malformed-cite` finding to the live corpus.
    #[test]
    fn malformed_cite_prd_relative() {
        // Family 3 — `task #N` under the ≤ 99 digit bound, the only register
        // that spells a citation attempt.
        assert!(has_malformed_cite("// TODO: wire the diagnostic per PRD task #10"));
        assert!(has_malformed_cite("// FIXME: subsumed by PRD tasks #12"));
        // Family 2 — a spaced PRD-local noun. NOT a citation attempt.
        assert!(!has_malformed_cite("// FIXME: blocked on PRD invariant #2"));
        // Family 1 — a glued PRD-artifact namespace. NOT a citation attempt.
        assert!(!has_malformed_cite("// HACK: see §7#5"));
        assert!(!has_malformed_cite("// HACK: see OQ#1"));
        // Mirror image: a genuine cite is NOT malformed, and neither are the
        // three-digit legacy ids the digit bound has to let through.
        assert!(!has_malformed_cite("// TODO(#4092): real task"));
        assert!(!has_malformed_cite(
            "        // Reconstruction of lost work from task #333 per PRD §Slice B."
        ));
        assert!(!has_malformed_cite(
            "//! Re-establishes the deliverable from task #479 that was lost when commit 00a86da53"
        ));
        assert!(!has_malformed_cite(
            "/// where inner_field is None (a separate task #630 adds FieldSourceKind::Gradient"
        ));
    }

    // -------------------------------------------------------------------
    // §8.2 legacy `task NNNN` spelling as a resolvable cite (lane δ-C)
    // -------------------------------------------------------------------

    /// The `(head, end)` byte span of `needle`'s first occurrence in `line`,
    /// so the expected offsets below are exact without being hand-counted.
    fn span_of(line: &str, needle: &str) -> (usize, usize) {
        let head = line.find(needle).expect("needle present in line");
        (head, head + needle.len())
    }

    fn legacy_cites(line: &str) -> Vec<(usize, usize, u32)> {
        legacy_task_cite_occurrences(line).collect()
    }

    #[test]
    fn legacy_task_cite_positives() {
        for (line, needle, id) in [
            ("// cite task 4578.", "task 4578", 4578),
            ("/// Task 4262 will add", "Task 4262", 4262),
            ("/// RED until task-3512 step-2 lands", "task-3512", 3512),
            ("// see task_4578 here", "task_4578", 4578),
            ("// tasks 4578 and", "tasks 4578", 4578),
            ("κ — task 4578", "task 4578", 4578),
        ] {
            let (head, end) = span_of(line, needle);
            assert_eq!(legacy_cites(line), vec![(head, end, id)], "{line}");
        }
    }

    #[test]
    fn legacy_task_cites_yield_in_source_order() {
        let line = "// deferred to task 3477, then task-3558";
        let (h1, e1) = span_of(line, "task 3477");
        let (h2, e2) = span_of(line, "task-3558");
        assert_eq!(legacy_cites(line), vec![(h1, e1, 3477), (h2, e2, 3558)]);
    }

    #[test]
    fn canonical_and_legacy_cites_share_one_id_grammar() {
        for (digits, want) in [
            ("1", Some(1)),
            ("007", Some(7)),
            ("99999", Some(99_999)),
            ("0", None),
            ("00", None),
            ("123456", None),
        ] {
            let canonical: Vec<u32> = cite_occurrences(&format!("// see #{digits} here"))
                .map(|(_, _, id)| id)
                .collect();
            let legacy: Vec<u32> =
                legacy_task_cite_occurrences(&format!("// see task {digits} here"))
                    .map(|(_, _, id)| id)
                    .collect();
            assert_eq!(canonical, Vec::from_iter(want), "#{digits}");
            assert_eq!(legacy, canonical, "task {digits}");
        }
    }

    #[test]
    fn legacy_task_cite_negatives() {
        for line in [
            "multitask 4578",
            "task_4578_regression",
            "task #4578",
            "task 123456",
            "task 0",
            "task δ",
            "taskforce 12",
        ] {
            assert_eq!(legacy_cites(line), vec![], "{line}");
        }
    }

    /// §8.2 PREMISE CHECK for [`PRD_RELATIVE_MAX_ID`], on demand: it reads
    /// the live task statuses through the task API.
    ///
    /// The bound suppresses EVERY `#N` with `N <= PRD_RELATIVE_MAX_ID` in a
    /// PRD-relative register, without demanding a `PRD` token or any other
    /// document context. Its safety is therefore not a property of the grammar:
    /// it rests on a claim about task-store state — every task id inside the
    /// bound is terminal, so nothing live can be lost — plus the closure
    /// argument that ids are allocated monotonically upward and the head is far
    /// past the bound. The grammar tests pin the 99/100 STEP; only this test
    /// re-establishes the premise that makes the step's cost acceptable.
    ///
    /// It matters because the failure is SILENT and in the direction §6.6
    /// cannot see. Reopen (or newly allocate) an id inside the bound, and a
    /// genuine `task #42` cite stops anchoring: on a marker line it is DEMOTED
    /// to the Medium advisory, and on a δ-B line — which is cite-ANCHORED — the
    /// candidate is ERASED outright. The `live ⊆ baseline` ratchet catches a
    /// GAINED finding and never a LOST one, so no other check in this crate
    /// would report it.
    ///
    /// "Terminal" is the census's own [`TaskStatuses::is_non_terminal`], the
    /// rule the status lanes apply, so it cannot drift from what they mean by
    /// it.
    ///
    /// `#[ignore]`d because it reads live task-store state, which never decides
    /// a commit gate (PRD §19(c)) — the same on-demand pattern as the two
    /// `*_live` G-allow checks. Run it with `--ignored` where fused-memory
    /// serves this project. It fails loudly when the statuses are unavailable
    /// and when the census covers no id inside the bound, since either would
    /// leave the premise unverified behind a green result.
    ///
    /// On failure the fix is NOT to widen this test: either re-terminate the id,
    /// or narrow [`PRD_RELATIVE_MAX_ID`] / make the register demand a `PRD`
    /// token, and re-measure per PRD §16 Row 2.
    #[test]
    #[ignore = "on-demand: reads live task statuses through the task API"]
    fn prd_relative_bound_covers_only_terminal_task_ids() {
        // `CARGO_MANIFEST_DIR` is <repo>/crates/reify-audit.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let url = crate::fused_memory_client::default_url();
        let source = crate::fused_memory_client::open_status_source(&url, &root);
        let statuses = source.statuses().unwrap_or_else(|| {
            panic!(
                "§8.2 premise check needs the live task statuses, and fused-memory at \
                 '{url}' served none: {}",
                source.unavailable_cause().unwrap_or_default()
            )
        });

        let covered: Vec<String> = (1..=PRD_RELATIVE_MAX_ID)
            .map(|id| id.to_string())
            .filter(|id| statuses.status(id).is_some())
            .collect();
        // A census that answers but carries no covered id would make this test
        // vacuously green and the premise unverified — fail instead of passing.
        assert!(
            !covered.is_empty(),
            "§8.2 premise check is vacuous: no task id <= {PRD_RELATIVE_MAX_ID} in the \
             {} statuses fused-memory at '{url}' served. Either it is not the real task \
             store, or the id space no longer looks like the one the bound was derived \
             from — re-measure before trusting it.",
            statuses.len()
        );

        let live: Vec<String> = covered
            .iter()
            .filter(|id| statuses.is_non_terminal(id))
            .map(|id| format!("#{id} status={}", statuses.status(id).unwrap_or_default()))
            .collect();
        assert!(
            live.is_empty(),
            "§8.2 PRD-relative bound (id <= {PRD_RELATIVE_MAX_ID}) now covers \
             NON-TERMINAL task id(s): {live:?}. A `task #N` cite to one of these \
             is silently erased by `prd_relative_cite_family` — demoted on a \
             marker line, dropped entirely on a δ-B line — and §6.6's subset \
             ratchet cannot see the loss. See that fn's rustdoc and PRD §16 Row 2."
        );
    }
}
