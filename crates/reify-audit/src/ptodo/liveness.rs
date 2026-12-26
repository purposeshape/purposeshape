//! β cite-liveness lane: each canonical `#NNNN` marker cite is resolved
//! against the run's status census into `orphaned` (terminal),
//! `parked-on-anchor` (non-terminal `do_not_complete`) or `unknown-id`
//! (absent); one genuinely-live cite tracks the whole marker. Reference:
//! `docs/prds/reify-audit-ptodo-detector.md` §8.2–§8.4.

use crate::kind::{Kind, PtodoKind};
use crate::task_rows::{TaskLiveness, TaskStatuses, task_liveness};
use crate::{Finding, Severity, TaskMetadata};
use std::collections::HashMap;

/// §8.2/§8.3 liveness resolution: per cited marker, resolve each `#NNNN` id's
/// status against the run's status census and classify. A cite's
/// `do_not_complete` flag is read from its corpus entry, and is false when the
/// corpus does not hold the task.
///
/// §8.2 multi-cite rule — "one genuinely-live cite suffices for tracking":
/// genuinely-live = present ∧ non-terminal ∧ ¬do_not_complete, the shared
/// [`task_liveness`] predicate. If ANY cite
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
        // Resolve every cite once through the one owner-liveness predicate.
        // The census supplies the status (None when it does not hold the
        // id); the corpus entry supplies do_not_complete (false when absent).
        let resolved: Vec<(u32, TaskLiveness<'_>)> = ids
            .iter()
            .map(|&id| {
                let key = id.to_string();
                let dnc = corpus.get(&key).is_some_and(|task| task.do_not_complete);
                (id, task_liveness(statuses.status(&key), dnc))
            })
            .collect();

        // §8.2: a single genuinely-live cite tracks the whole marker → no finding.
        if resolved.iter().any(|(_, liveness)| liveness.is_live()) {
            continue;
        }

        for (id, liveness) in resolved {
            let finding = match liveness {
                // Present and terminal → orphaned.
                TaskLiveness::Terminal { status } => liveness_finding(
                    path,
                    severity,
                    PtodoKind::Orphaned,
                    *line,
                    format!("#{id} status={status}: {text}"),
                ),
                // Present, non-terminal, but do_not_complete=true → parked-on-anchor.
                TaskLiveness::Parked { status } => liveness_finding(
                    path,
                    severity,
                    PtodoKind::ParkedOnAnchor,
                    *line,
                    format!("#{id} status={status} (do_not_complete): {text}"),
                ),
                // Absent → unknown-id.
                TaskLiveness::Absent => liveness_finding(
                    path,
                    severity,
                    PtodoKind::UnknownId,
                    *line,
                    format!("#{id}: {text}"),
                ),
                // Unreachable: any live cite skipped the marker above.
                TaskLiveness::Live { .. } => continue,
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
