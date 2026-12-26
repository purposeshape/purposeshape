# Audit Modes

Four invocation modes; the section numbers are kept, so there is no §3. All modes write a per-run JSON artifact; `--format markdown` adds a fenced markdown report on top.

> All argv paths use `$REPO_ROOT/` — see `references/cli-invocation.md` §1 for the pre-flight that resolves it.
>
> `reify-audit` loads the task corpus itself, live from fused-memory, so
> there is no setup step before these argvs. The stderr capture, cleanup and
> optional `--fused-memory-url` live in `references/cli-invocation.md` §2;
> the per-mode argvs below show only what differs between modes.

---

## §1 Default mode (whole-corpus sweep)

**When to use:** Routine periodic sweep — no specific task in mind.

**Argv produced** (stderr captured per `cli-invocation.md` §2):

```bash
reify-audit \
  --runs-db    "$REPO_ROOT/data/orchestrator/runs.db" \
  --project-root "$REPO_ROOT"
```

**Scope object in per-run JSON:**

```json
{ "corpus": "all" }
```

**Detectors run:** every default-sweep detector (`references/severity-routing.md` §0), no `--pattern` restriction.

---

## §2 Spot-check mode (`--task <id>`)

**When to use:** User says `/audit --task 3242` or wants to audit a specific task.

**Argv produced** (stderr captured per `cli-invocation.md` §2):

```bash
reify-audit \
  --task <id> \
  --runs-db    "$REPO_ROOT/data/orchestrator/runs.db" \
  --project-root "$REPO_ROOT"
```

**Pre-flight:** `--task <id>` always shells out, regardless of the target task's status — including `done`. P5 (phantom-done) is the detector that only fires on done tasks, so spot-checking a freshly-completed task to confirm it is not phantom-done is precisely the intended use of this mode. A clean run (0 findings) on a done task is positive evidence that the task is not phantom-done.

(If a "you ran P1/P2 on a done task and got nothing — that's expected" hint is useful context for the user, it belongs in the summary the skill prints *after* findings come back — e.g. a one-line aside appended to the per-run report — NOT in this pre-flight block. Future authors: do not re-introduce a status-conditional CLI-skip here.)

**Scope object in per-run JSON:**

```json
{ "task": "<id>" }
```

**Detectors run:** every default-sweep detector (`references/severity-routing.md` §0), no `--pattern` restriction.

---

## §4 Pattern-restricted mode (`--pattern P1|P2|P5|PTODO|PDSSENTINEL|PDEAD|PUNTESTED|PDIAG|PDOCCOVER|PDCHECK|PCITE|PPRDSTATUS|PLINECITE|POLDCORE|PSPEC|PDROP|PVAC`)

**When to use:** User wants to run only one detector, e.g. `/audit --pattern P5`, `/audit --pattern PTODO`, `/audit --pattern PDEAD`, or `/audit --pattern PDOCCOVER`.

**Argv produced** (stderr captured per `cli-invocation.md` §2):

```bash
reify-audit \
  --pattern <P1|P2|P5|PTODO|PDSSENTINEL|PDEAD|PUNTESTED|PDIAG|PDOCCOVER|PDCHECK|PCITE|PPRDSTATUS|PLINECITE|POLDCORE|PSPEC|PDROP|PVAC> \
  --runs-db    "$REPO_ROOT/data/orchestrator/runs.db" \
  --project-root "$REPO_ROOT"
```

(`--task <id>` composes with `--pattern` — see §6.)

**Scope object in per-run JSON:**

```json
{ "patterns": ["P1"] }        // or ["P2"] or ["P5"]
{ "patterns": ["PTODO"] }     // TODO-tracking invariant (default-sweep, deterministic)
{ "patterns": ["PDSSENTINEL"] } // ds-sentinel reintroduction guard (default-sweep, deterministic)
{ "patterns": ["PDEAD"] }     // advisory: dead code
{ "patterns": ["PUNTESTED"] } // advisory: untested symbols
{ "patterns": ["PDIAG"] }     // structural opt-in: codes-mandatory diagnostic ratchet
{ "patterns": ["PDOCCOVER"] } // structural opt-in: registry <-> MCP chunk name drift
{ "patterns": ["PDCHECK"] }   // structural opt-in: dead delivered_checks paths (needs task statuses from fused-memory)
{ "patterns": ["PCITE"] }     // structural opt-in: phantom capability-manifest cites (Medium only)
{ "patterns": ["PPRDSTATUS"] } // opt-in: PRD status-prose drift (reads the loaded task corpus)
{ "patterns": ["PLINECITE"] } // structural opt-in: hard line cites in tracked code comments (line-cite High; merge-gated)
{ "patterns": ["POLDCORE"] }  // opt-in: the old-core hold (reads the loaded task corpus)
{ "patterns": ["PSPEC"] }     // structural opt-in: spec-conformance anchor cites, coverage, baseline owners (reads task statuses)
{ "patterns": ["PDROP"] }     // structural opt-in: INV-PD-1 param-drop gate (owner lane needs task statuses from fused-memory)
{ "patterns": ["PVAC"] }      // structural opt-in: INV-PD-2 result-field gate (owner lane needs task statuses from fused-memory)
```

**Detectors run:** The named detector only.

### PTODO — notes

PTODO (`--pattern PTODO`) is **part of the no-`--pattern` default all-detector sweep** (`references/severity-routing.md` §0) — this section documents its explicit invocation. It is distinct from the opt-in advisory P-* patterns below.

- **Severity:** split by kind since η (#4559), so route each finding by its own `severity` field. The High kinds (`untracked`, `bare-ignore`, `orphaned`, `g-allow-orphaned`) escalate per `references/severity-routing.md` §1; every Medium kind files a deferred follow-up task (§2 PTODO notes).
- **Implementation:** Deterministic grep, plus task statuses read through the task API (one `get_statuses` per run); **no jcodemunch/LLM**, so unaffected by jcodemunch outages. How its status lanes degrade when the statuses are unavailable: `references/cli-invocation.md` §4.1.
- **Exit code:** the High count, so a PTODO-only run exits non-zero whenever a High kind is present. On main that is the steady state, not a regression (SKILL.md "Default-sweep membership"). The merge gate is the fingerprint ratchet in `tests/infra/test_reify_audit_ptodo.sh`, not this exit code.

### PDSSENTINEL — notes

PDSSENTINEL (`--pattern PDSSENTINEL`) is **part of the no-`--pattern` default all-detector sweep** (`references/severity-routing.md` §0). This section documents its explicit invocation.

- **Severity:** Medium only, so it is exit-neutral: a PDSSENTINEL-only run exits 0 whatever it finds.
- **Scope:** `crates/reify-compiler/src/{entity,functions,traits,expr}.rs` and `crates/reify-compiler/src/conformance/*.rs`, hardcoded in `crates/reify-audit/src/pdssentinel.rs`. A hit is a `dimensionless_scalar()` call within a bounded window after an `UnresolvedType` diagnostic push, with no `// ds-sentinel:allow <reason>` marker in that window.
- **Finding shape:** the subject is the offending file's repo path, the `kind` is `ds-sentinel`, and the line is `evidence[0].FileLine.line`. The rendered summary reads `ds-sentinel: line <n>: <text>`.
- **Implementation:** tracked-file enumeration plus working-tree reads; no jcodemunch, no task statuses.
- **Measured:** 0 findings on main `0bbb9075d3`, 2026-09-23.

### Advisory P-* patterns (PDEAD / PUNTESTED) — notes

These two patterns are **opt-in only** — they are NOT part of the default all-detector sweep (`references/severity-routing.md` §0). They fire only when named explicitly via `--pattern`.

- **Severity:** Both emit Severity Low — log-only, advisory, **never auto-filed** as a follow-up task. See `references/severity-routing.md` for routing details.
- **Serve dependency:** PDEAD and PUNTESTED both require a serve for the duration of the run. When no serve answers, they degrade to **zero findings** (the fail-soft path P1 takes — NOT exit 125). P2 and PTODO are unaffected; P1 and P5's H2 live-path pass each record themselves unexamined with one run-level Low finding, and P5's other passes still run. One asymmetry to know: because both are jcodemunch-backed, invoking them alone (`--pattern PDEAD`, `--pattern PDEAD,PUNTESTED`, …) is an all-jcodemunch run set, so a serve that IS reachable but whose index is stale/empty/unreadable hard-exits 125 instead of fail-softing. See `references/cli-invocation.md` §4.1 for both arms, the refusal codes and their remedies.
- **Activation:** Bring a serve up by wrapping the invocation in `scripts/with-jcodemunch-serve.sh`; there is no persistent unit to start. `docs/architecture-audit/jcodemunch-serve-activation.md` remains the identifier and runbook record.

### Structural opt-in patterns (PDIAG / PDOCCOVER / PDCHECK / PCITE / PLINECITE) — notes

These five are **opt-in only**. The first three can emit High findings and the exit code is the High count, so a default-sweep member among them would turn every bare `/audit` run non-zero; PCITE is Medium-only but reads every tracked non-prose file and has a standing residual; PLINECITE's enforcement point is its merge-time gate `tests/infra/test_reify_audit_plinecite.sh`, which already holds its High count at zero on `main`, so a default-sweep slot would only repeat that verdict. Each fires only when named via `--pattern`. As with PTODO, a finding's `kind` field names its kind, which the rendered summary shows as its prefix (`pdiag-ratchet: …`, `undocumented-name: …`, `delivered-check-unsatisfiable-path: …`).

- **No jcodemunch:** none of the five is jcodemunch-backed, so adding one to a jcodemunch-backed pattern set makes it *mixed*, and a jcodemunch-side problem then fail-softs instead of exiting 125 (`references/cli-invocation.md` §4.1).
- **PDIAG** — the INV-SF-6 codes-mandatory ratchet over code-less `Diagnostic::error`/`Diagnostic::warning` sites, counted per file against `crates/reify-audit/pdiag-baseline.txt`. The High kinds are `pdiag-ratchet` (a file above its baseline count, or new to the baseline), `pdiag-baseline-unreadable` and `pdiag-census-empty`. `pdiag-baseline-stale` is Medium: a count fell below its row, or a row outlived its file's last site. Regenerate with `cargo run -p reify-audit --bin pdiag-baseline-gen`; site remedies are in `docs/notes/diagnostic-severity-policy.md`. The merge gate `tests/infra/test_reify_audit_pdiag.sh` enforces the ratchet independently of this skill. Measured on main `0bbb9075d3`, 2026-09-23: 2 findings, both Medium `pdiag-baseline-stale`, exit 0.
- **PDOCCOVER** — name drift between the builtin `*_NAMES` registries in `crates/reify-compiler/src/units.rs` and the MCP language chunks `crates/reify-mcp/src/tools/chunks/*.md`. Its categories are `undocumented-name`, `fabricated-name`, `stale-baseline-entry`, `stale-allow-entry` and `allow-missing-reason`, all High. A tree it cannot read — no registry census, or no readable chunk — is reported as a single High `census-empty` or `no-chunks` finding instead, never as a clean result. A failed or empty `git ls-files` is neither: PDOCCOVER does not run, and the dispatcher records its run-level High `unexamined` finding (`references/cli-invocation.md` §4.2). The accepted backlog is ledgered in `crates/reify-audit/pdoccover-baseline.txt` — a bare `<name>` row per undocumented name, a `<chunk path>:<name>` row per fabricated name — so a clean tree reports nothing; a ledger row that settles no live debt is a `stale-baseline-entry`. Regenerate with `cargo run -p reify-audit --bin pdoccover-baseline-gen -- --project-root . --write` (shrink-only; `--admit-new` grows it). The merge gate `tests/infra/test_reify_audit_pdoccover.sh` enforces the ratchet independently of this skill.
- **PDCHECK** — `metadata.delivered_checks` grep rows on non-terminal tasks whose pathspec names no tracked path. `delivered-check-unsatisfiable-path` (`expect: present`) is High, because every dependent blocks at `DEP_CAPABILITY_NOT_DELIVERED`. `delivered-check-vacuous-absent-path` (`expect: absent`) is Medium: the check passes while asserting nothing. It reads the run's task statuses (one `get_statuses` per run) and each task's rows from the task corpus. When the statuses are unavailable the lane is skipped, so an empty result then means "not checked" (breadcrumb: `references/cli-invocation.md` §4.1); `--require-tasks-db` turns that into an exit-255 refusal. Last full sweep: 0 findings over 755 rows, 2026-09-19 (#7697). #7712 is weighing a standing gate.
- **PCITE** — the corpus is every tracked `docs/prds/**/*.capability-manifest.md`; a cite is a backticked identifier (or `A::B` path, each segment checked) after a line's first free-standing `grep:` (not the tail of `ripgrep:` or `id-grep:`). The oracle is every word of every tracked file outside `docs/` that is not markdown, so prose never vouches for a cite. Kinds: `fabricated-cite` (one per manifest and name, at its first line) and `allow-missing-reason` (a `pcite:allow` marker with no reason; it exempts nothing). Both are **Medium**, so the lane is report-only and exit-neutral. A legitimately external cite (a dark-factory or OCCT symbol) is settled with `<!-- pcite:allow — <reason> -->` on its line. No baseline. Un-backticked prose cites are outside the grammar. Measured on this branch, 2026-09-29: 9 `fabricated-cite`, exit 0.
- **PLINECITE** — hard line cites (`foo.rs:12` and the other lead-ins of PRD §4) to a `.rs .ri .sh .py .ts .tsx .toml .yaml .yml` target, in the whole comment lines of the tracked files `plinecite::in_scope` admits, each read in its own comment syntax (`//` or `#`): crate `src/`, `tests/` and `benches/` Rust and `build.rs`, every `.ri` under `crates/`, `scripts/` and `tests/infra/` shell and Python, the direct children of `hooks/`, `gui/src` TypeScript and `gui/src-tauri/src` Rust, minus `crates/reify-audit/`. Pre-existing cites are ledgered as `<path> :: <cite>` rows in `crates/reify-audit/plinecite-baseline.txt`; regenerate with `cargo run -p reify-audit --bin plinecite-baseline-gen -- --project-root . --write` (shrink-only; `--admit-new` grows it), and carry a moved file's rows with `--rename <old>=<new>` (repeatable). Kinds: `line-cite` (**High**: a cite the ledger lacks, one per file and cite, at its first line), `stale-baseline-entry` (**Medium**: a ledger row no live cite matches), `allow-missing-reason` (**Medium**: a `plinecite:allow` marker with no reason; it exempts nothing) and `scope-empty` (**High**: no tracked file in scope: the run's only finding, never a clean result). The gate is one-directional — new debt reds, burn-down never does — and the merge gate `tests/infra/test_reify_audit_plinecite.sh` enforces it. A deliberate dated cite is settled with `plinecite:allow — <reason>` on its line. Prefix prose (`line N of foo.rs`), line-wrapped and single-line string-literal cites are out of grammar, so a clean run certifies nothing; an interior line of a multi-line string literal or heredoc that opens with a comment leader is read as a comment line (PRD §4). Rationale, grammar, scope and the dated landing measurement (§5): `docs/prds/reify-audit-stale-line-cite-detector.md`.

### PPRDSTATUS — notes

PPRDSTATUS (`--pattern PPRDSTATUS`) detects PRD status-prose drift: a PRD's own prose asserting a status that the task graph has since contradicted. It is **opt-in only**: its High findings track a standing backlog of PRD prose, and the exit code is the High count. As with PTODO, a finding's `kind` field names its kind, which the rendered summary shows as its prefix, and both kinds are High:

- `stale-status-header:` — every decomposition leaf whose `metadata.prd`, else `metadata.prd_path` (the key the current `/prd` decompose writes), names the PRD is terminal (`done` / `cancelled`), yet the PRD's Status header is live or absent. A leaf tagged with neither key is invisible to the lane, so its PRD's verdict rests on the tagged leaves only. The summary names the stamp to apply: SHIPPED, or WITHDRAWN when every leaf was cancelled.
- `cite-status-contradiction:` — in a PRD whose header is not terminal, a canonical `#NNNN` cite is immediately followed by a status parenthetical (`` #4876 (`deferred`, high) ``) whose class (live, done or cancelled) contradicts the cited task. Dated parentheticals (an ISO date, `as of`, `at freeze`), unknown ids and live-vs-live differences are silent.

- **Scope:** tracked `docs/prds/**.md`, minus `*.capability-manifest.md`. The subject is the PRD's repo path, so the lane ignores `--task`.
- **Task source:** the task corpus the fused-memory live loader returns; it reads no task statuses. An unreachable fused-memory therefore exits 125 like every sweep. An empty corpus leaves nothing to check: `--pattern PPRDSTATUS` alone refuses it with exit 125 and no JSON array, while a mixed run prints `reify-audit: PPRDSTATUS skipped — the task corpus is empty; this is NOT a clean bill of health`, and its zero PPRDSTATUS findings mean "not checked" (`references/cli-invocation.md` §4.1).
- **Vocabulary authority:** `.claude/skills/prd/project.md` → "PRD terminal status — closed vocabulary + decompose-close stamp". The detector consumes that list and does not define it. Under its case-insensitive first-token rule, six PRDs were already terminal when the detector landed (2026-09-30), and it is silent on all of them: `v0_6/data-carrying-enums.md`, `v0_6/generic-data-carrying-enums.md`, `v0_6/result-and-fallback.md`, `kernel-seam-contracts.md`, `v0_6/process-dfm-geometry-metrology.md`, and the Title-Case `auto-type-param-resolution.md`.
- **Routing:** one batched escalation per run through `scripts/pprdstatus-escalate.py`, never per finding and never follow-up tasks (`references/severity-routing.md` §2).
- **No jcodemunch:** like the structural lanes above, adding it to a jcodemunch-backed pattern set makes that set *mixed*.

### POLDCORE — notes

POLDCORE (`--pattern POLDCORE`) checks the hold on the old evaluation core: work on the files listed in `docs/notes/old-evaluation-core-hold.toml` is held behind the holder task that list names, by a direct dependency edge on it, unless the task carries `metadata.old_core_release`. It is **opt-in only**: each High awaits a ruling, and the exit code is the High count. As with PTODO, a finding's `kind` field names its kind, which the rendered summary shows as its prefix:

- `hold-missed:` (High) — an open task (not `done` / `cancelled`), not the holder, with no direct edge on the holder and no `old_core_release`, where at least one and at least half of its non-test `metadata.files` are held. The subject is the task; the summary names its title, its held files and the k-of-n ratio. A transitive edge is not a hold.
- `hold-missed-registration-only:` (Low, logged only) — the same, when every held file is a `registration_only` entry (lib.rs), which any task adding a reify-eval module lists.
- `holder-state:` (High) — at most one per run, its subject the holder, naming every defect: the holder is absent from the corpus, not `pending`, has no `metadata.deferred_watch`, or has `metadata.trigger_met`. Each lets the hold release.
- `hold-list-invalid:` (High) — the list is absent, unreadable, not valid TOML, or breaks an invariant. The subject is the list's path, and it is the run's only finding, so a broken list never reads as clean.

- **List:** `docs/notes/old-evaluation-core-hold.toml`, the held files' one home. The rule, and how to hold or release a task: `docs/notes/old-evaluation-core-hold.md`.
- **Task source:** the task corpus the fused-memory live loader returns; it reads no task statuses. An empty corpus refuses a run of it alone with exit 125 and no JSON array; a mixed run prints `reify-audit: POLDCORE skipped — the task corpus is empty; …` instead (`references/cli-invocation.md` §4.1).
- **Not detectable:** a task whose edge was removed without a release. The store records a hold only as the edge itself, so such a task looks like one never held, and it is reported only when it meets the rule.
- **No jcodemunch**, and `--task` is ignored (§6).

### PSPEC — notes

PSPEC (`--pattern PSPEC`) reads the Ring-1 language-spec conformance suite statically: the `//@ anchors:` cites of every tracked section fixture (`crates/reify-spec-conformance/fixtures/<section>/*.ri`; a `fixtures/_*/` resident is not a section and is never read), the spec's anchors (`docs/reify-language-spec.md`) and its tombstones (`docs/reify-language-spec.tombstones`), the coverage waivers (`crates/reify-spec-conformance/coverage-waivers.txt`) and the divergence baseline (`crates/reify-spec-conformance/divergence-baseline.txt`). It is **opt-in only**: its cite lane's Highs track a corpus every wave grows, and the exit code is the High count; its merge-time run is the suite's infra wrapper. The `crates/reify-audit/src/pspec.rs` module doc is canonical. Kinds, each the summary prefix:

- `dangling-anchor-cite:` (High) — a cited id that no spec anchor and no tombstone carries. Subject the fixture, at its anchors line.
- `tombstoned-anchor-cite:` (High) — a cited id retired in the tombstones; cite the clause's live anchor. Same subject and line.
- `uncovered-anchor:` (Low, logged only) — a live anchor no fixture cites and no waiver names. Subject the spec, at the anchor's line. Coverage is **report-only until the ψ wave, #6789**; it is quantified over anchored paragraphs only.
- `unanchored-sections:` (Low, logged only) — at most one per run, subject the spec, naming the numbered sections that hold no anchor (capped list with the full count).
- `coverage-waiver-invalid:` (Medium) — the waiver file is unreadable, a row breaks the `sc-xxxxxx :: <reason>` grammar or its id order, or a row waives an anchor that is not live or that a fixture cites. Subject the waiver file; the detail names the line.
- `baseline-owner-not-live:` — a divergence-baseline row whose owner PTODO's liveness lane finds terminal, parked or unknown. It **restates PTODO's ledger verdict**: same line, severity and evidence, and the detail names PTODO's kind (`orphaned` High, `parked-on-anchor` / `unknown-id` Medium). PSPEC owns no liveness rule (`ptodo::ledger_liveness`). Silent when the run has no task statuses.
- `spec-unreadable:` (High) — the spec or its tombstones are absent, unreadable or malformed. The cite and coverage lanes then report nothing else, so a broken input never reads as clean; the baseline-owner lane still runs.

- **Task source:** the run's task statuses, like PDCHECK; no task corpus. The suite's own test target writes the same coverage derivation (`reify_spec_conformance::coverage`) as `target/spec-conformance/coverage.json`.
- **No jcodemunch**, and `--task` is ignored (§6).

### PDROP — notes

PDROP (`--pattern PDROP`) is the INV-PD-1 gate of `docs/prds/v0_6/trampoline-param-drop-closure.md` (§3 Layer 3, contract C4): a param a compute trampoline is handed must reach the kernel, or be declared `ignored` with a live owning task, or `not_applicable` with a reason. It reads every C1 `HonoredSetDeclaration` const literal in tracked `crates/*/src/**/*.rs` (outside `crates/reify-audit/`, outside the test paths `source_shape::is_test_path` names — a `tests.rs` or `*_tests.rs` stem, a `tests/` directory — and outside `#[cfg(test)]` items) against the stdlib `.ri` structure it names and the stdlib's `@optimized` targets. It is **opt-in only**: every kind but `allowlist-entry` is High, and the exit code is the High count. A finding's `kind` field names its kind, which the rendered summary shows as its prefix:

- `param-in-no-set:` (High, C4 a) — a structure param no set of the declaration names; at the declaration's header line.
- `param-not-on-structure:` (High, C4 b) — a declared param the structure no longer has; at the entry's line.
- `sets-overlap:` (High, C4 d) — one param in two of `honored` / `ignored` / `not_applicable`.
- `owner-terminal:` / `owner-parked:` / `owner-absent:` (High, C4 c) — an `ignored` entry whose owning task is done or cancelled, is non-terminal but `do_not_complete` (parked, not promised), or is not in the census; at the entry's line. A parked owner is dead, not live (D6 consequence 2).
- `allowlist-entry:` (Low, logged) — an `ignored` entry with a live owner. These Lows ARE the param allowlist, the debt register: there is no second param ledger.
- `structure-not-in-stdlib:` / `trampoline-not-in-stdlib:` (High) — a declaration naming a structure, or a trampoline, the stdlib does not have.
- `declaration-unreadable:` (High) — a declaration outside the literal grammar PDROP reads (a non-literal field, a missing or unknown field).
- `declaration-duplicated:` (High) — a second readable declaration of one trampoline for one structure, which C1 allows once; at its header line, citing the first. Two copies that each read clean could disagree on which set a param is in.
- `trampoline-undeclared:` (High) — a stdlib `@optimized` target with no readable declaration and no row in the ledger; at its first annotation line.
- `stale-baseline-entry:` (High) — a ledger row whose target is now declared, or that no stdlib target carries. High, because a row left behind would let that declaration be deleted silently.
- `input-unreadable:` (High) — a stdlib file, a `.rs` file in the declaration scope, or the ledger that cannot be read or parsed; a malformed ledger row (whitespace inside an id, a duplicate) is one, naming its line, and so is a stdlib `@optimized` the census cannot take a target from (an argument that is not exactly one string literal, or an annotation on anything but a top-level fn). `census-empty:` (High) — no stdlib target or no declaration was found, so the run checked nothing and is never a clean result.

- **Ledger:** `crates/reify-audit/pdrop-baseline.txt`, one stdlib `@optimized` target per line that has no C1 declaration yet. It may only shrink: a leaf that lands a declaration deletes its row. Regenerate with `cargo run -p reify-audit --bin pdrop-baseline-gen -- --project-root . --write` (shrink-only; `--admit-new` grows it, and growth must be justified in review). The generator refuses (exit 3, nothing written) while any stdlib file or `@optimized` annotation, declaration-scope file or declaration does not read cleanly, or either census is empty: a target it could not see would lose its row, and a declaration it could not read would ledger its trampoline as undeclared. The merge gate `tests/infra/test_reify_audit_pdrop.sh` holds the live tree at exit 0.
- **Task statuses:** the owner lane reads the run's task statuses (one `get_statuses` per run) and each owner's `do_not_complete` from the task corpus. When the statuses are unavailable the owner lane is skipped (breadcrumb: `references/cli-invocation.md` §4.1) and the structural kinds still run; `--require-tasks-db` turns that into an exit-255 refusal.
- **No jcodemunch**, and `--task` is ignored (§6).

### PVAC — notes

PVAC (`--pattern PVAC`) is the INV-PD-2 gate of `docs/prds/v0_6/result-field-vacuity-closure.md` (contract C4′): every field of a `.ri`-declared result structure a Rust producer builds is populated, declared degraded with a reason, or allowlisted to a live owning task, and a field written but not declared is carried by a C1′-2 `UndeclaredWrite` registry entry with a live owner. It reads every C1′ `FieldDispositionDeclaration` and `UndeclaredWrite` const literal in the declaration scope PDROP reads (tracked `crates/*/src/**/*.rs` outside `crates/reify-audit/`, outside the test paths and outside `#[cfg(test)]` items) against the stdlib `.ri` result structure it names, whose declared fields are its own top-level `param`s. It is **opt-in only**: every kind but `allowlist-entry` and `undeclared-write` is High, and the exit code is the High count. A finding's `kind` field names its kind, which the rendered summary shows as its prefix:

- `field-in-no-set:` (High, C4′ a) — a structure field no set of the declaration names; at the declaration's header line, citing the structure def.
- `field-not-on-structure:` (High, C4′ b) — a listed field the structure does not declare; at the entry's line.
- `sets-overlap:` (High, C4′ d) — one field in two of `populated` / `degraded` / `allowlisted`, or twice in one; at the header line.
- `owner-terminal:` / `owner-parked:` / `owner-absent:` (High, C4′ c) — an `allowlisted` owner, or a `degraded` entry's `upgrade` task, that is done or cancelled, non-terminal but `do_not_complete`, or not in the census; at the entry's line.
- `allowlist-entry:` (Low, logged) — an allowlisted field whose owner is live, or whose liveness was not checked (no census); the detail names `Structure.field` and `#owner`. These Lows ARE the field allowlist: there is no second ledger (D8). A live `upgrade` cite emits nothing, since a degraded field is honest already.
- `undeclared-write:` (Low, logged, C4′ b′) — an admitted C1′-2 registry entry, owner live or unchecked, naming `Structure.field` and `#owner`. `undeclared-write-unowned:` (High) — its owner is terminal, parked or absent. `undeclared-write-stale:` (High) — the structure now declares the field, so the entry must go. PVAC infers no writes from source text: a write with no registry entry is the per-builder `key_set_parity` tests' to catch.
- `reason-malformed:` (High) — a degraded reason that is not one brace-free line.
- `structure-not-in-stdlib:` (High) — a declaration or registry entry naming a structure the stdlib does not define.
- `declaration-unreadable:` (High) — a literal outside the grammar PVAC reads (a non-literal field, a missing or unknown field, a non-literal owner).
- `declaration-duplicated:` (High) — a second readable declaration of one (producer, structure) pair; at its header line, citing the first. Two producers of one structure each declare it, and read clean.
- `input-unreadable:` (High) — a stdlib file or a declaration-scope `.rs` file that cannot be read or parsed. An `@optimized` annotation the census cannot read is PDROP's, not PVAC's.
- `scan-vacuous:` (High, run-level, C4′ e) — the scan read no declaration or no stdlib structure, so it checked nothing and is never a clean result; check `--project-root`.

- **Scan line:** after the summary, stdout carries `reify-audit: PVAC scan: declarations=N producers=N structures=N allowlisted=N undeclared-writes=N stdlib-structures=N`. The merge gate `tests/infra/test_reify_audit_pvac.sh` holds the live tree at exit 0 and asserts that line's counts against the Low lines it lists.
- **No ledger:** the allowlist and registry live in the declarations themselves (D8): no baseline file and no generator.
- **Task statuses:** the owner lane reads the run's task statuses (one `get_statuses` per run) and each owner's `do_not_complete` from the task corpus. When the statuses are unavailable the allowlist and registry Lows are still listed, each saying liveness was not checked, no owner High fires (breadcrumb: `references/cli-invocation.md` §4.1), and the structural kinds still run; `--require-tasks-db` turns that into an exit-255 refusal.
- **No jcodemunch**, and `--task` is ignored (§6).

---

## §5 Markdown format (`--format markdown`)

**When to use:** User appends `--format markdown` to any other invocation, e.g. `/audit --format markdown`.

**Behaviour:** This flag is consumed by the **skill** (not passed to the CLI). Run the underlying mode normally, then after writing the per-run JSON artifact, render and emit a fenced markdown report to the user.

**Slice-1 rendering rules** (see `references/output-format.md` §4 for full spec):

1. Open with `# /audit run <timestamp>`.
2. Summary line: `N findings (X high, Y medium, Z low)`.
3. One `## High` / `## Medium` / `## Low` section per severity (omit empty sections).
4. Within each section, a markdown table:
   ```
   | subject | pattern       | kind         | summary | action_taken |
   |---------|---------------|--------------|---------|--------------|
   | 3242    | P5PhantomDone | phantom-done | …       | escalated    |
   ```

Slice-2 deeper rendering (per-finding evidence expansion, links to task URLs) is deferred per design §7 v1 callout.

---

## §6 Mode composition

`--task` and `--pattern` **compose**:

| Combination | Effect |
|---|---|
| `--task <id> --pattern P5` | Spot-check task `<id>`, P5 only; dials jcodemunch for H2, which examines cross-crate tasks only (`--no-jcodemunch` stays offline) |
| `--pattern P1` | Whole-corpus sweep, P1 only |
| `--pattern PTODO` | PTODO only, over the whole tree (Medium; deterministic, no jcodemunch) |
| `--pattern PDEAD` | Whole-corpus sweep, PDEAD advisory only (Low/log) |
| `--task <id> --pattern PDCHECK` | PDCHECK only, checking just task `<id>`'s `delivered_checks` rows (needs task statuses from fused-memory) |
| `--task` with PTODO, PDSSENTINEL, PDIAG or PDOCCOVER | No narrowing: these structural lanes ignore the flag and always sweep the whole tracked tree |
| `--task` with PPRDSTATUS | No narrowing: findings are keyed by PRD path, so every tracked PRD is checked against the whole loaded task corpus |
| `--task` with POLDCORE | No narrowing: the holder's state and the list fault are not per task, so the whole loaded task corpus is checked |
| `--task` with PSPEC | No narrowing: findings are keyed by fixture, spec, waiver or baseline path, so the whole suite is checked |
| `--task` with PDROP | No narrowing: findings are keyed by the declaration, stdlib or ledger path, so every declaration and stdlib target is checked |
| `--task` with PVAC | No narrowing: findings are keyed by the declaration, registry or stdlib path, so every declaration and registry entry is checked |
| `--format markdown` | Adds markdown output to **any** of the above |

**`--pre-done` is NOT composable from the skill.** It is reserved exclusively for the dark-factory D-1 pre-done hook (`REIFY_AUDIT_PREDONE_CMD`). The skill never passes `--pre-done` to the CLI. If a user asks to simulate a pre-done check, use `--task <id> --pattern P5 --no-jcodemunch` instead, which runs P5 in periodic-sweep (not blocking) mode and, like the hook, never connects. Without `--no-jcodemunch` the run dials jcodemunch for P5's H2 pass, and a port that accepts but never replies costs the client's HTTP timeout (`HTTP_TIMEOUT_SECS` in `jcodemunch_client.rs`, 60 s) before H2 is skipped.
