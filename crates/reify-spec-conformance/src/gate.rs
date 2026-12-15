#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::{Driver as DriverKind, Tier};
    use crate::layout::{BASELINE_PATH, FIXTURES_DIR, Layout};
    use crate::observe::{DriverSet, Observation};
    use crate::run::tests::{Canned, error_obs};
    use reify_core::DiagnosticCode;
    use std::cell::Cell;
    use std::collections::BTreeMap;
    use std::path::Path;
    use std::rc::Rc;

    fn write(root: &Path, rel: &str, text: &str) {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    fn fx(name: &str) -> String {
        format!("{FIXTURES_DIR}/9.2/{name}.ri")
    }

    /// `fast` fixtures a/b observed through the double; `cli` fixture u has no
    /// runner (UNPROVABLE); w is deferred (WAIVED).
    fn mini_repo(baseline_rows: &[String]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        write(root, "docs/reify-language-spec.md", "<!-- sc-anchor: sc-f3d1cd -->\nA.\n<!-- sc-anchor: sc-000001 -->\nB.\n");
        write(root, "docs/reify-language-spec.tombstones", "sc-0dead0 2026-08-27 retired\n");
        let head = |tier: &str| format!("//@ anchors: sc-f3d1cd\n//@ tier: {tier}\n//@ driver: check\n//@ mode: accept\n");
        write(root, &fx("a"), &format!("{}let x = 1\n", head("fast")));
        write(root, &fx("b"), &format!("{}let x = 1\n", head("fast")));
        write(root, &fx("u"), &format!("{}let x = 1\n", head("cli")));
        write(root, &fx("w"), &format!("{}//@ deferred: #6909 later\nlet x = 1\n", head("fast")));
        let mut rows = baseline_rows.to_vec();
        rows.sort();
        write(root, BASELINE_PATH, &format!("# test baseline\n{}", rows.iter().map(|r| format!("{r}\n")).collect::<String>()));
        dir
    }

    fn drivers(failing: &[&str]) -> DriverSet {
        let by_path: BTreeMap<String, Observation> = failing
            .iter()
            .map(|n| (fx(n), error_obs(DiagnosticCode::FallbackType, 5)))
            .collect();
        let mut set = DriverSet::in_tree();
        set.register(Tier::Fast, DriverKind::Check, Box::new(Canned { by_path, calls: Rc::new(Cell::new(0)) }));
        set
    }

    fn fail_fp(name: &str) -> String {
        format!("{}@unexpected-diagnostic:ERROR:E_FALLBACK_TYPE:check", fx(name))
    }

    fn row(fp: &str, anchor: &str) -> String {
        format!("{fp} :: {anchor} :: #6908 :: test row")
    }

    fn report(rows: &[String], failing: &[&str]) -> GateReport {
        let dir = mini_repo(rows);
        check(&Layout::for_repo(dir.path()), &drivers(failing)).expect("gate runs")
    }

    fn lanes(r: &GateReport) -> Vec<(Lane, String)> {
        r.violations.iter().map(|v| (v.lane, v.subject.clone())).collect()
    }

    #[test]
    fn a_clean_tree_reports_every_lane_and_unarmed() {
        let r = report(&[], &[]);
        assert!(r.violations.is_empty(), "{:#?}", r.violations);
        let text = r.render();
        for lane in ["lane (a)", "lane (b)", "lane (c)", "lane (d): UNARMED", "structural"] {
            assert!(text.contains(lane), "report must print {lane}:\n{text}");
        }
    }

    #[test]
    fn lane_a_reds_an_unbaselined_divergence() {
        let r = report(&[], &["a"]);
        assert_eq!(lanes(&r), vec![(Lane::A, fail_fp("a"))]);
        assert!(r.render().contains(&fail_fp("a")));
    }

    #[test]
    fn a_baselined_divergence_is_quiet() {
        let r = report(&[row(&fail_fp("a"), "sc-f3d1cd")], &["a"]);
        assert!(r.violations.is_empty(), "{:#?}", r.violations);
    }

    #[test]
    fn lane_b_reds_a_row_that_no_longer_fires() {
        let stale = row(&fail_fp("b"), "sc-f3d1cd");
        let r = report(&[stale.clone()], &[]);
        assert_eq!(lanes(&r), vec![(Lane::B, stale)]);
    }

    #[test]
    fn rows_on_unprovable_or_waived_fixtures_are_neither_stale_nor_live() {
        let r = report(
            &[row(&fail_fp("u"), "sc-f3d1cd"), row(&fail_fp("w"), "sc-f3d1cd")],
            &[],
        );
        assert!(r.violations.is_empty(), "{:#?}", r.violations);
    }

    #[test]
    fn structural_rules_red_bad_rows() {
        let ghost = row(&fail_fp("ghost"), "sc-f3d1cd");
        let dead = row(&fail_fp("u"), "sc-0dead0");
        let foreign = row(&fail_fp("u").replace("check", "parse"), "sc-000001");
        let r = report(&[ghost.clone(), dead.clone(), foreign.clone()], &[]);
        let structural: Vec<String> = r
            .violations
            .iter()
            .filter(|v| v.lane == Lane::Structural)
            .map(|v| v.subject.clone())
            .collect();
        for bad in [&ghost, &dead, &foreign] {
            assert!(structural.contains(bad), "{bad} must be a structural violation: {:#?}", r.violations);
        }
    }

    #[test]
    fn lane_d_reds_an_unmarked_post_seed_addition() {
        use crate::seeding::tests::{commit_baseline, git};
        let dir = mini_repo(&[]);
        let root = dir.path();
        git(root, &["init", "-q"]);
        git(root, &["add", "."]);
        git(root, &["commit", "-q", "-m", "tree"]);
        let r_a = row(&fail_fp("u"), "sc-f3d1cd");
        commit_baseline(root, &format!("# h\nSEEDING_MARKER\n{r_a}\n"), "seed");
        let r_c = row(&fail_fp("w"), "sc-f3d1cd");
        commit_baseline(root, &format!("# h\nSEEDING_MARKER\n{r_a}\n{r_c}\n"), "unmarked addition");
        let r = check(&Layout::for_repo(root), &drivers(&[])).unwrap();
        assert_eq!(lanes(&r), vec![(Lane::D, r_c)]);
        assert!(r.render().contains("lane (d): ARMED"), "{}", r.render());
    }

    #[test]
    fn a_malformed_baseline_is_a_harness_error() {
        let dir = mini_repo(&[]);
        write(dir.path(), BASELINE_PATH, "not a row\n");
        assert!(check(&Layout::for_repo(dir.path()), &DriverSet::in_tree()).is_err());
    }
}
