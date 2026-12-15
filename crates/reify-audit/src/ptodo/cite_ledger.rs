//! Registered cite ledgers: tracked non-source files whose data rows each name
//! an owner task, swept by the liveness lane alone.
//!
//! A ledger is no swept extension, so the structural lane never runs on it.
//! Its owner cites join [`check_with_stats`](super::check_with_stats)'s
//! `cited` entries and go through [`super::liveness::resolve_liveness`]
//! unchanged, so a ledger row's owner is classified exactly like a source
//! marker's cite (`orphaned` / `parked-on-anchor` / `unknown-id`), and a
//! DB-absent run reports nothing for it (PTODO PRD §19).

use reify_spec_conformance::baseline::owner_cites;
use reify_spec_conformance::layout::BASELINE_PATH;

/// Every registered ledger, repo-relative. Today exactly one:
/// `crates/reify-spec-conformance/divergence-baseline.txt`, whose lane (c) —
/// a row whose owner task is terminal — is this lane (spec-conformance PRD
/// §8.4).
pub(super) const CITE_LEDGERS: &[&str] = &[BASELINE_PATH];

/// Is the tracked `path` a registered cite ledger?
pub(super) fn is_cite_ledger(path: &str) -> bool {
    CITE_LEDGERS.contains(&path)
}

/// A ledger's owner cites as liveness entries `(1-based line, [owner], row
/// text)`. The row grammar's one parser is
/// [`reify_spec_conformance::baseline::owner_cites`]; comment and blank lines
/// cite nothing.
pub(super) fn ledger_cites(content: &str) -> Vec<(usize, Vec<u32>, String)> {
    owner_cites(content)
        .into_iter()
        .map(|(line, owner, text)| (line, vec![owner], text))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_divergence_baseline_is_the_one_registered_ledger() {
        assert_eq!(
            CITE_LEDGERS,
            &["crates/reify-spec-conformance/divergence-baseline.txt"]
        );
        assert!(is_cite_ledger(
            "crates/reify-spec-conformance/divergence-baseline.txt"
        ));
        assert!(!is_cite_ledger("crates/reify-audit/ptodo-baseline.txt"));
    }

    #[test]
    fn only_data_rows_cite_their_owner() {
        let content = "# header naming #1 is prose\n\
                       \n\
                       SEEDING_MARKER\n\
                       f.ri@silent-accept:check :: sc-f3d1cd :: #4444 :: x\n";
        assert_eq!(
            ledger_cites(content),
            vec![(
                4,
                vec![4444],
                "f.ri@silent-accept:check :: sc-f3d1cd :: #4444 :: x".to_string()
            )]
        );
    }
}
