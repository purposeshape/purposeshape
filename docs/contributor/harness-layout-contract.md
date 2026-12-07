# Harness-layout contract (C1/C2)

This contract governs the top-level `tests/*.rs` integration tests of the 5 **consolidatable crates**, the crates listed by `harness_layout_consolidatable_crates` (the `_HL_CRATES` array in `tests/infra/harness-layout-lib.sh`). C1 says where a consolidated test-harness compile unit lives and how it declares its members; C2 is the anti-re-accretion kLOC-cap drift guard that keeps those units bounded and keeps new standalone binaries from creeping back. It comes from PRD [`docs/prds/merge-gate-compile-cost.md`](../prds/merge-gate-compile-cost.md) §3 W1 / §5 C1/C2 (introduced by #5265). Every within-crate consolidation leaf is verified against it, and the guard that enforces it runs on every merge request; [Where each rule is enforced](#where-each-rule-is-enforced) names each enforcer by symbol.

## C1 — layout

**NAMING.** A consolidated test-harness compile unit for subsystem `<subsystem>` in crate `<c>` lives at:

```text
crates/<c>/tests/harness_<subsystem>.rs
```

and each former standalone integration binary `crates/<c>/tests/<file>.rs` is MOVED under that harness's module directory:

```text
crates/<c>/tests/harness_<subsystem>/<file>.rs
```

declared from the harness root with a MANDATORY `#[path]` attribute — the form is always:

```rust
#[path = "harness_<subsystem>/<file>.rs"]
mod <file>;
```

**`#[path]` is the NORM here, not a fallback for awkward module idents.** `crates/<c>/tests/harness_<subsystem>.rs` IS an integration-test CRATE ROOT, and Rust resolves a bare `mod <file>;` in a crate root against the crate root's OWN directory — i.e. `tests/<file>.rs` or `tests/<file>/mod.rs`, never `tests/harness_<subsystem>/<file>.rs`. So without `#[path]` the declaration either fails to compile (no such file) or silently binds the WRONG file (a still-present top-level `tests/<file>.rs` mid-move). Because that second mode is SILENT, the rule is not left to prose: `harness_path_attr_violations` ENFORCES it over every `crates/*/tests/harness_<subsystem>.rs` root in the live tree, so the census is re-derived on every run rather than hand-counted and left to stale. (`scripts/check-harness-baseline-registration.sh` states the same rule.)

**THE ONE PRINCIPLED EXCEPTION** is a module that genuinely still lives as a `tests/` SIBLING because it was deliberately NOT moved — the shared `common` helper at `crates/<c>/tests/common/mod.rs`. There a bare `mod common;` is correct precisely BECAUSE crate-root-relative resolution lands on it (harness_cli, harness_fea_solver_e2e, harness_occt_measurement do this — harness_occt itself dropped its bare `mod common;` in the #7466 split, which moved the include to the new sibling along with its consumers; harness_langcore and harness_patterns spell the equivalent `#[path = "common/mod.rs"]`, and harness_cache does the same for `common/differential.rs`). The rule is therefore scoped: `#[path]` is mandatory for every former-standalone file moved under the harness directory, not for a retained `tests/` sibling. `harness_path_attr_violations` encodes exactly this scoping — a bare `mod <ident>;` is a violation UNLESS crate-root-relative resolution actually lands on a retained sibling (`tests/<ident>.rs` or `tests/<ident>/mod.rs`), which is the same condition that decides whether the declaration compiles.

**TEST IDS CHANGE BY DESIGN (invariant I3).** Declaring the moved file under its ORIGINAL stem is what gives the merged test a stable, predictable module path GOING FORWARD (post-consolidation selectors are `<file>::<test_name>`) — it does NOT preserve the pre-consolidation id. The files being consolidated declare their `#[test]` fns at file top level with no enclosing `mod`, so before consolidation the nextest test name has NO module prefix and the binary id is `<crate>::<file>`; after, the binary id becomes `<crate>::harness_<subsystem>` and the test name gains the `<file>::` prefix. Both halves of the id change (measured, task #5283: `reify-compiler::trait_bounds_tests both_bound_check_paths_combined` -> `reify-compiler::harness_traits trait_bounds_tests::both_bound_check_paths_combined` — space-separated, the form `cargo nextest list` actually prints; `binary$test` appears nowhere in this repo). Consolidation IS layout-only in that no `#[test]` fn is added or removed (invariant I3) — it is NOT test-id-preserving. A hand-written `binary(…)`/`test(=…)` selector naming a former id must be updated in the same diff; nothing in-repo does today (no script/nextest-override/heavy-filter selects a consolidatable stem) — `harness_stale_selector_violations` ENFORCES that rather than asserting it in prose (PRD §6 BT-2), and verify.sh's failed-only retry is unaffected — it derives `test(=…)` at run time from its own attempt-0 and refuses on tree_oid drift (`scripts/verify.sh` `retry_failed_only`).

**WITHIN-CRATE ONLY (invariant I2).** Consolidation never moves a test across a crate boundary; `harness_<subsystem>.rs` only ever absorbs `tests/*.rs` from its OWN crate. Cross-crate test motion is out of contract.

**THE 7 NAMED OVERRIDE BINARIES ARE NEVER CONSOLIDATED (invariant I1).** Seven standalone integration binaries stay standalone forever (separate compile units by deliberate design — distinct harness/`#[should_panic]`/single-focus semantics that a shared harness would break):

```text
determinism, analytical_validation, modal_benchmarks   (reify-solver-elastic)
buckling_smoke, fea_diagnostics_e2e                     (reify-eval-fea-tests)
tensegrity_t0a, representation_within_assertion         (reify-eval)
```

They are allow-listed by stem (`_HL_OVERRIDE_STEMS` in `tests/infra/harness-layout-lib.sh`, printed by `harness_layout_override_stems`) and are NEVER flagged as re-accretion. They are also not a place to park a capped harness's overflow, and their own growth is deliberately uncapped: both decisions are recorded in the clause beside `_HL_OVERRIDE_STEMS` (introduced by #6461 and #7004).

## C2 — anti-re-accretion

For each of the 5 consolidatable crates, the guard enumerates its top-level `tests/*.rs` and asserts:

### (a) kLOC CAP

Every `harness_<subsystem>.rs` compile unit — the ROOT file PLUS its own `harness_<subsystem>/` module directory PLUS the files it includes from OUTSIDE that directory (NOT the root file alone) — is <= the cap (`CAP_LINES`, measured as RAW `wc -l` line count summed over the whole unit — simplest and conservative, PRD §11; ~20 kLOC is the upper end of the §7 10-20 kLOC band). A harness that grows past the cap must be SPLIT into a second `harness_<subsystem2>.rs`, never allowed to balloon unbounded — and never accommodated by raising the cap, which would loosen the C2 ratchet to fit its first offender and contradict the ratified §3 W1/§7 band. Parking the overflow in one of the 7 override binaries instead is likewise refused — see the clause beside `_HL_OVERRIDE_STEMS` in `tests/infra/harness-layout-lib.sh` (introduced by #6461).

**SUBJECT: harness compile units ONLY.** Every OTHER top-level `tests/*.rs` in these 5 crates — the 7 override binaries and the grandfathered baseline standalones — is UNCAPPED BY DESIGN, not by omission: the cap is a consolidation-SIZING parameter, and neither is a consolidation product. Rationale and measured headroom: the clause beside `_HL_OVERRIDE_STEMS` in `tests/infra/harness-layout-lib.sh` (introduced by #7004).

**APPROACHING THE CAP IS ITSELF A SIGNAL.** A pure pass/fail cap only speaks on the commit that finally breaks it — by which point the author owes an unrelated split before their own change can land. So rule (a) also emits an ADVISORY `reason=approaching-cap` WARN once a unit passes `WARN_PCT`% of the cap (`WARN_PCT=90`, beside `CAP_LINES`), surfacing the squeeze in routine gate output while there is still headroom to act. Advisory means EXACTLY that: no exit-code change, no `violations=` increment. The live run prints every WARN line in an advisory block on every run and never gates on it. The remedy for a warning unit is the same as for an over-cap one: rule (a)'s SPLIT. A former WARN-set ratchet (`_KLOC_WARN_KNOWN`, which turned a unit ARRIVING above the warn line red) was deleted in #8700 under ruling §D-K8-2 (`plans/gap-fill-deliberation-reify-20261016.md`).

**EXTERNAL INCLUDES ARE IN SCOPE.** A root may `#[path]`- or bare-`mod`-include a file that escapes its module dir — in this tree the shared `tests/common/` helpers. rustc compiles a SEPARATE COPY of such a file into every including binary, so those lines are real per-unit compile cost and the cap governs them; charging the same helper to two units is two real compilations, not double-counting. Excluding them would leave this ratchet guarding a quantity it does not define, and would be directionally exploitable (move code into `tests/common/`, `#[path]`-include it, cap evaded). The measure is the transitive `mod`-graph closure; the resolution rules live with the measure, in the header of `harness_layout_unit_lines` (`tests/infra/harness-layout-lib.sh`).

### (b) NAMING / NO RE-ACCRETION

Every top-level `tests/*.rs` is EITHER a sanctioned `harness_<subsystem>.rs`, OR one of the 7 override binaries, OR grandfathered in the baseline manifest (see [the ratchet below](#the-grandfather-baseline-ratchet)). Any OTHER standalone binary is a re-accretion violation, so "no new standalone binary silently re-accretes". A new test in one of these 5 crates is consolidated into a `harness_<subsystem>/` compile unit per C1; grandfathering a new baseline row for it is SUPERSEDED (esc-5056-11) and refused. The exact remediation wording is `_hint` in `scripts/check-harness-baseline-registration.sh`.

### (c) STRUCTURED VERDICT

Every pass/fail is emitted as a machine-parseable token line (NOT a log-scrape) so a failing developer reads the exact offending crate/file/reason directly:

```text
HARNESS_KLOC_CAP FAIL crate=<c> file=<path> reason=exceeds-cap lines=<n> cap=<n> root_lines=<n> module_lines=<n> module_files=<n> external_lines=<n> external_files=<n>
HARNESS_KLOC_CAP FAIL crate=<c> file=<path> reason=unsanctioned-standalone
HARNESS_KLOC_CAP PASS crate=<c>
HARNESS_KLOC_CAP SUMMARY crates=<n> violations=<n> warnings=<n>
HARNESS_KLOC_CAP FAIL crate=<c> file=<path> reason=undeclared-member member=<harness_sub/file.rs>
HARNESS_KLOC_CAP PASS crate=<c> scan=undeclared-members roots=<n> members=<n>
HARNESS_KLOC_CAP WARN crate=<c> file=<path> reason=approaching-cap lines=<n> cap=<n> warn_at=<n> pct=<n> root_lines=<n> module_lines=<n> module_files=<n> external_lines=<n> external_files=<n>
```

(The undeclared-member pair is rule (d)'s and the WARN line is the advisory tier's; all three are APPENDED here rather than inserted among the first four, so existing unanchored consumers keep matching — the same append-don't-insert discipline this rule list already states for the external breakdown fields, below. `warnings=` is likewise APPENDED to SUMMARY after `violations=`, for the same reason.)

A WARN is ADVISORY: it never changes the exit code and is never counted in `violations=`. It carries the SAME five breakdown fields, in the same order, as `reason=exceeds-cap`, so the three-remedy reading below applies to it identically — the point being to act on the split while there is still headroom, not after the gate is already red.

On exceeds-cap, `lines=` is the WHOLE-UNIT total, and the four breakdown fields decompose it as

```text
lines = root_lines + module_lines + external_lines
```

so an operator reading an ARCHIVED merge-verify log can tell the three remedies apart without re-deriving anything by hand:

- `module_lines` dominates -> SPLIT the module dir into a second `harness_<subsystem2>.rs` (`module_files` says across how many files);
- `root_lines` dominates -> trim the root;
- `external_lines` dominates -> the unit is over ONLY because of a shared out-of-module-dir include (a `tests/common/` helper), so move the including submodules — and the include with them — into their own harness.

The two external fields are APPENDED after `module_files=`, never inserted before `lines=`, so existing unanchored consumers of this grammar keep matching.

### (d) NO UNDECLARED MEMBER

Rule (c)'s converse direction, not a fourth independent axis. A `.rs` file physically present under a harness root's own `crates/<c>/tests/harness_<subsystem>/` module directory, with no `mod` declaration reachable anywhere in the root's transitive mod-graph, is never compiled by rustc: its `#[test]` fns vanish silently — no compile error, no link error, no test-count signal — and the tree stays green with strictly LESS coverage than a reader of the source tree would assume. `harness_path_attr_violations` walks declaration -> file (does every bare `mod` resolve correctly); rule (d) walks the CONVERSE direction, file -> declaration (does every file under the module dir have a reachable declaration at all). Neither direction subsumes the other: the `#[path]` mandate's own principled exception — a bare `mod x;` that correctly resolves to a retained `tests/` sibling — is EXACTLY where a module-dir file of the same stem (`tests/harness_<subsystem>/x.rs`, left behind mid-move) goes silently dead, because rustc's crate-root-relative resolution binds the sibling and never looks at the module-dir file at all. This mechanizes a hazard already named in a commit message — 46a65f5181: "an unregistered file is never compiled, so its tests would be silently absent... a vacuous pass" — but never before enforced by a guard.

**REMEDY** for a genuine FAIL here, so a developer who hits one is not left choosing between "delete the file" and reverse-engineering the parser: either (i) DELETE the orphaned file, if it should never have been compiled (a stale leftover from a move); or (ii) DECLARE it —

```rust
#[cfg(any())]
#[path = "harness_<subsystem>/<file>.rs"]
mod <file>;
```

— which this rule accepts as declared regardless of cfg state, since the shared parser (`_harness_layout_mod_decls`) does not evaluate `#[cfg(...)]` at all (the guard's must-not-fire fixture for a `#[cfg(target_os = "linux")]`-gated member pins exactly this). Use (ii) for a file that must stay in the module dir but is deliberately never compiled (e.g. a colocated fixture meant to be read via `include_str!`, not `mod`-ed in) — a permanently-false `cfg(any())` is deliberate over some other silent exclusion: it keeps the file's existence at least VISIBLE to a reader of the root, rather than structurally invisible to both this rule and rustc.

**LANDING PRECONDITION.** Like the `#[path]` mandate, the BT-2 selector check and the baseline orphan/shape checks, rule (d) is a WHOLE-TREE LIVE scan, not diff-scoped — unlike `scripts/check-harness-baseline-registration.sh`'s rule (b) analogue, which is diff-scoped precisely because a whole-tree live scan re-fires on every innocent downstream rebaser once such drift is on main (the 5260/5266/5288 thrash `scripts/verify.sh`'s own 5300-gate comment records). That tradeoff is only sound because the precondition was actually MEASURED, not assumed: on 4a9f2d6d4c the live tree held 31 harness roots and 585 module-dir member files across the 5 consolidatable crates, with 0 undeclared and every module dir flat (no nested subdirs). Re-measured on task #6121: 32 roots and 589 member files, still 0 undeclared and still flat. Both figures are historical anchors for the commit named beside them, not running totals — the roots figure grows as consolidation leaves land. Of that drift #6121 itself contributed exactly +1 root and +0 member files: splitting `stress_*` out of harness_fea_solver_e2e into harness_stress_scenarios MOVED seven files between two module dirs, adding and removing none, so the member count is invariant under a split. The +4 members came from other work landed since 4a9f2d6d4c. Should such drift ever land on main regardless, this whole-tree scan will re-fire on every innocent rebaser until it is fixed — the remedy there is to fix the drift, not to loosen this rule.

## The grandfather-baseline ratchet

When the baseline was generated (df2911dff4, task #5265, 2026-07-19) the pre-consolidation tree held 869 un-consolidated standalone `tests/*.rs` across these 5 crates — none were harnesses yet, only 2 were overrides — so a literal rule (b) would have been RED. These figures are historical anchors for that commit, not running totals. The reconciliation is a checked-in GRANDFATHER BASELINE: `tests/infra/harness-layout-baseline.manifest` snapshotted every then-sanctioned standalone file (867 rows), and rule (b) treats a baseline-listed file as sanctioned. With that baseline in place the guard is GREEN: every top-level `tests/*.rs` is a harness root, an override or a baseline row, and a stray un-grandfathered file is flagged immediately.

The baseline is a RATCHET, not a permanent allow-list: each consolidation leaf REMOVES its now-consolidated files from the baseline IN THE SAME DIFF that consolidates them (mirroring the mandatory same-diff `run-all-classification.manifest` row rule; esc-4914-162), so the baseline shrinks leaf-by-leaf and the guard stays green at every intermediate step. Baseline shrinking toward empty == consolidation progress. The diff-scoped `scripts/check-harness-baseline-registration.sh` applies the same membership semantics to a branch's own diff.

## Where each rule is enforced

Every enforcer below lives in `tests/infra/test_harness_kloc_cap.sh` unless another file is named. The Section is a secondary locator only; the symbol is the stable name.

| Rule | Enforcer | Section |
|---|---|---|
| (a) kLOC cap, (b) no re-accretion, (c) structured verdict | `harness_layout_violations`, driven by `run_harness_layout_scan` | 1-5c |
| (a) advisory WARN printing (never gating) | `harness_advisory_warn_lines` | 4b, 5 |
| C1 `#[path]` mandate and its principled exception | `harness_path_attr_violations` | 6 |
| I3 / PRD §6 BT-2: no stale selector names a former id | `harness_stale_selector_violations` | 7 |
| Grandfather baseline: no orphan rows / well-formed rows | `harness_layout_orphan_rows` / `harness_layout_malformed_rows` | 8 / 9 |
| (d) no undeclared member | `harness_undeclared_member_violations` | 10 |
| The unit measure (re-measure a unit with this) | `harness_layout_unit_lines` in `tests/infra/harness-layout-lib.sh` | — |
| The consolidatable-crate set and the I1 override set | `harness_layout_consolidatable_crates` / `harness_layout_override_stems` (`_HL_CRATES` / `_HL_OVERRIDE_STEMS`) in `tests/infra/harness-layout-lib.sh` | — |

The cargo-native harness-layout stream ([`docs/prds/v0_6/cargo-native-harness-layout.md`](../prds/v0_6/cargo-native-harness-layout.md)) retargets this table as it replaces these enforcers.
