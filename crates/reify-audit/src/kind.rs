//! The finding taxonomy: which detector [`Pattern`] a finding belongs to,
//! and which [`Kind`] of finding it is within that pattern.
//!
//! A [`Kind`]'s token is the stable prefix of the finding's summary under a
//! [`Layout::Prefixed`] layout, and the kind's name on the wire under a
//! [`Layout::Bare`] one. Its [`Locus`] says what the finding is about (a line,
//! a path, a task or the whole run), and its [`Layout`] says how the summary
//! is rendered from the token and the finding's detail. Severity is not a
//! property of a kind: each detector decides it, often from facts about the
//! run.

use serde::{Deserialize, Serialize};

/// Declares a fieldless enum together with its `ALL` list from ONE variant
/// list, so a variant cannot exist without being in `ALL`.
///
/// A leading `#[test_only_all]` compiles `ALL` into test builds only. It is for
/// a private enum that no production path walks, whose tests must still derive
/// their lists from every variant rather than from a hand-written copy that a
/// new variant would silently miss.
macro_rules! enum_with_all {
    (
        @all [$(#[$all_meta:meta])*]
        $(#[$enum_meta:meta])*
        $vis:vis enum $name:ident { $($(#[$variant_meta:meta])* $variant:ident,)+ }
    ) => {
        $(#[$enum_meta])*
        $vis enum $name { $($(#[$variant_meta])* $variant,)+ }

        $(#[$all_meta])*
        impl $name {
            /// Every variant, in declaration order.
            $vis const ALL: &'static [$name] = &[$($name::$variant),+];
        }
    };
    (
        #[test_only_all]
        $(#[$enum_meta:meta])*
        $vis:vis enum $name:ident { $($(#[$variant_meta:meta])* $variant:ident,)+ }
    ) => {
        $crate::kind::enum_with_all! {
            @all [#[cfg(test)]]
            $(#[$enum_meta])*
            $vis enum $name { $($(#[$variant_meta])* $variant,)+ }
        }
    };
    (
        $(#[$enum_meta:meta])*
        $vis:vis enum $name:ident { $($(#[$variant_meta:meta])* $variant:ident,)+ }
    ) => {
        $crate::kind::enum_with_all! {
            @all []
            $(#[$enum_meta])*
            $vis enum $name { $($(#[$variant_meta])* $variant,)+ }
        }
    };
}
pub(crate) use enum_with_all;

/// Declares one detector's finding kinds with their summary tokens from ONE
/// list: the enum, its `ALL`, and `token()`.
macro_rules! token_kinds {
    (
        $(#[$enum_meta:meta])*
        pub enum $name:ident { $($(#[$variant_meta:meta])* $variant:ident => $token:literal,)+ }
    ) => {
        enum_with_all! {
            $(#[$enum_meta])*
            #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
            pub enum $name { $($(#[$variant_meta])* $variant,)+ }
        }

        impl $name {
            /// The kind's token: the prefix of its findings' summaries.
            pub const fn token(self) -> &'static str {
                match self { $($name::$variant => $token,)+ }
            }
        }
    };
}

enum_with_all! {
    /// Detector pattern identifier: which detector pattern a finding belongs
    /// to. Each variant's own doc defines its pattern; its serde name is the
    /// JSON `pattern` field of the finding.
    ///
    /// ## Naming convention
    ///
    /// Every variant starts with `P` and its detector's name, so one detector
    /// may own several variants. The `f-infra-design.md` §5 invariants P1, P2
    /// and P5 are named by number, and each of their variants appends its
    /// pattern's name (`P1ProducerOrphan`, `P5LivePathStranded`). Every later
    /// detector is `P<Name>` (`PTodo`, `PDiag`), and a further pattern of one
    /// appends a name to that (`PDeadCodeUnexamined`). The `--pattern` token
    /// set is [`pattern_flag::TOKENS`](crate::pattern_flag::TOKENS).
    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
    pub enum Pattern {
        /// P5 — phantom-done: a task marked `status=done` whose claimed
        /// provenance commit cannot be corroborated against runs.db /
        /// `git log main`.
        P5PhantomDone,
        /// P2 — consumer-with-stub: added lines in `metadata.files` contain
        /// canonical stub markers (TODO(pending), unimplemented!, etc.).
        /// See `docs/architecture-audit/f-infra-design.md` §5 P2.
        P2ConsumerStub,
        /// P1 — producer-orphan: a `done` task introduced a public symbol that
        /// has no non-test caller in the workspace and no in-flight
        /// (pending, in-progress or review) consumer task; flagged Medium past
        /// the 14-day grace window, Low within it. See `docs/architecture-audit/f-infra-design.md` §5 P1.
        P1ProducerOrphan,
        /// P1 — task-unexamined: P1 left unexamined something it should have
        /// examined. Two forms, told apart by the finding's subject alone:
        ///
        /// - **per-task** (`Subject::Task`), at most one per task, for
        ///   either of two failed calls (see
        ///   [`JCodemunchCallFailed`](crate::JCodemunchCallFailed)): the task's
        ///   `get_changed_symbols` query failed, so none of it was examined; or
        ///   `find_references` failed for one or more of its symbols, which are
        ///   named in the summary and cited as [`EvidenceRef::FileLine`](crate::EvidenceRef::FileLine)
        ///   evidence, while its other symbols were examined as usual;
        /// - **run-level** (`Subject::Run`, the convention the corpus-level
        ///   detectors use): the run had no usable jcodemunch seam from the start
        ///   — unreachable, handshake refused, or an unusable index — so P1
        ///   examined no task. At most one per run; the summary names the reason
        ///   ([`jcodemunch_seam::SeamUnavailable`](crate::jcodemunch_seam::SeamUnavailable)).
        ///
        /// Always Low, so it never moves the exit code. Its presence is what
        /// stops such a sweep from reading as clean: without it, zero
        /// producer-orphan findings would be indistinguishable from a range that
        /// introduced nothing.
        P1TaskUnexamined,
        /// Metadata-hygiene: one or more entries in `metadata.files` are
        /// gitignored paths that should be stripped. Distinct from `P5PhantomDone`
        /// (medium-severity cleanliness signal, not a phantom-done).
        P5MetadataFilesGitignored,
        /// P-dead-code — public symbol with no callers above a minimum confidence
        /// threshold, as reported by `mcp__jcodemunch__get_dead_code_v2`.
        /// See `docs/prds/reify-audit-p1-jcodemunch-substrate.md` §3.
        PDeadCode,
        /// P-dead-code-unexamined: PDEAD's one `get_dead_code_v2` query failed
        /// after a successful handshake, so PDEAD examined nothing this run.
        /// Always Low (exit-neutral), subject `Subject::Run`, at most one per run; its
        /// presence stops zero [`Pattern::PDeadCode`] findings reading as clean.
        PDeadCodeUnexamined,
        /// P-untested — symbol not reached by any test above a minimum confidence
        /// threshold, as reported by `mcp__jcodemunch__get_untested_symbols`.
        /// See `docs/prds/reify-audit-p1-jcodemunch-substrate.md` §3.
        PUntested,
        /// P-untested-unexamined: PUNTESTED's one `get_untested_symbols` query
        /// failed after a successful handshake, so PUNTESTED examined nothing
        /// this run. Always Low (exit-neutral), subject `Subject::Run`, at most one per
        /// run; its presence stops zero [`Pattern::PUntested`] findings reading
        /// as clean.
        PUntestedUnexamined,
        /// P5 — tests-assert-empty: a `done` task whose added test function's
        /// name carries BOTH (a) a placeholder marker
        /// (placeholder/not_yet/notyet/stub/todo/unimplemented) AND (c) an
        /// empty-intent token (empty/none/nil/zero/vacuous/nothing/no_), and
        /// whose body (b) asserts an empty/vacuous result (`is_empty()`,
        /// `vec![]`, `Vec::new()`, `assert_eq!(.., 0)`, `assert_eq!(.., [])`).
        /// The gates suppress legitimately-empty capability tests while
        /// flagging placeholder tests that mask a missing implementation.
        /// Introduced by #4140; see
        /// `docs/architecture-audit/f-infra-design.md` §5 P5.
        P5TestsAssertEmpty,
        /// P5 — live-path-stranded: a `done` task whose changed capability symbol
        /// has no non-test workspace caller (stranded by a live-path relocation).
        /// Requires cross-crate scope (metadata.files span ≥2 distinct
        /// `crates/<name>/` roots) to scope to the documented cross-crate relocation
        /// pattern and avoid duplicating P1's single-crate orphan domain.
        /// Reuses P1's per-symbol suppression guards (stdlib scope-exclude,
        /// `#[allow(dead_code)]`, `#[cfg(test)]`, non-blank `// G-allow:`).
        /// Introduced by #4140; see `docs/architecture-audit/f-infra-design.md`
        /// §5 P5.
        P5LivePathStranded,
        /// P5 — live-path-unexamined: H2 left unexamined something it should
        /// have examined. H2's counterpart of [`Pattern::P1TaskUnexamined`], with
        /// the same two forms told apart by the finding's subject:
        ///
        /// - **per-task**: a cross-crate `done` task whose `get_changed_symbols`
        ///   query failed, or for some of whose symbols `find_references` failed
        ///   (named and cited as for P1). At most one per task;
        /// - **run-level** (`Subject::Run`): the run had no usable jcodemunch
        ///   seam from the start, and it sweeps at least one task H2 would have
        ///   queried for. At most one per run.
        ///
        /// Always Low, so it never moves the exit code; its presence stops zero
        /// `P5LivePathStranded` findings from reading as clean.
        P5LivePathUnexamined,
        /// PTODO — TODO-tracking-invariant: a TODO-family marker or a `G-allow`
        /// owner cite that is not backed by a live task, or a live task's
        /// `metadata.files` cite of a deleted or renamed path, or of a path
        /// under a deprecated directory. The [`ptodo`](crate::ptodo) module doc
        /// is the canonical definition of its lanes and degradation, and names
        /// the one function that maps each kind to its severity; its kinds are
        /// [`PtodoKind`], and the cite grammar is
        /// `docs/prds/reify-audit-ptodo-detector.md` §8.
        PTodo,
        /// PDSSENTINEL — ds-sentinel reintroduction guard: a `dimensionless_scalar()`
        /// call that follows, within a bounded backward line window, a
        /// `diagnostics.push(Diagnostic::error(... UnresolvedType ...))` push in
        /// the scoped compiler source files, and is NOT marked with a
        /// `// ds-sentinel:allow <reason>` escape comment.
        ///
        /// Advisory / Medium severity — the same posture as PTODO/malformed-cite.
        /// Joins the no-`--pattern` default `/audit` sweep: its `DETECTORS` row
        /// in `src/cli/detectors.rs` has `in_default_sweep: true`. Structural:
        /// reads the working tree via `ls_files()` + `std::fs`, never contacts
        /// jcodemunch.
        ///
        /// Scope: `crates/reify-compiler/src/{entity,functions,traits,expr,poison,member_access}.rs`
        /// and `crates/reify-compiler/src/conformance/**.rs` (PRD §8 scope).
        ///
        /// Reference: `docs/prds/dimensionless-scalar-sentinel-stampout.md` §8/§10.
        PDsSentinel,
        /// PDIAG — codes-mandatory ratchet (`INV-SF-6 diagnostics-carry-codes`):
        /// a `Diagnostic::error(...)` / `Diagnostic::warning(...)` construction
        /// site in scoped Rust source with no `.with_code(...)` attached within a
        /// bounded forward line window, and not marked with a `// pdiag:allow —
        /// reason` escape. The escape is forward-scoped and bounded by the next
        /// constructor as well as by the window, so one escape covers exactly one
        /// site and can never reach backwards over the site above it. Per-file
        /// counts ratchet against the committed
        /// `crates/reify-audit/pdiag-baseline.txt` manifest.
        ///
        /// **High** severity for a count that exceeds its baseline row (or a file
        /// with sites and no row), so it moves the process exit code, which is
        /// the hard gate PRD §8 boundary row 8 requires. Under-count and
        /// orphan-row advisories are Medium and exit-neutral, so an
        /// opportunistic fix never turns a diff RED. OPT-IN — its `DETECTORS`
        /// row in `src/cli/detectors.rs` has `in_default_sweep: false` — NOT a
        /// member of the no-`--pattern` default sweep: because its verdicts move
        /// the exit code, joining that sweep would make every consumer which
        /// omits `--pattern` go RED the moment this ratchet drifted. Structural:
        /// reads the working tree via `ls_files()` + `std::fs`, never contacts
        /// jcodemunch or the task DB.
        ///
        /// Scope: `crates/<name>/src/**.rs` + `gui/src-tauri/src/**.rs`, minus the
        /// detector's own crate, `reify-test-support`, `tests/`-segment paths and
        /// `#[cfg(test)]` bodies.
        ///
        /// Reference: `docs/prds/v0_6/eradicate-silent-undef.md` §3 Leg C / §7;
        /// remediation: `docs/notes/diagnostic-severity-policy.md` §3.
        PDiag,
        /// PDOCCOVER — bidirectional registry↔chunk name drift between the
        /// compiler's builtin-name registries and the MCP language-reference
        /// chunks (`crates/reify-mcp/src/tools/chunks/*.md`). ONE detector, two
        /// directions, its finding categories carried as a stable summary prefix
        /// (the kind's [`Kind::token`]), all at
        /// [`Severity::High`](crate::Severity::High):
        ///
        /// - **Omission lane** — a `*_NAMES` registry entry in
        ///   `crates/reify-compiler/src/builtin_families.rs` or
        ///   `crates/reify-builtins/src/geometry_names.rs` that is not documented in any
        ///   chunk, not marked `// pdoccover:allow — <reason>`, and not ledgered
        ///   as a bare-name row → `undocumented-name:`. Ratchet-honesty sibling:
        ///   `stale-allow-entry:` (an allow-marked name that IS documented).
        /// - **Fabrication lane** — a call-shaped name documented in a chunk that
        ///   exists nowhere in the compiler/stdlib sources and is not ledgered as
        ///   a `<chunk path>:<name>` row → `fabricated-name:`.
        /// - Both lanes share `allow-missing-reason:` — a `pdoccover:allow` token
        ///   with a blank reason body confers NO exemption and is itself a finding.
        /// - `stale-baseline-entry:` — a row of the committed ledger
        ///   `crates/reify-audit/pdoccover-baseline.txt` that settles no live debt.
        /// - `census-empty:` / `no-chunks:` — no registry name, or no readable
        ///   chunk: the run's ONLY finding, so a tree PDOCCOVER never read cannot
        ///   report clean.
        ///
        /// **Opt-in only**, like PDIAG: the exit code is the High-severity count,
        /// so a drifting ledger in the no-`--pattern` default sweep would move
        /// every bare `reify-audit` exit code. The hard gate over the committed
        /// ledger is `tests/infra/test_reify_audit_pdoccover.sh`. Structural:
        /// reads the working tree via `ls_files()` + `std::fs`, never contacts
        /// jcodemunch.
        ///
        /// Reference: `docs/prds/v0_6/doc-chunk-truth-enforcement.md` §(b) / leaf γ.
        PDocCover,
        /// PDCHECK — `delivered_checks` dead-path lane: a non-terminal task's
        /// `kind: grep` capability-check row whose pathspec no longer resolves
        /// against the tracked-file set. TWO finding kinds, carried as a stable
        /// summary prefix (the kind's [`Kind::token`]) and split on
        /// the row's `expect` polarity, because both readings of the runner's rc=1
        /// on an empty pathspec are silent but they are opposite defects:
        ///
        /// - `delivered-check-unsatisfiable-path` (**High**) — `expect: present`
        ///   and every path in the row absent. rc=1 reads as FAILED, so every
        ///   dependent blocks forever at `DEP_CAPABILITY_NOT_DELIVERED`.
        /// - `delivered-check-vacuous-absent-path` (**Medium**) — `expect: absent`
        ///   and every path absent. The identical rc=1 reads as PASSED, so the
        ///   check succeeds while asserting nothing.
        ///
        /// Quantified over the WHOLE row: a multi-`paths` row runs as ONE
        /// `git grep -E -e <pattern> <ref> -- <paths...>`, an ANY-match, so one
        /// dead path among live ones leaves the row satisfiable and yields no
        /// finding. Rename-vs-delete changes only the repair hint and is carried as
        /// [`EvidenceRef`](crate::EvidenceRef), not as a third and fourth kind.
        ///
        /// **Opt-in only**, like PDIAG/PDOCCOVER (its `DETECTORS` row in
        /// `src/cli/detectors.rs` has `in_default_sweep: false`): the High
        /// kind moves the process exit code, which is the High-severity count.
        /// Reads the tracked-file listing, the task corpus's
        /// `metadata.delivered_checks`, task statuses through the run's
        /// `StatusSource`, and git history for whether a dead path ever existed;
        /// never contacts jcodemunch.
        ///
        /// Reference: `docs/architecture-audit/f-infra-design.md` §5.
        PDeliveredCheckPath,
        /// PCITE — capability-manifest cite lane: a symbol a
        /// `docs/prds/**/*.capability-manifest.md` row cites as `grep:` evidence
        /// that no tracked source outside `docs/` and markdown contains. Two kinds,
        /// carried as a stable summary prefix (the kind's [`Kind::token`]):
        /// `fabricated-cite:` (one per manifest and name) and
        /// `allow-missing-reason:` (a `pcite:allow` marker with no reason body,
        /// which exempts nothing). Each carries one [`EvidenceRef::FileLine`](crate::EvidenceRef::FileLine):
        /// the manifest line, and the cited symbol for `fabricated-cite:`.
        ///
        /// **Medium only** — report-only and exit-neutral, so the lane cannot gate
        /// even when selected. Opt-in, like PDIAG/PDOCCOVER/PDCHECK. Structural:
        /// reads the working tree via `ls_files()` + `std::fs`, never contacts
        /// jcodemunch. Grammar, oracle and their measured basis: `pcite.rs`.
        PManifestCite,
        /// PPRDSTATUS — PRD status-prose drift. The [`pprdstatus`](crate::pprdstatus) module doc is
        /// the canonical definition of its lanes, inputs and opt-in rationale.
        PPrdStatus,
        /// PLINECITE — stale hard line cites. The [`plinecite`](crate::plinecite) module doc is the
        /// canonical definition.
        PLineCite,
        /// POLDCORE — the old-core hold. The [`poldcore`](crate::poldcore) module doc is the
        /// canonical definition.
        POldCoreHold,
        /// PSPEC — the language-spec conformance suite's anchor cites, spec
        /// coverage and divergence-baseline owners. The [`pspec`](crate::pspec)
        /// module doc is the canonical definition.
        PSpec,
        /// PDROP — INV-PD-1 declared-param-reaches-kernel. The [`pdrop`](crate::pdrop) module
        /// doc is the canonical definition.
        PDrop,
        /// PVAC — the INV-PD-2 result-field vacuity gate. The [`pvac`](crate::pvac) module doc
        /// is the canonical definition.
        PVac,
    }
}

/// What a finding is about, which fixes the subject and the primary evidence
/// its constructor gives it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Locus {
    /// One line of a file: subject the path, first evidence the line.
    Line,
    /// A whole file or directory: subject the path, first evidence the path.
    Path,
    /// A task: subject the task id.
    Task,
    /// The whole run: no subject.
    Run,
}

/// How a finding's summary is rendered from its kind's token and its detail.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Layout {
    /// `"{token}: {detail}"`, or `"{token}: line {n}: {detail}"` when `line`.
    Prefixed { line: bool },
    /// The detail alone.
    Bare,
}

enum_with_all! {
    /// Which of its two forms an unexamined finding takes: one task left
    /// unexamined, or a run that examined no task at all.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub enum UnexaminedScope {
        Task,
        Run,
    }
}

token_kinds! {
    /// PTODO's kinds: four structural, three liveness, two G-allow and three
    /// inverse-lane.
    pub enum PtodoKind {
        Untracked => "untracked",
        MalformedCite => "malformed-cite",
        PhantomTracking => "phantom-tracking",
        BareIgnore => "bare-ignore",
        Orphaned => "orphaned",
        ParkedOnAnchor => "parked-on-anchor",
        UnknownId => "unknown-id",
        GAllowOrphaned => "g-allow-orphaned",
        GAllowUnknownId => "g-allow-unknown-id",
        TaskCitesDeletedPath => "task-cites-deleted-path",
        TaskCitesRenamedPath => "task-cites-renamed-path",
        TaskCitesDeprecatedDir => "task-cites-deprecated-dir",
    }
}

impl PtodoKind {
    /// Whether the kind is one of the G-allow lane's, which resolves the owner
    /// cites of `// G-allow:` lines rather than source markers.
    pub const fn is_g_allow(self) -> bool {
        matches!(self, PtodoKind::GAllowOrphaned | PtodoKind::GAllowUnknownId)
    }
}

token_kinds! {
    /// PDIAG's kinds.
    pub enum PdiagKind {
        Ratchet => "pdiag-ratchet",
        BaselineStale => "pdiag-baseline-stale",
        BaselineUnreadable => "pdiag-baseline-unreadable",
        CensusEmpty => "pdiag-census-empty",
    }
}

token_kinds! {
    /// PDOCCOVER's kinds.
    pub enum PdocCoverKind {
        UndocumentedName => "undocumented-name",
        StaleAllowEntry => "stale-allow-entry",
        FabricatedName => "fabricated-name",
        AllowMissingReason => "allow-missing-reason",
        StaleBaselineEntry => "stale-baseline-entry",
        CensusEmpty => "census-empty",
        NoChunks => "no-chunks",
    }
}

token_kinds! {
    /// PDCHECK's kinds.
    pub enum PdeliveredCheckKind {
        UnsatisfiablePath => "delivered-check-unsatisfiable-path",
        VacuousAbsentPath => "delivered-check-vacuous-absent-path",
    }
}

token_kinds! {
    /// PCITE's kinds.
    pub enum PciteKind {
        FabricatedCite => "fabricated-cite",
        AllowMissingReason => "allow-missing-reason",
    }
}

token_kinds! {
    /// PPRDSTATUS's kinds.
    pub enum PprdStatusKind {
        StaleStatusHeader => "stale-status-header",
        CiteStatusContradiction => "cite-status-contradiction",
    }
}

token_kinds! {
    /// PLINECITE's kinds.
    pub enum PlineCiteKind {
        LineCite => "line-cite",
        AllowMissingReason => "allow-missing-reason",
        StaleBaselineEntry => "stale-baseline-entry",
        ScopeEmpty => "scope-empty",
    }
}

token_kinds! {
    /// POLDCORE's kinds.
    pub enum PoldCoreKind {
        HoldMissed => "hold-missed",
        HoldMissedRegistrationOnly => "hold-missed-registration-only",
        HolderState => "holder-state",
        HoldListInvalid => "hold-list-invalid",
    }
}

token_kinds! {
    /// PSPEC's kinds.
    pub enum PspecKind {
        DanglingAnchorCite => "dangling-anchor-cite",
        TombstonedAnchorCite => "tombstoned-anchor-cite",
        UncoveredAnchor => "uncovered-anchor",
        UnanchoredSections => "unanchored-sections",
        CoverageWaiverInvalid => "coverage-waiver-invalid",
        BaselineOwnerNotLive => "baseline-owner-not-live",
        SpecUnreadable => "spec-unreadable",
    }
}

token_kinds! {
    /// PDROP's kinds: one per contract-C4 failure mode, the live-allowlist
    /// Low, and the coverage-ledger and input kinds.
    pub enum PdropKind {
        ParamInNoSet => "param-in-no-set",
        ParamNotOnStructure => "param-not-on-structure",
        OwnerTerminal => "owner-terminal",
        OwnerParked => "owner-parked",
        OwnerAbsent => "owner-absent",
        SetsOverlap => "sets-overlap",
        AllowlistEntry => "allowlist-entry",
        StructureNotInStdlib => "structure-not-in-stdlib",
        TrampolineNotInStdlib => "trampoline-not-in-stdlib",
        DeclarationUnreadable => "declaration-unreadable",
        DeclarationDuplicated => "declaration-duplicated",
        TrampolineUndeclared => "trampoline-undeclared",
        StaleBaselineEntry => "stale-baseline-entry",
        InputUnreadable => "input-unreadable",
        CensusEmpty => "census-empty",
    }
}

token_kinds! {
    /// PVAC's kinds: one per contract-C4′ failure mode, the live-allowlist
    /// and admitted-registry Lows, and the read-phase and floor kinds.
    pub enum PvacKind {
        FieldInNoSet => "field-in-no-set",
        FieldNotOnStructure => "field-not-on-structure",
        SetsOverlap => "sets-overlap",
        OwnerTerminal => "owner-terminal",
        OwnerParked => "owner-parked",
        OwnerAbsent => "owner-absent",
        AllowlistEntry => "allowlist-entry",
        UndeclaredWrite => "undeclared-write",
        UndeclaredWriteUnowned => "undeclared-write-unowned",
        UndeclaredWriteStale => "undeclared-write-stale",
        ReasonMalformed => "reason-malformed",
        StructureNotInStdlib => "structure-not-in-stdlib",
        DeclarationUnreadable => "declaration-unreadable",
        DeclarationDuplicated => "declaration-duplicated",
        InputUnreadable => "input-unreadable",
        ScanVacuous => "scan-vacuous",
    }
}

/// The kind of a finding: one variant per [`Pattern`], carrying the
/// detector's own kind where a pattern has several, plus
/// [`Kind::Unexamined`], the one variant every pattern shares except those
/// whose own kinds already record an unexamined detector.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    P5PhantomDone,
    P2ConsumerStub,
    P1ProducerOrphan,
    P1TaskUnexamined(UnexaminedScope),
    P5MetadataFilesGitignored,
    PDeadCode,
    PDeadCodeUnexamined,
    PUntested,
    PUntestedUnexamined,
    P5TestsAssertEmpty,
    P5LivePathStranded,
    P5LivePathUnexamined(UnexaminedScope),
    PTodo(PtodoKind),
    PDsSentinel,
    PDiag(PdiagKind),
    PDocCover(PdocCoverKind),
    PDeliveredCheckPath(PdeliveredCheckKind),
    PManifestCite(PciteKind),
    PPrdStatus(PprdStatusKind),
    PLineCite(PlineCiteKind),
    POldCoreHold(PoldCoreKind),
    PSpec(PspecKind),
    PDrop(PdropKind),
    PVac(PvacKind),
    /// This pattern's detector left some or all of its input unexamined:
    /// either the dispatcher could not run it at all (a failed tree
    /// enumeration, High), or a git question it asked went unanswered, so the
    /// items it asked about were not judged (Low). The detail names which,
    /// and the cause. Never of a pattern whose kinds already
    /// [record an unexamined detector](Kind::records_unexamined).
    Unexamined { pattern: Pattern },
}

impl Kind {
    /// Every kind, grouped by pattern in [`Pattern::ALL`] order.
    pub fn all() -> impl Iterator<Item = Kind> {
        Pattern::ALL
            .iter()
            .flat_map(|&pattern| Kind::of_pattern(pattern))
    }

    /// The kinds of `pattern`: its detector's, then [`Kind::Unexamined`]
    /// unless those kinds are themselves records of an unexamined detector,
    /// which nothing dispatches and so nothing can leave unexamined.
    /// Exhaustive over [`Pattern`], so a new pattern cannot be left out of
    /// [`Kind::all`].
    fn of_pattern(pattern: Pattern) -> Vec<Kind> {
        let mut kinds = Kind::of_detector(pattern);
        if !kinds.iter().any(|kind| kind.records_unexamined()) {
            kinds.push(Kind::Unexamined { pattern });
        }
        kinds
    }

    /// Whether a finding of this kind records that a detector examined
    /// nothing, rather than something it found.
    const fn records_unexamined(self) -> bool {
        match self {
            Kind::P1TaskUnexamined(_)
            | Kind::P5LivePathUnexamined(_)
            | Kind::PDeadCodeUnexamined
            | Kind::PUntestedUnexamined
            | Kind::Unexamined { .. } => true,
            Kind::P5PhantomDone
            | Kind::P2ConsumerStub
            | Kind::P1ProducerOrphan
            | Kind::P5MetadataFilesGitignored
            | Kind::PDeadCode
            | Kind::PUntested
            | Kind::P5TestsAssertEmpty
            | Kind::P5LivePathStranded
            | Kind::PTodo(_)
            | Kind::PDsSentinel
            | Kind::PDiag(_)
            | Kind::PDocCover(_)
            | Kind::PDeliveredCheckPath(_)
            | Kind::PManifestCite(_)
            | Kind::PPrdStatus(_)
            | Kind::PLineCite(_)
            | Kind::POldCoreHold(_)
            | Kind::PSpec(_)
            | Kind::PDrop(_)
            | Kind::PVac(_) => false,
        }
    }

    /// The kinds `pattern`'s detector emits.
    fn of_detector(pattern: Pattern) -> Vec<Kind> {
        fn each<T: Copy>(all: &[T], wrap: fn(T) -> Kind) -> Vec<Kind> {
            all.iter().copied().map(wrap).collect()
        }
        match pattern {
            Pattern::P5PhantomDone => vec![Kind::P5PhantomDone],
            Pattern::P2ConsumerStub => vec![Kind::P2ConsumerStub],
            Pattern::P1ProducerOrphan => vec![Kind::P1ProducerOrphan],
            Pattern::P1TaskUnexamined => each(UnexaminedScope::ALL, Kind::P1TaskUnexamined),
            Pattern::P5MetadataFilesGitignored => vec![Kind::P5MetadataFilesGitignored],
            Pattern::PDeadCode => vec![Kind::PDeadCode],
            Pattern::PDeadCodeUnexamined => vec![Kind::PDeadCodeUnexamined],
            Pattern::PUntested => vec![Kind::PUntested],
            Pattern::PUntestedUnexamined => vec![Kind::PUntestedUnexamined],
            Pattern::P5TestsAssertEmpty => vec![Kind::P5TestsAssertEmpty],
            Pattern::P5LivePathStranded => vec![Kind::P5LivePathStranded],
            Pattern::P5LivePathUnexamined => each(UnexaminedScope::ALL, Kind::P5LivePathUnexamined),
            Pattern::PTodo => each(PtodoKind::ALL, Kind::PTodo),
            Pattern::PDsSentinel => vec![Kind::PDsSentinel],
            Pattern::PDiag => each(PdiagKind::ALL, Kind::PDiag),
            Pattern::PDocCover => each(PdocCoverKind::ALL, Kind::PDocCover),
            Pattern::PDeliveredCheckPath => {
                each(PdeliveredCheckKind::ALL, Kind::PDeliveredCheckPath)
            }
            Pattern::PManifestCite => each(PciteKind::ALL, Kind::PManifestCite),
            Pattern::PPrdStatus => each(PprdStatusKind::ALL, Kind::PPrdStatus),
            Pattern::PLineCite => each(PlineCiteKind::ALL, Kind::PLineCite),
            Pattern::POldCoreHold => each(PoldCoreKind::ALL, Kind::POldCoreHold),
            Pattern::PSpec => each(PspecKind::ALL, Kind::PSpec),
            Pattern::PDrop => each(PdropKind::ALL, Kind::PDrop),
            Pattern::PVac => each(PvacKind::ALL, Kind::PVac),
        }
    }

    pub const fn pattern(self) -> Pattern {
        match self {
            Kind::P5PhantomDone => Pattern::P5PhantomDone,
            Kind::P2ConsumerStub => Pattern::P2ConsumerStub,
            Kind::P1ProducerOrphan => Pattern::P1ProducerOrphan,
            Kind::P1TaskUnexamined(_) => Pattern::P1TaskUnexamined,
            Kind::P5MetadataFilesGitignored => Pattern::P5MetadataFilesGitignored,
            Kind::PDeadCode => Pattern::PDeadCode,
            Kind::PDeadCodeUnexamined => Pattern::PDeadCodeUnexamined,
            Kind::PUntested => Pattern::PUntested,
            Kind::PUntestedUnexamined => Pattern::PUntestedUnexamined,
            Kind::P5TestsAssertEmpty => Pattern::P5TestsAssertEmpty,
            Kind::P5LivePathStranded => Pattern::P5LivePathStranded,
            Kind::P5LivePathUnexamined(_) => Pattern::P5LivePathUnexamined,
            Kind::PTodo(_) => Pattern::PTodo,
            Kind::PDsSentinel => Pattern::PDsSentinel,
            Kind::PDiag(_) => Pattern::PDiag,
            Kind::PDocCover(_) => Pattern::PDocCover,
            Kind::PDeliveredCheckPath(_) => Pattern::PDeliveredCheckPath,
            Kind::PManifestCite(_) => Pattern::PManifestCite,
            Kind::PPrdStatus(_) => Pattern::PPrdStatus,
            Kind::PLineCite(_) => Pattern::PLineCite,
            Kind::POldCoreHold(_) => Pattern::POldCoreHold,
            Kind::PSpec(_) => Pattern::PSpec,
            Kind::PDrop(_) => Pattern::PDrop,
            Kind::PVac(_) => Pattern::PVac,
            Kind::Unexamined { pattern } => pattern,
        }
    }

    /// The kind's token: the prefix of a Prefixed summary, and the kind's
    /// name on the wire for a Bare one.
    pub const fn token(self) -> &'static str {
        match self {
            Kind::P5PhantomDone => "phantom-done",
            Kind::P2ConsumerStub => "consumer-stub",
            Kind::P1ProducerOrphan => "producer-orphan",
            Kind::P1TaskUnexamined(_) => "task-unexamined",
            Kind::P5MetadataFilesGitignored => "metadata-files-gitignored",
            Kind::PDeadCode => "dead-code",
            Kind::PDeadCodeUnexamined => "dead-code-unexamined",
            Kind::PUntested => "untested",
            Kind::PUntestedUnexamined => "untested-unexamined",
            Kind::P5TestsAssertEmpty => "tests-assert-empty",
            Kind::P5LivePathStranded => "live-path-stranded",
            Kind::P5LivePathUnexamined(_) => "live-path-unexamined",
            Kind::PTodo(kind) => kind.token(),
            Kind::PDsSentinel => "ds-sentinel",
            Kind::PDiag(kind) => kind.token(),
            Kind::PDocCover(kind) => kind.token(),
            Kind::PDeliveredCheckPath(kind) => kind.token(),
            Kind::PManifestCite(kind) => kind.token(),
            Kind::PPrdStatus(kind) => kind.token(),
            Kind::PLineCite(kind) => kind.token(),
            Kind::POldCoreHold(kind) => kind.token(),
            Kind::PSpec(kind) => kind.token(),
            Kind::PDrop(kind) => kind.token(),
            Kind::PVac(kind) => kind.token(),
            Kind::Unexamined { .. } => "unexamined",
        }
    }

    pub const fn locus(self) -> Locus {
        use Locus::{Line, Path, Run, Task};
        match self {
            Kind::P5PhantomDone
            | Kind::P2ConsumerStub
            | Kind::P1ProducerOrphan
            | Kind::P5MetadataFilesGitignored
            | Kind::P5TestsAssertEmpty
            | Kind::P5LivePathStranded => Task,
            Kind::P1TaskUnexamined(scope) | Kind::P5LivePathUnexamined(scope) => match scope {
                UnexaminedScope::Task => Task,
                UnexaminedScope::Run => Run,
            },
            Kind::PDeadCodeUnexamined
            | Kind::PUntestedUnexamined
            | Kind::Unexamined { .. } => Run,
            Kind::PDeadCode | Kind::PUntested | Kind::PDsSentinel => Line,
            Kind::PTodo(kind) => match kind {
                PtodoKind::Untracked
                | PtodoKind::MalformedCite
                | PtodoKind::PhantomTracking
                | PtodoKind::BareIgnore
                | PtodoKind::Orphaned
                | PtodoKind::ParkedOnAnchor
                | PtodoKind::UnknownId
                | PtodoKind::GAllowOrphaned
                | PtodoKind::GAllowUnknownId => Line,
                PtodoKind::TaskCitesDeletedPath
                | PtodoKind::TaskCitesRenamedPath
                | PtodoKind::TaskCitesDeprecatedDir => Task,
            },
            Kind::PDiag(
                PdiagKind::Ratchet
                | PdiagKind::BaselineStale
                | PdiagKind::BaselineUnreadable
                | PdiagKind::CensusEmpty,
            ) => Path,
            Kind::PDocCover(
                PdocCoverKind::UndocumentedName
                | PdocCoverKind::StaleAllowEntry
                | PdocCoverKind::FabricatedName
                | PdocCoverKind::AllowMissingReason
                | PdocCoverKind::StaleBaselineEntry
                | PdocCoverKind::CensusEmpty
                | PdocCoverKind::NoChunks,
            ) => Path,
            Kind::PDeliveredCheckPath(
                PdeliveredCheckKind::UnsatisfiablePath | PdeliveredCheckKind::VacuousAbsentPath,
            ) => Task,
            Kind::PManifestCite(PciteKind::FabricatedCite | PciteKind::AllowMissingReason) => Line,
            Kind::PPrdStatus(kind) => match kind {
                PprdStatusKind::StaleStatusHeader => Path,
                PprdStatusKind::CiteStatusContradiction => Line,
            },
            Kind::PLineCite(kind) => match kind {
                PlineCiteKind::LineCite | PlineCiteKind::AllowMissingReason => Line,
                PlineCiteKind::StaleBaselineEntry | PlineCiteKind::ScopeEmpty => Path,
            },
            Kind::POldCoreHold(kind) => match kind {
                PoldCoreKind::HoldMissed
                | PoldCoreKind::HoldMissedRegistrationOnly
                | PoldCoreKind::HolderState => Task,
                PoldCoreKind::HoldListInvalid => Path,
            },
            Kind::PSpec(kind) => match kind {
                PspecKind::DanglingAnchorCite
                | PspecKind::TombstonedAnchorCite
                | PspecKind::UncoveredAnchor
                | PspecKind::BaselineOwnerNotLive => Line,
                PspecKind::UnanchoredSections
                | PspecKind::CoverageWaiverInvalid
                | PspecKind::SpecUnreadable => Path,
            },
            Kind::PDrop(kind) => match kind {
                PdropKind::ParamInNoSet
                | PdropKind::ParamNotOnStructure
                | PdropKind::OwnerTerminal
                | PdropKind::OwnerParked
                | PdropKind::OwnerAbsent
                | PdropKind::SetsOverlap
                | PdropKind::AllowlistEntry
                | PdropKind::StructureNotInStdlib
                | PdropKind::TrampolineNotInStdlib
                | PdropKind::DeclarationUnreadable
                | PdropKind::DeclarationDuplicated
                | PdropKind::TrampolineUndeclared => Line,
                PdropKind::StaleBaselineEntry
                | PdropKind::InputUnreadable
                | PdropKind::CensusEmpty => Path,
            },
            Kind::PVac(kind) => match kind {
                PvacKind::FieldInNoSet
                | PvacKind::FieldNotOnStructure
                | PvacKind::SetsOverlap
                | PvacKind::OwnerTerminal
                | PvacKind::OwnerParked
                | PvacKind::OwnerAbsent
                | PvacKind::AllowlistEntry
                | PvacKind::UndeclaredWrite
                | PvacKind::UndeclaredWriteUnowned
                | PvacKind::UndeclaredWriteStale
                | PvacKind::ReasonMalformed
                | PvacKind::StructureNotInStdlib
                | PvacKind::DeclarationUnreadable
                | PvacKind::DeclarationDuplicated => Line,
                PvacKind::InputUnreadable => Path,
                PvacKind::ScanVacuous => Run,
            },
        }
    }

    pub const fn layout(self) -> Layout {
        const PREFIXED: Layout = Layout::Prefixed { line: false };
        const PREFIXED_LINE: Layout = Layout::Prefixed { line: true };
        match self {
            Kind::P5PhantomDone
            | Kind::P2ConsumerStub
            | Kind::P5MetadataFilesGitignored
            | Kind::P5TestsAssertEmpty
            | Kind::P5LivePathStranded
            | Kind::PDeadCode
            | Kind::PUntested => Layout::Bare,
            Kind::P1ProducerOrphan
            | Kind::P1TaskUnexamined(_)
            | Kind::P5LivePathUnexamined(_)
            | Kind::PDeadCodeUnexamined
            | Kind::PUntestedUnexamined
            | Kind::PDiag(_)
            | Kind::PDocCover(_)
            | Kind::PDeliveredCheckPath(_)
            | Kind::PManifestCite(_)
            | Kind::PPrdStatus(_)
            | Kind::PLineCite(_)
            | Kind::POldCoreHold(_)
            | Kind::PSpec(_)
            | Kind::Unexamined { .. } => PREFIXED,
            Kind::PDsSentinel => PREFIXED_LINE,
            Kind::PTodo(_) | Kind::PDrop(_) | Kind::PVac(_) => Layout::Prefixed {
                line: matches!(self.locus(), Locus::Line),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{HashMap, HashSet};

    const PREFIXED: Layout = Layout::Prefixed { line: false };
    const PREFIXED_LINE: Layout = Layout::Prefixed { line: true };

    /// Every kind with its expected `(pattern, token, locus, layout)`. The
    /// tokens are the summary prefixes the detectors emit, byte for byte.
    fn table() -> Vec<(Kind, Pattern, &'static str, Locus, Layout)> {
        let mut rows = detector_rows();
        rows.extend(
            Pattern::ALL
                .iter()
                .filter(|pattern| !UNEXAMINED_RECORD_PATTERNS.contains(pattern))
                .map(|&pattern| {
                    (
                        Kind::Unexamined { pattern },
                        pattern,
                        "unexamined",
                        Locus::Run,
                        PREFIXED,
                    )
                }),
        );
        rows
    }

    /// The patterns whose own kinds record an unexamined detector, so no
    /// [`Kind::Unexamined`] row exists for them.
    const UNEXAMINED_RECORD_PATTERNS: [Pattern; 4] = [
        Pattern::P1TaskUnexamined,
        Pattern::P5LivePathUnexamined,
        Pattern::PDeadCodeUnexamined,
        Pattern::PUntestedUnexamined,
    ];

    /// [`table`]'s rows a detector emits: all but the dispatcher's
    /// [`Kind::Unexamined`] row of each pattern.
    fn detector_rows() -> Vec<(Kind, Pattern, &'static str, Locus, Layout)> {
        use Locus::{Line, Path, Run, Task};
        use Pattern as P;
        vec![
            (
                Kind::PTodo(PtodoKind::Untracked),
                P::PTodo,
                "untracked",
                Line,
                PREFIXED_LINE,
            ),
            (
                Kind::PTodo(PtodoKind::MalformedCite),
                P::PTodo,
                "malformed-cite",
                Line,
                PREFIXED_LINE,
            ),
            (
                Kind::PTodo(PtodoKind::PhantomTracking),
                P::PTodo,
                "phantom-tracking",
                Line,
                PREFIXED_LINE,
            ),
            (
                Kind::PTodo(PtodoKind::BareIgnore),
                P::PTodo,
                "bare-ignore",
                Line,
                PREFIXED_LINE,
            ),
            (
                Kind::PTodo(PtodoKind::Orphaned),
                P::PTodo,
                "orphaned",
                Line,
                PREFIXED_LINE,
            ),
            (
                Kind::PTodo(PtodoKind::ParkedOnAnchor),
                P::PTodo,
                "parked-on-anchor",
                Line,
                PREFIXED_LINE,
            ),
            (
                Kind::PTodo(PtodoKind::UnknownId),
                P::PTodo,
                "unknown-id",
                Line,
                PREFIXED_LINE,
            ),
            (
                Kind::PTodo(PtodoKind::GAllowOrphaned),
                P::PTodo,
                "g-allow-orphaned",
                Line,
                PREFIXED_LINE,
            ),
            (
                Kind::PTodo(PtodoKind::GAllowUnknownId),
                P::PTodo,
                "g-allow-unknown-id",
                Line,
                PREFIXED_LINE,
            ),
            (
                Kind::PTodo(PtodoKind::TaskCitesDeletedPath),
                P::PTodo,
                "task-cites-deleted-path",
                Task,
                PREFIXED,
            ),
            (
                Kind::PTodo(PtodoKind::TaskCitesRenamedPath),
                P::PTodo,
                "task-cites-renamed-path",
                Task,
                PREFIXED,
            ),
            (
                Kind::PTodo(PtodoKind::TaskCitesDeprecatedDir),
                P::PTodo,
                "task-cites-deprecated-dir",
                Task,
                PREFIXED,
            ),
            (
                Kind::PDsSentinel,
                P::PDsSentinel,
                "ds-sentinel",
                Line,
                PREFIXED_LINE,
            ),
            (
                Kind::PDiag(PdiagKind::Ratchet),
                P::PDiag,
                "pdiag-ratchet",
                Path,
                PREFIXED,
            ),
            (
                Kind::PDiag(PdiagKind::BaselineStale),
                P::PDiag,
                "pdiag-baseline-stale",
                Path,
                PREFIXED,
            ),
            (
                Kind::PDiag(PdiagKind::BaselineUnreadable),
                P::PDiag,
                "pdiag-baseline-unreadable",
                Path,
                PREFIXED,
            ),
            (
                Kind::PDiag(PdiagKind::CensusEmpty),
                P::PDiag,
                "pdiag-census-empty",
                Path,
                PREFIXED,
            ),
            (
                Kind::PDocCover(PdocCoverKind::UndocumentedName),
                P::PDocCover,
                "undocumented-name",
                Path,
                PREFIXED,
            ),
            (
                Kind::PDocCover(PdocCoverKind::StaleAllowEntry),
                P::PDocCover,
                "stale-allow-entry",
                Path,
                PREFIXED,
            ),
            (
                Kind::PDocCover(PdocCoverKind::FabricatedName),
                P::PDocCover,
                "fabricated-name",
                Path,
                PREFIXED,
            ),
            (
                Kind::PDocCover(PdocCoverKind::AllowMissingReason),
                P::PDocCover,
                "allow-missing-reason",
                Path,
                PREFIXED,
            ),
            (
                Kind::PDocCover(PdocCoverKind::StaleBaselineEntry),
                P::PDocCover,
                "stale-baseline-entry",
                Path,
                PREFIXED,
            ),
            (
                Kind::PDocCover(PdocCoverKind::CensusEmpty),
                P::PDocCover,
                "census-empty",
                Path,
                PREFIXED,
            ),
            (
                Kind::PDocCover(PdocCoverKind::NoChunks),
                P::PDocCover,
                "no-chunks",
                Path,
                PREFIXED,
            ),
            (
                Kind::PDeliveredCheckPath(PdeliveredCheckKind::UnsatisfiablePath),
                P::PDeliveredCheckPath,
                "delivered-check-unsatisfiable-path",
                Task,
                PREFIXED,
            ),
            (
                Kind::PDeliveredCheckPath(PdeliveredCheckKind::VacuousAbsentPath),
                P::PDeliveredCheckPath,
                "delivered-check-vacuous-absent-path",
                Task,
                PREFIXED,
            ),
            (
                Kind::PManifestCite(PciteKind::FabricatedCite),
                P::PManifestCite,
                "fabricated-cite",
                Line,
                PREFIXED,
            ),
            (
                Kind::PManifestCite(PciteKind::AllowMissingReason),
                P::PManifestCite,
                "allow-missing-reason",
                Line,
                PREFIXED,
            ),
            (
                Kind::PPrdStatus(PprdStatusKind::StaleStatusHeader),
                P::PPrdStatus,
                "stale-status-header",
                Path,
                PREFIXED,
            ),
            (
                Kind::PPrdStatus(PprdStatusKind::CiteStatusContradiction),
                P::PPrdStatus,
                "cite-status-contradiction",
                Line,
                PREFIXED,
            ),
            (
                Kind::PLineCite(PlineCiteKind::LineCite),
                P::PLineCite,
                "line-cite",
                Line,
                PREFIXED,
            ),
            (
                Kind::PLineCite(PlineCiteKind::AllowMissingReason),
                P::PLineCite,
                "allow-missing-reason",
                Line,
                PREFIXED,
            ),
            (
                Kind::PLineCite(PlineCiteKind::StaleBaselineEntry),
                P::PLineCite,
                "stale-baseline-entry",
                Path,
                PREFIXED,
            ),
            (
                Kind::PLineCite(PlineCiteKind::ScopeEmpty),
                P::PLineCite,
                "scope-empty",
                Path,
                PREFIXED,
            ),
            (
                Kind::POldCoreHold(PoldCoreKind::HoldMissed),
                P::POldCoreHold,
                "hold-missed",
                Task,
                PREFIXED,
            ),
            (
                Kind::POldCoreHold(PoldCoreKind::HoldMissedRegistrationOnly),
                P::POldCoreHold,
                "hold-missed-registration-only",
                Task,
                PREFIXED,
            ),
            (
                Kind::POldCoreHold(PoldCoreKind::HolderState),
                P::POldCoreHold,
                "holder-state",
                Task,
                PREFIXED,
            ),
            (
                Kind::POldCoreHold(PoldCoreKind::HoldListInvalid),
                P::POldCoreHold,
                "hold-list-invalid",
                Path,
                PREFIXED,
            ),
            (
                Kind::PSpec(PspecKind::DanglingAnchorCite),
                P::PSpec,
                "dangling-anchor-cite",
                Line,
                PREFIXED,
            ),
            (
                Kind::PSpec(PspecKind::TombstonedAnchorCite),
                P::PSpec,
                "tombstoned-anchor-cite",
                Line,
                PREFIXED,
            ),
            (
                Kind::PSpec(PspecKind::UncoveredAnchor),
                P::PSpec,
                "uncovered-anchor",
                Line,
                PREFIXED,
            ),
            (
                Kind::PSpec(PspecKind::UnanchoredSections),
                P::PSpec,
                "unanchored-sections",
                Path,
                PREFIXED,
            ),
            (
                Kind::PSpec(PspecKind::CoverageWaiverInvalid),
                P::PSpec,
                "coverage-waiver-invalid",
                Path,
                PREFIXED,
            ),
            (
                Kind::PSpec(PspecKind::BaselineOwnerNotLive),
                P::PSpec,
                "baseline-owner-not-live",
                Line,
                PREFIXED,
            ),
            (
                Kind::PSpec(PspecKind::SpecUnreadable),
                P::PSpec,
                "spec-unreadable",
                Path,
                PREFIXED,
            ),
            (
                Kind::PDrop(PdropKind::ParamInNoSet),
                P::PDrop,
                "param-in-no-set",
                Line,
                PREFIXED_LINE,
            ),
            (
                Kind::PDrop(PdropKind::ParamNotOnStructure),
                P::PDrop,
                "param-not-on-structure",
                Line,
                PREFIXED_LINE,
            ),
            (
                Kind::PDrop(PdropKind::OwnerTerminal),
                P::PDrop,
                "owner-terminal",
                Line,
                PREFIXED_LINE,
            ),
            (
                Kind::PDrop(PdropKind::OwnerParked),
                P::PDrop,
                "owner-parked",
                Line,
                PREFIXED_LINE,
            ),
            (
                Kind::PDrop(PdropKind::OwnerAbsent),
                P::PDrop,
                "owner-absent",
                Line,
                PREFIXED_LINE,
            ),
            (
                Kind::PDrop(PdropKind::SetsOverlap),
                P::PDrop,
                "sets-overlap",
                Line,
                PREFIXED_LINE,
            ),
            (
                Kind::PDrop(PdropKind::AllowlistEntry),
                P::PDrop,
                "allowlist-entry",
                Line,
                PREFIXED_LINE,
            ),
            (
                Kind::PDrop(PdropKind::StructureNotInStdlib),
                P::PDrop,
                "structure-not-in-stdlib",
                Line,
                PREFIXED_LINE,
            ),
            (
                Kind::PDrop(PdropKind::TrampolineNotInStdlib),
                P::PDrop,
                "trampoline-not-in-stdlib",
                Line,
                PREFIXED_LINE,
            ),
            (
                Kind::PDrop(PdropKind::DeclarationUnreadable),
                P::PDrop,
                "declaration-unreadable",
                Line,
                PREFIXED_LINE,
            ),
            (
                Kind::PDrop(PdropKind::DeclarationDuplicated),
                P::PDrop,
                "declaration-duplicated",
                Line,
                PREFIXED_LINE,
            ),
            (
                Kind::PDrop(PdropKind::TrampolineUndeclared),
                P::PDrop,
                "trampoline-undeclared",
                Line,
                PREFIXED_LINE,
            ),
            (
                Kind::PDrop(PdropKind::StaleBaselineEntry),
                P::PDrop,
                "stale-baseline-entry",
                Path,
                PREFIXED,
            ),
            (
                Kind::PDrop(PdropKind::InputUnreadable),
                P::PDrop,
                "input-unreadable",
                Path,
                PREFIXED,
            ),
            (
                Kind::PDrop(PdropKind::CensusEmpty),
                P::PDrop,
                "census-empty",
                Path,
                PREFIXED,
            ),
            (
                Kind::PVac(PvacKind::FieldInNoSet),
                P::PVac,
                "field-in-no-set",
                Line,
                PREFIXED_LINE,
            ),
            (
                Kind::PVac(PvacKind::FieldNotOnStructure),
                P::PVac,
                "field-not-on-structure",
                Line,
                PREFIXED_LINE,
            ),
            (
                Kind::PVac(PvacKind::SetsOverlap),
                P::PVac,
                "sets-overlap",
                Line,
                PREFIXED_LINE,
            ),
            (
                Kind::PVac(PvacKind::OwnerTerminal),
                P::PVac,
                "owner-terminal",
                Line,
                PREFIXED_LINE,
            ),
            (
                Kind::PVac(PvacKind::OwnerParked),
                P::PVac,
                "owner-parked",
                Line,
                PREFIXED_LINE,
            ),
            (
                Kind::PVac(PvacKind::OwnerAbsent),
                P::PVac,
                "owner-absent",
                Line,
                PREFIXED_LINE,
            ),
            (
                Kind::PVac(PvacKind::AllowlistEntry),
                P::PVac,
                "allowlist-entry",
                Line,
                PREFIXED_LINE,
            ),
            (
                Kind::PVac(PvacKind::UndeclaredWrite),
                P::PVac,
                "undeclared-write",
                Line,
                PREFIXED_LINE,
            ),
            (
                Kind::PVac(PvacKind::UndeclaredWriteUnowned),
                P::PVac,
                "undeclared-write-unowned",
                Line,
                PREFIXED_LINE,
            ),
            (
                Kind::PVac(PvacKind::UndeclaredWriteStale),
                P::PVac,
                "undeclared-write-stale",
                Line,
                PREFIXED_LINE,
            ),
            (
                Kind::PVac(PvacKind::ReasonMalformed),
                P::PVac,
                "reason-malformed",
                Line,
                PREFIXED_LINE,
            ),
            (
                Kind::PVac(PvacKind::StructureNotInStdlib),
                P::PVac,
                "structure-not-in-stdlib",
                Line,
                PREFIXED_LINE,
            ),
            (
                Kind::PVac(PvacKind::DeclarationUnreadable),
                P::PVac,
                "declaration-unreadable",
                Line,
                PREFIXED_LINE,
            ),
            (
                Kind::PVac(PvacKind::DeclarationDuplicated),
                P::PVac,
                "declaration-duplicated",
                Line,
                PREFIXED_LINE,
            ),
            (
                Kind::PVac(PvacKind::InputUnreadable),
                P::PVac,
                "input-unreadable",
                Path,
                PREFIXED,
            ),
            (
                Kind::PVac(PvacKind::ScanVacuous),
                P::PVac,
                "scan-vacuous",
                Run,
                PREFIXED,
            ),
            (
                Kind::P1ProducerOrphan,
                P::P1ProducerOrphan,
                "producer-orphan",
                Task,
                PREFIXED,
            ),
            (
                Kind::P1TaskUnexamined(UnexaminedScope::Task),
                P::P1TaskUnexamined,
                "task-unexamined",
                Task,
                PREFIXED,
            ),
            (
                Kind::P1TaskUnexamined(UnexaminedScope::Run),
                P::P1TaskUnexamined,
                "task-unexamined",
                Run,
                PREFIXED,
            ),
            (
                Kind::P5LivePathUnexamined(UnexaminedScope::Task),
                P::P5LivePathUnexamined,
                "live-path-unexamined",
                Task,
                PREFIXED,
            ),
            (
                Kind::P5LivePathUnexamined(UnexaminedScope::Run),
                P::P5LivePathUnexamined,
                "live-path-unexamined",
                Run,
                PREFIXED,
            ),
            (
                Kind::PDeadCodeUnexamined,
                P::PDeadCodeUnexamined,
                "dead-code-unexamined",
                Run,
                PREFIXED,
            ),
            (
                Kind::PUntestedUnexamined,
                P::PUntestedUnexamined,
                "untested-unexamined",
                Run,
                PREFIXED,
            ),
            (
                Kind::P2ConsumerStub,
                P::P2ConsumerStub,
                "consumer-stub",
                Task,
                Layout::Bare,
            ),
            (
                Kind::P5PhantomDone,
                P::P5PhantomDone,
                "phantom-done",
                Task,
                Layout::Bare,
            ),
            (
                Kind::P5MetadataFilesGitignored,
                P::P5MetadataFilesGitignored,
                "metadata-files-gitignored",
                Task,
                Layout::Bare,
            ),
            (
                Kind::P5TestsAssertEmpty,
                P::P5TestsAssertEmpty,
                "tests-assert-empty",
                Task,
                Layout::Bare,
            ),
            (
                Kind::P5LivePathStranded,
                P::P5LivePathStranded,
                "live-path-stranded",
                Task,
                Layout::Bare,
            ),
            (
                Kind::PDeadCode,
                P::PDeadCode,
                "dead-code",
                Line,
                Layout::Bare,
            ),
            (
                Kind::PUntested,
                P::PUntested,
                "untested",
                Line,
                Layout::Bare,
            ),
        ]
    }

    #[test]
    fn every_kind_has_its_pattern_token_locus_and_layout() {
        for (kind, pattern, token, locus, layout) in table() {
            assert_eq!(
                (kind.pattern(), kind.token(), kind.locus(), kind.layout()),
                (pattern, token, locus, layout),
                "{kind:?}",
            );
        }
    }

    #[test]
    fn all_yields_exactly_the_tables_kinds() {
        let all: Vec<Kind> = Kind::all().collect();
        let all_set: HashSet<Kind> = all.iter().copied().collect();
        assert_eq!(all.len(), all_set.len(), "Kind::all() repeats a kind");
        let table_set: HashSet<Kind> = table().into_iter().map(|row| row.0).collect();
        assert_eq!(all_set, table_set);
    }

    /// Each detector's `ALL` is exactly the kinds of its own pattern.
    #[test]
    fn each_detector_all_is_exactly_its_own_rows() {
        fn rows_of(pattern: Pattern) -> HashSet<Kind> {
            detector_rows()
                .into_iter()
                .filter(|row| row.1 == pattern)
                .map(|row| row.0)
                .collect()
        }
        fn set<T: Copy>(all: &[T], wrap: fn(T) -> Kind) -> HashSet<Kind> {
            all.iter().copied().map(wrap).collect()
        }
        assert_eq!(set(PtodoKind::ALL, Kind::PTodo), rows_of(Pattern::PTodo));
        assert_eq!(set(PdiagKind::ALL, Kind::PDiag), rows_of(Pattern::PDiag));
        assert_eq!(
            set(PdocCoverKind::ALL, Kind::PDocCover),
            rows_of(Pattern::PDocCover)
        );
        assert_eq!(
            set(PdeliveredCheckKind::ALL, Kind::PDeliveredCheckPath),
            rows_of(Pattern::PDeliveredCheckPath),
        );
        assert_eq!(
            set(PciteKind::ALL, Kind::PManifestCite),
            rows_of(Pattern::PManifestCite)
        );
        assert_eq!(
            set(PprdStatusKind::ALL, Kind::PPrdStatus),
            rows_of(Pattern::PPrdStatus)
        );
        assert_eq!(
            set(PlineCiteKind::ALL, Kind::PLineCite),
            rows_of(Pattern::PLineCite)
        );
        assert_eq!(
            set(PoldCoreKind::ALL, Kind::POldCoreHold),
            rows_of(Pattern::POldCoreHold)
        );
        assert_eq!(set(PspecKind::ALL, Kind::PSpec), rows_of(Pattern::PSpec));
        assert_eq!(set(PdropKind::ALL, Kind::PDrop), rows_of(Pattern::PDrop));
        assert_eq!(set(PvacKind::ALL, Kind::PVac), rows_of(Pattern::PVac));
        assert_eq!(
            set(UnexaminedScope::ALL, Kind::P1TaskUnexamined),
            rows_of(Pattern::P1TaskUnexamined),
        );
        assert_eq!(
            set(UnexaminedScope::ALL, Kind::P5LivePathUnexamined),
            rows_of(Pattern::P5LivePathUnexamined),
        );
        assert_eq!(PtodoKind::ALL.len(), 12);
    }

    #[test]
    fn every_pattern_is_the_pattern_of_some_kind() {
        let covered: HashSet<Pattern> = Kind::all().map(Kind::pattern).collect();
        for pattern in Pattern::ALL {
            assert!(covered.contains(pattern), "no Kind has pattern {pattern:?}");
        }
        assert_eq!(Pattern::ALL.len(), 24);
    }

    /// A summary numbers its line only when the finding is about a line.
    #[test]
    fn a_line_numbered_layout_belongs_to_a_line_kind() {
        for kind in Kind::all() {
            if kind.layout() == (Layout::Prefixed { line: true }) {
                assert_eq!(kind.locus(), Locus::Line, "{kind:?}");
            }
        }
    }

    /// `(pattern, token, locus)` identifies a kind. `(pattern, token)` alone
    /// is shared only by the two scopes of each unexamined pattern.
    #[test]
    fn pattern_token_and_locus_identify_a_kind() {
        let mut by_triple: HashMap<(Pattern, &str, Locus), Kind> = HashMap::new();
        let mut by_pair: HashMap<(Pattern, &str), Vec<Kind>> = HashMap::new();
        for kind in Kind::all() {
            if let Some(other) =
                by_triple.insert((kind.pattern(), kind.token(), kind.locus()), kind)
            {
                panic!("{kind:?} and {other:?} share (pattern, token, locus)");
            }
            by_pair
                .entry((kind.pattern(), kind.token()))
                .or_default()
                .push(kind);
        }
        let shared: HashSet<Vec<Kind>> = by_pair
            .into_values()
            .filter(|kinds| kinds.len() > 1)
            .collect();
        let expected: HashSet<Vec<Kind>> = [Kind::P1TaskUnexamined, Kind::P5LivePathUnexamined]
            .into_iter()
            .map(|wrap| UnexaminedScope::ALL.iter().copied().map(wrap).collect())
            .collect();
        assert_eq!(shared, expected);
    }

    #[test]
    fn the_g_allow_kinds_are_the_two_owner_cite_kinds() {
        let g_allow: Vec<PtodoKind> = PtodoKind::ALL
            .iter()
            .copied()
            .filter(|kind| kind.is_g_allow())
            .collect();
        assert_eq!(
            g_allow,
            [PtodoKind::GAllowOrphaned, PtodoKind::GAllowUnknownId]
        );
    }
}
