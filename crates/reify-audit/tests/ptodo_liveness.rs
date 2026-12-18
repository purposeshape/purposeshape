//! PTODO's liveness lane (β) through `ptodo::check_with_stats`.
//!
//! Each test writes a cited marker into a swept `.rs` file of a
//! [`RepoFixture`] tree, at the line the test asserts, and sweeps it with an
//! open status source plus a task corpus (`common::ptodo_tree::sweep`). The
//! fixture tree holds no other marker, so every `findings.len()` is exact.
//!
//! User-observable signal: `cargo test -p reify-audit --test ptodo_liveness`

mod common;

mod ptodo_liveness {
    mod tests {
        use crate::common::ptodo_tree::{line_at, sweep};
        use crate::common::task_store::{parked_task, task};
        use reify_audit::kind::{Kind, PtodoKind};
        use reify_audit::test_support::RepoFixture;
        use reify_audit::{EvidenceRef, Pattern, Severity, Subject};

        #[test]
        fn orphaned_done_carries_id_and_status() {
            let tmp = tempfile::tempdir().expect("tempdir");
            let mut fx = RepoFixture::new(tmp.path());
            fx.write("a.rs", &line_at(2, "// TODO(#4444): x"));
            let (findings, _) = sweep(&fx, &[("4444", "done")], []);

            assert_eq!(findings.len(), 1, "one orphaned finding; got {findings:?}");
            let f = &findings[0];
            assert_eq!(f.pattern(), Pattern::PTodo);
            assert_eq!(f.severity(), Severity::High); // task η: orphaned → High
            assert!(
                f.summary().starts_with("orphaned:"),
                "summary: {}",
                f.summary()
            );
            assert!(
                f.summary().contains("#4444"),
                "summary must carry id: {}",
                f.summary()
            );
            assert!(
                f.summary().contains("done"),
                "summary must carry status: {}",
                f.summary()
            );
            assert_eq!(f.subject_key(), "a.rs");
            assert_eq!(f.kind(), Kind::PTodo(PtodoKind::Orphaned));
            assert_eq!(f.subject(), &Subject::Path("a.rs".to_string()));
            assert_eq!(
                f.evidence(),
                [EvidenceRef::FileLine {
                    path: "a.rs".to_string(),
                    line: 2,
                    symbol: None
                }],
                "evidence must be a single FileLine ref at the marker's line",
            );
        }

        #[test]
        fn orphaned_cancelled_is_terminal() {
            let tmp = tempfile::tempdir().expect("tempdir");
            let mut fx = RepoFixture::new(tmp.path());
            fx.write("b.rs", &line_at(1, "// TODO(#10): y"));
            let (findings, _) = sweep(&fx, &[("10", "cancelled")], []);

            assert_eq!(findings.len(), 1, "got {findings:?}");
            assert_eq!(findings[0].severity(), Severity::High); // task η: orphaned → High
            assert!(
                findings[0].summary().starts_with("orphaned:"),
                "{}",
                findings[0].summary()
            );
            assert!(
                findings[0].summary().contains("cancelled"),
                "{}",
                findings[0].summary()
            );
            assert!(
                findings[0].summary().contains("#10"),
                "{}",
                findings[0].summary()
            );
        }

        #[test]
        fn live_statuses_emit_no_finding() {
            let tmp = tempfile::tempdir().expect("tempdir");
            let mut fx = RepoFixture::new(tmp.path());
            fx.write("p.rs", "// TODO(#1): a\n// TODO(#2): b\n");
            let (findings, stats) = sweep(&fx, &[("1", "pending"), ("2", "in-progress")], []);

            assert!(
                findings.is_empty(),
                "live cites must not orphan; got {findings:?}"
            );
            assert_eq!(stats.files_scanned, 1, "the marker file was read");
        }

        #[test]
        fn absent_id_is_unknown_id() {
            // id 999 is in neither the statuses nor the corpus.
            let tmp = tempfile::tempdir().expect("tempdir");
            let mut fx = RepoFixture::new(tmp.path());
            fx.write("c.rs", &line_at(5, "// TODO(#999): z"));
            let (findings, _) = sweep(&fx, &[], []);

            assert_eq!(findings.len(), 1, "got {findings:?}");
            assert_eq!(findings[0].severity(), Severity::Medium); // task η: unknown-id stays Medium (DB-sync race must not hard-fail)
            assert!(
                findings[0].summary().starts_with("unknown-id:"),
                "{}",
                findings[0].summary()
            );
            assert!(
                findings[0].summary().contains("#999"),
                "{}",
                findings[0].summary()
            );
            assert_eq!(
                findings[0].evidence()[0],
                EvidenceRef::FileLine {
                    path: "c.rs".to_string(),
                    line: 5,
                    symbol: None
                },
            );
        }

        #[test]
        fn one_live_cite_suffices_for_multi_cite_marker() {
            // A single marker citing one terminal (done) AND one live (pending) id
            // → tracked → NO finding (§8.2 "one live cite suffices").
            let tmp = tempfile::tempdir().expect("tempdir");
            let mut fx = RepoFixture::new(tmp.path());
            fx.write("m.rs", &line_at(3, "// TODO(#4444, #5555): x"));
            let (findings, stats) = sweep(&fx, &[("4444", "done"), ("5555", "pending")], []);

            assert!(
                findings.is_empty(),
                "one live cite suffices; got {findings:?}"
            );
            assert_eq!(stats.files_scanned, 1, "the marker file was read");
        }

        /// The status census is the only status authority: an id it does not hold
        /// classifies as `unknown-id` (Medium), exactly as a wholly-absent id
        /// would — NOT tracked, NOT orphaned — even when the corpus holds the task
        /// as live.
        #[test]
        fn id_absent_from_statuses_is_unknown_id_even_if_in_corpus() {
            let tmp = tempfile::tempdir().expect("tempdir");
            let mut fx = RepoFixture::new(tmp.path());
            fx.write("t.rs", &line_at(1, "// TODO(#7): x"));
            let (findings, _) = sweep(&fx, &[("8", "pending")], [task("7", "pending")]);

            assert_eq!(findings.len(), 1, "got {findings:?}");
            assert_eq!(findings[0].kind(), Kind::PTodo(PtodoKind::UnknownId));
            assert_eq!(findings[0].severity(), Severity::Medium);
            assert!(
                findings[0].summary().contains("#7"),
                "{}",
                findings[0].summary()
            );
        }

        // -------------------------------------------------------------------
        // Scenario 14: parked-on-anchor positive case
        // -------------------------------------------------------------------

        /// A cite resolving to a non-terminal task with `do_not_complete:true`
        /// must emit exactly one Medium `parked-on-anchor` finding.
        #[test]
        fn parked_on_anchor_cite_emits_finding() {
            let tmp = tempfile::tempdir().expect("tempdir");
            let mut fx = RepoFixture::new(tmp.path());
            fx.write("perf.rs", &line_at(5, "// TODO(#42): perf, see anchor"));
            let (findings, _) = sweep(&fx, &[("42", "deferred")], [parked_task("42", "deferred")]);

            assert_eq!(
                findings.len(),
                1,
                "expected one parked-on-anchor finding; got {findings:?}"
            );
            let f = &findings[0];
            assert_eq!(f.pattern(), Pattern::PTodo);
            assert_eq!(
                f.severity(),
                Severity::Medium,
                "parked-on-anchor must be Medium: {:?}",
                f
            );
            assert!(
                f.summary().starts_with("parked-on-anchor:"),
                "summary must start with 'parked-on-anchor:': {}",
                f.summary()
            );
            assert!(
                f.summary().contains("#42"),
                "summary must carry id: {}",
                f.summary()
            );
            assert!(
                f.summary().contains("deferred"),
                "summary must carry status: {}",
                f.summary()
            );
            assert!(
                f.summary().contains("do_not_complete"),
                "summary must cite the flag: {}",
                f.summary()
            );
            assert_eq!(f.subject_key(), "perf.rs");
            assert_eq!(
                f.evidence(),
                [EvidenceRef::FileLine {
                    path: "perf.rs".to_string(),
                    line: 5,
                    symbol: None
                }],
                "evidence must be a single FileLine ref at the marker's line",
            );
        }

        // -------------------------------------------------------------------
        // Scenario 15a: deferred without do_not_complete — no finding (FP guard)
        // -------------------------------------------------------------------

        /// A deferred task the corpus does not hold (so no do_not_complete flag)
        /// must NOT produce a parked-on-anchor finding — genuine paused/human-owned
        /// deferred tasks must stay live.
        #[test]
        fn deferred_without_do_not_complete_no_finding() {
            let tmp = tempfile::tempdir().expect("tempdir");
            let mut fx = RepoFixture::new(tmp.path());
            fx.write("p.rs", &line_at(1, "// TODO(#42): something"));
            let (findings, stats) = sweep(&fx, &[("42", "deferred")], []);

            assert!(
                findings.is_empty(),
                "deferred task without do_not_complete must not produce a finding; got {findings:?}"
            );
            assert_eq!(stats.files_scanned, 1, "the marker file was read");
        }

        // -------------------------------------------------------------------
        // Scenario 15b: a corpus task not flagged do_not_complete — no finding (FP guard)
        // -------------------------------------------------------------------

        /// A deferred task the corpus holds WITHOUT `do_not_complete` (a
        /// human-owned `do_not_dispatch` task, say) must NOT produce a
        /// parked-on-anchor finding.
        #[test]
        fn deferred_corpus_task_without_do_not_complete_no_finding() {
            let tmp = tempfile::tempdir().expect("tempdir");
            let mut fx = RepoFixture::new(tmp.path());
            fx.write("q.rs", &line_at(2, "// TODO(#42): human-owned"));
            let (findings, stats) = sweep(&fx, &[("42", "deferred")], [task("42", "deferred")]);

            assert!(
                findings.is_empty(),
                "do_not_dispatch-only task must not produce a parked-on-anchor finding; got {findings:?}"
            );
            assert_eq!(stats.files_scanned, 1, "the marker file was read");
        }

        // -------------------------------------------------------------------
        // Scenario 16: §8.2 preservation — one genuinely-live cite suppresses finding
        // -------------------------------------------------------------------

        /// A marker citing both a parked anchor (#42, do_not_complete) AND a
        /// genuinely-live task (#43, pending) must emit NO finding — §8.2 "one live
        /// cite suffices".
        #[test]
        fn parked_anchor_with_one_live_cite_no_finding() {
            let tmp = tempfile::tempdir().expect("tempdir");
            let mut fx = RepoFixture::new(tmp.path());
            fx.write("m.rs", &line_at(3, "// TODO(#42, #43): perf anchor + live"));
            let (findings, stats) = sweep(
                &fx,
                &[("42", "deferred"), ("43", "pending")],
                [parked_task("42", "deferred")],
            );

            assert!(
                findings.is_empty(),
                "one genuinely-live cite must suppress the parked-on-anchor finding (§8.2); got {findings:?}"
            );
            assert_eq!(stats.files_scanned, 1, "the marker file was read");
        }
    }
}
