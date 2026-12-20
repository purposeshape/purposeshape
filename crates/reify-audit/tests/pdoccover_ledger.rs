//! PDOCCOVER's ratchet ledger (`pdoccover::check` and
//! `pdoccover::baseline_ledger`): ratchet honesty (a suppression channel that
//! is no longer needed is itself a finding), `<chunk path>:<name>` rows, the
//! shared derivation of live debt and `check()`'s debt findings, the
//! degenerate-tree refusals both entry points share, and the real-repo smoke.
//!
//! The hermetic tests drive a [`RepoFixture`] tree whose paths are the real
//! ones PDOCCOVER reads (`common::pdoccover_tree`); the smoke runs over the
//! real tree through `RealGitOps`.
//!
//! User-observable signal: `cargo test -p reify-audit --test pdoccover_ledger`

mod common;

mod pdoccover_ledger {
    mod tests {
        use crate::common::pdoccover_tree::{
            ALPHA_CHUNK, FIX_BASELINE, FIX_CENSUS, FIX_CHUNK, FIX_RI, FIX_STDLIB_CHUNK,
            SILENT_CHUNK, category_name_pairs, cites_baseline, finding_category, finding_name,
        };
        use reify_audit::pdoccover::DegenerateInputs;
        use reify_audit::pdoccover_baseline::{BASELINE_PATH, BaselineRow};
        use reify_audit::ratchet_ledger::Ledger;
        use reify_audit::test_support::RepoFixture;
        use reify_audit::{AuditContext, EvidenceRef, MockJCodemunchOps, Pattern, Severity};
        use reify_test_support::workspace_root::workspace_root;

        // ─────────────────────────────────────────────────────────────────────────────
        // step-9: ratchet honesty — a suppression channel that is no longer needed is
        // itself a finding
        //
        // A ratchet that lets exemptions outlive their justification decays into a
        // permanent allowlist: the count never moves, nobody notices, and the detector
        // reports clean while the debt is untouched. These four cases are the fail-safe
        // against that — the same lesson `ptodo-baseline-gen` (PRD §6.6) paid for.
        // ─────────────────────────────────────────────────────────────────────────────

        /// (a) A baselined name that has since been documented must be reported so the
        /// stale entry gets deleted — otherwise the baseline silently accumulates
        /// names that no longer need it and stops meaning "residual debt".
        ///
        /// Evidence points at the BASELINE file, because that is the file to edit.
        #[test]
        fn baselined_name_that_is_documented_is_a_stale_baseline_entry() {
            let dir = tempfile::tempdir().expect("tempdir");
            let mut fx = RepoFixture::new(dir.path());

            fx.write(
                FIX_CENSUS,
                "pub const GEOMETRY_FUNCTION_NAMES: &[&str] = &[\n    \"alpha_op\",\n];\n",
            );
            fx.write(FIX_CHUNK, ALPHA_CHUNK);
            fx.write(FIX_BASELINE, "alpha_op\n");

            let findings = fx.run(reify_audit::pdoccover::check);

            assert_eq!(
                findings.len(),
                1,
                "expected exactly 1 finding (the now-redundant baseline entry); \
                 got {}: {:?}",
                findings.len(),
                findings
            );
            let f = &findings[0];
            assert!(
                f.summary().starts_with("stale-baseline-entry:"),
                "a documented name that is still baselined must be reported under the \
                 `stale-baseline-entry:` category; got {:?}",
                f.summary()
            );
            assert_eq!(finding_name(f), "alpha_op", "got summary {:?}", f.summary());
            assert_eq!(
                f.severity(),
                Severity::High,
                "ratchet-honesty findings ride at High like the rest; got {:?}",
                f.severity()
            );
            assert!(
                f.evidence()
                    .iter()
                    .any(|e| matches!(e, EvidenceRef::File { path } if path == FIX_BASELINE)),
                "evidence must point at the baseline file {FIX_BASELINE:?} — the file \
                 that needs the edit; got {:?}",
                f.evidence()
            );
        }

        /// (b) The allow-marker half of the same contract: an escape hatch on a name
        /// that is now documented is dead weight and must be reported.
        ///
        /// Evidence points at the REGISTRY source, where the marker lives.
        #[test]
        fn allow_marked_name_that_is_documented_is_a_stale_allow_entry() {
            let dir = tempfile::tempdir().expect("tempdir");
            let mut fx = RepoFixture::new(dir.path());

            fx.write(
                FIX_CENSUS,
                "pub const GEOMETRY_FUNCTION_NAMES: &[&str] = &[\n    \
                 \"alpha_op\", // pdoccover:allow — internal lowering shim\n];\n",
            );
            fx.write(FIX_CHUNK, ALPHA_CHUNK);

            let findings = fx.run(reify_audit::pdoccover::check);

            assert_eq!(
                findings.len(),
                1,
                "expected exactly 1 finding (the now-redundant allow marker); got {}: {:?}",
                findings.len(),
                findings
            );
            let f = &findings[0];
            assert!(
                f.summary().starts_with("stale-allow-entry:"),
                "a documented name that still carries `pdoccover:allow` must be \
                 reported under the `stale-allow-entry:` category; got {:?}",
                f.summary()
            );
            assert_eq!(finding_name(f), "alpha_op", "got summary {:?}", f.summary());
            assert_eq!(f.severity(), Severity::High, "got {:?}", f.severity());
            assert!(
                f.evidence()
                    .iter()
                    .any(|e| matches!(e, EvidenceRef::File { path } if path == FIX_CENSUS)),
                "evidence must point at the registry source {FIX_CENSUS:?}, where the \
                 marker lives; got {:?}",
                f.evidence()
            );
        }

        /// (c) PRD design decision 7 — the escape hatch may never become
        /// un-reviewable. A `pdoccover:allow` with no reason body (bare token, or a
        /// separator with nothing after it) is itself the finding, and confers NO
        /// exemption.
        ///
        /// Exactly one finding per name: `allow-missing-reason:` SUBSUMES the
        /// undocumented report rather than duplicating it, so fixing the marker is one
        /// edit against one finding.
        #[test]
        fn reasonless_allow_marker_is_reported_and_confers_no_exemption() {
            let dir = tempfile::tempdir().expect("tempdir");
            let mut fx = RepoFixture::new(dir.path());

            fx.write(
                FIX_CENSUS,
                "pub const GEOMETRY_FUNCTION_NAMES: &[&str] = &[\n    \
                 \"epsilon_op\", // pdoccover:allow\n    \
                 \"zeta_op\", // pdoccover:allow —\n];\n",
            );
            // A chunk that documents nothing: both names are undocumented on the merits.
            fx.write(FIX_CHUNK, SILENT_CHUNK);

            let findings = fx.run(reify_audit::pdoccover::check);

            let cats: Vec<&str> = findings.iter().map(finding_category).collect();
            let names: Vec<&str> = findings.iter().map(finding_name).collect();

            assert_eq!(
                names,
                vec!["epsilon_op", "zeta_op"],
                "both reasonless markers must be reported, each exactly once — a bare \
                 token and an empty body after the separator are the same defect. \
                 Got {findings:?}"
            );
            assert!(
                cats.iter().all(|c| *c == "allow-missing-reason"),
                "a reasonless marker is an `allow-missing-reason:` finding; got \
                 categories {cats:?} in {findings:?}"
            );
            assert!(
                !findings
                    .iter()
                    .any(|f| f.summary().starts_with("undocumented-name:")),
                "the `allow-missing-reason:` finding SUBSUMES the undocumented report \
                 for the same name — a duplicate would make one defect cost two \
                 findings and inflate the ratchet count. Got {findings:?}"
            );
            assert!(
                findings.iter().all(|f| f.severity() == Severity::High),
                "got {findings:?}"
            );
        }

        /// (d) The 2026-07-25 rename is one-way: the legacy unprefixed
        /// `doccover:allow` is consumed by NO code path.
        ///
        /// If it silently kept working, a stale marker written against an earlier PRD
        /// draft would suppress a real gap forever with nothing to show it.
        #[test]
        fn legacy_unprefixed_doccover_allow_confers_no_exemption() {
            let dir = tempfile::tempdir().expect("tempdir");
            let mut fx = RepoFixture::new(dir.path());

            fx.write(
                FIX_CENSUS,
                "pub const GEOMETRY_FUNCTION_NAMES: &[&str] = &[\n    \
                 \"theta_op\", // doccover:allow — legacy unprefixed token\n];\n",
            );
            fx.write(FIX_CHUNK, SILENT_CHUNK);

            let findings = fx.run(reify_audit::pdoccover::check);

            assert_eq!(
                findings.len(),
                1,
                "expected exactly 1 finding — the legacy token grants nothing; \
                 got {}: {:?}",
                findings.len(),
                findings
            );
            let f = &findings[0];
            assert!(
                f.summary().starts_with("undocumented-name:"),
                "an undocumented name carrying only the legacy unprefixed \
                 `doccover:allow` must surface as `undocumented-name:` — not be \
                 exempted, and not be reported as a malformed prefixed marker. \
                 Got {:?}",
                f.summary()
            );
            assert_eq!(finding_name(f), "theta_op", "got summary {:?}", f.summary());
        }

        // ─────────────────────────────────────────────────────────────────────────────
        // The ledger's second row kind — `<chunk path>:<name>` fabrication debt — and
        // the one honesty rule both kinds obey: a baseline row is stale iff removing it
        // would change no other finding.
        // ─────────────────────────────────────────────────────────────────────────────

        /// The only registry name in the ledger fixtures, documented by every chunk
        /// below so the omission lane stays quiet unless a case says otherwise.
        const EXTRUDE_CENSUS: &str =
            "pub const GEOMETRY_FUNCTION_NAMES: &[&str] = &[\n    \"extrude\",\n];\n";

        /// Documents `extrude` and mentions `ghost_op`, which no source declares.
        const GHOST_CHUNK: &str = "\
# Stdlib

- `extrude(profile, height)` — real.
- `ghost_op(x)` — ahead of the implementation.
";

        /// The same chunk once the `ghost_op` mention is gone.
        const EXTRUDE_ONLY_CHUNK: &str = "# Stdlib\n\n- `extrude(profile, height)` — real.\n";

        /// The fabrication-debt row for `ghost_op` in the stdlib chunk.
        const GHOST_ROW: &str = "crates/reify-mcp/src/tools/chunks/stdlib.md:ghost_op";

        #[test]
        fn a_path_name_row_absorbs_its_fabrication() {
            let dir = tempfile::tempdir().expect("tempdir");
            let mut fx = RepoFixture::new(dir.path());
            fx.write(FIX_CENSUS, EXTRUDE_CENSUS);
            fx.write(FIX_STDLIB_CHUNK, GHOST_CHUNK);
            fx.write(FIX_BASELINE, &format!("{GHOST_ROW}\n"));

            let findings = fx.run(reify_audit::pdoccover::check);

            assert!(
                findings.is_empty(),
                "a `<chunk>:<name>` row is ledgered fabrication debt: it absorbs the \
                 `fabricated-name:` verdict and, matching live debt, is not stale. \
                 Got {findings:?}"
            );
        }

        #[test]
        fn a_path_name_row_whose_mention_is_gone_is_stale() {
            let dir = tempfile::tempdir().expect("tempdir");
            let mut fx = RepoFixture::new(dir.path());
            fx.write(FIX_CENSUS, EXTRUDE_CENSUS);
            fx.write(FIX_STDLIB_CHUNK, EXTRUDE_ONLY_CHUNK);
            fx.write(FIX_BASELINE, &format!("{GHOST_ROW}\n"));

            let findings = fx.run(reify_audit::pdoccover::check);

            assert_eq!(
                category_name_pairs(&findings),
                vec![("stale-baseline-entry", GHOST_ROW)],
                "a fabrication row whose chunk no longer mentions the name is dead \
                 weight, reported under its full row text; got {findings:?}"
            );
            assert!(
                cites_baseline(&findings[0]),
                "evidence must point at {BASELINE_PATH}, the file to edit; got {:?}",
                findings[0].evidence()
            );
        }

        #[test]
        fn a_path_name_row_absorbs_only_its_own_chunk() {
            let dir = tempfile::tempdir().expect("tempdir");
            let mut fx = RepoFixture::new(dir.path());
            fx.write(FIX_CENSUS, EXTRUDE_CENSUS);
            fx.write(FIX_CHUNK, "# Geometry\n\nNothing call-shaped here.\n");
            fx.write(FIX_STDLIB_CHUNK, GHOST_CHUNK);
            let geometry_row = format!("{FIX_CHUNK}:ghost_op");
            fx.write(FIX_BASELINE, &format!("{geometry_row}\n"));

            let findings = fx.run(reify_audit::pdoccover::check);

            assert_eq!(
                category_name_pairs(&findings),
                vec![
                    ("fabricated-name", "ghost_op"),
                    ("stale-baseline-entry", geometry_row.as_str()),
                ],
                "a row keyed to one chunk must neither absorb the same name mentioned \
                 in another chunk nor survive as if it did; got {findings:?}"
            );
            let fabrication = &findings[0];
            assert!(
                fabrication
                    .evidence()
                    .iter()
                    .any(|e| matches!(e, EvidenceRef::File { path } if path == FIX_STDLIB_CHUNK)),
                "the fabrication is the stdlib chunk's; got {:?}",
                fabrication.evidence()
            );
        }

        #[test]
        fn a_path_name_row_for_a_name_the_oracle_now_vouches_for_is_stale() {
            let dir = tempfile::tempdir().expect("tempdir");
            let mut fx = RepoFixture::new(dir.path());
            fx.write(FIX_CENSUS, EXTRUDE_CENSUS);
            fx.write(FIX_RI, "pub fn ghost_op(x: Real) -> Real { x }\n");
            fx.write(FIX_STDLIB_CHUNK, GHOST_CHUNK);
            fx.write(FIX_BASELINE, &format!("{GHOST_ROW}\n"));

            let findings = fx.run(reify_audit::pdoccover::check);

            assert_eq!(
                category_name_pairs(&findings),
                vec![("stale-baseline-entry", GHOST_ROW)],
                "once the stdlib declares `ghost_op` the mention is no fabrication, so \
                 its row is stale; got {findings:?}"
            );
        }

        #[test]
        fn a_bare_row_for_a_name_no_registry_declares_is_stale() {
            let dir = tempfile::tempdir().expect("tempdir");
            let mut fx = RepoFixture::new(dir.path());
            fx.write(FIX_CENSUS, EXTRUDE_CENSUS);
            fx.write(FIX_STDLIB_CHUNK, EXTRUDE_ONLY_CHUNK);
            fx.write(FIX_BASELINE, "vanished_op\n");

            let findings = fx.run(reify_audit::pdoccover::check);

            assert_eq!(
                category_name_pairs(&findings),
                vec![("stale-baseline-entry", "vanished_op")],
                "a bare row naming a name the census no longer holds absorbs nothing \
                 and must be reported, not silently ignored; got {findings:?}"
            );
            assert!(
                cites_baseline(&findings[0]),
                "got {:?}",
                findings[0].evidence()
            );
        }

        #[test]
        fn a_bare_row_for_an_allow_marked_name_is_stale() {
            let dir = tempfile::tempdir().expect("tempdir");
            let mut fx = RepoFixture::new(dir.path());
            fx.write(
                FIX_CENSUS,
                "pub const GEOMETRY_FUNCTION_NAMES: &[&str] = &[\n    \"extrude\",\n    \
                 \"shim_op\", // pdoccover:allow — internal lowering shim\n];\n",
            );
            fx.write(FIX_STDLIB_CHUNK, EXTRUDE_ONLY_CHUNK);
            fx.write(FIX_BASELINE, "shim_op\n");

            let findings = fx.run(reify_audit::pdoccover::check);

            assert_eq!(
                category_name_pairs(&findings),
                vec![("stale-baseline-entry", "shim_op")],
                "the allow marker already exempts `shim_op`, so its baseline row \
                 changes nothing and is stale; got {findings:?}"
            );
        }

        #[test]
        fn a_documented_allow_marked_and_baselined_name_reports_both_dead_channels_at_once() {
            let dir = tempfile::tempdir().expect("tempdir");
            let mut fx = RepoFixture::new(dir.path());
            fx.write(
                FIX_CENSUS,
                "pub const GEOMETRY_FUNCTION_NAMES: &[&str] = &[\n    \
                 \"alpha_op\", // pdoccover:allow — internal lowering shim\n];\n",
            );
            fx.write(FIX_CHUNK, ALPHA_CHUNK);
            fx.write(FIX_BASELINE, "alpha_op\n");

            let findings = fx.run(reify_audit::pdoccover::check);

            assert_eq!(
                category_name_pairs(&findings),
                vec![
                    ("stale-allow-entry", "alpha_op"),
                    ("stale-baseline-entry", "alpha_op"),
                ],
                "both suppression channels are dead for a documented name and one run \
                 must report both; got {findings:?}"
            );
        }

        // ─────────────────────────────────────────────────────────────────────────────
        // Shared-derivation contract — baseline_ledger() vs check()
        // ─────────────────────────────────────────────────────────────────────────────

        /// A registry exercising every disposition at once, so the contract is proved
        /// against a mixed tree rather than an all-offenders one:
        ///
        /// - `alpha_op` — documented in a chunk → not debt;
        /// - `beta_op`  — well-formed allow marker → not debt;
        /// - `delta_op`, `epsilon_op`, `gamma_op` — bare → omission debt;
        /// - `zeta_op`  — reasonless marker → an `allow-missing-reason:` finding, and
        ///   deliberately NOT debt: ledgering it would freeze a malformed marker
        ///   instead of prompting the fix;
        /// - `eta_op`   — documented but still allow-marked → `stale-allow-entry:`,
        ///   also not debt.
        ///
        /// Declared deliberately out of alphabetical order so a `check()` that happens
        /// to emit in declaration order cannot pass a same-order assertion by luck.
        const MIXED_CENSUS: &str = "\
//! Fixture registry for the PDOCCOVER shared-derivation contract.

pub const GEOMETRY_FUNCTION_NAMES: &[&str] = &[
    \"epsilon_op\",
    \"alpha_op\",
    \"zeta_op\", // pdoccover:allow
    \"delta_op\",
    \"eta_op\", // pdoccover:allow — documented, so this marker is stale
    \"beta_op\", // pdoccover:allow — internal lowering shim
    \"gamma_op\",
];
";

        /// Documents `alpha_op` and `eta_op`, and claims `phantom_op`, which no source
        /// declares.
        const MIXED_CHUNK: &str = "\
# Geometry

- `alpha_op(shape, amount)` — the alpha operation.
- `eta_op(shape)` — the eta operation.
- `phantom_op(x)` — not real.
";

        fn undocumented(name: &str) -> BaselineRow {
            BaselineRow::Undocumented(name.to_string())
        }

        fn fabricated(chunk: &str, name: &str) -> BaselineRow {
            BaselineRow::Fabricated {
                chunk: chunk.to_string(),
                name: name.to_string(),
            }
        }

        fn ledger_of(fx: &RepoFixture) -> Ledger<BaselineRow> {
            fx.run(reify_audit::pdoccover::baseline_ledger)
                .expect("fixture inputs are not degenerate")
        }

        /// Live debt must be EXACTLY the debt findings `check()` reports when no
        /// ledger is committed — one derivation, two callers. The generator writes
        /// rows from the former and the ratchet reads them back against the latter;
        /// if the two could disagree by one row, a freshly generated ledger would fail
        /// its own ratchet (PRD §6.6's `ptodo-baseline-gen` lesson).
        #[test]
        fn live_debt_equals_the_debt_findings_of_an_unbaselined_run() {
            let dir = tempfile::tempdir().expect("tempdir");
            let mut fx = RepoFixture::new(dir.path());
            fx.write(FIX_CENSUS, MIXED_CENSUS);
            fx.write(FIX_CHUNK, MIXED_CHUNK);

            let ctx = fx.context();
            let tracked = fx.listing();

            let findings = reify_audit::pdoccover::check(&ctx, &tracked);
            let omissions: Vec<BaselineRow> = findings
                .iter()
                .filter(|f| finding_category(f) == "undocumented-name")
                .map(|f| undocumented(finding_name(f)))
                .collect();
            let fabrications: Vec<BaselineRow> = findings
                .iter()
                .filter(|f| finding_category(f) == "fabricated-name")
                .map(|f| fabricated(f.subject_key(), finding_name(f)))
                .collect();
            assert!(
                !omissions.is_empty() && !fabrications.is_empty(),
                "fixture sanity — both debt kinds must be exercised; got {findings:?}"
            );

            let from_check = omissions.into_iter().chain(fabrications).collect();
            assert_eq!(
                ledger_of(&fx).live,
                from_check,
                "live debt and check()'s debt findings are one derivation"
            );
        }

        /// Live debt never reads the committed ledger — otherwise a shrink-only
        /// regeneration could not tell kept rows from new ones. The committed rows
        /// are carried alongside, and the partition splits them.
        #[test]
        fn live_debt_is_blind_to_the_committed_baseline() {
            let dir = tempfile::tempdir().expect("tempdir");
            let mut fx = RepoFixture::new(dir.path());
            fx.write(FIX_CENSUS, MIXED_CENSUS);
            fx.write(FIX_CHUNK, MIXED_CHUNK);
            fx.write_untracked(FIX_BASELINE, "# ledger\n\ngamma_op\nnot a row\n");

            let unbaselined = ledger_of(&fx);
            fx.track_only(FIX_BASELINE);
            let baselined = ledger_of(&fx);

            assert!(
                unbaselined.committed.is_empty(),
                "an untracked ledger is inert; got {:?}",
                unbaselined.committed
            );
            assert_eq!(baselined.live, unbaselined.live);
            assert_eq!(
                baselined.committed,
                [undocumented("gamma_op"), undocumented("not a row")].into(),
            );
            assert_eq!(baselined.kept(), [undocumented("gamma_op")].into());
            assert_eq!(baselined.stale(), [undocumented("not a row")].into());
        }

        /// The exclusions, asserted by name rather than by count, so a future
        /// disposition change cannot quietly leak a name into the ledger.
        #[test]
        fn live_debt_excludes_documented_allowed_and_reasonless_marked_names() {
            let dir = tempfile::tempdir().expect("tempdir");
            let mut fx = RepoFixture::new(dir.path());
            fx.write(FIX_CENSUS, MIXED_CENSUS);
            fx.write(FIX_CHUNK, MIXED_CHUNK);

            let live = ledger_of(&fx).live;

            for (name, why) in [
                ("alpha_op", "is documented in a chunk"),
                ("eta_op", "is documented (its allow marker is merely stale)"),
                ("beta_op", "carries a well-formed allow marker"),
                (
                    "zeta_op",
                    "carries a REASONLESS marker — a defect to fix, not debt to freeze",
                ),
            ] {
                assert!(
                    !live.contains(&undocumented(name)),
                    "`{name}` must NOT be live debt: it {why}. Got {live:?}"
                );
            }
            for name in ["delta_op", "epsilon_op"] {
                assert!(
                    live.contains(&undocumented(name)),
                    "`{name}` is undocumented with no allow marker, so it MUST be live \
                     debt. Got {live:?}"
                );
            }
        }

        /// A fabrication is ledgered by the chunk that makes the claim, never as a
        /// bare name — it has no registry entry to key on.
        #[test]
        fn live_debt_carries_fabrications_as_path_name_rows() {
            let dir = tempfile::tempdir().expect("tempdir");
            let mut fx = RepoFixture::new(dir.path());
            fx.write(FIX_CENSUS, MIXED_CENSUS);
            fx.write(FIX_CHUNK, MIXED_CHUNK);

            let live = ledger_of(&fx).live;

            assert!(
                live.contains(&fabricated(FIX_CHUNK, "phantom_op")),
                "got {live:?}"
            );
            assert!(!live.contains(&undocumented("phantom_op")), "got {live:?}");
        }

        /// A ledger derived from an empty census or an empty chunk corpus would read
        /// every committed row as stale, so a shrink-only regeneration over it would
        /// wipe the file — and a listing holding neither input scans nothing at all.
        /// Both entry points refuse the same trees:
        /// `baseline_ledger` by name, `check()` as exactly one High finding naming the
        /// empty input, so the hard gate reds rather than passing a tree it never read.
        #[test]
        fn check_and_baseline_ledger_refuse_the_same_degenerate_trees() {
            let dir = tempfile::tempdir().expect("tempdir");
            RepoFixture::new(dir.path())
                .write_untracked(FIX_CENSUS, MIXED_CENSUS)
                .write_untracked(FIX_CHUNK, MIXED_CHUNK)
                .write_untracked(FIX_BASELINE, "phantom_op\n");

            for (tracked, refusal, category, input) in [
                (
                    &["README.md"][..],
                    DegenerateInputs::EmptyCensus,
                    "census-empty",
                    FIX_CENSUS,
                ),
                (
                    &[FIX_CHUNK, FIX_BASELINE][..],
                    DegenerateInputs::EmptyCensus,
                    "census-empty",
                    FIX_CENSUS,
                ),
                (
                    &[FIX_CENSUS, FIX_BASELINE][..],
                    DegenerateInputs::NoChunks,
                    "no-chunks",
                    "crates/reify-mcp/src/tools/chunks/",
                ),
            ] {
                let mut fx = RepoFixture::new(dir.path());
                for path in tracked {
                    fx.track_only(path);
                }
                let ctx = fx.context();
                let listing = fx.listing();
                assert_eq!(
                    reify_audit::pdoccover::baseline_ledger(&ctx, &listing),
                    Err(refusal),
                    "tracked {tracked:?}"
                );

                let findings = reify_audit::pdoccover::check(&ctx, &listing);
                assert_eq!(findings.len(), 1, "tracked {tracked:?}: got {findings:?}");
                let f = &findings[0];
                assert_eq!(f.severity(), Severity::High, "tracked {tracked:?}");
                assert_eq!(f.pattern(), Pattern::PDocCover, "tracked {tracked:?}");
                assert_eq!(
                    finding_category(f),
                    category,
                    "tracked {tracked:?}: {:?}",
                    f.summary()
                );
                assert_eq!(
                    f.evidence(),
                    vec![EvidenceRef::File {
                        path: input.to_string()
                    }],
                    "tracked {tracked:?}"
                );
                assert!(
                    f.summary().contains(&refusal.to_string()),
                    "the finding carries the same explanation the generator prints; got {:?}",
                    f.summary()
                );
            }
        }

        // ─────────────────────────────────────────────────────────────────────────────
        // step-23: real-repo smoke — PRD leaf γ's observable signal
        // ─────────────────────────────────────────────────────────────────────────────

        /// The stable category prefixes. A summary carrying anything else means a
        /// category was added without updating the module header's contract table.
        const KNOWN_CATEGORIES: &[&str] = &[
            "undocumented-name",
            "fabricated-name",
            "stale-baseline-entry",
            "stale-allow-entry",
            "allow-missing-reason",
            "census-empty",
            "no-chunks",
        ];

        /// `check()` over the REAL repo, via `RealGitOps`.
        ///
        /// Deliberately NOT a zero-on-main guard: zero-on-main is the hard gate's job
        /// alone (`tests/infra/test_reify_audit_pdoccover.sh` against the committed
        /// ledger). A cargo copy of it would read chunks and a census source this crate
        /// does not own, so a chunk edit that stales a ledger row would red the next
        /// unrelated reify-audit task rather than the change that caused it.
        ///
        /// So this asserts only invariants that no concurrent chunk edit can flip:
        /// the census is non-empty, every finding is well-formed, and the order is
        /// deterministic.
        /// It names no specific name and freezes no count — #5434 (owns
        /// `chunks/stdlib.md`), #5347 and #5389 are all editing chunk content, and any
        /// count or name assertion here would flip RED on their merge rather than on a
        /// real defect.
        #[test]
        fn real_repo_smoke_findings_are_well_formed_and_deterministic() {
            let repo_root = workspace_root()
                .canonicalize()
                .expect("canonicalize repo root");

            let git = reify_audit::RealGitOps::new(&repo_root);
            let jc = MockJCodemunchOps::new();
            let ctx = AuditContext::new(repo_root.clone(), &git, &jc);

            // The listing check() is handed. A tree git cannot list (a
            // vendored/exported tree with no work-tree, or an empty index) has none,
            // and the assertions below would be meaningless.
            let tracked = ctx.git().ls_files().unwrap_or_else(|e| {
                panic!(
                    "{e} — the test is likely running outside a git work-tree. Fail rather \
                     than pass vacuously."
                )
            });
            for required in [FIX_CENSUS, "crates/reify-mcp/src/tools/chunks/stdlib.md"] {
                assert!(
                    tracked.contains(required),
                    "{required} must be tracked — it is a PDOCCOVER input, and without \
                     it the corresponding lane silently scans nothing"
                );
            }

            // (iv) Completes without panicking on the real tree.
            let findings = reify_audit::pdoccover::check(&ctx, &tracked);

            // (i) The omission lane is not blind. The property this test actually
            // wants is NON-VACUITY — that the lane built a census at all — not that
            // the census still has a residual.
            //
            // Asserting `undocumented >= 1` unconditionally would couple this test to
            // the ABSENCE of `pdoccover-baseline.txt`: the committed ledger absorbs the
            // residual. So: the census must be non-empty always, and the residual must
            // be non-empty only while nothing is ledgered.
            // `baseline_ledger` refuses a degenerate tree (an empty census, no
            // readable chunk) by name, so `Ok` is the public proof that the lane read
            // a non-empty census and a chunk corpus.
            let ledger = reify_audit::pdoccover::baseline_ledger(&ctx, &tracked);
            assert!(
                ledger.is_ok(),
                "the omission lane extracted an EMPTY census from the real census source, \
                 or read no chunk ({:?}) — it is scanning nothing, and would report \
                 clean no matter how far the chunks drifted. This is the \
                 silent-false-clean mode the floor guards exist to prevent.",
                ledger.as_ref().err()
            );

            let undocumented = findings
                .iter()
                .filter(|f| f.summary().starts_with("undocumented-name:"))
                .count();
            let baselined = repo_root.join(BASELINE_PATH).exists();
            assert!(
                undocumented >= 1 || baselined,
                "no `undocumented-name:` finding, and no baseline file at \
                 {BASELINE_PATH} to explain it. With a non-empty census and \
                 nothing suppressing it, zero residual means the omission lane went \
                 blind (a chunk-path change, or a documented-name matcher that now \
                 matches everything) — NOT that the corpus was completed. Total \
                 findings: {}",
                findings.len()
            );

            // (ii) Every finding is well-formed.
            for f in &findings {
                assert_eq!(
                    f.pattern(),
                    Pattern::PDocCover,
                    "every finding must carry Pattern::PDocCover; got {:?} for {:?}",
                    f.pattern(),
                    f.summary()
                );
                assert_eq!(
                    f.severity(),
                    Severity::High,
                    "every PDOCCOVER finding rides at High; got {:?} for {:?}",
                    f.severity(),
                    f.summary()
                );
                let category = finding_category(f);
                assert!(
                    KNOWN_CATEGORIES.contains(&category),
                    "finding carries unknown category prefix {category:?}; expected one \
                     of {KNOWN_CATEGORIES:?}. A new category needs a row in the module \
                     header's contract table. Summary: {:?}",
                    f.summary()
                );
                assert!(
                    !finding_name(f).is_empty(),
                    "finding must name the offending symbol after its category prefix; \
                     got {:?}",
                    f.summary()
                );
                let files: Vec<&String> = f
                    .evidence()
                    .iter()
                    .filter_map(|e| match e {
                        EvidenceRef::File { path } => Some(path),
                        _ => None,
                    })
                    .collect();
                assert_eq!(
                    f.evidence().len(),
                    1,
                    "each finding carries exactly one evidence ref; got {:?} for {:?}",
                    f.evidence(),
                    f.summary()
                );
                assert_eq!(
                    files.len(),
                    1,
                    "that evidence ref must be an EvidenceRef::File — PDOCCOVER is a \
                     working-tree detector with no commit, runs-db or task-metadata \
                     evidence to offer; got {:?} for {:?}",
                    f.evidence(),
                    f.summary()
                );
                assert!(
                    !files[0].is_empty(),
                    "evidence path must be non-empty for {:?}",
                    f.summary()
                );
            }

            // (iii) Deterministic across two consecutive runs over an unchanged tree.
            // Sort order is the reporting contract: /audit diffs consecutive runs, and
            // an unstable order would show spurious churn on every sweep.
            let again = reify_audit::pdoccover::check(&ctx, &tracked);
            let first: Vec<String> = findings.iter().map(|f| f.summary()).collect();
            let second: Vec<String> = again.iter().map(|f| f.summary()).collect();
            assert_eq!(
                first, second,
                "two consecutive check() runs over an unchanged tree must produce a \
                 byte-identical finding sequence"
            );
        }
    }
}
