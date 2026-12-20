//! β cite-liveness lane: each canonical `#NNNN` marker cite is resolved
//! against the run's status census into `orphaned` (terminal),
//! `parked-on-anchor` (non-terminal `do_not_complete`) or `unknown-id`
//! (absent); one genuinely-live cite tracks the whole marker. Reference:
//! `docs/prds/reify-audit-ptodo-detector.md` §8.2–§8.4.

use crate::kind::{Kind, PtodoKind};
use crate::task_rows::TaskStatuses;
use crate::task_status::TaskStatus;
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
/// - present + terminal (done / cancelled) → `orphaned`
/// - present + non-terminal + `do_not_complete == true` → `parked-on-anchor`
///   (a permanently-parked anchor: "parked, not promised")
/// - absent → `unknown-id`
///
/// Each kind's severity is `severity(kind)`: PTODO's one mapping, handed
/// down by the parent `ptodo` module so this lane never reaches it.
///
/// All findings are [`Pattern::PTodo`](crate::Pattern::PTodo) findings located at the marker's line
/// (see [`Finding::at_line`]). Its caller is the parent's `check_with_stats`;
/// integration tests reach the lane through that public sweep
/// (`tests/ptodo_liveness.rs`).
pub(crate) fn resolve_liveness(
    statuses: &TaskStatuses,
    corpus: &HashMap<String, TaskMetadata>,
    cited: &[(String, usize, Vec<u32>, String)],
    severity: fn(PtodoKind) -> Severity,
) -> Vec<Finding> {
    let mut out = Vec::new();

    for (path, line, ids, text) in cited {
        // Resolve every cite once; remember each id's (status, dnc) pair.
        // `status` = None means the census does not hold the id.
        // `dnc`    = the corpus entry's do_not_complete (false when absent).
        let mut resolved: Vec<(u32, Option<&TaskStatus>, bool)> = Vec::with_capacity(ids.len());
        let mut any_live = false;
        for &id in ids {
            let key = id.to_string();
            let status = statuses.status(&key);
            let dnc = corpus.get(&key).is_some_and(|task| task.do_not_complete);
            // Genuinely-live: present AND non-terminal AND not a parked anchor.
            if status.is_some_and(|s| !s.is_terminal()) && !dnc {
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
                Some(s) if s.is_terminal() => {
                    // Present and terminal → orphaned.
                    liveness_finding(
                        path,
                        severity,
                        PtodoKind::Orphaned,
                        *line,
                        format!("#{id} status={s}: {text}"),
                    )
                }
                Some(s) if dnc => {
                    // Present, non-terminal, but do_not_complete=true → parked-on-anchor.
                    liveness_finding(
                        path,
                        severity,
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
                None => liveness_finding(
                    path,
                    severity,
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

/// Build a PTODO liveness [`Finding`] of `kind` at `line` of `path`, at
/// `severity(kind)`.
fn liveness_finding(
    path: &str,
    severity: fn(PtodoKind) -> Severity,
    kind: PtodoKind,
    line: usize,
    detail: String,
) -> Finding {
    Finding::at_line(Kind::PTodo(kind), severity(kind), path, line, None, detail)
}
