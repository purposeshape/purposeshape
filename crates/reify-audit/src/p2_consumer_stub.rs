//! P2 — consumer-stub detector.
//!
//! Scans the added lines of a task's contribution to `metadata.files` for
//! canonical stub markers and emits Medium-severity findings (Low when the
//! task title contains "stub" or "placeholder").
//!
//! ## Per-task diff routing (reaped-branch resilient)
//!
//! The source of the `(line_no, content)` stream fed into
//! [`scan_file_added_lines`] is determined per-task as follows:
//!
//! 1. **`done_provenance.commit` present AND `is_ancestor(commit, "main")` →
//!    `diff_added_lines_in_commit(commit, path)`** — the surviving merge
//!    commit's first-parent diff (`<commit>^1..<commit>`) recovers the task's
//!    exact added lines even after the orchestrator has reaped the `task/N`
//!    branch. Being historical, it drops a marker once the file on `main` is
//!    known not to carry its trimmed line; a copy git cannot read keeps it.
//!
//! 2. **`done_provenance.commit` present but NOT reachable from `main`**
//!    (gc'd / recycled SHA) → `file_lines_on("main", path)` — last-resort
//!    recall via a full-file content scan on the current `main`. This is
//!    noisier (re-surfaces pre-existing stubs) but is gated strictly to the
//!    rare unreachable-commit case so it does not reintroduce the
//!    false-positive volume that dependency 4076 suppressed on the common path.
//!
//! 3. **No provenance commit** (in-progress / pre-done-hook task whose
//!    `task/N` branch is still alive) → `diff_added_lines("main", "task/N",
//!    path)` — the original behaviour, preserved unchanged so all existing
//!    tests (every fixture uses `done_provenance: None`) stay green and the
//!    dark-factory pre-done hook continues to work.
//!
//! The reachability gate (`is_ancestor`) is evaluated once per task (not per
//! path) to bound the extra `git merge-base --is-ancestor` invocation.
//!
//! A route's lines that git does not return are not "no added lines": each
//! (task, path) git left unanswered is named in one Low run-level
//! [`Kind::Unexamined`] record ([`crate::model::git_unexamined`]), so zero
//! findings for them are never read as a clean result. Two refusals are git
//! answering in the negative, and read as no lines: route 3's `task/N` branch
//! does not exist (a task never started, or a reaped branch), and route 2's
//! file is one main no longer tracks.
//!
//! ## Suppressions
//!
//! Beyond test paths and non-code files, P2 never reports the audit crate
//! itself (PTODO's [`ptodo::AUDIT_CRATE_PREFIX`] exemption), a line carrying
//! PTODO's `ptodo:allow` escape, or a marker
//! citing a non-terminal task other than the one that introduced it (that
//! task already owns the stub).
//!
//! Reference: `docs/architecture-audit/f-infra-design.md` §5 P2.

use crate::cite_grammar::canonical_cite_occurrences;
use crate::ptodo;
use crate::source_shape::{CfgGate, TEST_OR_TEST_FEATURE};
use crate::kind::{Kind, Pattern};
use crate::model::{GitUnanswered, git_unexamined};
use crate::{
    AuditContext, EvidenceRef, Finding, GitError, GitOps, Severity, TaskMetadata, pattern_flag,
};
use std::cell::OnceCell;
use std::collections::{HashMap, HashSet};

/// Returns `Some(label)` if the line matches any canonical stub-pattern family,
/// or `None` if the line is clean.
///
/// Six families (hand-rolled `&str` checks — `regex` is intentionally NOT a
/// dependency per design §12):
/// 1. TODO variants: `TODO(…pending)`, `TODO(post-…)`, `TODO(…later)`,
///    `TODO(task_N)`, `TODO(#N)` (canonical cite) — substring scans on a
///    lowercase copy; all sub-checks are paren-scoped to avoid cross-talk.
/// 2. `unimplemented!(` — hard panic placeholder.
/// 3. `panic!(` + later `not yet` — explicit "not yet implemented" panic.
/// 4. `tracing::warn!(` + `reason="task_` + `_pending"` — structured warning.
/// 5. `Value::Undef` + comment substring `pending`, `stub`, or `placeholder`.
/// 6. Bare line-comments: `// stub`, `// placeholder`, `// fixme` (case-insensitive).
fn line_matches_stub(line: &str) -> Option<&'static str> {
    // Doc-comment lines (/// and //!) describe API and never execute — suppress all families.
    let t = line.trim_start();
    if t.starts_with("///") || t.starts_with("//!") {
        return None;
    }

    // A pure `//` comment line (trimmed start begins with `//`). The
    // executable-code-token families (2 unimplemented!, 3 panic!(not yet),
    // 4 tracing::warn!, 5 Value::Undef) match executable syntax that should
    // not appear in a `//` comment context — such lines are prose *about* the
    // tokens, not executable arms. Family 1 (TODO variants) and Family 6 (bare
    // labels) are intentionally unchanged because they are definitionally comment
    // markers and are expected to appear in `//` lines.
    let is_comment_line = t.starts_with("//");

    let lower = line.to_lowercase();

    // Family 1 — TODO variants.  Sub-checks run only on the content INSIDE
    // the TODO(...) parens to prevent cross-talk with unrelated tokens on the
    // same line (e.g. `// TODO(refactor) // see task_123` must NOT match
    // TODO(task_N) because `task_123` lives outside the parens).
    if let Some(paren_start) = lower.find("todo(") {
        let inner_start = paren_start + 5; // skip "todo("
        let inner = if let Some(paren_end) = lower[inner_start..].find(')') {
            &lower[inner_start..inner_start + paren_end]
        } else {
            &lower[inner_start..]
        };
        if inner.contains("pending") {
            return Some("TODO(pending)");
        }
        if inner.contains("post-") {
            return Some("TODO(post-)");
        }
        if inner.contains("later") {
            return Some("TODO(later)");
        }
        // Numeric task reference: "task_" followed by at least one digit.
        if let Some(idx) = inner.find("task_") {
            let after = &inner[idx + 5..];
            if after.chars().next().is_some_and(|c| c.is_ascii_digit()) {
                return Some("TODO(task_N)");
            }
        }
        // Canonical cite form: "#" followed by at least one digit (e.g. #4593).
        // Operates on `inner` only (paren-scoped) so a "#" elsewhere on the line
        // does not trigger this arm.
        if let Some(idx) = inner.find('#') {
            let after = &inner[idx + 1..];
            if after.chars().next().is_some_and(|c| c.is_ascii_digit()) {
                return Some("TODO(#N)");
            }
        }
    }

    // Families 2–5 are executable-code-token families. Skip them when the line
    // is a pure `//` comment (prose ABOUT the token, not an executable arm).
    if !is_comment_line {
        // Family 2 — unimplemented!
        if lower.contains("unimplemented!(") {
            return Some("unimplemented!");
        }

        // Family 3 — panic!(... not yet ...)
        if lower.contains("panic!(") && lower.contains("not yet") {
            return Some("panic!(not yet)");
        }

        // Family 4 — tracing::warn! with task_*_pending reason field.
        if lower.contains("tracing::warn!(") && lower.contains("reason=\"task_") && lower.contains("_pending\"") {
            return Some("tracing::warn!(task_pending)");
        }

        // Family 5 — Value::Undef arm with pending/stub/placeholder in comment.
        if lower.contains("value::undef")
            && (lower.contains("pending") || lower.contains("stub") || lower.contains("placeholder"))
        {
            return Some("Value::Undef(pending/stub/placeholder)");
        }
    }

    // Family 6 — bare line-comment markers (case-insensitive, label-anchored).
    // A match requires that after "// word" the remainder is empty/whitespace or
    // starts with ':' — distinguishing a stub LABEL (`// stub`, `// placeholder: …`)
    // from PROSE where the word is a sentence subject (`// Placeholder is a leaf`).
    for (needle, label) in &[("// stub", "// stub"), ("// placeholder", "// placeholder"), ("// fixme", "// fixme")] {
        if let Some(pos) = lower.find(needle) {
            let after = &lower[pos + needle.len()..];
            if after.is_empty() || after.trim_start().is_empty() || after.trim_start().starts_with(':') {
                return Some(label);
            }
        }
    }

    None
}


/// Returns `true` when `path` has an executable-code extension that P2 scans.
/// Non-code files (.ri, .yaml, .md, .toml, etc.) carry design prose, not
/// consumer stubs, so they are excluded from P2 scanning.
fn is_code_ext(path: &str) -> bool {
    let lower = path.to_lowercase();
    lower.ends_with(".rs")
        || lower.ends_with(".ts")
        || lower.ends_with(".tsx")
        || lower.ends_with(".js")
        || lower.ends_with(".jsx")
}

/// Scan a single file's added-line stream for stub markers, returning
/// `(line_no, content, label)` for each match.
///
/// Implements positional `#[cfg(test)]` gating: once a line opens with an
/// attribute [`TEST_OR_TEST_FEATURE`] admits (the bare `test` predicate,
/// `any(..)` / `all(..)` holding it, or a `feature = "test…"` gate), all
/// subsequent lines in that file's stream are suppressed. Lines before the gate
/// are still flagged (genuine production stubs). Safe because `diff_added_lines`
/// returns lines in file order and Rust convention places test modules last.
///
/// A negated gate — `#[cfg(not(test))]`, `#[cfg(not(feature =
/// "test-fixtures"))]` — guards production code, so it does **not** trigger
/// the gate, and genuine production stubs following it remain detected.
///
/// A line carrying PTODO's `ptodo:allow` escape is a reviewed, intentional
/// marker and is never reported.
///
/// # Known limitation
///
/// The gate fires only when the `#[cfg(test)]` attribute line itself appears
/// among the *added* lines. If a task adds stub lines inside a **pre-existing**
/// inline test module (the `#[cfg(test)]` was already on `main` and thus not
/// in the diff), the gate never engages and those test-only stubs may be
/// reported as production stubs. `is_test_path` only protects dedicated test
/// files, not inline test modules in production `.rs` files. Accepted v1
/// behaviour; a full fix would require scanning the unmodified file head.
fn scan_file_added_lines(added: &[(usize, String)]) -> Vec<(usize, String, &'static str)> {
    let mut result = Vec::new();
    let mut in_cfg_test = false;
    for (line_no, content) in added {
        if !in_cfg_test {
            if TEST_OR_TEST_FEATURE.admits(CfgGate::classify(content.trim_start())) {
                in_cfg_test = true;
                continue;
            }
            if ptodo::line_escaped(content) {
                continue;
            }
            if let Some(label) = line_matches_stub(content) {
                result.push((*line_no, content.clone(), label));
            }
        }
    }
    result
}

/// `true` when `line` cites a non-terminal task other than `introducer`: the
/// stub already has a live owner, so a P2 follow-up would duplicate it.
/// PTODO's liveness lane reads the same cite grammar against the same
/// terminal set.
fn cites_live_owner(line: &str, introducer: &str, tasks: &HashMap<String, TaskMetadata>) -> bool {
    canonical_cite_occurrences(line).any(|(_, id)| {
        let id = id.to_string();
        id != introducer
            && tasks
                .get(&id)
                .is_some_and(|t| !t.status.is_terminal())
    })
}

/// Returns `true` when the task title itself signals that the task is
/// intentionally a stub or placeholder (case-insensitive substring match).
/// Used to downgrade finding severity from Medium to Low.
fn title_signals_stub(title: &str) -> bool {
    let t = title.to_lowercase();
    t.contains("stub") || t.contains("placeholder")
}

/// The ref P2 treats as current code: the reachability gate, the
/// unreachable-commit scan, the live-branch diff base and the presence check.
const MAINLINE: &str = "main";

/// Where one task's added lines come from (the module doc's three routes),
/// resolved once per task so the `is_ancestor` probe runs once, not per path.
enum AddedLineSource<'a> {
    /// (1) The merge commit, reachable from main: its first-parent diff.
    MergeCommit(&'a str),
    /// (2) A provenance commit main cannot reach (gc'd / recycled): a
    /// last-resort content scan of the file on main.
    MainlineScan,
    /// (3) No provenance commit: the live `task/N` branch's diff against main.
    /// `missing` is whether that branch does not exist, asked at most once
    /// per task and only after a diff git refused.
    LiveBranch {
        branch: String,
        missing: OnceCell<bool>,
    },
}

impl<'a> AddedLineSource<'a> {
    /// Only a commit git confirms main reaches is read as a merge; an unknown
    /// or recycled SHA errs and, like a non-ancestor, takes the mainline scan.
    fn resolve(meta: &'a TaskMetadata, git: &dyn GitOps) -> Self {
        match meta
            .done_provenance
            .as_ref()
            .and_then(|p| p.commit.as_deref())
        {
            Some(commit) if git.is_ancestor(commit, MAINLINE) == Ok(true) => {
                Self::MergeCommit(commit)
            }
            Some(_) => Self::MainlineScan,
            None => Self::LiveBranch {
                branch: format!("task/{}", meta.task_id),
                missing: OnceCell::new(),
            },
        }
    }

    /// The route's lines for `path`, or the error of a git that did not
    /// return them: the caller reports that path as unexamined.
    ///
    /// A refusal git explains with a negative answer is no lines instead: a
    /// mainline scan of a file main no longer tracks (the rule
    /// [`MainlineCopy::read`] applies), and a diff against a `task/N` branch
    /// that does not exist ([`MainlineRef::lacks`]).
    fn added_lines(
        &self,
        git: &dyn GitOps,
        mainline: &MainlineRef,
        path: &str,
    ) -> Result<Vec<(usize, String)>, GitError> {
        match self {
            Self::MergeCommit(commit) => git.diff_added_lines_in_commit(commit, path),
            Self::MainlineScan => match git.file_lines_on(MAINLINE, path) {
                Err(_) if git.path_tracked_on(MAINLINE, path) == Ok(false) => Ok(Vec::new()),
                read => read,
            },
            Self::LiveBranch { branch, missing } => {
                if missing.get() == Some(&true) {
                    return Ok(Vec::new());
                }
                match git.diff_added_lines(MAINLINE, branch, path) {
                    Err(_) if *missing.get_or_init(|| mainline.lacks(git, branch)) => {
                        Ok(Vec::new())
                    }
                    diff => diff,
                }
            }
        }
    }

    /// `true` only for the merge-commit route: the one that reads a historical
    /// diff, whose lines main may since have removed.
    fn can_be_stale(&self) -> bool {
        matches!(self, Self::MergeCommit(_))
    }
}

/// Whether git resolves [`MAINLINE`] at all, asked at most once per `check`
/// call: what tells a branch git does not know apart from a git that answers
/// nothing.
struct MainlineRef(OnceCell<bool>);

impl MainlineRef {
    fn new() -> Self {
        Self(OnceCell::new())
    }

    /// `true` only when git resolves [`MAINLINE`] but not `branch`, so
    /// `branch` does not exist. `git merge-base --is-ancestor X X` succeeds
    /// for any `X` that names a commit and fails for a name git cannot
    /// resolve to one, so asking it of both refs tells the two refusals
    /// apart; a git that answers neither leaves the branch's diff unanswered.
    /// [`GitOps`] has no ref-existence question of its own, so a branch whose
    /// commit git cannot read is read as missing too.
    fn lacks(&self, git: &dyn GitOps, branch: &str) -> bool {
        git.is_ancestor(branch, branch).is_err()
            && *self
                .0
                .get_or_init(|| git.is_ancestor(MAINLINE, MAINLINE).is_ok())
    }
}

/// What one `check` call could learn about one file's copy on [`MAINLINE`].
enum MainlineCopy {
    /// Its trimmed lines; empty when main no longer tracks the file.
    Read(HashSet<String>),
    /// The read failed or came back empty for a path main may still track.
    Unread,
}

impl MainlineCopy {
    /// A failed or empty read counts as "file gone" only when git confirms
    /// main no longer tracks the path; an unanswered probe leaves it
    /// [`Self::Unread`].
    fn read(git: &dyn GitOps, path: &str) -> Self {
        let lines = git.file_lines_on(MAINLINE, path).unwrap_or_default();
        if lines.is_empty() && !matches!(git.path_tracked_on(MAINLINE, path), Ok(false)) {
            return Self::Unread;
        }
        Self::Read(
            lines
                .into_iter()
                .map(|(_, l)| l.trim().to_string())
                .collect(),
        )
    }
}

/// Each file's [`MainlineCopy`], read lazily and at most once per path for the
/// duration of one `check` call.
struct MainlineLines<'g> {
    git: &'g dyn GitOps,
    by_path: HashMap<String, MainlineCopy>,
}

impl<'g> MainlineLines<'g> {
    fn new(git: &'g dyn GitOps) -> Self {
        Self {
            git,
            by_path: HashMap::new(),
        }
    }

    /// `true` only when main is known not to carry `line`, trimmed, in `path`:
    /// a re-indented or moved marker is still carried, a reworded or removed
    /// one is not. Fails open — an unreadable copy keeps the marker reported.
    fn known_absent(&mut self, path: &str, line: &str) -> bool {
        let git = self.git;
        match self
            .by_path
            .entry(path.to_string())
            .or_insert_with(|| MainlineCopy::read(git, path))
        {
            MainlineCopy::Read(lines) => !lines.contains(line.trim()),
            MainlineCopy::Unread => false,
        }
    }
}

/// Key: `(task_id, path)` → `Vec<(line_no, content, label)>`
type GroupMap = std::collections::HashMap<(String, String), Vec<(usize, String, &'static str)>>;

/// Scan all tasks in `ctx.task_metadata()` for canonical stub markers in their
/// added-line diff and return [`Pattern::P2ConsumerStub`](crate::Pattern::P2ConsumerStub) findings.
///
/// # Callers
///
/// **Pre-done hook** (`check_pre_done`-style): target the single closing task
/// ([`AuditContext::targeting`]).  The task's `status` will still be `"in-progress"` at
/// call time — the orchestrator has not yet flipped it to `"done"` — so P2
/// omits a `status != "done"` filter (see the `NOTE` comment inside the body).
///
/// **Sweep**: no target; pass the whole task corpus
/// (`docs/prds/v0_6/reify-audit-typed-findings-and-registry-lanes.md` D6).
/// P2 has no status filter, so a non-done task's added `TODO(... pending)`
/// markers are reported too.
///
/// Reference: `docs/architecture-audit/f-infra-design.md` §5 P2 and §10.
pub fn check(ctx: &AuditContext) -> Vec<Finding> {
    // Phase 1 — collect all surviving (path, line_no, content, label) per task.
    //
    // NOTE: unlike `p5_phantom_done::check_task` (which filters `meta.status != "done"`
    //   to skip non-`done` tasks), P2 deliberately iterates EVERY task regardless of
    //   status. Reason: the D-1 pre-done hook calls into P2 *before* the orchestrator
    //   flips `status` from `in-progress` to `done`, so a `status != "done"` filter
    //   would suppress every finding on the primary call path (`check_pre_done`-style
    //   single-task narrowing via `target_task_id`).
    //
    //   A sweep passes the whole task corpus (D6 of the PRD cited in this fn's
    //   rustdoc), so a non-done task's added `TODO(... pending)` markers are
    //   reported too.
    //
    //   Reference: `docs/architecture-audit/f-infra-design.md` §5 P2 and §10.

    // Raw match: all fields needed for dedup and finding emission.
    struct RawEntry {
        path: String,
        line_no: usize,
        content: String,
        label: &'static str,
        task_id: String,
        /// Ordering key: (done_at_or_max, numeric_task_id_or_max).
        /// Smaller = introduced earlier = the introducer.
        sort_key: (i64, u64),
    }

    let mut raw: Vec<RawEntry> = Vec::new();
    let mut unanswered: Vec<GitUnanswered> = Vec::new();
    let mut mainline = MainlineLines::new(ctx.git());
    let mainline_ref = MainlineRef::new();

    for meta in ctx.task_metadata().values() {
        // Optional single-task narrowing (mirrors p5_phantom_done::check_with_target).
        if let Some(target) = ctx.target_task_id()
            && meta.task_id != target
        {
            continue;
        }

        let sort_key = (
            meta.done_at.unwrap_or(i64::MAX),
            meta.task_id.parse::<u64>().unwrap_or(u64::MAX),
        );
        let source = AddedLineSource::resolve(meta, ctx.git());

        // Perf note: coalesce paths per task into a single
        //   `git diff main..task/<id> -- <p1> <p2> ...` invocation.
        //   Reference: docs/architecture-audit/f-infra-design.md §5 P2.
        for path in &meta.files {
            if crate::source_shape::is_test_path(path) { continue; }
            if !is_code_ext(path) { continue; }
            if path.starts_with(ptodo::AUDIT_CRATE_PREFIX) { continue; }

            // A stale match is dropped before the Phase-2 dedup, so it can
            // never win introducer attribution over a live re-introduction.
            let added = match source.added_lines(ctx.git(), &mainline_ref, path) {
                Ok(added) => added,
                Err(error) => {
                    unanswered.push(GitUnanswered {
                        task_id: meta.task_id.clone(),
                        item: path.clone(),
                        error,
                    });
                    continue;
                }
            };
            let current = scan_file_added_lines(&added)
                .into_iter()
                .filter(|(_, content, _)| {
                    !(source.can_be_stale() && mainline.known_absent(path, content))
                });
            for (line_no, content, label) in current {
                raw.push(RawEntry {
                    path: path.clone(),
                    line_no,
                    content,
                    label,
                    task_id: meta.task_id.clone(),
                    sort_key,
                });
            }
        }
    }

    // Phase 2 — de-dup by (path, line_no, content), keeping the introducer
    // (smallest sort_key = earliest done_at; tie-break ascending numeric task_id).
    // Window-wide attribution re-reports a shared location under every task whose
    // diff surfaces it; collapsing here attributes each location exactly once.
    let mut dedup: std::collections::HashMap<(String, usize, String), RawEntry> =
        std::collections::HashMap::new();
    for entry in raw {
        let key = (entry.path.clone(), entry.line_no, entry.content.clone());
        let keep = match dedup.get(&key) {
            None => true,
            Some(existing) => entry.sort_key < existing.sort_key,
        };
        if keep {
            dedup.insert(key, entry);
        }
    }

    // Phase 3 — group winners by (task_id, path). The live-owner rule runs
    // here, on the winner, because it turns on who introduced the line.
    let mut groups: GroupMap = std::collections::HashMap::new();
    let unowned = dedup
        .into_values()
        .filter(|entry| !cites_live_owner(&entry.content, &entry.task_id, ctx.task_metadata()));
    for entry in unowned {
        groups
            .entry((entry.task_id, entry.path))
            .or_default()
            .push((entry.line_no, entry.content, entry.label));
    }

    // Phase 4 — emit one Finding per (task_id, path); sort for determinism.
    let mut findings = Vec::new();
    let mut group_keys: Vec<(String, String)> = groups.keys().cloned().collect();
    group_keys.sort();

    for (task_id, path) in group_keys {
        let mut matches = groups.remove(&(task_id.clone(), path.clone())).unwrap();
        matches.sort_by_key(|(ln, _, _)| *ln);

        // Phase-4 severity: Low when (a) the task title signals stub/placeholder,
        // OR (b) every match in the group is a `// fixme` maintenance label
        // (documented permanent maintenance trap, weaker signal than `// stub`
        // or `// placeholder`). Mixed groups (fixme + other families) stay Medium.
        let severity = ctx.task_metadata()
            .get(&task_id)
            .map(|m| {
                if title_signals_stub(&m.title)
                    || matches.iter().all(|(_, _, label)| *label == "// fixme")
                {
                    Severity::Low
                } else {
                    Severity::Medium
                }
            })
            .unwrap_or(Severity::Medium);

        let summary = {
            let count = matches.len();
            let details: Vec<String> = matches
                .iter()
                .map(|(ln, snippet, label)| {
                    // Use char-boundary-safe truncation: count Unicode scalar
                    // values rather than bytes so a multi-byte character that
                    // straddles byte 60 never causes a panic.
                    let snip = if snippet.chars().count() > 60 {
                        let head: String = snippet.chars().take(60).collect();
                        format!("{head}…")
                    } else {
                        snippet.clone()
                    };
                    format!("line {} [{}]: {}", ln, label, snip.trim())
                })
                .collect();
            format!(
                "{} stub marker(s) in added lines of {}: {}",
                count,
                path,
                details.join("; ")
            )
        };

        findings.push(
            Finding::for_task(Kind::P2ConsumerStub, severity, task_id, summary)
                .with_evidence(EvidenceRef::File { path }),
        );
    }

    findings.extend(git_unexamined(
        Pattern::P2ConsumerStub,
        pattern_flag::P2,
        &unanswered,
    ));
    findings
}
