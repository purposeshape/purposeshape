//! PDOCCOVER — bidirectional registry↔chunk name-drift detector.
//!
//! ## Purpose
//!
//! The MCP language-reference chunks (`crates/reify-mcp/src/tools/chunks/*.md`)
//! are the surface a design-authoring agent reads before writing `.ri` source.
//! They drift from the compiler in BOTH directions, and both directions cost
//! design-author time:
//!
//! - **Omission** — a builtin the compiler recognises is documented nowhere,
//!   so the agent never learns it exists.
//! - **Fabrication** — a chunk documents a call that the compiler does *not*
//!   recognise, so the agent writes source that cannot compile.
//!
//! PDOCCOVER detects both from ONE pass. The two directions share the chunk
//! read: a single read of the chunk corpus feeds both the documented-name
//! index (omission) and the call-shaped-mention list (fabrication).
//!
//! Reference: `docs/prds/v0_6/doc-chunk-truth-enforcement.md` §(b) / leaf γ.
//!
//! ## Layout
//!
//! This file is the detector's entry: the corpus scope (which tracked paths
//! are read), both lanes, finding emission and the ledger settlement. The pure
//! `&str` scanners live in two child modules, layered strictly downward
//! (entry → [`oracle`] → [`registry`]); neither child names anything defined
//! here:
//!
//! - [`registry`] — the census source's `*_NAMES` registry grammar, its
//!   completeness cross-check, and the `pdoccover:allow` marker grammar that
//!   registry entry lines and chunk lines share.
//! - [`oracle`] — the omission lane's documented-name index, the fabrication
//!   lane's existence oracle and its call-shaped mention scanner, with the
//!   rationale for the oracle's asymmetry and the mention side's filters.
//!
//! ## Direction 1 — omission
//!
//! Census: the `*_NAMES` string-slice registries declared in PRODUCTION scope
//! in the files of [`REGISTRY_CENSUS_PATHS`]: [`REGISTRY_CENSUS_PATH`],
//! `crates/reify-compiler/src/builtin_families.rs` (the PRD-pinned corpus,
//! which moved there from `units.rs` with the builtin catalogue), and
//! [`GEOMETRY_NAMES_CENSUS_PATH`], `crates/reify-builtins/src/geometry_names.rs`
//! (the geometry builtins' names, which moved there so the evaluator can read
//! them). Registries
//! inside a `#[cfg(test)]` module are test fixtures and are excluded — see
//! [`extract_registries`]. Each name is compliant iff exactly one of:
//!
//! 1. **documented** — word-boundary match in ≥1 `chunks/*.md`;
//! 2. **allowed** — its registry entry line carries
//!    `// pdoccover:allow — <reason>` (reason mandatory);
//! 3. **ledgered** — a bare-name row in the ratchet ledger (see "The
//!    ratchet ledger").
//!
//! Anything else is an offender.
//!
//! ## Direction 2 — fabrication
//!
//! Reverse census: every **call-shaped** name mentioned in a chunk (an
//! identifier immediately followed by `(`) must exist somewhere in the
//! compiler/stdlib sources. Names that do not are fabrications, unless the
//! line is allow-marked or the ledger carries a `<chunk path>:<name>` row.
//!
//! Why the existence oracle is deliberately broader than the census, the five
//! syntactic filters on the mention side, and what those filters leave behind
//! are documented with the scanners themselves, in the [`oracle`] module
//! header.
//!
//! ## Finding categories
//!
//! All ride at [`Severity::High`] under the single [`Pattern::PDocCover`](crate::Pattern::PDocCover)
//! variant, carried as a stable summary prefix (the kind's
//! [`Kind::token`](crate::kind::Kind::token)):
//!
//! | Prefix | Meaning |
//! |---|---|
//! | `undocumented-name:` | registry name with no chunk mention, no allow, no ledger row |
//! | `fabricated-name:` | chunk documents a call-shaped name that exists nowhere in source, no ledger row |
//! | `stale-baseline-entry:` | ledger row that settles no live debt — ratchet honesty |
//! | `stale-allow-entry:` | allow-marked name that IS documented — ratchet honesty |
//! | `allow-missing-reason:` | `pdoccover:allow` with no reason body — confers NO exemption |
//! | `census-empty:` / `no-chunks:` | a [`DegenerateInputs`] tree — the ONLY finding, never a vacuous clean |
//!
//! ## Escape hatch
//!
//! `// pdoccover:allow — <reason>` on the registry entry line (census side)
//! or on the mentioning line (chunk side). The **prefixed** token is the only
//! form consumed; the bare `doccover:allow` of earlier PRD drafts was renamed
//! 2026-07-25 for uniformity with `ptodo:allow` / `ds-sentinel:allow` and is
//! deliberately NOT honoured. The reason body is mandatory: a reasonless
//! marker emits `allow-missing-reason:` and confers no exemption, so the
//! escape hatch can never become un-reviewable (PRD design decision 7).
//! One malformed marker costs exactly one finding, and it subsumes the
//! `fabricated-name:` verdict for every name its line mentions — both are
//! deliberate, and [`fabrication_findings`] is canonical for why.
//!
//! ## Scope
//!
//! Working-tree reads only — the handed listing + `std::fs`, never jcodemunch, and
//! deliberately no `reify-compiler` dependency (the audit crate stays a pure
//! text scanner, PRD §(b)). No regex crate: the audit crate has none and must
//! not gain one.
//!
//! ## CLI posture — opt-in, like PDIAG
//!
//! The DETECTORS row in `cli/detectors.rs` keeps PDOCCOVER out of the
//! pattern-less default sweep. Its findings are High and the exit code is
//! the High-severity count, so a ledger drifting against an unrelated edit
//! would move every bare `reify-audit` exit code. The hard gate is
//! `tests/infra/test_reify_audit_pdoccover.sh`, which selects the pattern
//! explicitly and runs it against the committed ledger.
//!
//! ## The ratchet ledger
//!
//! Both lanes are baseline-BLIND: each returns its non-debt findings plus its
//! debt keyed by [`BaselineRow`], and [`check`] settles that debt against the
//! committed `crates/reify-audit/pdoccover-baseline.txt`. A bare `<name>` row
//! absorbs an `undocumented-name:`; a `<chunk path>:<name>` row absorbs that
//! chunk's `fabricated-name:` for the name. A row is stale iff removing it
//! changes no other finding, and every stale row is a `stale-baseline-entry:`.
//! [`baseline_ledger`] is the one derivation behind both [`check`] and the
//! `pdoccover-baseline-gen` bin, so a regenerated ledger cannot disagree with
//! the ratchet that checks it. Row grammar and set algebra:
//! [`crate::pdoccover_baseline`].
//!
//! ## Both scanners are deliberately format-agnostic
//!
//! Neither scanner models the syntax it reads. [`chunk_call_mentions`] runs a
//! byte walk over each line looking for `ident(` — it knows nothing of
//! headings, fence tags, indented fences, table pipes, bold-prefixed lists,
//! nested backticks or trailing whitespace, and therefore cannot be broken by
//! any of them. [`extract_registries`] is line-level for the same reason.
//!
//! This still holds with all FIVE mention-side filters in force (see "Known
//! imprecision" in the [`oracle`] module header) — a reader arriving at five
//! filters will reasonably ask. Every one is either a fixed-length byte test
//! at the mention site itself (the `.`/`@` left delimiter, the `(...)`
//! elision) or a whole-`content` set built from the SAME line-level
//! `oracle::ri_declared_name` grammar
//! the oracle already uses (the file-scoped declaration filter), or a static
//! set membership test ([`reify_syntax::KEYWORDS`]). None inspects a heading, a fence
//! tag, a table pipe or any other markdown structure, so a chunk reformat
//! still cannot break extraction — only a change to the `.ri` grammar these
//! filters key on could.
//!
//! This is a correctness property, not a shortcut. Both lanes are **silent on
//! failure**: a blind chunk scanner makes the fabrication lane report clean
//! (nothing is mentioned, so nothing can be fabricated), and a blind registry
//! scanner makes the omission lane report clean (an empty census is fully
//! covered). A markdown-aware or macro-aware parser would go dark the first
//! time someone reflowed a table or wrapped a registry in a macro, and would
//! announce it as GREEN. So the scanners are built to have as little to break
//! as possible, and two floor guards in this module's in-file tests pin what
//! remains:
//!
//! | Guard | Defends |
//! |---|---|
//! | `registry_extraction_floor_guard_against_real_census_source` | the real census source still yields every PRD-named registry, non-empty, above a distinct-name floor |
//! | `chunk_call_mention_floor_guard_against_real_chunks` | the real chunk corpus still yields a call-shaped census above a floor, spanning several files, containing structural anchors |
//!
//! Both freeze floors, never exact counts, so ordinary source edits never flip
//! them — only an extraction regression does. When one fails, fix the scanner;
//! relaxing the floor restores the exact silent-false-clean failure the guard
//! exists to prevent.

mod oracle;
mod registry;

use crate::pdoccover_baseline::{BASELINE_PATH, BaselineRow, REGENERATE_COMMAND, parse_baseline};
use crate::ratchet_ledger::{Ledger, committed_rows};
use crate::scan_util::is_identifier_shaped;
use oracle::{call_shape_sites, chunk_call_mentions, documented_names, known_name_index};
use registry::{
    ALLOW_TOKEN, Registry, allow_marker_present, allow_marker_reason, extract_registries,
};
use crate::kind::{Kind, PdocCoverKind};
use crate::{AuditContext, Finding, Severity, TrackedFiles};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

// -----------------------------------------------------------------------
// Paths
// -----------------------------------------------------------------------

/// The omission-census registry source (PRD-pinned): the compiler's builtin
/// catalogue.
///
/// `pub` with its literal on one line because the verify pipeline's
/// PDOCCOVER-DRIFT probes (`tests/infra/test_verify_scope_branch.sh`,
/// `tests/infra/reify_audit_inputs.py`) scrape `pub const` from this source.
pub const REGISTRY_CENSUS_PATH: &str = "crates/reify-compiler/src/builtin_families.rs";

/// The omission census's second registry source: the geometry builtins' names,
/// which reify-builtins holds so that both the compiler and the evaluator can
/// read them (`docs/prds/geometry-on-the-core.md` 5.1).
pub const GEOMETRY_NAMES_CENSUS_PATH: &str = "crates/reify-builtins/src/geometry_names.rs";

/// Every omission-census registry source, [`REGISTRY_CENSUS_PATH`] first.
pub const REGISTRY_CENSUS_PATHS: [&str; 2] = [REGISTRY_CENSUS_PATH, GEOMETRY_NAMES_CENSUS_PATH];

/// The documentation chunk corpus directory prefix. `pub` for the same
/// PDOCCOVER-DRIFT scrape as [`REGISTRY_CENSUS_PATH`].
pub const CHUNKS_PREFIX: &str = "crates/reify-mcp/src/tools/chunks/";

/// `true` when `path` may carry evidence that a builtin name exists.
///
/// Four roots, and the exclusions matter as much as the inclusions:
/// - the chunks themselves are excluded, or every fabrication would vouch for
///   itself and the lane would report clean by construction;
/// - `tests/` and fixtures are excluded because they routinely name things
///   that were proposed and never implemented — the exact class the lane
///   exists to catch;
/// - docs are excluded for the same reason as chunks.
fn in_oracle_scope(path: &str) -> bool {
    (path.starts_with("crates/reify-compiler/src/") && path.ends_with(".rs"))
        || (path.starts_with("crates/reify-compiler/stdlib/") && path.ends_with(".ri"))
        || (path.starts_with("crates/reify-stdlib/src/") && path.ends_with(".rs"))
        || (path.starts_with("crates/reify-builtins/src/") && path.ends_with(".rs"))
}

// -----------------------------------------------------------------------
// Working-tree inputs
// -----------------------------------------------------------------------

/// One distinct census name, merged across every registry that declares it.
///
/// A name may legitimately appear in more than one registry (a query helper
/// that is also a topology selector, say). The census is keyed by NAME, not by
/// declaration site, so such a name yields at most one finding: reporting the
/// same undocumented name twice would make the ratchet count depend on an
/// internal census-source factoring detail.
#[derive(Debug, Clone)]
struct CensusName {
    name: String,
    /// The census file of the first registry that declares it — the file its
    /// finding names.
    path: &'static str,
    /// First registry that declares it — provenance for the finding text.
    const_name: String,
    /// 1-based line of that first declaration.
    line: usize,
    /// Reason body from the first declaring line that carries a well-formed
    /// `pdoccover:allow — <reason>`.
    allow: Option<String>,
    /// `true` when ANY declaring line carries a reasonless marker.
    allow_missing_reason: bool,
}

/// Distinct census names in name-sorted order.
///
/// Sorting here (rather than at emission) is what makes the finding list
/// deterministic irrespective of declaration order inside the census source.
///
/// ## Non-identifier tokens never enter the census
///
/// An entry that is not [`is_identifier_shaped`] cannot be a documentable
/// builtin call name, and admitting one would be harmful twice over. It would
/// enter the ratchet as an `undocumented-name:` that no chunk edit could
/// legitimately satisfy — the same "no correct resolution" defect the
/// `#[cfg(test)]` exclusion exists to prevent — and, being possibly non-ASCII
/// (`"µm"`, `"°C"` are entirely plausible tokens in a *units* file), it would
/// then be matched against ~8MB of chunk prose by [`contains_word`](crate::scan_util::contains_word), whose
/// boundary alphabet is ASCII and which can therefore never report such a token
/// documented anyway.
///
/// This is the census's own admission test, deliberately distinct from the
/// oracle-side one in [`known_name_index`]: both use [`is_identifier_shaped`],
/// but for opposite reasons — there to keep prose from vouching for a
/// fabrication, here to keep an unsatisfiable entry out of the ratchet.
fn census_names(registries: &[(&'static str, Registry)]) -> Vec<CensusName> {
    let mut by_name: std::collections::BTreeMap<String, CensusName> =
        std::collections::BTreeMap::new();
    for (path, reg) in registries {
        for entry in &reg.entries {
            if !is_identifier_shaped(&entry.name) {
                continue;
            }
            match by_name.get_mut(&entry.name) {
                Some(existing) => {
                    // Merge: the first well-formed reason wins; a reasonless
                    // marker anywhere is still worth reporting.
                    if existing.allow.is_none() {
                        existing.allow.clone_from(&entry.allow);
                    }
                    existing.allow_missing_reason |= entry.allow_missing_reason;
                }
                None => {
                    by_name.insert(
                        entry.name.clone(),
                        CensusName {
                            name: entry.name.clone(),
                            path,
                            const_name: reg.const_name.clone(),
                            line: entry.line,
                            allow: entry.allow.clone(),
                            allow_missing_reason: entry.allow_missing_reason,
                        },
                    );
                }
            }
        }
    }
    by_name.into_values().collect()
}

/// Everything both lanes read from the working tree, gathered in ONE pass.
///
/// The chunk corpus is read exactly once and shared: the omission lane matches
/// census names against it, and the fabrication lane extracts call-shaped
/// mentions from the same strings.
struct Inputs {
    /// Sorted tracked-path list, retained for the fabrication lane's oracle
    /// read.
    tracked: Vec<String>,
    /// `*_NAMES` registries from the files of [`REGISTRY_CENSUS_PATHS`]
    /// ([`REGISTRY_CENSUS_PATH`] and [`GEOMETRY_NAMES_CENSUS_PATH`]), each
    /// beside the file it is declared in; empty when neither is tracked and
    /// readable — [`DegenerateInputs::EmptyCensus`], one finding rather than
    /// nothing or everything.
    registries: Vec<(&'static str, Registry)>,
    /// Pre-read `(path, content)` for every tracked `chunks/*.md`, path-sorted.
    chunk_sources: Vec<(String, String)>,
}

/// `true` when `path` is a documentation chunk in the MCP corpus.
fn is_chunk_path(path: &str) -> bool {
    path.starts_with(CHUNKS_PREFIX) && path.ends_with(".md")
}

/// Gather the inputs BOTH lanes need — deliberately not the oracle sources.
///
/// Path membership comes from the `tracked` listing the caller hands in —
/// content from `std::fs`, mirroring `pdssentinel::check`. Only tracked files
/// participate, so a stray untracked `builtin_families.rs.orig` or a scratch chunk never
/// perturbs the census.
///
/// The committed ledger is deliberately NOT an input: both lanes are blind to
/// it, and only [`audit`] reads it, via [`committed_rows`].
fn load_inputs(ctx: &AuditContext<'_>, tracked: &TrackedFiles) -> Inputs {
    let mut tracked: Vec<String> = tracked.paths().to_vec();
    tracked.sort();

    let registries: Vec<(&'static str, Registry)> = REGISTRY_CENSUS_PATHS
        .into_iter()
        .filter(|census| tracked.iter().any(|p| p == census))
        .filter_map(|census| ctx.read_relative(census).map(|src| (census, src)))
        .flat_map(|(census, src)| {
            extract_registries(&src)
                .into_iter()
                .map(move |reg| (census, reg))
        })
        .collect();

    let chunk_sources: Vec<(String, String)> = tracked
        .iter()
        .filter(|p| is_chunk_path(p))
        .filter_map(|p| ctx.read_relative(p).map(|c| (p.clone(), c)))
        .collect();

    Inputs {
        tracked,
        registries,
        chunk_sources,
    }
}

/// Read the fabrication lane's existence-oracle corpus.
///
/// Split out from [`load_inputs`] because it is by far the most expensive read
/// PDOCCOVER does — every tracked `.rs` under `crates/reify-compiler/src/`,
/// `crates/reify-stdlib/src/` and `crates/reify-builtins/src/` plus the bundled
/// `.ri` stdlib, ~8MB on the real tree — and the omission lane never touches it.
///
/// Reuses `inputs.tracked`, so the split costs no second walk of the listing's
/// membership.
fn load_oracle_sources(ctx: &AuditContext<'_>, inputs: &Inputs) -> Vec<(String, String)> {
    inputs
        .tracked
        .iter()
        .filter(|p| in_oracle_scope(p))
        .filter_map(|p| ctx.read_relative(p).map(|c| (p.clone(), c)))
        .collect()
}

// -----------------------------------------------------------------------
// Finding emission
// -----------------------------------------------------------------------

/// A finding plus its `(kind token, name, path)` sort key.
///
/// The key is carried alongside rather than re-parsed out of the summary so
/// the ordering contract cannot silently drift if a summary is ever reworded.
/// `path` is part of the key because one name can earn the same category from
/// both lanes — an `allow-missing-reason` in the census source and another in a chunk
/// are two distinct defects in two distinct files.
struct Keyed {
    kind: PdocCoverKind,
    name: String,
    path: String,
    finding: Finding,
}

/// Build one PDOCCOVER finding. `detail` is appended after `<kind token>: <name>`.
fn keyed(kind: PdocCoverKind, name: &str, path: &str, detail: String) -> Keyed {
    Keyed {
        kind,
        name: name.to_string(),
        path: path.to_string(),
        finding: Finding::at_path(
            Kind::PDocCover(kind),
            Severity::High,
            path,
            format!("{name} {detail}"),
        ),
    }
}

/// One lane's output, split by what the ledger can absorb: `debt` maps each
/// ledger row to the finding it would absorb — exactly what [`check`] reports
/// against an EMPTY baseline — and `findings` holds everything else.
#[derive(Default)]
struct LaneResults {
    findings: Vec<Keyed>,
    debt: BTreeMap<BaselineRow, Keyed>,
}

/// What one census name resolves to. Exactly one variant per name, by
/// construction: an enum rather than independent booleans is what enforces
/// the "at most one finding per name" rule below at the type level.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Disposition {
    /// Documented, with no allow marker left pointing at it — the goal state.
    Clean,
    /// Undocumented, but a well-formed allow marker accounts for it. Not debt.
    Allowed,
    /// `pdoccover:allow` with no reason body. Confers no exemption, and is a
    /// defect on its own terms — deliberately not debt, since ledgering it
    /// would freeze a malformed marker instead of prompting the one edit that
    /// fixes it.
    AllowMissingReason,
    /// Documented, yet still allow-marked. Carries the now-obsolete reason so
    /// the finding can quote it back.
    StaleAllow(String),
    /// Undocumented with no allow marker — omission debt.
    Undocumented,
}

/// Resolve every census name to exactly one [`Disposition`] — the single
/// source of truth for the omission lane. Baseline-blind: the ledger settles
/// [`Disposition::Undocumented`] debt afterwards, in [`check`].
///
/// ## Precedence — at most ONE disposition per census name
///
/// A name that trips several conditions is reported once, under the category
/// naming the edit that resolves it. Emitting two findings for one defect
/// would inflate the ratchet count and make the same fix look like partial
/// progress:
///
/// 1. **Reasonless marker** → `allow-missing-reason:`, and the marker confers
///    no exemption. Checked FIRST because a malformed marker is a defect
///    whatever the name's documentation status, and because this finding
///    subsumes the `undocumented-name:` the name would otherwise earn — the
///    one edit that adds a reason resolves both readings.
/// 2. **Documented** → not an omission, but a surviving allow marker is dead
///    weight: `stale-allow-entry:`. A baseline row for the name is equally
///    dead, and the ledger reports it in the same run.
/// 3. **Undocumented** → a well-formed allow marker exempts it; otherwise it
///    is debt.
fn omission_dispositions(inputs: &Inputs) -> Vec<(CensusName, Disposition)> {
    let census = census_names(&inputs.registries);
    let names: Vec<String> = census.iter().map(|c| c.name.clone()).collect();
    let documented = documented_names(&names, &inputs.chunk_sources);

    census
        .into_iter()
        .map(|c| {
            let d = if c.allow_missing_reason {
                Disposition::AllowMissingReason
            } else if documented.contains(c.name.as_str()) {
                match &c.allow {
                    Some(reason) => Disposition::StaleAllow(reason.clone()),
                    None => Disposition::Clean,
                }
            } else if c.allow.is_some() {
                Disposition::Allowed
            } else {
                Disposition::Undocumented
            };
            (c, d)
        })
        .collect()
}

/// Omission lane: pure rendering of [`omission_dispositions`].
fn omission_findings(inputs: &Inputs) -> LaneResults {
    let mut out = LaneResults::default();
    for (c, disposition) in omission_dispositions(inputs) {
        let name = c.name.as_str();
        let declared_at = format!("{} ({}:{})", c.const_name, c.path, c.line);
        match disposition {
            Disposition::Clean | Disposition::Allowed => {}
            Disposition::AllowMissingReason => out.findings.push(keyed(
                PdocCoverKind::AllowMissingReason,
                name,
                c.path,
                format!(
                    "— `{ALLOW_TOKEN}` on {declared_at} has no reason body, so it \
                     grants no exemption; write `// {ALLOW_TOKEN} — <reason>` or \
                     document the name under {CHUNKS_PREFIX}",
                ),
            )),
            Disposition::StaleAllow(reason) => out.findings.push(keyed(
                PdocCoverKind::StaleAllowEntry,
                name,
                c.path,
                format!(
                    "— {declared_at} is documented under {CHUNKS_PREFIX}, so its \
                     `{ALLOW_TOKEN} — {reason}` marker is obsolete; delete the marker",
                ),
            )),
            Disposition::Undocumented => {
                out.debt.insert(
                    BaselineRow::Undocumented(c.name.clone()),
                    keyed(
                        PdocCoverKind::UndocumentedName,
                        name,
                        c.path,
                        format!(
                            "— declared in {declared_at}, mentioned in no chunk under \
                             {CHUNKS_PREFIX}; document it, or mark the entry line \
                             `// {ALLOW_TOKEN} — <reason>`",
                        ),
                    ),
                );
            }
        }
    }
    out
}

/// Fabrication lane: call-shaped names a chunk claims that the compiler and
/// stdlib evidence nowhere.
///
/// Runs over the SAME `chunk_sources` the omission lane matched against — one
/// read of the corpus feeds both directions, which is the whole point of
/// making this one detector rather than two.
///
/// Each surviving mention is fabrication DEBT keyed by its ledger row,
/// `<chunk path>:<name>`, so it is deduped per (chunk file, name) at the
/// FIRST occurrence: a name documented in
/// a heading, a table and a fence is one defect, not three, and reporting the
/// first mention keeps the reported line stable as later mentions come and go.
/// Dedup is per-file rather than global because each chunk that repeats a
/// fabricated name needs its own edit.
///
/// A reasonless `pdoccover:allow` marker is reported INSTEAD of any fabrication
/// verdict for the same name in the same file, and that precedence is
/// LINE-ORDER-INDEPENDENT: a pre-pass collects every name carrying a reasonless
/// marker anywhere in the file before the first finding is emitted. Resolving
/// it inline instead would make the outcome depend on where the marker sits —
/// a name mentioned plainly at line 10 and marked reasonlessly at line 50 would
/// emit the fabrication first, and the dedup set would then swallow the
/// malformed marker entirely. That is a hole in PRD design decision 7's
/// guarantee that the escape hatch can never become un-reviewable: the marker
/// would be invisible to the detector purely because of its position.
///
/// It is also FILTER-INDEPENDENT, for the same reason. The pre-pass reads
/// [`call_shape_sites`] — the raw `ident(` shapes — over the marker-carrying
/// lines, NOT [`chunk_call_mentions`]' narrowed output. Sourcing it from the
/// narrowed view would couple `allow-missing-reason:` coverage to the
/// mention-side filters: each filter added there would silently stop reporting
/// malformed markers on the lines it drops (`auto(free)`, `pipe@region(x)`,
/// `translate(primitive(...))`, `solid.volume()`, or any name the chunk
/// declares elsewhere), shrinking a category the gate hard-gates without anything
/// going RED. `reasonless_marker_survives_every_mention_side_filter` in
/// tests/pdoccover_fabrication.rs pins one case per filter.
///
/// ## One marker, one finding — and one wider subsumption set
///
/// Reading the RAW shapes means a marked line can offer SEVERAL names, so the
/// pre-pass keeps two structures with deliberately different shapes, and the
/// difference is the recorded decision rather than an accident of the raw
/// harvest:
///
/// - **Reporting is keyed by marker LINE.** One malformed marker is one defect
///   and costs exactly one finding, whatever its line happens to contain: the
///   representative name is the LEFTMOST call shape on it. Keying the report by
///   name instead would make `translate(primitive(...), 0, 0, -h/2)` cost two
///   findings and `f(g(h(x)))` three — a count that varies with how the marked
///   line is written, in a category the gate hard-gates. Two
///   markers that happen to share a representative name are still two defects
///   and two findings, each citing its own line, because each is its own edit.
///   Pinned by `reasonless_marker_costs_exactly_one_finding_per_marker_line`.
/// - **Subsumption is keyed by every raw NAME on the marked lines**, which is
///   wider than the reported set and wider than [`chunk_call_mentions`] would
///   give: a marker on `solid.volume()` also subsumes a `fabricated-name:
///   volume` verdict for a bare `volume(x)` elsewhere in the same file, even
///   though `.volume(` is never a mention. That is a false NEGATIVE, the one
///   place this lane's filters widen in that direction — accepted because the
///   alternative (subsume only what survives the filters) would re-couple the
///   two sides and break the guarantee above in the other direction: a marker
///   whose only shape is filtered would report the marker AND the fabrication,
///   charging one mistake twice — which is exactly what
///   `reasonless_marker_on_a_filtered_line_still_subsumes_the_fabrication`
///   forbids. The residue is self-healing (writing the reason body restores
///   the fabrication verdict) and the marked line does textually name the
///   token. Pinned by
///   `reasonless_marker_subsumes_a_fabrication_it_names_only_as_a_receiver`.
///
/// Residual, and deliberately left: a reasonless marker on a line with NO
/// call-shaped token at all still reports nothing, because a finding here is
/// keyed by NAME and such a line offers none.
fn fabrication_findings(ctx: &AuditContext<'_>, inputs: &Inputs) -> LaneResults {
    let known = known_name_index(&load_oracle_sources(ctx, inputs));

    let mut out = LaneResults::default();
    for (path, content) in &inputs.chunk_sources {
        let mentions = chunk_call_mentions(content);

        // Pre-pass over this file's reasonless markers. Position-independent,
        // so a marker always wins over a plain mention whatever their order.
        //
        // Both structures read the RAW call shapes on marker-carrying lines
        // (`call_shape_sites`), deliberately NOT `mentions`: every mention-side
        // filter is free to drop the only call-shaped token on a marked line
        // (`auto(free)`, `pipe@region(x)`, `translate(primitive(...))`, or a
        // name the chunk declares elsewhere), and sourcing this pass from the
        // narrowed view would then make the malformed marker invisible — a
        // false-clean on a category the gate hard-gates, and precisely the hole in
        // PRD design decision 7 that the line-order independence also closes.
        //
        // The two shapes differ on purpose (see this function's doc comment):
        // `reasonless_lines` carries ONE entry per marker LINE — the line and
        // its LEFTMOST call shape as the representative name — so one malformed
        // marker costs exactly one finding however many `ident(` tokens its line
        // happens to hold; `reasonless_names` carries EVERY raw name on those
        // lines, and is the (deliberately wider) subsumption set.
        let mut reasonless_lines: Vec<(usize, &str)> = Vec::new();
        let mut reasonless_names: BTreeSet<&str> = BTreeSet::new();
        for (idx, line) in content.lines().enumerate() {
            if !allow_marker_present(line) || allow_marker_reason(line).is_some() {
                continue;
            }
            let sites = call_shape_sites(line);
            if let Some(&(name, _, _)) = sites.first() {
                reasonless_lines.push((idx + 1, name));
            }
            reasonless_names.extend(sites.iter().map(|&(name, _, _)| name));
        }

        // A reasonless marker suppresses nothing and is itself the defect —
        // reported once per MARKER LINE, and reported INSTEAD of any
        // fabrication verdict for any name that line names, so one malformed
        // marker costs one finding. Emitted independently of the mention walk
        // below, because the name it is keyed on may not survive into
        // `mentions` at all. `check()` sorts the whole list, so emitting here
        // does not fix the reported order.
        for (marker_line, name) in &reasonless_lines {
            out.findings.push(keyed(
                PdocCoverKind::AllowMissingReason,
                name,
                path,
                format!(
                    "— `{ALLOW_TOKEN}` at {path}:{marker_line} has no reason body, so it \
                     grants no exemption; write `{ALLOW_TOKEN} — <reason>` or remove \
                     the claim",
                ),
            ));
        }

        for (name, line_no) in mentions {
            // The malformed marker was reported instead, whatever line it sits
            // on relative to this mention. Keyed on the RAW names of the marked
            // lines, so this subsumes slightly more than the marker reported —
            // a documented, self-healing false negative (doc comment, "One
            // marker, one finding — and one wider subsumption set").
            if reasonless_names.contains(name.as_str()) || known.contains(&name) {
                continue;
            }
            let row = BaselineRow::Fabricated {
                chunk: path.clone(),
                name: name.clone(),
            };
            out.debt.entry(row).or_insert_with(|| {
                keyed(
                    PdocCoverKind::FabricatedName,
                    &name,
                    path,
                    format!(
                        "— documented at {path}:{line_no} but declared nowhere in the \
                         compiler or stdlib sources; fix the chunk, or mark the line \
                         `{ALLOW_TOKEN} — <reason>` if it is deliberately ahead of the \
                         implementation",
                    ),
                )
            });
        }
    }
    out
}

// -----------------------------------------------------------------------
// check() — entry point
// -----------------------------------------------------------------------

/// Why the tree cannot be audited: a corpus floor. Either input coming back
/// empty from a tracked tree makes every committed row of one kind read as
/// stale — so a shrink-only regeneration would silently wipe the file — and a
/// quiet [`check`] would be an all-clear from a run that read nothing it could
/// judge. [`baseline_ledger`] refuses the tree; [`check`] reports it as its
/// only finding. A tree git cannot list never reaches here: the caller holds
/// no listing to hand in.
///
/// There is no empty-oracle variant: the census source is itself in oracle scope, so
/// a non-empty census always seeds a non-empty oracle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DegenerateInputs {
    /// No identifier-shaped registry name in any tracked, readable file of
    /// [`REGISTRY_CENSUS_PATHS`]; the finding names [`REGISTRY_CENSUS_PATH`].
    EmptyCensus,
    /// No tracked, readable chunk under [`CHUNKS_PREFIX`].
    NoChunks,
}

impl fmt::Display for DegenerateInputs {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let empty = match self {
            Self::EmptyCensus => format!("the registry census of {REGISTRY_CENSUS_PATH} is empty"),
            Self::NoChunks => format!("no tracked chunk under {CHUNKS_PREFIX} is readable"),
        };
        write!(
            f,
            "{empty}, so {BASELINE_PATH} cannot be settled — every committed row \
             would read as stale. Check that --project-root points at the reify \
             worktree and that the input is tracked and readable there."
        )
    }
}

/// Both lanes over the working tree, plus the committed ledger their debt is
/// settled against — the one computation behind [`check`] and
/// [`baseline_ledger`], and so the one place a degenerate tree is refused.
struct Audit {
    lanes: LaneResults,
    ledger: Ledger<BaselineRow>,
}

fn audit(ctx: &AuditContext<'_>, tracked: &TrackedFiles) -> Result<Audit, DegenerateInputs> {
    let inputs = load_inputs(ctx, tracked);
    if census_names(&inputs.registries).is_empty() {
        return Err(DegenerateInputs::EmptyCensus);
    }
    if inputs.chunk_sources.is_empty() {
        return Err(DegenerateInputs::NoChunks);
    }
    let mut lanes = omission_findings(&inputs);
    let fabrication = fabrication_findings(ctx, &inputs);
    lanes.findings.extend(fabrication.findings);
    lanes.debt.extend(fabrication.debt);
    let ledger = Ledger {
        live: lanes.debt.keys().cloned().collect(),
        committed: committed_rows(ctx, tracked, BASELINE_PATH, parse_baseline),
    };
    Ok(Audit { lanes, ledger })
}

/// [`check`]'s whole answer for a degenerate tree: one finding naming the
/// empty input, instead of verdicts settled against inputs it never read.
fn degenerate_inputs_finding(degenerate: DegenerateInputs) -> Keyed {
    let (kind, input) = match degenerate {
        DegenerateInputs::EmptyCensus => (PdocCoverKind::CensusEmpty, REGISTRY_CENSUS_PATH),
        DegenerateInputs::NoChunks => (PdocCoverKind::NoChunks, CHUNKS_PREFIX),
    };
    keyed(kind, input, input, format!("— {degenerate}"))
}

/// The finding for a committed row that absorbs nothing, named by the row's
/// own text so the line to delete is the one quoted.
fn stale_baseline_entry(row: &BaselineRow) -> Keyed {
    keyed(
        PdocCoverKind::StaleBaselineEntry,
        &row.to_string(),
        BASELINE_PATH,
        format!(
            "— listed in {BASELINE_PATH} but matches no live debt, so it absorbs \
             nothing; delete the line, or regenerate with `{REGENERATE_COMMAND}`",
        ),
    )
}

/// Run both drift directions over the working tree and settle their debt
/// against the committed ledger: every non-debt finding, the live debt the
/// ledger lacks ([`Ledger::new_debt`]), and one `stale-baseline-entry:` per
/// row no live debt matches ([`Ledger::stale`]).
///
/// The invariant, for both row kinds: **a baseline row is stale iff removing
/// it would change no other finding.**
///
/// A degenerate tree ([`DegenerateInputs`]) yields exactly one
/// `census-empty:` or `no-chunks:` finding instead, so a tree missing either
/// input reds the gate rather than passing it.
///
/// Findings are deterministically ordered by `(category, name, path)` — the
/// category prefixes sort lexicographically, so the emitted list is
/// byte-identical between runs over an unchanged tree and diffs cleanly
/// between runs over a changed one. An unreadable file is skipped (no
/// finding, no panic).
pub fn check(ctx: &AuditContext<'_>, tracked: &TrackedFiles) -> Vec<Finding> {
    let Audit { lanes, ledger } = match audit(ctx, tracked) {
        Ok(audit) => audit,
        Err(degenerate) => return vec![degenerate_inputs_finding(degenerate).finding],
    };
    let LaneResults {
        mut findings,
        mut debt,
    } = lanes;
    findings.extend(ledger.new_debt().iter().filter_map(|row| debt.remove(row)));
    findings.extend(ledger.stale().iter().map(stale_baseline_entry));
    findings.sort_by(|a, b| {
        a.kind
            .token()
            .cmp(b.kind.token())
            .then_with(|| a.name.cmp(&b.name))
            .then_with(|| a.path.cmp(&b.path))
    });
    findings.into_iter().map(|k| k.finding).collect()
}

/// The live debt and the committed ledger, for the generator — the SAME
/// derivation [`check`] settles, so a regenerated ledger is by construction
/// one the ratchet accepts. Refuses a degenerate tree rather than deriving a
/// ledger that would wipe the committed one.
pub fn baseline_ledger(
    ctx: &AuditContext<'_>,
    tracked: &TrackedFiles,
) -> Result<Ledger<BaselineRow>, DegenerateInputs> {
    audit(ctx, tracked).map(|audit| audit.ledger)
}

// -----------------------------------------------------------------------
// Unit tests — census admission and corpus scope
// -----------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::registry::RegistryEntry;
    use super::*;
    use reify_test_support::workspace_root::workspace_root;
    use std::path::PathBuf;

    /// A non-identifier registry token never reaches the census, so it can
    /// never become an `undocumented-name:` no chunk edit could satisfy.
    #[test]
    fn census_excludes_non_identifier_tokens() {
        let regs = vec![(
            REGISTRY_CENSUS_PATH,
            Registry {
                const_name: "UNIT_SYMBOL_NAMES".to_string(),
                entries: vec![
                    RegistryEntry {
                        name: "µm".to_string(),
                        line: 1,
                        allow: None,
                        allow_missing_reason: false,
                    },
                    RegistryEntry {
                        name: "m/s".to_string(),
                        line: 2,
                        allow: None,
                        allow_missing_reason: false,
                    },
                    RegistryEntry {
                        name: "unresolved unit: {}".to_string(),
                        line: 3,
                        allow: None,
                        allow_missing_reason: false,
                    },
                    RegistryEntry {
                        name: "extrude".to_string(),
                        line: 4,
                        allow: None,
                        allow_missing_reason: false,
                    },
                ],
            },
        )];
        let census = census_names(&regs);
        let got: Vec<&str> = census.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(
            got,
            vec!["extrude"],
            "only the identifier-shaped entry may enter the census"
        );
    }

    /// The oracle reads only sources that can carry a declaration.
    #[test]
    fn oracle_scope_covers_compiler_stdlib_rust_and_ri_sources() {
        for path in [
            "crates/reify-compiler/src/units.rs",
            "crates/reify-compiler/src/lower/affine.rs",
            "crates/reify-compiler/stdlib/dynamics.ri",
            "crates/reify-stdlib/src/lib.rs",
            "crates/reify-builtins/src/geometry_names.rs",
        ] {
            assert!(
                in_oracle_scope(path),
                "{path:?} declares builtins and must be in oracle scope"
            );
        }
        for path in [
            // Chunks are the thing being checked — treating them as evidence
            // would make every fabrication vouch for itself.
            "crates/reify-mcp/src/tools/chunks/stdlib.md",
            // Tests and fixtures name things that were never implemented.
            "crates/reify-compiler/tests/lowering.rs",
            "crates/reify-builtins/tests/dag_invariant.rs",
            "crates/reify-cli/tests/fixtures/affine_algebra.ri",
            "docs/prds/v0_6/doc-chunk-truth-enforcement.md",
        ] {
            assert!(
                !in_oracle_scope(path),
                "{path:?} must NOT be existence evidence"
            );
        }
    }

    // ─────────────────────────────────────────────────────────────────────────────
    // step-3: brittle-parse floor guard — REGISTRY scan path
    // ─────────────────────────────────────────────────────────────────────────────

    /// The eight `*_NAMES` registries the PRD names as the omission census corpus.
    ///
    /// A **floor**, not an exact set: fifteen are discovered on main today and
    /// more may be added. What this guard defends is that a census-source refactor
    /// cannot make `extract_registries` silently stop finding them — which would
    /// leave PDOCCOVER passing clean on an empty census, the worst possible
    /// failure mode for a coverage detector.
    ///
    /// The PRD's line numbers (`:21`, `:102`, …) are provenance against main
    /// `92551d18d6`, NOT assertions — nothing here pins a line.
    const PRD_NAMED_REGISTRIES: &[&str] = &[
        "GEOMETRY_FUNCTION_NAMES",
        "GEOMETRY_QUERY_HELPER_NAMES",
        "GEOMETRY_KINEMATIC_QUERY_NAMES",
        "GEOMETRY_TOPOLOGY_SELECTOR_NAMES",
        "AFFINE_MAP_CONSTRUCTOR_NAMES",
        "TOLERANCING_MARKER_NAMES",
        "GEOMETRY_QUERY_NAMES",
        "DYNAMICS_QUERY_NAMES",
    ];

    /// Registries whose chunk coverage PDOCCOVER is the named owner of, so the
    /// census must keep extracting them (docs/notes/angle-crossing-doctrine-placement-2026-08-19.md §4).
    const COVERAGE_OWNED_REGISTRIES: &[&str] = &["FIELD_OP_NAMES"];

    /// Conservative floor on the total distinct name census, set well below the
    /// count on main (151 distinct at the time of writing; the PRD cites ~133 for
    /// its 8-registry subset) so ordinary additions and removals never flip this
    /// RED — only a parse regression that collapses the census does.
    const REGISTRY_NAME_FLOOR: usize = 60;

    /// `*_NAMES` declarations in the real census source that `extract_registries`
    /// legitimately does not model, each with the reason it is excluded.
    ///
    /// EMPTY today: all 12 production registries are plain `pub const X_NAMES:
    /// &[&str]`, and the three `#[cfg(test)]` fixtures are outside the code view.
    /// An entry belongs here only when a human has classified the declaration as
    /// something other than a builtin-name registry (a tuple slice, an alias of
    /// another registry whose names are already censused). Adding an entry to
    /// silence a shape the grammar SHOULD read is the false-clean move assertion
    /// (v) exists to make impossible — widen `registry_header` instead.
    const KNOWN_UNDISCOVERED_REGISTRY_IDENTS: &[&str] = &[];

    /// `extract_registries` over every REAL census source (`REGISTRY_CENSUS_PATHS`),
    /// each of which must be readable and yield a registry, must (i) find every
    /// PRD-named registry, (ii) find a non-empty entry list for every registry it
    /// discovers, (iii) clear a conservative distinct-name floor, (iv) yield only
    /// identifier-shaped names, and (v) leave no declaration-shaped `*_NAMES`
    /// ident undiscovered and unclassified. (ii), (iv) and (v) hold per file;
    /// (i), (i') and (iii) over the union, since a registry may move between
    /// census files.
    ///
    /// Purpose: a census-source refactor (a new declaration shape, a re-indent, a
    /// macro, an attribute) that breaks extraction fails RED here rather than
    /// yielding a silently false-clean coverage result.
    ///
    /// (i)–(iv) all defend registries that ARE discovered; only (v) defends
    /// against a registry that is never discovered at all — which is invisible to
    /// the others, since a missing registry makes nothing empty and nothing
    /// malformed, it just shrinks the census.
    #[test]
    fn registry_extraction_floor_guard_against_real_census_source() {
        // Every census file, read and checked on its own: (ii), (iv), (v).
        let mut regs: Vec<Registry> = Vec::new();
        for rel in REGISTRY_CENSUS_PATHS {
            let census_path = workspace_root().join(rel);
            let src = std::fs::read_to_string(&census_path).unwrap_or_else(|e| {
                panic!(
                    "the real census source {rel} must be readable at {}; got: {e}. \
                     (If this file moved, the PDOCCOVER omission census moved with it \
                     and pdoccover::REGISTRY_CENSUS_PATHS needs updating.)",
                    census_path.display()
                )
            });
            let file_regs = extract_registries(&src);
            assert!(
                !file_regs.is_empty(),
                "no `*_NAMES` registry was parsed out of the census source {rel}, so \
                 every name it declares has left the omission census. Fix the parse \
                 (or the census path list); do not relax this."
            );
            let found: Vec<&str> = file_regs.iter().map(|r| r.const_name.as_str()).collect();

            // (ii) No discovered registry may be empty — an empty entry list is the
            // signature of a header that matched but whose body did not parse.
            let empty: Vec<&str> = file_regs
                .iter()
                .filter(|r| r.entries.is_empty())
                .map(|r| r.const_name.as_str())
                .collect();
            assert!(
                empty.is_empty(),
                "these registries of {rel} were discovered but parsed to ZERO entries: \
                 {empty:?}. The header matched but the body did not — extraction is broken."
            );

            // (iv) Every extracted name must be identifier-shaped. A stray
            // non-identifier token means a type annotation, doc string, attribute or
            // comment leaked into the census — it would surface as an undocumented
            // "name" that no chunk edit could ever satisfy.
            let malformed: Vec<&str> = file_regs
                .iter()
                .flat_map(|r| r.entries.iter())
                .map(|e| e.name.as_str())
                .filter(|n| {
                    n.is_empty() || !n.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                })
                .collect();
            assert!(
                malformed.is_empty(),
                "these names extracted from {rel} are not identifier-shaped: {malformed:?}. \
                 A non-entry token (type annotation, doc string, attribute, comment) \
                 leaked into the census and would be reported as an undocumented name."
            );

            // (v) Completeness: every declaration-shaped `*_NAMES` ident in production
            // scope is either discovered or explicitly classified. Without this, a
            // registry written in a shape `registry_header` does not model — a
            // `static`, an unusual element type, anything future — leaves the census
            // silently and PDOCCOVER reports clean on every name in it forever.
            let declared = registry::declared_registry_idents(&src);
            // Non-vacuity FIRST: a cross-check that scanned nothing would otherwise
            // report nothing missing and pass silently — the same shape of
            // false-clean it exists to catch.
            let unseen: Vec<&str> = found
                .iter()
                .copied()
                .filter(|f| !declared.iter().any(|d| d == f))
                .collect();
            assert!(
                unseen.is_empty(),
                "the completeness oracle did not see {} registr{} of {rel} that \
                 `extract_registries` DID discover: {unseen:?}. \
                 `declared_registry_idents` has gone blind, so assertion (v) below \
                 would pass vacuously.",
                unseen.len(),
                if unseen.len() == 1 { "y" } else { "ies" },
            );

            let undiscovered: Vec<String> = declared
                .into_iter()
                .filter(|ident| !found.contains(&ident.as_str()))
                .filter(|ident| !KNOWN_UNDISCOVERED_REGISTRY_IDENTS.contains(&ident.as_str()))
                .collect();
            assert!(
                undiscovered.is_empty(),
                "these `*_NAMES` declarations in the real census source {rel} were NOT \
                 discovered as registries: {undiscovered:?}. Every name in them has \
                 silently left the omission census. Either widen `registry_header` to \
                 read the shape (the usual answer), or — if a human has classified the \
                 declaration as something other than a builtin-name registry — record it \
                 in KNOWN_UNDISCOVERED_REGISTRY_IDENTS with the reason."
            );

            regs.extend(file_regs);
        }

        // The census as a whole: (i), (i'), (iii).
        let found: Vec<&str> = regs.iter().map(|r| r.const_name.as_str()).collect();

        // (i) Every PRD-named registry is present — a FLOOR, extras are fine.
        let missing: Vec<&str> = PRD_NAMED_REGISTRIES
            .iter()
            .copied()
            .filter(|want| !found.contains(want))
            .collect();
        assert!(
            missing.is_empty(),
            "extract_registries missed {} PRD-named registr{} in the real census \
             sources {REGISTRY_CENSUS_PATHS:?}: {:?}. Found {} registr{}: {:?}. A \
             declaration-shape change in a census source broke extraction — fix the \
             parser, do NOT relax this floor.",
            missing.len(),
            if missing.len() == 1 { "y" } else { "ies" },
            missing,
            found.len(),
            if found.len() == 1 { "y" } else { "ies" },
            found,
        );

        // (i') A coverage-owned registry that vanished from the census would drop
        // its names' chunk coverage silently, not RED.
        for owned in COVERAGE_OWNED_REGISTRIES {
            assert!(
                regs.iter()
                    .any(|r| r.const_name == *owned && !r.entries.is_empty()),
                "coverage-owned registry {owned} is no longer extracted (with entries) \
                 from the real census sources, so PDOCCOVER silently stopped checking its \
                 names against the chunks. Found: {found:?}"
            );
        }

        // (iii) Distinct-name census clears a conservative floor.
        let distinct: std::collections::BTreeSet<&str> = regs
            .iter()
            .flat_map(|r| r.entries.iter())
            .map(|e| e.name.as_str())
            .collect();
        assert!(
            distinct.len() >= REGISTRY_NAME_FLOOR,
            "distinct registry-name census is {}, below the conservative floor of \
             {REGISTRY_NAME_FLOOR}. Extraction has regressed. Registries found: \
             {found:?}",
            distinct.len(),
        );
    }

    // ─────────────────────────────────────────────────────────────────────────────
    // step-17: brittle-parse floor guard — CHUNK scan path
    // ─────────────────────────────────────────────────────────────────────────────

    /// Call-shaped names whose presence in the chunk corpus is structural to the
    /// language reference rather than incidental to any one task's content edits.
    ///
    /// Chosen deliberately: `union` (boolean CSG), `extrude` and `fillet` are core
    /// modelling verbs — a language reference that documented none of them would
    /// not be a language reference. Nothing here names `offset_surface` or any
    /// other name a concurrent chunk edit (#5434, #5347, #5389) is touching, so a
    /// sibling merge can never flip this guard RED.
    const CHUNK_MENTION_ANCHORS: &[&str] = &["union", "extrude", "fillet"];

    /// Conservative floor on the distinct call-shaped census over the real chunk
    /// corpus. 93 distinct names, drawn from 12 of the 17 chunk files, are
    /// extracted at HEAD=4fdfd18513 — an ancestor of this commit, so the run is
    /// reproducible from branch history. That is a DATED MEASUREMENT, not an
    /// invariant, and nothing asserts it: the count moves whenever chunk content
    /// or mention-side precision changes, so cite a commit that is actually on
    /// this branch whenever it is re-taken, or state no number at all. The floor
    /// sits far below it, so ordinary chunk edits — including whole-file rewrites
    /// of the smaller chunks — never flip this RED. Only an extraction regression
    /// that collapses the census does.
    const CHUNK_MENTION_FLOOR: usize = 30;

    /// The census must span more than one chunk file. A single-file census is the
    /// signature of an extractor that only survives one file's formatting.
    const CHUNK_MENTION_FILE_FLOOR: usize = 3;

    /// `chunk_call_mentions` over the REAL `crates/reify-mcp/src/tools/chunks/*.md`
    /// must (i) clear a conservative distinct-name floor, (ii) draw those names
    /// from several distinct chunk files, (iii) contain the structural anchors, and
    /// (iv) report only identifier-shaped names at in-range 1-based line numbers.
    ///
    /// Purpose — the fabrication half of task requirement 3. The fabrication lane
    /// reports a name only when it IS mentioned in a chunk, so an extractor that
    /// goes blind reports *clean*: a heading, fence, table or list reformat that
    /// broke extraction would look exactly like a chunk corpus with no
    /// fabrications left. This guard converts that silent false-clean into a RED
    /// test. Freeze no exact count here — a count assertion would be flipped by
    /// every ordinary chunk edit and would be relaxed away within a week.
    #[test]
    fn chunk_call_mention_floor_guard_against_real_chunks() {
        let dir = workspace_root().join(CHUNKS_PREFIX);
        let read = std::fs::read_dir(&dir).unwrap_or_else(|e| {
            panic!(
                "the real chunk corpus must be readable at {}; got: {e}. \
                 (If the chunks moved, PDOCCOVER's fabrication census moved with \
                 them and pdoccover::CHUNKS_PREFIX needs updating.)",
                dir.display()
            )
        });
        let mut chunk_files: Vec<PathBuf> = read
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "md"))
            .collect();
        chunk_files.sort();
        assert!(
            !chunk_files.is_empty(),
            "no `*.md` chunk files under {} — the fabrication lane has no corpus \
             to scan and would report clean unconditionally.",
            dir.display()
        );

        // name -> the chunk file names that mention it.
        let mut census: std::collections::BTreeMap<String, std::collections::BTreeSet<String>> =
            std::collections::BTreeMap::new();
        let mut bad_lines: Vec<String> = Vec::new();
        let mut malformed: Vec<String> = Vec::new();

        for path in &chunk_files {
            let content = std::fs::read_to_string(path)
                .unwrap_or_else(|e| panic!("chunk {} must be readable; got: {e}", path.display()));
            let total_lines = content.lines().count();
            let file = path
                .file_name()
                .expect("chunk path has a file name")
                .to_string_lossy()
                .to_string();
            for (name, line) in chunk_call_mentions(&content) {
                if line == 0 || line > total_lines {
                    bad_lines.push(format!("{file}:{line} (file has {total_lines} lines)"));
                }
                if name.is_empty()
                    || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                    || name.as_bytes()[0].is_ascii_digit()
                {
                    malformed.push(format!("{file}:{line} {name:?}"));
                }
                census.entry(name).or_default().insert(file.clone());
            }
        }

        let files_with_mentions: std::collections::BTreeSet<&String> =
            census.values().flatten().collect();

        // (iii) computed first so every failure message below can name it.
        let missing: Vec<&str> = CHUNK_MENTION_ANCHORS
            .iter()
            .copied()
            .filter(|a| !census.contains_key(*a))
            .collect();

        // (i) Distinct census clears the floor.
        assert!(
            census.len() >= CHUNK_MENTION_FLOOR,
            "distinct call-shaped chunk-mention census is {} over {} chunk file(s), \
             below the conservative floor of {CHUNK_MENTION_FLOOR}; missing \
             anchors: {missing:?}. Chunk extraction has regressed — a reformat \
             (headings, fences, tables, bold-prefixed lists) broke \
             `chunk_call_mentions`. A blind extractor makes the fabrication lane \
             report CLEAN, so fix the extractor; do NOT relax this floor.",
            census.len(),
            chunk_files.len(),
        );

        // (ii) Mentions come from several files, not just the one whose shape the
        // extractor happens to survive.
        assert!(
            files_with_mentions.len() >= CHUNK_MENTION_FILE_FLOOR,
            "call-shaped mentions were found in only {} chunk file(s) \
             ({files_with_mentions:?}) out of {}; census size {}, missing anchors \
             {missing:?}. Extraction survives one file's formatting and not the \
             rest — that is a partial blind spot in the fabrication lane.",
            files_with_mentions.len(),
            chunk_files.len(),
            census.len(),
        );

        // (iii) Structural anchors present.
        assert!(
            missing.is_empty(),
            "the chunk-mention census is missing {} structural anchor(s): \
             {missing:?}. Observed census size {} across {} chunk file(s). These \
             are core modelling verbs the language reference cannot plausibly have \
             dropped, so their absence means `chunk_call_mentions` stopped seeing \
             the shape they are written in.",
            missing.len(),
            census.len(),
            files_with_mentions.len(),
        );

        // (iv) Well-formed output: 1-based in-range lines, identifier-shaped names.
        assert!(
            bad_lines.is_empty(),
            "these mentions carry out-of-range line numbers: {bad_lines:?}. \
             Findings would cite lines that do not exist."
        );
        assert!(
            malformed.is_empty(),
            "these extracted 'names' are not identifier-shaped: {malformed:?}. \
             A non-call token leaked into the census and would be reported as a \
             fabricated name no chunk edit could ever satisfy."
        );
    }

    // ─────────────────────────────────────────────────────────────────────────────
    // #5647 step-3(d): keyword-vs-builtin collision guard
    // ─────────────────────────────────────────────────────────────────────────────

    /// `math_signatures.rs`: the other half of the registered-builtin population,
    /// NOT in the omission census at all. `clamp`, `lerp` and `dot` are real,
    /// documented builtins declared only there (`pdoccover::oracle` module
    /// header, "The existence oracle is deliberately asymmetric"), so a keyword
    /// colliding with one of them would be invisible to a census-source-only
    /// guard.
    const MATH_SIGNATURES_PATH: &str = "crates/reify-compiler/src/math_signatures.rs";

    /// Every `*_NAMES` registry file this guard reads: every file of
    /// [`REGISTRY_CENSUS_PATHS`] (the omission census's own sources), read off
    /// that one home so a census file added there joins this guard unasked, plus
    /// [`MATH_SIGNATURES_PATH`]. Not the fabrication lane's full oracle — see the
    /// guard's doc comment for why that is deliberate.
    fn registry_census_sources() -> Vec<&'static str> {
        REGISTRY_CENSUS_PATHS
            .iter()
            .copied()
            .chain([MATH_SIGNATURES_PATH])
            .collect()
    }

    /// No [`reify_syntax::KEYWORDS`] word may intersect the registered-builtin
    /// census drawn from [`registry_census_sources`]. A token that is BOTH a
    /// keyword and a registered builtin name would be silently dropped from every
    /// chunk claim by `chunk_call_mentions`'s keyword filter, blinding the
    /// fabrication lane to that builtin — a false negative with no bound, which is
    /// exactly the risk of widening the mention-side filter from
    /// `RI_DECL_KEYWORDS` to the full keyword table. Measured empty today (47
    /// keywords against both files' `*_NAMES` registries). If this ever fails,
    /// resolve the collision in `reify_syntax::KEYWORDS` or the registry — do NOT
    /// delete this guard.
    ///
    /// ## Scope: the `*_NAMES` registries, deliberately NOT the whole oracle
    ///
    /// This is a REGISTRY census, not `known_name_index` over
    /// `load_oracle_sources`. Widening it to the latter was measured and rejected:
    /// the oracle deliberately harvests every identifier-shaped quoted literal
    /// under `crates/reify-compiler/src/**` and `crates/reify-stdlib/src/**`, so
    /// keyword STRINGS in the parser's own tables register as "builtins" and the
    /// guard reports ~29 spurious collisions — noise that would get the guard
    /// deleted rather than a keyword removed. The `*_NAMES` registries are the
    /// population where a collision is genuinely actionable, so they are what this
    /// guard covers; a builtin declared outside them is out of its reach and is
    /// covered instead by `keyword_filter_excludes_the_spec_carve_outs` on the
    /// spec-facing side.
    #[test]
    fn keyword_table_never_collides_with_the_real_registry_census() {
        let sources = registry_census_sources();
        let mut census: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
        for rel in &sources {
            let path = workspace_root().join(rel);
            let src = std::fs::read_to_string(&path).unwrap_or_else(|e| {
                panic!(
                    "the real {rel} must be readable at {}; got: {e}. (If it moved, \
                     the registered-builtin population moved with it and this \
                     guard's source list needs updating — do not just drop the \
                     file from the list.)",
                    path.display()
                )
            });
            let regs = extract_registries(&src);
            assert!(
                !regs.is_empty(),
                "no `*_NAMES` registry was parsed out of {rel}. This guard would \
                 then pass vacuously for that file, so a keyword/builtin collision \
                 in it would go unnoticed. Fix the parse; do not relax this."
            );
            census.extend(regs.iter().flat_map(|r| r.entries.iter()).map(|e| e.name.clone()));
        }

        let collisions: Vec<&str> = reify_syntax::KEYWORDS
            .iter()
            .map(|k| k.word)
            .filter(|kw| census.contains(*kw))
            .collect();
        assert!(
            collisions.is_empty(),
            "{collisions:?} are registered builtin names in the real \
             {sources:?} census: a KEYWORDS word that is also a \
             registered builtin blinds the fabrication lane; resolve the collision \
             in reify_syntax::KEYWORDS or the registry — do NOT delete this guard."
        );
    }
}
