//! β cite-liveness lane: each canonical `#NNNN` marker cite is resolved
//! against the run's status census into `orphaned` (terminal),
//! `parked-on-anchor` (non-terminal `do_not_complete`) or `unknown-id`
//! (absent); one genuinely-live cite tracks the whole marker. Reference:
//! `docs/prds/reify-audit-ptodo-detector.md` §8.2–§8.4.

use crate::kind::{Kind, PtodoKind};
use crate::task_rows::{TaskStatuses, is_terminal_status};
use crate::{Finding, Severity, TaskMetadata};
use std::collections::HashMap;

/// §8.2/§8.3 liveness resolution: per cited marker, resolve each `#NNNN` id's
/// status against the run's status census and classify. A cite's
/// `do_not_complete` flag is read from its corpus entry, and is false when the
/// corpus does not hold the task.
///
/// §8.2 multi-cite rule — "one genuinely-live cite suffices for tracking":
/// genuinely-live = present ∧ non-terminal ∧ ¬do_not_complete. If ANY cite
/// is genuinely-live the marker is tracked and emits nothing. Otherwise every
/// dead cite is explained:
/// - present + terminal (done / cancelled) → `orphaned` (High; task η, #4559)
/// - present + non-terminal + `do_not_complete == true` → `parked-on-anchor`
///   (Medium; task ι, #4644): permanently-parked anchor, "parked not promised"
/// - absent → `unknown-id` (Medium; a task-store sync race must not hard-fail
///   verify)
///
/// All findings are [`Pattern::PTodo`](crate::Pattern::PTodo) findings located at the marker's line
/// (see [`Finding::at_line`]).
// G-allow: test-facing pub fn (mirrors resolve_inverse's pattern). MUST stay `pub` (not `pub(crate)`/`#[cfg(test)]`): its callers are the parent's check_with_stats (ptodo.rs, another file) and the tests/ptodo.rs integration test — a SEPARATE crate that cannot see crate-private or cfg(test)-gated items.
pub fn resolve_liveness(
    statuses: &TaskStatuses,
    corpus: &HashMap<String, TaskMetadata>,
    cited: &[(String, usize, Vec<u32>, String)],
) -> Vec<Finding> {
    let mut out = Vec::new();

    for (path, line, ids, text) in cited {
        // Resolve every cite once; remember each id's (status, dnc) pair.
        // `status` = None means the census does not hold the id.
        // `dnc`    = the corpus entry's do_not_complete (false when absent).
        let mut resolved: Vec<(u32, Option<&str>, bool)> = Vec::with_capacity(ids.len());
        let mut any_live = false;
        for &id in ids {
            let key = id.to_string();
            let status = statuses.status(&key);
            let dnc = corpus.get(&key).is_some_and(|task| task.do_not_complete);
            // Genuinely-live: present AND non-terminal AND not a parked anchor.
            if status.is_some_and(|s| !is_terminal_status(s)) && !dnc {
                any_live = true;
            }
            resolved.push((id, status, dnc));
        }

        // §8.2: a single genuinely-live cite tracks the whole marker → no finding.
        if any_live {
            continue;
        }

        for (id, status, dnc) in resolved {
            let finding = match status {
                Some(s) if is_terminal_status(s) => {
                    // Present and terminal → orphaned.
                    // task η (#4559): orphaned is actionable source-marker debt → High.
                    liveness_finding(
                        path,
                        Severity::High,
                        PtodoKind::Orphaned,
                        *line,
                        format!("#{id} status={s}: {text}"),
                    )
                }
                Some(s) if dnc => {
                    // Present, non-terminal, but do_not_complete=true → parked-on-anchor.
                    // Advisory Medium: a parked anchor is "parked, not promised" —
                    // the cited debt will never resolve but it is not broken work
                    // (task ι, #4644; PRD §8.3/§8.4).
                    liveness_finding(
                        path,
                        Severity::Medium,
                        PtodoKind::ParkedOnAnchor,
                        *line,
                        format!("#{id} status={s} (do_not_complete): {text}"),
                    )
                }
                Some(s) => {
                    // Non-terminal and NOT dnc — structurally unreachable: any such cite
                    // would have set `any_live = true` in the resolution loop above, and the
                    // §8.2 `if any_live { continue; }` guard would have skipped this entire
                    // emission loop before reaching here.
                    //
                    // Use debug_assert! so an invariant break surfaces immediately in
                    // debug/test builds while the release-mode audit sweep continues rather
                    // than aborting every running pattern. Fallback: skip this cite silently
                    // (emitting it as `unknown-id` would be confusing since that kind is
                    // documented to mean "absent from the census"; omission is the safer
                    // release-mode degradation).
                    debug_assert!(
                        false,
                        "genuinely-live cite (present, non-terminal, not do_not_complete) \
                         should have set any_live and been skipped before emission; \
                         id={id}, status={s:?}"
                    );
                    continue;
                }
                // Absent → unknown-id.
                // Stays Medium: a sync race (a freshly-filed cite not yet in the
                // census) must not hard-fail verify (PRD §8.4 D-unknown-id).
                None => liveness_finding(
                    path,
                    Severity::Medium,
                    PtodoKind::UnknownId,
                    *line,
                    format!("#{id}: {text}"),
                ),
            };
            out.push(finding);
        }
    }

    out
}

/// Build a PTODO liveness [`Finding`] of `kind` at `line` of `path`.
///
/// `severity` is caller-supplied per-kind (task η, #4559): `orphaned` → High;
/// `unknown-id` → Medium. The inverse-lane kinds (`task-cites-deleted-path`,
/// `task-cites-renamed-path`, `task-cites-deprecated-dir`) are always Medium
/// and built in the inverse lane without calling this helper.
fn liveness_finding(
    path: &str,
    severity: Severity,
    kind: PtodoKind,
    line: usize,
    detail: String,
) -> Finding {
    Finding::at_line(Kind::PTodo(kind), severity, path, line, None, detail)
}
