//! PTODO's G-allow owner-cite liveness lane through `ptodo::check_with_stats`.
//!
//! Each test writes one `// G-allow: … #N …` marker line into a swept `.rs`
//! file of a [`RepoFixture`] tree, at the line the test asserts (the fixture
//! shape of `tests/g_allow_repo_wide_hard_gate.rs` Test A), and sweeps it
//! with an open status source (`common::ptodo_tree::sweep`). The lane's own
//! grammar extracts the owner cites. They pin:
//! - g-allow-orphaned (High) for terminal owner cites
//! - no finding for genuinely-live owner cites
//! - g-allow-unknown-id (Medium) for absent ids
//! - EVERY terminal owner flagged (no one-live-suffices semantics)
//!
//! User-observable signal:
//!   `cargo test -p reify-audit --test ptodo_g_allow_liveness`

mod common;

mod ptodo_g_allow_liveness {
    mod tests {
        use crate::common::ptodo_tree::{line_at, sweep};
        use reify_audit::kind::{Kind, PtodoKind};
        use reify_audit::test_support::RepoFixture;
        use reify_audit::{EvidenceRef, Pattern, Severity, Subject};

        /// A terminal (cancelled) owner cite → one g-allow-orphaned High finding.
        #[test]
        fn terminal_done_owner_emits_g_allow_orphaned_high() {
            let tmp = tempfile::tempdir().expect("tempdir");
            let mut fx = RepoFixture::new(tmp.path());
            fx.write(
                "src/x.rs",
                &line_at(10, "// G-allow: task #3429 marker text"),
            );
            let (findings, _) = sweep(&fx, &[("3429", "cancelled")], []);

            assert_eq!(findings.len(), 1, "one g-allow-orphaned; got {findings:?}");
            let f = &findings[0];
            assert_eq!(f.pattern(), Pattern::PTodo);
            assert_eq!(f.severity(), Severity::High);
            assert!(
                f.summary().starts_with("g-allow-orphaned:"),
                "summary: {}",
                f.summary()
            );
            assert!(
                f.summary().contains("#3429"),
                "must carry id: {}",
                f.summary()
            );
            assert!(
                f.summary().contains("cancelled"),
                "must carry status: {}",
                f.summary()
            );
            assert_eq!(f.subject_key(), "src/x.rs");
            assert_eq!(f.kind(), Kind::PTodo(PtodoKind::GAllowOrphaned));
            assert_eq!(f.subject(), &Subject::Path("src/x.rs".to_string()));
            assert_eq!(
                f.evidence()[0],
                EvidenceRef::FileLine {
                    path: "src/x.rs".to_string(),
                    line: 10,
                    symbol: None
                },
            );
        }

        /// A second terminal variant (done status) → High g-allow-orphaned.
        #[test]
        fn terminal_done_owner_also_emits_g_allow_orphaned() {
            let tmp = tempfile::tempdir().expect("tempdir");
            let mut fx = RepoFixture::new(tmp.path());
            fx.write(
                "src/y.rs",
                &line_at(5, "// G-allow: task #4444 terminal owner cite"),
            );
            let (findings, _) = sweep(&fx, &[("4444", "done")], []);

            assert_eq!(findings.len(), 1, "got {findings:?}");
            assert_eq!(findings[0].kind(), Kind::PTodo(PtodoKind::GAllowOrphaned));
            assert_eq!(findings[0].severity(), Severity::High);
            assert!(
                findings[0].summary().starts_with("g-allow-orphaned:"),
                "{}",
                findings[0].summary()
            );
            assert!(
                findings[0].summary().contains("#4444"),
                "{}",
                findings[0].summary()
            );
            assert!(
                findings[0].summary().contains("done"),
                "{}",
                findings[0].summary()
            );
            assert_eq!(findings[0].line(), Some(5));
        }

        /// A non-terminal (pending) owner cite → zero findings.
        #[test]
        fn live_owner_emits_no_finding() {
            let tmp = tempfile::tempdir().expect("tempdir");
            let mut fx = RepoFixture::new(tmp.path());
            fx.write("src/p.rs", &line_at(1, "// G-allow: task #4743 live owner"));
            let (findings, stats) = sweep(&fx, &[("4743", "pending")], []);

            assert!(
                findings.is_empty(),
                "live owner must yield no finding; got {findings:?}"
            );
            assert_eq!(stats.files_scanned, 1, "the marker file was read");
        }

        /// An absent owner id → g-allow-unknown-id Medium (fail-soft, DB-sync race).
        #[test]
        fn absent_id_emits_g_allow_unknown_id_medium() {
            // 99999 is absent from the statuses
            let tmp = tempfile::tempdir().expect("tempdir");
            let mut fx = RepoFixture::new(tmp.path());
            fx.write("src/c.rs", &line_at(5, "// G-allow: task #99999 absent id"));
            let (findings, _) = sweep(&fx, &[], []);

            assert_eq!(findings.len(), 1, "got {findings:?}");
            assert_eq!(findings[0].kind(), Kind::PTodo(PtodoKind::GAllowUnknownId));
            assert_eq!(findings[0].severity(), Severity::Medium);
            assert!(
                findings[0].summary().starts_with("g-allow-unknown-id:"),
                "{}",
                findings[0].summary()
            );
            assert!(
                findings[0].summary().contains("#99999"),
                "{}",
                findings[0].summary()
            );
            assert_eq!(
                findings[0].evidence()[0],
                EvidenceRef::FileLine {
                    path: "src/c.rs".to_string(),
                    line: 5,
                    symbol: None
                },
            );
        }

        /// Two-owner marker [pending, done] → exactly one g-allow-orphaned for the
        /// done owner; no finding for the pending one.  Proves owner semantics flag
        /// EVERY terminal cite — unlike the β liveness lane's "one-live-suffices".
        #[test]
        fn every_terminal_owner_flagged_not_one_live_suffices() {
            let tmp = tempfile::tempdir().expect("tempdir");
            let mut fx = RepoFixture::new(tmp.path());
            fx.write(
                "src/m.rs",
                &line_at(
                    3,
                    "// G-allow: task #4743 and task #4444 mixed owner marker",
                ),
            );
            let (findings, _) = sweep(&fx, &[("4743", "pending"), ("4444", "done")], []);

            // Exactly one finding: for the done owner #4444. The pending #4743 is live.
            assert_eq!(
                findings.len(),
                1,
                "expected exactly one g-allow-orphaned for #4444; got {findings:?}"
            );
            assert_eq!(findings[0].kind(), Kind::PTodo(PtodoKind::GAllowOrphaned));
            assert_eq!(findings[0].severity(), Severity::High);
            assert!(
                findings[0].summary().starts_with("g-allow-orphaned:"),
                "{}",
                findings[0].summary()
            );
            assert!(
                findings[0].summary().contains("#4444"),
                "{}",
                findings[0].summary()
            );
            assert_eq!(findings[0].line(), Some(3));
        }
    }
}
