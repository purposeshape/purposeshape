//! Ring-1 language-spec conformance suite for `docs/reify-language-spec.md`
//! (PRD `docs/prds/v0_6/spec-conformance-suite.md`, D1/D2).
//!
//! The harness reads the fixture corpus (`fixtures/<section>/<name>.ri`),
//! resolves each fixture's `//@` directives and `//~` annotations, runs it
//! through whatever runner this tree registers, and judges the observation
//! against the divergence baseline (`divergence-baseline.txt`). The generated
//! `manifest.json` indexes the corpus; `results.json` (under the cargo target
//! directory, never committed) carries one verdict per (fixture, anchor).
//!
//! **The fixture tree's charter is `fixtures/README.md`** — what may live there,
//! why must-reject fixtures are chartered residents, the fixture format in
//! short, and the sentinel that keeps its corpus-guard exclusion arm
//! non-vacuous. This header carries the module map and the two obligations that
//! must travel with the *code*.
//!
//! Not to be confused with two false friends already in the tree:
//!   * `reify-compiler/src/conformance/` — struct-ctor / GD&T field conformance.
//!   * `reify-kernel-conformance` — the kernel-pair producer×consumer matrix.
//!
//! # Modules
//!
//! Layered downward: outside its unit tests, no module imports one listed
//! after it.
//!
//! * `closed_enum!` (defined here, above the module list, so its textual
//!   scope reaches every module) — the closed wire sets: one literal per
//!   variant feeds `as_str`, `parse` and serde, so a spelling has one home.
//! * [`error`] — the harness error vocabulary.
//! * [`syntax`] — the fixture line grammar (`//@` directives, `//~`
//!   annotations and their placement).
//! * [`anchors`] — live and tombstoned spec anchors, and the one anchor-line
//!   recognizer.
//! * [`coverage`] — the spec outline (each anchor's section), the coverage
//!   waivers, and which anchored paragraphs the corpus cites.
//! * [`fixture`] — typed fixtures; the ONE home of the directive vocabulary.
//! * [`layout`] — where the suite's files live, and the corpus walk.
//! * [`observe`] — the runner seam. The bins register no runner; the fast-tier
//!   `check` runner over reify-test-support's check-faithful rung, and the
//!   fast-tier `eval` value runner over its expression-value helper, live in
//!   the test targets' shared `tests/support/mod.rs`, since only they may
//!   depend on that dev-only crate.
//! * [`verdict`] — the judge and mismatch fingerprints.
//! * [`baseline`] — the divergence-baseline row grammar and marker.
//! * [`run`] / [`results`] — the runner, and the run artifacts `results.json`
//!   and `coverage.json`.
//! * [`parity`] — the library-vs-binary parity gate: (severity, code, phase,
//!   span) multisets compared into the same verdict algebra and baseline.
//! * [`manifest`] — derive, write and drift-check `manifest.json`.
//! * [`generated`] — the finite §9.2 tables as definitions, rendered one
//!   `fixtures/9.2/gen_<case>.ri` per case, with their write and drift check.
//! * [`seeding`] — lane (d)'s seed set, from the baseline's git history.
//! * [`gate`] — lanes (a), (b), (d) and structural over one corpus run.
//! * `test_support` (`cfg(test)` only) — builders the unit tests share, so no
//!   test module imports another's.
//!
//! Three bins are thin over the library, so generation and checking share one
//! derivation: `spec-conformance-manifest-gen`, `divergence-baseline-gen` and
//! `spec-conformance-fixture-gen`.
//!
//! # Obligation 1: the OCCT crate set is a hand-synced pair
//!
//! The crate's dependencies are `reify-core`, `reify-git-env`, `serde`,
//! `serde_json` and `workspace-feature-union` (dev: `tempfile`, `reify-ir`,
//! and `reify-test-support` with its `check-faithful` and `expr-value`
//! features only — the fast-tier runners' compile rung and reify-expr's
//! evaluator), so
//! `cargo tree -p reify-spec-conformance -e normal,dev` still reaches no
//! `reify-kernel-occt` and the crate is NOT occt-touching. The moment it takes a
//! dependency on `reify-cli`, `reify-eval`, `reify-config`, or
//! `reify-test-support`-via-eval (its `eval-helpers` feature), it becomes
//! occt-touching and BOTH
//! `scripts/occt-touching-crates.txt` AND the `package(...)` filter literal in
//! `.config/nextest.toml`'s occt-group override must be updated in that same
//! diff — `tests/infra/test_occt_gated_scope.sh` Test 3 asserts the declared
//! set EQUALS the cargo-metadata-derived set in BOTH directions, so updating
//! one file only is a merge-gate failure.
//!
//! # Obligation 2: `fixtures/_*/` is not a spec section — the walk skips it
//!
//! A leading underscore on a directory directly under `fixtures/` marks it as
//! **not a spec section**. Today there is exactly one, `fixtures/_placement-probe/`,
//! whose resident is deliberately unparseable and carries no directive
//! annotations.
//!
//! The corpus walk in [`layout`] implements this: [`layout::is_non_section_dir`]
//! is the rule's one home, and the manifest generator and the directive harness
//! both read the corpus through that walk, so neither ingests a `fixtures/_*/`
//! resident. The rule is a naming convention, not a marker file, precisely so it
//! costs a future wave nothing to add another non-section resident.

/// A closed, fieldless wire enum: `ALL`, `as_str`, `parse` and serde, all fed
/// by the one spelling literal per variant. There is no catch-all variant, so
/// an unknown spelling is a parse or deserialize error.
macro_rules! closed_enum {
    ($(#[$meta:meta])* $name:ident { $($variant:ident => $text:literal),+ $(,)? }) => {
        $(#[$meta])*
        #[derive(
            Debug,
            Clone,
            Copy,
            PartialEq,
            Eq,
            Hash,
            PartialOrd,
            Ord,
            serde::Serialize,
            serde::Deserialize,
        )]
        pub enum $name {
            $(
                #[serde(rename = $text)]
                $variant
            ),+
        }

        impl $name {
            /// Every value, in declaration order.
            pub const ALL: &'static [$name] = &[$($name::$variant),+];

            /// The one spelling used in fixtures, the manifest and results.
            pub fn as_str(self) -> &'static str {
                match self {
                    $($name::$variant => $text),+
                }
            }

            /// Parse the one spelling.
            pub fn parse(s: &str) -> Option<$name> {
                $name::ALL.iter().copied().find(|v| v.as_str() == s)
            }
        }
    };
}

pub mod anchors;
pub mod baseline;
pub mod coverage;
pub mod error;
pub mod fixture;
pub mod gate;
pub mod generated;
pub mod layout;
pub mod manifest;
pub mod observe;
pub mod parity;
pub mod results;
pub mod run;
pub mod seeding;
pub mod syntax;
#[cfg(test)]
mod test_support;
pub mod verdict;
