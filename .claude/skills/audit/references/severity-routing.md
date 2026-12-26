# Severity Routing

Per-finding action ladder. Apply this logic to each `Finding` in the parsed JSON array, in order of severity (High → Medium → Low), after a successful CLI run. Design foundation: `docs/architecture-audit/f-infra-design.md` §6.

---

## §0 Pattern registry

One row per `reify-audit --pattern` token, the CLI vocabulary defined in `reify_audit::pattern_flag::TOKENS`, plus one row keyed by the dispatcher's own kind (below). The JSON carries `Finding.pattern`, a `reify_audit::Pattern` variant, and this table maps it back to its token. `crates/reify-audit/tests/skill_registration_parity.rs` requires every token in the Token column and every `Pattern` variant in the `Finding.pattern` value(s) column. Put a new variant in its own token's row; the test checks only that some row names it.

Each finding also carries its `kind` (the kind's token) and its subject, in two fields. `Finding.subject` is a tagged value: `{"task": <id>}`, `{"path": <repo path>}`, or the bare `"run"`. `Finding.subject_key` is that subject as one string: the task id, the path, or `""` for `run`. Route on `kind`, `subject`, `subject_key` and the first `evidence` entry. Never parse `summary`: it is rendered text for humans. The `Finding.subject` column lists the subject tags each row's kinds take; a token row's kinds are its own detector's. Separately, the dispatcher records a tree-enumerating detector that examined nothing (a failed `git ls-files`) as one finding of kind `unexamined`, under that detector's own `Finding.pattern` (introduced by #8810). That kind is one axis across the detectors, so it has one row of its own, keyed by the kind where a token would be, rather than a subject in each detector's row; see the §2 tree-enumeration unexamined note. The same parity test checks every row's `Finding.subject` cell against its kinds' loci in `reify_audit::kind`, and requires exactly one row keyed by the dispatcher's kind.

| Token | `Finding.pattern` value(s) | Default sweep | `Finding.subject` | Routing notes |
|---|---|---|---|---|
| `P1` | `P1ProducerOrphan`, `P1TaskUnexamined` | yes | `task`; `run` for the run-level unexamined finding | §2 P1 template; §2 unexamined-task note |
| `P2` | `P2ConsumerStub` | yes | `task` | §2 P2 template |
| `P5` | `P5PhantomDone`, `P5MetadataFilesGitignored`, `P5TestsAssertEmpty`, `P5LivePathStranded`, `P5LivePathUnexamined` | yes | `task`; `run` for the run-level unexamined finding | §2 P5 note; §2 unexamined-task note |
| `PTODO` | `PTodo` | yes | `path` for the structural, liveness and G-allow lanes, which include every High kind; `task` for the inverse lane (task-cites-deleted-path / task-cites-renamed-path / task-cites-deprecated-dir) | §2 PTODO |
| `PDSSENTINEL` | `PDsSentinel` | yes | `path` | §2 PDSSENTINEL |
| `PDEAD` | `PDeadCode`, `PDeadCodeUnexamined` | no | `path` (the symbol's file); `run` for the corpus-level unexamined finding | §2 P-* note; §2 corpus-level unexamined note |
| `PUNTESTED` | `PUntested`, `PUntestedUnexamined` | no | `path` (the symbol's file); `run` for the corpus-level unexamined finding | §2 P-* note; §2 corpus-level unexamined note |
| `PDIAG` | `PDiag` | no | `path`: the swept file, or `crates/reify-audit/pdiag-baseline.txt` for baseline/census faults | §2 PDIAG |
| `PDOCCOVER` | `PDocCover` | no | `path`: `crates/reify-compiler/src/units.rs`, `crates/reify-audit/pdoccover-baseline.txt`, or a `crates/reify-mcp/src/tools/chunks/*.md` | §2 PDOCCOVER (batched) |
| `PDCHECK` | `PDeliveredCheckPath` | no | `task`: the owning non-terminal task | §2 PDCHECK |
| `PCITE` | `PManifestCite` | no | `path`: a `docs/prds/**/*.capability-manifest.md` | §2 PCITE |
| `PPRDSTATUS` | `PPrdStatus` | no | `path`: the PRD (`docs/prds/**.md`) | §2 PPRDSTATUS (batched) |
| `PLINECITE` | `PLineCite` | no | `path`: the citing file, or `crates/reify-audit/plinecite-baseline.txt` for ledger/scope findings | §1 for the High `line-cite`; §2 PLINECITE for the High `scope-empty` (a root check, then §1) and the Medium kinds |
| `POLDCORE` | `POldCoreHold` | no | `task` for hold-missed, hold-missed-registration-only and holder-state (the holder); `path` (`docs/notes/old-evaluation-core-hold.toml`) for hold-list-invalid | §2 POLDCORE |
| `PSPEC` | `PSpec` | no | `path`: the citing fixture, `docs/reify-language-spec.md` (coverage, spec faults), `docs/reify-language-spec.tombstones` (tombstone faults), `crates/reify-spec-conformance/coverage-waivers.txt` or `crates/reify-spec-conformance/divergence-baseline.txt` | §1 for the High cite kinds; §2 PSPEC |
| `PDROP` | `PDrop` | no | `path`: the declaration's .rs file, the stdlib .ri, or `crates/reify-audit/pdrop-baseline.txt` for ledger and census findings | §2 PDROP |
| `PVAC` | `PVac` | no | `path`: the declaration's or registry entry's .rs file, or the stdlib .ri; `run` for the run-level scan-vacuous finding | §2 PVAC |
| none: the dispatcher's kind `unexamined` | the tree-enumerating detector's own | with its detector | `run` | §2 tree-enumeration unexamined note |

---

## §1 Severity table

| Severity | Action | Tool | Parameters |
|----------|--------|------|------------|
| **High** | Escalate (advisory, non-blocking) | `mcp__escalation__escalate_info` | `task_id=<subject>` (see below), `agent_role="audit"`, `category="risk_identified"`, `summary="[<finding.pattern>] <finding.subject_key>: <finding.summary>"`, `detail=<json of finding.evidence>`, `terminal_state_is_the_bug=True` |
| **Medium** | File deferred follow-up task (with dedupe), then re-stamp it as a human-owned hold | `mcp__fused-memory__submit_task`, then `mcp__fused-memory__commit_planning` | `planning_mode=True` (synchronous, curator-bypassing); the re-stamp call is under "Re-stamp as a human-owned hold" below; see §2 for title template and metadata |
| **Low** | Log into per-run JSON only | _(none)_ | No side effects; `action_taken: "logged"`. **PDEAD and PUNTESTED findings are always Low** — they are never escalated, never auto-filed, and never promoted to Medium. **`P1TaskUnexamined`, `P5LivePathUnexamined`, `PDeadCodeUnexamined` and `PUntestedUnexamined` are always Low** too, and likewise never filed or escalated (§2 unexamined-task and corpus-level unexamined notes). **PTODO findings are severity-split by kind (task η, #4559):** a High kind escalates and every other kind files a task. The High kinds are listed once, in `references/modes.md` §4 PTODO notes. See §2 for PTODO title template and per-kind routing. |

### High severity — escalation details

One template serves every pattern:

```python
mcp__escalation__escalate_info(
    task_id=subject,                       # see the subject rule below
    agent_role="audit",
    category="risk_identified",
    summary=f"[{finding.pattern}] {finding.subject_key}: {finding.summary}",
    detail=json.dumps(finding.evidence),   # JSON-serialized list of EvidenceRef tagged-enum objects (not bare strings)
    terminal_state_is_the_bug=True,
)
```

**Subject rule:** `subject = finding.subject_key` when `finding.subject` is a task (`{"task": <id>}`); otherwise the fixed subject `"audit"`. A path or the empty `run` key cannot mint an escalation id, so every path-subject High, and the tree-enumeration `unexamined` High, files under `"audit"`. The two parameters beyond the obvious ones are load-bearing:

- **The subject, not the raw `subject_key`:** the escalation server mints the escalation id from its `task_id` argument (`make_id` names its counter files `esc-<task_id>.seq…`), and a repo path cannot mint one. Measured 2026-09-23 against a scratch queue: `make_id('crates/reify-compiler/src/units.rs')` raises `FileNotFoundError`, while `make_id('audit')` mints `esc-audit-1`.
- **`terminal_state_is_the_bug=True`:** without it the server auto-resolves, on arrival, any filing whose task is done or cancelled — and every `P5PhantomDone` is about a done task.

PDOCCOVER and PPRDSTATUS are the batched patterns: one escalation per run, not one per finding (§2).

**Source:** `Finding` struct and `EvidenceRef` enum in `crates/reify-audit/src/model.rs`.

The escalation lands in the same queue `/unblock` drains. The skill is **advisory** here — pre-done blocking is D-1 hook territory. High findings raise visibility without mutating task state.

### Medium severity — follow-up task details

Before calling `submit_task`, perform the **dedupe check** (§3). If the dedupe key already exists in `data/audit-runs/index.json`, skip filing and record `action_taken: "deduped"`.

If no prior entry found:

```python
mcp__fused-memory__submit_task(
    planning_mode=True,          # synchronous, returns task_id directly
    title=<title-from-template>, # see §2
    description=f"Audit finding: {finding.summary}\n\nEvidence: {finding.evidence}",
    metadata={
        "audit_cluster": finding.pattern,        # e.g. "P1", "P2"
        "audit_origin": "<run-timestamp>",       # ISO timestamp of this run
        "parent_task": finding.subject_key,      # the finding's subject
        "policy_ref": "feedback_task_chain_user_observable",
    },
    project_root="/home/leo/src/reify",
)
```

(Note: `planning_mode=True` implies `deferred` status — the tool flips to `deferred` automatically. Do NOT add an explicit `status=` kwarg. See the `submit_task` docstring in `fused-memory/src/fused_memory/server/tools.py`.)

`planning_mode=True` is **synchronous** (curator-bypassing) and returns `task_id` directly — no `resolve_ticket` round trip. This is the same pattern used by `/prd` decompose mode (see `.claude/skills/prd/references/decompose-mode.md` Step 3); the contract is captured in fused-memory entity `feedback_planning_mode_scope`. Tasks are filed as `deferred` (not `pending`), awaiting human triage. The skill does **not** call `set_task_status` to flip them to `pending`.

**Re-stamp as a human-owned hold (every Medium filing, including PTODO non-High kinds).** fused-memory stamps each `planning_mode=True` birth with `metadata.deferral {kind: 'planning'}`, and a `planning` hold older than 24 h reads as a stale planning batch on the dashboard and in the census. A proposal awaiting triage is not a planning batch, so right after the submit returns its `task_id`, re-stamp it:

```python
mcp__fused-memory__commit_planning(
    project_root="/home/leo/src/reify",
    task_ids="<task_id>",
    target_status="deferred",
    deferral={"kind": "until_condition",
              "condition": "awaiting human triage of an audit proposal"},
)
```

**Check the response.** The call names one `task_id`, so the response is that task's own result. (A comma-separated batch nests each result under `results[]`; re-stamp one proposal per call so there is one shape to read.) It is one of three outcomes, and none is retried:

- **Carries `deferral`:** the hold was re-stamped, and `deferral` is the stored record.
- **Carries `error`:** fused-memory refused or failed the re-stamp, and `error_type` or `reason_code` says why.
- **Carries neither:** fused-memory does not record deferrals.

After either of the last two, the proposal stays as submitted; report its `task_id` and what the response said.

**Release.** A human releases a triaged proposal with `set_task_status(status='pending')`: `commit_planning` releases only a `planning` hold, so it refuses an `until_condition` one. Re-stamp only the proposal a submit just returned; every other task keeps the hold it has.

---

## §2 Per-pattern follow-up task title templates

| Pattern | Title template |
|---------|---------------|
| **P1** (producer-orphan) | `Wire <symbol> consumer (P1 orphan introduced by task <id>)` |
| **P2** (consumer-stub) | `Wire <symbol> consumer (P2 stub introduced in task <id>)` |
| **P5** (phantom-done) | _(P5 cannot reach Medium — see note below)_ |
| **PTODO** (TODO-tracking invariant) | `Track TODO marker (PTODO <kind> at <path> in task <id>)` |
| **PDSSENTINEL** (ds-sentinel reintroduction) | `Remove ds-sentinel reintroduction (PDSSENTINEL at <path> line <n>)` |
| **PDIAG** (codes-mandatory ratchet) — Medium `pdiag-baseline-stale` only | `Tighten pdiag baseline row (PDIAG pdiag-baseline-stale at <path>)` |
| **PDOCCOVER** (registry ↔ chunk name drift) | _(High only: batched escalation, no Medium template)_ |
| **PDCHECK** (`delivered_checks` dead path) — Medium `delivered-check-vacuous-absent-path` only | `Repair vacuous delivered_check <check_name> (PDCHECK on task <id>)` |
| **PCITE** (capability-manifest cite) — Medium `fabricated-cite` | `Fix fabricated manifest cite (PCITE fabricated-cite <name> at <path>)` |
| **PPRDSTATUS** (PRD status-prose drift) | _(High only: batched escalation via scripts/pprdstatus-escalate.py, no Medium template)_ |
| **PLINECITE** (hard line cite) — Medium `stale-baseline-entry` and `allow-missing-reason` only | `Regenerate PLINECITE ledger` (one per run); `Add plinecite:allow reason (PLINECITE allow-missing-reason at <path>:<line>)` |
| **POLDCORE** (old-core hold) | _(High only, plus a logged Low: no Medium template)_ |
| **PSPEC** (spec-conformance suite) — Medium `coverage-waiver-invalid` | `Fix coverage waiver (PSPEC coverage-waiver-invalid at crates/reify-spec-conformance/coverage-waivers.txt)` (one per run) |
| **PDROP** (INV-PD-1 param drop) | _(High only, plus the logged Low `allowlist-entry`: no Medium template)_ |
| **PVAC** (INV-PD-2 result-field vacuity) | _(High only, plus the logged Lows `allowlist-entry` and `undeclared-write`: no Medium template)_ |

**P1/P2 templates:** Substitute `<symbol>` with the symbol name from `finding.evidence` (first reference that names the symbol, or fall back to `finding.summary` if not available). Substitute `<id>` with `finding.subject_key`.

**Unexamined-task note (`P1TaskUnexamined`, `P5LivePathUnexamined`):** the P1 template applies to `P1ProducerOrphan` only. Each of these findings comes in two forms. The per-task form (subject `{"task": <id>}`) means its detector (P1, or P5's H2 live-path pass) did not fully examine that done task, for one of two reasons. (i) The task's `get_changed_symbols` query failed, so none of the task was examined; the summary names the range and the failure. (ii) `find_references` failed for one or more of the task's symbols. Those symbols were SKIPPED rather than read as having no caller: that reading was the false `P1ProducerOrphan` / `P5LivePathStranded` the skill would auto-file as `Wire <symbol> consumer`. The summary names each skipped symbol, the range and the first failure, and each skipped symbol has one `FileLine` evidence entry. The task's other symbols were examined, so a `P1ProducerOrphan` or `P5LivePathStranded` beside it is genuine and routes normally. Either way a task yields at most one per-task finding per detector. The run-level form (subject `"run"`, empty `subject_key`) means the jcodemunch seam was unavailable from the start of the run — unreachable, handshake refused, or an unusable index — so the detector examined no task at all (the summary names the reason). H2 records it only when the run swept a task H2 would have examined (a cross-crate done task with a commit). Both are always Low and logged, never filed or escalated. The remedy is a re-run once the jcodemunch serve answers, not a `Wire <symbol> consumer` task: there is no symbol to wire. Their presence is what stops such a run from reading as a clean P1 or H2 sweep. `--no-jcodemunch` records neither form: skipping those passes is then declared, not discovered.

**Corpus-level unexamined note (`PDeadCodeUnexamined`, `PUntestedUnexamined`):** each is one Low finding with subject `"run"` (empty `subject_key`). It means that detector's single jcodemunch query (`get_dead_code_v2` or `get_untested_symbols`) failed after a successful handshake; the summary names the tool and the failure. It replaces the detector's whole result for the run, so the run carries no `PDeadCode` / `PUntested` finding beside it. Log it, never file or escalate it; the remedy is a re-run once the serve answers. Unlike P1 and H2, these two record nothing when the seam is unavailable from the start of the run: they then report zero findings with no such record (`references/cli-invocation.md`'s construction-layer contract), so read their silence in such a run alongside its stderr seam breadcrumb.

**Expected volume:** a seam unavailable from the start of the run yields exactly one run-level finding per affected detector — one `P1TaskUnexamined` and one `P5LivePathUnexamined` at most — not one per task. Otherwise, one finding per task whose query failed. P1 queries every done task with a commit that survives its foundation and pending-consumer guards, and H2 every done cross-crate task with a commit, so a serve that stops answering mid-sweep yields one `P1TaskUnexamined` for each remaining P1 task plus one `P5LivePathUnexamined` for each remaining cross-crate task, each with its own stderr breadcrumb. A serve that hangs rather than refuses costs the client's HTTP timeout on every one of those queries. A serve that dies part-way through a task's symbols costs one HTTP timeout for each of that task's remaining `find_references` calls, because the task's other symbols are still examined, but the task still yields one finding. PDEAD and PUNTESTED yield at most one unexamined finding each per run. Read a run of them as ONE event, the serve going away, and re-run once; do not triage them per task.

**P5 severity note:** P5 (phantom-done) findings are **High-only or Low** in the periodic sweep:
- High: verified phantom-done (task status=done + missing metadata evidence).
- Low: Cargo.lock-only change or sibling-absorbed downgrade (CLI classifies these as Low directly).

P5 findings never reach Medium in the periodic sweep context, so no Medium title template is needed for P5. (In the D-1 pre-done hook context P5 findings exit non-zero, but that context does not go through this skill's severity routing.)

**PTODO title template:** Substitute `<kind>` with `finding.kind` (e.g. `untracked`, `malformed-cite`, `orphaned`, `bare-ignore`, `unknown-id`, `phantom-tracking`, `task-cites-deleted-path`, `task-cites-renamed-path`, `task-cites-deprecated-dir`). Substitute `<path>` with the first `finding.evidence` entry's `path`. Substitute `<id>` with `finding.subject_key`. For `orphaned` violations include the dead task id in the title: `Track orphaned cite (#<dead> at <path> in task <id>)`.

**PTODO taxonomy note (post-η, task #4559):** PTODO is deterministic (grep, plus task statuses read through the task API; no jcodemunch) and runs in the default sweep. Severity is split by kind. The High kinds are listed once, in `references/modes.md` §4 PTODO notes; every other kind is **Medium** → file deferred follow-up task per §1. Per-kind notes:
- High kinds → escalate per the High row above. These emit a non-zero exit code (= High count). That exit code is **not** what gates the merge — the real-tree gate is the severity-blind fingerprint ratchet in `tests/infra/test_reify_audit_ptodo.sh`, which never observes the High count; see SKILL.md §PTODO ("What actually gates verify") and `docs/prds/reify-audit-ptodo-detector.md` §8.4. The structural High kinds fire everywhere; the status-lane ones fire only where task statuses are available.
- `unknown-id` stays Medium because a sync race (a freshly-filed cite not yet in the task store's statuses) must not raise a High finding.
- `task-cites-renamed-path`: the summary already names the new path, so the follow-up is a repoint of `metadata.files`, not an investigation.
- `task-cites-deprecated-dir`: the summary names the deprecated glob and the standard that deprecated it, and the finding's second `evidence` entry (`File`) names the sanctioned directory, so the follow-up is a repoint of `metadata.files` to the location that evidence names, not an investigation.

**PDEAD / PUNTESTED severity note:** These two advisory patterns pin `Severity::Low` in the detector implementation and are **never promoted** to Medium or High. Their `…Unexamined` variants are Low too (corpus-level unexamined note above). No Medium title template exists for them — they always route to the Low/logged path (`action_taken: "logged"`) with no follow-up task filed and no escalation triggered. This is intentional: jcodemunch's Rust accuracy is unproven, so these detectors are advisory/log-only pending validation.

**PDSSENTINEL note:** Medium only, so it never escalates. The follow-up's remedy is to resolve the site per `docs/prds/dimensionless-scalar-sentinel-stampout.md`, or to mark a legitimate KEEP with `// ds-sentinel:allow <reason>`. Substitute `<n>` with `finding.evidence[0].FileLine.line`, never parsed out of the summary. The dedupe symbol is the path, so every site in one file shares one follow-up.

**PDIAG note:** the High kinds (`pdiag-ratchet` / `pdiag-baseline-unreadable` / `pdiag-census-empty`) escalate per finding under subject `"audit"`. They are the same verdicts the merge gate `tests/infra/test_reify_audit_pdiag.sh` fails on, so a High on main means that gate was bypassed or skipped its ratchet scenario — or, for `pdiag-census-empty`, that the tracked tree holds no swept file. A failed or empty git enumeration is not `pdiag-census-empty`: it is the tree-enumeration unexamined finding below. Medium `pdiag-baseline-stale` files a follow-up whose fix is the regeneration command quoted in its summary.

**Tree-enumeration unexamined note (kind `unexamined`, subject `run`):** one High per selected tree-enumerating detector (PTODO, PDSSENTINEL, PDIAG, PDOCCOVER, PDCHECK, PCITE, PPRDSTATUS, PLINECITE, PDROP, PVAC), with that detector's own `pattern` and the `git ls-files` failure in `detail` (`references/cli-invocation.md` §4.2). It is an infrastructure signal, not debt: the detector examined nothing, so the run's silence from it is not a clean result. Re-run inside the git worktree (`--project-root` at a checkout where `git ls-files` lists the tree), and file no task per finding. A run carrying several of them is ONE event.

The same kind also comes in a **Low** form: P2, PTODO's inverse lane or PDCHECK ran, but git left some of the questions it asked unanswered (a diff, a file read or a path's history). The `detail` counts the items, names the first 20 by task and item (a path, or a delivered check's name) and counts the rest, and quotes the first git error. Those items were neither reported nor cleared, so the detector's silence about them is not a clean result. Log it (`action_taken: "logged"`), never file or escalate it, and re-run once git answers. Like the High form, it carries the detector's own `pattern` and subject `run`, at most one per detector run.

**PDOCCOVER note:** every PDOCCOVER category is High (the categories are listed in `references/modes.md` §4), and they are escalated **once per run**, not per finding:

- `summary=f"[PDocCover] {N} High findings — {k} undocumented-name, {k} fabricated-name, …"`, counting each category present by `f.kind`;
- `detail=json.dumps([{"path": f.subject_key, "summary": f.summary} for f in pdoccover_findings])`;
- `task_id="audit"`, with every other §1 parameter unchanged.

Every PDOCCOVER finding then records `action_taken: "escalated"` with that one `escalation_id`. Why batched: the findings are one census settled against one ledger, `crates/reify-audit/pdoccover-baseline.txt`, which the merge gate `tests/infra/test_reify_audit_pdoccover.sh` enforces — so a High on main means that gate was bypassed or skipped its ratchet scenario, and a human makes one decision per run (fix the chunks, or regenerate the ledger), not one per name.

**PDCHECK note:** the High kind (`delivered-check-unsatisfiable-path`) escalates per finding with `task_id=finding.subject_key`, the owning live task. The Medium kind (`delivered-check-vacuous-absent-path`) files a follow-up. Take `<check_name>` from the finding's `DeliveredCheck` evidence, which is also its dedupe symbol (§3). Either repair is a `metadata.delivered_checks` edit a human makes; §4 forbids the skill mutating tasks. A run whose stderr carries the `reify-audit: PDCHECK: task statuses unavailable … NOT a clean bill of health` breadcrumb checked nothing, so its empty PDCHECK result is not evidence of health.

**PCITE note:** both kinds are Medium, so PCITE never escalates and never moves the exit code. `fabricated-cite` files a follow-up with the §2 template; take `<name>` and `<path>` from the finding's `FileLine` evidence (`symbol` and `path`; `line` locates the row), never from the summary. The fix is to correct the manifest row, or — when the symbol legitimately lives outside this repo (dark-factory, OCCT) — to add `<!-- pcite:allow — <reason> -->` on that line. `allow-missing-reason` files `Add pcite:allow reason (PCITE allow-missing-reason at <path>:<line>)`, with `<path>` and `<line>` from the same evidence (its `symbol` is null).

**PLINECITE note:** the gate is one-directional, so the kinds split by severity. The merge gate `tests/infra/test_reify_audit_plinecite.sh` holds every High at zero on `main`, so a High in a sweep of `main` means a cite reached it around that gate. Per kind:

- `line-cite` — **High**: new debt the ledger lacks. Route it as every High, through §1. The fix is to cite the enclosing symbol, after checking that the symbol greps in the target; a deliberate dated cite gets `plinecite:allow — <reason>` on its line. Never re-number: a re-pointed number is reported as new debt. When the citing file was moved from a ledgered path, the fix is the `--rename <old-path>=<path>` command the finding's `detail` quotes, which carries the file's rows.
- `stale-baseline-entry` — ONE follow-up per run, titled `Regenerate PLINECITE ledger`, quoting the shrink-only command `cargo run -p reify-audit --bin plinecite-baseline-gen -- --project-root . --write` (never a stdout redirect into the ledger: the shell truncates it before the generator reads its rows).
- `allow-missing-reason` — one follow-up per finding, `Add plinecite:allow reason (PLINECITE allow-missing-reason at <path>:<line>)`, with `<path>` and `<line>` from its `FileLine` evidence (its `symbol` is null).
- `scope-empty` — **High**, an infrastructure signal, not debt: no tracked file was in scope, so the run checked nothing and its result is not a clean bill of health. File no follow-up task. First confirm that `--project-root` named a reify checkout: a run pointed anywhere else is a mis-invocation, so re-run it there and route nothing. A `scope-empty` from a reify checkout means PLINECITE's scope no longer matches the tree, which reds the merge gate too, so escalate it through §1 under subject `"audit"`, as PDIAG's `pdiag-census-empty` is.

**PPRDSTATUS note:** every PPRDSTATUS finding is High (both kinds are listed in `references/modes.md` §4), and they are raised as **one batched escalation per run** by running the escalation script, never by calling `escalate_info` here:

```bash
"$REPO_ROOT/scripts/pprdstatus-escalate.py" --findings-file "$TMPFILE" \
    --escalation-url http://127.0.0.1:8100/mcp
```

`$TMPFILE` is the captured stderr of this run's `--pattern PPRDSTATUS` invocation (`references/cli-invocation.md` §2), so route before that recipe's cleanup removes it. The script then raises exactly the findings the run artifact records, from the run's one task-corpus load. Pass a run of PPRDSTATUS alone: a mixed run that skipped PPRDSTATUS over an empty corpus still prints a findings array (`references/cli-invocation.md` §4.1), which the script cannot tell from a clean one. Outside the skill, `--reify-audit "$RELEASE_BIN" --project-root /home/leo/src/reify` in place of `--findings-file` makes the script run the detector itself. The script is the single source of that escalation's shape: subject `"audit"`, the finding count, the doc list and the sitting to run. So the skill must NOT also call `escalate_info` per finding, and must NOT rebuild the arguments by hand. It must NOT file follow-up tasks either: adjudication is a human docs-truth sitting (Leo's 2026-08-19 ruling), because each doc needs its own judgement — a still-active PRD whose prose needs correcting, a completed plan that needs a terminal stamp, or a dated snapshot that must not be edited. A filed escalation prints its record as one JSON object on stdout, `{"id", "status", "level", "finding_count"}`, and every PPRDSTATUS finding records `action_taken: "escalated"` with that object's `id`. An empty set prints nothing on stdout and files nothing. The script's exit codes are in its header: exit 0 means a findings array was read; exit 1 means the escalation was not filed; exit 125 means there was no parseable findings array, so nothing was checked or raised, whether the detector failed or refused an empty task corpus. Neither 1 nor 125 is a clean result. The recurring, unattended raise of this family (PPRDSTATUS with PCITE) is not this recipe but `scripts/docs-truth-sweep.py` on a weekly timer, which books one L2 sitting per novel finding set (`docs/notes/docs-truth-sweep.md`).

**POLDCORE note:** each High escalates per finding through the §1 call. For `hold-missed`, Leo rules on the task: hold it with `add_dependency(task, holder)`, or release it with `metadata.old_core_release` (`docs/notes/old-evaluation-core-hold.md`). The skill never adds the edge or writes the release itself (§4). `holder-state` means held work can be released now: the holder is closed, absent, or no longer kept from dispatching. `hold-list-invalid` means nothing was checked; fix the list, then re-run. `hold-missed-registration-only` (Low) is logged only.

**PSPEC note:** `dangling-anchor-cite` and `tombstoned-anchor-cite` are High and escalate per finding through §1, keyed by the citing fixture (`finding.subject_key`); the fix is to cite a live anchor, never to edit the spec or the tombstones to fit the fixture. `spec-unreadable` (High) means the cite and coverage lanes checked nothing: confirm `--project-root` named a reify checkout, then escalate through §1 under subject `"audit"`; file no task. `coverage-waiver-invalid` (Medium) files ONE follow-up per run with the §2 template. `uncovered-anchor` and `unanchored-sections` are Low and logged only: coverage is report-only until #6789. `baseline-owner-not-live` restates PTODO's verdict on a divergence-baseline row at PTODO's severity: when the same run also selected PTODO, route PTODO's finding for that row and log PSPEC's restatement (`action_taken: "logged"`), so one dead owner raises one event; when PTODO did not run, route PSPEC's finding as PTODO's own kind would be routed (its `detail` names that kind).

**PDROP note:** each High escalates per finding through the §1 call, under the subject `"audit"` (every PDROP subject is a path). `owner-terminal`, `owner-parked` and `owner-absent` are owner rulings: repoint the `ignored` entry to a live, completable owning task, or honor the param so the kernel consumes it. The skill never makes either change, and never edits a declaration to quiet a finding. `param-in-no-set`, `param-not-on-structure`, `sets-overlap`, `structure-not-in-stdlib`, `trampoline-not-in-stdlib`, `declaration-unreadable` and `declaration-duplicated` are declaration drift for the trampoline's owner to fix. `trampoline-undeclared` and `stale-baseline-entry` are coverage-ledger drift: land a declaration, or regenerate `crates/reify-audit/pdrop-baseline.txt` with `pdrop-baseline-gen` (`references/modes.md` §4 PDROP notes). `input-unreadable` and `census-empty` mean nothing was checked: confirm `--project-root` is the reify worktree, then re-run. The Low `allowlist-entry` is logged only: it is the live param allowlist, the debt register.

**PVAC note:** each High escalates per finding through the §1 call, under the subject `"audit"` (every PVAC subject is a path, or the run for `scan-vacuous`). `owner-terminal`, `owner-parked` and `owner-absent` are owner rulings: repoint the allowlisted field, or the degraded entry's `upgrade`, to a live, completable owning task, or populate the field. `undeclared-write-unowned` is the same ruling for a C1′-2 registry entry: repoint its owner, or declare the field on the structure. The skill never makes any of these changes, and never edits a declaration or registry entry to quiet a finding. `field-in-no-set`, `field-not-on-structure`, `sets-overlap`, `reason-malformed`, `structure-not-in-stdlib`, `declaration-unreadable`, `declaration-duplicated` and `undeclared-write-stale` are declaration drift for the producer's owner to fix. `input-unreadable` and `scan-vacuous` mean nothing, or not everything, was checked: confirm `--project-root` is the reify worktree, then re-run. The Lows `allowlist-entry` and `undeclared-write` are logged only: they are the live field allowlist and the undeclared-write registry, each already owned (`references/modes.md` §4 PVAC notes).

---

## §3 Dedupe contract

**Key definition:** `(parent_task_id, audit_cluster, symbol_or_path)`

- `parent_task_id` = `finding.subject_key`: the string the legacy `task_id` field held, so existing `data/audit-runs/index.json` keys stay valid
- `audit_cluster` = `finding.pattern` (e.g. `"P1"`, `"P2"`, `"P5"`)
- `symbol_or_path` = read from the FIRST `finding.evidence` entry: a `FileLine`'s `symbol` when non-null, else its `path`; a `File`'s `path`. `finding.summary` is the fallback only for a finding with no file evidence, used whole as an opaque key and never parsed, so no existing index key changes
- For PDCHECK, `symbol_or_path` is the `DeliveredCheck` evidence's `check_name` (always its first evidence entry), so two stale rows on one task stay distinct.
- For PCITE, `symbol_or_path` comes from the `FileLine` evidence (always its only evidence entry): its `symbol` for `fabricated-cite`, and `<path>:<line>` for `allow-missing-reason`, whose `symbol` is null. Keying on the manifest path alone would collide two phantom cites in one manifest.
- For PLINECITE `line-cite`, `symbol_or_path` is `finding.subject_key`, the citing file, not the cite in its evidence: that matches the per-file grouping in §2, so one file's cites share one key.

**The key is kind-agnostic:** `audit_cluster` is the PATTERN (`"PTODO"`), not the finding kind, so two PTODO findings on the same task+path collide on one key regardless of kind. No change is needed for the three inverse kinds. `task-cites-deleted-path` and `task-cites-renamed-path` are mutually exclusive by construction (a cited path either resolves to a rename target still tracked at HEAD, or it does not), and `task-cites-deprecated-dir` is checked first and moves on to the next path once emitted, so no two inverse kinds are ever emitted for the same task+path. Stated here so a future reader does not have to re-derive it.

**Lookup procedure (before filing any medium finding):**

1. Read `data/audit-runs/index.json`. If the file does not exist, treat as empty (`{entries: []}`).
2. Search `entries` for a record matching the key `(parent_task_id, audit_cluster, symbol_or_path)`.
3. **On hit** (prior entry found):
   - Skip `submit_task`.
   - Set `action_taken: "deduped"` in the per-run finding record.
   - Set `prior_finding_id: <found-entry.finding_id>` in the per-run finding record.
4. **On miss** (no prior entry):
   - Call `submit_task` (§1), receive `task_id`.
   - Re-stamp it (§1 "Re-stamp as a human-owned hold"). A failed re-stamp is reported as §1 says but does not unfile the proposal: run the steps below regardless, or the next run files a duplicate.
   - Set `action_taken: "filed"` in the per-run finding record.
   - Set `task_id_filed: <returned-task-id>` in the per-run finding record.
   - Append a new entry to `data/audit-runs/index.json` (see `output-format.md` §3 for the entry schema).

The `index.json` file is **append-only within a run** (entries from prior runs are preserved) and is **rewritten in full** at the end of each run (so the file always reflects the current state of all known dedupe keys).

**Atomic rewrite:** Write the updated contents to `data/audit-runs/index.json.tmp`, then `rename()` over `data/audit-runs/index.json`. Without atomicity, an interrupted rewrite (Ctrl-C, OOM, host crash) leaves a truncated or corrupt `index.json`. The next run would then fail to parse it and silently re-file every duplicate finding — the exact failure dedupe was designed to prevent.

**Recovery from corrupt index:** If `data/audit-runs/index.json` exists but fails to parse (e.g. left truncated by an interrupted atomic rewrite), the skill must **surface the parse error to the user and stop** — do NOT silently treat a parse failure as an empty index. This preserves the user's ability to inspect and manually repair the file rather than losing dedupe history silently.

---

## §4 Do-not-flip-status invariant

The `/audit` skill **never** calls:
- `set_task_status` on any task (not the offending task, not the filed follow-up; releasing a proposal to `pending` is the human's call)
- `mcp__fused-memory__update_task` to alter the offending task's status
- Any operation that transitions a `done` task to `deferred`, `pending`, or `blocked`
- `add_dependency` / `remove_dependency`, or a metadata write, to hold or release a task POLDCORE reports: that is Leo's ruling

The skill is **advisory** in periodic-sweep context:
- **High** findings raise an escalation alert. A human (Leo) decides whether to act.
- **Medium** findings file a new `deferred` task for triage, re-stamped as a human-owned hold (§1). The new task is a proposal, not an instruction.
- **Low** findings are logged only — no follow-up at all.

State-blocking is exclusively D-1 hook territory (non-zero exit from `--pre-done` prevents the orchestrator from marking the task done). Outside the hook context, the skill observes and reports; it does not mutate.

This invariant is intentional: auto-unwinding a `done` task on a phantom-done finding would be a heavier intervention than the design authorizes (design §3, §6).
