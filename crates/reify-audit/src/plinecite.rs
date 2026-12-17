//! PLINECITE — hard line cites in source comments.
//!
//! A comment that cites a code file by line number (`cache.rs:617`, or any
//! other lead-in in `LINE_NUMBER_LEADS`) rots silently: any edit above the
//! target moves it and nothing re-checks the number. PLINECITE reports each
//! such cite so the author cites the enclosing symbol instead. A target is a
//! file with one of the `TARGET_EXTENSIONS` — `.rs .ri .sh .py .ts .tsx
//! .toml .yaml .yml`, the closed set of the decision record's grammar
//! section.
//!
//! It reads the comments of every tracked code tree outside this crate
//! (`scanned_syntax`, the one scope boundary): crate Rust sources, tests,
//! benches and build scripts, every `.ri` under `crates/`, the shell and
//! Python of `scripts/` and `tests/infra/`, the git hooks, and the GUI's
//! TypeScript and Rust. Each file is read in its own comment syntax
//! ([`CommentSyntax`]): a comment line is a [`CodeView`] line whose code is
//! blank and whose comment is not, so `//` and `#` leaders and block-comment
//! lines are in, while a comment trailing code and a single-line string
//! literal are not. [`CodeView`] carries no string state across lines, so an
//! interior line of a multi-line string literal or heredoc is read on its
//! own: one that opens with a comment leader (a `//` line in a raw-string
//! source fixture, a `#` line in a heredoc body) is a comment line, and its
//! cite is reported. Cites and `plinecite:allow` markers are read from that
//! comment text alone.
//!
//! It reports and never certifies. The grammar (`comment_cites`) is
//! deliberately decline-only: prefix prose (`line N of foo.rs`), line-wrapped
//! and single-line string-literal cites go unseen, so a clean run does not
//! prove a file free of line cites.
//!
//! The gate is one-directional: new debt reds and burn-down never does.
//! `severity` is the one home of that policy, and the merge gate
//! `tests/infra/test_reify_audit_plinecite.sh` holds the High count at zero
//! on every merge. Kinds, carried as the summary prefix:
//!
//! - `line-cite:` (High) — one per citing file and cite, at its first line,
//!   unless the committed ledger ([`crate::plinecite_baseline`]) holds that
//!   `(file, cite)` row. Its detail also names the generator's `--rename`,
//!   which carries a moved file's rows to its new path;
//! - `stale-baseline-entry:` (Medium) — a ledger row no live cite matches;
//! - `allow-missing-reason:` (Medium) — a `plinecite:allow` marker with no
//!   reason, which exempts nothing (any cite on its line is already a
//!   line-cite);
//! - `scope-empty:` (High) — no tracked file is in [`in_scope`]
//!   ([`ScopeEmpty`]): the run's only finding, so a tree that was never read
//!   cannot pass.
//!
//! Rationale, scope, measured surface and the normative grammar:
//! `docs/prds/reify-audit-stale-line-cite-detector.md`.

use crate::plinecite_baseline::{
    BASELINE_PATH, CiteRow, REGENERATE_COMMAND, parse_baseline, rename_command,
};
use crate::ratchet_ledger::{Ledger, committed_rows};
use crate::scan_util::{allow_marker_body, find_word_boundary_token, is_word_byte};
use crate::source_shape::{CodeView, CommentSyntax};
use crate::kind::{Kind, PlineCiteKind};
use crate::{AuditContext, Finding, Severity, TrackedFiles};
use std::collections::BTreeMap;
use std::fmt;

/// The per-line escape hatch: `plinecite:allow — <reason>`.
const ALLOW_TOKEN: &str = "plinecite:allow";

/// The detector's own crate: self-match and fixture-provenance records.
const EXCLUDED_PREFIXES: &[&str] = &["crates/reify-audit/"];

/// The escalation anchor a cite may carry between its extension and its line
/// number.
const ESC_ANCHOR: &[u8] = b" esc-";

/// The extensions a cite's target may carry, without the dot — the closed
/// set of `docs/prds/reify-audit-stale-line-cite-detector.md` §4. A lead
/// must follow the extension directly, so `.ts` never reads a `.tsx` cite.
const TARGET_EXTENSIONS: &[&[u8]] = &[
    b"rs", b"ri", b"sh", b"py", b"ts", b"tsx", b"toml", b"yaml", b"yml",
];

/// The literal lead-ins a cite's line number may follow, each matched as
/// written and followed directly by a digit — the closed set of
/// `docs/prds/reify-audit-stale-line-cite-detector.md` §4.
const LINE_NUMBER_LEADS: &[&[u8]] = &[b":", b":~", b" ~", b" (~", b" line ", b" lines "];

/// The trees PLINECITE reads, each a `(root, extensions)` row: a tracked
/// file at any depth under `root` whose extension is listed. The two
/// exact-depth shapes — `crates/<crate>/build.rs` and the direct children of
/// `hooks/` — are [`scanned_syntax`]'s own arms.
const SCOPE_TREES: &[(&str, &[&str])] = &[
    ("crates/", &["ri"]),
    ("scripts/", &["sh", "py"]),
    ("tests/infra/", &["sh", "py"]),
    ("gui/src/", &["ts", "tsx"]),
    ("gui/src-tauri/src/", &["rs"]),
];

/// The directories of a crate whose `.rs` files, at any depth, are read.
const CRATE_RUST_DIRS: &[&str] = &["src", "tests", "benches"];

const HOOKS_ROOT: &str = "hooks/";

/// The comment syntax PLINECITE reads the tracked file `path` in, or `None`
/// when the file is out of scope — the lane's single scope boundary, so a
/// file is never in scope without a syntax. In scope: the `.rs` files under a
/// crate's `src/`, `tests/` and `benches/`, a crate's `build.rs`, every `.ri`
/// under `crates/`, the `SCOPE_TREES` rows, and the direct children of
/// `hooks/` — all outside `EXCLUDED_PREFIXES`. The syntax is
/// [`CommentSyntax::for_path`]'s, except that an extension-less hook is a
/// shell script and reads as [`CommentSyntax::Hash`].
fn scanned_syntax(path: &str) -> Option<CommentSyntax> {
    if EXCLUDED_PREFIXES
        .iter()
        .any(|prefix| path.starts_with(prefix))
    {
        return None;
    }
    let extension = path
        .rsplit('/')
        .next()
        .and_then(|file| file.rsplit_once('.'))
        .map(|(_, ext)| ext);
    if let Some(hook) = path.strip_prefix(HOOKS_ROOT) {
        if hook.contains('/') {
            return None;
        }
        return match extension {
            None => Some(CommentSyntax::Hash),
            Some(_) => CommentSyntax::for_path(path),
        };
    }
    let in_tree = SCOPE_TREES.iter().any(|(root, extensions)| {
        path.starts_with(root) && extension.is_some_and(|ext| extensions.contains(&ext))
    });
    if in_tree || is_crate_rust(path) {
        CommentSyntax::for_path(path)
    } else {
        None
    }
}

/// Whether `path` is `crates/<crate>/build.rs`, or a `.rs` at any depth under
/// one of a crate's `CRATE_RUST_DIRS`.
fn is_crate_rust(path: &str) -> bool {
    if !path.ends_with(".rs") {
        return false;
    }
    let mut parts = path.splitn(4, '/');
    match [parts.next(), parts.next(), parts.next(), parts.next()] {
        [Some("crates"), Some(_), Some("build.rs"), None] => true,
        [Some("crates"), Some(_), Some(dir), Some(_)] => CRATE_RUST_DIRS.contains(&dir),
        _ => false,
    }
}

/// Whether PLINECITE scans the tracked file `path`: [`scanned_syntax`] names
/// a syntax for it.
// G-allow: pub for the cross-crate real-tree smoke in tests/plinecite.rs; the production caller, check(), is same-file, and the orphan audit counts only cross-file call sites
pub fn in_scope(path: &str) -> bool {
    scanned_syntax(path).is_some()
}

/// Every line cite the committed ledger lacks ([`Ledger::new_debt`]), one
/// `stale-baseline-entry:` per row no live cite matches ([`Ledger::stale`]),
/// and every malformed allow marker — sorted by `(category, name, path)`, over
/// the `tracked` listing the caller hands in. An empty scope yields its one
/// `scope-empty:` finding instead. An unreadable file is skipped.
pub fn check(ctx: &AuditContext<'_>, tracked: &TrackedFiles) -> Vec<Finding> {
    let Audit { scan, ledger } = match audit(ctx, tracked) {
        Ok(audit) => audit,
        Err(empty) => return vec![scope_empty(empty).finding],
    };
    let Scan {
        mut findings,
        mut debt,
    } = scan;
    findings.extend(ledger.new_debt().iter().filter_map(|row| debt.remove(row)));
    findings.extend(ledger.stale().iter().map(stale_baseline_entry));
    findings.sort_by(|a, b| a.key().cmp(&b.key()));
    findings.into_iter().map(|k| k.finding).collect()
}

/// The live debt and the committed ledger, for the generator — the SAME
/// derivation [`check`] settles, so a regenerated ledger is by construction
/// one the ratchet accepts. Refuses an empty scope rather than deriving a
/// ledger that would wipe the committed one.
pub fn baseline_ledger(
    ctx: &AuditContext<'_>,
    tracked: &TrackedFiles,
) -> Result<Ledger<CiteRow>, ScopeEmpty> {
    audit(ctx, tracked).map(|audit| audit.ledger)
}

/// No tracked file is in PLINECITE's scope: [`check`] reports it and
/// [`baseline_ledger`] refuses it. A tree git cannot list never reaches here:
/// the caller holds no listing to hand in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScopeEmpty;

impl fmt::Display for ScopeEmpty {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "no tracked file is in PLINECITE's scope, so {BASELINE_PATH} cannot be \
             settled — every committed row would read as stale; check that \
             --project-root is the reify worktree."
        )
    }
}

/// Every in-scope file scanned, plus the committed ledger its debt is settled
/// against — the one computation behind [`check`] and [`baseline_ledger`].
struct Audit {
    scan: Scan,
    ledger: Ledger<CiteRow>,
}

fn audit(ctx: &AuditContext<'_>, tracked: &TrackedFiles) -> Result<Audit, ScopeEmpty> {
    let scanned: Vec<(&String, CommentSyntax)> = tracked
        .paths()
        .iter()
        .filter_map(|path| scanned_syntax(path).map(|syntax| (path, syntax)))
        .collect();
    if scanned.is_empty() {
        return Err(ScopeEmpty);
    }
    let mut scan = Scan::default();
    for (path, syntax) in scanned {
        if let Some(content) = ctx.read_relative(path) {
            scan.file(path, &content, syntax);
        }
    }
    let ledger = Ledger {
        live: scan.debt.keys().cloned().collect(),
        committed: committed_rows(ctx, tracked, BASELINE_PATH, parse_baseline),
    };
    Ok(Audit { scan, ledger })
}

/// The scanned files' findings, split by what a ledger row can absorb.
#[derive(Default)]
struct Scan {
    /// Findings no ledger row absorbs: reasonless allow markers.
    findings: Vec<Keyed>,
    /// Each `(path, cite)` row's first-occurrence `line-cite:` finding —
    /// exactly what [`check`] reports against an empty ledger.
    debt: BTreeMap<CiteRow, Keyed>,
}

impl Scan {
    /// Read `path`'s comment lines under `syntax`: a line whose code is blank
    /// and whose comment is not. Allow markers and cites are read from the
    /// comment text alone, so a trailing comment and a single-line string
    /// literal are never in grammar. An interior line of a multi-line literal
    /// or heredoc is read on its own, so one opening with a comment leader is
    /// a comment line here.
    fn file(&mut self, path: &str, content: &str, syntax: CommentSyntax) {
        let view = CodeView::new(content, syntax);
        for (idx, line) in view.lines().iter().enumerate() {
            let line_no = idx + 1;
            let comment = line.comment();
            if comment.is_empty() || !line.code().trim().is_empty() {
                continue;
            }
            if find_word_boundary_token(comment, ALLOW_TOKEN).is_some() {
                if allow_marker_body(comment, ALLOW_TOKEN).is_some() {
                    continue;
                }
                self.findings.push(allow_missing_reason(path, line_no));
            }
            for cite in comment_cites(comment) {
                let row = CiteRow {
                    path: path.to_string(),
                    cite: cite.to_string(),
                };
                self.debt
                    .entry(row)
                    .or_insert_with(|| line_cite(path, line_no, cite));
            }
        }
    }
}

/// The one home of the kind→severity policy: new debt and a tree never read
/// are High, so they red the merge gate; burn-down (a stale row) and a
/// reasonless marker are Medium, so they never do.
fn severity(kind: PlineCiteKind) -> Severity {
    match kind {
        PlineCiteKind::LineCite | PlineCiteKind::ScopeEmpty => Severity::High,
        PlineCiteKind::StaleBaselineEntry | PlineCiteKind::AllowMissingReason => Severity::Medium,
    }
}

/// A finding with its `(category, name, path)` sort key.
struct Keyed {
    kind: PlineCiteKind,
    name: String,
    finding: Finding,
}

impl Keyed {
    fn key(&self) -> (&str, &str, &str) {
        (self.kind.token(), &self.name, self.finding.subject_key())
    }
}

/// One finding about `path:line`, named by `name` — the cited `symbol`
/// there, or the line itself when `symbol` is `None`. The summary names the
/// same handle the evidence carries.
fn line_keyed(
    kind: PlineCiteKind,
    name: String,
    path: &str,
    line: usize,
    symbol: Option<&str>,
    detail: &str,
) -> Keyed {
    let finding = Finding::at_line(
        Kind::PLineCite(kind),
        severity(kind),
        path,
        line,
        symbol.map(str::to_string),
        format!("{name} — {detail}"),
    );
    Keyed { kind, name, finding }
}

fn line_cite(path: &str, line: usize, cite: &str) -> Keyed {
    line_keyed(
        PlineCiteKind::LineCite,
        cite.to_string(),
        path,
        line,
        Some(cite),
        &format!(
            "{path}:{line} cites code by line number, which rots silently; cite \
             the enclosing symbol instead, or mark a deliberate dated cite \
             `{ALLOW_TOKEN} — <reason>`; if `{path}` was moved here from a \
             ledgered path, carry its rows instead: `{}`",
            rename_command(path)
        ),
    )
}

fn allow_missing_reason(path: &str, line: usize) -> Keyed {
    line_keyed(
        PlineCiteKind::AllowMissingReason,
        format!("{path}:{line}"),
        path,
        line,
        None,
        &format!(
            "`{ALLOW_TOKEN}` with no reason body exempts nothing; write \
             `{ALLOW_TOKEN} — <reason>`"
        ),
    )
}

/// A finding about the ledger file itself rather than one citing line.
fn ledger_finding(kind: PlineCiteKind, name: String, detail: &str) -> Keyed {
    let finding = Finding::at_path(
        Kind::PLineCite(kind),
        severity(kind),
        BASELINE_PATH,
        format!("{name} — {detail}"),
    );
    Keyed { kind, name, finding }
}

fn scope_empty(empty: ScopeEmpty) -> Keyed {
    ledger_finding(PlineCiteKind::ScopeEmpty, BASELINE_PATH.to_string(), &empty.to_string())
}

/// The finding for a committed row that absorbs nothing, named by the row's
/// own text so the line to delete is the one quoted.
fn stale_baseline_entry(row: &CiteRow) -> Keyed {
    ledger_finding(
        PlineCiteKind::StaleBaselineEntry,
        row.to_string(),
        &format!(
            "listed in {BASELINE_PATH} but matches no live cite, so it absorbs \
             nothing; delete the line, or regenerate with `{REGENERATE_COMMAND}`"
        ),
    )
}

/// The hard cite tokens a comment's text carries, in order. Each token runs
/// from its stem through the first digit run of its line number. The grammar
/// is pure: which text is comment text, and allow markers, are the caller's
/// business — the comment leader is read as ordinary text.
fn comment_cites(comment: &str) -> Vec<&str> {
    let bytes = comment.as_bytes();
    let mut cites = Vec::new();
    let mut floor = 0;
    let mut at = 0;
    while at < bytes.len() {
        match cite_at(bytes, at, floor) {
            Some((start, end)) => {
                cites.push(&comment[start..end]);
                floor = end;
                at = end;
            }
            None => at += 1,
        }
    }
    cites
}

/// The `(start, end)` byte span of the cite whose extension dot sits at
/// `dot`, with its stem reaching back no further than `floor`. Every byte the
/// span starts or ends next to is ASCII, so both offsets are char boundaries.
fn cite_at(bytes: &[u8], dot: usize, floor: usize) -> Option<(usize, usize)> {
    if bytes.get(dot) != Some(&b'.') || dot == floor || !is_word_byte(bytes[dot - 1]) {
        return None;
    }
    let after_dot = dot + 1;
    let end = TARGET_EXTENSIONS.iter().find_map(|ext| {
        let ext_end = after_dot + ext.len();
        (bytes.get(after_dot..ext_end) == Some(ext)).then_some(())?;
        line_number_end(bytes, ext_end)
    })?;
    let mut start = dot;
    while start > floor && is_stem_byte(bytes[start - 1]) {
        start -= 1;
    }
    Some((start, end))
}

/// Past the first digit run of the line number that follows an extension
/// ending at `after`: an optional ` esc-<id>` anchor, then one of
/// [`LINE_NUMBER_LEADS`], then the digits.
fn line_number_end(bytes: &[u8], after: usize) -> Option<usize> {
    let lead_start = esc_anchor_end(bytes, after).unwrap_or(after);
    let rest = &bytes[lead_start..];
    LINE_NUMBER_LEADS.iter().find_map(|lead| {
        if !rest.starts_with(lead) {
            return None;
        }
        let digits_start = lead_start + lead.len();
        let digits_end = run_end(bytes, digits_start, |b| b.is_ascii_digit());
        (digits_end > digits_start).then_some(digits_end)
    })
}

/// Past the ` esc-<digits and hyphens>` anchor starting at `at`; `None` when
/// there is none or its id is empty.
fn esc_anchor_end(bytes: &[u8], at: usize) -> Option<usize> {
    if !bytes[at..].starts_with(ESC_ANCHOR) {
        return None;
    }
    let id_start = at + ESC_ANCHOR.len();
    let id_end = run_end(bytes, id_start, |b| b.is_ascii_digit() || b == b'-');
    (id_end > id_start).then_some(id_end)
}

fn is_stem_byte(b: u8) -> bool {
    is_word_byte(b) || matches!(b, b'.' | b'/' | b'-')
}

/// The offset just past the run of `pred` bytes starting at `from`.
fn run_end(bytes: &[u8], from: usize, pred: impl Fn(u8) -> bool) -> usize {
    from + bytes[from..].iter().take_while(|&&b| pred(b)).count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use reify_test_support::workspace_root::workspace_root;

    const NONE: Vec<&str> = Vec::new();

    /// Every row of the committed ledger names a path PLINECITE scans: a row
    /// for an out-of-scope path could never match a live cite, so it would be
    /// a stale entry nothing can burn down. Reads only the committed file, so
    /// a de-numbered comment elsewhere cannot red it.
    #[test]
    fn committed_ledger_rows_name_only_in_scope_paths() {
        let path = workspace_root().join(BASELINE_PATH);
        let content = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("{} must be readable: {e}", path.display()));
        for row in &parse_baseline(&content) {
            assert!(
                in_scope(&row.path),
                "{BASELINE_PATH} row names an out-of-scope path: {row:?}"
            );
        }
    }

    #[test]
    fn a_cite_token_stops_at_its_first_digit_run() {
        assert_eq!(
            comment_cites("// see cache.rs:617-621"),
            vec!["cache.rs:617"]
        );
    }

    #[test]
    fn a_ri_target_is_a_cite_too() {
        assert_eq!(
            comment_cites("// (units.ri:116) composes"),
            vec!["units.ri:116"]
        );
    }

    #[test]
    fn a_path_qualified_cite_is_delimited_by_backticks() {
        assert_eq!(
            comment_cites("/// `crates/reify-eval/src/unfold.rs:292-358` populates"),
            vec!["crates/reify-eval/src/unfold.rs:292"]
        );
    }

    #[test]
    fn several_cites_on_one_line_come_back_in_line_order() {
        assert_eq!(
            comment_cites("// orientation.rs:264, orientation.rs:440"),
            vec!["orientation.rs:264", "orientation.rs:440"]
        );
    }

    #[test]
    fn doc_comment_lines_and_indented_comment_lines_are_comment_lines() {
        assert_eq!(comment_cites("    /// see a.rs:1"), vec!["a.rs:1"]);
        assert_eq!(comment_cites("//! see b.ri:2"), vec!["b.ri:2"]);
        assert_eq!(comment_cites("\t// see c.rs:3"), vec!["c.rs:3"]);
    }

    /// The closed target set of the decision record's grammar section: one
    /// cite per extension, under either comment leader, in line order.
    #[test]
    fn every_target_extension_is_a_cite() {
        let cites = [
            "a.rs:1",
            "b.ri:2",
            "run_all.sh:711",
            "verify.py:3",
            "bridge.ts:4",
            "App.tsx:5",
            "Cargo.toml:6",
            "ci.yaml:7",
            "ci.yml:8",
        ];
        for leader in ["//", "#"] {
            let comment = format!("{leader} see {}", cites.join(", "));
            assert_eq!(comment_cites(&comment), cites.to_vec(), "{comment:?}");
        }
        assert_eq!(
            comment_cites("# see run_all.sh:711"),
            vec!["run_all.sh:711"]
        );
    }

    /// `.ts` is a prefix of `.tsx`: a lead must follow the extension
    /// directly, so the two never read as each other.
    #[test]
    fn ts_and_tsx_are_told_apart_by_the_lead() {
        assert_eq!(comment_cites("// foo.tsx:12"), vec!["foo.tsx:12"]);
        assert_eq!(comment_cites("// foo.ts:12"), vec!["foo.ts:12"]);
        assert_eq!(comment_cites("// foo.tsx ~3"), vec!["foo.tsx ~3"]);
        assert_eq!(comment_cites("// foo.ts ~3"), vec!["foo.ts ~3"]);
    }

    #[test]
    fn every_lead_composes_with_every_new_extension() {
        for ext in ["sh", "py", "ts", "tsx", "toml", "yaml", "yml"] {
            for lead in LINE_NUMBER_LEADS {
                let lead = std::str::from_utf8(lead).expect("every lead is ASCII");
                for anchor in ["", " esc-4026-121"] {
                    let cite = format!("target.{ext}{anchor}{lead}80");
                    assert_eq!(
                        comment_cites(&format!("# see {cite}-91 precedent")),
                        vec![cite.as_str()],
                        "extension {ext:?}, anchor {anchor:?}, lead {lead:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn the_esc_anchored_form_reports_through_its_line_number() {
        assert_eq!(
            comment_cites("// (units.ri esc-4026-121:80-91 precedent)"),
            vec!["units.ri esc-4026-121:80"]
        );
    }

    #[test]
    fn a_tilde_lead_is_a_cite_reported_verbatim() {
        assert_eq!(
            comment_cites("// The guards (graph.rs ~429, unfold.rs ~308)"),
            vec!["graph.rs ~429", "unfold.rs ~308"]
        );
    }

    #[test]
    fn a_parenthesised_tilde_lead_is_a_cite() {
        assert_eq!(
            comment_cites("// args lookup in entity.rs (~2726-2790):"),
            vec!["entity.rs (~2726"]
        );
    }

    #[test]
    fn a_colon_tilde_lead_is_a_cite() {
        assert_eq!(
            comment_cites("/// pre-pass (entity.rs:~531) and (guards.rs:~183)."),
            vec!["entity.rs:~531", "guards.rs:~183"]
        );
    }

    #[test]
    fn line_and_lines_leads_are_cites() {
        assert_eq!(
            comment_cites("/// The inline arm (lib.rs line 444) guards"),
            vec!["lib.rs line 444"]
        );
        assert_eq!(
            comment_cites("/// (kernel.rs lines 178–215): x"),
            vec!["kernel.rs lines 178"]
        );
        assert_eq!(
            comment_cites("// see units.ri line 12"),
            vec!["units.ri line 12"]
        );
    }

    #[test]
    fn the_esc_anchor_composes_with_every_lead() {
        for lead in LINE_NUMBER_LEADS {
            let lead = std::str::from_utf8(lead).expect("every lead is ASCII");
            let cite = format!("units.ri esc-4026-121{lead}80");
            assert_eq!(
                comment_cites(&format!("// see {cite}-91 precedent")),
                vec![cite.as_str()],
                "the esc anchor followed by {lead:?}"
            );
        }
    }

    #[test]
    fn colon_and_spelled_cites_on_one_line_come_back_in_line_order() {
        assert_eq!(
            comment_cites("// a.rs:1 then b.rs ~2 and c.rs line 3"),
            vec!["a.rs:1", "b.rs ~2", "c.rs line 3"]
        );
    }

    #[test]
    fn spelled_near_misses_cite_nothing() {
        for line in [
            "// beam.rs (2)",
            "// foo.rs ~ 12",
            "// foo.rs~12",
            "// foo.rs  ~12",
            "// foo.rs, line 12",
            "// foo.rs (line 12)",
            "// foo.rs line ~12",
            "// foo.rs line",
            "// foo.rs lines of code",
            "// foo.rs linear 3",
            "// foo.rs ~",
            "// foo.rs (~)",
            "// foo.rs:~",
            "// foo.rsx ~1",
            "// foo.tsv:1",
            "// foo.pyc:1",
            "// foo.shx:1",
            "// foo.tomlx:1",
            "// foo.ymlx:1",
            "# x.yam:1",
        ] {
            assert_eq!(comment_cites(line), NONE, "{line:?} carries no hard cite");
        }
    }

    #[test]
    fn legal_spellings_without_a_line_number_cite_nothing() {
        for line in [
            "// units.ri esc-4026-121",
            "// units.ri",
            "// foo.rs::bar",
            "// foo.rs: see",
            "// foo.rsx:1",
            "// foo.rib:2",
            "// .rs:1",
            "# .sh:1",
            "# run_all.sh",
            "# Cargo.toml: see",
        ] {
            assert_eq!(comment_cites(line), NONE, "{line:?} carries no hard cite");
        }
    }

    #[test]
    fn documented_out_of_grammar_forms_cite_nothing() {
        for line in [
            "// lines 12-34 of foo.rs",
            "// documented in (structural_physical.ri:",
            "// see widget.js:12",
            "// see occt.h:30",
            "# see widget.js:12",
            "# see occt.h:30",
        ] {
            assert_eq!(comment_cites(line), NONE, "{line:?} is out of grammar");
        }
    }

    #[test]
    fn non_ascii_text_neither_panics_nor_hides_a_cite() {
        assert_eq!(comment_cites("// µm °C — foo.rs:12"), vec!["foo.rs:12"]);
        assert_eq!(comment_cites("// é.rs:1 ü"), NONE);
    }

    #[test]
    fn the_grammar_is_pure_an_allow_marker_does_not_suppress_here() {
        assert_eq!(
            comment_cites("// foo.rs:12 plinecite:allow — dated"),
            vec!["foo.rs:12"],
            "suppression is check()'s job, so the marker report stays \
             independent of this grammar"
        );
    }
}
