//! P5's corroboration core: the git questions P5 asks of main, and the sweep's
//! ordered rescues that turn an uncorroborated done claim into a verdict.

use crate::git_ops::covers;
use crate::kind::Kind;
use crate::{
    AuditContext, DoneProvenance, EvidenceRef, Finding, GitCommit, GitError, Severity, TaskMetadata,
};
use std::cell::RefCell;
use std::collections::HashMap;

/// The git ref the detector diffs claimed commits *against*. Production runs
/// against `main`; the integration tests configure their `MockGitOps` with
/// this exact string so the keys line up.
pub(super) const MAIN_BASE: &str = "main";

/// `Ok(true)` when the files list is non-empty AND every `meta.files` entry is
/// tracked on `MAIN_BASE` (via [`crate::GitOps::path_tracked_on`]); `Ok(false)`
/// as soon as git answers that one is not; `Err` for the first entry git left
/// unanswered before that.
///
/// The non-empty guard prevents false-low downgrades for tasks with no declared
/// deliverables. The predicate behind [`deliverables_tracked_on_main`], the
/// last rescue of both [`NO_COMPLETION_EVENT_RESCUES`] and
/// [`UNCOVERED_DELTA_RESCUES`].
fn try_all_files_tracked_on_main(
    ctx: &AuditContext,
    meta: &TaskMetadata,
) -> Result<bool, GitError> {
    if meta.files.is_empty() {
        return Ok(false);
    }
    for p in &meta.files {
        if !ctx.git().path_tracked_on(MAIN_BASE, p)? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Verdict of the substring-collision filter for ONE `log_grep` hit.
///
/// Three-valued on purpose. `git log --grep` matches the WHOLE commit message
/// (subject + body + trailers), but [`crate::LOG_GREP_FORMAT`] (`%H%x09%s`)
/// carries only the subject — so for a hit whose subject does not contain the
/// id at all, the match necessarily came from text this process never sees and
/// the collision question is simply **unanswerable** from the data at hand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SubjectMatch {
    /// The subject contains the id with at least one non-ASCII-digit boundary.
    WholeNumber,
    /// The subject contains the id, but EVERY occurrence is digit-adjacent —
    /// i.e. it is part of a different, longer number ("5937" for id "593").
    DigitCollision,
    /// The subject does not contain the id at all: git matched on the body or a
    /// trailer, which `log_grep` does not return.
    NotInSubject,
}

/// Classify how `subject` references `task_id`, for the substring-collision
/// filter. See [`SubjectMatch`] for the three outcomes.
///
/// Filtering Rust-side (rather than changing the `--grep` pattern) keeps the
/// [`crate::GitOps::log_grep`] contract unchanged, works identically for
/// `MockGitOps`, and avoids depending on git's BRE/ERE word-boundary support.
///
/// Only DIGIT neighbours disqualify a match, so non-numeric ids ("H1T1",
/// "REGR1", "6345D") behave exactly as before — the criterion is "is this a
/// different, longer number", not "is this a word boundary".
fn classify_subject_match(subject: &str, task_id: &str) -> SubjectMatch {
    if task_id.is_empty() {
        return SubjectMatch::NotInSubject;
    }
    let mut seen_any = false;
    for (pos, m) in subject.match_indices(task_id) {
        seen_any = true;
        let before_ok = subject[..pos]
            .chars()
            .next_back()
            .is_none_or(|c| !c.is_ascii_digit());
        let after_ok = subject[pos + m.len()..]
            .chars()
            .next()
            .is_none_or(|c| !c.is_ascii_digit());
        if before_ok && after_ok {
            return SubjectMatch::WholeNumber;
        }
    }
    if seen_any {
        SubjectMatch::DigitCollision
    } else {
        SubjectMatch::NotInSubject
    }
}

/// True iff a `log_grep` hit should still count as task-referencing.
///
/// Drops ONLY the hits that are demonstrably collisions: the subject contains
/// the id and every occurrence sits inside a longer number. A hit whose subject
/// does not mention the id at all is KEPT — git matched it on the body or a
/// trailer, and dropping it would silently narrow the filter from "reject
/// digit-collisions" into "reject every body-only reference", turning a
/// legitimate landing commit into a false High (sweep) or a wrongful refusal
/// (pre-done gate). MEASURED on the live repo: `git log main --grep=6200`
/// returns `1881ede9ac docs(6211): …` and `09de21ab8e Merge main into
/// task/6211`, neither of whose subjects contains `6200`.
///
/// # Known limitation (deliberate)
///
/// The residual case — a body-only reference that is ALSO a digit collision —
/// is not adjudicable here, because [`crate::LOG_GREP_FORMAT`] never carries
/// the body. Such a hit is kept, exactly as it was before the collision filter
/// existed. Closing it would mean widening `GitCommit` with the message body
/// (a public-struct change) or pushing an ERE at the `--grep` seam; both were
/// judged out of proportion to a rescue leg that only ever downgrades or
/// corroborates.
fn hit_references_task(subject: &str, task_id: &str) -> bool {
    classify_subject_match(subject, task_id) != SubjectMatch::DigitCollision
}

/// `git log <MAIN_BASE> --grep=<task_id>`, with substring collisions removed.
///
/// The single entry point for every `log_grep`-based rescue, so the sites
/// cannot drift on what counts as a task-referencing commit. `Err` when git
/// did not answer, which no caller may read as "no commit references this
/// task": in the sweep that would turn a missing rescue into a High, and at
/// the pre-done gate into the first half of a blocking refusal.
pub(super) fn try_task_referencing_commits(
    ctx: &AuditContext,
    task_id: &str,
) -> Result<Vec<GitCommit>, GitError> {
    Ok(ctx
        .git()
        .log_grep(MAIN_BASE, task_id)?
        .into_iter()
        .filter(|c| hit_references_task(&c.subject, task_id))
        .collect())
}

/// Per-invocation memo for `git merge-base --is-ancestor <commit> <MAIN_BASE>`.
///
/// The single place the `is_ancestor` fork is issued within one `check_one`,
/// so the same SHA is never re-forked: the primary delta tests `prov.commit`
/// (via [`changed_paths_for_claim`], which remains the sole ancestry *policy*
/// decision point), and a task-referencing commit's delta commonly tests the
/// same SHA again.
/// One `HashMap` lookup replaces a ~57 ms fork, which matters most on the
/// pre-done path (held inside fused-memory's per-project write lock).
///
/// Deliberately NOT pre-seeded BY DEFAULT. `git log <MAIN_BASE> --grep=…`
/// lists only commits reachable from `MAIN_BASE`, so a `log_grep`-derived SHA
/// is an ancestor by construction — but baking that in here would move the
/// ancestry decision out of [`changed_paths_for_claim`] and silently change
/// behaviour for every caller (including `MockGitOps`) whose `log_grep`
/// answers are not real ancestors. Instead, a call site that can prove the
/// invariant LOCALLY asserts it via [`AncestryCache::prime`]; the only such
/// caller is `check_pre_done_landing`, where the whole candidate list is
/// `log_grep`-derived and the fork cost is paid inside a held write lock.
///
/// An unanswered fork is cached as unanswered, so each consumer states its own
/// policy for it: [`AncestryCache::is_ancestor_of_main`] reads it as
/// not-an-ancestor, and [`changed_paths_for_claim`] as a delta git did not give.
#[derive(Default)]
pub(super) struct AncestryCache(HashMap<String, Result<bool, GitError>>);

impl AncestryCache {
    /// Record a known ancestry answer without forking.
    ///
    /// For a caller that can prove the answer from where the SHA came from.
    /// Misuse is a correctness bug, not a performance one: a wrong `true`
    /// sends [`changed_paths_for_claim`] down the `<commit>^1..<commit>` arm
    /// for a commit that is not on main. See the invariant named at the one
    /// call site in `check_pre_done_landing`.
    pub(super) fn prime(&mut self, commit: &str, is_ancestor: bool) {
        self.0.insert(commit.to_string(), Ok(is_ancestor));
    }

    /// Whether `commit` is an ancestor of [`MAIN_BASE`], `Err` when git did not
    /// answer.
    fn try_is_ancestor_of_main(
        &mut self,
        ctx: &AuditContext,
        commit: &str,
    ) -> Result<bool, GitError> {
        self.0
            .entry(commit.to_string())
            .or_insert_with(|| ctx.git().is_ancestor(commit, MAIN_BASE))
            .clone()
    }

    /// An unanswered fork reads as not-an-ancestor: the claimed commit being
    /// unreachable is the premise of a High, not a degraded read of one.
    fn is_ancestor_of_main(&mut self, ctx: &AuditContext, commit: &str) -> bool {
        self.try_is_ancestor_of_main(ctx, commit) == Ok(true)
    }
}

/// The set of paths a claimed commit contributes, choosing the diff base by
/// ancestry.
///
/// `main..<commit>` is a two-point TREE diff. Once `<commit>` is an ancestor of
/// main the two trees agree on exactly the paths the commit introduced, so the
/// task's own files are EXCLUDED by construction and the leg can never
/// corroborate a landed task — what comes back is the reverse-delta of whatever
/// landed afterwards. MEASURED on the live repo: for merge `bc8f74a4d4`,
/// `main..M` returned 6 paths and all six of that task's own files were absent
/// from the set. Post-merge the correct question is "what did this commit
/// change", i.e. `<commit>^1..<commit>`.
///
/// The ancestry answer goes through `ancestry` ([`AncestryCache`]) so a SHA
/// tested by an earlier leg of the same `check_one` costs a map lookup rather
/// than a second `git merge-base` fork. `Err` is the delta git did not give:
/// either the diff failed, or the ancestry question went unanswered and so
/// neither diff is known to be the right one — reading that as not-an-ancestor
/// would hand an ancestor's caller the degenerate reverse delta above. Each
/// caller states what `Err` means for its own verdict.
pub(super) fn changed_paths_for_claim(
    ctx: &AuditContext,
    commit: &str,
    ancestry: &mut AncestryCache,
) -> Result<Vec<String>, GitError> {
    if ancestry.try_is_ancestor_of_main(ctx, commit)? {
        ctx.git().changed_paths_in_commit(commit)
    } else {
        // Pre-merge D-1 case: `<commit>` is an un-landed branch tip, so
        // `main..<tip>` IS the branch delta and is correct.
        ctx.git().diff_changed_paths(MAIN_BASE, commit)
    }
}

/// The sweep's verdict on a task whose provenance `prov` does not corroborate
/// on its own, or `None` when it does.
///
/// Two claim gaps send a task to the rescues, each with its own ordered list
/// ([`Gap::rescues`]): a kind="merged" claim with no task_completed event in
/// runs.db, and a claimed delta that leaves declared entries uncovered.
///
/// runs.db answers through `task_completed`, in three states: `Some(true)` (the
/// event exists, so git corroborates), `Some(false)` (the event is genuinely
/// missing: the orchestrator never recorded the completion, memory
/// `procedural_runs_db_forensics.md`), and `None` (runs.db could not answer
/// this run). `None` is not "no event": only the runs.db leg is skipped, the
/// git-diff leg still runs, and the loss is reported once for the whole run
/// through the prefetch's DbUse, never as a per-task finding.
fn sweep_verdict(
    ctx: &AuditContext,
    meta: &TaskMetadata,
    prov: &DoneProvenance,
    task_completed: Option<bool>,
) -> Option<Verdict> {
    let cx = CheckCtx::new(ctx);
    let claim = |gap| Claim {
        meta,
        commit: prov.commit.as_deref(),
        gap,
    };
    if prov.kind.as_deref() == Some("merged") && task_completed == Some(false) {
        return Some(corroborate(claim(Gap::NoCompletionEvent), &cx));
    }

    // No files claimed → nothing for the git-diff leg to corroborate. A
    // merged task's runs.db event already corroborates it without a file
    // list, and a runs.db that could not answer is the run's one degradation
    // report.
    if meta.files.is_empty() {
        return None;
    }

    // The claimed commit's own delta must cover every declared entry. A
    // kind="found_on_main" claim with no commit (the work was discovered on
    // main rather than merged through) covers nothing, and the rescues take
    // over. So does a delta git did not give (the diff, or the ancestry
    // question choosing it): the claim is then uncorroborated, which is the
    // rescues' premise rather than a degraded read of it.
    let primary = match prov.commit.as_deref() {
        Some(commit) => cx.changed_paths_for_claim(commit).unwrap_or_default(),
        None => Vec::new(),
    };
    let missing = uncovered_by(&meta.files, &primary);
    if missing.is_empty() {
        return None;
    }
    Some(corroborate(claim(Gap::Uncovered(missing)), &cx))
}

/// The sweep's P5PhantomDone finding for `meta`, or `None` when its
/// provenance `prov` corroborates: [`sweep_verdict`] rendered by
/// [`verdict_finding`]. `task_completed` is runs.db's answer for the task,
/// in [`sweep_verdict`]'s three states.
pub(super) fn sweep_finding(
    ctx: &AuditContext,
    meta: &TaskMetadata,
    prov: &DoneProvenance,
    task_completed: Option<bool>,
) -> Option<Finding> {
    sweep_verdict(ctx, meta, prov, task_completed)
        .map(|verdict| verdict_finding(&meta.task_id, verdict))
}

/// A done task's claim the sweep could not corroborate directly: its
/// metadata, the commit its provenance names, and what that leaves unshown.
struct Claim<'m> {
    meta: &'m TaskMetadata,
    commit: Option<&'m str>,
    gap: Gap,
}

/// What a claim fails to show on its own.
enum Gap {
    /// kind="merged" and runs.db holds no task_completed event.
    NoCompletionEvent,
    /// The claimed commit's delta leaves these declared entries uncovered.
    Uncovered(Vec<String>),
}

impl Gap {
    /// The rescues asked of a claim with this gap, in order: the one place a
    /// gap is paired with its list, so a step written for one gap is never
    /// asked about the other.
    fn rescues(&self) -> &'static [RescueStep] {
        match self {
            Gap::NoCompletionEvent => &NO_COMPLETION_EVENT_RESCUES,
            Gap::Uncovered(_) => &UNCOVERED_DELTA_RESCUES,
        }
    }
}

/// What one task's rescues may ask: the audit context, plus the task's
/// [`AncestryCache`] memo, reachable only through [`CheckCtx::is_ancestor_of_main`]
/// and [`CheckCtx::changed_paths_for_claim`]. Scoped to one `check_one`, so
/// a SHA the primary delta tested, commonly the "Merge task/N into main"
/// commit a sibling rescue meets again, costs one `git merge-base` fork.
struct CheckCtx<'c> {
    audit: &'c AuditContext<'c>,
    ancestry: RefCell<AncestryCache>,
}

impl<'c> CheckCtx<'c> {
    fn new(audit: &'c AuditContext<'c>) -> Self {
        CheckCtx {
            audit,
            ancestry: RefCell::new(AncestryCache::default()),
        }
    }

    fn is_ancestor_of_main(&self, commit: &str) -> bool {
        self.ancestry
            .borrow_mut()
            .is_ancestor_of_main(self.audit, commit)
    }

    fn changed_paths_for_claim(&self, commit: &str) -> Result<Vec<String>, GitError> {
        changed_paths_for_claim(self.audit, commit, &mut self.ancestry.borrow_mut())
    }
}

/// One rescue: `Ok(Some)` when it corroborates the claim, `Ok(None)` when it
/// answered no, and `Err` when git left its question unanswered. An
/// unanswered rescue does not stop the list, since a later one may still
/// show the work landed, but it downgrades the final High (see
/// [`corroborate`]).
type RescueStep = fn(&Claim, &CheckCtx) -> Result<Option<Rescue>, GitError>;

/// The rescues for a claim with no completion event, in order. Ancestry
/// alone (not file presence) is enough to land the work here, yet every
/// rescue stays Low and inspectable rather than suppressing the claim.
const NO_COMPLETION_EVENT_RESCUES: [RescueStep; 3] = [
    ancestor_of_main,
    task_referencing_commits,
    deliverables_tracked_on_main,
];

/// The rescues for a claimed delta that leaves declared entries uncovered,
/// in order.
const UNCOVERED_DELTA_RESCUES: [RescueStep; 3] = [
    cargo_lock_only,
    task_referencing_commits,
    deliverables_tracked_on_main,
];

/// The first of its gap's rescues ([`Gap::rescues`]) that corroborates
/// `claim`, else phantom-done.
///
/// The phantom-done verdict is uncorroborated when any rescue question went
/// unanswered: a High rests on every rescue having answered "no". The first
/// failure names it (see [`note_git_failure`]). Only rescues arm it: an
/// ancestry or primary-delta failure on the CLAIMED commit reads as
/// not-an-ancestor / covers-nothing, which the rescues exist to second-guess.
fn corroborate(claim: Claim, cx: &CheckCtx) -> Verdict {
    let mut degraded: Option<String> = None;
    for step in claim.gap.rescues() {
        match step(&claim, cx) {
            Ok(Some(rescue)) => return Verdict::Landed(rescue),
            Ok(None) => {}
            Err(e) => note_git_failure(&mut degraded, &e),
        }
    }
    let shortfall = match claim.gap {
        Gap::NoCompletionEvent => Shortfall::NoCompletionEvent,
        Gap::Uncovered(_) => {
            Shortfall::AbsentFromMain(absent_from_main(cx, claim.meta, &mut degraded))
        }
    };
    Verdict::PhantomDone {
        degraded,
        shortfall,
    }
}

/// The claimed commit is an ancestor of main, so the work is literally on
/// main whatever runs.db's gap (a rebuild coverage gap, a recycled task id).
///
/// Listed only for a claim with no completion event ([`Gap::rescues`]): under
/// an uncovered delta the claimed commit's ancestry already chose the delta
/// that fell short. An unanswered ancestry question reads as no, never `Err`:
/// the claimed commit being unreachable is the premise of a High, not a
/// degraded read of one.
fn ancestor_of_main(claim: &Claim, cx: &CheckCtx) -> Result<Option<Rescue>, GitError> {
    let Gap::NoCompletionEvent = claim.gap else {
        unreachable!("Gap::rescues lists ancestor_of_main only under Gap::NoCompletionEvent");
    };
    Ok(claim
        .commit
        .filter(|commit| cx.is_ancestor_of_main(commit))
        .map(|commit| Rescue::AncestorOfMain {
            commit: commit.to_string(),
        }))
}

/// Main absorbed an unrelated dependency bump after the task wrote its
/// lockfile: the lone uncovered entry is a Cargo.lock and every other
/// declared entry corroborates (see [`lone_cargo_lock`] for why a task
/// declaring only Cargo.lock does not qualify). Listed only for an uncovered
/// delta ([`Gap::rescues`]). Memory:
/// `project_post_merge_equivalence_false_positive_cargo_lock.md`.
fn cargo_lock_only(claim: &Claim, _cx: &CheckCtx) -> Result<Option<Rescue>, GitError> {
    let Gap::Uncovered(missing) = &claim.gap else {
        unreachable!("Gap::rescues lists cargo_lock_only only under Gap::Uncovered");
    };
    let lockfile = lone_cargo_lock(missing, claim.meta.files.len());
    Ok(lockfile.map(|lockfile| Rescue::CargoLockOnly {
        lockfile: lockfile.to_string(),
    }))
}

/// Commits on main that reference the task id, through
/// [`try_task_referencing_commits`]: the branch may have been reaped and the
/// claimed commit be unresolvable, yet a `Merge task/<id> into main` on main
/// shows the work landed.
///
/// With no completion event, any such commit lands the claim. Against an
/// uncovered delta, their deltas are unioned: covering every uncovered entry
/// is a convergent fast-forward (memory
/// `project_unblock_convergent_ff_worktree_reap.md`), citing only the
/// commits that contribute; otherwise reachability alone still lands it,
/// with the entries left unconfirmed. Either way this rescue intercepts
/// before [`deliverables_tracked_on_main`], which is why
/// `hit_references_task` filters digit collisions ("Merge task/5937 into
/// main" must not rescue task 593): such a match is a false NEGATIVE, a
/// genuine phantom-done silently downgraded to Low.
///
/// A commit's delta goes through [`CheckCtx::changed_paths_for_claim`]
/// rather than `changed_paths_in_commit`: `log_grep(main, …)` returns only
/// ancestors of main, but leaning on that unwritten invariant here would go
/// silently wrong the day a caller passes a non-ancestor. A delta git did
/// not give covers nothing; with such commits present every outcome is Low,
/// so it downgrades no High.
fn task_referencing_commits(claim: &Claim, cx: &CheckCtx) -> Result<Option<Rescue>, GitError> {
    let commits = try_task_referencing_commits(cx.audit, &claim.meta.task_id)?;
    if commits.is_empty() {
        return Ok(None);
    }
    let Gap::Uncovered(missing) = &claim.gap else {
        return Ok(Some(Rescue::ReferencedWithoutEvent { commits }));
    };
    let mut landed: Vec<String> = Vec::new();
    let mut contributing: Vec<GitCommit> = Vec::new();
    for commit in &commits {
        let delta = cx.changed_paths_for_claim(&commit.sha).unwrap_or_default();
        if delta.iter().any(|p| missing.iter().any(|m| covers(m, p))) {
            contributing.push(commit.clone());
        }
        landed.extend(delta);
    }
    let unconfirmed = uncovered_by(missing, &landed);
    if unconfirmed.is_empty() {
        return Ok(Some(Rescue::ConvergentFastForward {
            contributing,
            missing: missing.clone(),
        }));
    }
    let cited = if contributing.is_empty() {
        commits
    } else {
        contributing
    };
    Ok(Some(Rescue::ReferencedUnconfirmed { cited, unconfirmed }))
}

/// Every declared entry resolves to a tracked file or directory on main
/// (through [`try_all_files_tracked_on_main`]), so the work landed and only
/// the provenance pointer is stale: a recycled task id, or a runs.db rebuild
/// whose squashed commit was later gc'd.
///
/// Presence is necessary but NOT sufficient (a file can exist yet lack the
/// wired symbol, e.g. task 3803's unwired resolve_unit_expr), so the verdict
/// stays Low and inspectable. Only `path_tracked_on` is asked, not
/// `is_gitignored`: a gitignored entry absent from main keeps the claim
/// unlanded, and `check_gitignored` reports the gitignored aspect
/// separately.
fn deliverables_tracked_on_main(claim: &Claim, cx: &CheckCtx) -> Result<Option<Rescue>, GitError> {
    if !try_all_files_tracked_on_main(cx.audit, claim.meta)? {
        return Ok(None);
    }
    Ok(Some(match &claim.gap {
        Gap::NoCompletionEvent => Rescue::TrackedWithoutEvent {
            files: claim.meta.files.clone(),
        },
        Gap::Uncovered(missing) => Rescue::TrackedDespiteUnreachableCommit {
            missing: missing.clone(),
        },
    }))
}

/// The declared entries `path_tracked_on` does not show on main, for a
/// phantom-done verdict's evidence. Asked only once every rescue answered
/// no, so the healthy sweep never pays a second ls-tree per entry. An entry
/// git left unanswered stays listed, since it was not shown present, and
/// latches `degraded`.
fn absent_from_main(
    cx: &CheckCtx,
    meta: &TaskMetadata,
    degraded: &mut Option<String>,
) -> Vec<String> {
    let mut absent = Vec::new();
    for p in &meta.files {
        let present = cx
            .audit
            .git()
            .path_tracked_on(MAIN_BASE, p)
            .unwrap_or_else(|e| {
                note_git_failure(degraded, &e);
                false
            });
        if !present {
            absent.push(p.clone());
        }
    }
    absent
}

/// Record `e` as the reason a verdict is uncorroborated, unless an earlier
/// failure already is: the first names one concrete question an operator can
/// re-ask by hand, and `RealGitOps` prints a breadcrumb for each.
fn note_git_failure(degraded: &mut Option<String>, e: &GitError) {
    degraded.get_or_insert_with(|| {
        let why = e.stderr.lines().next().unwrap_or_default();
        format!("{}: {why}", e.command)
    });
}

/// The declared entries no `landed` path [`covers`].
fn uncovered_by(declared: &[String], landed: &[String]) -> Vec<String> {
    declared
        .iter()
        .filter(|d| !landed.iter().any(|l| covers(d, l)))
        .cloned()
        .collect()
}

/// The sole missing entry, when it is a `Cargo.lock` file (top-level or
/// nested — e.g. `fuzz/Cargo.lock`, `examples/foo/Cargo.lock`). Matches by
/// the path's final segment so nested lockfiles still benefit from the
/// downgrade.
///
/// Precondition: `total_files > 1`. At least one other `metadata.files` entry
/// must exist for the "every other entry corroborates" justification to hold.
/// Pass `meta.files.len()` at the call site; when the task claims only
/// Cargo.lock, this returns `None` and the caller falls through to the
/// sibling-FF rescue path.
fn lone_cargo_lock(missing: &[String], total_files: usize) -> Option<&str> {
    match missing {
        [lockfile]
            if total_files > 1
                && std::path::Path::new(lockfile).file_name()
                    == Some(std::ffi::OsStr::new("Cargo.lock")) =>
        {
            Some(lockfile)
        }
        _ => None,
    }
}

/// What the sweep concluded about a claim whose provenance does not
/// corroborate on its own. Rendered by [`verdict_finding`], the one place a
/// sweep corroboration verdict becomes text and evidence.
enum Verdict {
    /// A rescue showed the work landed: rendered Low.
    Landed(Rescue),
    /// No rescue did: rendered High, or Low behind `[uncorroborated: git
    /// failed — <reason>] ` when `degraded` names a rescue question git left
    /// unanswered, since a High must rest on evidence actually gathered.
    PhantomDone {
        degraded: Option<String>,
        shortfall: Shortfall,
    },
}

/// A rescue that corroborated a claim, carrying what its text and evidence
/// cite. Each variant is one rescue under one claim gap, so each renders one
/// text: the sibling and deliverables rescues read differently when runs.db
/// holds no completion event than when the claimed delta left entries
/// uncovered.
enum Rescue {
    /// No completion event, but the claimed commit is an ancestor of main.
    AncestorOfMain { commit: String },
    /// No completion event, but these task-referencing commits are on main.
    ReferencedWithoutEvent { commits: Vec<GitCommit> },
    /// No completion event, but every declared entry, `files`, is tracked
    /// on main.
    TrackedWithoutEvent { files: Vec<String> },
    /// The claimed delta covers every declared entry except one Cargo.lock.
    CargoLockOnly { lockfile: String },
    /// The `contributing` task-referencing commits on main cover every entry
    /// the claimed delta left `missing`.
    ConvergentFastForward {
        contributing: Vec<GitCommit>,
        missing: Vec<String>,
    },
    /// Task-referencing commits are on main, but their deltas leave
    /// `unconfirmed` uncovered; `cited` are the contributors, or every such
    /// commit when none contributed.
    ReferencedUnconfirmed {
        cited: Vec<GitCommit>,
        unconfirmed: Vec<String>,
    },
    /// Every declared entry is tracked on main, though the claimed delta left
    /// `missing` uncovered.
    TrackedDespiteUnreachableCommit { missing: Vec<String> },
}

/// What a phantom-done verdict rests on.
enum Shortfall {
    /// kind="merged" with no task_completed event in runs.db.
    NoCompletionEvent,
    /// These declared entries are not tracked on main, an entry git left
    /// unanswered included.
    AbsentFromMain(Vec<String>),
}

/// The P5PhantomDone finding for the sweep's `verdict` on `task_id`.
fn verdict_finding(task_id: &str, verdict: Verdict) -> Finding {
    let (severity, detail, evidence) = match verdict {
        Verdict::Landed(Rescue::AncestorOfMain { commit }) => (
            Severity::Low,
            "deliverable present (claimed commit is an ancestor of main); no task_completed \
             event in runs.db — stale/rebuilt provenance, not phantom-done"
                .to_string(),
            // The sha alone is the inspectable locator: an empty subject
            // spares a `git log` round-trip.
            vec![
                runs_db_completion_evidence(task_id),
                EvidenceRef::Commit {
                    sha: commit,
                    subject: String::new(),
                },
            ],
        ),
        Verdict::Landed(Rescue::ReferencedWithoutEvent { commits }) => (
            Severity::Low,
            format!(
                "task-id-referencing commit reachable on main (landed, not phantom-done); no \
                 task_completed event in runs.db — stale/rebuilt provenance or reaped branch \
                 (task {task_id})"
            ),
            commits
                .into_iter()
                .map(cited_commit)
                .chain([runs_db_completion_evidence(task_id)])
                .collect(),
        ),
        Verdict::Landed(Rescue::TrackedWithoutEvent { files }) => (
            Severity::Low,
            format!(
                "deliverable present on main (every metadata.files entry resolves to a tracked \
                 path); no task_completed event in runs.db — stale/rebuilt provenance, not \
                 phantom-done (task {task_id})"
            ),
            vec![
                EvidenceRef::MetadataFiles { entries: files },
                runs_db_completion_evidence(task_id),
            ],
        ),
        Verdict::Landed(Rescue::CargoLockOnly { lockfile }) => (
            Severity::Low,
            "Cargo.lock-only divergence: every other metadata.files entry corroborates; main \
             absorbed an unrelated lockfile change after this task merged"
                .to_string(),
            vec![EvidenceRef::MetadataFiles {
                entries: vec![lockfile],
            }],
        ),
        Verdict::Landed(Rescue::ConvergentFastForward {
            contributing,
            missing,
        }) => (
            Severity::Low,
            "convergent fast-forward: claimed commit not reachable but sibling commit(s) on \
             main cover every missing metadata.files entry"
                .to_string(),
            contributing
                .into_iter()
                .map(cited_commit)
                .chain([EvidenceRef::MetadataFiles { entries: missing }])
                .collect(),
        ),
        Verdict::Landed(Rescue::ReferencedUnconfirmed { cited, unconfirmed }) => (
            Severity::Low,
            format!(
                "task-id-referencing commit reachable on main (not phantom-done); claimed \
                 commit unresolvable / diff unreliable — {} metadata.files entries not \
                 confirmed in sibling diffs (task {task_id})",
                unconfirmed.len()
            ),
            cited
                .into_iter()
                .map(cited_commit)
                .chain([EvidenceRef::MetadataFiles {
                    entries: unconfirmed,
                }])
                .collect(),
        ),
        // Cite the entries the claimed delta left uncovered, all shown present
        // on main, as the stale-provenance locator.
        Verdict::Landed(Rescue::TrackedDespiteUnreachableCommit { missing }) => (
            Severity::Low,
            "deliverable present on main (every metadata.files entry resolves to a tracked \
             file or directory) but claimed provenance commit not reachable — \
             stale-provenance, not phantom-done"
                .to_string(),
            vec![EvidenceRef::MetadataFiles { entries: missing }],
        ),
        Verdict::PhantomDone {
            degraded,
            shortfall,
        } => {
            let (detail, evidence) = match shortfall {
                Shortfall::NoCompletionEvent => (
                    "metadata.status=done but no task_completed event in runs.db",
                    runs_db_completion_evidence(task_id),
                ),
                Shortfall::AbsentFromMain(absent) => (
                    "metadata.files mismatch / commit not reachable from main",
                    EvidenceRef::MetadataFiles { entries: absent },
                ),
            };
            let (severity, detail) = match degraded {
                None => (Severity::High, detail.to_string()),
                Some(reason) => (
                    Severity::Low,
                    format!("[uncorroborated: git failed — {reason}] {detail}"),
                ),
            };
            (severity, detail, vec![evidence])
        }
    };
    Finding::for_task(Kind::P5PhantomDone, severity, task_id, detail).with_all_evidence(evidence)
}

/// The runs.db row whose absence a no-completion-event verdict cites.
fn runs_db_completion_evidence(task_id: &str) -> EvidenceRef {
    EvidenceRef::RunsDb {
        table: "events".to_string(),
        key: format!("task_id={task_id} AND event_type=task_completed"),
    }
}

fn cited_commit(commit: GitCommit) -> EvidenceRef {
    EvidenceRef::Commit {
        sha: commit.sha,
        subject: commit.subject,
    }
}
