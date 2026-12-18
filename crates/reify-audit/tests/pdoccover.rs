//! Integration tests for the PDOCCOVER registry↔chunk name-drift detector
//! (`pdoccover::check`): the omission lane, plus the census-merge and
//! `load_inputs` fail-safe amendments.
//!
//! Every test builds a hermetic [`RepoFixture`] tree: synthetic census-source,
//! `chunks/*.md` and `pdoccover-baseline.txt` files at the real paths
//! PDOCCOVER reads (`common::pdoccover_tree`), and the listing the detector is
//! handed. Only the listing is synthetic; `check()` reads real content from
//! disk. Every disposition assertion lives in a fixture tree, never against
//! the real tree, so a sibling task editing chunk content cannot flip these
//! RED.
//!
//! The other PDOCCOVER binaries: `pdoccover_fabrication` (the fabrication
//! lane and reasonless markers) and `pdoccover_ledger` (ratchet honesty,
//! ledger rows, the `baseline_ledger`/`check` shared derivation and the
//! real-repo smoke). The brittle-parse floor guards over the real census
//! source and chunk corpus are in-file unit tests of `src/pdoccover.rs` and
//! `src/pdoccover/oracle.rs`.
//!
//! User-observable signal: `cargo test -p reify-audit --test pdoccover`

mod common;

mod pdoccover {
    mod tests {
        use crate::common::pdoccover_tree::{
            ALPHA_CHUNK, FIX_BASELINE, FIX_CENSUS, FIX_CHUNK, FIX_GEOMETRY_CENSUS, SILENT_CHUNK,
            finding_category, finding_name,
        };
        use reify_audit::pdoccover::DegenerateInputs;
        use reify_audit::test_support::RepoFixture;
        use reify_audit::{EvidenceRef, Finding, GitMethod, MockGitOps, Pattern, Severity};
        use std::collections::BTreeSet;

        // ─────────────────────────────────────────────────────────────────────────────
        // step-7: OMISSION-direction `check()` integration — the three-way disposition
        // ─────────────────────────────────────────────────────────────────────────────

        /// A registry whose four names exercise all three compliant dispositions plus
        /// the offender:
        ///
        /// - `alpha_op` — documented in a chunk;
        /// - `beta_op`  — `// pdoccover:allow — <reason>` on its entry line;
        /// - `gamma_op` — listed in `pdoccover-baseline.txt`;
        /// - `delta_op` — bare, and therefore the ONLY offender.
        const FOUR_WAY_CENSUS: &str = "\
//! Fixture registry for the PDOCCOVER omission lane.

pub const GEOMETRY_FUNCTION_NAMES: &[&str] = &[
    \"alpha_op\",
    \"beta_op\", // pdoccover:allow — internal lowering shim
    \"gamma_op\",
    \"delta_op\",
];
";

        /// With all three exemption channels populated, `check()` reports exactly the
        /// one bare name, as a High `undocumented-name:` finding whose evidence points
        /// at the registry source.
        #[test]
        fn omission_lane_reports_only_the_bare_name() {
            let dir = tempfile::tempdir().expect("tempdir");
            let mut fx = RepoFixture::new(dir.path());

            fx.write(FIX_CENSUS, FOUR_WAY_CENSUS);
            fx.write(FIX_CHUNK, ALPHA_CHUNK);
            fx.write(
                FIX_BASELINE,
                "# PDOCCOVER ratchet baseline — one name per line.\n\ngamma_op\n",
            );

            let findings = fx.run(reify_audit::pdoccover::check);

            assert_eq!(
                findings.len(),
                1,
                "expected exactly 1 finding (the bare `delta_op`); documented/allowed/\
                 baselined names must all be exempt. Got {}: {:?}",
                findings.len(),
                findings
            );

            let f = &findings[0];
            assert_eq!(
                f.pattern(),
                Pattern::PDocCover,
                "finding must carry the PDocCover pattern; got {:?}",
                f.pattern()
            );
            assert_eq!(
                f.severity(),
                Severity::High,
                "every PDOCCOVER finding rides at High severity; got {:?}",
                f.severity()
            );
            assert!(
                f.summary().starts_with("undocumented-name:"),
                "summary must carry the stable `undocumented-name:` category prefix; \
                 got {:?}",
                f.summary()
            );
            assert_eq!(
                finding_name(f),
                "delta_op",
                "the offender must be `delta_op`; got summary {:?}",
                f.summary()
            );
            assert!(
                f.evidence()
                    .iter()
                    .any(|e| matches!(e, EvidenceRef::File { path } if path == FIX_CENSUS)),
                "evidence must point at the registry source {FIX_CENSUS:?}; got {:?}",
                f.evidence()
            );
        }

        /// A census source whose registry mixes identifier names with unit SYMBOLS a
        /// name table could plausibly carry — one of which occurs non-boundary-delimited in
        /// the chunk below, which is the shape that used to take the whole detector
        /// down with `byte index is not a char boundary`.
        const NON_ASCII_CENSUS: &str = "\
//! Fixture registry mixing builtin names with non-identifier unit symbols.

pub const GEOMETRY_FUNCTION_NAMES: &[&str] = &[
    \"alpha_op\",
    \"µm\",
    \"°C\",
    \"m/s\",
    \"delta_op\",
];
";

        /// Prose that mentions the multibyte tokens ONLY without word boundaries — the
        /// retry path — plus the `§`/`→` a real chunk carries.
        const NON_ASCII_CHUNK: &str = "\
# Geometry §3 — tolerances

- `alpha_op(shape, amount)` — the alpha operation.
- Machining tolerance is 5µm at 20°C → tighter than cast.
";

        /// A non-ASCII corpus must be scanned, not crashed on, and must not put an
        /// unsatisfiable entry into the ratchet.
        ///
        /// Two defects met here: `contains_word`'s boundary-rejected retry stepped one
        /// BYTE, so a multibyte census name plus one non-boundary occurrence panicked
        /// mid-scan; and the census admitted non-identifier tokens at all, so `µm`
        /// would have become an `undocumented-name:` that no chunk edit could satisfy
        /// (the ASCII boundary alphabet can never report such a token documented).
        /// `check()`'s contract is "unreadable files are skipped fail-safe (no finding,
        /// no panic)" — a panic reachable from corpus CONTENT breaks it just as badly.
        #[test]
        fn a_non_ascii_registry_and_chunk_are_scanned_not_panicked_on() {
            let dir = tempfile::tempdir().expect("tempdir");
            let mut fx = RepoFixture::new(dir.path());

            fx.write(FIX_CENSUS, NON_ASCII_CENSUS);
            fx.write(FIX_CHUNK, NON_ASCII_CHUNK);

            let findings = fx.run(reify_audit::pdoccover::check);

            let names: Vec<&str> = findings.iter().map(finding_name).collect();
            assert_eq!(
                names,
                vec!["delta_op"],
                "only the identifier-shaped undocumented name may be reported: the \
                 multibyte and punctuated tokens are not documentable builtin call \
                 names and must never enter the census. Got {findings:?}"
            );
        }

        /// PRD leaf γ contract: the baseline file "may be empty/absent at this stage".
        /// Absent → no error, no panic, and the previously-baselined name simply joins
        /// the offender set.
        #[test]
        fn omission_lane_tolerates_an_absent_baseline_file() {
            let dir = tempfile::tempdir().expect("tempdir");
            let mut fx = RepoFixture::new(dir.path());

            fx.write(FIX_CENSUS, FOUR_WAY_CENSUS);
            fx.write(FIX_CHUNK, ALPHA_CHUNK);
            // No baseline file written, and none tracked.

            let findings = fx.run(reify_audit::pdoccover::check);

            let names: Vec<&str> = findings.iter().map(finding_name).collect();
            assert_eq!(
                names,
                vec!["delta_op", "gamma_op"],
                "with the baseline absent, `gamma_op` loses its exemption and joins \
                 `delta_op`; the documented and allow-marked names stay exempt. \
                 Got {findings:?}"
            );
            assert!(
                findings
                    .iter()
                    .all(|f| f.summary().starts_with("undocumented-name:")),
                "both findings are omission offenders; got {findings:?}"
            );
        }

        /// An EMPTY baseline file is the other half of the same contract — it must
        /// behave exactly like an absent one, not like a parse error.
        #[test]
        fn omission_lane_tolerates_an_empty_baseline_file() {
            let dir = tempfile::tempdir().expect("tempdir");
            let mut fx = RepoFixture::new(dir.path());

            fx.write(FIX_CENSUS, FOUR_WAY_CENSUS);
            fx.write(FIX_CHUNK, ALPHA_CHUNK);
            fx.write(FIX_BASELINE, "");

            let findings = fx.run(reify_audit::pdoccover::check);

            let names: Vec<&str> = findings.iter().map(finding_name).collect();
            assert_eq!(
                names,
                vec!["delta_op", "gamma_op"],
                "an empty baseline exempts nothing; got {findings:?}"
            );
        }

        /// Findings are deterministically ordered by (category, name) — not by
        /// declaration order, and not by whatever order the registry walk happened to
        /// visit. A detector whose output reorders between runs cannot be diffed, and
        /// the `pdoccover-baseline-gen` regenerator consumes this ordering directly.
        #[test]
        fn omission_findings_are_deterministically_ordered() {
            let dir = tempfile::tempdir().expect("tempdir");
            let mut fx = RepoFixture::new(dir.path());

            // Declaration order is deliberately anti-sorted, and spans two registries
            // so cross-registry ordering is exercised too. `kilo_op` carries a
            // reasonless marker and `eta_op` is documented-but-still-baselined, so the
            // finding list spans THREE categories — without them the category half of
            // the (category, name) sort key would be unexercised, and the assertion
            // below would compare a constant vector to itself.
            fx.write(
                FIX_CENSUS,
                "\
pub const GEOMETRY_FUNCTION_NAMES: &[&str] = &[
    \"zulu_op\",
    \"kilo_op\", // pdoccover:allow
    \"mike_op\",
    \"eta_op\",
];

pub const DYNAMICS_QUERY_NAMES: &[&str] = &[
    \"alpha_op\",
    \"bravo_op\",
];
",
            );
            fx.write(FIX_CHUNK, "# Geometry\n\n- `eta_op(shape)` — documented.\n");
            fx.write(FIX_BASELINE, "eta_op\n");

            let ctx = fx.context();
            let tracked = fx.listing();
            let findings = reify_audit::pdoccover::check(&ctx, &tracked);

            // (category, name), fully: `allow-missing-reason` < `stale-baseline-entry`
            // < `undocumented-name` lexicographically, and names sort within each.
            let pairs: Vec<(&str, &str)> = findings
                .iter()
                .map(|f| (finding_category(f), finding_name(f)))
                .collect();
            assert_eq!(
                pairs,
                vec![
                    ("allow-missing-reason", "kilo_op"),
                    ("stale-baseline-entry", "eta_op"),
                    ("undocumented-name", "alpha_op"),
                    ("undocumented-name", "bravo_op"),
                    ("undocumented-name", "mike_op"),
                    ("undocumented-name", "zulu_op"),
                ],
                "findings must sort by (category, name) — categories grouped in \
                 lexicographic order, names sorted within each group, across \
                 registries and irrespective of declaration order; got {findings:?}"
            );

            // The category half of the key, asserted against a fixture that actually
            // spans several categories rather than a single-category constant.
            let cats: Vec<&str> = findings.iter().map(finding_category).collect();
            let distinct: std::collections::BTreeSet<&str> = cats.iter().copied().collect();
            assert!(
                distinct.len() >= 3,
                "fixture sanity — the ordering assertion is only meaningful if the \
                 finding list spans several categories; got {distinct:?}"
            );
            let mut sorted_cats = cats.clone();
            sorted_cats.sort_unstable();
            assert_eq!(
                cats, sorted_cats,
                "category prefixes must be non-decreasing across the finding list, so \
                 a future category never interleaves with an existing one; got {cats:?}"
            );

            // Re-running over the same tree must reproduce the list byte-for-byte.
            let again = reify_audit::pdoccover::check(&ctx, &tracked);
            assert_eq!(
                again.iter().map(Finding::summary).collect::<Vec<_>>(),
                findings.iter().map(Finding::summary).collect::<Vec<_>>(),
                "two runs over an unchanged tree must produce identical output"
            );
        }

        // ─────────────────────────────────────────────────────────────────────────────
        // amendments: contracts the plan's fixtures left unexercised
        //
        // Every fixture above declares each name exactly once and writes every tracked
        // file it lists, so two load-bearing code paths had no test: the census merge
        // arm (a name declared in several registries) and load_inputs' fail-safe
        // branches. Both are live on the real tree — `single` and `flat_map` are each
        // declared twice in the census source — and both encode a stated contract.
        // ─────────────────────────────────────────────────────────────────────────────

        /// `delta_op` is declared in TWO registries — once bare, once with a
        /// well-formed allow marker. The census is keyed by NAME, so it must yield
        /// exactly ONE finding, not one per declaration site.
        ///
        /// The contract: "reporting the same undocumented name twice would make the
        /// ratchet count depend on an internal census-source factoring detail". Splitting
        /// or merging a registry must not move the number.
        #[test]
        fn a_name_declared_in_two_registries_yields_one_finding() {
            let dir = tempfile::tempdir().expect("tempdir");
            let mut fx = RepoFixture::new(dir.path());

            fx.write(
                FIX_CENSUS,
                "\
pub const GEOMETRY_FUNCTION_NAMES: &[&str] = &[
    \"delta_op\",
];

pub const DYNAMICS_QUERY_NAMES: &[&str] = &[
    \"delta_op\", // pdoccover:allow — declared in both families
];
",
            );
            fx.write(FIX_CHUNK, SILENT_CHUNK);

            let ctx = fx.context();
            let tracked = fx.listing();
            let findings = reify_audit::pdoccover::check(&ctx, &tracked);

            // First-well-formed-reason-wins: the second declaration's marker exempts
            // the name, so the merged entry is Exempt and nothing is reported.
            assert!(
                findings.is_empty(),
                "a well-formed allow marker on ANY declaring line exempts the merged \
                 census name; got {:?}",
                findings
                    .iter()
                    .map(|f| f.summary())
                    .collect::<Vec<_>>()
            );

            // An exempt name is not debt, so there is nothing for the ledger to hold.
            assert_eq!(
                reify_audit::pdoccover::baseline_ledger(&ctx, &tracked).map(|ledger| ledger.live),
                Ok(BTreeSet::new()),
            );
        }

        /// A reasonless marker on EITHER declaring line wins over a bare sibling
        /// declaration: `allow_missing_reason` is OR-folded across declarations, and
        /// the malformed marker is reported once.
        ///
        /// Asserted in BOTH declaration orders. A merge that simply let the LAST
        /// declaration overwrite the first would satisfy one order and fail the other,
        /// so testing a single order would not distinguish an OR-fold from a
        /// last-wins overwrite.
        #[test]
        fn a_reasonless_marker_on_either_declaration_wins() {
            for (label, src) in [
                (
                    "marker second",
                    "\
pub const GEOMETRY_FUNCTION_NAMES: &[&str] = &[
    \"delta_op\",
];

pub const DYNAMICS_QUERY_NAMES: &[&str] = &[
    \"delta_op\", // pdoccover:allow
];
",
                ),
                (
                    "marker first",
                    "\
pub const GEOMETRY_FUNCTION_NAMES: &[&str] = &[
    \"delta_op\", // pdoccover:allow
];

pub const DYNAMICS_QUERY_NAMES: &[&str] = &[
    \"delta_op\",
];
",
                ),
            ] {
                let dir = tempfile::tempdir().expect("tempdir");
                let mut fx = RepoFixture::new(dir.path());
                fx.write(FIX_CENSUS, src);
                fx.write(FIX_CHUNK, SILENT_CHUNK);

                let ctx = fx.context();
                let tracked = fx.listing();
                let findings = reify_audit::pdoccover::check(&ctx, &tracked);

                let summaries: Vec<String> = findings.iter().map(|f| f.summary()).collect();
                assert_eq!(
                    findings.len(),
                    1,
                    "[{label}] a name declared twice yields at most ONE finding; got \
                     {summaries:?}"
                );
                assert_eq!(
                    finding_category(&findings[0]),
                    "allow-missing-reason",
                    "[{label}] a reasonless marker on ANY declaring line is OR-folded \
                     into the merged census entry and wins over the bare declaration; \
                     got {summaries:?}"
                );
                assert_eq!(finding_name(&findings[0]), "delta_op");

                // Provenance is FIRST-declaration-wins, so the reported line does not
                // depend on which registry happens to carry the marker.
                assert!(
                    findings[0].summary().contains(&format!("{FIX_CENSUS}:2")),
                    "[{label}] the finding must cite the FIRST declaration \
                     ({FIX_CENSUS}:2); got {summaries:?}"
                );

                assert_eq!(
                    reify_audit::pdoccover::baseline_ledger(&ctx, &tracked).map(|ledger| ledger.live),
                    Ok(BTreeSet::new()),
                    "[{label}] a malformed marker is fixed, never ledgered"
                );
            }
        }

        /// Only TRACKED files participate. An untracked chunk sitting on disk must not
        /// document anything.
        ///
        /// The module header claims "a stray untracked `builtin_families.rs.orig` or a scratch
        /// chunk never perturbs the census" — this is what verifies it. Without the
        /// tracked-listing filter, an agent's scratch markdown in the chunks directory
        /// would silently satisfy the ratchet.
        #[test]
        fn an_untracked_chunk_documents_nothing() {
            let dir = tempfile::tempdir().expect("tempdir");
            let mut fx = RepoFixture::new(dir.path());

            fx.write(FIX_CENSUS, FOUR_WAY_CENSUS);
            // On disk, and it DOES mention every name — but it is not tracked.
            fx.write_untracked(
                "crates/reify-mcp/src/tools/chunks/scratch.md",
                "# Scratch\n\n`alpha_op(x)` `beta_op(x)` `gamma_op(x)` `delta_op(x)`\n",
            );

            // The only TRACKED chunk documents nothing.
            fx.write(FIX_CHUNK, SILENT_CHUNK);
            let ctx = fx.context();
            let tracked = fx.listing();
            let findings = reify_audit::pdoccover::check(&ctx, &tracked);

            let names: Vec<&str> = findings.iter().map(finding_name).collect();
            assert_eq!(
                names,
                vec!["alpha_op", "delta_op", "gamma_op"],
                "an untracked chunk must document nothing — only `beta_op`'s allow \
                 marker exempts it. Had the scratch file counted, all four names would \
                 be documented and the sole finding would be a `stale-allow-entry:` \
                 for `beta_op`. Got {findings:?}"
            );
        }

        /// The dispatcher enumerates once and hands the listing over: PDOCCOVER must
        /// census THAT listing, never re-ask `ctx.git()`. The context's git fails
        /// `ls_files` outright, so a detector that re-enumerated would lose the tree.
        #[test]
        fn pdoccover_reads_the_enumeration_it_is_handed() {
            let dir = tempfile::tempdir().expect("tempdir");
            let mut git = MockGitOps::new();
            git.fail(GitMethod::LsFiles);
            let mut fx = RepoFixture::new(dir.path()).with_git(git);
            fx.write(FIX_CENSUS, FOUR_WAY_CENSUS);
            fx.write(FIX_CHUNK, SILENT_CHUNK);

            let findings = fx.run(reify_audit::pdoccover::check);

            assert_eq!(
                findings.iter().map(finding_name).collect::<Vec<_>>(),
                vec!["alpha_op", "delta_op", "gamma_op"],
                "the handed listing's undocumented names must be reported; got {findings:?}"
            );
            assert_eq!(
                fx.git().ls_files_calls(),
                0,
                "the detector must not enumerate the tree itself"
            );
        }

        /// A file that is TRACKED but unreadable (listed in the index, absent from the
        /// work tree) is skipped without a panic.
        ///
        /// When that empties the census or the chunk corpus, the tree is degenerate:
        /// ONE finding naming the empty input. Never a wall of false findings (every
        /// name undocumented, every ledger row stale — a mid-rebase working tree), and
        /// never silence (a clean pass over a tree nobody read).
        #[test]
        fn a_tracked_but_missing_file_is_skipped_fail_safe() {
            let dir = tempfile::tempdir().expect("tempdir");
            let mut fx = RepoFixture::new(dir.path());

            // Nothing is written to disk at all; every path below is index-only.
            fx.track_only(FIX_CENSUS);
            fx.track_only(FIX_CHUNK);
            fx.track_only(FIX_BASELINE);
            let ctx = fx.context();
            let tracked = fx.listing();

            let findings = reify_audit::pdoccover::check(&ctx, &tracked);
            assert_eq!(
                findings.iter().map(finding_category).collect::<Vec<_>>(),
                vec!["census-empty"],
                "an unreadable census source is one finding naming it; got {findings:?}"
            );
            assert_eq!(
                reify_audit::pdoccover::baseline_ledger(&ctx, &tracked),
                Err(DegenerateInputs::EmptyCensus),
                "an unreadable census must be refused, never read as a clean ledger"
            );

            // The inverse half: a readable census source over an unreadable chunk corpus is
            // the one `no-chunks:` finding, not every name reported undocumented.
            // The census source is already tracked: give it content, not a second
            // listing entry.
            fx.write_untracked(FIX_CENSUS, FOUR_WAY_CENSUS);
            let findings = fx.run(reify_audit::pdoccover::check);
            assert_eq!(
                findings.iter().map(finding_category).collect::<Vec<_>>(),
                vec!["no-chunks"],
                "with the chunk corpus unreadable, the one finding names it; got {findings:?}"
            );
        }

        // ─────────────────────────────────────────────────────────────────────────────
        // geometry-on-the-core β (#12294): the second census file
        // ─────────────────────────────────────────────────────────────────────────────

        /// The geometry builtins' names, declared in reify-builtins: one documented,
        /// one not.
        const GEOMETRY_NAMES_CENSUS: &str = "\
//! Fixture geometry name vocabulary.

pub const FIXTURE_GEO_NAMES: &[&str] = &[\"frobnicate_solid\", \"documented_solid\"];
";

        /// The compiler catalogue, declaring one name the chunk documents.
        const ONE_DOCUMENTED_CENSUS: &str = "\
pub const GEOMETRY_QUERY_NAMES: &[&str] = &[
    \"documented_solid\",
];
";

        /// A chunk documenting `documented_solid` and nothing else.
        const DOCUMENTED_SOLID_CHUNK: &str = "\
# Geometry

- `documented_solid(w)` — a documented solid.
";

        /// The omission census reads the geometry names file too: an undocumented
        /// name declared there is ONE `undocumented-name:` finding that names that
        /// file, both in its text and in its evidence.
        #[test]
        fn omission_lane_reads_the_geometry_names_census_file() {
            let dir = tempfile::tempdir().expect("tempdir");
            let mut fx = RepoFixture::new(dir.path());
            fx.write(FIX_CENSUS, ONE_DOCUMENTED_CENSUS);
            fx.write(FIX_GEOMETRY_CENSUS, GEOMETRY_NAMES_CENSUS);
            fx.write(FIX_CHUNK, DOCUMENTED_SOLID_CHUNK);

            let findings = fx.run(reify_audit::pdoccover::check);

            assert_eq!(
                findings.iter().map(|f| (finding_category(f), finding_name(f))).collect::<Vec<_>>(),
                vec![("undocumented-name", "frobnicate_solid")],
                "exactly the undocumented geometry name; got {findings:?}"
            );
            let f = &findings[0];
            assert!(
                f.summary().contains(FIX_GEOMETRY_CENSUS),
                "the finding names the file the name is declared in; got {:?}",
                f.summary()
            );
            assert!(
                !f.summary().contains(FIX_CENSUS),
                "the finding does not name the compiler catalogue; got {:?}",
                f.summary()
            );
            assert!(
                f.evidence()
                    .iter()
                    .any(|e| matches!(e, EvidenceRef::File { path } if path == FIX_GEOMETRY_CENSUS)),
                "evidence points at {FIX_GEOMETRY_CENSUS:?}; got {:?}",
                f.evidence()
            );
        }

        /// A name declared in both census files is one census name: one finding.
        #[test]
        fn a_name_declared_in_both_census_files_yields_one_finding() {
            let dir = tempfile::tempdir().expect("tempdir");
            let mut fx = RepoFixture::new(dir.path());
            fx.write(
                FIX_CENSUS,
                "pub const GEOMETRY_QUERY_NAMES: &[&str] = &[\n    \"frobnicate_solid\",\n];\n",
            );
            fx.write(FIX_GEOMETRY_CENSUS, GEOMETRY_NAMES_CENSUS);
            fx.write(FIX_CHUNK, DOCUMENTED_SOLID_CHUNK);

            let findings = fx.run(reify_audit::pdoccover::check);

            assert_eq!(
                findings.iter().map(finding_name).collect::<Vec<_>>(),
                vec!["frobnicate_solid"],
                "one finding for a name in both files; got {findings:?}"
            );
        }

        /// A tree tracking only the geometry names file has a census; a tree
        /// tracking neither census file is still `census-empty`, naming the
        /// compiler catalogue.
        #[test]
        fn the_census_is_empty_only_when_neither_census_file_yields_a_name() {
            let dir = tempfile::tempdir().expect("tempdir");
            let mut fx = RepoFixture::new(dir.path());
            fx.write(FIX_GEOMETRY_CENSUS, GEOMETRY_NAMES_CENSUS);
            fx.write(FIX_CHUNK, DOCUMENTED_SOLID_CHUNK);
            let findings = fx.run(reify_audit::pdoccover::check);
            assert_eq!(
                findings.iter().map(|f| (finding_category(f), finding_name(f))).collect::<Vec<_>>(),
                vec![("undocumented-name", "frobnicate_solid")],
                "the geometry names file alone is a census; got {findings:?}"
            );

            let dir = tempfile::tempdir().expect("tempdir");
            let mut fx = RepoFixture::new(dir.path());
            fx.write(FIX_CHUNK, DOCUMENTED_SOLID_CHUNK);
            let findings = fx.run(reify_audit::pdoccover::check);
            assert_eq!(
                findings.iter().map(|f| (finding_category(f), finding_name(f))).collect::<Vec<_>>(),
                vec![("census-empty", reify_audit::pdoccover::REGISTRY_CENSUS_PATH)],
                "with neither census file, one census-empty naming the catalogue; got {findings:?}"
            );
        }

        /// Both census files tracked and readable but declaring no registry: still
        /// one `census-empty`, naming the compiler catalogue.
        #[test]
        fn census_files_without_a_registry_are_still_an_empty_census() {
            let dir = tempfile::tempdir().expect("tempdir");
            let mut fx = RepoFixture::new(dir.path());
            for path in reify_audit::pdoccover::REGISTRY_CENSUS_PATHS {
                fx.write(path, "//! No registry here.\n");
            }
            fx.write(FIX_CHUNK, DOCUMENTED_SOLID_CHUNK);
            let findings = fx.run(reify_audit::pdoccover::check);
            assert_eq!(
                findings.iter().map(|f| (finding_category(f), finding_name(f))).collect::<Vec<_>>(),
                vec![("census-empty", reify_audit::pdoccover::REGISTRY_CENSUS_PATH)],
                "got {findings:?}"
            );
        }
    }
}
