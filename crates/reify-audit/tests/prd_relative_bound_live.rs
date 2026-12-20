//! §8.2 PREMISE CHECK for PTODO's PRD-relative bound
//! (`ptodo::PRD_RELATIVE_MAX_ID`), on demand: it reads the live task statuses
//! through the task API.
//!
//! The bound suppresses EVERY `#N` with `N <= PRD_RELATIVE_MAX_ID` in a
//! PRD-relative register, without demanding a `PRD` token or any other
//! document context. Its safety is therefore not a property of the grammar:
//! it rests on a claim about task-store state — every task id inside the
//! bound is terminal, so nothing live can be lost — plus the closure
//! argument that ids are allocated monotonically upward and the head is far
//! past the bound. The grammar's own tests pin the 99/100 STEP; only this
//! test re-establishes the premise that makes the step's cost acceptable.
//!
//! It matters because the failure is SILENT and in the direction §6.6
//! cannot see. Reopen (or newly allocate) an id inside the bound, and a
//! genuine `task #42` cite stops anchoring: on a marker line it is DEMOTED
//! to the Medium advisory, and on a δ-B line — which is cite-ANCHORED — the
//! candidate is ERASED outright. The `live ⊆ baseline` ratchet catches a
//! GAINED finding and never a LOST one, so no other check in this crate
//! would report it.
//!
//! "Terminal" is the census's own `TaskStatuses::is_non_terminal`, the rule
//! the status lanes apply, so it cannot drift from what they mean by it.
//!
//! `#[ignore]`d because it reads live task-store state, which never decides
//! a commit gate (PRD §19(c)) — the same on-demand pattern as
//! `engine_seam_g_allow_cites_live.rs`'s Test B. Run it with `--ignored` where
//! fused-memory serves this project:
//!   `cargo test -p reify-audit --test prd_relative_bound_live -- --ignored`
//! It fails loudly when the statuses are unavailable and when the census
//! covers no id inside the bound, since either would leave the premise
//! unverified behind a green result.
//!
//! On failure the fix is NOT to widen this test: either re-terminate the id,
//! or narrow `PRD_RELATIVE_MAX_ID` / make the register demand a `PRD` token,
//! and re-measure per PRD §16 Row 2.

use reify_audit::fused_memory_client::{default_url, open_status_source};
use reify_audit::ptodo::PRD_RELATIVE_MAX_ID;

#[test]
#[ignore = "on-demand: reads live task statuses through the task API"]
fn prd_relative_bound_covers_only_terminal_task_ids() {
    let root = reify_test_support::workspace_root::workspace_root();
    let url = default_url();
    let source = open_status_source(&url, root);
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
        .map(|id| format!("#{id} status={}", statuses.status(id).map(|s| s.as_str()).unwrap_or_default()))
        .collect();
    assert!(
        live.is_empty(),
        "§8.2 PRD-relative bound (id <= {PRD_RELATIVE_MAX_ID}) now covers \
         NON-TERMINAL task id(s): {live:?}. A `task #N` cite to one of these \
         is silently erased by PTODO's PRD-relative recogniser — demoted on a \
         marker line, dropped entirely on a δ-B line — and §6.6's subset \
         ratchet cannot see the loss. See `cite_grammar::prd_relative_cite_family`'s \
         rustdoc and PRD §16 Row 2."
    );
}
