//! P5's D-1 pre-done landing gate: with no persisted provenance, corroborate a
//! task's landing on main from its id and declared files, or refuse the flip.

use super::corroboration::{
    AncestryCache, MAIN_BASE, changed_paths_for_claim, try_task_referencing_commits,
};
use super::gitignore::GitignoreProbe;
use crate::git_ops::covers;
use crate::kind::Kind;
use crate::model::PreDonePosture;
use crate::{AuditContext, EvidenceRef, Finding, GitCommit, Severity, TaskMetadata};

/// Provenance-free landing corroboration for the D-1 pre-done hook.
///
/// Reached only from `check_one` under `CheckMode::PreDone` when
/// `done_provenance` is absent — which, at hook time, is *every* invocation
/// (the interceptor persists provenance only after the hook returns). With no
/// claimed commit and no persisted status to read, the only evidence available
/// is the task's own id and its declared `metadata.files`.
///
/// Ordered cheapest-first, because the hook runs inside fused-memory's
/// per-project write lock: every leg here delays every task mutation for the
/// project.
///
/// Returns `Some` (a refusal) only when a declared deliverable is genuinely
/// unaccounted for on main.
///
/// # Deliberate divergence from the sweep
///
/// Gitignored entries are dropped from the declared set here, whereas the
/// sweep's `deliverables_tracked_on_main` rescue deliberately KEEPS them,
/// as does the absent list its phantom-done verdict cites. Do not
/// "unify" the two: a gitignored path can never resolve on main by
/// construction, so blocking a state transition on one is a guaranteed false
/// positive, and refusing a transition is a far costlier error than a Low
/// sweep finding. The gitignored aspect already has its own channel — the
/// `P5MetadataFilesGitignored` Medium from `check_gitignored`. Memory:
/// `project_steward_metadata_files_gitignore_falsepositive.md`.
///
/// # Refuse only on evidence actually gathered
///
/// A refusal here is a High that BLOCKS a state transition, so an
/// infrastructure hiccup must not read as a genuine phantom-done. Six guards
/// ensure that: [`main_base_resolves`] probes the repo once before any
/// refusal; a sibling scan truncated at [`PRE_DONE_SIBLING_SCAN_CAP`] is
/// treated as incomplete; and on the four legs the refusal actually RESTS on
/// ([`crate::GitOps::is_gitignored`], which builds `declared`;
/// [`crate::GitOps::path_tracked_on`]; `try_task_referencing_commits`; and
/// each sibling's delta through `changed_paths_for_claim`) a per-call git
/// failure is recorded as an unanswered question rather than read as evidence.
/// Every one of them still EMITS the finding, but as an advisory `Low` that
/// cannot block the flip. The sweep's High verdicts follow the same rule
/// through `verdict_finding`.
///
/// A sibling's delta asks git one question here, its diff: the ancestry half
/// is primed from the `log_grep` reachability invariant (see the call site
/// below), so no `merge-base` fork is issued for a sibling. Were that priming
/// dropped, an unanswered ancestry fork would still surface as
/// `changed_paths_for_claim`'s `Err` and arm the advisory, never as the
/// degenerate tree diff.
///
/// The whole-repo [`main_base_resolves`] probe alone was not sufficient: it
/// cannot distinguish a per-call failure from a genuine observation, so with
/// `main` still resolving, one transient `ls-tree` error plus an empty
/// `log_grep` produced a blocking High against a legitimate done-flip.
///
/// The gitignore filter is not a mere pre-pass: subtracting the ignored subset
/// is what CONSTRUCTS `declared`, so a failed probe would silently supply the
/// first half of a blocking refusal. It is consulted through
/// `probe_gitignored` for that reason.
///
/// `probe` is the task's `git check-ignore` pass, run once by `check_task`,
/// so this leg costs no forks of its own.
pub(super) fn check_pre_done_landing(
    ctx: &AuditContext,
    meta: &TaskMetadata,
    probe: &GitignoreProbe,
) -> Option<Finding> {
    // Nothing corroboratable → nothing to refuse. Covers both the research /
    // ops / escalation task that legitimately lands no files, and the task
    // whose declared entries are all gitignored (equally uncorroboratable).
    // Pure in-memory filter against the shared set — no fork here.
    //
    // An entry whose probe FAILED deliberately stays in `declared`: dropping it
    // would mute the gate for that entry and let a genuine phantom-done through
    // as a clean flip. `probe.unprobed` arms the advisory channel below
    // instead, and only if such an entry survives to the refusal.
    let declared: Vec<String> = meta
        .files
        .iter()
        .filter(|p| !probe.ignored.iter().any(|g| g == *p))
        .cloned()
        .collect();
    if declared.is_empty() {
        return None;
    }

    // The healthy flip: every declared entry resolves to a tracked file or
    // directory on main. Costs |declared| × `git ls-tree` and no `git log` at
    // all — and, on this path, nothing else: the probe and the sibling scan
    // below run only once something is genuinely absent.
    //
    // An ls-tree ERROR is not "the declared deliverable is absent from main":
    // that would be evidence this leg never actually gathered. An errored
    // entry is still carried into the refusal set (the rescue leg below may
    // yet account for it, and if it clears everything the finding disappears
    // entirely), but it arms `degraded` so any SURVIVING refusal is emitted as
    // a non-blocking advisory Low.
    let mut degraded: Option<String> = None;
    let mut absent: Vec<String> = Vec::new();
    for p in &declared {
        match ctx.git().path_tracked_on(MAIN_BASE, p) {
            Ok(true) => {}
            Ok(false) => absent.push(p.clone()),
            Err(_) => {
                absent.push(p.clone());
                // First failure only: the reason names one concrete entry an
                // operator can re-check by hand, and `RealGitOps` has already
                // printed a per-failure `reify-audit:` breadcrumb carrying
                // git's own stderr for the rest.
                degraded.get_or_insert_with(|| {
                    format!("git degraded: ls-tree errored for declared entry {p}")
                });
            }
        }
    }
    if absent.is_empty() {
        return None;
    }

    // Something is absent, so we are now on the road to a refusal. Probe that
    // git is actually usable before spending the sibling scan on it, and before
    // reading "absent" as evidence rather than as the fail-safe default.
    if !main_base_resolves(ctx) {
        return Some(pre_done_refusal(
            meta,
            &absent,
            &[],
            Some("git degraded: MAIN_BASE did not resolve"),
            ctx.pre_done_posture(),
        ));
    }

    // Deletion / rename rescue. A task whose declared file was REMOVED by its
    // landing commit has path_tracked_on == false, yet the work landed. Only
    // the commit's OWN delta shows a deletion, which is why this leg depends on
    // `changed_paths_for_claim` — `main..<merge>` can never show it, since a
    // path absent from both trees is not in a two-point diff at all.
    //
    // The RENAME half of this rescue is not separable from the seam: git's
    // default rename detection collapses a rename to the destination path, so
    // the vanished source never reaches this loop and the entry declaring it is
    // refused. Both `GitOps` path-listing seams therefore pass `--no-renames`.
    // If that flag is ever dropped, this leg silently degrades to
    // deletion-only and the rename case regresses without a compile error.
    let mut still_absent = absent.clone();
    // As in the presence leg above, an empty candidate list from a FAILED
    // `git log --grep` is not evidence that no commit references this task,
    // and reading it as such is the second half of a wrongful refusal.
    let siblings = match try_task_referencing_commits(ctx, &meta.task_id) {
        Ok(s) => s,
        Err(_) => {
            degraded.get_or_insert_with(|| {
                "git degraded: log --grep errored, so no rescue candidate was inspected"
                    .to_string()
            });
            Vec::new()
        }
    };
    let mut contributing: Vec<&GitCommit> = Vec::new();
    let mut ancestry = AncestryCache::default();
    // INVARIANT, locally provable HERE and nowhere else in this module: every
    // candidate in `siblings` came from `git log <MAIN_BASE> --grep=…`, which
    // lists only commits REACHABLE FROM `MAIN_BASE` — the same relation
    // `git merge-base --is-ancestor <sha> <MAIN_BASE>` tests, against the same
    // ref, in the same repo, in the same process. The fork can therefore only
    // answer `true`, and issuing it is pure cost: without this priming each
    // inspected sibling pays TWO forks (ancestry + diff), i.e. up to
    // 2 × PRE_DONE_SIBLING_SCAN_CAP ≈ 5.7 s at the measured ~57 ms/fork,
    // inside fused-memory's per-project write lock against a 30 s hard timeout.
    //
    // Scoped to this call site on purpose: `changed_paths_for_claim` stays the
    // sole ancestry POLICY point, and the sweep's `task_referencing_commits`
    // rescue — whose candidates arrive the same way, but whose forks are not
    // paid under a lock — keeps asking git, so a `MockGitOps` fixture there
    // still reaches both arms.
    for c in &siblings {
        ancestry.prime(&c.sha, true);
    }
    let mut truncated = false;
    for (scanned, c) in siblings.iter().enumerate() {
        if still_absent.is_empty() {
            break;
        }
        if scanned >= PRE_DONE_SIBLING_SCAN_CAP {
            truncated = true;
            eprintln!(
                "reify-audit: pre-done landing scan capped at {PRE_DONE_SIBLING_SCAN_CAP} \
                 commits for task {} ({} candidates); {} entries left unchecked",
                meta.task_id,
                siblings.len(),
                still_absent.len()
            );
            break;
        }
        let covered = changed_paths_for_claim(ctx, &c.sha, &mut ancestry).unwrap_or_else(|_| {
            degraded
                .get_or_insert_with(|| format!("git degraded: diff errored for sibling {}", c.sha));
            Vec::new()
        });
        let before = still_absent.len();
        // Through [`covers`], not exact string equality: a declared entry
        // naming a DIRECTORY the landing commit removed or renamed away never
        // appears verbatim in a `--name-only` delta, which lists the individual
        // files beneath it, so equality alone would refuse that flip. Nor does
        // the healthy `path_tracked_on` leg mask it: `git ls-tree main --
        // crates/x/gone/` returns nothing for a directory the landing commit
        // removed.
        still_absent.retain(|p| !covered.iter().any(|c| covers(p, c)));
        if still_absent.len() < before {
            contributing.push(c);
        }
    }
    if still_absent.is_empty() {
        return None;
    }

    // A failed `check-ignore` downgrades only when an unanswered entry is
    // LOAD-BEARING for this refusal. `probe.unprobed` is task-wide, but the
    // refusal rests on `still_absent`: an entry git answered for keeps its full
    // blocking strength even when a DIFFERENT entry's probe errored, so one
    // transient spawn EAGAIN cannot disarm the gate for a genuine phantom-done
    // elsewhere in the same `metadata.files`.
    //
    // One entry is named, not all, and it must be a concrete one: the
    // `gitignore_unavailable` latch caps stderr at a single `check-ignore`
    // breadcrumb for the whole task, so unlike the per-failure ls-tree leg this
    // reason is the operator's only per-entry locator.
    let unanswered = probe
        .unprobed
        .iter()
        .find(|p| still_absent.contains(p))
        .map(|p| format!("git degraded: check-ignore errored for declared entry {p}"));
    // `check-ignore` ran before either leg above, so its reason leads when more
    // than one seam failed — first failure wins, as within `degraded` itself.
    // A recorded git failure in turn outranks truncation: it is the more
    // actionable reason, and all of them downgrade identically.
    let degraded = unanswered.or(degraded);
    let advisory = degraded.as_deref().or(truncated.then_some(
        "incomplete: sibling scan hit PRE_DONE_SIBLING_SCAN_CAP before exhausting candidates",
    ));
    Some(pre_done_refusal(
        meta,
        &still_absent,
        &contributing,
        advisory,
        ctx.pre_done_posture(),
    ))
}

/// One-fork probe that `MAIN_BASE` resolves in this repository:
/// `git merge-base --is-ancestor main main` is exit-0 iff `main` names a
/// commit, and an `Err` from [`crate::GitOps::is_ancestor`] when the ref, the
/// repo, or `git` itself is unavailable.
///
/// Used only on the pre-done refusal road — see the "refuse only on evidence
/// actually gathered" section of [`check_pre_done_landing`].
fn main_base_resolves(ctx: &AuditContext) -> bool {
    matches!(ctx.git().is_ancestor(MAIN_BASE, MAIN_BASE), Ok(true))
}

/// Build the pre-done refusal finding.
///
/// `advisory` carries the reason the evidence is incomplete (degraded git, a
/// truncated scan). When it is `Some`, the finding is forced to `Low` and
/// labelled — it is emitted for operator visibility but must not block a
/// done-flip, because the corroborating commit may simply be one we never
/// looked at. When it is `None` the severity follows `posture`, the run's
/// [`PreDonePosture`] break-glass.
fn pre_done_refusal(
    meta: &TaskMetadata,
    still_absent: &[String],
    contributing: &[&GitCommit],
    advisory: Option<&str>,
    posture: PreDonePosture,
) -> Finding {
    // Cite the commits we DID inspect alongside the absent set, so an operator
    // reading the refusal payload can inspect immediately rather than
    // re-deriving the candidate list by hand.
    let mut evidence: Vec<EvidenceRef> = contributing
        .iter()
        .map(|c| EvidenceRef::Commit {
            sha: c.sha.clone(),
            subject: c.subject.clone(),
        })
        .collect();
    evidence.push(EvidenceRef::MetadataFiles {
        entries: still_absent.to_vec(),
    });

    // Mark a downgraded refusal so an operator reading a Low in a log can tell
    // it apart from a naturally-Low rescue, and can tell the two downgrade
    // reasons (break-glass vs incomplete evidence) apart from each other.
    let (severity, prefix) = match (advisory, posture) {
        (Some(reason), _) => (Severity::Low, format!("[advisory — {reason}] ")),
        (None, PreDonePosture::Refuse) => (Severity::High, String::new()),
        (None, PreDonePosture::WarnOnly) => (Severity::Low, "[warn-only] ".to_string()),
    };

    Finding::for_task(
        Kind::P5PhantomDone,
        severity,
        &meta.task_id,
        format!(
            "{}pre-done gate: {} declared metadata.files entr{} neither tracked on main \
             nor covered by a task-referencing commit's own delta — refusing the \
             done-flip for task {}",
            prefix,
            still_absent.len(),
            if still_absent.len() == 1 { "y is" } else { "ies are" },
            meta.task_id
        ),
    )
    .with_all_evidence(evidence)
}

/// How many task-referencing commits the pre-done landing scan will inspect.
///
/// The hook runs INSIDE fused-memory's per-project write lock under a 30 s hard
/// timeout (`middleware/pre_done_hook.py`), so an unbounded scan would
/// head-of-line block every task mutation for that project. Measured on the
/// live repo: `git log main --grep=<id>` ≈ 73 ms and `git ls-tree main -- <p>`
/// ≈ 57 ms/path, so the cheap legs dominate the healthy case and this leg only
/// runs when something is genuinely absent. Truncation emits a breadcrumb
/// rather than silently reporting partial coverage as complete.
///
/// An inspected sibling costs exactly ONE fork — the diff — because the
/// ancestry answer is primed from the `log_grep` reachability invariant (see
/// the call site in [`check_pre_done_landing`]). The worst case is therefore
/// 50 × ~57 ms ≈ 2.9 s, not the ~5.7 s two forks per sibling would cost.
const PRE_DONE_SIBLING_SCAN_CAP: usize = 50;
