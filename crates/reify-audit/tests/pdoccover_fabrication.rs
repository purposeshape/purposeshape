//! PDOCCOVER's fabrication lane (`pdoccover::check`): a chunk that documents
//! a call the compiler does not provide, and the reasonless
//! `pdoccover:allow` markers that subsume a fabrication.
//!
//! Every test drives `check()` over a hermetic [`RepoFixture`] tree whose
//! paths are the real ones PDOCCOVER reads (`common::pdoccover_tree`).
//!
//! User-observable signal: `cargo test -p reify-audit --test pdoccover_fabrication`

mod common;

mod pdoccover_fabrication {
    mod tests {
        use crate::common::pdoccover_tree::{
            FIX_CENSUS, FIX_GEOMETRY_CENSUS, FIX_RI, FIX_STDLIB_CHUNK, finding_category,
            finding_name,
        };
        use reify_audit::test_support::RepoFixture;
        use reify_audit::{EvidenceRef, Severity};

        // ─────────────────────────────────────────────────────────────────────────────
        // step-15: FABRICATION direction — a chunk that documents a call the compiler
        // does not provide
        //
        // This is the direction that costs a design-authoring agent the most: it reads
        // the chunk, writes the call, and the compile fails on something the reference
        // promised. Every disposition here is pinned in a TEMPDIR, never against the
        // real tree — `offset_surface` has since left the real stdlib.md, and a test
        // that pinned it there would have flipped RED for an unrelated reason.
        // ─────────────────────────────────────────────────────────────────────────────

        /// The chunk under test. Line numbers are load-bearing for the assertions:
        /// 3 `extrude`, 4 `revolve`, 5 `offset_surface`, 6 `planned_op`,
        /// 7 `sketchy_op`.
        const FABRICATION_CHUNK: &str = "\
# Stdlib

- `extrude(profile, height)` — real: declared in a `*_NAMES` registry.
- `revolve(profile, axis, angle)` — real: declared ONLY in the `.ri` stdlib.
- `offset_surface(surface, distance)` — fabricated: exists nowhere.
- `planned_op(x)` <!-- pdoccover:allow — planned, see #5434 -->
- `sketchy_op(x)` <!-- pdoccover:allow -->
";

        /// The fabrication lane over a tree where every disposition is represented.
        ///
        /// Exactly two findings survive: the bare fabrication, and the phantom whose
        /// escape hatch has no reason. The oracle-backed names and the properly
        /// allow-marked phantom produce nothing.
        #[test]
        fn fabrication_lane_reports_names_that_exist_nowhere() {
            let dir = tempfile::tempdir().expect("tempdir");
            let mut fx = RepoFixture::new(dir.path());

            // Oracle arm 1: a Rust registry literal.
            fx.write(
                FIX_CENSUS,
                "pub const GEOMETRY_FUNCTION_NAMES: &[&str] = &[\n    \"extrude\",\n];\n",
            );
            // Oracle arm 2: a `.ri` declaration with no Rust literal anywhere.
            fx.write(
                FIX_RI,
                "pub fn revolve(profile: Profile, axis: Axis, angle: Angle) -> Solid { x }\n",
            );
            fx.write(FIX_STDLIB_CHUNK, FABRICATION_CHUNK);

            let findings = fx.run(reify_audit::pdoccover::check);

            let names: Vec<&str> = findings.iter().map(finding_name).collect();
            assert_eq!(
                names,
                vec!["sketchy_op", "offset_surface"],
                "expected exactly the reasonless-marker phantom and the bare \
                 fabrication, in (category, name) order. `extrude` is oracle-backed by \
                 a registry literal, `revolve` ONLY by the `.ri` stdlib arm, and \
                 `planned_op` carries a well-formed allow marker. Got {findings:?}"
            );

            // (b) the fabrication itself
            let fab = findings
                .iter()
                .find(|f| finding_name(f) == "offset_surface")
                .expect("offset_surface finding");
            assert!(
                fab.summary().starts_with("fabricated-name:"),
                "got {:?}",
                fab.summary()
            );
            assert_eq!(fab.severity(), Severity::High, "got {:?}", fab.severity());
            assert!(
                fab.summary().contains(&format!("{FIX_STDLIB_CHUNK}:5")),
                "the summary must locate the claim precisely — chunk path AND line, so \
                 the fix is one jump away; got {:?}",
                fab.summary()
            );
            assert!(
                fab.evidence()
                    .iter()
                    .any(|e| matches!(e, EvidenceRef::File { path } if path == FIX_STDLIB_CHUNK)),
                "evidence must point at the CHUNK (the file that lies), not at the \
                 compiler; got {:?}",
                fab.evidence()
            );

            // (d) the reasonless chunk-side marker
            let bad_marker = findings
                .iter()
                .find(|f| finding_name(f) == "sketchy_op")
                .expect("sketchy_op finding");
            assert!(
                bad_marker.summary().starts_with("allow-missing-reason:"),
                "a reasonless chunk-side marker suppresses nothing and is itself the \
                 finding; got {:?}",
                bad_marker.summary()
            );
            assert!(
                bad_marker
                    .evidence()
                    .iter()
                    .any(|e| matches!(e, EvidenceRef::File { path } if path == FIX_STDLIB_CHUNK)),
                "got {:?}",
                bad_marker.evidence()
            );
        }

        /// The `allow-missing-reason:` verdict must not be narrowed by any
        /// MENTION-SIDE filter.
        ///
        /// `fabrication_findings` reports a malformed marker keyed on a name, and the
        /// obvious way to find that name is to read `chunk_call_mentions`' output for
        /// the marked line. That coupling is a trap: every filter #5647 added there
        /// (`.`/`@` left delimiter, `reify_syntax::KEYWORDS`, file-scoped `ri_declared_name`,
        /// elided `(...)`) can drop the ONLY call-shaped token on a marked line, and a
        /// marker that yields no name yields no finding. The erosion is silent — the
        /// lane reports clean, nothing goes RED — and `allow-missing-reason:` is one of
        /// the categories the gate hard-gates, so PRD design decision 7's guarantee
        /// that "the escape hatch can never become un-reviewable" would quietly stop
        /// holding as the mention side got more precise.
        ///
        /// One case per filter. Each chunk also documents `extrude`, which is the only
        /// name in the fixture's registry, so the omission lane stays quiet and the
        /// assertion below sees the marker verdict alone.
        #[test]
        fn reasonless_marker_survives_every_mention_side_filter() {
            for (filter, chunk, expected_name) in [
                (
                    "reify_syntax::KEYWORDS membership (`auto` is a value literal, spec §2.10)",
                    "# Params\n\n- `auto(free)` <!-- pdoccover:allow -->\n\
                     - `extrude(profile, height)` — real.\n",
                    "auto",
                ),
                (
                    "`@` left delimiter (ad-hoc port/region designator, spec §D5)",
                    "# Connect\n\n- `pipe@region(outer)` <!-- pdoccover:allow -->\n\
                     - `extrude(profile, height)` — real.\n",
                    "region",
                ),
                (
                    "`.` left delimiter (member access)",
                    "# Query\n\n- `solid.volume()` <!-- pdoccover:allow -->\n\
                     - `extrude(profile, height)` — real.\n",
                    "volume",
                ),
                (
                    "elided `(...)` argument list (metavariable)",
                    "# Geometry\n\n- `primitive(...)` <!-- pdoccover:allow -->\n\
                     - `extrude(profile, height)` — real.\n",
                    "primitive",
                ),
                (
                    "file-scoped `ri_declared_name` (declared elsewhere in this chunk)",
                    "# Traits\n\n```\nfn make_default() -> Self\n```\n\
                     - `make_default(x)` <!-- pdoccover:allow -->\n\
                     - `extrude(profile, height)` — real.\n",
                    "make_default",
                ),
            ] {
                let dir = tempfile::tempdir().expect("tempdir");
                let mut fx = RepoFixture::new(dir.path());
                fx.write(
                    FIX_CENSUS,
                    "pub const GEOMETRY_FUNCTION_NAMES: &[&str] = &[\n    \"extrude\",\n];\n",
                );
                fx.write(FIX_STDLIB_CHUNK, chunk);

                let findings = fx.run(reify_audit::pdoccover::check);

                let got: Vec<(&str, &str)> = findings
                    .iter()
                    .map(|f| (finding_category(f), finding_name(f)))
                    .collect();
                assert_eq!(
                    got,
                    vec![("allow-missing-reason", expected_name)],
                    "[{filter}] a reasonless marker must stay reportable even though \
                     this filter drops the only call-shaped token on its line. If this \
                     is RED, `fabrication_findings`' pre-pass has been re-coupled to \
                     `chunk_call_mentions`' narrowed output and the escape hatch is \
                     now un-reviewable on those lines. Got {findings:?}"
                );
            }
        }

        /// A reasonless marker on a line the mention side drops must still SUBSUME the
        /// fabrication verdict for that name elsewhere in the same file — the
        /// precedence rule and the filter-independence rule have to hold together, not
        /// just one at a time.
        #[test]
        fn reasonless_marker_on_a_filtered_line_still_subsumes_the_fabrication() {
            let dir = tempfile::tempdir().expect("tempdir");
            let mut fx = RepoFixture::new(dir.path());
            fx.write(
                FIX_CENSUS,
                "pub const GEOMETRY_FUNCTION_NAMES: &[&str] = &[\n    \"extrude\",\n];\n",
            );
            // `ghost_op(...)` is elided on the MARKED line (filter 5 drops it) and
            // plain two lines below, where it is a live fabrication.
            fx.write(
                FIX_STDLIB_CHUNK,
                "# Stdlib\n\n- `ghost_op(...)` <!-- pdoccover:allow -->\n\
                 - `ghost_op(x)` — plain mention, no marker.\n\
                 - `extrude(profile, height)` — real.\n",
            );

            let findings = fx.run(reify_audit::pdoccover::check);

            let got: Vec<(&str, &str)> = findings
                .iter()
                .map(|f| (finding_category(f), finding_name(f)))
                .collect();
            assert_eq!(
                got,
                vec![("allow-missing-reason", "ghost_op")],
                "exactly one finding, and it must be the malformed marker: the marker \
                 is the defect to fix, and reporting the fabrication as well would \
                 charge one mistake twice. Got {findings:?}"
            );
            assert!(
                findings[0].summary().contains(&format!("{FIX_STDLIB_CHUNK}:3")),
                "the summary must cite the MARKER's line (3), not the plain mention's \
                 (4) — line 3 is the one the reader has to edit; got {:?}",
                findings[0].summary()
            );
        }

        /// One reasonless marker is ONE defect and costs exactly ONE
        /// `allow-missing-reason:` finding — the count never depends on how the marked
        /// line happens to be written.
        ///
        /// The counterpart to `reasonless_marker_survives_every_mention_side_filter`:
        /// that test proves the RAW harvest keeps a marker reportable when the filters
        /// drop its only token, and every one of its five fixtures carries exactly one
        /// call-shaped token. This one covers what the raw harvest ALTERED — a marked
        /// line with SEVERAL shapes. Keying the report by name would make the module's
        /// own canonical example, `translate(primitive(...), 0, 0, -h/2)`, cost two
        /// findings and `f(g(h(x)))` three, inflating a category the gate hard-gates
        /// by an amount no one chose. `fabrication_findings` therefore keys
        /// the REPORT by marker LINE and names it after the LEFTMOST call shape.
        ///
        /// Case (b) pins the other half of "per line": two markers sharing a
        /// representative name are two defects and two findings, each citing its own
        /// line, because each line is its own edit — a name-keyed map would collapse
        /// them and leave the second marker invisible.
        #[test]
        fn reasonless_marker_costs_exactly_one_finding_per_marker_line() {
            for (label, chunk, expected, marker_lines) in [
                (
                    "multi-shape marker line — the module's canonical `(...)` example",
                    "# Geometry\n\n- `translate(primitive(...), 0, 0, -h/2)` <!-- pdoccover:allow -->\n\
                     - `extrude(profile, height)` — real; keeps the omission lane quiet.\n",
                    vec![("allow-missing-reason", "translate")],
                    vec![3usize],
                ),
                (
                    "two markers sharing a representative name — two edits, two findings",
                    "# Stdlib\n\n- `ghost_op(x)` <!-- pdoccover:allow -->\n\
                     - `ghost_op(y)` <!-- pdoccover:allow -->\n\
                     - `extrude(profile, height)` — real; keeps the omission lane quiet.\n",
                    vec![
                        ("allow-missing-reason", "ghost_op"),
                        ("allow-missing-reason", "ghost_op"),
                    ],
                    vec![3usize, 4usize],
                ),
            ] {
                let dir = tempfile::tempdir().expect("tempdir");
                let mut fx = RepoFixture::new(dir.path());
                fx.write(
                    FIX_CENSUS,
                    "pub const GEOMETRY_FUNCTION_NAMES: &[&str] = &[\n    \"extrude\",\n];\n",
                );
                fx.write(FIX_STDLIB_CHUNK, chunk);

                let findings = fx.run(reify_audit::pdoccover::check);

                let got: Vec<(&str, &str)> = findings
                    .iter()
                    .map(|f| (finding_category(f), finding_name(f)))
                    .collect();
                assert_eq!(
                    got, expected,
                    "[{label}] one reasonless marker must cost exactly one finding, \
                     keyed on the LEFTMOST call shape of its line. If this is RED with \
                     EXTRA findings, `fabrication_findings` has gone back to keying the \
                     report by every raw name on the marked line, and the marker count \
                     now tracks incidental line syntax rather than the number of \
                     malformed markers. Got {findings:?}"
                );
                for (finding, line) in findings.iter().zip(&marker_lines) {
                    assert!(
                        finding
                            .summary()
                            .contains(&format!("{FIX_STDLIB_CHUNK}:{line}")),
                        "[{label}] each finding must cite its OWN marker line \
                         ({line}) — that is the line the reader has to edit; got {:?}",
                        finding.summary()
                    );
                }
            }
        }

        /// The subsumption set is deliberately WIDER than both the reported set and
        /// `chunk_call_mentions`' output — a recorded trade, not a side effect.
        ///
        /// `fabrication_findings` keys subsumption on every RAW name of a marked line,
        /// so a marker on `solid.volume()` also swallows the `fabricated-name: volume`
        /// verdict a bare `volume(x)` earns elsewhere in the same file, even though
        /// `.volume(` is never a mention. That is a false NEGATIVE, and this lane's
        /// mention-side filters otherwise never widen in that direction.
        ///
        /// It is accepted rather than fixed because the obvious narrowing — subsume
        /// only names that survive the filters on the marked line — re-couples the two
        /// sides and breaks
        /// `reasonless_marker_on_a_filtered_line_still_subsumes_the_fabrication` in the
        /// other direction: a marker whose only shape is filtered would then report the
        /// marker AND the fabrication, charging one mistake twice. The residue is
        /// self-healing (writing the reason body restores the fabrication verdict) and
        /// the marked line does textually name the token. Pinned so the trade is a
        /// decision with a test behind it — if this goes RED with a `fabricated-name:`
        /// finding as well, the narrowing was made deliberately and the doc comment
        /// must move with it.
        #[test]
        fn reasonless_marker_subsumes_a_fabrication_it_names_only_as_a_receiver() {
            let dir = tempfile::tempdir().expect("tempdir");
            let mut fx = RepoFixture::new(dir.path());
            fx.write(
                FIX_CENSUS,
                "pub const GEOMETRY_FUNCTION_NAMES: &[&str] = &[\n    \"extrude\",\n];\n",
            );
            // Line 3 names `volume` only as a member-access RECEIVER (filter 1 drops
            // it, so it is never a mention); line 4 claims it as a free function, which
            // on its own is a live fabrication.
            fx.write(
                FIX_STDLIB_CHUNK,
                "# Query\n\n- `solid.volume()` <!-- pdoccover:allow -->\n\
                 - `volume(x)` — unrelated free-function claim.\n\
                 - `extrude(profile, height)` — real; keeps the omission lane quiet.\n",
            );

            let findings = fx.run(reify_audit::pdoccover::check);

            let got: Vec<(&str, &str)> = findings
                .iter()
                .map(|f| (finding_category(f), finding_name(f)))
                .collect();
            assert_eq!(
                got,
                vec![("allow-missing-reason", "volume")],
                "the marked line's RAW name subsumes the fabrication verdict for the \
                 same name elsewhere in the file, even though the marked line only \
                 names it as a member-access receiver. Documented in \
                 `fabrication_findings`' doc comment as the one place this lane widens \
                 in the false-negative direction. Got {findings:?}"
            );
            assert!(
                findings[0].summary().contains(&format!("{FIX_STDLIB_CHUNK}:3")),
                "the reported line is the MARKER's (3), not the claim's (4); got {:?}",
                findings[0].summary()
            );
        }

        /// The `allow-missing-reason:` verdict SUBSUMES the fabrication verdict for the
        /// same name in the same file REGARDLESS OF LINE ORDER.
        ///
        /// `fabrication_findings` dedupes per (file, name), so a category-blind dedup
        /// set would let whichever finding came first win. Mentions arrive in line
        /// order, so with the marker BELOW the plain mention the fabrication would be
        /// emitted first and the malformed marker would then be swallowed by the dedup
        /// set and never reported at all — a hole in PRD design decision 7's guarantee
        /// that the escape hatch can never become un-reviewable, opened purely by where
        /// the marker sits in the file.
        ///
        /// `fabrication_lane_reports_names_that_exist_nowhere` only exercises the
        /// favourable order (its `sketchy_op` is mentioned once, on the marker line).
        /// This pins BOTH orders, and pins that the reported line is the MARKER's —
        /// the line the reader has to edit.
        #[test]
        fn reasonless_marker_wins_over_fabrication_in_either_line_order() {
            for (label, chunk, plain_line, marker_line) in [
                (
                    "marker BELOW the plain mention",
                    "# Stdlib\n\n- `ghost_op(x)` — plain mention, no marker.\n\n\
                     - `ghost_op(y)` <!-- pdoccover:allow -->\n\
                     - `extrude(profile, height)` — real; keeps the omission lane quiet.\n",
                    3usize,
                    5usize,
                ),
                (
                    "marker ABOVE the plain mention",
                    "# Stdlib\n\n- `ghost_op(y)` <!-- pdoccover:allow -->\n\n\
                     - `ghost_op(x)` — plain mention, no marker.\n\
                     - `extrude(profile, height)` — real; keeps the omission lane quiet.\n",
                    5usize,
                    3usize,
                ),
            ] {
                let dir = tempfile::tempdir().expect("tempdir");
                let mut fx = RepoFixture::new(dir.path());
                fx.write(
                    FIX_CENSUS,
                    "pub const GEOMETRY_FUNCTION_NAMES: &[&str] = &[\n    \"extrude\",\n];\n",
                );
                fx.write(FIX_STDLIB_CHUNK, chunk);

                let findings = fx.run(reify_audit::pdoccover::check);

                let cats: Vec<&str> = findings.iter().map(finding_category).collect();
                assert_eq!(
                    cats,
                    vec!["allow-missing-reason"],
                    "[{label}] exactly one finding, and it must be the malformed \
                     marker — the marker is the defect to fix and must never be \
                     invisible because a plain mention happened to come first. Got \
                     {findings:?}"
                );
                assert!(
                    findings[0]
                        .summary()
                        .contains(&format!("{FIX_STDLIB_CHUNK}:{marker_line}")),
                    "[{label}] the reported line must be the MARKER's ({marker_line}), \
                     not the plain mention's ({plain_line}) — that is the line the \
                     reader has to edit. Got {:?}",
                    findings[0].summary()
                );
            }
        }

        /// The same fabricated name mentioned repeatedly in one chunk is ONE defect
        /// and one finding — otherwise a name documented in a table, a fence and a
        /// heading would cost three, and the ratchet count would track prose volume
        /// instead of drift.
        #[test]
        fn fabrication_lane_dedupes_repeat_mentions_within_a_chunk() {
            let dir = tempfile::tempdir().expect("tempdir");
            let mut fx = RepoFixture::new(dir.path());

            // An allow-marked census entry: silent, and the tree is not degenerate.
            fx.write(
                FIX_CENSUS,
                "pub const GEOMETRY_FUNCTION_NAMES: &[&str] = &[\n    \
                 \"filler_op\", // pdoccover:allow — fixture census\n];\n",
            );
            fx.write(
                FIX_STDLIB_CHUNK,
                "\
## `offset_surface(surface, distance)`

| Call | Meaning |
|---|---|
| `offset_surface(s, d)` | offsets |

```reify
let x = offset_surface(s, 1mm)
```
",
            );

            let findings = fx.run(reify_audit::pdoccover::check);

            assert_eq!(
                findings.len(),
                1,
                "three mentions of one fabricated name in one chunk are one finding; \
                 got {}: {:?}",
                findings.len(),
                findings
            );
            assert!(
                findings[0].summary().contains(&format!("{FIX_STDLIB_CHUNK}:1")),
                "the finding must report the FIRST occurrence, so the reported line is \
                 stable as later mentions come and go; got {:?}",
                findings[0].summary()
            );
        }

        // ─────────────────────────────────────────────────────────────────────────────
        // geometry-on-the-core β (#12294): reify-builtins sources are evidence
        // ─────────────────────────────────────────────────────────────────────────────

        /// A chunk claiming `frobnicate_solid(..)`.
        const FROBNICATE_CHUNK: &str = "\
# Stdlib

- `extrude(profile, height)` — real.
- `frobnicate_solid(w)` — real only if a source evidences it.
";

        /// The fabrication verdict on `frobnicate_solid` when its only source evidence
        /// is a quoted literal in `evidence_path`.
        fn frobnicate_fabricated_with_evidence_in(evidence_path: &str) -> bool {
            let dir = tempfile::tempdir().expect("tempdir");
            let mut fx = RepoFixture::new(dir.path());
            fx.write(
                FIX_CENSUS,
                "pub const GEOMETRY_FUNCTION_NAMES: &[&str] = &[\n    \"extrude\",\n];\n",
            );
            fx.write(
                evidence_path,
                "pub fn evidence() -> &'static str {\n    \"frobnicate_solid\"\n}\n",
            );
            fx.write(FIX_STDLIB_CHUNK, FROBNICATE_CHUNK);

            let findings = fx.run(reify_audit::pdoccover::check);
            findings.iter().any(|f| {
                finding_category(f) == "fabricated-name" && finding_name(f) == "frobnicate_solid"
            })
        }

        /// The geometry names file, and any other reify-builtins source, evidences
        /// that a name exists.
        #[test]
        fn a_reify_builtins_source_is_existence_evidence() {
            for path in [FIX_GEOMETRY_CENSUS, "crates/reify-builtins/src/registry.rs"] {
                assert!(
                    !frobnicate_fabricated_with_evidence_in(path),
                    "a quoted name in {path} must evidence that the name exists"
                );
            }
        }

        /// reify-builtins' tests are not evidence: tests name things never built.
        #[test]
        fn a_reify_builtins_test_is_not_existence_evidence() {
            assert!(
                frobnicate_fabricated_with_evidence_in(
                    "crates/reify-builtins/tests/dag_invariant.rs"
                ),
                "a quoted name in a reify-builtins test must not evidence the name"
            );
        }
    }
}
